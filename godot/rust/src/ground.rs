//! Ground queries for the terrain currently loaded by the native host.

use game_engine_core::player_physics_data::{
    GroundSample, GroundState, WALL_MARGIN, clamp_movement_to_walls, is_walkable_slope,
    validate_movement_slope,
};
use game_engine_core::terrain_height_data::bevy_to_tile_coords;
use std::sync::Arc;

use glam::{Vec2, Vec3};
use shared::ground::{
    FLOOR_SEARCH_DEPTH, FLOOR_SEARCH_UP_HEIGHT, Ground, PLAYER_STEP_UP_HEIGHT, Surface,
    WmoCollision,
};
use shared::los::LosTile;
use shared::movement::{MAX_SLOPE_ANGLE, is_swimming};

use crate::terrain::streaming::StreamedTerrain;

/// Height slack of the M2 tile bounds prefilter over the BVH's own slab test.
const M2_BOUNDS_SLACK: f32 = 0.01;

/// The outer support probes of the survivor's body at a floor edge.
pub(crate) fn floor_footprint(feet: Vec3) -> impl Iterator<Item = Vec3> {
    let radius = shared::los::body::BODY_RADIUS;
    [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
        .into_iter()
        .map(move |direction| feet + direction * radius)
}

/// The static collision columns inside one XZ footprint can reach: the WMO groups and M2
/// tiles whose bounds overlap it. A column inside the footprint samples the same floor
/// through it as through all loaded collision, testing fewer groups and tiles.
pub(crate) struct FootprintFloors {
    wmos: Vec<WmoCollision>,
    m2_floors: Vec<Arc<LosTile>>,
    m2_solids: Vec<Arc<LosTile>>,
}

pub(crate) struct TerrainGround<'a> {
    pub terrain: &'a StreamedTerrain,
    /// Distance to the first WMO wall on a ray `(origin, direction, length)`.
    pub walls: &'a dyn Fn(Vec3, Vec3, f32) -> Option<f32>,
    /// Wall interval between admitted feet and the existing low ray; support reach is Y.
    pub step_wall_blocked: &'a dyn Fn(Vec3, Vec3, f32) -> bool,
    /// Highest active replicated game-object collision face under these feet.
    pub game_object_floor: &'a dyn Fn(Vec3, f32) -> Option<f32>,
}

impl TerrainGround<'_> {
    pub fn probe(&self, feet: Vec3) -> GroundState {
        self.probe_with_up_height(feet, PLAYER_STEP_UP_HEIGHT)
    }

    /// General support search for swimming and flight, not grounded steps.
    pub fn probe_non_grounded_movement(&self, feet: Vec3) -> GroundState {
        self.probe_with_up_height(feet, FLOOR_SEARCH_UP_HEIGHT)
    }

    fn probe_with_up_height(&self, feet: Vec3, up_height: f32) -> GroundState {
        if !self.is_global_wmo()
            && !self
                .terrain
                .parsed_tiles
                .contains_key(&bevy_to_tile_coords(feet.x, feet.z))
        {
            return GroundState::Unloaded;
        }
        match self.sample_with_up_height(feet, up_height) {
            Some(ground) => GroundState::Supported(ground.height),
            None => GroundState::Unsupported,
        }
    }

    fn is_global_wmo(&self) -> bool {
        self.terrain
            .map_wdt
            .as_ref()
            .is_some_and(|map| map.global_wmo.is_some())
    }

    /// The terrain height under `feet`; a map made of one global WMO has none.
    fn terrain_height(&self, feet: Vec3) -> Option<f32> {
        if self.is_global_wmo() {
            None
        } else {
            self.terrain.height_at(feet.x, feet.z)
        }
    }

    /// Whether terrain, or a WMO floor within `FLOOR_SEARCH_DEPTH`, lies over `feet`.
    fn covered(&self, feet: Vec3) -> bool {
        self.terrain_height(feet)
            .is_some_and(|height| height > feet.y)
            || self
                .sample(feet + Vec3::Y * FLOOR_SEARCH_DEPTH)
                .is_some_and(|ground| ground.height > feet.y)
    }

    fn wmos(&self) -> impl Iterator<Item = &WmoCollision> {
        self.terrain
            .map_wdt
            .as_ref()
            .and_then(|map| map.global_wmo.as_ref())
            .map(|wmo| &wmo.collision)
            .into_iter()
            .chain(
                self.terrain
                    .parsed_tiles
                    .values()
                    .flat_map(|tile| &tile.wmo_floors)
                    .map(|(id, open)| self.terrain.closed_gate_wmo(*id).unwrap_or(open)),
            )
    }

    fn m2_floor_tiles(&self) -> impl Iterator<Item = &Arc<LosTile>> {
        self.terrain
            .map_wdt
            .as_ref()
            .into_iter()
            .flat_map(|map| &map.m2_floors)
            .chain(
                self.terrain
                    .parsed_tiles
                    .values()
                    .flat_map(|tile| tile.m2_floors.iter().map(|(_, los)| los)),
            )
    }

    fn m2_solid_tiles(&self) -> impl Iterator<Item = &Arc<LosTile>> {
        self.terrain
            .map_wdt
            .as_ref()
            .into_iter()
            .flat_map(|map| &map.m2_solids)
            .chain(
                self.terrain
                    .parsed_tiles
                    .values()
                    .flat_map(|tile| tile.m2_solids.iter().map(|(_, los)| los)),
            )
    }

    /// The collision whose XZ bounds overlap `[min, max]`; see [`FootprintFloors`].
    pub fn footprint_floors(&self, min: Vec2, max: Vec2) -> FootprintFloors {
        let overlaps = |low: Vec2, high: Vec2| {
            low.x <= max.x && high.x >= min.x && low.y <= max.y && high.y >= min.y
        };
        let wmos = self
            .wmos()
            .filter_map(|wmo| {
                let world_from_local = wmo.world_from_local();
                let groups: Vec<_> = wmo
                    .groups()
                    .iter()
                    .filter(|group| {
                        let (low, high) = group.local_bounds();
                        let (low, high) = world_xz_bounds(world_from_local, low, high);
                        overlaps(low, high)
                    })
                    .cloned()
                    .collect();
                (!groups.is_empty()).then(|| WmoCollision::new(world_from_local, groups))
            })
            .collect();
        let tile_overlaps = |tile: &&Arc<LosTile>| {
            tile.bounds()
                .is_some_and(|(low, high)| overlaps(xz(low), xz(high)))
        };
        FootprintFloors {
            wmos,
            m2_floors: self
                .m2_floor_tiles()
                .filter(tile_overlaps)
                .cloned()
                .collect(),
            m2_solids: self
                .m2_solid_tiles()
                .filter(tile_overlaps)
                .cloned()
                .collect(),
        }
    }

    fn static_ground(&self, feet: Vec3, walkable_only: bool, up_height: f32) -> Option<Ground> {
        shared::ground::ground_at_with_up_height(
            feet,
            self.terrain_height(feet),
            self.wmos(),
            walkable_only,
            up_height,
        )
    }

    fn m2_ground(&self, feet: Vec3, walkable_only: bool, up_height: f32) -> Option<Ground> {
        m2_ground_in(
            feet,
            walkable_only,
            up_height,
            self.m2_floor_tiles().map(|tile| &**tile),
            self.m2_solid_tiles().map(|tile| &**tile),
        )
    }

    fn sample(&self, feet: Vec3) -> Option<Ground> {
        self.sample_with_up_height(feet, PLAYER_STEP_UP_HEIGHT)
    }

    fn sample_with_up_height(&self, feet: Vec3, up_height: f32) -> Option<Ground> {
        let center = self.sample_point(feet, up_height);
        let tolerance = shared::movement::GROUND_SNAP_THRESHOLD;
        if center.is_some_and(|ground| ground.height >= feet.y - tolerance) {
            return center;
        }
        floor_footprint(feet)
            .filter_map(|point| self.sample_point(point, up_height))
            .filter(|ground| (ground.height - feet.y).abs() <= tolerance)
            .max_by(|a, b| a.height.total_cmp(&b.height))
            .map(|mut ground| {
                ground.height = ground.height.min(feet.y);
                ground
            })
            .or(center)
    }

    fn sample_point(&self, feet: Vec3, up_height: f32) -> Option<Ground> {
        let object = (self.game_object_floor)(feet, up_height).map(|height| Ground {
            height,
            surface: Surface::M2,
        });
        self.static_ground(feet, false, up_height)
            .into_iter()
            .chain(self.m2_ground(feet, false, up_height))
            .chain(object)
            .max_by(|a, b| a.height.total_cmp(&b.height))
    }

    /// [`Self::collision_floor`] for a `point` inside `footprint`'s bounds.
    pub fn collision_floor_in(&self, footprint: &FootprintFloors, point: Vec3) -> Option<f32> {
        let object = (self.game_object_floor)(point, FLOOR_SEARCH_UP_HEIGHT);
        footprint.collision_floor(point, self.terrain_height(point), object)
    }

    /// Whether this map is one global WMO, whose terrain does not count as ground.
    pub fn global_wmo_map(&self) -> bool {
        self.is_global_wmo()
    }

    /// Describe the selected ground and its WMO group for an enabled diagnostic trace.
    /// Highest collision floor under `point`, independent of the player's walk rules.
    /// Client-side visual queries (ground draping, foot IK) use it as the lower bound of
    /// the visible-surface window; movement keeps using `probe`/`validate_move`.
    pub fn collision_floor(&self, point: Vec3) -> Option<f32> {
        self.sample_point(point, FLOOR_SEARCH_UP_HEIGHT)
            .map(|ground| ground.height)
    }

    pub fn trace_support(&self, feet: Vec3) -> Option<crate::movement_trace::Support> {
        let ground = self.sample(feet)?;
        let mut support = crate::movement_trace::Support {
            height: ground.height,
            source: match ground.surface {
                Surface::Terrain => "terrain",
                Surface::Wmo => "wmo",
                Surface::M2
                    if (self.game_object_floor)(feet, PLAYER_STEP_UP_HEIGHT)
                        .is_some_and(|height| (height - ground.height).abs() < 0.001) =>
                {
                    "game_object"
                }
                Surface::M2 => "m2",
            },
            wmo_placement: None,
            wmo_group: None,
        };
        if ground.surface != Surface::Wmo {
            return Some(support);
        }
        let global = self
            .terrain
            .map_wdt
            .as_ref()
            .and_then(|map| map.global_wmo.as_ref());
        let wmos = global
            .map(|wmo| (wmo.placement.unique_id, &wmo.collision))
            .into_iter()
            .chain(self.terrain.parsed_tiles.values().flat_map(|tile| {
                tile.wmo_floors
                    .iter()
                    .map(|(id, collision)| (*id, collision))
            }));
        for (id, wmo) in wmos {
            for (index, group) in wmo.groups().iter().enumerate() {
                let single =
                    shared::ground::WmoCollision::new(wmo.world_from_local(), vec![group.clone()]);
                let mut heights = Vec::new();
                single.collision_heights(
                    feet.x,
                    feet.z,
                    feet.y + PLAYER_STEP_UP_HEIGHT,
                    feet.y - FLOOR_SEARCH_DEPTH,
                    &mut heights,
                );
                if heights
                    .iter()
                    .any(|height| (height - ground.height).abs() < 0.001)
                {
                    support.wmo_placement = Some(id);
                    support.wmo_group = Some(index);
                    return Some(support);
                }
            }
        }
        Some(support)
    }

    /// Admit the destination floor before casting the wall ray at the walking height.
    /// A move to where no ground is within reach but ground lies above (a hillside, or a WMO
    /// floor over a terrain hole) stops, as an underwater cliff stops a swimmer: walking on
    /// would put the feet under the world's surface, with nothing to land on.
    pub fn validate_move(&self, current: Vec3, proposed: Vec3, snap: bool) -> Vec3 {
        self.validate_move_with_reason(current, proposed, snap).0
    }

    pub fn validate_move_with_reason(
        &self,
        current: Vec3,
        proposed: Vec3,
        snap: bool,
    ) -> (Vec3, Option<&'static str>) {
        let target_feet = proposed.with_y(current.y);
        let target = self.sample(target_feet);
        if snap && self.steep_solid_blocks_ascent(current, target_feet, target) {
            if let Some(solid) = target
                && self.step_contact_is_clear(current, target_feet, solid.height)
            {
                return (
                    self.apply_floor_rules(current, proposed, target, snap),
                    None,
                );
            }
            return (current, Some("steep_solid_without_reachable_landing"));
        }
        let candidate = self.apply_floor_rules(current, proposed, target, snap);
        let clamped = clamp_movement_to_walls(current, proposed, self.walls);
        let reached = clamped.x == proposed.x && clamped.z == proposed.z;
        if reached {
            let blocked = candidate.x == current.x
                && candidate.z == current.z
                && (proposed.x != current.x || proposed.z != current.z);
            return (candidate, blocked.then_some("floor_or_slope"));
        }
        if snap && self.step_past_wall_is_clear(current, proposed, candidate) {
            return (candidate, None);
        }
        // A blocked step keeps the ordinary wall clamp. Never retain the height
        // of a landing that the player did not actually reach.
        let target = self.sample(clamped.with_y(current.y));
        (
            self.apply_floor_rules(current, clamped, target, snap),
            Some("wall_clamp"),
        )
    }

    fn steep_solid_blocks_ascent(
        &self,
        current: Vec3,
        target: Vec3,
        solid: Option<Ground>,
    ) -> bool {
        let Some(solid) =
            solid.filter(|ground| matches!(ground.surface, Surface::Wmo | Surface::M2))
        else {
            return false;
        };
        if solid.surface == Surface::M2
            && (self.game_object_floor)(target, PLAYER_STEP_UP_HEIGHT)
                .is_some_and(|height| height >= solid.height)
        {
            return false;
        }
        let walkable = self
            .static_ground(target, true, PLAYER_STEP_UP_HEIGHT)
            .into_iter()
            .chain(self.m2_ground(target, true, PLAYER_STEP_UP_HEIGHT))
            .max_by(|a, b| a.height.total_cmp(&b.height));
        if walkable.is_some_and(|ground| ground.height >= solid.height) {
            return false;
        }
        let rise = solid.height - current.y;
        let distance = (target - current).with_y(0.0).length();
        rise > 0.0 && !is_walkable_slope(rise, distance, MAX_SLOPE_ANGLE)
    }

    fn step_support(&self, probe: Vec3) -> Option<(f32, f32)> {
        let walkable = self
            .static_ground(probe, true, PLAYER_STEP_UP_HEIGHT)
            .into_iter()
            .chain(self.m2_ground(probe, true, PLAYER_STEP_UP_HEIGHT))
            .max_by(|a, b| a.height.total_cmp(&b.height))?;
        Some((walkable.height, self.sample(probe)?.height))
    }

    pub(crate) fn probe_admission(&self, current: Vec3, direction: Vec3) -> serde_json::Value {
        let direction = direction.with_y(0.0).normalize_or_zero();
        let proposed = current + direction * (7.0 / 60.0);
        let target = self.sample(proposed);
        let probes: Vec<_> = (1..=8).map(|index| {
            let distance = index as f32 * 0.25;
            let point = current + direction * distance;
            let floor = self.static_ground(point, true, PLAYER_STEP_UP_HEIGHT);
            let solid = self.sample(point);
            let top = self.wmo_obstacle_top(current, point);
            let clearance = top.zip(floor).map(|(top, floor)| {
                let raised = current.with_y(top.max(floor.height));
                let destination = point.with_y(raised.y);
                let landing = point.with_y(floor.height);
                serde_json::json!({"raised_y": raised.y, "wall_reaches": clamp_movement_to_walls(raised, destination, self.walls) == destination, "sweep_blocked": (self.step_wall_blocked)(raised, destination, current.y + PLAYER_STEP_UP_HEIGHT), "headroom_blocked": (self.step_wall_blocked)(landing, landing, floor.height)})
            });
            serde_json::json!({"distance": distance, "point": point.to_array(), "walkable": format!("{floor:?}"), "landing_height": floor.map(|floor| floor.height), "solid": format!("{solid:?}"), "top": top, "clearance": clearance})
        }).collect();
        let (allowed, reason) = self.validate_move_with_reason(current, proposed, true);
        serde_json::json!({"feet":current.to_array(), "direction":direction.to_array(), "proposed":proposed.to_array(), "support":format!("{:?}", self.sample(current)), "target":format!("{target:?}"), "probes":probes, "allowed":allowed.to_array(), "rejection":reason})
    }

    fn wmo_step_faces(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        self.wmos().flat_map(|wmo| {
            wmo.groups().iter().flat_map(move |group| {
                group.collidable_triangles().map(move |face| {
                    face.map(|point| wmo.world_from_local().transform_point3(point))
                })
            })
        })
    }

    fn wmo_obstacle_top(&self, current: Vec3, probe: Vec3) -> Option<f32> {
        game_engine_core::step_clearance::step_obstacle_top(
            self.wmo_step_faces(),
            current,
            probe,
            current.y + PLAYER_STEP_UP_HEIGHT,
        )
    }

    fn step_contact_is_clear(&self, current: Vec3, target: Vec3, contact: f32) -> bool {
        let (min, max) = shared::ground::step_bounds(current, target);
        let mut faces = shared::ground::wmo_faces_in_bounds(self.wmos(), min, max);
        faces.extend(
            self.m2_floor_tiles()
                .chain(self.m2_solid_tiles())
                .flat_map(|tile| tile.triangles_in_bounds(min, max)),
        );
        shared::ground::step_paths(self.wmos(), &faces, current, target, contact)
            .into_iter()
            .any(|path| {
                let Some(top) = game_engine_core::step_clearance::step_obstacle_top(
                    faces.iter().copied(),
                    current,
                    path.end(),
                    current.y + PLAYER_STEP_UP_HEIGHT,
                ) else {
                    return false;
                };
                let support = path
                    .landing_probe()
                    .and_then(|probe| self.step_support(probe));
                let Some(crossing) = path.crossing(current, contact, top, support) else {
                    return false;
                };
                self.step_crossing_is_clear(current, crossing)
            })
    }

    fn step_crossing_is_clear(
        &self,
        current: Vec3,
        crossing: shared::ground::StepCrossing,
    ) -> bool {
        let shared::ground::StepCrossing {
            raised,
            across,
            landing,
        } = crossing;
        clamp_movement_to_walls(raised, across, self.walls) == across
            && !(self.step_wall_blocked)(raised, across, current.y + PLAYER_STEP_UP_HEIGHT)
            && !(self.step_wall_blocked)(landing, landing, landing.y)
    }

    /// Only a wall-blocked move attempts a step: unobstructed ramps keep their
    /// existing low-ray corridor, including authored floor detail below that ray.
    fn step_past_wall_is_clear(&self, current: Vec3, proposed: Vec3, candidate: Vec3) -> bool {
        // The wall ray sees WALL_MARGIN beyond the requested displacement. Admit
        // support over that same reach, otherwise short frames stop before the lip
        // reaches the destination column. This probe never adds player movement.
        let movement = (proposed - current).with_y(0.0);
        let reach = proposed.with_y(current.y) + movement.normalize() * WALL_MARGIN;
        let target = self.sample(reach);
        let reached_support = self.apply_floor_rules(current, reach, target, true);
        let landing = if target.is_some() && reached_support.y > candidate.y {
            reached_support
        } else {
            candidate
        };
        if landing.y <= current.y {
            return false;
        }
        let raised = current.with_y(landing.y);
        let destination = proposed.with_y(landing.y);
        let across = clamp_movement_to_walls(raised, destination, self.walls);
        let reached = across.x == destination.x && across.z == destination.z;
        reached && !(self.step_wall_blocked)(raised, landing, current.y + PLAYER_STEP_UP_HEIGHT)
    }

    fn apply_floor_rules(
        &self,
        current: Vec3,
        proposed: Vec3,
        target: Option<Ground>,
        snap: bool,
    ) -> Vec3 {
        if target.is_none() && self.covered(proposed.with_y(current.y)) {
            return current;
        }
        validate_movement_slope(
            current,
            proposed,
            self.sample(current).map(ground_sample),
            target.map(ground_sample),
            snap,
            MAX_SLOPE_ANGLE,
        )
    }

    /// Swimming where the water stands `SWIM_DEPTH` over the feet, above the ground.
    pub fn swimming(&self, feet: Vec3) -> bool {
        let Some(surface) = self.water_surface(feet) else {
            return false;
        };
        let floor = self.liquid_floor(feet, surface);
        is_swimming(feet.y, floor, Some(surface))
    }

    pub fn water_surface(&self, feet: Vec3) -> Option<f32> {
        let global = self
            .terrain
            .map_wdt
            .as_ref()
            .and_then(|map| map.global_wmo.as_ref());
        let liquids = global.into_iter().flat_map(|wmo| &wmo.liquids).chain(
            self.terrain
                .parsed_tiles
                .values()
                .flat_map(|tile| &tile.wmo_liquids),
        );
        self.terrain
            .water_surfaces_at(feet.x, feet.z)
            .into_iter()
            .chain(liquids.flat_map(|placed| placed.levels_at(feet)))
            .min_by(|a, b| (a - feet.y).abs().total_cmp(&(b - feet.y).abs()))
    }

    /// The highest collision floor below the swimmer and liquid, as on the server.
    fn liquid_floor(&self, feet: Vec3, surface: f32) -> f32 {
        let ceiling = feet.y.min(surface) + 0.05;
        let wmos = self
            .terrain
            .map_wdt
            .as_ref()
            .and_then(|map| map.global_wmo.as_ref())
            .map(|wmo| &wmo.collision)
            .into_iter()
            .chain(
                self.terrain
                    .parsed_tiles
                    .values()
                    .flat_map(|tile| &tile.wmo_floors)
                    .map(|(id, open)| self.terrain.closed_gate_wmo(*id).unwrap_or(open)),
            );
        let mut heights = Vec::new();
        for wmo in wmos {
            wmo.collision_heights(feet.x, feet.z, ceiling, ceiling - 250_000.0, &mut heights);
        }
        let probe = feet.with_y(ceiling - FLOOR_SEARCH_UP_HEIGHT);
        heights
            .into_iter()
            .chain(self.terrain_height(feet))
            .filter(|height| *height <= ceiling)
            .chain(
                self.m2_ground(probe, true, FLOOR_SEARCH_UP_HEIGHT)
                    .map(|ground| ground.height),
            )
            .max_by(f32::total_cmp)
            .unwrap_or(f32::NEG_INFINITY)
    }

    /// A level swim move: stop short of a WMO wall and of ground beyond step reach (an
    /// underwater cliff); ground rising over the feet lifts the swimmer onto it (the shore).
    pub fn validate_swim_move(&self, current: Vec3, proposed: Vec3) -> Vec3 {
        let shore = self.validate_move(current, proposed, true);
        if shore.y > current.y && (shore.x != current.x || shore.z != current.z) {
            return shore;
        }
        let proposed = clamp_movement_to_walls(current, proposed, self.walls);
        match self.sample_with_up_height(proposed, FLOOR_SEARCH_UP_HEIGHT) {
            Some(ground) => proposed.with_y(proposed.y.max(ground.height)),
            None if self.terrain.height_at(proposed.x, proposed.z).is_some() => current,
            None => proposed,
        }
    }
}

/// The M2 collision ground under `feet` among the `floors` and `solids` LOS tiles.
fn m2_ground_in<'t>(
    feet: Vec3,
    walkable_only: bool,
    up_height: f32,
    floors: impl Iterator<Item = &'t LosTile>,
    solids: impl Iterator<Item = &'t LosTile>,
) -> Option<Ground> {
    // A tile whose root bounds miss the column cannot pass its BVH root test; skipping
    // it here saves the traversal setup for the many tiles around the column.
    let low = feet.y - FLOOR_SEARCH_DEPTH;
    let high = feet.y + up_height;
    let over_column = |tile: &&LosTile| {
        tile.bounds().is_some_and(|(min, max)| {
            feet.x >= min.x
                && feet.x <= max.x
                && feet.z >= min.z
                && feet.z <= max.z
                && low <= max.y + M2_BOUNDS_SLACK
                && high >= min.y - M2_BOUNDS_SLACK
        })
    };
    let walkable = floors
        .filter(over_column)
        .filter_map(|tile| tile.floor_height_with_up_height(feet, up_height));
    let solid = solids
        .filter(|tile| !walkable_only && over_column(tile))
        .filter_map(|tile| tile.solid_height_with_up_height(feet, up_height));
    walkable
        .chain(solid)
        .max_by(f32::total_cmp)
        .map(|height| Ground {
            height,
            surface: Surface::M2,
        })
}

impl FootprintFloors {
    /// [`TerrainGround::collision_floor`] for a `point` inside the footprint, given the
    /// ground's terrain height under it (`None` on a global-WMO map) and the game-object
    /// floor under it.
    pub fn collision_floor(
        &self,
        point: Vec3,
        terrain_height: Option<f32>,
        object: Option<f32>,
    ) -> Option<f32> {
        let object = object.map(|height| Ground {
            height,
            surface: Surface::M2,
        });
        let m2 = m2_ground_in(
            point,
            false,
            FLOOR_SEARCH_UP_HEIGHT,
            self.m2_floors.iter().map(|tile| &**tile),
            self.m2_solids.iter().map(|tile| &**tile),
        );
        shared::ground::ground_at_with_up_height(
            point,
            terrain_height,
            self.wmos.iter(),
            false,
            FLOOR_SEARCH_UP_HEIGHT,
        )
        .into_iter()
        .chain(m2)
        .chain(object)
        .max_by(|a, b| a.height.total_cmp(&b.height))
        .map(|ground| ground.height)
    }
}

/// XZ bounds of the local box `[low, high]` placed by `world_from_local`.
fn world_xz_bounds(world_from_local: glam::Affine3A, low: Vec3, high: Vec3) -> (Vec2, Vec2) {
    (0..8)
        .map(|corner| {
            let pick = |bit: usize, low: f32, high: f32| if corner & bit == 0 { low } else { high };
            Vec3::new(
                pick(1, low.x, high.x),
                pick(2, low.y, high.y),
                pick(4, low.z, high.z),
            )
        })
        .map(|corner| xz(world_from_local.transform_point3(corner)))
        .fold(
            (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
            |(min, max), corner| (min.min(corner), max.max(corner)),
        )
}

fn xz(point: Vec3) -> Vec2 {
    Vec2::new(point.x, point.z)
}

fn ground_sample(ground: Ground) -> GroundSample {
    GroundSample {
        height: ground.height,
        is_terrain: ground.surface == Surface::Terrain,
    }
}

#[cfg(test)]
#[path = "ground_step_tests.rs"]
mod step_tests;

#[cfg(test)]
mod tests {
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };

    use super::*;

    #[test]
    fn halls_wmo_water_drives_local_swim_prediction() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let assets = crate::terrain::NativeTerrainAssets::new(root.clone());
        let mut terrain = StreamedTerrain::new(root);
        terrain.map_wdt = Some(assets.read_map_wdt("2527").unwrap());
        let feet = Vec3::new(-70.91135, -44.08284, 148.4207);
        let tile = bevy_to_tile_coords(feet.x, feet.z);
        terrain
            .parsed_tiles
            .insert(tile, assets.read_tile("2527", tile.0, tile.1).unwrap());
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let surface = ground.water_surface(feet).expect("Halls WMO liquid");
        assert!((surface - -38.515987).abs() < 0.01, "{surface}");
        assert!(
            terrain.parsed_tiles[&tile]
                .wmo_liquids
                .iter()
                .flat_map(|placed| placed.groups.iter().flatten())
                .any(|triangle| triangle.liquid_type == 1194
                    && triangle.level_at(feet.x, feet.z).is_some())
        );
        assert!(ground.swimming(feet));
        assert!(ground.swimming(feet.with_y(surface - 1.25)));
        assert!(!ground.swimming(feet.with_y(surface - 1.20)));
        assert!(!ground.swimming(feet.with_y(surface + 1.0)));
        let mut movement = crate::gameplay::PlayerMovement::default();
        let frame = || crate::gameplay::MovementFrame {
            direction: [0.0; 3],
            speed: 0.0,
            vertical: 0.0,
        };
        movement.predict(
            feet,
            frame(),
            false,
            &ground,
            &mut |_, to, _| to,
            1.0 / 60.0,
        );
        assert!(movement.swimming);
        movement.predict(
            feet.with_y(surface + 1.0),
            frame(),
            false,
            &ground,
            &mut |_, to, _| to,
            1.0 / 60.0,
        );
        assert!(!movement.swimming);
    }

    /// Windrunner Spire (map 2805) column (5212.4, 3054.8): floors at 100.31, 124.79 and
    /// 155.7 under a hall WMO group whose MLIQ lies at 150.28, while the feet stand under
    /// that group's box. Live 2026-11-01 03:34Z the player swam up from the 100.31 floor
    /// to Y149 through both floors above it.
    #[test]
    fn windrunner_hall_liquid_does_not_reach_the_floors_under_its_group() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let assets = crate::terrain::NativeTerrainAssets::new(root.clone());
        let mut terrain = StreamedTerrain::new(root);
        terrain.map_wdt = Some(assets.read_map_wdt("2805").unwrap());
        let column = Vec3::new(5212.431, 0.0, 3054.774);
        let tile = bevy_to_tile_coords(column.x, column.z);
        terrain
            .parsed_tiles
            .insert(tile, assets.read_tile("2805", tile.0, tile.1).unwrap());
        let authored: Vec<_> = terrain.parsed_tiles[&tile]
            .wmo_liquids
            .iter()
            .flat_map(|placed| placed.groups.iter().flatten())
            .filter_map(|triangle| triangle.level_at(column.x, column.z))
            .collect();
        assert!(
            authored.iter().any(|level| (level - 150.276).abs() < 0.01),
            "hall MLIQ over the column: {authored:?}"
        );
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        for y in [100.4, 124.8, 149.0258] {
            let feet = column.with_y(y);
            assert_eq!(ground.water_surface(feet), None, "liquid at {feet:?}");
            assert!(!ground.swimming(feet), "swimming at {feet:?}");
        }
    }

    #[test]
    fn stacked_wmo_surfaces_and_m2_floors_select_by_swimmer_height() {
        use game_engine_core::wmo_liquid::LiquidTriangle;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let assets = crate::terrain::NativeTerrainAssets::new(root.clone());
        let mut terrain = StreamedTerrain::new(root);
        let feet = Vec3::new(-70.91135, -44.08284, 148.4207);
        let tile = bevy_to_tile_coords(feet.x, feet.z);
        terrain.map_wdt = Some(assets.read_map_wdt("2527").unwrap());
        let mut data = assets.read_tile("2527", tile.0, tile.1).unwrap();
        data.wmo_floors.clear();
        data.m2_floors.clear();
        let triangle = |height| {
            [
                Vec3::new(feet.x - 5.0, height, feet.z - 5.0),
                Vec3::new(feet.x + 5.0, height, feet.z - 5.0),
                Vec3::new(feet.x, height, feet.z + 5.0),
            ]
        };
        // A second surface in the group holding the authored Halls pool under the feet.
        let mut stacked = data
            .wmo_liquids
            .iter()
            .find(|placed| placed.levels_at(feet).next().is_some())
            .expect("Halls pool placement")
            .clone();
        let group = stacked
            .groups
            .iter()
            .position(|group| group.iter().any(|t| t.level_at(feet.x, feet.z).is_some()))
            .unwrap();
        stacked.groups[group].push(LiquidTriangle {
            vertices: triangle(-30.0),
            liquid_type: 13,
        });
        data.wmo_liquids.push(stacked);
        data.m2_floors.push((
            PathBuf::from("lower.los"),
            Arc::new(shared::los::LosTile::build(
                tile.0,
                tile.1,
                triangle(-42.0).to_vec(),
                vec![[0, 1, 2]],
            )),
        ));
        data.m2_floors.push((
            PathBuf::from("upper.los"),
            Arc::new(shared::los::LosTile::build(
                tile.0,
                tile.1,
                triangle(-35.0).to_vec(),
                vec![[0, 1, 2]],
            )),
        ));
        terrain.parsed_tiles.insert(tile, data);
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let lower = feet.with_y(-41.0);
        assert!((ground.water_surface(lower).unwrap() + 38.515987).abs() < 0.01);
        let floor = ground.liquid_floor(lower, -38.515987);
        assert!(
            (floor + 42.0).abs() < 0.01,
            "floor={floor}, m2={:?}",
            ground.m2_ground(
                lower.with_y(lower.y + 0.05 - FLOOR_SEARCH_UP_HEIGHT),
                true,
                FLOOR_SEARCH_UP_HEIGHT
            )
        );
        let upper = feet.with_y(-31.5);
        assert!((ground.water_surface(upper).unwrap() + 30.0).abs() < 0.01);
        assert!((ground.liquid_floor(upper, -30.0) + 35.0).abs() < 0.01);
    }

    #[test]
    fn ruby_entrance_floor_following_walks_the_recorded_normal_segment() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let assets = crate::terrain::NativeTerrainAssets::new(root.clone());
        let mut terrain = StreamedTerrain::new(root);
        terrain.map_wdt = Some(assets.read_map_wdt("2521").unwrap());
        terrain
            .parsed_tiles
            .insert((32, 29), assets.read_tile("2521", 32, 29).unwrap());
        let faces = wmo_faces(&terrain);
        let walls = shared::los::LosTile::build(
            32,
            29,
            faces.iter().flatten().copied().collect(),
            (0..faces.len() as u32)
                .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
                .collect(),
        );
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|origin, direction, length| {
                walls
                    .first_hit(origin, origin + direction * length)
                    .map(|fraction| fraction * length)
            },
            step_wall_blocked: &|from, to, top| {
                game_engine_core::step_clearance::step_wall_blocked(
                    &faces,
                    from,
                    to,
                    top,
                    shared::ground::min_walkable_normal_y(),
                )
            },
            game_object_floor: &|_, _| None,
        };
        let start = Vec3::new(1387.1538, 131.21161, 167.44788);
        let direction = Vec3::new(0.90813583, 0.0, 0.41867566);
        let mut feet = start;
        let mut movement = crate::gameplay::PlayerMovement::default();
        for frame in 0..270 {
            let next = movement.predict(
                feet,
                crate::gameplay::MovementFrame {
                    direction: direction.to_array(),
                    speed: 7.0,
                    vertical: 0.0,
                },
                false,
                &ground,
                &mut |_, to, _| to,
                1.0 / 60.0,
            );
            assert!(
                ((next - feet).with_y(0.0).length() - 7.0 / 60.0).abs() < 0.001,
                "Ruby normal movement rejected at frame {frame}: {feet:?} -> {next:?}"
            );
            feet = next;
        }
        assert!((feet.x - 1415.76).abs() < 0.1, "{feet:?}");
        assert!((feet.z - 180.64).abs() < 0.1, "{feet:?}");
        assert!((feet.y - 129.16).abs() < 0.1, "{feet:?}");
    }

    #[test]
    fn academy_and_murder_row_recorded_steps_admit_movement_on_real_ground() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut blocked = Vec::new();
        for (map, tile, start, goal) in [
            (
                "2526",
                (37, 28),
                Vec3::new(1651.6862, 899.94464, 2956.511),
                Vec3::new(1651.3021, 900.1326, 2957.812),
            ),
            (
                "2813",
                (40, 15),
                Vec3::new(8872.657, 30.72636, 4739.721),
                Vec3::new(8873.4375, 31.261337, 4740.364),
            ),
        ] {
            let assets = crate::terrain::NativeTerrainAssets::new(root.clone());
            let mut terrain = StreamedTerrain::new(root.clone());
            terrain.map_wdt = Some(assets.read_map_wdt(map).unwrap());
            terrain
                .parsed_tiles
                .insert(tile, assets.read_tile(map, tile.0, tile.1).unwrap());
            let ground = TerrainGround {
                terrain: &terrain,
                walls: &|_, _, _| None,
                step_wall_blocked: &|_, _, _| false,
                game_object_floor: &|_, _| None,
            };
            let direction = (goal - start).with_y(0.0).normalize();
            for distance in [0.1, 0.25, 0.5, 0.776, 1.0, 1.35] {
                let proposed = start + direction * distance;
                let moved = ground.validate_move(start, proposed, true);
                eprintln!(
                    "{map} distance={distance} current={:?} target={:?} walkable_m2={:?} solid_m2={:?} moved={moved:?}",
                    ground.sample(start),
                    ground.sample(proposed),
                    ground.m2_ground(proposed, true, PLAYER_STEP_UP_HEIGHT),
                    ground.m2_ground(proposed, false, PLAYER_STEP_UP_HEIGHT)
                );
                if (moved - start).with_y(0.0).length() <= 0.01 {
                    blocked.push((map, distance));
                }
            }
        }
        assert!(blocked.is_empty(), "captured steps blocked: {blocked:?}");
    }

    #[test]
    fn player_step_crosses_real_academy_banner_and_murder_row_m2() {
        use game_engine_core::asset::m2_format::{self, m2_collision};
        use glam::Quat;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        for (map, tile, start, goal, fdid, position, rotation, scale, expected_y) in [
            (
                "2526",
                (37, 28),
                Vec3::new(1651.6862, 899.94464, 2956.511),
                Vec3::new(1651.3021, 900.1326, 2957.812),
                4034270,
                Vec3::new(1652.7168, 899.94855, 2_957.08),
                Quat::from_xyzw(0.0, 0.7716243, 0.0, -0.6360786),
                1.0,
                900.09296,
            ),
            (
                "2813",
                (40, 15),
                Vec3::new(8872.657, 30.72636, 4739.721),
                Vec3::new(8873.4375, 31.261337, 4740.364),
                6009494,
                Vec3::new(8872.926, 30.6741, 4740.0103),
                Quat::from_xyzw(0.0, 0.030043049, 0.0, 0.9995486),
                0.99999887,
                31.15268,
            ),
        ] {
            let assets = crate::terrain::NativeTerrainAssets::new(root.clone());
            let mut terrain = StreamedTerrain::new(root.clone());
            terrain.map_wdt = Some(assets.read_map_wdt(map).unwrap());
            terrain
                .parsed_tiles
                .insert(tile, assets.read_tile(map, tile.0, tile.1).unwrap());
            // Placement records in data/los/{map}/m2-walls/{tile}.m2w, with full MD20 hulls.
            let bytes = std::fs::read(root.join(format!("models/{fdid}.m2"))).unwrap();
            let md20 = m2_format::parse_chunks(&bytes).unwrap().md20;
            let hull = m2_collision::parse_collision_mesh(md20).unwrap().unwrap();
            let mut faces = wmo_faces(&terrain);
            faces.extend(
                crate::terrain::doodad_collision::collision_triangles(&hull)
                    .into_iter()
                    .map(|face| face.map(|point| position + rotation * (point * scale))),
            );
            let walls = LosTile::build(
                32,
                32,
                faces.iter().flatten().copied().collect(),
                (0..faces.len() as u32)
                    .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
                    .collect(),
            );
            let ground = TerrainGround {
                terrain: &terrain,
                walls: &|origin, direction, length| {
                    walls
                        .first_hit(origin, origin + direction * length)
                        .map(|fraction| fraction * length)
                },
                step_wall_blocked: &|from, to, top| {
                    game_engine_core::step_clearance::step_wall_blocked(
                        &faces,
                        from,
                        to,
                        top,
                        shared::ground::min_walkable_normal_y(),
                    )
                },
                game_object_floor: &|_, _| None,
            };
            let target = start + (goal - start).with_y(0.0).normalize() * 0.1;
            let (moved, reason) = ground.validate_move_with_reason(start, target, true);
            assert_eq!(moved.with_y(0.0), target.with_y(0.0), "{map}: {reason:?}");
            assert!((moved.y - expected_y).abs() < 0.002, "{map}: {moved:?}");
        }
    }

    fn wmo_faces(terrain: &StreamedTerrain) -> Vec<[Vec3; 3]> {
        terrain
            .map_wdt
            .as_ref()
            .and_then(|map| map.global_wmo.as_ref())
            .map(|wmo| &wmo.collision)
            .into_iter()
            .chain(
                terrain
                    .parsed_tiles
                    .values()
                    .flat_map(|tile| &tile.wmo_floors)
                    .map(|(id, open)| terrain.closed_gate_wmo(*id).unwrap_or(open)),
            )
            .flat_map(|wmo| {
                wmo.groups().iter().flat_map(move |group| {
                    group.collidable_triangles().map(move |face| {
                        face.map(|point| wmo.world_from_local().transform_point3(point))
                    })
                })
            })
            .collect()
    }

    #[test]
    fn uldaman_recorded_steps_cross_real_wmo() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let assets = crate::terrain::NativeTerrainAssets::new(root.clone());
        let mut terrain = StreamedTerrain::new(root);
        terrain.map_wdt = Some(assets.read_map_wdt("2451").unwrap());
        if terrain.map_wdt.as_ref().unwrap().global_wmo.is_none() {
            terrain
                .parsed_tiles
                .insert((33, 31), assets.read_tile("2451", 33, 31).unwrap());
        }
        let faces = wmo_faces(&terrain);
        let vertices: Vec<Vec3> = faces.iter().flatten().copied().collect();
        let indices = (0..faces.len() as u32)
            .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
            .collect();
        let walls = shared::los::LosTile::build(32, 32, vertices, indices);
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|origin, direction, length| {
                walls
                    .first_hit(origin, origin + direction * length)
                    .map(|fraction| fraction * length)
            },
            step_wall_blocked: &|from, to, top| {
                game_engine_core::step_clearance::step_wall_blocked(
                    &faces,
                    from,
                    to,
                    top,
                    shared::ground::min_walkable_normal_y(),
                )
            },
            game_object_floor: &|_, _| None,
        };
        let mut blocked = Vec::new();
        for (start, goal) in [
            (
                Vec3::new(109.95476, 228.2389, 1012.58875),
                Vec3::new(109.95476, 228.2389, 1012.58875) + Vec3::new(-0.6834266, 0.0, -0.7300192),
            ),
            (
                Vec3::new(110.0, 229.6, 1001.0),
                Vec3::new(109.961, 230.866, 999.199),
            ),
            (
                Vec3::new(91.062035, 229.34682, 825.8572),
                Vec3::new(90.885414, 230.8, 824.21936),
            ),
            (
                Vec3::new(86.28172, 229.39621, 814.4717),
                Vec3::new(85.416664, 229.40001, 813.5423),
            ),
            (
                Vec3::new(59.87105, 217.99553, 680.7181),
                Vec3::new(59.87105, 217.99553, 680.7181) + Vec3::new(-0.017417591, 0.0, -0.9998483),
            ),
            (
                Vec3::new(30.893808, 231.24559, 983.4601),
                Vec3::new(30.893808, 231.24559, 983.4601) + Vec3::new(-0.6641483, 0.0, 0.7476009),
            ),
            (
                Vec3::new(96.11173, 226.15282, 875.9713),
                Vec3::new(96.11173, 226.15282, 875.9713) + Vec3::new(0.005689741, 0.0, -0.9999838),
            ),
        ] {
            let direction = (goal - start).with_y(0.0).normalize();
            let proposed = start + direction * 0.1;
            let (moved, reason) = ground.validate_move_with_reason(start, proposed, true);
            if (moved - start).with_y(0.0).length() <= 0.01 {
                blocked.push((start, proposed, reason));
            }
        }
        assert!(blocked.is_empty(), "Uldaman movement blocked: {blocked:?}");
    }

    #[test]
    fn halls_of_infusion_recorded_step_crosses_real_wmo() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let assets = crate::terrain::NativeTerrainAssets::new(root.clone());
        let mut terrain = StreamedTerrain::new(root);
        terrain.map_wdt = Some(assets.read_map_wdt("2527").unwrap());
        if terrain.map_wdt.as_ref().unwrap().global_wmo.is_none() {
            terrain
                .parsed_tiles
                .insert((32, 31), assets.read_tile("2527", 32, 31).unwrap());
        }
        let faces = wmo_faces(&terrain);
        let vertices: Vec<Vec3> = faces.iter().flatten().copied().collect();
        let indices = (0..faces.len() as u32)
            .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
            .collect();
        let walls = shared::los::LosTile::build(32, 32, vertices, indices);
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|origin, direction, length| {
                walls
                    .first_hit(origin, origin + direction * length)
                    .map(|fraction| fraction * length)
            },
            step_wall_blocked: &|from, to, top| {
                game_engine_core::step_clearance::step_wall_blocked(
                    &faces,
                    from,
                    to,
                    top,
                    shared::ground::min_walkable_normal_y(),
                )
            },
            game_object_floor: &|_, _| None,
        };
        let start = Vec3::new(27.40882, -34.000023, 154.36302);
        let direction = Vec3::new(-0.81188613, 0.0, 0.5838158);
        let mut feet = start;
        for frame in 0..8 {
            let proposed = feet + direction * 0.116667;
            let (moved, reason) = ground.validate_move_with_reason(feet, proposed, true);
            assert!(
                (moved - feet).with_y(0.0).length() > 0.01,
                "Halls frame {frame} blocked at {feet:?}: {reason:?}"
            );
            feet = moved;
        }
    }

    #[test]
    fn floodgate_player_climbs_ramp_beside_its_steep_bevel() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let assets = crate::terrain::NativeTerrainAssets::new(root.clone());
        let mut terrain = StreamedTerrain::new(root);
        terrain.map_wdt = Some(assets.read_map_wdt("2773").unwrap());
        // Recorded MOMMA->Duo climb: terrain feet at the foot of a WMO ramp whose
        // 30 degree top starts 0.2 yd to the side, behind a 55 degree bevel.
        let start = Vec3::new(1665.157, 352.14734, 2_854.475);
        let tile = bevy_to_tile_coords(start.x, start.z);
        terrain
            .parsed_tiles
            .insert(tile, assets.read_tile("2773", tile.0, tile.1).unwrap());
        let faces = wmo_faces(&terrain);
        let vertices: Vec<Vec3> = faces.iter().flatten().copied().collect();
        let indices = (0..faces.len() as u32)
            .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
            .collect();
        let walls = shared::los::LosTile::build(32, 32, vertices, indices);
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|origin, direction, length| {
                walls
                    .first_hit(origin, origin + direction * length)
                    .map(|fraction| fraction * length)
            },
            step_wall_blocked: &|from, to, top| {
                game_engine_core::step_clearance::step_wall_blocked(
                    &faces,
                    from,
                    to,
                    top,
                    shared::ground::min_walkable_normal_y(),
                )
            },
            game_object_floor: &|_, _| None,
        };
        for yaw in [-77.0f32, -90.0] {
            let direction = Vec3::new(yaw.to_radians().sin(), 0.0, yaw.to_radians().cos());
            let mut feet = start;
            for frame in 0..24 {
                let proposed = feet + direction * 0.116667;
                let (moved, reason) = ground.validate_move_with_reason(feet, proposed, true);
                assert!(
                    (moved - feet).with_y(0.0).length() > 0.1,
                    "yaw {yaw} frame {frame} blocked at {feet:?}: {reason:?}"
                );
                feet = moved;
            }
            assert!(feet.y > 354.0, "yaw {yaw} did not climb the ramp: {feet:?}");
        }
    }

    #[test]
    fn halls_swimmer_steps_onto_lip_but_not_an_overheight_wall() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let assets = crate::terrain::NativeTerrainAssets::new(root.clone());
        let mut terrain = StreamedTerrain::new(root);
        terrain.map_wdt = Some(assets.read_map_wdt("2527").unwrap());
        terrain
            .parsed_tiles
            .insert((32, 31), assets.read_tile("2527", 32, 31).unwrap());
        let faces = wmo_faces(&terrain);
        let vertices: Vec<Vec3> = faces.iter().flatten().copied().collect();
        let indices = (0..faces.len() as u32)
            .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
            .collect();
        let walls = shared::los::LosTile::build(32, 32, vertices, indices);
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|origin, direction, length| {
                walls
                    .first_hit(origin, origin + direction * length)
                    .map(|fraction| fraction * length)
            },
            step_wall_blocked: &|from, to, top| {
                game_engine_core::step_clearance::step_wall_blocked(
                    &faces,
                    from,
                    to,
                    top,
                    shared::ground::min_walkable_normal_y(),
                )
            },
            game_object_floor: &|_, _| None,
        };
        let start = Vec3::new(-69.85042, -39.76599, 148.5022);
        let mut feet = start;
        let mut climbed = false;
        let mut left_water = false;
        for _ in 0..12 {
            feet = ground.validate_swim_move(feet, feet + Vec3::NEG_X * 0.116667);
            climbed |= feet.y > start.y + 0.5;
            left_water |= !ground.swimming(feet);
        }
        assert!(left_water, "swimmer never left the water: {feet:?}");
        assert!(
            climbed && feet.x < -70.2,
            "swimmer did not step onto lip: {feet:?}"
        );
        let low = start.with_y(-40.6);
        let mut blocked = low;
        for _ in 0..12 {
            blocked = ground.validate_swim_move(blocked, blocked + Vec3::NEG_X * 0.116667);
        }
        assert!(
            blocked.x > -70.1 && blocked.y <= low.y,
            "overheight wall crossed: {blocked:?}"
        );
    }

    #[test]
    fn windrunner_recorded_step_crosses_real_wmo() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let assets = crate::terrain::NativeTerrainAssets::new(root.clone());
        let mut terrain = StreamedTerrain::new(root);
        terrain.map_wdt = Some(assets.read_map_wdt("2805").unwrap());
        if terrain.map_wdt.as_ref().unwrap().global_wmo.is_none() {
            terrain
                .parsed_tiles
                .insert((37, 22), assets.read_tile("2805", 37, 22).unwrap());
        }
        let faces = wmo_faces(&terrain);
        let vertices: Vec<Vec3> = faces.iter().flatten().copied().collect();
        let indices = (0..faces.len() as u32)
            .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
            .collect();
        let walls = shared::los::LosTile::build(32, 32, vertices, indices);
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|origin, direction, length| {
                walls
                    .first_hit(origin, origin + direction * length)
                    .map(|fraction| fraction * length)
            },
            step_wall_blocked: &|from, to, top| {
                game_engine_core::step_clearance::step_wall_blocked(
                    &faces,
                    from,
                    to,
                    top,
                    shared::ground::min_walkable_normal_y(),
                )
            },
            game_object_floor: &|_, _| None,
        };
        let start = Vec3::new(5294.949, 126.46627, 3157.4668);
        let direction = Vec3::new(-0.98049283, 0.0, 0.19655496);
        for distance in [0.1, 0.116667] {
            let proposed = start + direction * distance;
            let (moved, reason) = ground.validate_move_with_reason(start, proposed, true);
            assert!(
                (moved - start).with_y(0.0).length() > 0.01,
                "Windrunner blocked at {distance}: {reason:?}"
            );
        }
    }

    #[test]
    fn solid_m2_support_prevents_fall_and_blocks_steep_ascent() {
        use crate::terrain::NativeTerrainTile;
        use shared::los::LosTile;
        let mut terrain = StreamedTerrain::new(PathBuf::new());
        let floor = LosTile::build(
            32,
            32,
            vec![
                Vec3::new(-4.0, 12.0, -4.0),
                Vec3::new(4.0, 12.0, -4.0),
                Vec3::new(0.0, 12.0, 4.0),
            ],
            vec![[0, 1, 2]],
        );
        let solid = LosTile::build(
            32,
            32,
            vec![
                Vec3::new(-4.0, 8.88, -4.0),
                Vec3::new(4.0, 19.12, -4.0),
                Vec3::new(0.0, 14.0, 4.0),
            ],
            vec![[0, 1, 2]],
        );
        terrain.parsed_tiles.insert(
            (32, 32),
            NativeTerrainTile {
                root_path: PathBuf::new(),
                tex_path: None,
                obj_path: None,
                root: game_engine_core::adt::Root {
                    chunks: Vec::new(),
                    height_grids: Vec::new(),
                    center_surface: [0.0; 3],
                    chunk_positions: vec![[0.0; 3]],
                    blend_mesh: None,
                    flight_bounds: None,
                    water: None,
                    water_error: None,
                },
                tex: None,
                obj: None,
                textures: Default::default(),
                chunk_surfaces: Default::default(),
                wmo_floors: Vec::new(),
                wmo_liquids: Vec::new(),
                m2_floors: vec![(PathBuf::from("m2/32_32.los"), Arc::new(floor))],
                m2_solids: vec![(PathBuf::from("m2-solid/32_32.los"), Arc::new(solid))],
                wmo_surfaces: Vec::new(),
                liquid_materials: Default::default(),
            },
        );
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let feet = Vec3::new(0.0, 14.0, 0.0);
        assert_eq!(ground.probe(feet), GroundState::Supported(14.0));
        assert_eq!(
            ground.probe(feet.with_y(12.0)),
            GroundState::Supported(12.0)
        );
        let mut movement = crate::gameplay::PlayerMovement::default();
        let frame = crate::gameplay::MovementFrame {
            direction: [1.0, 0.0, 0.0],
            speed: 7.0,
            vertical: 0.0,
        };
        let next = movement.predict(feet, frame, false, &ground, &mut |_, to, _| to, 1.0 / 60.0);
        assert_eq!(
            next, feet,
            "steep M2 ascent must remain blocked and supported"
        );
    }

    fn ledge_terrain(upper_y: f32) -> StreamedTerrain {
        use crate::terrain::NativeTerrainTile;
        let mut terrain = StreamedTerrain::new(PathBuf::new());
        let upper = LosTile::build(
            32,
            32,
            vec![
                Vec3::new(-20.0, upper_y, -10.0),
                Vec3::new(-20.0, upper_y, 10.0),
                Vec3::new(-10.0, upper_y, 0.0),
            ],
            vec![[0, 1, 2]],
        );
        let lower = LosTile::build(
            32,
            32,
            vec![
                Vec3::new(-22.0, 0.0, -20.0),
                Vec3::new(20.0, 0.0, -20.0),
                Vec3::new(-1.0, 0.0, 20.0),
            ],
            vec![[0, 1, 2]],
        );
        terrain.parsed_tiles.insert(
            (32, 32),
            NativeTerrainTile {
                root_path: PathBuf::new(),
                tex_path: None,
                obj_path: None,
                root: game_engine_core::adt::Root {
                    chunks: Vec::new(),
                    height_grids: Vec::new(),
                    center_surface: [0.0; 3],
                    chunk_positions: vec![[0.0; 3]],
                    blend_mesh: None,
                    flight_bounds: None,
                    water: None,
                    water_error: None,
                },
                tex: None,
                obj: None,
                textures: Default::default(),
                chunk_surfaces: Default::default(),
                wmo_floors: Vec::new(),
                wmo_liquids: Vec::new(),
                m2_floors: vec![
                    (PathBuf::from("upper.los"), Arc::new(upper)),
                    (PathBuf::from("lower.los"), Arc::new(lower)),
                ],
                m2_solids: Vec::new(),
                wmo_surfaces: Vec::new(),
                liquid_materials: Default::default(),
            },
        );
        terrain
    }

    /// Walk against the actual MD20 hull of the human small inn table. The lower
    /// plane represents the inn floor; all table support comes from authored normals.
    fn walk_into_inn_table(scale: f32, direction: f32, legacy_floor_query: bool) -> Vec<Vec3> {
        use crate::gameplay::{MovementFrame, PlayerMovement};
        use game_engine_core::asset::m2_format::{self, m2_collision};

        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/models/198604.m2");
        let bytes = std::fs::read(path).expect("human inn table FDID 198604");
        let md20 = m2_format::parse_chunks(&bytes).unwrap().md20;
        let hull = m2_collision::parse_collision_mesh(md20).unwrap().unwrap();
        let normals = m2_collision::parse_collision_normals(md20).unwrap();
        let center = Vec3::new(-5.0, 0.0, 0.0);
        let faces: Vec<_> = crate::terrain::doodad_collision::collision_triangles(&hull)
            .into_iter()
            .map(|face| face.map(|point| center + point * scale))
            .collect();
        let tile = |faces: &[[Vec3; 3]]| {
            LosTile::build(
                32,
                32,
                faces.iter().flatten().copied().collect(),
                (0..faces.len() as u32)
                    .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
                    .collect(),
            )
        };
        let floor_faces: Vec<_> = faces
            .iter()
            .zip(normals)
            .filter_map(|(face, normal)| {
                (normal[2] >= shared::ground::min_walkable_normal_y()).then_some(*face)
            })
            .collect();
        let mut terrain = ledge_terrain(0.0);
        let table_floor = Arc::new(tile(&floor_faces));
        if !legacy_floor_query {
            terrain
                .parsed_tiles
                .get_mut(&(32, 32))
                .unwrap()
                .m2_floors
                .push((PathBuf::from("inntable.los"), table_floor.clone()));
        }
        let wall_tile = tile(&faces);
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|origin, direction, length| {
                wall_tile
                    .first_hit(origin, origin + direction * length)
                    .map(|fraction| fraction * length)
            },
            step_wall_blocked: &|from, to, top| {
                game_engine_core::step_clearance::step_wall_blocked(
                    &faces,
                    from,
                    to,
                    top,
                    shared::ground::min_walkable_normal_y(),
                )
            },
            // Counterfactual control: inject the same authored table support with the old
            // 1.6 yd upper reach. Real M2 floor and live GO queries both produce Surface::M2.
            game_object_floor: &|feet, _| {
                if legacy_floor_query {
                    table_floor.floor_height(feet)
                } else {
                    None
                }
            },
        };
        let general_floor = ground.collision_floor(center).unwrap();
        assert!((general_floor - 1.127809 * scale).abs() < 0.001);
        assert!(
            matches!(ground.probe_non_grounded_movement(center), GroundState::Supported(height) if (height - general_floor).abs() < 0.001)
        );
        let mut movement = PlayerMovement::default();
        let mut feet = center - Vec3::X * (3.0 * direction);
        assert!(
            matches!(ground.probe(feet), GroundState::Supported(height) if height.abs() < 0.001)
        );
        (0..70)
            .map(|_| {
                feet = movement.predict(
                    feet,
                    MovementFrame {
                        direction: [direction, 0.0, 0.0],
                        speed: shared::movement::WALK_SPEED,
                        vertical: 0.0,
                    },
                    false,
                    &ground,
                    &mut |_, to, _| to,
                    LEDGE_FRAME_SECONDS,
                );
                feet
            })
            .collect()
    }

    #[test]
    fn human_inn_table_blocks_grounded_walking() {
        // Exact authored X edges are -1.0191958 and +1.035378 relative to center -5.
        for (direction, stop_x) in [(1.0, -6.0691958), (-1.0, -3.914622)] {
            let trace = walk_into_inn_table(1.0, direction, false);
            eprintln!(
                "human inn table {direction} trace (x,z): {:?}",
                trace.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>()
            );
            let final_feet = trace.last().unwrap();
            assert!(
                (final_feet.x - stop_x).abs() < 0.001,
                "did not stop at table edge: {final_feet}"
            );
            assert!(
                trace.iter().all(|feet| feet.y.abs() < 0.001),
                "walked onto table: {trace:?}"
            );
        }
    }

    #[test]
    fn human_inn_table_legacy_floor_query_reproduces_snap() {
        let trace = walk_into_inn_table(1.0, 1.0, true);
        eprintln!(
            "legacy 1.6 yd floor query trace (x,z): {:?}",
            trace.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>()
        );
        let final_feet = trace.last().unwrap();
        assert!(
            final_feet.x > -5.2,
            "legacy control did not reach table: {final_feet}"
        );
        assert!(
            (final_feet.y - 1.127809).abs() < 0.001,
            "legacy control did not lift: {final_feet}"
        );
    }

    #[test]
    fn human_inn_table_scaled_to_low_step_remains_climbable() {
        let trace = walk_into_inn_table(0.7, 1.0, false);
        let final_feet = trace.last().unwrap();
        assert!(final_feet.x > -5.2, "low step blocked: {final_feet}");
        assert!(
            (final_feet.y - 1.127809 * 0.7).abs() < 0.001,
            "not on step: {final_feet}"
        );
    }

    const LEDGE_FRAME_SECONDS: f32 = 1.0 / 60.0;
    const LEDGE_HEIGHT_TOLERANCE: f32 = 0.001;

    /// Start with the trailing edge of the footprint on the upper triangle. The first
    /// running frame clears it and lands over the lower triangle's column.
    fn ledge_frames(upper_y: f32, jump: bool, count: usize) -> Vec<Vec3> {
        use crate::gameplay::{MovementFrame, PlayerMovement};
        let terrain = ledge_terrain(upper_y);
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let mut movement = PlayerMovement::default();
        let mut feet = Vec3::new(-9.65, upper_y, 0.0);
        let GroundState::Supported(support) = ground.probe(feet) else {
            panic!("no initial support under {feet}");
        };
        assert!((support - upper_y).abs() < LEDGE_HEIGHT_TOLERANCE);
        (0..count)
            .map(|index| {
                let frame = MovementFrame {
                    direction: [1.0, 0.0, 0.0],
                    speed: shared::movement::RUN_SPEED,
                    vertical: 0.0,
                };
                feet = movement.predict(
                    feet,
                    frame,
                    jump && index == 0,
                    &ground,
                    &mut |_, to, _| to,
                    LEDGE_FRAME_SECONDS,
                );
                feet
            })
            .collect()
    }

    #[test]
    fn walking_off_a_ledge_follows_gravity_to_the_lower_floor() {
        use shared::movement::GRAVITY;
        // 2 yd acceptance, and a fence-sized drop inside the old 1.6 yd snap reach.
        for drop in [2.0, 1.35] {
            let frames = ledge_frames(drop, false, 36);
            let mut previous_y = drop;
            let mut airborne_frames = 0;
            for (index, feet) in frames.iter().enumerate() {
                assert!(feet.x > -9.6, "movement stopped at the ledge: {feet}");
                assert!(
                    feet.y <= previous_y + LEDGE_HEIGHT_TOLERANCE,
                    "rise in walk-off: {feet}"
                );
                let time = (index + 1) as f32 * LEDGE_FRAME_SECONDS;
                let displacement = 0.5 * GRAVITY * time * (time + LEDGE_FRAME_SECONDS);
                let expected = (drop - displacement).max(0.0);
                assert!(
                    (feet.y - expected).abs() < LEDGE_HEIGHT_TOLERANCE,
                    "frame {index}: {feet}"
                );
                airborne_frames += usize::from(feet.y > LEDGE_HEIGHT_TOLERANCE);
                previous_y = feet.y;
            }
            assert!(airborne_frames > 20);
            assert!(previous_y.abs() < LEDGE_HEIGHT_TOLERANCE);
        }
    }

    #[test]
    fn a_small_stair_still_steps_down_without_falling() {
        let frames = ledge_frames(0.45, false, 4);
        assert!(frames[0].x > -9.6);
        assert!(
            frames
                .iter()
                .all(|feet| feet.y.abs() < LEDGE_HEIGHT_TOLERANCE),
            "{frames:?}"
        );
    }

    #[test]
    fn jumping_on_the_edge_frame_launches_from_the_upper_floor() {
        use shared::movement::{GRAVITY, JUMP_IMPULSE};
        let upper_y = 0.45;
        let frames = ledge_frames(upper_y, true, 54);
        let time = LEDGE_FRAME_SECONDS;
        let first_y = upper_y + (JUMP_IMPULSE - GRAVITY * time) * time;
        assert!(
            (frames[0].y - first_y).abs() < LEDGE_HEIGHT_TOLERANCE,
            "{frames:?}"
        );
        assert!(frames[24].y > upper_y + 1.4);
        assert!(
            frames[49].y > LEDGE_HEIGHT_TOLERANCE,
            "snap before floor contact"
        );
        assert!(frames.last().unwrap().y.abs() < LEDGE_HEIGHT_TOLERANCE);
    }

    fn load_floor_map(map: &str, tile: (u32, u32)) -> StreamedTerrain {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut terrain = StreamedTerrain::new(data_root);
        terrain.request_map(map.into(), tile).unwrap();
        let deadline = Instant::now() + Duration::from_secs(90);
        while !terrain.parsed_tiles.contains_key(&tile) {
            terrain.poll().expect("terrain worker alive");
            assert!(
                Instant::now() < deadline,
                "{map}: {:?}",
                terrain
                    .state()
                    .failures
                    .iter()
                    .map(|f| &f.error)
                    .collect::<Vec<_>>()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        terrain
    }

    fn stand_and_walk(terrain: &StreamedTerrain, start: Vec3, expected_height: f32, distance: f32) {
        let ground = TerrainGround {
            terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        match ground.probe(start) {
            GroundState::Supported(height) => {
                assert!((height - expected_height).abs() < 1.0, "M2 floor: {height}")
            }
            other => panic!("M2 floor unsupported: {other:?}"),
        }
        let mut movement = crate::gameplay::PlayerMovement::default();
        let mut feet = start;
        for _ in 0..300 {
            feet = movement.predict(
                feet,
                crate::gameplay::MovementFrame {
                    direction: [0.0; 3],
                    speed: 0.0,
                    vertical: 0.0,
                },
                false,
                &ground,
                &mut |_, to, _| to,
                1.0 / 60.0,
            );
        }
        assert!(
            (feet.y - expected_height).abs() < 1.0,
            "fell while standing: {feet}"
        );
        for _ in 0..60 {
            let frame = crate::gameplay::MovementFrame {
                direction: [1.0, 0.0, 0.0],
                speed: distance,
                vertical: 0.0,
            };
            feet = movement.predict(feet, frame, false, &ground, &mut |_, to, _| to, 1.0 / 60.0);
        }
        assert!(feet.x > start.x + distance * 0.9, "failed to walk: {feet}");
        assert!(
            (feet.y - expected_height).abs() < 2.0,
            "fell while walking: {feet}"
        );
    }

    #[test]
    fn arena_cage_authored_live_trapdoor_supports_walk_then_opens_into_a_drop() {
        use std::cell::Cell;
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/models");
        let model = game_engine_core::m2::parse_model(
            &std::fs::read(data.join("6339134.m2")).unwrap(),
            &std::fs::read(data.join("6339702.skin")).unwrap(),
        )
        .unwrap();
        // TDB1210 entry505683/guid30001717, display99831, exact source transform.
        let transform = glam::Affine3A::from_scale_rotation_translation(
            Vec3::ONE,
            glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::new(443.59, -24.8806, -321.262),
        );
        let faces = crate::terrain::doodad_collision::collision_triangles(
            model.collision.as_ref().unwrap(),
        );
        let vertices: Vec<_> = faces
            .iter()
            .flatten()
            .map(|point| transform.transform_point3(*point))
            .collect();
        let triangles = (0..faces.len() as u32)
            .map(|index| [index * 3, index * 3 + 1, index * 3 + 2])
            .collect();
        let tile = shared::los::LosTile::build(32, 31, vertices, triangles);
        let start = Vec3::new(443.59, -24.5936, -321.262);
        let terrain = load_floor_map("2759", bevy_to_tile_coords(start.x, start.z));
        let closed = Cell::new(true);
        let live_floor = |feet, up_height| {
            if closed.get() {
                tile.floor_height_with_up_height(feet, up_height)
            } else {
                None
            }
        };
        assert!(
            live_floor(Vec3::new(443.59, -24.5936, -321.262), PLAYER_STEP_UP_HEIGHT).is_some(),
            "authored dedicated collision supplies a floor"
        );
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &live_floor,
        };
        let mut movement = crate::gameplay::PlayerMovement::default();
        let mut feet = start;
        for _ in 0..60 {
            feet = movement.predict(
                feet,
                crate::gameplay::MovementFrame {
                    direction: [0.0, 0.0, -1.0],
                    speed: 2.0,
                    vertical: 0.0,
                },
                false,
                &ground,
                &mut |_, to, _| to,
                1.0 / 60.0,
            );
        }
        assert!(
            feet.y > -30.0,
            "closed authored trapdoor must support the player: {feet}"
        );
        closed.set(false);
        for _ in 0..120 {
            feet = movement.predict(
                feet,
                crate::gameplay::MovementFrame {
                    direction: [0.0; 3],
                    speed: 0.0,
                    vertical: 0.0,
                },
                false,
                &ground,
                &mut |_, to, _| to,
                1.0 / 60.0,
            );
        }
        assert!(
            feet.y < -30.0,
            "opening removes only the live floor; gravity reaches the arena: {feet}"
        );
    }

    #[test]
    fn m2_floor_eots_real_start_stands_and_walks_before_render_spawns() {
        let terrain = load_floor_map("NetherstormBG", (29, 27));
        stand_and_walk(&terrain, Vec3::new(2523.76, 1247.7, -1596.13), 1247.7, 3.0);
    }

    #[test]
    fn m2_floor_northshire_stonepyre_stands_and_walks_before_render_spawns() {
        let terrain = load_floor_map("Azeroth", (32, 48));
        stand_and_walk(&terrain, Vec3::new(-8922.681, 87.57, 139.566), 87.57, 0.8);
    }

    #[test]
    fn parsed_tiles_hold_each_m2_los_file_once_and_cover_every_neighbourhood() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut terrain = StreamedTerrain::new(data_root.clone());
        terrain.request_map("Azeroth".into(), (32, 48)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(240);
        loop {
            terrain.poll().expect("terrain worker alive");
            let state = terrain.state();
            if !state.pending_map
                && state.pending_tiles.is_empty()
                && !state.parsed_tiles.is_empty()
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "Azeroth (32, 48) square never parsed"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(terrain.parsed_tiles.len() > 1, "neighbouring tiles parsed");
        for directory in ["m2", "m2-solid"] {
            let held: Vec<&PathBuf> = terrain
                .parsed_tiles
                .values()
                .flat_map(|tile| tile.m2_floors.iter().chain(&tile.m2_solids))
                .map(|(path, _)| path)
                .filter(|path| path.parent().is_some_and(|dir| dir.ends_with(directory)))
                .collect();
            let unique: std::collections::BTreeSet<&PathBuf> = held.iter().copied().collect();
            assert_eq!(
                held.len(),
                unique.len(),
                "{directory}: a LOS file is held twice"
            );
            let dir = data_root.join(format!("los/0/{directory}"));
            let neighbourhoods: std::collections::BTreeSet<PathBuf> = terrain
                .parsed_tiles
                .keys()
                .flat_map(|&(row, col)| {
                    (row - 1..=row + 1).flat_map(move |r| (col - 1..=col + 1).map(move |c| (r, c)))
                })
                .map(|tile| dir.join(shared::los::tile_file_name(tile)))
                .filter(|path| path.is_file())
                .collect();
            assert!(
                !neighbourhoods.is_empty(),
                "{directory}: the square has M2 LOS files"
            );
            assert_eq!(
                unique
                    .into_iter()
                    .cloned()
                    .collect::<std::collections::BTreeSet<_>>(),
                neighbourhoods,
                "{directory}: every neighbourhood file is held"
            );
        }
    }

    #[test]
    fn footprint_floors_sample_the_same_floor_as_all_collision() {
        let terrain = load_floor_map("Azeroth", (32, 48));
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        // The Northshire stonepyre's M2 floor and every WMO placed on the tile.
        let centres: Vec<Vec2> = std::iter::once(Vec2::new(-8922.681, 139.566))
            .chain(
                terrain.parsed_tiles[&(32, 48)]
                    .wmo_floors
                    .iter()
                    .map(|(_, wmo)| {
                        let origin = wmo.world_from_local().translation;
                        Vec2::new(origin.x, origin.z)
                    }),
            )
            .collect();
        assert!(centres.len() > 1, "the tile places WMOs");
        let mut off_terrain = 0;
        for centre in centres {
            let half = Vec2::splat(6.0);
            let footprint = ground.footprint_floors(centre - half, centre + half);
            for step_x in 0..=48 {
                for step_z in 0..=48 {
                    let x = centre.x - half.x + step_x as f32 * 0.25;
                    let z = centre.y - half.y + step_z as f32 * 0.25;
                    let Some(height) = terrain.height_at(x, z) else {
                        continue;
                    };
                    let point = Vec3::new(x, height + 1.0, z);
                    let all = ground.collision_floor(point);
                    assert_eq!(
                        ground
                            .collision_floor_in(&footprint, point)
                            .map(f32::to_bits),
                        all.map(f32::to_bits),
                        "{point}"
                    );
                    off_terrain += usize::from(all.is_some_and(|floor| floor != height));
                }
            }
        }
        assert!(
            off_terrain > 100,
            "{off_terrain} columns stand on WMO or M2 floors"
        );
    }

    #[test]
    fn stockade_worker_floor_support_respects_bounds_and_reset() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut terrain = StreamedTerrain::new(data_root.clone());
        // (103, 76) is inside Jail18, under barrel01.m2 (FDID 199563), MODD 523
        // of WMO 108631's selected/default set 0. Keep the bare WMO floor probe
        // off its authored collision hull, whose top is -33.924946.
        let inside = Vec3::new(104.5, -34.5, -77.3);
        let barrel = Vec3::new(103.0, -34.5, -76.0);
        assert_eq!(
            TerrainGround {
                terrain: &terrain,
                walls: &|_, _, _| None,
                step_wall_blocked: &|_, _, _| false,
                game_object_floor: &|_, _| None,
            }
            .probe(inside),
            GroundState::Unloaded
        );
        terrain
            .request_map("stormwindjail".into(), (32, 32))
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        while terrain.state().pending_map {
            terrain.poll().expect("Stockade worker alive");
            assert!(
                Instant::now() < deadline,
                "Stockade worker timed out: {:?}",
                terrain.state().map_error
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            terrain.state().map_error.is_none(),
            "{:?}",
            terrain.state().map_error
        );
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        match ground.probe(inside) {
            GroundState::Supported(height) => assert!((height + 34.9).abs() < 0.2, "{height}"),
            other => panic!("Stockade floor unsupported: {other:?}"),
        }
        match ground.probe(barrel) {
            GroundState::Supported(height) => {
                assert!((height + 33.924946).abs() < 0.01, "{height}")
            }
            other => panic!("Stockade barrel floor unsupported: {other:?}"),
        }
        // These columns have no terrain, WMO or M2 face with the full bake.
        for (x, y) in [(97.0, 76.0), (99.0, 77.0), (101.0, 78.0), (74.0, -16.0)] {
            for z in [-40.0, -35.0, -30.0, -26.0, -20.0, -10.0, 0.0, 10.0] {
                assert_eq!(
                    ground.probe(Vec3::new(x, z, -y)),
                    GroundState::Unsupported,
                    "({x}, {y}, {z})"
                );
            }
        }
        terrain.reset().unwrap();
        assert_eq!(
            TerrainGround {
                terrain: &terrain,
                walls: &|_, _, _| None,
                step_wall_blocked: &|_, _, _| false,
                game_object_floor: &|_, _| None,
            }
            .probe(inside),
            GroundState::Unloaded
        );
    }

    /// Stormwind's Stockade entrance (`sw_magicdistrict` 321999 on azeroth_30_48): the room
    /// floor at 97.63 and the stairwell down to the Stockade door are WMO floors, over flat
    /// terrain at 86.21. They are ground as soon as the tile is parsed, before any WMO node
    /// of the tile is spawned (the in-world object queue takes minutes).
    #[test]
    fn stockade_entrance_ground_is_the_placed_wmo_floor_and_stairs() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut terrain = StreamedTerrain::new(data_root.clone());
        terrain.request_map("azeroth".into(), (30, 48)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        while !terrain.parsed_tiles.contains_key(&(30, 48)) {
            terrain.poll().expect("terrain worker alive");
            assert!(
                Instant::now() < deadline,
                "azeroth_30_48 timed out: {:?}",
                terrain.state().map_error
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        // Where the server stood the player: WoW (-8785.926, 820.665, 97.652).
        let room = Vec3::new(-8785.926, 97.652, -820.665);
        match ground.probe(room) {
            GroundState::Supported(height) => assert!((height - 97.63).abs() < 0.05, "{height}"),
            other => panic!("room floor unsupported: {other:?}"),
        }
        // The Stockade exit arrival (world_safe_locs 3618) on the doorway floor at 88.
        match ground.probe(Vec3::new(-8766.11, 88.0, -845.5)) {
            GroundState::Supported(height) => assert!((height - 88.0).abs() < 0.3, "{height}"),
            other => panic!("doorway floor unsupported: {other:?}"),
        }
        // Run east down the stairwell from its top step (WoW y 836) for two seconds.
        let mut movement = crate::gameplay::PlayerMovement::default();
        let mut feet = Vec3::new(-8786.0, 96.1, -836.0);
        let mut lowest = feet.y;
        for _ in 0..120 {
            let frame = crate::gameplay::MovementFrame {
                direction: [1.0, 0.0, 0.0],
                speed: shared::movement::RUN_SPEED,
                vertical: 0.0,
            };
            feet = movement.predict(feet, frame, false, &ground, &mut |_, to, _| to, 1.0 / 60.0);
            lowest = lowest.min(feet.y);
        }
        assert!(feet.x > -8773.0, "{feet}");
        assert!(
            (90.5..92.5).contains(&feet.y),
            "not on the lower steps: {feet}"
        );
        assert!(lowest > 90.5, "fell below the stairs: {lowest}");
    }
}
