//! ADT `_obj` doodads and WMOs as native nodes (original `terrain_objects.rs`),
//! spawned in selection order within a per-frame time budget.

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VisibleSurfaceSample {
    pub(crate) height: f32,
    pub(crate) normal: Option<glam::Vec3>,
}

#[cfg(test)]
#[path = "object_product_tests.rs"]
mod product_tests;

#[cfg(test)]
mod surface_cell_tests {
    use super::{SURFACE_CELL_YARDS, surface_cell};

    /// A placement is indexed in every cell its bounds cover, so the cell of any point
    /// inside those bounds is one of them: the column query finds the placement again.
    #[test]
    fn a_point_inside_a_box_reads_one_of_the_cells_the_box_covers() {
        let boxes = [
            (-1.0, 1.0),
            (-8.0, 8.0),
            (-8.1, 8.1),
            (-100.0, -99.5),
            (16.0, 16.5),
            (-4.0, 12.0),
        ];
        let points = [
            -8.0, -4.0, -0.5, 0.0, 0.4, 7.99, 8.0, 8.01, 12.0, 15.99, 16.0, -99.75, -100.0,
        ];
        for (min, max) in boxes {
            let cells = surface_cell(min)..=surface_cell(max);
            for point in points {
                if point < min || point > max {
                    continue;
                }
                assert!(
                    cells.contains(&surface_cell(point)),
                    "{point} in {min}..{max} is outside {cells:?}"
                );
            }
        }
        assert_eq!(surface_cell(0.0), 0);
        assert_eq!(surface_cell(SURFACE_CELL_YARDS), 1);
        assert_eq!(surface_cell(-0.001), -1);
        assert_eq!(surface_cell(-SURFACE_CELL_YARDS), -1);
        assert_eq!(surface_cell(-SURFACE_CELL_YARDS - 0.001), -2);
    }
}

#[cfg(test)]
mod emitter_frustum_tests {
    use super::*;

    const Y_HALF_EXTENT: f32 = 4.0;

    fn box_frustum(x_min: f32, x_max: f32, z_min: f32, z_max: f32) -> Vec<HalfSpace> {
        vec![
            HalfSpace {
                normal: Vec3::X,
                d: -x_min,
            },
            HalfSpace {
                normal: Vec3::NEG_X,
                d: x_max,
            },
            HalfSpace {
                normal: Vec3::Y,
                d: Y_HALF_EXTENT,
            },
            HalfSpace {
                normal: Vec3::NEG_Y,
                d: Y_HALF_EXTENT,
            },
            HalfSpace {
                normal: Vec3::Z,
                d: -z_min,
            },
            HalfSpace {
                normal: Vec3::NEG_Z,
                d: z_max,
            },
        ]
    }

    fn placements() -> Vec<SceneryDistance> {
        (0..25)
            .map(|index| {
                let x = (index % 5) as f32 * 6.0 - 12.0;
                let z = (index / 5) as f32 * 7.0 - 30.0;
                let half_extent = 0.5 + (index % 3) as f32 * 0.25;
                let half = Vec3::splat(half_extent);
                SceneryDistance::new(
                    -half,
                    half,
                    Affine3A::from_translation(Vec3::new(x, 0.0, z)),
                )
            })
            .collect()
    }

    #[test]
    fn cached_emitter_frustum_field_dump_matches_fresh_checks() {
        let scenery = placements();
        let frustums = [
            box_frustum(-15.0, 0.0, -32.0, -4.0),
            box_frustum(0.0, 15.0, -32.0, -4.0),
            box_frustum(-8.0, 8.0, -12.0, 10.0),
        ];
        let mut frustum_cache = ParticleFrustumCache::default();
        let mut visibility_cache = vec![None; scenery.len()];

        for (view_index, frustum) in frustums.iter().enumerate() {
            for frame_index in 0..2 {
                let frustum_changed = frustum_cache.update_frustum(frustum);
                assert_eq!(frustum_changed, frame_index == 0);
                let opacity_phase = view_index * 2 + frame_index;
                let cached_field_dump: Vec<u8> = scenery
                    .iter()
                    .zip(&mut visibility_cache)
                    .enumerate()
                    .map(|(index, (placement, cached))| {
                        let frustum_visible = cached_emitter_frustum_visibility(
                            placement,
                            frustum,
                            frustum_changed,
                            cached,
                        );
                        let opacity = if (index + opacity_phase) % 4 == 0 {
                            0.0
                        } else {
                            0.5
                        };
                        u8::from(opacity > 0.0 && frustum_visible)
                    })
                    .collect();
                let fresh_field_dump: Vec<u8> = scenery
                    .iter()
                    .enumerate()
                    .map(|(index, placement)| {
                        let opacity = if (index + opacity_phase) % 4 == 0 {
                            0.0
                        } else {
                            0.5
                        };
                        u8::from(opacity > 0.0 && placement.box_in_frustum(frustum))
                    })
                    .collect();

                assert_eq!(
                    cached_field_dump, fresh_field_dump,
                    "view {view_index}, frame {frame_index}"
                );
            }
        }

        let new_placement = SceneryDistance::new(
            Vec3::splat(-1.0),
            Vec3::splat(1.0),
            Affine3A::from_translation(Vec3::new(3.0, 0.0, -15.0)),
        );
        let current_frustum = frustums.last().expect("test frustum");
        let frustum_changed = frustum_cache.update_frustum(current_frustum);
        assert!(!frustum_changed);
        let mut new_visibility = None;
        let cached = cached_emitter_frustum_visibility(
            &new_placement,
            current_frustum,
            frustum_changed,
            &mut new_visibility,
        );
        assert_eq!(cached, new_placement.box_in_frustum(current_frustum));
    }
}

type OutdoorVisibility<'a> = (Option<&'a [Vec<HalfSpace>]>, &'a [(Vec3, Vec3)]);

use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use game_engine_core::{
    adt::{DoodadPlacement, WmoPlacement},
    asset::wmo_format::fog::{WmoFogBlend, WmoFogVolume},
    asset_loader::{AssetLoader, Priority},
    asset_product::AssetProduct,
    campsite_object_data::{
        campsite_doodad_placement, doodad_position, placement_position, wmo_bounds,
    },
    wmo::{WmoDoodad, WmoDoodadModel},
};
use glam::{Affine3A, Vec3};
use godot::{
    classes::{
        ConcavePolygonShape3D, MeshInstance3D, Node3D, geometry_instance_3d::ShadowCastingSetting,
    },
    prelude::*,
};
use osso_asset_resolver::CascListfileResolver;

use crate::{
    animation::{
        WowAnimationPlayer,
        lod::{AnimationLod, DeferredClock},
    },
    assets::{
        build_model,
        creature::{
            CachedModel, DecodedTextures, authored_model_resolver, cache_model_textures,
            cache_wmo_texture, decode_new_textures, decode_unpublished_textures, load_model_files,
            local_resolver, model_asset_root, publish_decoded_texture, wmo_resolver,
        },
        uv_animation::WowMaterialAnimation,
    },
    lighting::TerrainLight,
    particles::{ModelParticles, ParticlePools, PlacedParticles, view_basis},
    terrain::{
        doodad_collision, scenery::SceneryDistance, scenery_index::SceneryIndex,
        streaming::StreamedTerrain, wmo_liquid::WmoLiquids,
    },
    wmo::{
        assets::{LitDoodad, NativeWmoAsset, ShadowGroups, wmo_fog_volume},
        doodad_light::bind_doodad_light,
        portals::{HalfSpace, WmoPortals},
        scene::{MERGED_GROUPS_META, WmoBuild},
    },
    world_models::bind_visual_light,
};

type Tile = (u32, u32);

/// Which authored objects a scene shows, and in which tile order.
pub(crate) trait ObjectSelection {
    /// Parsed tiles to spawn from, in order; empty while prerequisites load.
    fn tiles(&self, terrain: &StreamedTerrain) -> Vec<Tile>;
    /// `model` resolves the doodad's model path, which can query the listfile cache:
    /// call it only when the decision needs the path.
    fn doodad(
        &self,
        doodad: &DoodadPlacement,
        model: impl FnOnce() -> Option<String>,
        tile: Tile,
    ) -> bool;
    fn wmo(&self, wmo: &WmoPlacement, tile: Tile) -> bool;
}

/// The in-world selection: every placement of every parsed tile.
pub(crate) struct AllObjects;

impl ObjectSelection for AllObjects {
    fn tiles(&self, terrain: &StreamedTerrain) -> Vec<Tile> {
        terrain.parsed_tiles.keys().copied().collect()
    }

    fn doodad(&self, _: &DoodadPlacement, _: impl FnOnce() -> Option<String>, _: Tile) -> bool {
        true
    }

    fn wmo(&self, _: &WmoPlacement, _: Tile) -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Pending {
    Doodad(Tile, usize),
    Wmo(Tile, usize),
    /// MODD doodad `usize` of the spawned WMO with this unique ID.
    WmoDoodad(u32, usize),
}

struct ParsedModel {
    path: GString,
    model: Arc<CachedModel>,
    particles: Option<std::rc::Rc<ModelParticles>>,
    /// Camera collision shape, when the model has collision faces.
    collision: Option<Gd<ConcavePolygonShape3D>>,
}

/// A file set a worker loads for placements: an M2 model or a WMO root and its groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ObjectAsset {
    Model(AssetProduct, u32),
    Wmo(AssetProduct, u32),
}

/// A worker's result: parsed files and the textures it decoded.
enum LoadedAsset {
    Model(Arc<CachedModel>, DecodedTextures),
    Wmo(Arc<NativeWmoAsset>, DecodedTextures),
}

/// Two workers: one cold extraction does not hold up the next model.
const WORKERS: usize = 2;

/// Cell size of the doodad index that answers visible-surface column queries: one cell
/// holds a handful of placements, so a query tests those instead of every doodad.
const SURFACE_CELL_YARDS: f32 = 8.0;

/// Model roots are Node3D; only rendered mesh children have a visible surface to index.
fn has_render_geometry(root: &Gd<Node3D>) -> bool {
    root.find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .recursive(true)
        .done()
        .iter_shared()
        .filter_map(|node| node.try_cast::<MeshInstance3D>().ok())
        .any(|mesh| {
            mesh.get_mesh()
                .is_some_and(|resource| resource.get_surface_count() > 0)
        })
}

/// Worker: extract and parse `asset` and decode the textures it draws with.
fn load_asset(data_root: &Path, asset: ObjectAsset) -> Result<LoadedAsset, String> {
    let _span = crate::profile::span(|| format!("objects.worker {asset:?}"));
    match asset {
        ObjectAsset::Model(product, fdid) => {
            let resolver = authored_model_resolver(data_root, product, fdid)?;
            let cached = load_model_files(&resolver, data_root, fdid)?;
            let fdids = cache_model_textures(&resolver, data_root, &[0; 3], &cached.model)?;
            let textures = decode_new_textures(model_asset_root(&cached)?, &fdids)?;
            Ok(LoadedAsset::Model(cached, textures))
        }
        ObjectAsset::Wmo(product, fdid) => {
            let resolver = wmo_resolver(data_root, product, fdid)?;
            let asset = crate::wmo::assets::read_wmo_with_product(
                &resolver,
                data_root,
                fdid,
                Some(product),
            )?;
            let fdids = crate::wmo::scene::texture_fdids(&asset);
            let addresses = fdids
                .into_iter()
                .map(|fdid| {
                    cache_wmo_texture(
                        data_root,
                        game_engine_core::asset_product::AssetTexture { product, fdid },
                    )
                })
                .collect::<Result<Vec<_>, String>>()?;
            let textures = decode_unpublished_textures(addresses)?;
            Ok(LoadedAsset::Wmo(Arc::new(asset), textures))
        }
    }
}

/// A built doodad node, its M2 header render box in engine axes, and its emitters.
struct BuiltDoodad {
    node: Gd<Node3D>,
    render_box: (Vec3, Vec3),
    rigid_without_attachments: bool,
    particles: Option<std::rc::Rc<ModelParticles>>,
    ribbons: Option<Arc<CachedModel>>,
}

/// A WMO placement whose node is being built over frames.
struct WmoSpawn {
    tile: Tile,
    /// The placement's index in the tile's MODF.
    index: usize,
    asset: Arc<NativeWmoAsset>,
    resolver: Arc<CascListfileResolver>,
    product: AssetProduct,
    doodad_sets: Vec<u16>,
    build: WmoBuild,
    /// Every batch is built.
    built: bool,
    /// The build ran out of budget at least once: a WMO this large is placed (liquids,
    /// culling, attach; up to ~10 ms) at the start of the next frame's budget instead of
    /// past this one's. Smaller WMOs place in the same frame.
    spans_frames: bool,
    /// `WMO_MODEL_META` for the placed root.
    model: String,
}

/// A spawned WMO node and the doodads it still places as children.
struct WmoDoodads {
    node: Gd<Node3D>,
    doodads: Vec<LitDoodad>,
    /// Doodads not yet spawned or failed; they may finish out of order as their
    /// models load.
    remaining: usize,
    /// Index of the WMO in `TerrainObjects::wmos`.
    culled: usize,
}

/// A spawned doodad, the retail distance it is drawn to, and its animation. Once the
/// in-world cull drives it, the animation advances only on the frames its animation
/// LOD samples; other scenes leave it processing every frame.
struct CulledDoodad {
    node: Gd<Node3D>,
    scenery: SceneryDistance,
    opacity: f32,
    farm_opacity: f32,
    fade: crate::assets::material::SceneryFade,
    unique_id: u32,
    bones: Option<Gd<WowAnimationPlayer>>,
    materials: Option<Gd<WowMaterialAnimation>>,
    lod: AnimationLod,
    clock: DeferredClock,
    driven: bool,
    /// A WMO doodad's portal-culled WMO and the groups whose MODR references it.
    wmo_groups: Option<(usize, Vec<u16>)>,
    /// Only rigid models without attachments, animation or particles have bounds
    /// sufficient to reject all of their visible geometry.
    portal_cull_safe: bool,
    /// Particle emitters, when the model has any and particle effects are on.
    particles: Option<PlacedParticles>,
    ribbons: Option<crate::ribbons::PlacedRibbons>,
    /// Frustum visibility of the fixed world box used by particle and ribbon updates.
    emitter_frustum_visible: Option<bool>,
    /// Hidden whatever its distance: a survival tree felled in its place.
    suppressed: bool,
}

/// Exact inputs to admission and animation LOD, not to the animation clock.
struct DoodadView {
    camera: Vec3,
    frustum: Vec<HalfSpace>,
    shadow_radius: f32,
}

impl DoodadView {
    fn matches(&self, camera: Vec3, frustum: &[HalfSpace], shadow_radius: f32) -> bool {
        self.camera == camera
            && self.frustum.as_slice() == frustum
            && self.shadow_radius == shadow_radius
    }
}

#[derive(Default)]
struct ParticleFrustumCache {
    planes: Option<Vec<HalfSpace>>,
}

impl ParticleFrustumCache {
    fn update_frustum(&mut self, frustum: &[HalfSpace]) -> bool {
        if self.planes.as_deref() == Some(frustum) {
            return false;
        }
        self.planes = Some(frustum.to_vec());
        true
    }
}

fn cached_emitter_frustum_visibility(
    scenery: &SceneryDistance,
    frustum: &[HalfSpace],
    frustum_changed: bool,
    cached_visibility: &mut Option<bool>,
) -> bool {
    if !frustum_changed && let Some(visible) = *cached_visibility {
        return visible;
    }
    let visible = scenery.box_in_frustum(frustum);
    *cached_visibility = Some(visible);
    visible
}

impl CulledDoodad {
    fn new(
        node: Gd<Node3D>,
        scenery: SceneryDistance,
        unique_id: u32,
        wmo_groups: Option<(usize, Vec<u16>)>,
        light_bound: bool,
        portal_cull_safe: bool,
    ) -> Self {
        Self {
            // A model whose tracks are all constant keeps its first sample and is never
            // advanced; it has no material animation (`WowMaterialAnimation::from_batches`).
            bones: node
                .try_get_node_as::<WowAnimationPlayer>("M2Animation")
                .filter(|bones| bones.bind().animates()),
            materials: node.try_get_node_as::<WowMaterialAnimation>("M2MaterialAnimation"),
            fade: crate::assets::material::SceneryFade::from_model(&node, light_bound),
            node,
            scenery,
            opacity: 1.0,
            farm_opacity: 1.0,
            unique_id,
            lod: AnimationLod::Frozen,
            clock: DeferredClock::default(),
            driven: false,
            wmo_groups,
            portal_cull_safe,
            particles: None,
            ribbons: None,
            emitter_frustum_visible: None,
            suppressed: false,
        }
    }

    /// Stops the animation nodes' own processing. Godot enables processing of a node
    /// that implements `_process` when it becomes ready, so this runs after spawn.
    fn take_over_processing(&mut self) {
        self.driven = true;
        if let Some(bones) = &mut self.bones {
            bones.set_process(false);
        }
        if let Some(materials) = &mut self.materials {
            materials.set_process(false);
        }
    }

    /// Whether a group referencing this WMO doodad was drawn by the last portal cull;
    /// always for ADT doodads and WMOs without portal culling.
    fn group_drawn(&self, wmos: &[CulledWmo]) -> bool {
        self.wmo_groups
            .as_ref()
            .is_none_or(|(wmo, groups)| wmos[*wmo].draws_any(groups))
    }

    /// Retail distance fade: hidden at opacity 0, blended while fading. A WMO
    /// doodad whose groups are all portal-culled is not drawn. Shadows are cast only
    /// within `shadow_radius` of `camera`.
    fn fade(&mut self, camera: Vec3, group_drawn: bool, shadow_radius: f32) {
        self.fade
            .set_shadow_admitted(self.scenery.within(camera, shadow_radius));
        let opacity = if group_drawn && !self.suppressed {
            self.scenery.opacity(camera)
        } else {
            0.0
        };
        if opacity == self.opacity {
            return;
        }
        let shown = opacity > 0.0;
        if shown != (self.opacity > 0.0) {
            self.node.set_visible(shown);
        }
        self.opacity = opacity;
        self.apply_opacity();
    }

    fn apply_opacity(&mut self) {
        if self.opacity <= 0.0 {
            return;
        }
        if self.farm_opacity < 1.0 {
            self.fade
                .set_crossfade_opacity(self.opacity * self.farm_opacity);
        } else {
            self.fade.set_opacity(self.opacity);
        }
    }

    fn animated(&self) -> bool {
        self.bones.is_some() || self.materials.is_some()
    }

    fn update_animation_lod(&mut self, camera: Vec3, frustum: &[HalfSpace], group_drawn: bool) {
        self.lod = if self.animated() && group_drawn {
            self.scenery.animation_lod(camera, frustum)
        } else {
            AnimationLod::Frozen
        };
    }

    fn animate(&mut self, delta_ms: f64, frame: u64) {
        if !self.driven {
            self.take_over_processing();
        }
        let sampled = self.lod.samples_frame(frame, u64::from(self.unique_id));
        let Some(owed) = self.clock.tick(delta_ms, sampled) else {
            return;
        };
        if let Some(bones) = &mut self.bones {
            let mut bones = bones.bind_mut();
            for step_ms in owed {
                bones.advance_time_ms(step_ms);
            }
        }
        // Material animation reads the shared material clock, so a late sample is
        // already at the current time.
        if let Some(materials) = &mut self.materials {
            materials.bind_mut().sample_materials();
        }
    }
}

/// A spawned WMO's portal graph, MFOG fog and the batch meshes of each drawable group.
pub(crate) struct CulledWmo {
    portals: WmoPortals,
    fog: WmoFogVolume,
    world_from_local: Affine3A,
    /// Per group, the meshes holding its geometry: its own batches and the merged
    /// exterior batches it is part of.
    groups: HashMap<u16, Vec<Gd<Node3D>>>,
    /// Per group, the batches only it draws; the cull shows them with the group.
    own: HashMap<u16, Vec<Gd<Node3D>>>,
    /// Merged exterior batches and their groups; the cull shows one while any is drawn.
    merged: Vec<(Gd<Node3D>, Vec<u16>)>,
    /// Each drawn group's world bounds, from the batch meshes placed by the caller.
    group_boxes: HashMap<u16, (Vec3, Vec3)>,
    shadow_groups: ShadowGroups,
    /// Per group index, whether the last cull drew it; `None` before the first.
    drawn: Option<Vec<bool>>,
}

impl CulledWmo {
    /// The culling state of WMO `node`, built from `asset` and placed by `world_from_local`.
    pub(crate) fn new(
        asset: &NativeWmoAsset,
        world_from_local: Affine3A,
        node: &Gd<Node3D>,
    ) -> Self {
        let (own, merged) = group_batches(node);
        let mut groups = own.clone();
        for (batch, members) in &merged {
            for group in members {
                groups.entry(*group).or_default().push(batch.clone());
            }
        }
        let group_boxes = groups
            .iter()
            .filter_map(|(group, batches)| {
                let bounds = batches.iter().fold(None, |bounds, batch| {
                    let (min, max) = mesh_world_box(batch, world_from_local)?;
                    Some(bounds.map_or((min, max), |(low, high): (Vec3, Vec3)| {
                        (low.min(min), high.max(max))
                    }))
                })?;
                Some((*group, bounds))
            })
            .collect();
        Self {
            portals: WmoPortals::new(asset),
            fog: wmo_fog_volume(asset),
            world_from_local,
            groups,
            own,
            merged,
            group_boxes,
            shadow_groups: asset.shadow_groups(),
            drawn: None,
        }
    }

    /// Whether the last cull drew one of `groups`; always before the first cull.
    fn draws_any(&self, groups: &[u16]) -> bool {
        self.drawn.as_ref().is_none_or(|drawn| {
            groups
                .iter()
                .any(|&group| drawn.get(group as usize).copied().unwrap_or(false))
        })
    }
}

/// Per tile, its placements done (attached or failed) and queued in all.
#[derive(Default)]
struct TileProgress(HashMap<Tile, (usize, usize)>);

impl TileProgress {
    fn add(&mut self, tile: Tile, placements: usize) {
        self.0.entry(tile).or_default().1 += placements;
    }

    fn finish(&mut self, tile: Tile) {
        if let Some((done, _)) = self.0.get_mut(&tile) {
            *done += 1;
        }
    }

    fn get(&self, tile: Tile) -> Option<(usize, usize)> {
        self.0.get(&tile).copied()
    }
}

/// WMO root metadata: the original export's model label, the root's listfile path
/// (else its FDID) with ` nameSet=<n>` for a non-default name set
/// (`terrain_objects_wmo.rs` `build_spawned_wmo_root`).
pub(crate) const WMO_MODEL_META: &str = "wmo_model";

fn wmo_model_label(resolver: &CascListfileResolver, root_fdid: u32, name_set: u16) -> String {
    let model = resolver
        .resolve_path(root_fdid)
        .unwrap_or_else(|| root_fdid.to_string());
    match name_set {
        0 => model,
        name_set => format!("{model} nameSet={name_set}"),
    }
}

/// The object selection of an offline preview: only placements within `radius` of its
/// focus, not every doodad of the nine streamed tiles.
pub(crate) struct PreviewObjects {
    pub center: Vec3,
    pub radius: f32,
}

impl ObjectSelection for PreviewObjects {
    fn tiles(&self, terrain: &StreamedTerrain) -> Vec<Tile> {
        terrain
            .parsed_tiles
            .keys()
            .copied()
            .filter(|tile| {
                let (min, max) = tile_world_bounds(*tile);
                let nearest = self.center.clamp(min, max);
                self.center.distance_squared(nearest) <= self.radius * self.radius
            })
            .collect()
    }

    fn doodad(
        &self,
        doodad: &DoodadPlacement,
        _: impl FnOnce() -> Option<String>,
        tile: Tile,
    ) -> bool {
        let position = doodad_position(doodad, tile.0, tile.1);
        position.distance_squared(self.center) <= self.radius * self.radius
    }

    fn wmo(&self, wmo: &WmoPlacement, tile: Tile) -> bool {
        let (min, max) = wmo_bounds(wmo, tile.0, tile.1);
        let nearest = self.center.clamp(min, max);
        self.center.distance_squared(nearest) <= self.radius * self.radius
    }
}

/// Terrain-space bounds of one ADT tile, in engine axes.
fn tile_world_bounds(tile: Tile) -> (Vec3, Vec3) {
    // ADT tile edge: 16 chunks of 33.333 yd (same value bevy_to_tile_coords uses).
    let size = 533.333_3;
    let center = 32.0 * size;
    let min = Vec3::new(
        center - (tile.1 as f32 + 1.0) * size,
        -10_000.0,
        tile.0 as f32 * size - center,
    );
    (min, min + Vec3::new(size, 20_000.0, size))
}

pub(crate) struct TerrainObjects {
    name: &'static str,
    budget: Duration,
    root: Option<Gd<Node3D>>,
    resolver: Arc<CascListfileResolver>,
    data_root: PathBuf,
    source_product: Option<AssetProduct>,
    loader: AssetLoader<ObjectAsset, LoadedAsset>,
    queued_tiles: BTreeSet<Tile>,
    /// Queued placements in selection order, not yet looked at.
    pending: VecDeque<Pending>,
    /// Placements whose files are loading, by the asset they wait for.
    waiting: HashMap<ObjectAsset, Vec<Pending>>,
    waiting_count: usize,
    /// Loaded assets waiting for their main-thread textures.
    arrived: VecDeque<(ObjectAsset, Result<LoadedAsset, String>)>,
    /// Placements whose files have loaded, in arrival order.
    ready: VecDeque<Pending>,
    /// Nearby loading prerequisites, loaded or not; ahead of distant placements.
    first: VecDeque<Pending>,
    /// The WMO placement being built; other placements wait for it.
    building: Option<WmoSpawn>,
    spawned_doodads: BTreeSet<u32>,
    spawned_wmos: BTreeSet<u32>,
    wmo_doodads: HashMap<u32, WmoDoodads>,
    doodads: Vec<CulledDoodad>,
    /// Index in `doodads` of each ADT doodad by its MDDF uniqueId (WMO doodads have none).
    doodad_index: HashMap<u32, usize>,
    /// Index of an interior doodad by MODF unique ID and MODD index.
    wmo_doodad_index: HashMap<(u32, u16), usize>,
    /// A placement or its WMO group changed; refresh admission even at a still view.
    scenery_dirty: bool,
    doodad_view: Option<DoodadView>,
    /// Indices of placements with changing bone or material tracks, in `doodads` order.
    animated_doodads: Vec<usize>,
    /// Indices of the doodads with particle emitters or ribbons, in `doodads` order.
    emitting_doodads: Vec<usize>,
    particle_frustum_cache: ParticleFrustumCache,
    scenery_index: SceneryIndex,
    /// The camera and frustum of the last portal cull, until a WMO is added.
    wmo_cull_view: Option<(Vec3, Vec<HalfSpace>)>,
    wmos: Vec<CulledWmo>,
    outdoor_windows: Option<Vec<Vec<HalfSpace>>>,
    interior_bounds: Vec<(Vec3, Vec3)>,
    progress: TileProgress,
    nearby: super::object_progress::NearbyProgress,
    priority_focus: Option<Vec3>,
    /// The tile each ADT WMO was spawned from, for its MODD doodads' progress.
    wmo_tiles: HashMap<u32, Tile>,
    /// Loaded doodad models, or why they cannot load, by FDID; kept across `reset` like
    /// the loader's record of what it loaded.
    models: HashMap<(AssetProduct, u32), Result<ParsedModel, String>>,
    /// Loaded WMOs, or why they cannot load, by product and root FDID; kept across `reset`.
    wmo_assets: HashMap<(AssetProduct, u32), Result<Arc<NativeWmoAsset>, String>>,
    light: Option<TerrainLight>,
    liquids: WmoLiquids,
    failures: usize,
    /// `None` while the particle-effects graphics setting is off.
    particles: Option<ParticlePools>,
    /// Drawn triangles of spawned doodads and WMO batches, for visible-surface queries.
    render_surface: crate::render_surface::RenderSurfaceCache,
    surface_frame: u64,
    surface_columns: HashMap<(u32, u32, u32, u32), Option<VisibleSurfaceSample>>,
    /// Doodad indices by the `(x, z)` cells their world bounds cover, so a column query
    /// tests the doodads over the column instead of all of them.
    surface_cells: HashMap<(i32, i32), Vec<u32>>,
    /// Doodads already in `surface_cells`; the vector only grows between resets.
    surface_cells_len: usize,
    /// Per doodad index, its render surface once a column query first reached it.
    doodad_surfaces: Vec<Option<Option<Arc<game_engine_core::render_surface::RenderSurface>>>>,
    /// Per WMO placement (same index as `wmos`), its batches' render surfaces.
    wmo_surface_batches: Vec<WmoSurfaceBatches>,
    stormwind_gate: Option<(usize, crate::wmo::scene::StormwindGateMeshes)>,
    stormwind_gate_pose: Option<bool>,
    /// Counts column queries, so a batch shared by several groups is tested once per query.
    surface_query: u64,
    /// Drawn WMO `(placement, group)` pairs by the `(x, z)` cells their world bounds cover,
    /// so a column query tests the groups over the column instead of every spawned group.
    surface_wmo_cells: HashMap<(i32, i32), Vec<(u32, u16)>>,
    /// WMO placements already in `surface_wmo_cells`; the vector only grows between resets.
    surface_wmo_len: usize,
    /// Bumped whenever a drawn doodad or WMO is added or the world is reset: a visible
    /// surface sampled before a bump can be out of date after it.
    surface_epoch: u64,
}

impl TerrainObjects {
    pub fn new(name: &'static str, budget: Duration, data_root: PathBuf) -> Self {
        let resolver = Arc::new(local_resolver(&data_root));
        let loader = {
            let data_root = data_root.clone();
            AssetLoader::new("world-objects", WORKERS, move |&asset: &ObjectAsset| {
                load_asset(&data_root, asset)
            })
        };
        Self {
            name,
            budget,
            root: None,
            resolver,
            data_root,
            source_product: None,
            loader,
            queued_tiles: BTreeSet::new(),
            pending: VecDeque::new(),
            waiting: HashMap::new(),
            waiting_count: 0,
            arrived: VecDeque::new(),
            ready: VecDeque::new(),
            first: VecDeque::new(),
            building: None,
            spawned_doodads: BTreeSet::new(),
            spawned_wmos: BTreeSet::new(),
            wmo_doodads: HashMap::new(),
            doodads: Vec::new(),
            doodad_index: HashMap::new(),
            wmo_doodad_index: HashMap::new(),
            scenery_dirty: false,
            doodad_view: None,
            animated_doodads: Vec::new(),
            emitting_doodads: Vec::new(),
            particle_frustum_cache: ParticleFrustumCache::default(),
            scenery_index: SceneryIndex::default(),
            wmo_cull_view: None,
            wmos: Vec::new(),
            outdoor_windows: None,
            interior_bounds: Vec::new(),
            progress: TileProgress::default(),
            nearby: super::object_progress::NearbyProgress::default(),
            priority_focus: None,
            wmo_tiles: HashMap::new(),
            models: HashMap::new(),
            wmo_assets: HashMap::new(),
            light: None,
            liquids: WmoLiquids::default(),
            failures: 0,
            particles: None,
            render_surface: crate::render_surface::RenderSurfaceCache::default(),
            surface_frame: 0,
            surface_columns: HashMap::new(),
            surface_cells: HashMap::new(),
            surface_cells_len: 0,
            doodad_surfaces: Vec::new(),
            wmo_surface_batches: Vec::new(),
            stormwind_gate: None,
            stormwind_gate_pose: None,
            surface_query: 0,
            surface_wmo_cells: HashMap::new(),
            surface_wmo_len: 0,
            surface_epoch: 0,
        }
    }

    /// Draws M2 particle emitters of doodads spawned from now on, emitting at
    /// `density` (0.1..=1) of their authored rates.
    pub fn enable_particles(&mut self, density: f32) {
        let mut pools = ParticlePools::new(density);
        if let Some(light) = &self.light {
            pools.update_lighting(light);
        }
        self.particles = Some(pools);
    }

    /// Changes the density default without replacing pools or placed emitters.
    pub fn set_particle_density(&mut self, density: f32) {
        if let Some(pools) = &mut self.particles {
            pools.set_density(density);
        }
    }

    /// The model node of the ADT doodad with MDDF uniqueId `unique_id`, once spawned.
    pub fn doodad_node(&self, unique_id: u32) -> Option<Gd<Node3D>> {
        let index = *self.doodad_index.get(&unique_id)?;
        Some(self.doodads[index].node.clone())
    }

    /// Compose a live farm harvest's opacity with the doodad's ordinary scenery fade.
    pub fn set_doodad_farm_opacity(&mut self, unique_id: u32, opacity: f32) {
        let Some(&index) = self.doodad_index.get(&unique_id) else {
            return;
        };
        let doodad = &mut self.doodads[index];
        doodad.farm_opacity = opacity;
        doodad.apply_opacity();
    }

    pub(crate) fn wmo_doodad_node(&self, placement: u32, doodad: u16) -> Option<Gd<Node3D>> {
        let index = *self.wmo_doodad_index.get(&(placement, doodad))?;
        Some(self.doodads[index].node.clone())
    }

    /// Hide the ADT doodad `unique_id` and its collision whatever its distance (a felled
    /// survival tree), or show it again by its distance. Returns false while it is not
    /// spawned.
    pub fn set_doodad_suppressed(&mut self, unique_id: u32, suppressed: bool) -> bool {
        let Some(&index) = self.doodad_index.get(&unique_id) else {
            return false;
        };
        let doodad = &mut self.doodads[index];
        if doodad.suppressed == suppressed {
            return true;
        }
        doodad.suppressed = suppressed;
        if suppressed {
            doodad.node.set_visible(false);
            doodad.opacity = 0.0;
        } else {
            // The next cull fades it in by its distance.
            doodad.opacity = -1.0;
        }
        if let Some(mut body) = doodad
            .node
            .try_get_node_as::<godot::classes::StaticBody3D>("M2Collision")
        {
            let layer = if suppressed {
                0
            } else {
                doodad_collision::TERRAIN_DOODAD_LAYERS
            };
            body.set_collision_layer(layer);
        }
        self.scenery_dirty |= !suppressed;
        self.surface_epoch = self.surface_epoch.wrapping_add(1);
        true
    }

    /// Objects spawned so far, excluding failures.
    pub fn doodad_count(&self) -> usize {
        self.spawned_doodads.len()
    }

    /// Spawned WMO roots, in node order.
    pub fn wmo_nodes(&self) -> Vec<Gd<Node3D>> {
        let Some(root) = &self.root else {
            return Vec::new();
        };
        root.get_children()
            .iter_shared()
            .filter(|node| node.has_meta(WMO_MODEL_META))
            .filter_map(|node| node.try_cast::<Node3D>().ok())
            .collect()
    }

    /// Changes whenever a drawn doodad or WMO, or the whole world, can have changed the
    /// visible surface over a column.
    pub fn surface_epoch(&self) -> u64 {
        self.surface_epoch
    }

    /// Highest visible render surface on the column through `(x, z)` inside
    /// `[floor, floor + window]`: terrain, WMO render batches and M2 doodad geometry as
    /// they are drawn. `frame` scopes the per-frame column cache; the result does not
    /// feed movement, the server or the navmesh.
    pub fn visible_surface(
        &mut self,
        terrain_height: Option<f32>,
        x: f32,
        z: f32,
        floor: f32,
        window: f32,
        frame: u64,
    ) -> Option<f32> {
        self.visible_surface_sample(terrain_height, x, z, floor, window, frame)
            .map(|sample| sample.height)
    }

    pub(crate) fn visible_surface_sample(
        &mut self,
        terrain_height: Option<f32>,
        x: f32,
        z: f32,
        floor: f32,
        window: f32,
        frame: u64,
    ) -> Option<VisibleSurfaceSample> {
        if frame != self.surface_frame {
            self.surface_frame = frame;
            self.surface_columns.clear();
        }
        let key = (x.to_bits(), z.to_bits(), floor.to_bits(), window.to_bits());
        if let Some(cached) = self.surface_columns.get(&key) {
            return *cached;
        }
        let ceiling = floor + window;
        let mut found: Option<VisibleSurfaceSample> = None;
        let mut consider = |sample: VisibleSurfaceSample| {
            if (floor..=ceiling).contains(&sample.height) {
                found = Some(found.map_or(sample, |high| {
                    if sample.height > high.height {
                        sample
                    } else {
                        high
                    }
                }));
            }
        };
        if let Some(height) = terrain_height {
            consider(VisibleSurfaceSample {
                height,
                normal: None,
            });
        }
        self.index_surface_cells();
        self.index_surface_wmo_cells();
        let cell = (surface_cell(x), surface_cell(z));
        let Self {
            doodads,
            wmos,
            render_surface,
            surface_cells,
            doodad_surfaces,
            surface_wmo_cells,
            wmo_surface_batches,
            surface_query,
            ..
        } = self;
        *surface_query += 1;
        let query = *surface_query;
        for &index in surface_cells.get(&cell).into_iter().flatten() {
            let doodad = &doodads[index as usize];
            let (min, max) = doodad.scenery.world_bounds();
            if !column_meets(x, z, floor, ceiling, min, max) {
                continue;
            }
            let surface = doodad_surfaces[index as usize]
                .get_or_insert_with(|| render_surface.root_surface(&doodad.node));
            if let Some(hit) = surface
                .as_ref()
                .and_then(|surface| surface.highest_upward_surface(x, z, ceiling, floor))
            {
                consider(VisibleSurfaceSample {
                    height: hit.height,
                    normal: Some(hit.normal),
                });
            }
        }
        for &(placement, group) in surface_wmo_cells.get(&cell).into_iter().flatten() {
            let wmo = &wmos[placement as usize];
            let Some((min, max)) = wmo.group_boxes.get(&group) else {
                continue;
            };
            if !column_meets(x, z, floor, ceiling, *min, *max) {
                continue;
            }
            let WmoSurfaceBatches {
                by_group,
                nodes,
                surfaces,
                tested,
            } = &mut wmo_surface_batches[placement as usize];
            for &batch in by_group.get(&group).into_iter().flatten() {
                let batch = batch as usize;
                // A merged exterior batch belongs to many groups; one test answers them all.
                if tested[batch] == query {
                    continue;
                }
                tested[batch] = query;
                let surface = surfaces[batch]
                    .get_or_insert_with(|| render_surface.root_surface(&nodes[batch]));
                if let Some(hit) = surface
                    .as_ref()
                    .and_then(|surface| surface.highest_upward_surface(x, z, ceiling, floor))
                {
                    consider(VisibleSurfaceSample {
                        height: hit.height,
                        normal: Some(hit.normal),
                    });
                }
            }
        }
        self.surface_columns.insert(key, found);
        found
    }

    /// The render surfaces a column inside the XZ rectangle `[min, max]` can reach, so
    /// [`SurfaceSnapshot::visible_surface`] answers off the main thread exactly as
    /// [`Self::visible_surface`] would. A surface not built yet carries its meshes, read now,
    /// and is built where a column first reaches it; [`Self::adopt_surfaces`] keeps it.
    pub fn surface_snapshot(&mut self, min: glam::Vec2, max: glam::Vec2) -> SurfaceSnapshot {
        self.index_surface_cells();
        self.index_surface_wmo_cells();
        let overlaps = |low: Vec3, high: Vec3| {
            low.x <= max.x && high.x >= min.x && low.z <= max.y && high.z >= min.y
        };
        let cells: Vec<(i32, i32)> = (surface_cell(min.x)..=surface_cell(max.x))
            .flat_map(|x| (surface_cell(min.y)..=surface_cell(max.y)).map(move |z| (x, z)))
            .collect();
        let doodad_indices: BTreeSet<u32> = cells
            .iter()
            .flat_map(|cell| self.surface_cells.get(cell).into_iter().flatten().copied())
            .collect();
        let mut doodads = Vec::new();
        for index in doodad_indices {
            let doodad = &self.doodads[index as usize];
            let (low, high) = doodad.scenery.world_bounds();
            if !overlaps(low, high) {
                continue;
            }
            let surface = match &self.doodad_surfaces[index as usize] {
                Some(None) => continue,
                Some(Some(surface)) => LazySurface::built(surface.clone()),
                None => LazySurface::pending(
                    SurfaceSlot::Doodad(index),
                    &doodad.node,
                    &mut self.render_surface,
                ),
            };
            doodads.push(((low, high), surface));
        }
        let group_keys: BTreeSet<(u32, u16)> = cells
            .iter()
            .flat_map(|cell| {
                self.surface_wmo_cells
                    .get(cell)
                    .into_iter()
                    .flatten()
                    .copied()
            })
            .collect();
        let mut groups = Vec::new();
        let mut batches = Vec::new();
        let mut batch_ids: HashMap<(u32, u32), u32> = HashMap::new();
        for (placement, group) in group_keys {
            let Some(&(low, high)) = self.wmos[placement as usize].group_boxes.get(&group) else {
                continue;
            };
            if !overlaps(low, high) {
                continue;
            }
            let WmoSurfaceBatches {
                by_group,
                nodes,
                surfaces,
                ..
            } = &mut self.wmo_surface_batches[placement as usize];
            let mut ids = Vec::new();
            for &batch in by_group.get(&group).into_iter().flatten() {
                let surface = match &surfaces[batch as usize] {
                    Some(None) => continue,
                    Some(Some(surface)) => LazySurface::built(surface.clone()),
                    None => LazySurface::pending(
                        SurfaceSlot::WmoBatch(placement, batch),
                        &nodes[batch as usize],
                        &mut self.render_surface,
                    ),
                };
                let id = *batch_ids.entry((placement, batch)).or_insert_with(|| {
                    batches.push(surface);
                    batches.len() as u32 - 1
                });
                ids.push(id);
            }
            groups.push(((low, high), ids));
        }
        SurfaceSnapshot {
            doodads,
            groups,
            batches,
        }
    }

    /// Keeps the surfaces `snapshot` built, unless their node was replaced meanwhile.
    pub fn adopt_surfaces(&mut self, snapshot: &SurfaceSnapshot) {
        let lazies = snapshot
            .doodads
            .iter()
            .map(|(_, lazy)| lazy)
            .chain(&snapshot.batches);
        for lazy in lazies {
            let (Some((slot, root)), Some(surface)) = (lazy.slot, lazy.surface.get()) else {
                continue;
            };
            let node = match slot {
                SurfaceSlot::Doodad(index) => {
                    self.doodads.get(index as usize).map(|doodad| &doodad.node)
                }
                SurfaceSlot::WmoBatch(placement, batch) => self
                    .wmo_surface_batches
                    .get(placement as usize)
                    .and_then(|batches| batches.nodes.get(batch as usize)),
            };
            if node.is_none_or(|node| node.instance_id() != root) {
                continue;
            }
            let cached = match slot {
                SurfaceSlot::Doodad(index) => &mut self.doodad_surfaces[index as usize],
                SurfaceSlot::WmoBatch(placement, batch) => {
                    &mut self.wmo_surface_batches[placement as usize].surfaces[batch as usize]
                }
            };
            cached.get_or_insert_with(|| surface.clone());
            self.render_surface.adopt_root(root, surface.clone());
        }
    }

    /// Buckets the doodads spawned since the last call by the `(x, z)` cells their world
    /// bounds cover. Placements are appended and only cleared by `reset`, and their bounds
    /// are fixed at spawn, so each one is indexed once.
    fn index_surface_cells(&mut self) {
        for index in self.surface_cells_len..self.doodads.len() {
            let node = &self.doodads[index].node;
            if !has_render_geometry(node) {
                continue;
            }
            let (min, max) = self.doodads[index].scenery.world_bounds();
            for x in surface_cell(min.x)..=surface_cell(max.x) {
                for z in surface_cell(min.z)..=surface_cell(max.z) {
                    self.surface_cells
                        .entry((x, z))
                        .or_default()
                        .push(index as u32);
                }
            }
        }
        self.surface_cells_len = self.doodads.len();
        self.doodad_surfaces.resize(self.doodads.len(), None);
    }

    /// Buckets the WMO groups of placements adopted since the last call by the `(x, z)`
    /// cells their world bounds cover, so a column query tests only the groups over the
    /// column. Placements are appended and only cleared by `reset`, and their batch bounds
    /// are fixed once their nodes are placed, so each group is indexed once.
    fn index_surface_wmo_cells(&mut self) {
        for index in self.surface_wmo_len..self.wmos.len() {
            self.wmo_surface_batches
                .push(WmoSurfaceBatches::new(&self.wmos[index].groups));
            for (group, (min, max)) in &self.wmos[index].group_boxes {
                let (min, max, group) = (*min, *max, *group);
                for x in surface_cell(min.x)..=surface_cell(max.x) {
                    for z in surface_cell(min.z)..=surface_cell(max.z) {
                        self.surface_wmo_cells
                            .entry((x, z))
                            .or_default()
                            .push((index as u32, group));
                    }
                }
            }
        }
        self.surface_wmo_len = self.wmos.len();
    }

    /// Internal queue and loader counters, for offline fixture diagnostics.
    pub fn debug_state(&self) -> serde_json::Value {
        serde_json::json!({
            "pending": self.pending.len(),
            "first": self.first.len(),
            "ready": self.ready.len(),
            "waiting": self.waiting_count,
            "waiting_assets": self.waiting.len(),
            "arrived": self.arrived.len(),
            "loading": self.loader.loading(),
            "models": self.models.len(),
            "wmos": self.wmo_assets.len(),
            "spawned_doodads": self.spawned_doodads.len(),
            "spawned_wmos": self.spawned_wmos.len(),
            "failures": self.failures,
            "queued_tiles": self.queued_tiles.len(),
        })
    }

    pub fn spawned_count(&self) -> usize {
        self.spawned_doodads.len() + self.spawned_wmos.len()
    }

    /// Cached parsed models, WMO assets and surface lookup cells, for memory diagnostics.
    pub fn cache_counts(&self) -> (usize, usize, usize, usize) {
        (
            self.models.len(),
            self.wmo_assets.len(),
            self.surface_cells.len(),
            self.surface_wmo_cells.len(),
        )
    }

    /// Placements not yet spawned or failed, loading or not.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
            + self.waiting_count
            + self.ready.len()
            + self.first.len()
            + usize::from(self.building.is_some())
    }

    pub fn failure_count(&self) -> usize {
        self.failures
    }

    /// Placements of `tile` (its doodads and WMOs, and the MODD doodads of its WMOs once
    /// those spawn) that are done, attached or failed, and in all; `None` until queued.
    pub fn tile_progress(&self, tile: Tile) -> Option<(usize, usize)> {
        self.progress.get(tile)
    }

    /// Loading needs local placements, including WMO children discovered later,
    /// not everything sharing an ADT tile. Distant work remains in the stream.
    fn prioritize_nearby(&mut self) {
        let placements = std::mem::take(&mut self.first)
            .into_iter()
            .chain(std::mem::take(&mut self.ready))
            .chain(std::mem::take(&mut self.pending));
        let (first, rest) = placements.partition(|&pending| self.is_prioritized(pending));
        self.first = first;
        self.pending = rest;
        let assets: Vec<ObjectAsset> = self
            .waiting
            .iter()
            .filter(|(_, placements)| {
                placements
                    .iter()
                    .any(|&pending| self.is_prioritized(pending))
            })
            .map(|(&asset, _)| asset)
            .collect();
        for asset in assets {
            self.loader.request(asset, Priority::First);
        }
    }

    pub fn set_loading_focus(&mut self, player: Option<Vec3>) {
        self.priority_focus = player;
    }

    /// No false-ready interval before nearby tiles register their placements.
    pub fn nearby_progress(&self, player: Vec3) -> Option<(usize, usize)> {
        let tiles = crate::loading::nearby_tiles(player);
        tiles
            .iter()
            .all(|tile| self.queued_tiles.contains(tile))
            .then(|| self.nearby.get(player))
    }

    fn is_prioritized(&self, pending: Pending) -> bool {
        self.priority_focus
            .is_some_and(|player| self.nearby.is_nearby(pending, player))
    }

    /// The tile a placement counts toward; `None` for the global WMO's doodads.
    fn tile_of(&self, pending: Pending) -> Option<Tile> {
        match pending {
            Pending::Doodad(tile, _) | Pending::Wmo(tile, _) => Some(tile),
            Pending::WmoDoodad(wmo, _) => self.wmo_tiles.get(&wmo).copied(),
        }
    }

    fn finish_placement(&mut self, pending: Pending) {
        self.nearby.finish(pending);
        if let Some(tile) = self.tile_of(pending) {
            self.progress.finish(tile);
        }
    }

    pub fn sync(
        &mut self,
        parent: &mut Gd<Node3D>,
        terrain: &StreamedTerrain,
        selection: &impl ObjectSelection,
    ) {
        self.source_product = terrain.map_wdt.as_ref().map(|map| map.source_product);
        if let Some(pools) = &mut self.particles {
            pools.attach(parent);
        }
        let name = self.name;
        let span = crate::profile::span(|| format!("{name}.queue_tiles"));
        self.queue_tiles(terrain, selection);
        if self.priority_focus.is_some() {
            self.prioritize_nearby();
        }
        drop(span);
        let span = crate::profile::span(|| format!("{name}.poll"));
        self.arrived.extend(self.loader.poll());
        drop(span);
        // Placements whose files are loaded spawn within the budget; the others are
        // handed to the workers and wait.
        let budget = if self.priority_focus.is_some() {
            super::LOADING_RESOURCE_BUDGET
        } else {
            self.budget
        };
        let deadline = Instant::now() + budget;
        while Instant::now() < deadline {
            if !self.continue_wmo(parent, terrain, deadline) {
                break;
            }
            if let Some((asset, loaded)) = self.arrived.pop_front() {
                self.finish_asset(asset, loaded);
                continue;
            }
            let Some(pending) = self
                .first
                .pop_front()
                .or_else(|| self.ready.pop_front())
                .or_else(|| self.pending.pop_front())
            else {
                break;
            };
            let span = crate::profile::span(|| format!("objects.placement {pending:?}"));
            let spawned = match self.asset_of(terrain, pending) {
                Ok(asset) if !self.is_loaded(asset) => {
                    self.wait_for(asset, pending);
                    continue;
                }
                Ok(_) => self.spawn(parent, terrain, pending),
                Err(error) => Err(error),
            };
            drop(span);
            if let Err(error) = &spawned {
                // One broken authored object must not hide the rest of the scene.
                self.failures += 1;
                godot_error!("{}: {error}", self.name);
            }
            // A WMO being built finishes once `continue_wmo` places it.
            if spawned.is_err() || self.building.is_none() {
                self.finish_placement(pending);
            }
        }
        if let Err(error) = self.liquids.sample_clock(parent) {
            godot_error!("{}: {error}", self.name);
        }
    }

    /// The files `pending` spawns from.
    fn asset_of(&self, terrain: &StreamedTerrain, pending: Pending) -> Result<ObjectAsset, String> {
        let tile_objects = |tile: Tile| {
            terrain.parsed_tiles[&tile]
                .obj
                .as_ref()
                .expect("queued tiles have objects")
        };
        match pending {
            Pending::Doodad(tile, index) => {
                let doodad = &tile_objects(tile).doodads[index];
                self.model_asset(self.doodad_fdid(doodad)?)
            }
            Pending::Wmo(tile, index) => {
                let placement = &tile_objects(tile).wmos[index];
                let product = self
                    .source_product
                    .ok_or("Terrain WMO request has no authored map product")?;
                crate::wmo::assets::resolve_placement_fdid(&self.resolver, placement)
                    .map(|fdid| ObjectAsset::Wmo(product, fdid))
            }
            Pending::WmoDoodad(wmo, index) => {
                let (doodad, _) = &self.wmo_doodads[&wmo].doodads[index];
                self.model_asset(self.wmo_doodad_fdid(wmo, doodad)?)
            }
        }
    }

    fn model_asset(&self, fdid: u32) -> Result<ObjectAsset, String> {
        let product = self
            .source_product
            .ok_or("Terrain M2 request has no authored map product")?;
        Ok(ObjectAsset::Model(product, fdid))
    }

    fn is_loaded(&self, asset: ObjectAsset) -> bool {
        match asset {
            ObjectAsset::Model(product, fdid) => self.models.contains_key(&(product, fdid)),
            ObjectAsset::Wmo(product, fdid) => self.wmo_assets.contains_key(&(product, fdid)),
        }
    }

    fn wait_for(&mut self, asset: ObjectAsset, pending: Pending) {
        let priority = if self.is_prioritized(pending) {
            Priority::First
        } else {
            Priority::Now
        };
        self.loader.request(asset, priority);
        self.waiting.entry(asset).or_default().push(pending);
        self.waiting_count += 1;
    }

    /// Main thread: upload one of an arrived asset's textures, which keeps it at the
    /// front of `arrived`; once none is left, its particles, and its placements are ready.
    fn finish_asset(&mut self, asset: ObjectAsset, mut loaded: Result<LoadedAsset, String>) {
        let _span = crate::profile::span(|| format!("objects.upload {asset:?}"));
        if let Ok(LoadedAsset::Model(_, textures) | LoadedAsset::Wmo(_, textures)) = &mut loaded
            && let Some((fdid, image)) = textures.pop()
        {
            let uploaded = publish_decoded_texture(fdid, image);
            self.arrived.push_front((asset, uploaded.and(loaded)));
            return;
        }
        match (asset, loaded) {
            (ObjectAsset::Model(product, fdid), Ok(LoadedAsset::Model(cached, _))) => {
                let parsed =
                    ModelParticles::from_cached(fdid, &cached).map(|particles| ParsedModel {
                        path: GString::from(cached.path.to_string_lossy().as_ref()),
                        particles,
                        collision: doodad_collision::collision_shape(
                            cached.model.collision.as_ref(),
                        ),
                        model: cached,
                    });
                self.models.insert((product, fdid), parsed);
            }
            (ObjectAsset::Wmo(product, fdid), Ok(LoadedAsset::Wmo(wmo, _))) => {
                self.wmo_assets.insert((product, fdid), Ok(wmo));
            }
            (ObjectAsset::Model(product, fdid), Err(error)) => {
                self.models.insert((product, fdid), Err(error));
            }
            (ObjectAsset::Wmo(product, fdid), Err(error)) => {
                self.wmo_assets.insert((product, fdid), Err(error));
            }
            (asset, Ok(_)) => unreachable!("{asset:?} loaded as another asset kind"),
        }
        let placements = self.waiting.remove(&asset).unwrap_or_default();
        self.waiting_count -= placements.len();
        for pending in placements {
            if self.is_prioritized(pending) {
                self.first.push_back(pending);
            } else {
                self.ready.push_back(pending);
            }
        }
    }

    fn queue_tiles(&mut self, terrain: &StreamedTerrain, selection: &impl ObjectSelection) {
        for tile in selection.tiles(terrain) {
            if !self.queued_tiles.insert(tile) {
                continue;
            }
            self.progress.add(tile, 0);
            let Some(objects) = terrain.parsed_tiles[&tile].obj.as_ref() else {
                godot_error!("{}: tile {tile:?} has no object companion", self.name);
                continue;
            };
            let queued = self.pending.len();
            for (index, doodad) in objects.doodads.iter().enumerate() {
                if selection.doodad(doodad, || self.doodad_model_path(doodad), tile) {
                    let pending = Pending::Doodad(tile, index);
                    let position = doodad_position(doodad, tile.0, tile.1);
                    self.nearby.add(pending, position, position);
                    self.pending.push_back(pending);
                }
            }
            for (index, wmo) in objects.wmos.iter().enumerate() {
                if selection.wmo(wmo, tile) {
                    let pending = Pending::Wmo(tile, index);
                    let (min, max) = wmo_bounds(wmo, tile.0, tile.1);
                    self.nearby.add(pending, min, max);
                    self.pending.push_back(pending);
                }
            }
            self.progress.add(tile, self.pending.len() - queued);
        }
    }

    fn doodad_fdid(&self, doodad: &DoodadPlacement) -> Result<u32, String> {
        doodad
            .fdid
            .or_else(|| {
                self.doodad_model_path(doodad)
                    .as_deref()
                    .and_then(|path| self.resolver.lookup_path(path))
            })
            .ok_or_else(|| format!("doodad {} has no resolvable model", doodad.unique_id))
    }

    fn wmo_doodad_fdid(&self, wmo: u32, doodad: &WmoDoodad) -> Result<u32, String> {
        match &doodad.model {
            WmoDoodadModel::FileId(fdid) => Ok(*fdid),
            WmoDoodadModel::Path(path) => self.resolver.lookup_path(path).ok_or_else(|| {
                format!("WMO {wmo} doodad {}: {path} not in listfile", doodad.index)
            }),
        }
    }

    fn doodad_model_path(&self, doodad: &DoodadPlacement) -> Option<String> {
        doodad
            .fdid
            .and_then(|fdid| self.resolver.resolve_path(fdid))
            .or_else(|| doodad.path.clone())
    }

    fn spawn(
        &mut self,
        parent: &mut Gd<Node3D>,
        terrain: &StreamedTerrain,
        pending: Pending,
    ) -> Result<(), String> {
        let tile_objects = |tile: Tile| {
            terrain.parsed_tiles[&tile]
                .obj
                .as_ref()
                .expect("queued tiles have objects")
        };
        match pending {
            Pending::WmoDoodad(wmo, index) => self.spawn_wmo_doodad(wmo, index),
            Pending::Doodad(tile, index) => {
                let doodad = &tile_objects(tile).doodads[index];
                if self.spawned_doodads.contains(&doodad.unique_id) {
                    return Ok(());
                }
                let (built, scenery) = self.load_placed_doodad(doodad, tile)?;
                self.spawned_doodads.insert(doodad.unique_id);
                let model = built.node.clone();
                self.attach(parent, &model);
                self.doodad_index
                    .insert(doodad.unique_id, self.doodads.len());
                self.push_doodad(built, scenery, doodad.unique_id, None);
                Ok(())
            }
            Pending::Wmo(tile, index) => {
                let objects = tile_objects(tile);
                let wmo = &objects.wmos[index];
                // Adjacent tiles reference the same WMO; spawn it once.
                if self.spawned_wmos.contains(&wmo.unique_id) {
                    return Ok(());
                }
                let root_fdid = crate::wmo::assets::resolve_placement_fdid(&self.resolver, wmo)?;
                let product = self
                    .source_product
                    .ok_or("Terrain WMO request has no authored map product")?;
                let asset = self.wmo_assets[&(product, root_fdid)]
                    .as_ref()
                    .map_err(|error| format!("WMO {root_fdid}: {error}"))?
                    .clone();
                let doodad_sets = objects.wmo_active_doodad_sets(wmo);
                let mut build = WmoBuild::new(&asset, &doodad_sets)?;
                use shared::ground::stormwind_gate::{MAP_ID, PLACEMENT, ROOT_FDID};
                if self.stormwind_gate_pose.is_some()
                    && wmo.unique_id == PLACEMENT
                    && root_fdid == ROOT_FDID
                    && terrain
                        .map_wdt
                        .as_ref()
                        .is_some_and(|map| map.map_id == MAP_ID)
                {
                    build.enable_stormwind_gate();
                }
                let resolver = wmo_resolver(&self.data_root, product, root_fdid)?;
                self.spawned_wmos.insert(wmo.unique_id);
                self.building = Some(WmoSpawn {
                    tile,
                    index,
                    asset,
                    resolver,
                    product,
                    doodad_sets,
                    build,
                    built: false,
                    spans_frames: false,
                    model: wmo_model_label(&self.resolver, root_fdid, wmo.name_set),
                });
                Ok(())
            }
        }
    }

    /// Build more of the WMO being spawned within the frame's budget; `true` once it
    /// is placed, or failed and was reported.
    fn continue_wmo(
        &mut self,
        parent: &mut Gd<Node3D>,
        terrain: &StreamedTerrain,
        deadline: Instant,
    ) -> bool {
        let Some(mut spawn) = self.building.take() else {
            return true;
        };
        let (tile, index) = (spawn.tile, spawn.index);
        let _span =
            crate::profile::span(|| format!("objects.wmo_step tile={tile:?} index={index}"));
        if !spawn.built {
            spawn.built = spawn.build.step(
                &spawn.asset,
                &spawn.resolver,
                &self.data_root,
                Some(spawn.product),
                self.light.as_ref(),
                || Instant::now() >= deadline,
            );
            if !spawn.built || spawn.spans_frames {
                spawn.spans_frames = true;
                self.building = Some(spawn);
                return false;
            }
        }
        let pending = Pending::Wmo(spawn.tile, spawn.index);
        let Some(objects) = terrain
            .parsed_tiles
            .get(&spawn.tile)
            .and_then(|tile| tile.obj.as_ref())
        else {
            spawn.build.abandon();
            self.finish_placement(pending);
            return true;
        };
        let placement = &objects.wmos[spawn.index];
        let tile = spawn.tile;
        let mut wmo_node = spawn.build.finish();
        let position = placement_position(placement.position, tile.0, tile.1);
        let rotation = shared::ground::placement_rotation(placement.rotation);
        let world_from_local = Affine3A::from_scale_rotation_translation(
            Vec3::splat(placement.scale),
            rotation,
            position,
        );
        let map = terrain.map_wdt.as_ref().expect("loaded tile has WDT");
        let liquid_errors = self.liquids.add(
            &spawn.asset,
            map.source_product,
            map.map_id,
            &mut wmo_node.node,
            &self.resolver,
            &self.data_root,
        );
        wmo_node.batch_errors.extend(liquid_errors);
        let model = &mut wmo_node.node;
        model.set_name(&format!("Wmo{}", placement.unique_id));
        model.set_meta(WMO_MODEL_META, &spawn.model.to_variant());
        model.set_position(Vector3::from_array(position.to_array()));
        model.set_quaternion(Quaternion::new(
            rotation.x, rotation.y, rotation.z, rotation.w,
        ));
        model.set_scale(Vector3::ONE * placement.scale);
        let culled = CulledWmo::new(&spawn.asset, world_from_local, model);
        if let Some(mut gate) = wmo_node.stormwind_gate.take() {
            gate.set_closed(self.stormwind_gate_pose == Some(true));
            self.stormwind_gate = Some((self.wmos.len(), gate));
        }
        // Batches that cannot be drawn are failures; the rest of the WMO stays.
        for error in wmo_node.batch_errors {
            self.failures += 1;
            godot_error!("{}: {error}", self.name);
        }
        let doodads = spawn.asset.doodads(&spawn.doodad_sets);
        self.wmo_tiles.insert(placement.unique_id, tile);
        self.progress.add(tile, doodads.len());
        self.attach(parent, &wmo_node.node);
        self.adopt_wmo(placement.unique_id, &wmo_node.node, doodads, culled);
        // Children have been registered before the root releases readiness.
        self.finish_placement(pending);
        true
    }

    /// Light `model` and add it under this scene's object root.
    fn attach(&mut self, parent: &mut Gd<Node3D>, model: &Gd<Node3D>) {
        bind_visual_light(model, self.light.as_ref());
        let name = self.name;
        self.root
            .get_or_insert_with(|| {
                let mut root = Node3D::new_alloc();
                root.set_name(name);
                parent.add_child(&root);
                root
            })
            .add_child(model);
    }

    /// Fixture entry for a real M2 copied into a product directory. It goes through
    /// the same model build, attachment and culling path as a streamed doodad.
    pub(super) fn attach_fixture_model(
        &mut self,
        parent: &mut Gd<Node3D>,
        path: PathBuf,
        skin: PathBuf,
        fdid: u32,
    ) -> Result<Gd<Node3D>, String> {
        let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
        let skin = std::fs::read(&skin).map_err(|error| error.to_string())?;
        let cached = Arc::new(CachedModel {
            path: path.clone(),
            model: game_engine_core::m2::parse_model(&bytes, &skin)?,
        });
        let particles = ModelParticles::from_cached(fdid, &cached)?;
        let collision = doodad_collision::collision_shape(cached.model.collision.as_ref());
        let product = AssetProduct::Retail;
        self.source_product = Some(product);
        self.models.insert(
            (product, fdid),
            Ok(ParsedModel {
                path: GString::from(path.to_string_lossy().as_ref()),
                model: cached,
                particles,
                collision,
            }),
        );
        let mut built = self.build_doodad_model(fdid)?;
        built.node.set_name("DoodadRibbonFixture");
        let scenery =
            SceneryDistance::new(built.render_box.0, built.render_box.1, Affine3A::IDENTITY);
        let node = built.node.clone();
        if let Some(pools) = &mut self.particles {
            pools.attach(parent);
        }
        self.attach(parent, &node);
        self.push_doodad(built, scenery, 1, None);
        Ok(node)
    }

    /// Tracks a spawned doodad for culling, with its particle emitters when enabled.
    fn push_doodad(
        &mut self,
        built: BuiltDoodad,
        scenery: SceneryDistance,
        unique_id: u32,
        wmo_groups: Option<(usize, Vec<u16>)>,
    ) {
        let mut doodad = CulledDoodad::new(
            built.node,
            scenery,
            unique_id,
            wmo_groups,
            self.light.is_some(),
            built.rigid_without_attachments && built.particles.is_none() && built.ribbons.is_none(),
        );
        if let (Some(pools), Some(particles)) = (&mut self.particles, &built.particles) {
            let (mut placed, errors) = pools.place(particles, &doodad.node, unique_id);
            for error in errors {
                self.failures += 1;
                godot_error!("{}: {error}", self.name);
            }
            placed.hold_pose();
            doodad.particles = Some(placed);
        }
        if self.particles.is_some()
            && let Some(model) = &built.ribbons
        {
            match crate::ribbons::PlacedRibbons::place_cached(model, &doodad.node) {
                Ok(ribbons) => doodad.ribbons = ribbons,
                Err(error) => {
                    self.failures += 1;
                    godot_error!("{} ribbon: {error}", self.name);
                }
            }
        }
        let index = self.doodads.len();
        let animated = doodad.animated();
        self.scenery_index.push(doodad.scenery, animated);
        if animated {
            self.animated_doodads.push(index);
        }
        if doodad.particles.is_some() || doodad.ribbons.is_some() {
            self.emitting_doodads.push(index);
        }
        self.scenery_dirty = true;
        self.doodads.push(doodad);
        self.surface_epoch = self.surface_epoch.wrapping_add(1);
    }

    fn load_placed_doodad(
        &mut self,
        doodad: &DoodadPlacement,
        tile: Tile,
    ) -> Result<(BuiltDoodad, SceneryDistance), String> {
        let fdid = self.doodad_fdid(doodad)?;
        let mut built = self.build_doodad_model(fdid)?;
        let (model, render_box) = (&mut built.node, built.render_box);
        let placement = campsite_doodad_placement(doodad, tile.0, tile.1);
        let rotation = placement.rotation;
        model.set_name(&format!("Doodad{}", doodad.unique_id));
        model.set_position(Vector3::from_array(placement.translation.to_array()));
        model.set_quaternion(Quaternion::new(
            rotation.x, rotation.y, rotation.z, rotation.w,
        ));
        model.set_scale(Vector3::from_array(placement.scale.to_array()));
        let world_from_model = Affine3A::from_scale_rotation_translation(
            placement.scale,
            placement.rotation,
            placement.translation,
        );
        let scenery = SceneryDistance::new(render_box.0, render_box.1, world_from_model);
        Ok((built, scenery))
    }

    /// A node of loaded model `fdid` for one placement.
    fn build_doodad_model(&mut self, fdid: u32) -> Result<BuiltDoodad, String> {
        let product = self
            .source_product
            .ok_or("Terrain M2 build has no authored map product")?;
        let parsed = self.models[&(product, fdid)]
            .as_ref()
            .map_err(|error| format!("model {fdid}: {error}"))?;
        let (mut model, missing) = build_model(&parsed.model.model, &parsed.path, &[0; 3], None)?;
        if !missing.is_empty() {
            model.free();
            return Err(format!("model {fdid} missing textures {missing:?}"));
        }
        let rigid = game_engine_core::m2::has_single_bind_pose(&parsed.model.model);
        if rigid {
            for child in model.get_children().iter_shared() {
                if let Ok(mut mesh) = child.try_cast::<MeshInstance3D>() {
                    mesh.set_skeleton_path(&NodePath::from(""));
                }
            }
        }
        // Annotated trees replace static authored collision with trunk/limb capsules.
        if !model.has_node("ElasticTree")
            && let Some(shape) = &parsed.collision
        {
            doodad_collision::attach_terrain_collision(&mut model, shape);
        }
        let engine_axes = |[x, y, z]: [f32; 3]| Vec3::new(x, z, -y);
        let render_box = (
            engine_axes(parsed.model.model.bounding_box_min),
            engine_axes(parsed.model.model.bounding_box_max),
        );
        let rigid_without_attachments = rigid && !model.has_node("ElasticTree");
        Ok(BuiltDoodad {
            node: model,
            render_box,
            rigid_without_attachments,
            particles: parsed.particles.clone(),
            ribbons: (!parsed.model.model.ribbon_emitters.is_empty()).then(|| parsed.model.clone()),
        })
    }

    /// Portal-culls a WMO spawned elsewhere (a WDT global WMO) with the ADT WMOs, and
    /// spawns its doodads within the object budget.
    pub(crate) fn adopt_wmo(
        &mut self,
        wmo: u32,
        node: &Gd<Node3D>,
        doodads: Vec<LitDoodad>,
        culled: CulledWmo,
    ) {
        self.wmos.push(culled);
        self.surface_epoch = self.surface_epoch.wrapping_add(1);
        self.wmo_cull_view = None;
        self.queue_wmo_doodads(wmo, node, doodads, self.wmos.len() - 1);
    }

    /// Doodads spawn later, one per pending entry, so the object budget covers them; they
    /// are next in line among their spatial priority class, never ahead of nearby
    /// loading prerequisites when they are distant.
    fn queue_wmo_doodads(
        &mut self,
        wmo: u32,
        node: &Gd<Node3D>,
        doodads: Vec<LitDoodad>,
        culled: usize,
    ) {
        if doodads.is_empty() {
            return;
        }
        let world_from_wmo = affine(node.get_global_transform());
        for index in (0..doodads.len()).rev() {
            let pending = Pending::WmoDoodad(wmo, index);
            let position = world_from_wmo.transform_point3(doodads[index].0.translation);
            self.nearby.add(pending, position, position);
            if self.is_prioritized(pending) {
                self.first.push_front(pending);
            } else {
                self.pending.push_front(pending);
            }
        }
        let node = node.clone();
        self.wmo_doodads.insert(
            wmo,
            WmoDoodads {
                node,
                remaining: doodads.len(),
                doodads,
                culled,
            },
        );
    }

    /// A MODD doodad as a child of its WMO node, which carries the MODF transform.
    fn spawn_wmo_doodad(&mut self, wmo: u32, index: usize) -> Result<(), String> {
        let placed = self.wmo_doodads.get_mut(&wmo).expect("queued WMO doodads");
        let (doodad, light) = placed.doodads[index].clone();
        let mut parent = placed.node.clone();
        let culled = placed.culled;
        let wmo_groups = Some((culled, doodad.groups.clone()));
        placed.remaining -= 1;
        if placed.remaining == 0 {
            self.wmo_doodads.remove(&wmo);
        }
        let fdid = self.wmo_doodad_fdid(wmo, &doodad)?;
        let mut built = self
            .build_doodad_model(fdid)
            .map_err(|error| format!("WMO {wmo} doodad {}: {error}", doodad.index))?;
        let (model, render_box) = (&mut built.node, built.render_box);
        let rotation = doodad.rotation;
        model.set_name(&format!("WmoDoodad{}", doodad.index));
        model.set_position(Vector3::from_array(doodad.translation.to_array()));
        model.set_quaternion(Quaternion::new(
            rotation.x, rotation.y, rotation.z, rotation.w,
        ));
        model.set_scale(Vector3::ONE * doodad.scale);
        bind_visual_light(model, self.light.as_ref());
        if !self.wmos[culled].shadow_groups.casts(&doodad.groups) {
            disable_shadows(model);
        }
        parent.add_child(&*model);
        // Retail 12340 gates WMO-attached doodads by the same scenery distance as ADT
        // doodads (solarityclient `terrain_frame/m2/doodad_scene.rs`, 799B70 admission).
        let world_from_wmo = affine(parent.get_global_transform());
        let world_from_model = world_from_wmo
            * Affine3A::from_scale_rotation_translation(
                Vec3::splat(doodad.scale),
                doodad.rotation,
                doodad.translation,
            );
        let center = world_from_model.transform_point3((render_box.0 + render_box.1) * 0.5);
        bind_doodad_light(model, &light, world_from_wmo, center);
        // WMO doodads have no ADT unique ID; this only staggers half-rate animation.
        let stagger = wmo.wrapping_mul(8191).wrapping_add(u32::from(doodad.index));
        let scenery = SceneryDistance::new(render_box.0, render_box.1, world_from_model);
        self.wmo_doodad_index
            .insert((wmo, doodad.index), self.doodads.len());
        self.push_doodad(built, scenery, stagger, wmo_groups);
        Ok(())
    }

    /// The MFOG fog of the first spawned WMO whose interior group holds world `camera`.
    pub fn camera_fog(&self, camera: Vector3) -> Option<WmoFogBlend> {
        let camera = Vec3::new(camera.x, camera.y, camera.z);
        self.wmos.iter().find_map(|wmo| {
            wmo.portals
                .camera_fog(&wmo.fog, wmo.world_from_local, camera)
        })
    }

    /// Shows the WMO groups visible through portals from `camera` looking through
    /// `frustum` (world space). Runs before `cull_doodads`, which hides WMO doodads
    /// whose groups this frame culled.
    pub fn cull_wmos(&mut self, camera: Vector3, frustum: &[HalfSpace]) {
        let camera = Vec3::new(camera.x, camera.y, camera.z);
        // Portal visibility depends only on the view and the WMOs: an unchanged view
        // keeps the groups, windows and interiors of the last cull.
        if self
            .wmo_cull_view
            .as_ref()
            .is_some_and(|(seen, planes)| *seen == camera && planes.as_slice() == frustum)
        {
            return;
        }
        self.wmo_cull_view = Some((camera, frustum.to_vec()));
        self.outdoor_windows = None;
        self.interior_bounds.clear();
        for wmo in &mut self.wmos {
            let visibility = wmo
                .portals
                .visibility(wmo.world_from_local, frustum, camera);
            if let Some(windows) = visibility.exterior_windows {
                self.outdoor_windows
                    .get_or_insert_with(Vec::new)
                    .extend(windows);
                self.interior_bounds
                    .extend(wmo.portals.interior_bounds(wmo.world_from_local));
            }
            let drawn = visibility.groups;
            // Only groups whose state changed touch their batch nodes.
            let previous = wmo.drawn.take();
            self.scenery_dirty |= previous.as_ref() != Some(&drawn);
            let shown_in =
                |drawn: &[bool], group: u16| drawn.get(group as usize).copied().unwrap_or(false);
            for (&group, batches) in &mut wmo.own {
                let shown = shown_in(&drawn, group);
                let was = previous
                    .as_deref()
                    .map(|previous| shown_in(previous, group));
                if was != Some(shown) {
                    for batch in batches {
                        batch.set_visible(shown);
                    }
                }
            }
            for (batch, members) in &mut wmo.merged {
                let any = |drawn: &[bool]| members.iter().any(|&group| shown_in(drawn, group));
                let shown = any(&drawn);
                if previous.as_deref().map(any) != Some(shown) {
                    batch.set_visible(shown);
                }
            }
            wmo.drawn = Some(drawn);
        }
    }

    pub fn outdoor_visibility(&self) -> OutdoorVisibility<'_> {
        (self.outdoor_windows.as_deref(), &self.interior_bounds)
    }

    /// Fades each doodad by its retail scenery distance from `camera`, and
    /// advances its animation `delta_ms` at its animation LOD rate through `frustum`
    /// (world space); an undrawn doodad does not animate. A WMO doodad is drawn only
    /// while a group referencing it is. Doodads cast shadows within `shadow_radius`.
    pub fn cull_doodads(
        &mut self,
        camera: Vector3,
        frustum: &[HalfSpace],
        delta_ms: f64,
        frame: u64,
        shadow_radius: f32,
    ) {
        let camera = Vec3::new(camera.x, camera.y, camera.z);
        self.refresh_doodad_admission(camera, frustum, shadow_radius);
        for &index in &self.animated_doodads {
            self.doodads[index].animate(delta_ms, frame);
        }
    }

    fn refresh_doodad_admission(
        &mut self,
        camera: Vec3,
        frustum: &[HalfSpace],
        shadow_radius: f32,
    ) {
        let unchanged_view = self
            .doodad_view
            .as_ref()
            .is_some_and(|view| view.matches(camera, frustum, shadow_radius));
        let scene_changed = std::mem::take(&mut self.scenery_dirty);
        if unchanged_view && !scene_changed {
            return;
        }
        let shadow_range_changed = self
            .doodad_view
            .as_ref()
            .is_none_or(|view| view.shadow_radius != shadow_radius);
        if !unchanged_view {
            self.doodad_view = Some(DoodadView {
                camera,
                frustum: frustum.to_vec(),
                shadow_radius,
            });
        }
        self.scenery_index
            .update_admission(self.outdoor_windows.as_deref(), &self.interior_bounds);
        let rescan = scene_changed || shadow_range_changed;
        self.apply_doodad_admission(camera, frustum, shadow_radius, rescan);
    }

    fn apply_doodad_admission(
        &mut self,
        camera: Vec3,
        frustum: &[HalfSpace],
        shadow_radius: f32,
        rescan: bool,
    ) {
        let (work, admission) = self.scenery_index.update_with_admission(camera, rescan);
        for &index in work {
            let doodad = &mut self.doodads[index];
            let group_drawn = doodad.group_drawn(&self.wmos);
            let camera_admitted = doodad.wmo_groups.is_some()
                || !doodad.portal_cull_safe
                || doodad.animated()
                || admission[index].unwrap_or_else(|| {
                    self.outdoor_windows.as_ref().is_none_or(|windows| {
                        self.interior_bounds
                            .iter()
                            .any(|&(min, max)| doodad.scenery.overlaps_box(min, max))
                            || windows
                                .iter()
                                .any(|window| doodad.scenery.box_in_frustum(window))
                    })
                });
            doodad.fade(camera, group_drawn, shadow_radius);
            doodad.fade.set_camera_admitted(camera_admitted);
            doodad.update_animation_lod(camera, frustum, group_drawn);
        }
    }

    /// Advances and draws the particle emitters of every doodad that is drawn and in
    /// `frustum` (world space) after `cull_doodads`, faded with it; others emit and move
    /// nothing, and later replay at most one lifespan of the time they skipped.
    pub fn update_particles(&mut self, camera: Transform3D, frustum: &[HalfSpace], delta: f32) {
        let Some(pools) = &mut self.particles else {
            return;
        };
        let frustum_changed = self.particle_frustum_cache.update_frustum(frustum);
        let view = view_basis(camera);
        let started = Instant::now();
        pools.begin_frame();
        let mut updated = 0;
        for &index in &self.emitting_doodads {
            let doodad = &mut self.doodads[index];
            let frustum_visible = cached_emitter_frustum_visibility(
                &doodad.scenery,
                frustum,
                frustum_changed,
                &mut doodad.emitter_frustum_visible,
            );
            let visible = doodad.opacity > 0.0 && frustum_visible;
            if let Some(placed) = &mut doodad.particles {
                if visible {
                    placed.update_and_draw(&doodad.node, delta, doodad.opacity, &view, pools);
                    updated += placed.emitter_count();
                } else {
                    placed.defer(delta);
                }
            }
            if let Some(ribbons) = &mut doodad.ribbons {
                if visible {
                    if let Err(error) =
                        ribbons.update_world_and_draw(&doodad.node, delta, doodad.opacity)
                    {
                        godot_error!("{} ribbon: {error}", self.name);
                    }
                } else {
                    ribbons.hide();
                }
            }
        }
        let simulated = Instant::now();
        pools.end_frame();
        pools.record_timing(updated, simulated - started, simulated.elapsed());
    }

    /// Pools, placed emitters, particles drawn last frame and pool capacity; `None`
    /// while particle effects are off.
    pub fn particle_state(&self) -> Option<VarDictionary> {
        let pools = self.particles.as_ref()?;
        let emitters: usize = self
            .doodads
            .iter()
            .filter_map(|doodad| doodad.particles.as_ref())
            .map(PlacedParticles::emitter_count)
            .sum();
        let mut state = VarDictionary::new();
        state.set("pools", pools.pool_count() as i64);
        state.set("emitters", emitters as i64);
        state.set("drawn", pools.drawn() as i64);
        state.set("capacity", pools.capacity() as i64);
        let (updated, simulate, upload) = pools.timing();
        state.set("updated_emitters", updated as i64);
        state.set("simulate_us", simulate.as_micros() as i64);
        state.set("upload_us", upload.as_micros() as i64);
        Some(state)
    }

    /// A survival flood's water surface over `geometry` on map `map_id`, drawn as the map's
    /// Slow Water; an error before the map's terrain has loaded.
    pub fn flood_surface(
        &mut self,
        map_id: u32,
        geometry: game_engine_core::adt::WaterGeometry,
    ) -> Result<Gd<godot::classes::MeshInstance3D>, String> {
        let product = self
            .source_product
            .ok_or("the map's terrain has not loaded")?;
        self.liquids
            .flood_surface(product, map_id, geometry, &self.resolver, &self.data_root)
    }

    /// Models read the scene light (`TerrainLight::bind_scene`), so only its arrival
    /// rebinds them; WMO liquids and particle pools take its values.
    pub fn update_lighting(&mut self, light: &TerrainLight) {
        if let (Some(root), None) = (&self.root, &self.light) {
            bind_visual_light(root, Some(light));
        }
        self.liquids.update_lighting(light);
        if let Some(particles) = self.particles.as_mut() {
            particles.update_lighting(light);
        }
        self.light = Some(light.clone());
    }

    pub(crate) fn set_stormwind_gate(&mut self, pose: Option<bool>) {
        self.stormwind_gate_pose = pose;
        let Some((index, gate)) = &mut self.stormwind_gate else {
            return;
        };
        if gate.set_closed(pose == Some(true)) {
            if let Some(batches) = self.wmo_surface_batches.get_mut(*index) {
                batches.surfaces.fill(None);
            }
            self.render_surface.clear();
            self.surface_columns.clear();
            self.surface_epoch = self.surface_epoch.wrapping_add(1);
        }
    }

    pub fn reset(&mut self) {
        self.stormwind_gate = None;
        self.stormwind_gate_pose = None;
        let span = crate::profile::span(|| "objects.reset.free_root".to_owned());
        if let Some(root) = self.root.take() {
            root.free();
        }
        drop(span);
        let _span = crate::profile::span(|| "objects.reset.clear".to_owned());
        self.source_product = None;
        self.queued_tiles.clear();
        self.pending.clear();
        self.waiting.clear();
        self.waiting_count = 0;
        self.ready.clear();
        self.first.clear();
        if let Some(spawn) = self.building.take() {
            spawn.build.abandon();
        }
        self.spawned_doodads.clear();
        self.spawned_wmos.clear();
        self.wmo_doodads.clear();
        self.doodads.clear();
        self.doodad_index.clear();
        self.wmo_doodad_index.clear();
        self.scenery_dirty = false;
        self.doodad_view = None;
        self.animated_doodads.clear();
        self.emitting_doodads.clear();
        self.particle_frustum_cache = ParticleFrustumCache::default();
        self.scenery_index = SceneryIndex::default();
        self.wmos.clear();
        self.wmo_cull_view = None;
        self.progress = TileProgress::default();
        self.nearby = super::object_progress::NearbyProgress::default();
        self.priority_focus = None;
        self.wmo_tiles.clear();
        self.outdoor_windows = None;
        self.interior_bounds.clear();
        self.light = None;
        self.liquids = WmoLiquids::default();
        self.render_surface.clear();
        self.surface_columns.clear();
        self.surface_cells.clear();
        self.surface_cells_len = 0;
        self.doodad_surfaces.clear();
        self.wmo_surface_batches.clear();
        self.surface_wmo_cells.clear();
        self.surface_wmo_len = 0;
        self.surface_epoch = self.surface_epoch.wrapping_add(1);
        self.failures = 0;
        // The loader lives for the process; forget finished keys together with the parsed
        // models so a later map loads them again instead of stalling on a Done entry.
        self.models.clear();
        self.wmo_assets.clear();
        self.loader.forget_loaded();
        if let Some(pools) = &mut self.particles {
            pools.reset();
        }
    }
}

/// A model whose batch meshes cast no directional shadow. Runs before its `SceneryFade`
/// records each batch's authored casting.
pub(crate) fn disable_shadows(model: &Gd<Node3D>) {
    for child in model.get_children().iter_shared() {
        if let Ok(mut mesh) = child.try_cast::<MeshInstance3D>() {
            mesh.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        }
    }
}

/// Batch and liquid meshes by group index, from their `Group{g}_Batch{i}` and
/// `Group{g}_Liquid` names.
/// The WMO's batch meshes by group (`Group{g}_Batch{i}`), and its merged exterior
/// batches with the groups they draw.
/// The visible render surfaces over one XZ rectangle: the doodads and WMO groups whose
/// bounds overlap it, with their surfaces. Shared with a drape worker.
pub(crate) struct SurfaceSnapshot {
    doodads: Vec<((Vec3, Vec3), LazySurface)>,
    /// Each WMO group's box and its batches (indices into `batches`).
    groups: Vec<((Vec3, Vec3), Vec<u32>)>,
    batches: Vec<LazySurface>,
}

/// Where a snapshot surface is cached in [`TerrainObjects`].
#[derive(Clone, Copy)]
enum SurfaceSlot {
    Doodad(u32),
    WmoBatch(u32, u32),
}

type SharedSurface = Option<Arc<game_engine_core::render_surface::RenderSurface>>;

/// A snapshot's render surface, built on first use when it was not built yet.
struct LazySurface {
    surface: std::sync::OnceLock<SharedSurface>,
    /// For a surface not built when the snapshot was taken: its cache slot and root node.
    slot: Option<(SurfaceSlot, godot::obj::InstanceId)>,
    inputs: Option<crate::render_surface::RootInputs>,
}

impl LazySurface {
    fn built(surface: Arc<game_engine_core::render_surface::RenderSurface>) -> Self {
        Self {
            surface: std::sync::OnceLock::from(Some(surface)),
            slot: None,
            inputs: None,
        }
    }

    fn pending(
        slot: SurfaceSlot,
        node: &Gd<Node3D>,
        cache: &mut crate::render_surface::RenderSurfaceCache,
    ) -> Self {
        // A node another query built already only needs its cached surface.
        let (surface, inputs) = match cache.built_root(node) {
            Some(surface) => (std::sync::OnceLock::from(surface), None),
            None => (std::sync::OnceLock::new(), Some(cache.root_inputs(node))),
        };
        Self {
            surface,
            slot: Some((slot, node.instance_id())),
            inputs,
        }
    }

    fn get(&self) -> Option<&Arc<game_engine_core::render_surface::RenderSurface>> {
        self.surface
            .get_or_init(|| {
                self.inputs
                    .as_ref()
                    .and_then(|inputs| inputs.build())
                    .map(Arc::new)
            })
            .as_ref()
    }
}

impl SurfaceSnapshot {
    /// [`TerrainObjects::visible_surface`] for a column inside the snapshot's rectangle;
    /// `scratch` marks the batches each query tested.
    pub fn visible_surface(
        &self,
        scratch: &mut SurfaceScratch,
        terrain_height: Option<f32>,
        x: f32,
        z: f32,
        floor: f32,
        window: f32,
    ) -> Option<f32> {
        let ceiling = floor + window;
        let mut found: Option<f32> = None;
        let mut consider = |height: f32| {
            if (floor..=ceiling).contains(&height) {
                found = Some(found.map_or(height, |high: f32| high.max(height)));
            }
        };
        if let Some(height) = terrain_height {
            consider(height);
        }
        for ((min, max), surface) in &self.doodads {
            if !column_meets(x, z, floor, ceiling, *min, *max) {
                continue;
            }
            if let Some(height) = surface
                .get()
                .and_then(|surface| surface.highest_upward_below(x, z, ceiling, floor))
            {
                consider(height);
            }
        }
        scratch.query += 1;
        scratch.tested.resize(self.batches.len(), 0);
        for ((min, max), ids) in &self.groups {
            if !column_meets(x, z, floor, ceiling, *min, *max) {
                continue;
            }
            for &id in ids {
                let id = id as usize;
                if std::mem::replace(&mut scratch.tested[id], scratch.query) == scratch.query {
                    continue;
                }
                if let Some(height) = self.batches[id]
                    .get()
                    .and_then(|surface| surface.highest_upward_below(x, z, ceiling, floor))
                {
                    consider(height);
                }
            }
        }
        found
    }
}

/// Per-caller state of [`SurfaceSnapshot::visible_surface`] queries.
#[derive(Default)]
pub(crate) struct SurfaceScratch {
    query: u32,
    /// Per snapshot batch, the last query that tested it.
    tested: Vec<u32>,
}

/// One WMO placement's batch render surfaces, each built and tested once per column query
/// however many of the placement's groups draw it.
struct WmoSurfaceBatches {
    /// Per group, indices into `nodes` of the batches holding its geometry.
    by_group: HashMap<u16, Vec<u32>>,
    nodes: Vec<Gd<Node3D>>,
    /// Per batch, its render surface once a column query first reached it.
    surfaces: Vec<Option<Option<Arc<game_engine_core::render_surface::RenderSurface>>>>,
    /// Per batch, the last column query that tested it.
    tested: Vec<u64>,
}

impl WmoSurfaceBatches {
    fn new(groups: &HashMap<u16, Vec<Gd<Node3D>>>) -> Self {
        let mut ids: HashMap<godot::obj::InstanceId, u32> = HashMap::new();
        let mut nodes = Vec::new();
        let by_group = groups
            .iter()
            .map(|(&group, batches)| {
                let indices = batches
                    .iter()
                    .map(|batch| {
                        *ids.entry(batch.instance_id()).or_insert_with(|| {
                            nodes.push(batch.clone());
                            nodes.len() as u32 - 1
                        })
                    })
                    .collect();
                (group, indices)
            })
            .collect();
        let count = nodes.len();
        Self {
            by_group,
            nodes,
            surfaces: vec![None; count],
            tested: vec![0; count],
        }
    }
}

fn group_batches(wmo: &Gd<Node3D>) -> GroupBatches {
    let mut groups: HashMap<u16, Vec<Gd<Node3D>>> = HashMap::new();
    let mut merged = Vec::new();
    for child in wmo.get_children().iter_shared() {
        if child.has_meta(MERGED_GROUPS_META)
            && let Ok(batch) = child.clone().try_cast::<Node3D>()
        {
            let members = child
                .get_meta(MERGED_GROUPS_META)
                .to::<PackedInt32Array>()
                .as_slice()
                .iter()
                .filter_map(|&group| u16::try_from(group).ok())
                .collect();
            merged.push((batch, members));
            continue;
        }
        let name = child.get_name().to_string();
        let group = name
            .strip_prefix("Group")
            .and_then(|rest| rest.split_once('_'))
            .and_then(|(group, _)| group.parse().ok());
        if let (Some(group), Ok(batch)) = (group, child.try_cast::<Node3D>()) {
            groups.entry(group).or_default().push(batch);
        }
    }
    (groups, merged)
}

type GroupBatches = (HashMap<u16, Vec<Gd<Node3D>>>, Vec<(Gd<Node3D>, Vec<u16>)>);

/// Index of the column cell that holds `position`; a column query visits the cell it
/// falls in.
fn surface_cell(position: f32) -> i32 {
    (position / SURFACE_CELL_YARDS).floor() as i32
}

/// Whether a vertical column at `(x, z)` between `floor` and `ceiling` meets `min..max`.
fn column_meets(x: f32, z: f32, floor: f32, ceiling: f32, min: Vec3, max: Vec3) -> bool {
    x >= min.x && x <= max.x && z >= min.z && z <= max.z && max.y >= floor && min.y <= ceiling
}

/// A node's mesh bounds placed by `world_from_local`; `None` when it has no mesh.
fn mesh_world_box(node: &Gd<Node3D>, world_from_local: Affine3A) -> Option<(Vec3, Vec3)> {
    let mesh = node.clone().try_cast::<MeshInstance3D>().ok()?.get_mesh()?;
    let aabb = mesh.get_aabb();
    let corners = [
        aabb.position,
        aabb.position + Vector3::new(aabb.size.x, 0.0, 0.0),
        aabb.position + Vector3::new(0.0, aabb.size.y, 0.0),
        aabb.position + Vector3::new(0.0, 0.0, aabb.size.z),
        aabb.position + Vector3::new(aabb.size.x, aabb.size.y, 0.0),
        aabb.position + Vector3::new(aabb.size.x, 0.0, aabb.size.z),
        aabb.position + Vector3::new(0.0, aabb.size.y, aabb.size.z),
        aabb.position + aabb.size,
    ];
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for corner in corners {
        let world = world_from_local.transform_point3(Vec3::new(corner.x, corner.y, corner.z));
        min = min.min(world);
        max = max.max(world);
    }
    Some((min, max))
}

pub(crate) fn affine(transform: Transform3D) -> Affine3A {
    let column = |vector: Vector3| Vec3::new(vector.x, vector.y, vector.z);
    Affine3A::from_cols(
        column(transform.basis.col_a()).into(),
        column(transform.basis.col_b()).into(),
        column(transform.basis.col_c()).into(),
        column(transform.origin).into(),
    )
}
