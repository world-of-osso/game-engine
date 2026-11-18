//! Survival bases on the client (game-server `docs/specs/survival-mode.md` sections 12
//! "Bases", 17 "Mobile base" and 19 "Interaction UI"; game-engine
//! `docs/specs/survival-bases-client.md`): what the survivor may build, the claims and
//! structures around it, build mode with its placement preview (Retail House Editor Basic
//! Decor mode), a build or repair on the player cast bar, the base panel with its storage,
//! and the refusals the UIErrorsFrame shows. Roofs rest on the tops of the base's walls,
//! and the base's roofs cover the ground under them (spec 12 "Roofs and heights": the
//! shared rules of `survival_wp10b_messages`).

use std::collections::BTreeMap;

#[path = "survival_room_light.rs"]
mod room_light;
pub use room_light::RoomInteriorFaces;

use shared::casting::CastState;
use shared::protocol::{
    ItemLocation, SurvivalAbilityId, SurvivalActionState, SurvivalBuildError, SurvivalBuildList,
    SurvivalBuildOption, SurvivalBuildProgress, SurvivalBuildResult, SurvivalBuildWork,
    SurvivalClaimCircle, SurvivalClaimInfo, SurvivalClaims, SurvivalPlaceStructure,
    SurvivalPlacementCheck, SurvivalPlacementCheckResult, SurvivalPlacementSite,
    SurvivalStorageContents, SurvivalStorageDeposit, SurvivalStorageWithdraw,
    SurvivalStructureFootprint, SurvivalStructureInfo, SurvivalStructureKind,
    SurvivalStructureOpened, SurvivalStructureRefused, SurvivalStructures, is_room_cell_piece,
    is_room_wall, survival_placement_error, survival_roof_ladder, survival_room_cell,
    survival_room_wall_level,
};
use shared::protocol::{
    SurvivalCover, SurvivalFenceSegment, SurvivalFenceSnap, SurvivalLookout, SurvivalPose,
    SurvivalRoofSite, SurvivalStructureShape, SurvivalStructureShapes, SurvivalWallTop,
    is_survival_perimeter_segment, survival_fence_snap, survival_roof_placement,
};

/// Cast bar spell IDs of builds and repairs: server-defined like the scavenging actions'
/// (`survival_scavenging`), above every Retail spell ID, one per structure kind.
const BUILD_CAST_BASE: u32 = 0x5357_0000;
/// A barricade within this distance of a door boards it (game-server `abilities::door`).
const BOARDED_YD: f32 = 1.0;
const REPAIR_CAST_BASE: u32 = 0x5358_0000;
/// One rotate input while placing turns the preview 15° (chosen; Retail's step is not in
/// the UI source).
pub const ROTATE_STEP: f32 = std::f32::consts::PI / 12.0;
/// `NORMAL_FONT_COLOR`, `HIGHLIGHT_FONT_COLOR`, `RED_FONT_COLOR` and `GREEN_FONT_COLOR`
/// as FontString colour codes.
const NORMAL_CODE: &str = "|cffffd100";
const HIGHLIGHT_CODE: &str = "|cffffffff";
const RED_CODE: &str = "|cffff2020";
const GREEN_CODE: &str = "|cff20ff20";

/// Whether the segment from `from` to `to` passes through the box `(min, max)` (slab
/// test).
pub fn crosses_box(from: [f32; 3], to: [f32; 3], (min, max): ([f32; 3], [f32; 3])) -> bool {
    let (mut near, mut far) = (0.0_f32, 1.0_f32);
    for axis in 0..3 {
        let (start, step) = (from[axis], to[axis] - from[axis]);
        if step.abs() < 1e-6 {
            if start < min[axis] || start > max[axis] {
                return false;
            }
            continue;
        }
        let (a, b) = ((min[axis] - start) / step, (max[axis] - start) / step);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return false;
        }
    }
    true
}

/// Where a structure stands.
fn pose(structure: &SurvivalStructureInfo) -> SurvivalPose {
    SurvivalPose {
        x: structure.x,
        y: structure.y,
        z: structure.z,
        facing: structure.facing,
    }
}

fn kind_index(kind: SurvivalStructureKind) -> u32 {
    SurvivalStructureKind::ALL
        .iter()
        .position(|candidate| *candidate == kind)
        .expect("every kind is in ALL") as u32
}

/// The structure the survivor is about to place where the pointer meets the ground (WoW
/// coordinates), and why it may not stand there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preview {
    pub kind: SurvivalStructureKind,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub facing: f32,
    pub scale_factor: f32,
    pub error: Option<SurvivalBuildError>,
    /// Send the unsnapped perimeter request so the server fits the same endpoints itself.
    request: SurvivalPlaceStructure,
}

impl Preview {
    fn new(
        kind: SurvivalStructureKind,
        pose: SurvivalPose,
        request: SurvivalPose,
        scale_factor: f32,
        error: Option<SurvivalBuildError>,
    ) -> Self {
        Self {
            kind,
            x: pose.x,
            y: pose.y,
            z: pose.z,
            facing: pose.facing,
            scale_factor,
            error,
            request: SurvivalPlaceStructure {
                kind,
                x: request.x,
                y: request.y,
                z: request.z,
                facing: request.facing,
            },
        }
    }
}

/// Build mode (Retail `HouseEditorBasicDecorModeMixin`): open with the build drawer, a
/// structure picked for placing, its facing and the preview under the pointer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildMode {
    pub open: bool,
    pub placing: Option<SurvivalStructureKind>,
    pub facing: f32,
    pub preview: Option<Preview>,
}

/// What the server told this survivor about its bases, and the survivor's build mode,
/// base panel and storage window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalBasesState {
    pub build_list: Option<SurvivalBuildList>,
    pub claims: Vec<SurvivalClaimInfo>,
    pub structures: BTreeMap<u64, SurvivalStructureInfo>,
    pub mode: BuildMode,
    /// The structure whose base panel is open.
    pub panel: Option<u64>,
    /// The open storage's contents.
    pub storage: Option<SurvivalStorageContents>,
    /// The running build or repair as a cast for the player cast bar.
    work: Option<CastState>,
    /// Ended builds and repairs the cast bar has not shown yet: `(cast ID, interrupted)`.
    ended: Vec<(u32, bool)>,
    /// Refusals the UIErrorsFrame has not shown yet.
    refusals: Vec<SurvivalBuildError>,
    next_placement_check_id: u32,
    placement_check: Option<SurvivalPlacementCheck>,
    placement_check_builder: Option<(f32, f32)>,
    placement_result: Option<SurvivalPlacementCheckResult>,
    /// The shapes roofs rest on and shelter by.
    pub shapes: Option<SurvivalStructureShapes>,
    room_lighting_dirty: bool,
    /// What standing on a watchtower's deck gives the survivor, while it stands there.
    pub lookout: Option<SurvivalLookout>,
}

impl SurvivalBasesState {
    /// Whether this character is a survivor that builds (the server sent its build list).
    pub fn active(&self) -> bool {
        self.build_list.is_some()
    }

    pub fn receive_build_list(&mut self, list: SurvivalBuildList) {
        self.build_list = Some(list);
        self.clear_placement_check();
    }

    pub fn receive_claims(&mut self, claims: SurvivalClaims) {
        self.claims = claims.claims;
        self.clear_placement_check();
    }

    pub fn receive_shapes(&mut self, shapes: SurvivalStructureShapes) {
        self.shapes = Some(shapes);
        self.room_lighting_dirty = true;
        self.clear_placement_check();
    }

    /// The survivor stepped onto a watchtower's deck or off it.
    pub fn receive_lookout(&mut self, lookout: SurvivalLookout) {
        self.lookout = lookout.tower.is_some().then_some(lookout);
    }

    /// The sight factor of the survivor's height: its lookout's, else 1.
    pub fn sight_factor(&self) -> f32 {
        self.lookout.map_or(1.0, |lookout| lookout.sight_factor)
    }

    fn shape(&self, kind: SurvivalStructureKind) -> Option<&SurvivalStructureShape> {
        self.shapes.as_ref()?.get(kind)
    }

    /// The tops of the walls of the survivor's base it knows.
    fn wall_tops(&self) -> Vec<SurvivalWallTop> {
        self.structures
            .values()
            .filter(|wall| wall.kind.holds_roofs() && wall.may_use && wall.claim_id.is_some())
            .filter_map(|wall| Some(self.shape(wall.kind)?.wall_top(wall.object, pose(wall))))
            .collect()
    }

    /// The roofs over the ground the client knows: each structure object and its covers.
    pub fn covers(&self) -> Vec<(u64, SurvivalCover)> {
        self.structures
            .values()
            .filter_map(|structure| Some((structure, self.shape(structure.kind)?)))
            .flat_map(|(structure, shape)| {
                shape
                    .covers_at(pose(structure))
                    .map(move |cover| (structure.object, cover))
            })
            .collect()
    }

    /// The structures of the survivor's own base that hold roofs over it (roofs, lean-tos,
    /// watchtowers): the camera fades them between it and the survivor and does not zoom
    /// for them.
    pub fn own_roofs(&self) -> Vec<u64> {
        self.structures
            .values()
            .filter(|structure| structure.may_use)
            .filter(|structure| {
                structure.kind.is_overhead() || structure.kind == SurvivalStructureKind::Watchtower
            })
            .map(|structure| structure.object)
            .collect()
    }

    /// Whether own structure `object` hides the survivor's head from the camera's eye
    /// (both WoW): the sight line crosses one of its roofs, from the roof's underside up
    /// to the structure's top, that is over the head. A watchtower's posts, a deck the
    /// survivor stands on and anything under the roofs do not hide it.
    pub fn hides_survivor(&self, object: u64, eye: [f32; 3], head: [f32; 3]) -> bool {
        let Some(structure) = self.structures.get(&object) else {
            return false;
        };
        let Some(shape) = self.shape(structure.kind) else {
            return false;
        };
        let pose = pose(structure);
        let local = |[x, y, z]: [f32; 3]| {
            let [lx, ly] = pose.to_local(x, y);
            [lx, ly, z - pose.z]
        };
        let (eye, head) = (local(eye), local(head));
        shape
            .covers
            .iter()
            .filter(|cover| cover.height > head[2])
            .any(|cover| {
                let min = [cover.min[0], cover.min[1], cover.height];
                let max = [cover.max[0], cover.max[1], shape.max[2].max(cover.height)];
                crosses_box(eye, head, (min, max))
            })
    }

    /// The game-object scale `kind` stands at.
    pub fn scale(&self, kind: SurvivalStructureKind) -> f32 {
        self.shape(kind).map_or(1.0, |shape| shape.scale)
    }

    /// Where roof `kind` rests for the pointer at `at` with the builder at `builder`: the
    /// server's own snap over the base's walls the client knows.
    pub fn roof_placement(
        &self,
        kind: SurvivalStructureKind,
        at: (f32, f32),
        builder: (f32, f32),
    ) -> Result<SurvivalPose, SurvivalBuildError> {
        let list = self
            .build_list
            .as_ref()
            .ok_or(SurvivalBuildError::OutsideWorld)?;
        let shapes = self.shapes.as_ref().ok_or(SurvivalBuildError::NoWall)?;
        let roof = shapes.get(kind).ok_or(SurvivalBuildError::InvalidTarget)?;
        let walls = self.wall_tops();
        let roofs: Vec<SurvivalCover> = self
            .structures
            .values()
            .filter(|other| other.kind.is_roof())
            .filter_map(|other| Some((other, self.shape(other.kind)?)))
            .flat_map(|(other, shape)| shape.covers_at(pose(other)).collect::<Vec<_>>())
            .collect();
        let site = SurvivalRoofSite {
            roof,
            walls: &walls,
            roofs: &roofs,
            builder,
            reach: list.rules.reach,
            snap_reach: shapes.snap_reach,
        };
        survival_roof_placement(&site, at)
    }

    /// Changed structures replace their old state; removed ones close their panel.
    pub fn receive_structures(&mut self, update: SurvivalStructures) {
        self.room_lighting_dirty = true;
        for structure in update.structures {
            self.structures.insert(structure.object, structure);
        }
        for object in update.removed {
            self.structures.remove(&object);
            if self.panel == Some(object) {
                self.close_panel();
            }
        }
        self.clear_placement_check();
    }

    /// Interior faces change only with the placed structures or their shared shapes.
    pub fn take_room_lighting(&mut self) -> Option<BTreeMap<u64, RoomInteriorFaces>> {
        std::mem::take(&mut self.room_lighting_dirty)
            .then(|| room_light::room_interior_faces(&self.structures, self.shapes.as_ref()))
    }

    pub fn option(&self, kind: SurvivalStructureKind) -> Option<&SurvivalBuildOption> {
        self.build_list
            .as_ref()?
            .options
            .iter()
            .find(|option| option.kind == kind)
    }

    fn cast_id(work: SurvivalBuildWork) -> u32 {
        match work {
            SurvivalBuildWork::Build(kind) => BUILD_CAST_BASE + kind_index(kind),
            SurvivalBuildWork::Repair { kind, .. } => REPAIR_CAST_BASE + kind_index(kind),
        }
    }

    /// The structure kind behind a build or repair cast bar.
    pub fn cast_kind(cast_id: u32) -> Option<SurvivalStructureKind> {
        let index = cast_id
            .checked_sub(REPAIR_CAST_BASE)
            .or_else(|| cast_id.checked_sub(BUILD_CAST_BASE))
            .filter(|index| *index < SurvivalStructureKind::ALL.len() as u32)?;
        Some(SurvivalStructureKind::ALL[index as usize])
    }

    /// The cast bar icon of a build or repair: the structure's build panel icon.
    pub fn cast_icon(&self, cast_id: u32) -> Option<u32> {
        self.option(Self::cast_kind(cast_id)?)
            .map(|option| option.icon_file_data_id)
    }

    /// A build runs as `Building <name>`, a repair as `Repairing <name>` (chosen).
    pub fn receive_progress(&mut self, progress: SurvivalBuildProgress) {
        let id = Self::cast_id(progress.work);
        match progress.state {
            SurvivalActionState::Started { duration_ms } => {
                let mut cast = CastState::normal(id, 0, duration_ms as f32 / 1000.0, true);
                cast.spell_name = match progress.work {
                    SurvivalBuildWork::Build(kind) => format!("Building {}", kind.name()),
                    SurvivalBuildWork::Repair { kind, .. } => {
                        format!("Repairing {}", kind.name())
                    }
                };
                self.work = Some(cast);
            }
            SurvivalActionState::Completed | SurvivalActionState::Interrupted => {
                if self.work.as_ref().is_some_and(|cast| cast.spell_id == id) {
                    self.work = None;
                }
                let interrupted = progress.state == SurvivalActionState::Interrupted;
                self.ended.push((id, interrupted));
            }
        }
    }

    /// One frame of the running build's clock.
    pub fn advance(&mut self, seconds: f32) {
        if let Some(cast) = &mut self.work {
            cast.elapsed = (cast.elapsed + seconds).min(cast.duration);
        }
    }

    pub fn cast(&self) -> Option<&CastState> {
        self.work.as_ref()
    }

    pub fn take_ended(&mut self) -> Vec<(u32, bool)> {
        std::mem::take(&mut self.ended)
    }

    /// A build or repair ended or was refused; an interruption already shows on the cast
    /// bar, so only other refusals wait for the UIErrorsFrame.
    pub fn receive_result(&mut self, result: SurvivalBuildResult) {
        if let Some(error) = result
            .error
            .filter(|e| *e != SurvivalBuildError::Interrupted)
        {
            self.refusals.push(error);
        }
    }

    pub fn receive_refused(&mut self, refused: SurvivalStructureRefused) {
        self.refusals.push(refused.error);
    }

    /// The UIErrorsFrame lines of the refusals since the last call.
    pub fn take_errors(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.refusals)
            .into_iter()
            .map(SurvivalBuildError::message)
            .collect()
    }

    pub fn receive_opened(&mut self, opened: SurvivalStructureOpened) {
        self.panel = Some(opened.object);
    }

    pub fn receive_storage(&mut self, contents: SurvivalStorageContents) {
        self.panel = Some(contents.object);
        self.storage = Some(contents);
    }

    /// The server closed the storage (the survivor walked away or lost access): its panel
    /// closes with it.
    pub fn receive_storage_closed(&mut self, object: u64) {
        if self
            .storage
            .as_ref()
            .is_some_and(|open| open.object == object)
        {
            self.storage = None;
            if self.panel == Some(object) {
                self.panel = None;
            }
        }
    }

    /// Close the base panel; returns the storage the server must close with it.
    pub fn close_panel(&mut self) -> Option<u64> {
        self.panel = None;
        self.storage.take().map(|open| open.object)
    }

    /// The structure the base panel shows.
    pub fn panel_structure(&self) -> Option<&SurvivalStructureInfo> {
        self.structures.get(&self.panel?)
    }

    /// Open or close build mode; closing drops the placement.
    pub fn toggle_mode(&mut self) {
        self.mode.open = !self.mode.open;
        if !self.mode.open {
            self.cancel_placement();
        }
    }

    /// Pick `kind` from the build drawer for placing: only what the survivor's skills
    /// allow.
    pub fn pick(&mut self, kind: SurvivalStructureKind) -> bool {
        if !self.option(kind).is_some_and(|option| option.learned) {
            return false;
        }
        self.mode.open = true;
        self.mode.placing = Some(kind);
        self.mode.preview = None;
        self.clear_placement_check();
        true
    }

    /// Retail `CancelInstruction`: drop the structure being placed; true while one was.
    pub fn cancel_placement(&mut self) -> bool {
        self.mode.preview = None;
        self.clear_placement_check();
        self.mode.placing.take().is_some()
    }

    fn clear_placement_check(&mut self) {
        self.placement_check = None;
        self.placement_check_builder = None;
        self.placement_result = None;
    }

    /// Ask the server for a verdict when the preview or builder position changes.
    pub fn request_placement_check(
        &mut self,
        builder: (f32, f32),
    ) -> Option<SurvivalPlacementCheck> {
        let Some(preview) = self.mode.preview else {
            self.clear_placement_check();
            return None;
        };
        let place = preview.request;
        if self
            .placement_check
            .is_some_and(|request| request.place == place)
            && self.placement_check_builder == Some(builder)
        {
            self.apply_placement_result();
            return None;
        }
        self.next_placement_check_id = self.next_placement_check_id.wrapping_add(1);
        let request = SurvivalPlacementCheck {
            request_id: self.next_placement_check_id,
            place,
        };
        self.placement_check = Some(request);
        self.placement_check_builder = Some(builder);
        self.placement_result = None;
        Some(request)
    }

    /// Apply only the verdict for the current preview; delayed replies are stale.
    pub fn receive_placement_check(&mut self, result: SurvivalPlacementCheckResult) {
        if self
            .placement_check
            .is_some_and(|request| request.request_id == result.request_id)
        {
            self.placement_result = Some(result);
            self.apply_placement_result();
        }
    }

    fn apply_placement_result(&mut self) {
        let (Some(request), Some(result), Some(preview)) = (
            self.placement_check,
            self.placement_result,
            self.mode.preview.as_mut(),
        ) else {
            return;
        };
        if request.request_id == result.request_id && request.place == preview.request {
            preview.error = result.error;
        }
    }

    /// Turn the structure being placed by one frame's rotate inputs: a step per wheel
    /// direction (none while the wheel is idle) plus the housing rotate keys' `keys` steps
    /// (positive turns left).
    pub fn rotate_by_input(&mut self, wheel: f32, keys: f32) {
        // Not `f32::signum`, which is 1 for an idle wheel's 0.
        let wheel = if wheel > 0.0 {
            1.0
        } else if wheel < 0.0 {
            -1.0
        } else {
            0.0
        };
        self.rotate(wheel + keys);
    }

    /// Turn the structure being placed by `steps` rotate inputs (positive turns left).
    pub fn rotate(&mut self, steps: f32) {
        if self.mode.placing.is_some() {
            let turned = self.mode.facing + steps * ROTATE_STEP;
            self.mode.facing = turned.rem_euclid(std::f32::consts::TAU);
        }
    }

    /// Retail `SelectInstruction`: a structure clicked in build mode opens its panel.
    pub fn select(&mut self, object: u64) -> bool {
        if !self.mode.open || self.mode.placing.is_some() {
            return false;
        }
        if !self.structures.contains_key(&object) {
            return false;
        }
        self.panel = Some(object);
        true
    }

    /// Why `kind` may not stand at `at` with the builder at `builder` (WoW coordinates on
    /// the ground plane), or its ground height there: the server's own check over the
    /// claims and structures the client knows.
    pub fn placement(
        &self,
        kind: SurvivalStructureKind,
        at: (f32, f32),
        builder: (f32, f32),
        ground: impl FnMut(f32, f32) -> Option<(f32, bool)>,
    ) -> Result<f32, SurvivalBuildError> {
        self.placement_excluding_structures(kind, at, builder, 1.0, &[], ground)
    }

    fn placement_excluding_structures(
        &self,
        kind: SurvivalStructureKind,
        at: (f32, f32),
        builder: (f32, f32),
        scale_factor: f32,
        excluded_structures: &[u64],
        ground: impl FnMut(f32, f32) -> Option<(f32, bool)>,
    ) -> Result<f32, SurvivalBuildError> {
        let list = self
            .build_list
            .as_ref()
            .ok_or(SurvivalBuildError::OutsideWorld)?;
        let option = self.option(kind).ok_or(SurvivalBuildError::InvalidTarget)?;
        let claims = self.claim_circles();
        // The server checks actual fitted hulls. A circular wall footprint would refuse
        // any cell or ladder attached to a wall.
        let fitted = is_room_cell_piece(kind) || kind == SurvivalStructureKind::RoofLadder;
        let structures = if fitted {
            Vec::new()
        } else {
            self.footprints(excluded_structures)
        };
        let site = SurvivalPlacementSite {
            rules: &list.rules,
            kind,
            footprint: if is_room_cell_piece(kind) {
                0.0
            } else {
                option.footprint * scale_factor
            },
            builder,
            claims: &claims,
            structures: &structures,
        };
        survival_placement_error(&site, at, ground)
    }

    fn perimeter_snap(
        &self,
        kind: SurvivalStructureKind,
        requested: SurvivalPose,
    ) -> Result<(SurvivalFenceSnap, Vec<u64>), SurvivalBuildError> {
        let shapes = self
            .shapes
            .as_ref()
            .ok_or(SurvivalBuildError::InvalidTarget)?;
        let (objects, segments): (Vec<_>, Vec<_>) = self
            .structures
            .values()
            .filter(|structure| is_survival_perimeter_segment(structure.kind))
            .map(|structure| {
                (
                    structure.object,
                    SurvivalFenceSegment {
                        kind: structure.kind,
                        pose: pose(structure),
                        scale_factor: structure.scale_factor,
                    },
                )
            })
            .unzip();
        let snapped = survival_fence_snap(
            kind,
            requested,
            &shapes.shapes,
            &segments,
            shapes.segment_snap_reach,
        )?;
        let joined_structures = snapped
            .joined_indices
            .iter()
            .map(|&index| objects[index])
            .collect();
        Ok((snapped, joined_structures))
    }

    /// The server's room-kit rules over the structures the client knows: a floor, ceiling
    /// or gabled roof fills its cell; a room wall takes the level of the room it joins.
    fn room_kit_pose(
        &self,
        kind: SurvivalStructureKind,
        pose: SurvivalPose,
        joined_structures: &[u64],
        ground: impl FnMut(f32, f32) -> Option<(f32, bool)>,
    ) -> Result<SurvivalPose, SurvivalBuildError> {
        let shapes = self
            .shapes
            .as_ref()
            .ok_or(SurvivalBuildError::InvalidTarget)?;
        let tolerance = shapes.room_level_tolerance;
        if is_room_cell_piece(kind) || kind == SurvivalStructureKind::RoofLadder {
            let existing: Vec<(SurvivalStructureKind, SurvivalPose)> = self
                .structures
                .values()
                .filter(|other| is_room_wall(other.kind) || is_room_cell_piece(other.kind))
                .map(|other| (other.kind, self::pose(other)))
                .collect();
            if kind == SurvivalStructureKind::RoofLadder {
                return Ok(survival_roof_ladder((pose.x, pose.y), &shapes.shapes, &existing)?.pose);
            }
            return survival_room_cell(
                kind,
                (pose.x, pose.y),
                &shapes.shapes,
                &existing,
                tolerance,
                ground,
            );
        }
        let joined: Vec<(SurvivalStructureKind, SurvivalPose)> = joined_structures
            .iter()
            .filter_map(|object| self.structures.get(object))
            .map(|other| (other.kind, self::pose(other)))
            .collect();
        let indices: Vec<usize> = (0..joined.len()).collect();
        let z = survival_room_wall_level(
            kind,
            pose,
            &shapes.shapes,
            &joined,
            &indices,
            tolerance,
            ground,
        )?;
        Ok(SurvivalPose { z, ..pose })
    }

    fn ground_preview(
        &self,
        kind: SurvivalStructureKind,
        requested: SurvivalPose,
        builder: (f32, f32),
        mut ground: impl FnMut(f32, f32) -> Option<(f32, bool)>,
    ) -> Preview {
        let room_kit = is_room_wall(kind) || is_room_cell_piece(kind);
        let ladder = kind == SurvivalStructureKind::RoofLadder;
        let perimeter = is_survival_perimeter_segment(kind);
        let (mut pose, scale, joined_structures) = if perimeter {
            match self.perimeter_snap(kind, requested) {
                Ok((snap, joined)) => (snap.pose, snap.scale_factor, joined),
                Err(error) => return Preview::new(kind, requested, requested, 1.0, Some(error)),
            }
        } else {
            (requested, 1.0, Vec::new())
        };
        if room_kit || ladder {
            match self.room_kit_pose(kind, pose, &joined_structures, &mut ground) {
                Ok(placed) => pose = placed,
                Err(error) => return Preview::new(kind, pose, requested, scale, Some(error)),
            }
        }
        let error = match self.placement_excluding_structures(
            kind,
            (pose.x, pose.y),
            builder,
            scale,
            &joined_structures,
            ground,
        ) {
            Ok(height) => {
                if !room_kit {
                    pose.z = height;
                }
                None
            }
            Err(error) => Some(error),
        };
        let request = if perimeter { requested } else { pose };
        Preview::new(kind, pose, request, scale, error)
    }

    /// The known claims as the placement check sees them.
    fn claim_circles(&self) -> Vec<SurvivalClaimCircle> {
        let circle = |claim: &SurvivalClaimInfo| SurvivalClaimCircle {
            x: claim.x,
            y: claim.y,
            radius: claim.radius,
            member: claim.member,
        };
        self.claims.iter().map(circle).collect()
    }

    /// The known structures' footprints as the placement check sees them; roofs and the
    /// lean-to take no ground.
    fn footprints(&self, excluded_structures: &[u64]) -> Vec<SurvivalStructureFootprint> {
        let footprint = |structure: &SurvivalStructureInfo| SurvivalStructureFootprint {
            x: structure.x,
            y: structure.y,
            radius: structure.footprint,
        };
        self.structures
            .iter()
            .filter_map(|(object, structure)| {
                (!excluded_structures.contains(object) && !structure.kind.takes_no_ground())
                    .then(|| footprint(structure))
            })
            .collect()
    }

    /// Show the structure being placed at `at` (pointer on the ground, WoW coordinates)
    /// with the outcome of [`Self::placement`]; `None` hides it (no ground under the
    /// pointer).
    pub fn set_preview(
        &mut self,
        at: Option<(f32, f32, f32)>,
        builder: (f32, f32),
        ground: impl FnMut(f32, f32) -> Option<(f32, bool)>,
    ) {
        let (Some(kind), Some((x, y, z))) = (self.mode.placing, at) else {
            self.mode.preview = None;
            self.clear_placement_check();
            return;
        };
        if kind.is_roof() {
            // A roof snaps onto the wall top nearest the pointer, turned as the wall.
            let (pose, error) = match self.roof_placement(kind, (x, y), builder) {
                Ok(pose) => (pose, None),
                Err(error) => (
                    SurvivalPose {
                        x,
                        y,
                        z,
                        facing: self.mode.facing,
                    },
                    Some(error),
                ),
            };
            self.mode.preview = Some(Preview::new(kind, pose, pose, 1.0, error));
            return;
        }
        let requested = SurvivalPose {
            x,
            y,
            z,
            facing: self.mode.facing,
        };
        self.mode.preview = Some(self.ground_preview(kind, requested, builder, ground));
    }

    /// A moving base has no land circle or terrain height. Use the clicked deck surface,
    /// and wait for the same server verdict before accepting the placement.
    pub fn preview_ship_fixture(&mut self, at: Option<(f32, f32, f32)>) {
        let (Some(kind), Some((x, y, z))) = (self.mode.placing, at) else {
            self.mode.preview = None;
            self.clear_placement_check();
            return;
        };
        let pose = SurvivalPose {
            x,
            y,
            z,
            facing: self.mode.facing,
        };
        self.mode.preview = Some(Preview::new(
            kind,
            pose,
            pose,
            1.0,
            Some(SurvivalBuildError::NotInClaim),
        ));
    }

    /// Retail `PlaceInstruction`: the build request for a valid preview; placing ends
    /// (`C_HousingBasicMode.FinishPlacingNewDecor`). An invalid one stays and its reason
    /// goes to the UIErrorsFrame.
    pub fn place(&mut self) -> Option<SurvivalPlaceStructure> {
        let preview = self.mode.preview?;
        if let Some(error) = preview.error {
            self.refusals.push(error);
            return None;
        }
        self.cancel_placement();
        Some(preview.request)
    }

    /// The storage window's take request for `slot`.
    pub fn withdraw(&self, slot: u8) -> Option<SurvivalStorageWithdraw> {
        let open = self.storage.as_ref()?;
        open.slots
            .iter()
            .any(|stack| stack.slot == slot)
            .then_some(SurvivalStorageWithdraw {
                object: open.object,
                slot,
            })
    }

    /// The deposit request for the bag stack at `location` while a storage is open.
    pub fn deposit(&self, location: ItemLocation) -> Option<SurvivalStorageDeposit> {
        let open = self.storage.as_ref()?;
        Some(SurvivalStorageDeposit {
            object: open.object,
            location,
        })
    }

    /// The member claim the survivor's group builds in, if any.
    pub fn own_claim(&self) -> Option<&SurvivalClaimInfo> {
        self.claims.iter().find(|claim| claim.member)
    }

    /// The claim whose Claim Stake is `stake`.
    pub fn claim_of_stake(&self, stake: u64) -> Option<&SurvivalClaimInfo> {
        self.claims.iter().find(|claim| claim.stake == stake)
    }

    /// Whether `kind`'s materials and tools are in the bags.
    pub fn affordable(&self, kind: SurvivalStructureKind, owned: &BTreeMap<u32, u32>) -> bool {
        let Some(option) = self.option(kind) else {
            return false;
        };
        let count = |item: &u32| owned.get(item).copied().unwrap_or(0);
        option
            .materials
            .iter()
            .all(|material| count(&material.item_id) >= u32::from(material.count))
            && option.tools.iter().all(|tool| count(tool) > 0)
    }
}

/// One build drawer tile.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildTile {
    pub kind: SurvivalStructureKind,
    pub name: String,
    pub icon_fdid: u32,
    pub tooltip: String,
    /// The survivor's skills allow it; others are disabled.
    pub learned: bool,
    /// Its materials and tools are in the bags.
    pub affordable: bool,
    /// It is being placed (Retail's active tile).
    pub placing: bool,
}

/// What the build controls, drawer and instructions show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalBuildView {
    pub viewport: [f32; 2],
    pub open: bool,
    pub placing: bool,
    pub tiles: Vec<BuildTile>,
    /// The drawer's line about the survivor's base.
    pub status: String,
    /// The rotate controls' key texts.
    pub rotate_left: String,
    pub rotate_right: String,
    /// Why the preview may not stand where it is.
    pub invalid: Option<&'static str>,
}

/// One storage slot as the base panel shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredSlot {
    pub slot: u8,
    pub item_id: u32,
    pub icon_fdid: u32,
    pub count: u32,
    pub name: String,
}

/// The open storage: its slots in order (`None` empty) and weight line.
#[derive(Clone, Debug, PartialEq)]
pub struct StorageView {
    pub slots: Vec<Option<StoredSlot>>,
    pub weight: String,
}

/// What the base panel shows for one structure and what the survivor may do with it.
#[derive(Clone, Debug, PartialEq)]
pub struct SurvivalPanelView {
    pub viewport: [f32; 2],
    pub object: u64,
    pub title: String,
    pub icon_fdid: u32,
    pub lines: Vec<String>,
    pub can_repair: bool,
    pub can_take_down: bool,
    /// `Some(locked)` when the survivor owns a lockable structure.
    pub lock: Option<bool>,
    /// The owner of a Claim Stake or wagon grants survivors access.
    pub can_grant: bool,
    /// The survivors granted access to the claim, for taking it back.
    pub granted: Vec<String>,
    /// Barricade boards this door (spec 4, 12): the survivor knows it, may use the door
    /// and no barricade boards it yet.
    pub barricade: bool,
    /// Quick Brace props this structure up (spec 4): the survivor knows it and may use it.
    pub brace: bool,
    pub storage: Option<StorageView>,
}

impl SurvivalBasesState {
    /// The build controls, drawer and instructions for the survivor's bags (`owned`).
    pub fn build_view(
        &self,
        viewport: [f32; 2],
        owned: &BTreeMap<u32, u32>,
        item_name: impl Fn(u32) -> String,
        (rotate_left, rotate_right): (String, String),
        aboard_ship: bool,
    ) -> SurvivalBuildView {
        let tiles = self
            .build_list
            .iter()
            .flat_map(|list| &list.options)
            .map(|option| BuildTile {
                kind: option.kind,
                name: option.kind.name().into(),
                icon_fdid: option.icon_file_data_id,
                tooltip: build_tooltip(option, owned, &item_name),
                learned: option.learned,
                affordable: self.affordable(option.kind, owned),
                placing: self.mode.placing == Some(option.kind),
            })
            .collect();
        let status = if aboard_ship {
            "Aboard the Transport Ship".into()
        } else if let Some(claim) = self.own_claim() {
            format!("Base of {} ({:.0} yd)", claim.owner, claim.radius)
        } else {
            "No base: place a Claim Stake to claim one.".into()
        };
        SurvivalBuildView {
            viewport,
            open: self.mode.open,
            placing: self.mode.placing.is_some(),
            tiles,
            status,
            rotate_left,
            rotate_right,
            invalid: self
                .mode
                .preview
                .and_then(|preview| preview.error)
                .map(SurvivalBuildError::message),
        }
    }

    /// The base panel of the open structure for the survivor named `own_name`, who knows
    /// `abilities`.
    pub fn panel_view(
        &self,
        viewport: [f32; 2],
        (own_name, abilities): (&str, &[SurvivalAbilityId]),
        item_icon: impl Fn(u32) -> u32,
        item_name: impl Fn(u32) -> String,
    ) -> Option<SurvivalPanelView> {
        let structure = self.panel_structure()?;
        let claim = structure
            .claim_id
            .and_then(|id| self.claims.iter().find(|claim| claim.claim_id == id));
        let stake_claim = (structure.kind == SurvivalStructureKind::ClaimStake)
            .then(|| self.claim_of_stake(structure.object))
            .flatten();
        let owner = structure.owner == own_name;
        let claim_owner = claim.is_some_and(|claim| claim.owner == own_name);
        let icon_fdid = self
            .option(structure.kind)
            .map_or(0, |option| option.icon_file_data_id);
        let storage = self
            .storage
            .as_ref()
            .filter(|open| open.object == structure.object)
            .map(|open| storage_view(open, &item_icon, &item_name));
        let damaged = structure.health < structure.max_health;
        let grants = matches!(
            structure.kind,
            SurvivalStructureKind::ClaimStake | SurvivalStructureKind::MobileBase
        );
        Some(SurvivalPanelView {
            viewport,
            object: structure.object,
            title: structure.kind.name().into(),
            icon_fdid,
            lines: structure_lines(structure, stake_claim),
            can_repair: structure.may_use && damaged,
            can_take_down: owner || claim_owner,
            lock: (owner && structure.kind.is_lockable()).then_some(structure.locked),
            can_grant: owner && grants,
            granted: stake_claim.map_or_else(Vec::new, |claim| claim.granted.clone()),
            barricade: abilities.contains(&SurvivalAbilityId::Barricade)
                && structure.may_use
                && structure.kind == SurvivalStructureKind::Door
                && !self.boarded(structure),
            brace: abilities.contains(&SurvivalAbilityId::QuickBrace)
                && structure.may_use
                && structure.kind != SurvivalStructureKind::Debris,
            storage,
        })
    }
}

impl SurvivalBasesState {
    /// A barricade already boards `door` (the server refuses a second; it stands where the
    /// door does).
    fn boarded(&self, door: &SurvivalStructureInfo) -> bool {
        self.structures.values().any(|other| {
            let distance = ((other.x - door.x).powi(2) + (other.y - door.y).powi(2)).sqrt();
            other.kind == SurvivalStructureKind::Barricade && distance < BOARDED_YD
        })
    }
}

/// The open storage's slots in order, `None` where empty, and its weight line.
fn storage_view(
    open: &SurvivalStorageContents,
    item_icon: &impl Fn(u32) -> u32,
    item_name: &impl Fn(u32) -> String,
) -> StorageView {
    let stored = |slot: u8| {
        let stack = open.slots.iter().find(|stack| stack.slot == slot)?;
        Some(StoredSlot {
            slot,
            item_id: stack.item_id,
            icon_fdid: item_icon(stack.item_id),
            count: stack.count,
            name: item_name(stack.item_id),
        })
    };
    StorageView {
        slots: (0..open.capacity_slots).map(stored).collect(),
        weight: storage_weight_text(open),
    }
}

/// A build drawer tile's tooltip text under its name: the materials with the bags' counts
/// (`have/need`, short ones in `RED_FONT_COLOR`), tools, skills, build time and health.
pub fn build_tooltip(
    option: &SurvivalBuildOption,
    owned: &BTreeMap<u32, u32>,
    item_name: impl Fn(u32) -> String,
) -> String {
    let count = |item: u32| owned.get(&item).copied().unwrap_or(0);
    let colour = |met: bool| if met { HIGHLIGHT_CODE } else { RED_CODE };
    let materials = option.materials.iter().map(|material| {
        let (have, need) = (count(material.item_id), u32::from(material.count));
        let name = item_name(material.item_id);
        format!("{}{name} {have}/{need}|r", colour(have >= need))
    });
    let tools = option.tools.iter().map(|&tool| {
        let code = colour(count(tool) > 0);
        format!("{code}Requires {}|r", item_name(tool))
    });
    let seconds = option.build_ms as f32 / 1000.0;
    let build_time = format!("{NORMAL_CODE}Build time:|r {seconds:.0} sec");
    let health =
        (option.max_health > 0).then(|| format!("{NORMAL_CODE}Health:|r {}", option.max_health));
    let lines: Vec<String> = materials
        .chain(tools)
        .chain(skills_line(option))
        .chain(std::iter::once(build_time))
        .chain(health)
        .collect();
    lines.join("\n")
}

/// `Requires Carpentry 4, Mechanics 2`, red while the survivor's skills fall short.
fn skills_line(option: &SurvivalBuildOption) -> Option<String> {
    let skills: Vec<String> = [
        ("Carpentry", option.carpentry),
        ("Mechanics", option.mechanics),
    ]
    .into_iter()
    .filter(|(_, level)| *level > 0)
    .map(|(skill, level)| format!("{skill} {level}"))
    .collect();
    if skills.is_empty() {
        return None;
    }
    let code = if option.learned {
        NORMAL_CODE
    } else {
        RED_CODE
    };
    Some(format!("{code}Requires {}|r", skills.join(", ")))
}

/// The base panel's lines for `structure`: health with Quick Brace's share, owner, and
/// what this kind of structure holds.
pub fn structure_lines(
    structure: &SurvivalStructureInfo,
    claim: Option<&SurvivalClaimInfo>,
) -> Vec<String> {
    let health = (structure.max_health > 0).then(|| {
        let brace = if structure.brace > 0 {
            format!(" {GREEN_CODE}+{} braced|r", structure.brace)
        } else {
            String::new()
        };
        let (now, max) = (structure.health, structure.max_health);
        format!("{NORMAL_CODE}Health:|r {now} / {max}{brace}")
    });
    let owner = format!("{NORMAL_CODE}Owner:|r {}", structure.owner);
    let lock = structure.kind.is_lockable().then(|| {
        let state = if structure.locked {
            "Locked"
        } else {
            "Unlocked"
        };
        state.to_string()
    });
    let water = structure
        .water_ml
        .map(|ml| format!("{NORMAL_CODE}Water:|r {:.1} L", ml as f32 / 1000.0));
    let respawn = structure
        .respawn
        .then(|| format!("{GREEN_CODE}You will respawn here.|r"));
    health
        .into_iter()
        .chain(std::iter::once(owner))
        .chain(lock)
        .chain(water)
        .chain(respawn)
        .chain(claim.into_iter().flat_map(claim_lines))
        .collect()
}

/// A Claim Stake's claim: its radius, for members the days until it decays, and the
/// survivors granted access.
fn claim_lines(claim: &SurvivalClaimInfo) -> Vec<String> {
    let radius = format!("{NORMAL_CODE}Claim:|r {:.0} yd", claim.radius);
    let decay = claim.member.then(|| {
        let days = claim.decay_in_days.max(0.0).ceil();
        format!("{NORMAL_CODE}Decays in:|r {days:.0} days without a visit")
    });
    let access = (!claim.granted.is_empty())
        .then(|| format!("{NORMAL_CODE}Access:|r {}", claim.granted.join(", ")));
    std::iter::once(radius).chain(decay).chain(access).collect()
}

/// The storage window's weight line: `Weight: 12.5 / 100 kg`.
pub fn storage_weight_text(contents: &SurvivalStorageContents) -> String {
    format!(
        "{NORMAL_CODE}Weight:|r {:.1} / {:.0} kg",
        contents.stored_grams as f32 / 1000.0,
        contents.capacity_grams as f32 / 1000.0
    )
}

#[cfg(test)]
#[path = "survival_bases_tests.rs"]
mod tests;
