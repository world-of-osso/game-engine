//! Server-identified replicated unit nodes and their authored visual children.

pub(crate) struct FootIkFrame {
    pub frame: u64,
    pub delta: f32,
    pub camera: Vec3,
    pub local_enabled: bool,
    pub range: f32,
    pub ground_epoch: u64,
}

use std::{
    collections::{HashMap, VecDeque},
    f32::consts::PI,
    path::PathBuf,
    time::{Duration, Instant},
};

use crate::{
    animation::{ActionPriority, WowAnimationPlayer, lod::AnimationLod},
    assets::{creature::CreatureBuild, uv_animation::WowMaterialAnimation},
    lighting::TerrainLight,
    movement_trace::{
        BoneAngularDeviation, PoseDiagnosticOutcome, PoseDiagnostics,
        quaternion_angular_deviation_degrees,
    },
    particles::{ParticlePools, PlacedParticles, view_basis},
    world_models::{
        BuildStep, UnitAppearance, VisualParts, WorldModels, bind_visual_light, place_items,
        place_virtual_items,
    },
};

use crate::replicated::UnitFields;
use crate::terrain::scenery::SceneryDistance;
use crate::wmo::portals::HalfSpace;
use game_engine_core::movement_animation_data::{
    ANIM_RUN, ANIM_STAND, ANIM_WALK, StrafeFacing, movement_animation,
};
use game_engine_core::movement_input_data::{MoveDirection, MovementIntent};
use game_engine_core::npc_visibility_data::{npc_should_be_visible, npc_visibility_policy};
use game_engine_core::unit_motion_data::{
    MotionPose, MotionTarget, follow_server_motion, interpolate_remote_motion,
};
use game_engine_network::replica::{Replica, Unit};
use glam::{Affine3A, Vec3};
use godot::{
    builtin::{Quaternion, Transform3D, Vector3},
    classes::{Area3D, Engine as GodotEngine, Node3D, Time},
    prelude::*,
};
use shared::components::{
    CharacterVisual, CombatStatus, CreatureMotion, EquipmentAppearance, Health, ModelDisplay,
    Mounted, MovementControl, MovementSpeed, Npc, Player, PlayerMotion, PlayerStandState, Position,
    Rotation, SheathState, StandState, UnitFlags, UnitPose,
};
use shared::death::DeathState;
use shared::protocol::{EmoteKind, RangedWeapon, SURVIVAL_CHOP_EMOTE, SurvivalChop};

#[path = "animation/replicated.rs"]
mod animation_replacements;
#[path = "world_combat.rs"]
pub(crate) mod combat;
#[path = "world_emotes.rs"]
mod emotes;
#[path = "world_mount.rs"]
mod mount;
#[path = "world_stand.rs"]
pub(crate) mod stand;
#[cfg(debug_assertions)]
#[path = "world_survival_portrait_fixture.rs"]
mod survival_portrait_fixture;
#[path = "world_unit_admission_fixture.rs"]
mod unit_admission_fixture;
#[path = "world_unit_transform_fixture.rs"]
mod unit_transform_fixture;
#[path = "world_vehicle_fixture.rs"]
mod vehicle_fixture;
use combat::MeleeWeapon;
#[cfg(test)]
pub(crate) use combat::ranged_attack_anim as ranged_attack_clip;

/// Main-thread time per frame for attaching loaded unit visuals: the headroom of a 120 FPS
/// frame (8.33 ms) over the outdoor Stormwind frame of the Windows receipt (about 5 ms,
/// receipt 8dbd048df), less a margin, so a frame that attaches stays under it.
const VISUAL_BUDGET: Duration = Duration::from_millis(2);

/// Unit node metadata: the replicated name (Godot renames duplicate siblings `@Node3D@N`).
const UNIT_NAME_META: &str = "unit_name";

struct UnitNode {
    node: Gd<Node3D>,
    name: String,
    is_player: bool,
    motion: UnitMotion,
    /// The appearance of the newest requested visual.
    appearance: Option<UnitAppearance>,
    visual: Option<Gd<Node3D>>,
    /// The parts of `visual` its animation LOD reads every frame.
    lod_target: Option<LodTarget>,
    /// `visual`'s model and its merged mesh bounds, read when the visual is attached:
    /// walking the model's mesh children costs more than the whole cull that reads it.
    model_bounds: Option<ModelBounds>,
    /// Whether portal visibility admitted the unit to the camera, and whether it stood
    /// within the unit shadow radius, when its subtree was last refreshed; `None` once
    /// new geometry needs them applied.
    admission: Option<(bool, bool)>,
    /// Visual request still loading and the sheath state its virtual items are placed
    /// for; `visual` shows the previous appearance until it arrives.
    loading: Option<(u64, SheathState)>,
    /// Player race and sex of `visual`'s body, whose playback a re-dress continues.
    visual_player_model: Option<(u8, u8)>,
    death_applied: bool,
    /// Animation ID last selected on `visual` from its `CreatureMotion` and `UnitPose`.
    animation: Option<u16>,
    /// Another player's newest replicated movement flags.
    player_motion: Option<PlayerMotion>,
    /// Explicit replicated player life state, never inferred from health.
    life_state: Option<DeathState>,
    /// Last facing sampled for remote idle-turn animation; local-only state, not wire data.
    animation_facing: Option<f32>,
    /// Model yaw relative to the unit root; never feeds interpolation or input.
    strafe_facing: StrafeFacing,
    /// The replicated pose `pose_anim` was resolved from.
    pose: Option<UnitPose>,
    /// The looping animation `pose` holds while the creature stands still.
    pose_anim: Option<u16>,
    chop: Option<SurvivalChop>,
    /// The sheath state `visual`'s virtual items are placed for.
    sheath: Option<SheathState>,
    /// Latest replicated pose, even if an action is holding the other weapon.
    replicated_sheath: SheathState,
    /// Drawn pose of a Survival attack over a potentially older UnitPose update.
    attack_sheath: Option<(SheathState, u16)>,
    /// Replicated `CombatStatus`: a standing unit holds its Ready stance.
    in_combat: bool,
    /// Main-hand weapon class of `appearance`, for combat clips.
    weapon: MeleeWeapon,
    /// `Item.SubclassID` of the main-hand weapon, for spell visual conditions.
    main_hand_subclass: Option<u8>,
    ranged_weapon: Option<RangedWeapon>,
    /// The particle emitters of `visual`'s creature model.
    particles: Option<PlacedParticles>,
    /// The particle emitters of `visual`'s item models, on each item model node.
    item_particles: Vec<(PlacedParticles, Gd<Node3D>)>,
    ribbons: Option<crate::ribbons::PlacedRibbons>,
    item_ribbons: Vec<(crate::ribbons::PlacedRibbons, Gd<Node3D>)>,
    /// The clip of a held social emote (/dance) the player shows while still.
    emote: Option<u16>,
    /// A player's newest replicated stand state.
    stand_state: Option<StandState>,
    /// The pose clip `stand_state` holds while the player stands still; cleared when it
    /// moves (the server stands it up).
    stand_anim: Option<u16>,
    /// Client-side foot IK blend and smoothed ground targets.
    foot_ik: crate::foot_ik::FootIkState,
    /// A player's mount (replicated `Mounted`), which its visual rides.
    mount: Option<mount::UnitMount>,
    passenger: Option<mount::UnitPassenger>,
    driver_movement: Option<shared::components::VehicleDriverMovement>,
    /// A lit survival light source the unit carries (replicated `SurvivalLight`).
    survival_light: Option<crate::survival_environment::unit_lights::UnitLight>,
}

/// A unit visual's model node with the merged bounds of its mesh children, in model
/// space. `mesh_bounds` walks every child through the Godot API, so it is read when the
/// visual (or its equipment placement) changes, not on every frame that culls the unit.
struct ModelBounds {
    model: Gd<Node3D>,
    bounds: Aabb,
}

/// The model node of `visual` and the merged mesh bounds of its children.
fn model_bounds_of(visual: &Gd<Node3D>) -> Option<ModelBounds> {
    let model = visual
        .try_get_node_as::<Node3D>("NpcModel")
        .or_else(|| visual.try_get_node_as::<Node3D>("PlayerModel"))?;
    let bounds = crate::world_models::mesh_bounds(&model);
    Some(ModelBounds { model, bounds })
}

/// The world box of `bounds` placed by its model's current transform.
fn model_world_box(bounds: &ModelBounds) -> (Vec3, Vec3) {
    let to_glam = |v: Vector3| Vec3::new(v.x, v.y, v.z);
    SceneryDistance::new(
        to_glam(bounds.bounds.position),
        to_glam(bounds.bounds.end()),
        crate::terrain::objects::affine(bounds.model.get_global_transform()),
    )
    .world_bounds()
}

/// An NPC visual's model, animations and merged mesh bounds, looked up on attachment.
struct LodTarget {
    model: Gd<Node3D>,
    animation: Option<Gd<WowAnimationPlayer>>,
    materials: Option<Gd<WowMaterialAnimation>>,
    bounds: Aabb,
}

impl LodTarget {
    fn of(model: Gd<Node3D>, bounds: Aabb) -> Option<Self> {
        let animation = model.try_get_node_as::<WowAnimationPlayer>("M2Animation");
        let materials = model.try_get_node_as::<WowMaterialAnimation>("M2MaterialAnimation");
        if animation.is_none() && materials.is_none() {
            return None;
        }
        Some(Self {
            animation,
            materials,
            bounds,
            model,
        })
    }
}

impl UnitNode {
    fn update_strafe_facing(&mut self, target: f32, delta: f32) {
        if self.passenger.is_some() {
            self.strafe_facing = StrafeFacing::default();
            return;
        }
        let previous = self.strafe_facing.yaw;
        self.strafe_facing.advance(target, delta);
        let yaw = self.strafe_facing.yaw;
        if previous == 0.0 && yaw == 0.0 {
            return;
        }
        let visual = match &mut self.mount {
            Some(mount) => mount.node.as_mut(),
            None => self.visual.as_mut(),
        };
        if let Some(visual) = visual {
            let rotation = visual.get_rotation();
            if rotation.y != yaw {
                visual.set_rotation(Vector3::new(rotation.x, yaw, rotation.z));
            }
        }
    }

    /// Give the displayed skeleton back to animation when the unit takes a seat.
    fn release_grounded_feet(&mut self) {
        let foot_ik = std::mem::take(&mut self.foot_ik);
        if let Some(mut animation) = self.animation_player() {
            foot_ik.restore_authored_pose(&mut animation.bind_mut());
        }
    }

    /// New geometry under the unit: admission and the shadow fade must be applied again.
    fn geometry_changed(&mut self) {
        self.admission = None;
    }

    /// Frees the current visual and shows `visual` (already in the tree) instead.
    fn replace_visual(&mut self, visual: Option<Gd<Node3D>>) {
        if let Some(previous) = self.visual.take() {
            previous.free();
        }
        self.foot_ik = Default::default();
        // The emitters were placed on the previous visual's model and item nodes.
        self.particles = None;
        self.item_particles.clear();
        self.ribbons = None;
        self.item_ribbons.clear();
        let npc_model = visual
            .as_ref()
            .and_then(|visual| visual.try_get_node_as::<Node3D>("NpcModel"));
        self.model_bounds = visual.as_ref().and_then(model_bounds_of);
        self.lod_target = npc_model.and_then(|model| {
            let bounds = self
                .model_bounds
                .as_ref()
                .filter(|bounds| bounds.model == model)?;
            LodTarget::of(model, bounds.bounds)
        });
        self.visual = visual;
        self.geometry_changed();
    }
}

struct UnitMotion {
    target: MotionTarget,
    local_yaw: Option<f32>,
    control: Option<MovementControl>,
    adopted_epoch: Option<u32>,
    forced_facing: Option<shared::components::ForcedFacing>,
    adopted_facing_epoch: Option<u32>,
    facing_yaw: f32,
}

impl UnitMotion {
    fn new(position: [f32; 3], yaw: f32) -> Self {
        Self {
            target: MotionTarget {
                position: position.into(),
                yaw: Some(yaw),
            },
            local_yaw: None,
            control: None,
            adopted_epoch: None,
            forced_facing: None,
            adopted_facing_epoch: None,
            facing_yaw: yaw,
        }
    }

    fn set_target(
        &mut self,
        position: [f32; 3],
        yaw: Option<f32>,
        control: Option<MovementControl>,
    ) {
        self.target.position = position.into();
        if yaw.is_some() {
            self.target.yaw = yaw;
        }
        // Remote targets persist; local authoritative facing requires a present rotation.
        self.local_yaw = yaw;
        self.control = control;
    }

    fn advance(&mut self, mut pose: MotionPose, is_local: bool, delta: f32) -> MotionPose {
        if !is_local {
            return interpolate_remote_motion(pose, self.target, delta);
        }
        let Some(control) = self.control else {
            return pose;
        };
        self.adopt_forced_facing(&mut pose, control.epoch);
        let target = MotionTarget {
            yaw: self.local_yaw,
            ..self.target
        };
        if self.adopted_epoch != Some(control.epoch) && std::env::var_os("BG_DIRECTORY").is_some() {
            godot_print!(
                "BG_TRAVEL_NATIVE_ADOPT unix_ms={:.3} old_epoch={:?} new_epoch={} current={:?} target={:?}",
                godot::classes::Time::singleton().get_unix_time_from_system() * 1000.0,
                self.adopted_epoch,
                control.epoch,
                pose.position,
                target.position
            );
        }
        let update = follow_server_motion(
            pose,
            target,
            self.adopted_epoch,
            control.epoch,
            control.controlled,
            delta,
        );
        self.adopted_epoch = Some(update.adopted_epoch);
        if let Some(yaw) = update.facing_yaw {
            self.facing_yaw = yaw;
        }
        update.pose
    }

    fn adopt_forced_facing(&mut self, pose: &mut MotionPose, epoch: u32) {
        let Some(facing) = self.forced_facing.filter(|facing| {
            facing.epoch == epoch && Some(facing.epoch) != self.adopted_facing_epoch
        }) else {
            return;
        };
        pose.rotation = glam::Quat::from_rotation_y(facing.yaw);
        self.facing_yaw = facing.yaw;
        self.adopted_facing_epoch = Some(facing.epoch);
    }
}

/// Quaternion distance below which two rotations are the same facing (about 2e-5 rad).
/// The node's quaternion is read back from its basis and differs from the one set by
/// float rounding, and the remote slerp tail renormalizes by an ulp each frame; without
/// a tolerance every standing unit re-sets its transform, and every mesh under it, per
/// frame.
const FACING_EPSILON: f32 = 1e-5;

fn same_facing(a: glam::Quat, b: glam::Quat) -> bool {
    (a - b).length().min((a + b).length()) < FACING_EPSILON
}

fn advance_unit_transform(unit: &mut UnitNode, is_local: bool, delta: f32) {
    let position = unit.node.get_position();
    let rotation = unit.node.get_quaternion();
    let current = MotionPose {
        position: [position.x, position.y, position.z].into(),
        rotation: glam::Quat::from_array([rotation.x, rotation.y, rotation.z, rotation.w]),
    };
    let pose = unit.motion.advance(current, is_local, delta);
    if pose.position != current.position {
        unit.node.set_position(Vector3::new(
            pose.position.x,
            pose.position.y,
            pose.position.z,
        ));
    }
    if !same_facing(pose.rotation, current.rotation) {
        let rotation = pose.rotation.to_array();
        unit.node.set_quaternion(Quaternion::new(
            rotation[0],
            rotation[1],
            rotation[2],
            rotation[3],
        ));
    }
}

fn unit_position(snapshot: Unit) -> Option<Vector3> {
    let position = snapshot.get::<Position>()?;
    Some(Vector3::new(position.x, position.y, position.z))
}

fn unit_yaw(snapshot: Unit, is_new: bool) -> Option<f32> {
    snapshot
        .get::<Rotation>()
        .map(|rotation| rotation.y)
        .or_else(|| is_new.then(|| if snapshot.has::<Player>() { PI } else { 0.0 }))
}

fn newest_matching_player<'a>(
    units: impl Iterator<Item = (u64, &'a str, bool, i32)>,
    selected_name: &str,
) -> (Option<u64>, usize) {
    let matches: Vec<_> = units
        .filter(|(_, name, is_player, _)| *is_player && *name == selected_name)
        .collect();
    let count = matches.len();
    let chosen = matches
        .into_iter()
        .max_by_key(|(_, _, _, child_index)| *child_index)
        .map(|(id, _, _, _)| id);
    (chosen, count)
}

fn spawn_root(parent: &mut Gd<Node3D>) -> Gd<Node3D> {
    let mut root = Node3D::new_alloc();
    root.set_name("WorldUnits");
    parent.add_child(&root);
    root
}

fn spawn_unit(
    root: &mut Option<Gd<Node3D>>,
    parent: &mut Gd<Node3D>,
    name: &str,
    is_player: bool,
    position: Vector3,
    yaw: f32,
) -> UnitNode {
    let root = root.get_or_insert_with(|| spawn_root(parent));
    let mut node = Node3D::new_alloc();
    node.set_name(name);
    node.set_meta(UNIT_NAME_META, &name.to_variant());
    node.set_position(position);
    node.set_rotation(Vector3::new(0.0, yaw, 0.0));
    root.add_child(&node);
    UnitNode {
        node,
        name: name.to_owned(),
        is_player,
        motion: UnitMotion::new([position.x, position.y, position.z], yaw),
        appearance: None,
        visual: None,
        lod_target: None,
        model_bounds: None,
        admission: None,
        loading: None,
        visual_player_model: None,
        death_applied: false,
        animation: None,
        player_motion: None,
        life_state: None,
        animation_facing: None,
        strafe_facing: StrafeFacing::default(),
        pose: None,
        pose_anim: None,
        chop: None,
        sheath: None,
        replicated_sheath: SheathState::Unarmed,
        attack_sheath: None,
        in_combat: false,
        weapon: MeleeWeapon::Unarmed,
        main_hand_subclass: None,
        ranged_weapon: None,
        particles: None,
        item_particles: Vec::new(),
        ribbons: None,
        item_ribbons: Vec::new(),
        emote: None,
        stand_state: None,
        stand_anim: None,
        foot_ik: Default::default(),
        mount: None,
        passenger: None,
        driver_movement: None,
        survival_light: None,
    }
}

fn resolve_selected_player(
    units: &HashMap<u64, UnitNode>,
    current_id: Option<u64>,
    name: &str,
) -> Option<u64> {
    let existing_match = current_id.filter(|id| {
        units
            .get(id)
            .is_some_and(|unit| unit.is_player && unit.name == name)
    });
    if existing_match.is_some() {
        return existing_match;
    }

    // Godot uniquifies duplicate sibling names. The last-created child is the
    // closest equivalent to the original render world's newest matching entity.
    let (chosen, match_count) = newest_matching_player(
        units.iter().map(|(id, unit)| {
            (
                *id,
                unit.name.as_str(),
                unit.is_player,
                unit.node.get_index(),
            )
        }),
        name,
    );
    if match_count > 1 {
        godot_warn!(
            "Found {match_count} replicated players named '{}'; choosing newest entity as local",
            name
        );
    }
    chosen
}

fn unit_appearance(snapshot: Unit, native_display: Option<u32>) -> Option<UnitAppearance> {
    let equipment = || {
        snapshot
            .get::<EquipmentAppearance>()
            .cloned()
            .unwrap_or_default()
    };
    if let Some(player) = snapshot.get::<CharacterVisual>() {
        if let Some(model) = snapshot
            .get::<ModelDisplay>()
            .filter(|model| model.display_id != 0 && Some(model.display_id) != native_display)
        {
            return Some(UnitAppearance::ShapeshiftForm {
                display_id: model.display_id,
                race: player.race,
                class: player.class,
                // Player armor and weapons belong to the native humanoid, not its form.
                items: Default::default(),
            });
        }
        return Some(UnitAppearance::Player(
            player.clone(),
            equipment(),
            snapshot
                .get::<shared::guild_creation::GuildTabardDesign>()
                .copied(),
        ));
    }
    snapshot.get::<Npc>()?;
    let display_id = snapshot.get::<ModelDisplay>()?.display_id;
    (display_id != 0).then(|| UnitAppearance::Creature {
        display_id,
        items: equipment(),
    })
}

/// A unit's replicated sheath state. Players draw their weapons in combat or while
/// chopping; otherwise `SHEATH_STATE_UNARMED` (TrinityCore UnitDefines.h:82).
pub(crate) fn unit_sheath(snapshot: Unit) -> SheathState {
    if snapshot.has::<Player>() && snapshot.has::<SurvivalChop>() {
        return SheathState::Melee;
    }
    match snapshot.get::<UnitPose>() {
        Some(pose) => pose.sheath_state,
        None if snapshot.has::<Player>() && snapshot.in_combat() => SheathState::Melee,
        None => SheathState::Unarmed,
    }
}

fn load_unit_appearance(
    snapshot: Unit,
    models: &mut WorldModels,
) -> Result<Option<UnitAppearance>, String> {
    let native_display = match snapshot.get::<CharacterVisual>().filter(|_| {
        snapshot
            .get::<ModelDisplay>()
            .is_some_and(|model| model.display_id != 0)
    }) {
        Some(player) => Some(models.player_native_display(player)?),
        None => None,
    };
    Ok(unit_appearance(snapshot, native_display))
}

/// Request the visual of a changed appearance; a unit without one loses its visual.
fn request_unit_visual(unit: &mut UnitNode, snapshot: Unit, models: &mut WorldModels) {
    let appearance = match load_unit_appearance(snapshot, models) {
        Ok(appearance) => appearance,
        Err(error) => {
            godot_error!("Character {} native display: {error}", snapshot.server_id);
            return;
        }
    };
    if unit.appearance == appearance {
        return;
    }
    let existing_appearance = unit.appearance.is_some();
    if appearance.is_none() {
        log_appearance_clear(unit, snapshot);
    }
    unit.appearance = appearance;
    unit.loading = unit.appearance.as_ref().map(|appearance| {
        let sheath = unit_sheath(snapshot);
        let request = models.request_world(appearance, sheath);
        log_visual_request(appearance, snapshot.server_id, request, existing_appearance);
        (request, sheath)
    });
    if unit.appearance.is_none() {
        clear_unit_visual(unit);
    }
}

fn clear_unit_visual(unit: &mut UnitNode) {
    unit.animation = None;
    unit.sheath = None;
    unit.replace_visual(None);
}

/// Observe Some -> None before changing the retained appearance or pending request.
fn log_appearance_clear(unit: &UnitNode, snapshot: Unit) {
    godot_print!(
        "UNIT_APPEARANCE_CLEAR server_id={} prior_appearance={} prior_describe_unit={:?} prior_pending={} prior_request_id={:?} model_display={:?} npc_present={} player_present={} observed_process_frame={} observed_ticks_usec={}",
        snapshot.server_id,
        unit.appearance.is_some(),
        unit.appearance
            .as_ref()
            .map(|appearance| appearance.describe_unit(snapshot.server_id)),
        unit.loading.is_some(),
        unit.loading.map(|(request, _)| request),
        snapshot.get::<ModelDisplay>().map(|model| model.display_id),
        snapshot.has::<Npc>(),
        snapshot.has::<Player>(),
        GodotEngine::singleton().get_process_frames(),
        Time::singleton().get_ticks_usec(),
    );
}

/// Observe actual node removal/reset, not an absent-ID removal attempt.
fn log_unit_removal(event: &str, id: u64, unit: &UnitNode) {
    godot_print!(
        "{} server_id={} prior_appearance={} prior_describe_unit={:?} prior_pending={} prior_request_id={:?} observed_process_frame={} observed_ticks_usec={}",
        event,
        id,
        unit.appearance.is_some(),
        unit.appearance
            .as_ref()
            .map(|appearance| appearance.describe_unit(id)),
        unit.loading.is_some(),
        unit.loading.map(|(request, _)| request),
        GodotEngine::singleton().get_process_frames(),
        Time::singleton().get_ticks_usec(),
    );
}

/// Observe the request after enqueueing it, not the worker's start time.
fn log_visual_request(
    appearance: &UnitAppearance,
    id: u64,
    request: u64,
    existing_appearance: bool,
) {
    godot_print!(
        "UNIT_VISUAL_REQUEST server_id={} request_id={} existing_appearance={} describe_unit={:?} observed_process_frame={} observed_ticks_usec={}",
        id,
        request,
        existing_appearance,
        appearance.describe_unit(id),
        GodotEngine::singleton().get_process_frames(),
        Time::singleton().get_ticks_usec(),
    );
}

/// Observe the result after the attachment attempt, not worker completion or request take.
fn log_visual_result(
    unit: &UnitNode,
    id: u64,
    request: u64,
    existing_visual: bool,
    prepared_result_ok: bool,
) {
    godot_print!(
        "UNIT_VISUAL_RESULT_CONSUMED server_id={} request_id={} existing_visual={} describe_unit={:?} prepared_result_ok={} visual_attached={} observed_process_frame={} observed_ticks_usec={}",
        id,
        request,
        existing_visual,
        unit.appearance
            .as_ref()
            .expect("matched a loading appearance")
            .describe_unit(id),
        prepared_result_ok,
        unit.visual.is_some(),
        GodotEngine::singleton().get_process_frames(),
        Time::singleton().get_ticks_usec(),
    );
}

/// Replace `unit`'s visual with the loaded one of its newest request.
fn attach_unit_visual(
    unit: &mut UnitNode,
    server_id: u64,
    visual: (Result<VisualParts, String>, Option<Gd<Node3D>>),
    sheath: SheathState,
    models: &WorldModels,
    light: Option<&TerrainLight>,
    particles: Option<&mut ParticlePools>,
) {
    let (loaded, built) = visual;
    crate::rebuild_guard::world_event();
    let ribbon_models = loaded
        .as_ref()
        .ok()
        .map(|parts| parts.ribbon_models(models.data_root()));
    let model_particles = loaded.as_ref().ok().and_then(VisualParts::particles);
    let item_particles = loaded
        .as_ref()
        .map(|parts| parts.item_particles(models.data_root()))
        .unwrap_or_default();
    let appearance = unit
        .appearance
        .clone()
        .expect("a loading unit has an appearance");
    let preserve_playback = unit.visual.is_some()
        && unit.visual_player_model.is_some()
        && unit.visual_player_model == appearance.player_model();
    let span = crate::profile::span(|| "unit.build_visual".to_owned());
    let replacement = loaded.and_then(|parts| {
        models.build_world_visual(
            parts,
            unit.visual.as_ref().filter(|_| preserve_playback),
            built,
        )
    });
    drop(span);
    unit.animation = None;
    // A creature's load places its virtual items for `sheath`; a player's weapons are
    // placed by the sheath sync that follows the attach.
    unit.sheath = appearance.player_model().is_none().then_some(sheath);
    unit.replace_visual(None);
    match replacement {
        Ok(visual) => {
            let span = crate::profile::span(|| "unit.pick_area".to_owned());
            if let Err(error) = crate::targeting::attach_pick_area(&visual, server_id) {
                godot_error!("{error}");
            }
            drop(span);
            let span = crate::profile::span(|| "unit.bind_light".to_owned());
            bind_visual_light(&visual, light);
            drop(span);
            let span = crate::profile::span(|| "unit.add_child".to_owned());
            unit.node.add_child(&visual);
            unit.replace_visual(Some(visual.clone()));
            drop(span);
            let _span = crate::profile::span(|| "unit.effects".to_owned());
            if let Some(pools) = particles {
                if let Some((creature, items)) = ribbon_models {
                    if let (Some(source), Some(model)) =
                        (creature, visual.try_get_node_as::<Node3D>("NpcModel"))
                    {
                        match crate::ribbons::PlacedRibbons::place_cached(&source, &model) {
                            Ok(ribbons) => unit.ribbons = ribbons,
                            Err(error) => {
                                godot_error!(
                                    "{} ribbon: {error}",
                                    appearance.describe_unit(server_id)
                                );
                            }
                        }
                    }
                    for (slot, source) in items {
                        let Some(item) = visual
                            .find_child_ex(&format!("Equipment{slot:?}"))
                            .owned(false)
                            .done()
                            .and_then(|node| node.try_cast::<Node3D>().ok())
                        else {
                            continue;
                        };
                        match crate::ribbons::PlacedRibbons::place_cached(&source, &item) {
                            Ok(Some(ribbons)) => unit.item_ribbons.push((ribbons, item)),
                            Ok(None) => {}
                            Err(error) => {
                                godot_error!(
                                    "{} {slot:?} ribbon: {error}",
                                    appearance.describe_unit(server_id)
                                );
                            }
                        }
                    }
                }
                if let (Some(model_particles), Some(model)) = (
                    model_particles,
                    visual.try_get_node_as::<Node3D>("NpcModel"),
                ) {
                    let (placed, errors) = pools.place(&model_particles, &model, server_id as u32);
                    for error in errors {
                        godot_error!("{}: {error}", appearance.describe_unit(server_id));
                    }
                    unit.particles = Some(placed);
                }
                for (slot, item_particles) in item_particles {
                    let Some(item) = visual
                        .find_child_ex(&format!("Equipment{slot:?}"))
                        .owned(false)
                        .done()
                        .and_then(|node| node.try_cast::<Node3D>().ok())
                    else {
                        continue;
                    };
                    let seed = (server_id as u32).wrapping_add(slot as u32 + 1);
                    let (placed, errors) = pools.place(&item_particles, &item, seed);
                    for error in errors {
                        godot_error!("{} {slot:?}: {error}", appearance.describe_unit(server_id));
                    }
                    unit.item_particles.push((placed, item));
                }
            }
            unit.visual_player_model = appearance.player_model();
        }
        Err(error) => {
            unit.visual_player_model = None;
            godot_error!("{}: {error}", appearance.describe_unit(server_id));
        }
    }
}

/// The pick-only Area follows UnitFlags; the unit's visual remains drawn.
fn sync_unit_pick_selectability(unit: &UnitNode, snapshot: Unit) {
    let Some(shape) = crate::targeting::unit_pick_shape(&unit.node) else {
        return;
    };
    let mut area = shape
        .get_parent()
        .expect("UnitPick shape must belong to its Area3D")
        .cast::<Area3D>();
    let selectable = UnitFlags(snapshot.unit_flags().unwrap_or_default()).is_selectable();
    if area.is_visible() != selectable {
        area.set_visible(selectable);
    }
}

/// Play a dead NPC's death clip once; whether it started now.
fn sync_unit_death(unit: &mut UnitNode, snapshot: Unit) -> bool {
    let alive = snapshot
        .get::<Health>()
        .is_none_or(|health| health.current > 0.0);
    if unit.death_applied || alive {
        return false;
    }
    if !snapshot.has::<Npc>() || unit.is_player {
        return false;
    }
    let Some(animation) = unit
        .visual
        .as_ref()
        .and_then(|visual| visual.get_node_or_null("NpcModel/M2Animation"))
    else {
        return false;
    };
    let mut animation = animation.cast::<WowAnimationPlayer>();
    match animation.bind_mut().play_death() {
        Ok(()) => {
            unit.death_applied = true;
            true
        }
        Err(error) => {
            godot_error!("NPC {} death animation: {error}", snapshot.server_id);
            false
        }
    }
}

/// Original locomotion animation of a replicated creature's motion (Bevy
/// `motion_movement_state`): Still stands, Walk and Run move forward.
pub(crate) fn creature_motion_animation_id(motion: CreatureMotion) -> u16 {
    match motion {
        CreatureMotion::Still => ANIM_STAND,
        CreatureMotion::Walk => ANIM_WALK,
        CreatureMotion::Run => ANIM_RUN,
    }
}

/// The clip a replicated creature plays (Bevy `switch_animation` precedence): while it
/// walks or runs, its locomotion; while still, the animation its pose holds (sit, sleep,
/// an emote state's stance), else Stand. `None` before any motion or pose arrives.
pub(crate) fn creature_animation_id(
    motion: Option<CreatureMotion>,
    pose_anim: Option<u16>,
) -> Option<u16> {
    match motion {
        Some(CreatureMotion::Walk | CreatureMotion::Run) => {
            motion.map(creature_motion_animation_id)
        }
        _ => pose_anim.or(motion.map(creature_motion_animation_id)),
    }
}

/// The animation ID a snapshot's motion and pose select, or `None` when it is already
/// applied.
pub(crate) fn creature_animation_change(
    applied: Option<u16>,
    motion: Option<CreatureMotion>,
    pose_anim: Option<u16>,
) -> Option<u16> {
    let id = creature_animation_id(motion, pose_anim)?;
    (applied != Some(id)).then_some(id)
}

/// A player's rendered orientation and the animation state machine's inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Locomotion {
    pub animation_id: u16,
    pub model_yaw: f32,
    pub jumping: bool,
    pub running_forward: bool,
}

/// Replicated flags feed the same visual selector as local key input. Jump origin still
/// distinguishes a jump from walking off a ledge; swimming preempts both.
pub(crate) fn player_motion_locomotion(motion: PlayerMotion) -> Locomotion {
    let intent = MovementIntent::from_axes(
        motion.contains(PlayerMotion::FORWARD),
        motion.contains(PlayerMotion::BACKWARD),
        motion.contains(PlayerMotion::STRAFE_LEFT),
        motion.contains(PlayerMotion::STRAFE_RIGHT),
    );
    let running = !motion.contains(PlayerMotion::WALKING);
    let swimming = motion.contains(PlayerMotion::SWIMMING);
    let flying = motion.contains(PlayerMotion::FLYING);
    let selected = movement_animation(intent, running, swimming, flying);
    let jumping = motion.contains(PlayerMotion::FALLING | PlayerMotion::JUMP_STARTED);
    let unjumped_fall = motion.contains(PlayerMotion::FALLING) && !jumping && !swimming;
    Locomotion {
        animation_id: if unjumped_fall {
            crate::animation::ANIM_FALL
        } else {
            selected.animation_id
        },
        model_yaw: selected.model_yaw,
        jumping,
        running_forward: running && intent.primary == MoveDirection::Forward,
    }
}

/// Apply an idle turn from the remote player's already replicated facing.
pub(crate) fn remote_player_facing_locomotion(
    mut locomotion: Locomotion,
    previous: Option<f32>,
    facing: f32,
    flying: bool,
) -> Locomotion {
    if locomotion.animation_id != ANIM_STAND || locomotion.jumping || flying {
        return locomotion;
    }
    if let Some(id) =
        previous.and_then(|previous| crate::gameplay::facing_turn_animation_id(previous, facing))
    {
        locomotion.animation_id = id;
    }
    locomotion
}

/// The locomotion a unit follows from its replicated `PlayerMotion`: only another
/// player's. The local player animates from its own predicted movement.
pub(crate) fn remote_player_locomotion(
    is_player: bool,
    is_local: bool,
    motion: Option<PlayerMotion>,
    life: Option<DeathState>,
) -> Option<Locomotion> {
    if !is_player || is_local || life == Some(DeathState::Dead) {
        return None;
    }
    motion.map(player_motion_locomotion)
}

pub(crate) fn death_animation_change(applied: bool, dead: bool) -> bool {
    dead && !applied
}

/// Metadata belongs to the animation node: asynchronous replacement starts death once.
fn sync_player_death_animation(unit: &UnitNode, dead: bool) -> Result<bool, String> {
    const DEATH_META: &str = "player_death_applied";
    let Some(visual) = &unit.visual else {
        return Ok(false);
    };
    let animation_path = if unit.visual_player_model.is_some() {
        "M2Animation"
    } else {
        "NpcModel/M2Animation"
    };
    let mut animation = visual
        .try_get_node_as::<WowAnimationPlayer>(animation_path)
        .ok_or("Player has no bone animation")?;
    let applied = animation.has_meta(DEATH_META) && animation.get_meta(DEATH_META).to::<bool>();
    if death_animation_change(applied, dead) {
        animation.bind_mut().play_death()?;
    }
    animation.set_meta(DEATH_META, &dead.to_variant());
    Ok(dead)
}

fn sync_remote_player_death(unit: &mut UnitNode, is_local: bool, delta: f32) -> Result<(), String> {
    if !unit.is_player || is_local {
        return Ok(());
    }
    let dead = unit.life_state == Some(DeathState::Dead);
    if dead {
        unit.update_strafe_facing(0.0, delta);
    }
    sync_player_death_animation(unit, dead)?;
    Ok(())
}

/// A player's movement clip: its stand state's pose while it stands still, else its
/// replicated work loop, else its held emote while it stands still out of combat, else its
/// locomotion clip in its combat stance.
fn player_movement_clip(
    unit: &mut UnitNode,
    animation: &Gd<WowAnimationPlayer>,
    animation_id: u16,
    jumping: bool,
    fallbacks: &HashMap<u16, u16>,
) -> u16 {
    let standing_still = animation_id == ANIM_STAND && !jumping;
    if let Some(pose) = stand::held_stand_pose(&mut unit.stand_anim, standing_still)
        .and_then(|pose| animation.bind().resolve_clip(pose, fallbacks))
    {
        return pose;
    }
    // A replicated work loop (a survivor felling a tree) while it stands still.
    if let Some(work) = unit
        .pose_anim
        .filter(|_| standing_still)
        .and_then(|work| animation.bind().resolve_clip(work, fallbacks))
    {
        return work;
    }
    let held = emotes::held_emote_movement(
        &mut unit.emote,
        animation_id,
        standing_still,
        unit.in_combat,
    );
    if held != animation_id {
        return held;
    }
    combat::stance_clip(
        &animation.bind(),
        animation_id,
        unit.in_combat,
        unit.weapon,
        unit.drawn_ranged_weapon(),
        fallbacks,
    )
}

/// Use the ordinary movement blend for work as well as for locomotion. The authored
/// clip runs at the server's conditioned cadence only while the work loop is selected.
fn update_player_animation(
    unit: &mut UnitNode,
    animation: &mut Gd<WowAnimationPlayer>,
    locomotion: Locomotion,
    fallbacks: &HashMap<u16, u16>,
) -> Result<(), String> {
    let Locomotion {
        animation_id,
        jumping,
        running_forward,
        ..
    } = locomotion;
    let movement = player_movement_clip(unit, animation, animation_id, jumping, fallbacks);
    let period_ms = unit
        .chop
        .filter(|_| {
            unit.pose_anim
                .and_then(|work| animation.bind().resolve_clip(work, fallbacks))
                == Some(movement)
        })
        .map(|chop| chop.period_ms);
    animation
        .bind_mut()
        .update_paced_locomotion(movement, jumping, running_forward, period_ms)
}

/// Resolve the held animation of a changed replicated pose; an unmapped pose holds none.
/// Until the gear rows load the pose stays unresolved; the visual's arrival resolves it.
/// A player's pose carries only its work loop; its stand state is `PlayerStandState`'s.
fn sync_unit_pose(unit: &mut UnitNode, snapshot: Unit, models: &mut WorldModels) {
    unit.chop = snapshot.get::<SurvivalChop>().copied();
    let pose = replicated_pose(snapshot);
    if unit.pose == pose {
        return;
    }
    let Some(pose) = pose else {
        unit.pose = None;
        unit.pose_anim = None;
        return;
    };
    let Some(gear) = models.loaded_gear().transpose() else {
        return;
    };
    unit.pose = Some(pose);
    unit.pose_anim = gear
        .and_then(|gear| gear.pose_anim_id(&pose))
        .unwrap_or_else(|error| {
            godot_error!(
                "NPC {} ({}) {pose:?}: {error}",
                snapshot.server_id,
                unit.name
            );
            None
        });
}

fn replicated_pose(snapshot: Unit) -> Option<UnitPose> {
    let player = snapshot.has::<Player>();
    if player && snapshot.has::<SurvivalChop>() {
        return Some(chop_pose());
    }
    snapshot
        .get::<UnitPose>()
        .copied()
        .map(|pose| player_work_pose(player, pose))
}

pub(crate) fn chop_pose() -> UnitPose {
    UnitPose {
        stand_state: StandState::Stand,
        sheath_state: SheathState::Melee,
        emote_state: SURVIVAL_CHOP_EMOTE,
    }
}

/// A player's replicated pose as its work loop alone: standing, its emote state.
fn player_work_pose(is_player: bool, pose: UnitPose) -> UnitPose {
    if is_player {
        UnitPose {
            stand_state: StandState::Stand,
            ..pose
        }
    } else {
        pose
    }
}

/// Resolve the pose clip of a player's changed replicated stand state; a dead player
/// holds none. A change of a stand state already seen sits down or stands up through the
/// pose's transition clips. Until the gear rows load the stand state stays unresolved;
/// the visual's arrival resolves it.
fn sync_player_stand_state(unit: &mut UnitNode, snapshot: Unit, models: &mut WorldModels) {
    let state = snapshot.get::<PlayerStandState>().map(|state| state.0);
    if !unit.is_player || unit.stand_state == state {
        return;
    }
    let Some(gear) = models.loaded_gear().transpose() else {
        return;
    };
    if unit.stand_state.is_some()
        && let Some(mut animation) = unit
            .visual
            .as_ref()
            .and_then(|visual| visual.try_get_node_as::<WowAnimationPlayer>("M2Animation"))
    {
        animation.bind_mut().arm_pose_transition();
    }
    if state.is_some_and(StandState::is_sit) {
        unit.release_grounded_feet();
    }
    unit.stand_state = state;
    let alive = snapshot
        .get::<Health>()
        .is_none_or(|health| health.current > 0.0);
    let Some(state) = state.filter(|_| alive) else {
        unit.stand_anim = None;
        return;
    };
    unit.stand_anim = gear
        .and_then(|gear| stand::stand_state_anim(state, gear))
        .unwrap_or_else(|error| {
            godot_error!("Player {} {state:?}: {error}", snapshot.server_id);
            None
        });
}

/// Move the weapons of a creature or player whose sheath state changed; a visual still
/// loading places them for the current state when it arrives.
fn sync_unit_sheath(unit: &mut UnitNode, snapshot: Unit, models: &mut WorldModels) {
    unit.replicated_sheath = unit_sheath(snapshot);
    let sheath = unit
        .attack_sheath
        .map_or(unit.replicated_sheath, |(sheath, _)| sheath);
    place_unit_weapons(unit, sheath, models);
}

/// Replication is change-driven. Restore the most recent pose when its masking action
/// ends, without requiring the server to send a second copy of the pose.
fn release_attack_sheath(unit: &mut UnitNode, models: &mut WorldModels) {
    let Some((_, clip)) = unit.attack_sheath else {
        return;
    };
    let still_playing = unit
        .animation_player()
        .is_some_and(|player| player.bind().action_id() == i32::from(clip));
    if !still_playing {
        unit.attack_sheath = None;
        let sheath = unit.replicated_sheath;
        place_unit_weapons(unit, sheath, models);
    }
}

fn place_unit_weapons(unit: &mut UnitNode, sheath: SheathState, models: &mut WorldModels) {
    if unit.loading.is_some() {
        return;
    }
    let (Some(visual), Some(appearance)) = (&unit.visual, &unit.appearance) else {
        return;
    };
    if unit.sheath == Some(sheath) {
        return;
    }
    unit.sheath = Some(sheath);
    let placed = match appearance {
        UnitAppearance::Creature { items, .. } | UnitAppearance::ShapeshiftForm { items, .. } => {
            models
                .virtual_item_placements(items, sheath)
                .and_then(|placements| place_virtual_items(visual, &placements))
        }
        UnitAppearance::Player(_, equipment, _) => models
            .player_weapon_placements(equipment, sheath)
            .and_then(|placements| place_items(visual, &placements)),
    };
    if let Err(error) = placed {
        godot_error!("Unit {} {sheath:?}: {error}", unit.name);
    }
    // Placing items reparents the model's equipment meshes, so its merged bounds move.
    unit.model_bounds = unit.visual.as_ref().and_then(model_bounds_of);
}

fn sync_corpse_pose(unit: &mut UnitNode) {
    let Some(mut animation) = unit.animation_player() else {
        return;
    };
    match animation.bind_mut().hold_corpse_pose() {
        Ok(clip) => {
            unit.death_applied = true;
            unit.animation = Some(clip);
        }
        Err(error) => {
            godot_error!("Player corpse pose: {error}");
        }
    }
}

fn sync_unit_animation(unit: &mut UnitNode, snapshot: Unit, fallbacks: &HashMap<u16, u16>) {
    if unit.is_player || unit.death_applied {
        return;
    }
    if crate::replicated::is_player_corpse(snapshot) {
        sync_corpse_pose(unit);
        return;
    }
    let Some(mut animation) = unit
        .visual
        .as_ref()
        .and_then(|visual| visual.try_get_node_as::<WowAnimationPlayer>("NpcModel/M2Animation"))
    else {
        return;
    };
    // In combat a creature stands in its Ready stance (or the fallback it has) instead
    // of its held pose.
    let ready = unit
        .in_combat
        .then(|| combat::stance_clip(&animation.bind(), 0, true, unit.weapon, None, fallbacks));
    // A held pose the model lacks plays its `AnimationData.Fallback` chain (Dead 6 →
    // Death 1 → Stand), as the combat stance does.
    let pose_anim = ready.or_else(|| {
        unit.pose_anim.map(|pose| {
            animation
                .bind()
                .resolve_clip(pose, fallbacks)
                .unwrap_or(ANIM_STAND)
        })
    });
    // The replicated speed of its gait paces the walk and run clips (0: not yet moved).
    let speed = snapshot
        .get::<MovementSpeed>()
        .map(|speed| speed.0)
        .filter(|speed| *speed > 0.0);
    animation.bind_mut().set_locomotion_speed(speed);
    let motion = snapshot.get::<CreatureMotion>().copied();
    let Some(id) = creature_animation_change(unit.animation, motion, pose_anim) else {
        return;
    };
    unit.animation = Some(id);
    // A walk or run the model lacks plays its `AnimationData.Fallback` chain (Run 5 →
    // Stand) too.
    let clip = animation
        .bind()
        .resolve_clip(id, fallbacks)
        .unwrap_or(ANIM_STAND);
    if let Err(error) = animation
        .bind_mut()
        .update_locomotion(clip, false, id == ANIM_RUN)
    {
        godot_error!("NPC {} animation {id}: {error}", snapshot.server_id);
    }
}

/// A unit as `export-scene` reports it.
pub(crate) struct SceneUnit {
    pub id: u64,
    pub node: Gd<Node3D>,
    pub name: String,
    pub is_player: bool,
    pub is_local: bool,
    pub visual: Option<Gd<Node3D>>,
}

/// Report a sustained missing local appearance without treating replication latency as a fault.
#[derive(Default)]
struct LocalVisualMonitor {
    id: Option<u64>,
    ticks: u32,
    elapsed: f32,
    reported: bool,
}

impl LocalVisualMonitor {
    fn observe(&mut self, unit: Option<Unit>, delta: f32) -> Option<String> {
        let Some(unit) = unit.filter(|unit| unit.has::<Player>() && !unit.has::<CharacterVisual>())
        else {
            *self = Self::default();
            return None;
        };
        if self.id != Some(unit.server_id) {
            *self = Self {
                id: Some(unit.server_id),
                ..Self::default()
            };
        }
        self.ticks = self.ticks.saturating_add(1);
        self.elapsed += delta;
        if self.ticks < 300 || self.elapsed < 5.0 || self.reported {
            return None;
        }
        self.reported = true;
        let player = unit.get::<Player>().expect("filtered player");
        Some(format!(
            "Local player {} (server ID {}) has Player but no CharacterVisual after {} update ticks; check client/server pairing",
            player.name, unit.server_id, self.ticks
        ))
    }
}

pub struct WorldUnits {
    root: Option<Gd<Node3D>>,
    /// The camera and radius last set for the M2 shader's unit shadow fade.
    shadow_view: Option<(Vec3, f32)>,
    /// `AnimationData.Fallback`, loaded on first use.
    anim_fallbacks: Option<HashMap<u16, u16>>,
    mount_special_catalog: Option<game_engine_core::mount_special::MountSpecialCatalog>,
    animation_replacements:
        Option<game_engine_core::animation_replacements::AnimationReplacementCatalog>,
    data_root: PathBuf,
    units: HashMap<u64, UnitNode>,
    selected_name: Option<String>,
    local_player_id: Option<u64>,
    /// `ControlUpdate`: the unit this client controls instead of its player body.
    controlled_unit: Option<u64>,
    local_visual_monitor: LocalVisualMonitor,
    models: WorldModels,
    /// Loaded visuals waiting for main-thread time, oldest first.
    arrived: VecDeque<(u64, Result<VisualParts, String>)>,
    /// Creature visuals built in parts, or waiting for the template such a visual makes,
    /// in arrival order (`attach_loaded_visuals`).
    staged: VecDeque<Staged>,
    light: Option<TerrainLight>,
    /// Units whose death clip started since `take_deaths`.
    deaths: Vec<u64>,
    /// Visual requests owned by another scene (the paperdoll model), and their arrivals.
    detached: Vec<u64>,
    detached_arrived: Vec<(u64, Result<VisualParts, String>)>,
    /// Creature model particle emitters, when particle effects are enabled.
    particles: Option<ParticlePools>,
}

/// Inside this camera distance a unit's feet sample the ground every frame.
///
/// INFERRED, not retail-verified: the retail client does not name foot IK anywhere in the
/// surveyed images, while it does have a per-instance animation LOD and the
/// `animFrameSkipLOD` ("animations will skip frames at distance") distance rule, so a
/// distance-cadenced solve is retail-consistent rather than retail-proven. Retune from
/// measurement: at 1080p a 1.9 yd body is ~180 px at 12 yd and ~47 px at 45 yd, so the
/// stride below costs a distant foot well under a pixel of ground lag. Retire these two
/// values once the retail foot IK LOD distances are located in the decomp.
const FOOT_IK_NEAR_QUERY_RANGE: f32 = 12.0;
/// Inside this camera distance they sample every other frame; farther, every third.
const FOOT_IK_MID_QUERY_RANGE: f32 = 25.0;

impl WorldUnits {
    pub fn new(data_root: PathBuf) -> Self {
        Self {
            root: None,
            anim_fallbacks: None,
            mount_special_catalog: None,
            animation_replacements: None,
            data_root: data_root.clone(),
            units: HashMap::new(),
            selected_name: None,
            local_player_id: None,
            controlled_unit: None,
            shadow_view: None,
            local_visual_monitor: LocalVisualMonitor::default(),
            models: WorldModels::new(data_root),
            arrived: VecDeque::new(),
            staged: VecDeque::new(),
            light: None,
            deaths: Vec::new(),
            detached: Vec::new(),
            detached_arrived: Vec::new(),
            particles: None,
        }
    }

    /// Draws the particle emitters of creature models attached from now on, emitting at
    /// `density` (0.1..=1) of their authored rates.
    pub fn enable_particles(&mut self, density: f32) {
        self.particles = Some(ParticlePools::new(density));
    }

    /// Units with emitters, their emitters, pools and particles drawn last frame; `None`
    /// while particle effects are off.
    pub fn particle_state(&self) -> Option<VarDictionary> {
        let pools = self.particles.as_ref()?;
        let placed: Vec<_> = self
            .units
            .values()
            .filter_map(|unit| unit.particles.as_ref())
            .collect();
        let mut state = VarDictionary::new();
        state.set("units", placed.len() as i64);
        state.set(
            "emitters",
            placed
                .iter()
                .map(|placed| placed.emitter_count())
                .sum::<usize>() as i64,
        );
        let items: Vec<_> = self
            .units
            .values()
            .flat_map(|unit| unit.item_particles.iter().map(|(placed, _)| placed))
            .collect();
        state.set("item_models", items.len() as i64);
        state.set(
            "item_emitters",
            items
                .iter()
                .map(|placed| placed.emitter_count())
                .sum::<usize>() as i64,
        );
        state.set("pools", pools.pool_count() as i64);
        state.set("drawn", pools.drawn() as i64);
        Some(state)
    }

    /// Changes the density default for creature models attached later.
    pub fn set_particle_density(&mut self, density: f32) {
        if let Some(pools) = &mut self.particles {
            pools.set_density(density);
        }
    }

    /// Advances and draws the emitters of every shown creature whose model box is in
    /// `frustum`; the others replay at most one lifespan of the time they skipped.
    pub fn update_particles(&mut self, camera: Transform3D, frustum: &[HalfSpace], delta: f32) {
        let Some(pools) = &mut self.particles else {
            return;
        };
        let view = view_basis(camera);
        pools.begin_frame();
        for unit in self.units.values_mut() {
            if unit.particles.is_none()
                && unit.item_particles.is_empty()
                && unit.ribbons.is_none()
                && unit.item_ribbons.is_empty()
            {
                continue;
            }
            let Some(bounds) = unit.model_bounds.as_ref() else {
                continue;
            };
            let model = bounds.model.clone();
            let in_frustum = unit.node.is_visible_in_tree() && {
                let (min, max) = model_world_box(bounds);
                crate::terrain::scenery::box_in_frustum(min, max, frustum)
            };
            if let Some(placed) = unit.particles.as_mut() {
                if in_frustum {
                    placed.update_and_draw(&model, delta, 1.0, &view, pools);
                } else {
                    placed.defer(delta);
                }
            }
            for (placed, item) in &mut unit.item_particles {
                // A hidden item (no attachment for its sheath state) emits nothing.
                if in_frustum && item.is_visible_in_tree() {
                    placed.update_and_draw(item, delta, 1.0, &view, pools);
                } else {
                    placed.defer(delta);
                }
            }
            if let Some(ribbons) = &mut unit.ribbons {
                if in_frustum {
                    if let Err(error) = ribbons.update_world_and_draw(&model, delta, 1.0) {
                        godot_error!("Unit ribbon: {error}");
                    }
                } else {
                    ribbons.hide();
                }
            }
            for (ribbons, item) in &mut unit.item_ribbons {
                if in_frustum && item.is_visible_in_tree() {
                    if let Err(error) = ribbons.update_world_and_draw(item, delta, 1.0) {
                        godot_error!("Item ribbon: {error}");
                    }
                } else {
                    ribbons.hide();
                }
            }
        }
        pools.end_frame();
    }

    /// The appearance of the local player's newest requested visual.
    pub fn local_player_appearance(&self) -> Option<&UnitAppearance> {
        self.units.get(&self.local_player_id?)?.appearance.as_ref()
    }

    /// `AnimationData.Fallback`, for scenes outside the world that pick clips themselves.
    pub(crate) fn animation_fallbacks(&mut self) -> &HashMap<u16, u16> {
        combat::load_fallbacks(&mut self.anim_fallbacks, &self.data_root)
    }

    /// Load `appearance` for a scene outside the world; `take_detached_visual` hands it out.
    pub fn request_detached_visual(&mut self, appearance: &UnitAppearance) -> u64 {
        let id = self.models.request(appearance, SheathState::Unarmed);
        self.detached.push(id);
        id
    }

    /// Main thread: the nodes of detached request `id` once loaded.
    pub fn take_detached_visual(&mut self, id: u64) -> Option<Result<Gd<Node3D>, String>> {
        let index = self
            .detached_arrived
            .iter()
            .position(|(request, _)| *request == id)?;
        let (_, loaded) = self.detached_arrived.swap_remove(index);
        Some(loaded.and_then(|parts| self.models.build_visual(parts, None)))
    }

    /// Drop detached request `id`, superseded by its scene: an arrival is discarded,
    /// keeping its decoded textures.
    pub fn cancel_detached_visual(&mut self, id: u64) {
        if let Some(index) = self.detached.iter().position(|request| *request == id) {
            self.detached.swap_remove(index);
        }
        if let Some(index) = self
            .detached_arrived
            .iter()
            .position(|(request, _)| *request == id)
        {
            let (_, loaded) = self.detached_arrived.swap_remove(index);
            if let Ok(parts) = loaded {
                self.models.discard(parts);
            }
        }
    }

    /// The appearance of unit `id`'s newest requested visual.
    pub fn unit_appearance(&self, id: u64) -> Option<&UnitAppearance> {
        self.units.get(&id)?.appearance.as_ref()
    }

    /// Place a player visual's weapons for `sheath`, as the world sheath sync does.
    pub fn place_player_weapons(
        &mut self,
        visual: &Gd<Node3D>,
        appearance: &UnitAppearance,
        sheath: SheathState,
    ) -> Result<(), String> {
        let UnitAppearance::Player(_, equipment, _) = appearance else {
            return Ok(());
        };
        let placements = self.models.player_weapon_placements(equipment, sheath)?;
        place_items(visual, &placements)
    }

    pub fn upsert(&mut self, parent: &mut Gd<Node3D>, snapshot: Unit) {
        let Some(position) = unit_position(snapshot) else {
            return;
        };
        let Some(name) = snapshot
            .get::<Player>()
            .map(|player| player.name.as_str())
            .or_else(|| snapshot.get::<Npc>().map(|npc| npc.name.as_str()))
            .or_else(|| crate::replicated::is_player_corpse(snapshot).then_some("PlayerCorpse"))
        else {
            return;
        };

        let initial_yaw = unit_yaw(snapshot, true).expect("New unit always has an initial yaw");
        let unit = self.units.entry(snapshot.server_id).or_insert_with(|| {
            spawn_unit(
                &mut self.root,
                parent,
                name,
                snapshot.has::<Player>(),
                position,
                initial_yaw,
            )
        });
        if unit.name != name {
            unit.node.set_name(name);
            unit.node.set_meta(UNIT_NAME_META, &name.to_variant());
            unit.name = name.to_owned();
        }
        let scale = snapshot
            .get::<shared::components::UnitScale>()
            .copied()
            .unwrap_or_default()
            .0;
        unit.node.set_scale(Vector3::ONE * scale);
        unit.is_player = snapshot.has::<Player>();
        unit.player_motion = snapshot.get::<PlayerMotion>().copied();
        unit.driver_movement = snapshot
            .get::<shared::components::VehicleDriverMovement>()
            .copied();
        unit.life_state = snapshot.get::<DeathState>().copied();
        unit.in_combat = snapshot
            .get::<CombatStatus>()
            .is_some_and(|status| status.0);
        request_unit_visual(unit, snapshot, &mut self.models);
        crate::survival_environment::unit_lights::sync(
            &mut unit.survival_light,
            &mut unit.node,
            snapshot.get::<shared::protocol::SurvivalLight>(),
        );
        if unit.is_player {
            if let Err(error) = mount::sync_passenger(
                unit,
                snapshot.get::<shared::components::VehiclePassenger>(),
                self.models.data_root(),
            ) {
                godot_error!("Passenger seating: {error}");
            }
            mount::sync_mount(unit, snapshot.get::<Mounted>(), &mut self.models);
        }
        combat::sync_weapon_classes(unit, &self.models);
        sync_unit_sheath(unit, snapshot, &mut self.models);
        sync_unit_pose(unit, snapshot, &mut self.models);
        sync_player_stand_state(unit, snapshot, &mut self.models);
        if sync_unit_death(unit, snapshot) {
            self.deaths.push(snapshot.server_id);
        }
        let fallbacks = combat::load_fallbacks(&mut self.anim_fallbacks, &self.data_root);
        sync_unit_animation(unit, snapshot, fallbacks);
        sync_unit_pick_selectability(unit, snapshot);
        unit.motion.forced_facing = snapshot.get::<shared::components::ForcedFacing>().copied();
        let control = snapshot.get::<MovementControl>().copied();
        if self.local_player_id == Some(snapshot.server_id)
            && control != unit.motion.control
            && std::env::var_os("BG_DIRECTORY").is_some()
        {
            godot_print!(
                "BG_TRAVEL_NATIVE_RECEIVED unix_ms={:.3} entity={} control={:?} position={:?}",
                godot::classes::Time::singleton().get_unix_time_from_system() * 1000.0,
                snapshot.server_id,
                control,
                position
            );
        }
        unit.motion.set_target(
            [position.x, position.y, position.z],
            snapshot.get::<Rotation>().map(|rotation| rotation.y),
            control,
        );
    }

    /// Attach arrived visuals within `VISUAL_BUDGET` of main-thread time (at least one step
    /// per frame), each brought up to its unit's snapshot. A creature visual no template
    /// makes yet is built in parts, one per frame (`Stage`), and becomes its template
    /// before it attaches; arrivals sharing its template wait for it.
    pub fn attach_loaded_visuals(&mut self, replica: &Replica) {
        self.arrived.extend(self.models.poll());
        let started = Instant::now();
        let mut queued = std::mem::take(&mut self.staged);
        let mut advanced = VecDeque::new();
        while started.elapsed() < VISUAL_BUDGET {
            if let Some(staged) = queued.pop_front() {
                let waits = matches!(staged.stage, Stage::Waiting)
                    && advanced.iter().chain(&queued).any(|other: &Staged| {
                        !matches!(other.stage, Stage::Waiting) && other.shares_template(&staged)
                    });
                if waits {
                    advanced.push_back(staged);
                } else {
                    advanced.extend(self.advance_staged(staged, replica));
                }
            } else if let Some((request, loaded)) = self.arrived.pop_front() {
                match loaded {
                    Ok(parts) if self.unit_loading(request) && self.models.needs_build(&parts) => {
                        let staged = Staged {
                            request,
                            parts,
                            stage: Stage::Queued,
                        };
                        let waits = advanced.iter().any(|other| other.shares_template(&staged));
                        advanced.push_back(Staged {
                            stage: if waits { Stage::Waiting } else { Stage::Queued },
                            ..staged
                        });
                    }
                    loaded => self.attach_arrived(request, loaded, None, replica),
                }
            } else {
                break;
            }
        }
        advanced.extend(queued);
        self.staged = advanced;
    }

    fn unit_loading(&self, request: u64) -> bool {
        self.units
            .values()
            .any(|unit| unit.loading.is_some_and(|(pending, _)| pending == request))
    }

    /// One step of `staged`, which returns unless it attached, failed or its unit no
    /// longer waits for it.
    fn advance_staged(&mut self, staged: Staged, replica: &Replica) -> Option<Staged> {
        let Staged {
            request,
            mut parts,
            stage,
        } = staged;
        if !self.unit_loading(request) {
            stage.free();
            self.attach_arrived(request, Ok(parts), None, replica);
            return None;
        }
        let next = match stage {
            Stage::Waiting if self.models.needs_build(&parts) => Ok(Stage::Queued),
            Stage::Waiting => {
                self.attach_arrived(request, Ok(parts), None, replica);
                return None;
            }
            Stage::Queued => self.models.start_build(&mut parts).map(Stage::Building),
            Stage::Building(build) => {
                self.models
                    .continue_build(&parts, build)
                    .map(|step| match step {
                        BuildStep::Building(build) => Stage::Building(build),
                        BuildStep::Built(visual) => Stage::Built(visual),
                    })
            }
            Stage::Built(visual) => match self.models.make_template(&parts, &visual) {
                Ok(()) => Ok(Stage::Templated(visual)),
                Err(error) => {
                    visual.free();
                    Err(error)
                }
            },
            Stage::Templated(visual) => {
                self.attach_arrived(request, Ok(parts), Some(visual), replica);
                return None;
            }
        };
        match next {
            Ok(stage) => Some(Staged {
                request,
                parts,
                stage,
            }),
            Err(error) => {
                self.models.discard(parts);
                self.attach_arrived(request, Err(error), None, replica);
                None
            }
        }
    }

    /// Attaches the arrived visual of `request` to its mount, its detached request or its
    /// unit, and brings the unit up to its snapshot.
    fn attach_arrived(
        &mut self,
        request: u64,
        loaded: Result<VisualParts, String>,
        built: Option<Gd<Node3D>>,
        replica: &Replica,
    ) {
        if let Some(index) = self.detached.iter().position(|id| *id == request) {
            self.detached.swap_remove(index);
            self.detached_arrived.push((request, loaded));
            return;
        }
        if let Some(unit) = self.units.values_mut().find(|unit| {
            unit.mount
                .as_ref()
                .is_some_and(|mount| mount.request == Some(request))
        }) {
            let mount = unit.mount.as_mut().expect("matched a mounted unit");
            mount.request = None;
            match loaded.and_then(|parts| self.models.build_world_visual(parts, None, None)) {
                Ok(model) => {
                    bind_visual_light(&model, self.light.as_ref());
                    unit.node.add_child(&model);
                    mount.bounds = model_bounds_of(&model);
                    mount.node = Some(model);
                    unit.geometry_changed();
                    mount::seat_rider(unit);
                }
                Err(error) => {
                    godot_error!("Mount of {}: {error}", unit.name);
                }
            }
            return;
        }
        let loading = self
            .units
            .iter_mut()
            .find(|(_, unit)| unit.loading.is_some_and(|(pending, _)| pending == request));
        let Some((&id, unit)) = loading else {
            // A superseded request, or its unit is gone.
            if let Ok(parts) = loaded {
                self.models.discard(parts);
            }
            if let Some(visual) = built {
                visual.free();
            }
            return;
        };
        let (_, sheath) = unit.loading.take().expect("matched a loading unit");
        let prepared_result_ok = loaded.is_ok();
        let existing_visual = unit.visual.is_some();
        if let (Some(pools), Some(root)) = (self.particles.as_mut(), self.root.as_mut()) {
            pools.attach(root);
        }
        let pools = self.particles.as_mut();
        attach_unit_visual(
            unit,
            id,
            (loaded, built),
            sheath,
            &self.models,
            self.light.as_ref(),
            pools,
        );
        log_visual_result(unit, id, request, existing_visual, prepared_result_ok);
        if let Some(snapshot) = replica.unit(id) {
            sync_unit_pick_selectability(unit, snapshot);
            // Every visual load read the gear rows, so the weapon and pose resolve now.
            combat::sync_weapon_classes(unit, &self.models);
            sync_unit_pose(unit, snapshot, &mut self.models);
            sync_player_stand_state(unit, snapshot, &mut self.models);
            sync_unit_sheath(unit, snapshot, &mut self.models);
            if sync_unit_death(unit, snapshot) {
                self.deaths.push(id);
            }
            let fallbacks = combat::load_fallbacks(&mut self.anim_fallbacks, &self.data_root);
            sync_unit_animation(unit, snapshot, fallbacks);
        }
    }

    /// Visuals requested and not yet attached.
    pub fn visuals_pending(&self) -> usize {
        self.units
            .values()
            .filter(|unit| unit.loading.is_some())
            .count()
    }

    /// The local player's visual is attached, or failed and was reported.
    pub fn local_visual_settled(&self) -> bool {
        self.local_player_id
            .and_then(|id| self.units.get(&id))
            .is_some_and(|unit| unit.loading.is_none())
    }

    /// Visuals read the scene light (`TerrainLight::bind_scene`), so only its arrival or
    /// removal rebinds them.
    pub fn update_lighting(&mut self, light: Option<TerrainLight>) {
        if self.light.is_some() != light.is_some() {
            for unit in self.units.values() {
                if let Some(visual) = &unit.visual {
                    bind_visual_light(visual, light.as_ref());
                }
            }
        }
        if let (Some(pools), Some(light)) = (&mut self.particles, &light) {
            pools.update_lighting(light);
        }
        self.light = light;
    }

    pub fn update_visibility(&mut self, replica: &Replica, minutes: f32) {
        let local_alive = self
            .local_player_id
            .and_then(|id| replica.unit(id))
            .and_then(|snapshot| snapshot.get::<Health>())
            .is_none_or(|health| health.current > 0.0);
        for (id, unit) in &mut self.units {
            let npc = replica.unit(*id).and_then(|snapshot| snapshot.get::<Npc>());
            let visible = npc.is_none_or(|npc| {
                npc_should_be_visible(npc_visibility_policy(npc.template_id), local_alive, minutes)
            });
            if unit.node.is_visible() != visible {
                unit.node.set_visible(visible);
            }
        }
    }

    pub fn check_local_visual(&mut self, replica: &Replica, delta: f32) {
        let unit = self.local_player_id.and_then(|id| replica.unit(id));
        if let Some(error) = self.local_visual_monitor.observe(unit, delta) {
            godot_error!("{error}");
        }
    }

    pub fn advance(&mut self, delta: f32) {
        self.adopt_local_mover();
        let mover = self.local_mover_id();
        let driver_control = self
            .local_player_id
            .and_then(|id| self.units.get(&id))
            .and_then(|unit| unit.motion.control);
        for (id, unit) in &mut self.units {
            if mover == Some(*id) && self.local_player_id != mover {
                // The NPC predicts input under its rider's epoch. The seated body
                // still follows the server and its visual follows the M2 attachment.
                unit.motion.control = driver_control.map(|control| MovementControl {
                    controlled: false,
                    ..control
                });
            }
            let local = self.local_player_id == Some(*id) || mover == Some(*id);
            advance_unit_transform(unit, local, delta);
            release_attack_sheath(unit, &mut self.models);
            mount::seat_rider(unit);
        }
        if self.units.values().all(|unit| unit.passenger.is_none()) {
            return;
        }
        let vehicles: HashMap<_, _> = self
            .units
            .iter()
            .filter_map(|(&id, unit)| {
                let host = if unit.is_player {
                    unit.mount.as_ref()?.node.as_ref()
                } else {
                    unit.visual.as_ref()
                };
                host.map(|node| (id, node.clone()))
            })
            .collect();
        for unit in self.units.values_mut() {
            if let Err(error) = mount::seat_passenger(unit, &vehicles) {
                godot_error!("Passenger attachment: {error}");
            }
        }
    }

    /// Drive every other player's model from its newest replicated flags. Called each
    /// frame after animation time advances, so the jump start, loop and landing play out
    /// as the local player's do; unchanged flags neither restart a clip nor its crossfade.
    /// A model missing a clip is a client failure; the other players still animate.
    /// Frames between foot IK ground queries at camera distance `distance`.
    ///
    /// Near units ask every frame. A foot 20 yd away covers a couple of pixels, so its
    /// ground is resampled every other frame and a far one every third; the solve and the
    /// blend still run every frame, so the pose never pops.
    fn foot_ik_query_stride(distance: f32) -> u64 {
        if distance <= FOOT_IK_NEAR_QUERY_RANGE {
            1
        } else if distance <= FOOT_IK_MID_QUERY_RANGE {
            2
        } else {
            3
        }
    }

    /// Applies client-side foot IK to every displayed unit in `range` of the camera.
    ///
    /// Only the visual skeleton moves. Airborne, swimming and flying units fade the solve
    /// out. Seated characters keep their authored pose, on the ground, in a chair, or
    /// as a rider. Forcing their feet to find ground moves the seated rig and its props.
    pub(crate) fn update_foot_ik(
        &mut self,
        frame: FootIkFrame,
        terrain: &crate::terrain::streaming::StreamedTerrain,
        surfaces: &mut crate::terrain::objects::TerrainObjects,
        collision_floor: &dyn Fn(Vec3) -> Option<f32>,
    ) {
        let FootIkFrame {
            frame,
            delta,
            camera,
            local_enabled,
            range,
            ground_epoch,
        } = frame;
        for (id, unit) in &mut self.units {
            let seated = unit.stand_state.is_some_and(StandState::is_sit);
            if seated || unit.mount.is_some() || unit.passenger.is_some() {
                continue;
            }
            let position = unit.node.get_global_position();
            let distance = Vec3::new(position.x, position.y, position.z).distance(camera);
            if distance > range {
                continue;
            }
            // Ground queries are the whole cost of the step, and a distant foot is a few
            // pixels wide: it reuses the surface it last found for a frame or two while
            // near units still ask every frame. The stride is per unit, so distant units
            // do not all query on the same frame.
            let stride = Self::foot_ik_query_stride(distance);
            let query_ground = stride == 1 || (frame + *id).is_multiple_of(stride);
            let Some(mut animation) = unit.animation_player() else {
                continue;
            };
            let (rig, skeleton) = {
                let mut player = animation.bind_mut();
                // A pose the animation did not sample this frame is the one the last solve
                // left: the feet are already planted, and rewriting the sampled pose to
                // solve it again would only repeat last frame's work.
                if !player.samples_poses() {
                    continue;
                }
                // Last frame's solve must not become this frame's authored pose.
                if player.pose_stale() {
                    player.restore_sampled_pose();
                }
                let (Some(rig), Some(skeleton)) = (player.leg_rig(), player.skeleton()) else {
                    continue;
                };
                (rig, skeleton)
            };
            let enabled = if self.local_player_id == Some(*id) {
                local_enabled
            } else if unit.death_applied {
                false
            } else {
                unit.player_motion.is_none_or(|motion| {
                    !motion.contains(
                        shared::components::PlayerMotion::FALLING
                            | shared::components::PlayerMotion::SWIMMING
                            | shared::components::PlayerMotion::FLYING
                            | shared::components::PlayerMotion::ADV_FLYING,
                    )
                })
            };
            let anchor = position.y;
            let floor_at = |x: f32, z: f32| {
                terrain
                    .height_at(x, z)
                    .into_iter()
                    .chain(collision_floor(Vec3::new(x, anchor, z)))
                    .max_by(f32::total_cmp)
            };
            let mut surface_at = |x: f32, z: f32, ceiling: f32, floor: f32| {
                surfaces.visible_surface_sample(
                    terrain.height_at(x, z),
                    x,
                    z,
                    floor,
                    ceiling - floor,
                    frame,
                )
            };
            let mut skeleton = skeleton;
            let scale = skeleton.get_global_transform().basis.get_scale().y;
            unit.foot_ik.apply(
                &mut skeleton,
                rig,
                scale,
                enabled,
                delta,
                query_ground,
                ground_epoch,
                &floor_at,
                &mut surface_at,
            );
        }
    }

    pub fn update_remote_locomotion(&mut self, delta: f32) -> Result<(), String> {
        let local = self.local_player_id;
        let mut errors = Vec::new();
        let fallbacks = combat::load_fallbacks(&mut self.anim_fallbacks, &self.data_root);
        for (id, unit) in &mut self.units {
            if let Err(error) = sync_remote_player_death(unit, local == Some(*id), delta) {
                errors.push(format!("Player {} death animation: {error}", unit.name));
            }
            let Some(locomotion) = remote_player_locomotion(
                unit.is_player,
                local == Some(*id),
                unit.player_motion,
                unit.life_state,
            ) else {
                continue;
            };
            let flying = unit
                .player_motion
                .is_some_and(|motion| motion.contains(PlayerMotion::FLYING));
            let facing = unit.node.get_rotation().y;
            let previous = unit.animation_facing.replace(facing);
            let locomotion = remote_player_facing_locomotion(locomotion, previous, facing, flying);
            unit.update_strafe_facing(locomotion.model_yaw, delta);
            if let Some(result) = mount::animate_mounted(unit, locomotion, flying, fallbacks) {
                if let Err(error) = result {
                    errors.push(error);
                }
                continue;
            }
            let Some(mut animation) = unit
                .visual
                .as_ref()
                .and_then(|visual| visual.try_get_node_as::<WowAnimationPlayer>("M2Animation"))
            else {
                continue;
            };
            if let Err(error) = update_player_animation(unit, &mut animation, locomotion, fallbacks)
            {
                errors.push(format!("Player {} {locomotion:?}: {error}", unit.name));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }

    /// NPC animation LOD: each NPC model samples its pose at the rate its camera
    /// distance and whether its bounds are in the view frustum allow; players always
    /// sample.
    pub fn apply_animation_lod(&mut self, camera: Vector3, frustum: &[HalfSpace], frame: u64) {
        for (id, unit) in &mut self.units {
            if unit.is_player {
                continue;
            }
            let Some(target) = &mut unit.lod_target else {
                continue;
            };
            let lod = npc_animation_lod(
                (target.bounds.position, target.bounds.end()),
                crate::terrain::objects::affine(target.model.get_global_transform()),
                Vec3::new(camera.x, camera.y, camera.z),
                frustum,
            );
            let sampling = target.model.is_visible_in_tree() && lod.samples_frame(frame, *id);
            if let Some(animation) = &mut target.animation {
                animation.bind_mut().set_sampling(sampling);
            }
            if let Some(materials) = &mut target.materials {
                materials.bind_mut().set_sampling(sampling);
            }
        }
    }

    /// Rejects remote units outside portal visibility from the camera while keeping
    /// their shadows: the outdoor admission of terrain and doodads applied to each
    /// unit's model and mount boxes. A remote unit's shadow fades out over the last tenth
    /// of `shadow_radius` from `camera` (retail `entityShadowFadeScale`; the M2 shader
    /// dithers it), and a drawn one beyond it casts none. The local player is always
    /// admitted and casts.
    pub fn cull_outdoor(
        &mut self,
        windows: Option<&[Vec<HalfSpace>]>,
        interiors: &[(Vec3, Vec3)],
        camera: Vec3,
        shadow_radius: f32,
    ) {
        for (id, unit) in &mut self.units {
            let local = Some(*id) == self.local_player_id;
            let world_box = unit_world_box(unit);
            let admitted = local
                || world_box.is_none_or(|(min, max)| {
                    crate::terrain::scenery::outdoor_box_admitted(min, max, windows, interiors)
                });
            // The shader fades by the batch node's origin: the unit's.
            let origin = unit.node.get_global_position();
            let in_shadow_range =
                local || Vec3::new(origin.x, origin.y, origin.z).distance(camera) < shadow_radius;
            if unit.admission == Some((admitted, in_shadow_range)) {
                continue;
            }
            apply_unit_admission(
                &unit.node.clone().upcast(),
                (admitted, in_shadow_range),
                unit.admission,
            );
            unit.admission = Some((admitted, in_shadow_range));
        }
        self.set_shadow_view(camera, shadow_radius);
    }

    /// Sets the camera and radius the M2 shader fades unit shadows by, when they change.
    pub(crate) fn set_shadow_view(&mut self, camera: Vec3, radius: f32) {
        // A finite radius keeps the shader's fade band finite; zero would divide by zero.
        let radius = radius.clamp(0.001, 1.0e30);
        if self.shadow_view == Some((camera, radius)) {
            return;
        }
        let mut server = godot::classes::RenderingServer::singleton();
        let position = Vector3::new(camera.x, camera.y, camera.z);
        if self
            .shadow_view
            .is_none_or(|(applied, _)| applied != camera)
        {
            crate::rebuild_guard::set_global_shader_parameter(
                &mut server,
                "unit_shadow_camera",
                &position.to_variant(),
            );
        }
        if self
            .shadow_view
            .is_none_or(|(_, applied)| applied != radius)
        {
            crate::rebuild_guard::set_global_shader_parameter(
                &mut server,
                "unit_shadow_radius",
                &radius.to_variant(),
            );
        }
        self.shadow_view = Some((camera, radius));
    }

    pub fn remove(&mut self, id: u64) {
        if let Some(unit) = self.units.remove(&id) {
            log_unit_removal("WORLD_UNIT_REMOVED", id, &unit);
            unit.node.free();
        }
        if self.local_player_id == Some(id) {
            self.local_player_id = None;
            self.controlled_unit = None;
        }
    }

    /// The unit visual models, whose templates a map release drops.
    pub(crate) fn models_mut(&mut self) -> &mut WorldModels {
        &mut self.models
    }

    pub fn reset(&mut self) {
        self.discard_staged();
        self.light = None;
        for (id, unit) in &self.units {
            log_unit_removal("WORLD_UNIT_RESET", *id, unit);
        }
        if let Some(pools) = &mut self.particles {
            pools.reset();
        }
        self.units.clear();
        self.deaths.clear();
        self.local_player_id = None;
        self.controlled_unit = None;
        self.local_visual_monitor = LocalVisualMonitor::default();
        self.selected_name = None;
        if let Some(root) = self.root.take() {
            root.free();
        }
    }

    /// Frees the staged visuals' nodes, which are in no tree.
    fn discard_staged(&mut self) {
        for staged in std::mem::take(&mut self.staged) {
            self.models.discard(staged.parts);
            staged.stage.free();
        }
    }

    /// Binds the node units and spell effects hang under (offline fixtures and census).
    pub(crate) fn set_root(&mut self, root: Gd<Node3D>) {
        self.root = Some(root);
    }

    pub fn root(&self) -> Option<Gd<Node3D>> {
        self.root.clone()
    }

    /// Unit `id`'s creature display (`None` for native players and units without one), whether
    /// a visual for it is loaded, and the locomotion clip last chosen on it.
    pub fn unit_display(&self, id: u64) -> Option<(Option<u32>, bool, Option<u16>)> {
        let unit = self.units.get(&id)?;
        let display_id = match unit.appearance {
            Some(UnitAppearance::Creature { display_id, .. })
            | Some(UnitAppearance::ShapeshiftForm { display_id, .. }) => Some(display_id),
            _ => None,
        };
        Some((display_id, unit.visual.is_some(), unit.animation))
    }

    /// The playback rate of an NPC's current clip (movement clips follow its speed).
    pub fn unit_animation_rate(&self, id: u64) -> Option<f32> {
        self.units
            .get(&id)?
            .visual
            .as_ref()?
            .try_get_node_as::<WowAnimationPlayer>("NpcModel/M2Animation")?
            .bind()
            .playback_rate()
    }

    /// Every unit's node and current visual, by server ID, for scene exports.
    pub(crate) fn scene_units(&self) -> Vec<SceneUnit> {
        let mut units: Vec<SceneUnit> = self
            .units
            .iter()
            .map(|(&id, unit)| SceneUnit {
                id,
                node: unit.node.clone(),
                name: unit.name.clone(),
                is_player: unit.is_player,
                is_local: self.local_player_id == Some(id),
                visual: unit.visual.clone(),
            })
            .collect();
        units.sort_by_key(|unit| unit.id);
        units
    }

    /// The unit's replicated name.
    pub fn unit_name(&self, id: u64) -> Option<&str> {
        Some(self.units.get(&id)?.name.as_str())
    }

    pub fn unit_node(&self, id: u64) -> Option<Gd<Node3D>> {
        Some(self.units.get(&id)?.node.clone())
    }

    /// The model unit `id` shows, once one has loaded.
    pub fn unit_visual(&self, id: u64) -> Option<Gd<Node3D>> {
        self.units.get(&id)?.visual.clone()
    }

    pub fn local_player_node(&self) -> Option<Gd<Node3D>> {
        Some(self.units.get(&self.local_player_id?)?.node.clone())
    }

    /// Camera/movement target: the possessed unit while its body is controlled, else the
    /// local player. A controlled GUID that is not replicated yet falls back to the player.
    pub fn controlled_unit_node(&self) -> Option<Gd<Node3D>> {
        self.controlled_unit
            .and_then(|id| self.units.get(&id))
            .or_else(|| self.units.get(&self.local_player_id?))
            .map(|unit| unit.node.clone())
    }

    pub fn set_controlled_unit(&mut self, id: Option<u64>) {
        self.controlled_unit = id;
    }

    pub(crate) fn local_footstep(&self) -> Option<crate::sound_footsteps::FootstepSample> {
        use game_engine_core::spell_visual::VoiceSource;

        let unit = self.units.get(&self.local_player_id?)?;
        let animation = unit.animation_player()?;
        let source = if let Some((race, sex)) = unit.visual_player_model {
            VoiceSource::Player { race, sex }
        } else {
            // The requested display is not the displayed model until attachment completes.
            if unit.loading.is_some() {
                return None;
            }
            match unit.appearance.as_ref()? {
                UnitAppearance::Creature { display_id, .. }
                | UnitAppearance::ShapeshiftForm { display_id, .. } => VoiceSource::Creature {
                    display_id: *display_id,
                },
                UnitAppearance::Player(..) => return None,
            }
        };
        Some(crate::sound_footsteps::FootstepSample {
            clock: animation.bind().footfall_clock(animation.instance_id())?,
            position: unit.node.get_global_position(),
            source,
        })
    }

    /// Compares the sampled local pose with the live skeleton after foot IK.
    pub(crate) fn local_pose_diagnostics(&self) -> Result<PoseDiagnosticOutcome, String> {
        let Some(id) = self.local_player_id else {
            return Ok(PoseDiagnosticOutcome::Missing("local_player_not_selected"));
        };
        let Some(unit) = self.units.get(&id) else {
            return Ok(PoseDiagnosticOutcome::Missing("local_player_unit_missing"));
        };
        if unit.visual.is_none() {
            return Ok(PoseDiagnosticOutcome::Missing(
                "local_player_visual_missing",
            ));
        }
        let Some(animation) = unit.animation_player() else {
            return Ok(PoseDiagnosticOutcome::Missing(
                "local_animation_player_missing",
            ));
        };
        let player = animation.bind();
        let Some(sample) = player.pose_diagnostic_sample() else {
            return Ok(PoseDiagnosticOutcome::Missing(
                "local_animation_sample_missing",
            ));
        };
        let Some(skeleton) = player.skeleton() else {
            return Ok(PoseDiagnosticOutcome::Missing("local_skeleton_missing"));
        };
        let bone_count = skeleton.get_bone_count().max(0) as usize;
        if sample.sampled_rotations.len() != bone_count {
            return Err(format!(
                "local player {id} sampled {} bone rotations for a {bone_count}-bone skeleton",
                sample.sampled_rotations.len()
            ));
        }
        let components = |rotation: Quaternion| [rotation.x, rotation.y, rotation.z, rotation.w];
        let bone_deviations: Vec<_> = sample
            .sampled_rotations
            .iter()
            .enumerate()
            .map(|(bone_index, sampled_rotation)| {
                let final_rotation = skeleton.get_bone_pose_rotation(bone_index as i32);
                BoneAngularDeviation {
                    bone_index,
                    bone_name: skeleton.get_bone_name(bone_index as i32).to_string(),
                    degrees: quaternion_angular_deviation_degrees(
                        components(*sampled_rotation),
                        components(final_rotation),
                    ),
                }
            })
            .collect();
        let maximum = bone_deviations
            .iter()
            .filter_map(|bone| {
                bone.degrees
                    .map(|degrees| (bone.bone_name.as_str(), degrees))
            })
            .max_by(|left, right| left.1.total_cmp(&right.1));
        let (max_deviation_bone, max_deviation_degrees) = match maximum {
            Some((bone_name, degrees)) => (Some(bone_name.to_owned()), Some(degrees)),
            None => (None, None),
        };
        Ok(PoseDiagnosticOutcome::Available(PoseDiagnostics {
            animation_id: sample.animation_id,
            sequence_id: sample.sequence_id,
            sequence_index: sample.sequence_index,
            animation_sampling: sample.sampling,
            animation_pose_varies: sample.pose_varies,
            animation_pose_stale: sample.pose_stale,
            animation_pose_written_this_frame: sample.pose_written_this_frame,
            animation_pose_write_count: sample.pose_writes,
            bone_deviations,
            max_deviation_bone,
            max_deviation_degrees,
            foot_ik: unit.foot_ik.last,
        }))
    }

    /// Owner snapshots decide local death; remote players use replicated life state.
    pub fn update_local_death(&mut self, dead: bool, delta: f32) -> Result<bool, String> {
        let Some(unit) = self.local_player_id.and_then(|id| self.units.get_mut(&id)) else {
            return Ok(false);
        };
        if dead {
            unit.update_strafe_facing(0.0, delta);
        }
        sync_player_death_animation(unit, dead)
    }

    pub fn update_local_locomotion(
        &mut self,
        locomotion: Locomotion,
        flying: bool,
        delta: f32,
    ) -> Result<(), String> {
        let Some(unit) = self.local_player_id.and_then(|id| self.units.get_mut(&id)) else {
            return Ok(());
        };
        let fallbacks = combat::load_fallbacks(&mut self.anim_fallbacks, &self.data_root);
        unit.update_strafe_facing(locomotion.model_yaw, delta);
        if let Some(result) = mount::animate_mounted(unit, locomotion, flying, fallbacks) {
            return result;
        }
        let mut animation = unit
            .animation_player()
            .ok_or_else(|| format!("Local player {} has no bone animation", unit.name))?;
        update_player_animation(unit, &mut animation, locomotion, fallbacks)
            .map_err(|error| format!("Local player {} animation: {error}", unit.name))
    }

    /// Player `server_id`'s social emote: a /wave plays once over its stance, a held
    /// emote replaces its standing clip until it moves. A unit not in view is ignored.
    pub fn receive_emote(
        &mut self,
        server_id: u64,
        emote: EmoteKind,
    ) -> Result<Option<u32>, String> {
        let Some(unit) = self.units.get_mut(&server_id) else {
            return Ok(None);
        };
        if emote == EmoteKind::MountSpecial {
            if self.mount_special_catalog.is_none() {
                self.mount_special_catalog = Some(
                    game_engine_core::mount_special::MountSpecialCatalog::read(&self.data_root)?,
                );
            }
            let fallbacks = combat::load_fallbacks(&mut self.anim_fallbacks, &self.data_root);
            return mount::play_special(
                unit,
                self.mount_special_catalog
                    .as_ref()
                    .expect("loaded mount special catalog"),
                fallbacks,
            );
        }
        let Some(mut animation) = unit
            .visual
            .as_ref()
            .and_then(|visual| visual.try_get_node_as::<WowAnimationPlayer>("M2Animation"))
        else {
            return Ok(None);
        };
        let Some(clip) = emotes::emote_clip(emote, self.models.visual_gear()?)? else {
            return Ok(None);
        };
        let fallbacks = combat::load_fallbacks(&mut self.anim_fallbacks, &self.data_root);
        let missing = || format!("Player {} has no {emote:?} clip", unit.name);
        match clip {
            emotes::EmoteClip::Held(id) => {
                let clip = animation.bind().resolve_clip(id, fallbacks);
                unit.emote = Some(clip.ok_or_else(missing)?);
            }
            emotes::EmoteClip::Once(id) => {
                animation
                    .bind_mut()
                    .play_action(id, false, ActionPriority::Reaction, fallbacks, None)?
                    .ok_or_else(missing)?;
            }
        }
        Ok(None)
    }

    /// Play an authored Emotes.db2 command once, without changing the replicated pose.
    pub fn receive_unit_emote(
        &mut self,
        event: shared::protocol::UnitEmoteEvent,
    ) -> Result<(), String> {
        let Some(unit) = self.units.get(&event.actor_entity) else {
            return Ok(());
        };
        let Some(mut animation) = unit.animation_player() else {
            return Ok(());
        };
        let clip = emotes::authored_emote_anim(event.emote_id, self.models.visual_gear()?)?;
        animation.bind_mut().play_exact_unit_emote(clip)?;
        Ok(())
    }

    pub fn local_player_mounted(&self) -> bool {
        self.local_player_id
            .and_then(|id| self.units.get(&id))
            .is_some_and(|unit| unit.mount.is_some())
    }

    /// The local player's replicated stand state.
    pub fn local_player_stand_state(&self) -> Option<StandState> {
        self.units.get(&self.local_player_id?)?.stand_state
    }

    pub fn local_player_facing(&self) -> Option<f32> {
        Some(self.units.get(&self.local_player_id?)?.motion.facing_yaw)
    }

    pub fn set_local_player_facing(&mut self, yaw: f32) {
        if let Some(unit) = self.local_player_id.and_then(|id| self.units.get_mut(&id)) {
            unit.motion.facing_yaw = yaw;
        }
    }

    /// The input mover is the source NPC only while its controlling seat is owned.
    pub fn local_mover_id(&self) -> Option<u64> {
        self.local_vehicle_id()
            .or_else(|| {
                self.controlled_unit
                    .filter(|id| self.units.contains_key(id))
            })
            .or(self.local_player_id)
    }

    fn local_vehicle_id(&self) -> Option<u64> {
        let rider = self.units.get(&self.local_player_id?)?;
        rider.driver_movement?;
        let control = rider.motion.control?;
        if !control.controlled {
            return None;
        }
        let passenger = rider.passenger.as_ref()?;
        let host = self.units.get(&passenger.state.driver)?;
        host.motion.target.yaw?;
        (!host.is_player).then_some(passenger.state.driver)
    }

    /// Take over the newest authoritative NPC pose once per rider control epoch.
    pub fn adopt_local_mover(&mut self) {
        let Some(epoch) = self.local_player_server_epoch() else {
            return;
        };
        let Some(id) = self.local_vehicle_id() else {
            return;
        };
        let unit = self.units.get_mut(&id).expect("Validated local NPC mover");
        if unit.motion.adopted_epoch == Some(epoch) {
            return;
        }
        let target = unit.motion.target;
        let yaw = target
            .yaw
            .expect("Local NPC mover requires source Rotation");
        unit.node.set_position(Vector3::new(
            target.position.x,
            target.position.y,
            target.position.z,
        ));
        unit.node.set_rotation(Vector3::new(0.0, yaw, 0.0));
        unit.motion.facing_yaw = yaw;
        unit.motion.adopted_epoch = Some(epoch);
    }

    pub fn local_mover_node(&self) -> Option<Gd<Node3D>> {
        Some(self.units.get(&self.local_mover_id()?)?.node.clone())
    }

    pub fn local_mover_facing(&self) -> Option<f32> {
        Some(self.units.get(&self.local_mover_id()?)?.motion.facing_yaw)
    }

    pub fn set_local_mover_facing(&mut self, yaw: f32) {
        if let Some(unit) = self.local_mover_id().and_then(|id| self.units.get_mut(&id)) {
            unit.motion.facing_yaw = yaw;
        }
    }

    pub fn local_vehicle_movement(&self) -> Option<shared::components::VehicleDriverMovement> {
        self.local_vehicle_id()?;
        self.units.get(&self.local_player_id?)?.driver_movement
    }

    pub fn local_input_blocked(&self) -> bool {
        self.local_player_controlled() && self.local_vehicle_movement().is_none()
    }

    pub fn local_player_controlled(&self) -> bool {
        self.local_player_id
            .and_then(|id| self.units.get(&id))
            .and_then(|unit| unit.motion.control)
            .is_some_and(|control| control.controlled)
    }

    pub fn local_player_id(&self) -> Option<u64> {
        self.local_player_id
    }

    /// The `MovementControl::epoch` whose position the local player adopted.
    pub fn local_player_epoch(&self) -> Option<u32> {
        self.units.get(&self.local_player_id?)?.motion.adopted_epoch
    }

    /// The newest server-replicated movement epoch, before motion adoption.
    pub fn local_player_server_epoch(&self) -> Option<u32> {
        self.units
            .get(&self.local_player_id?)?
            .motion
            .control
            .map(|control| control.epoch)
    }

    /// The newest server-replicated position of the local player.
    pub fn local_player_server_position(&self) -> Option<Vector3> {
        let target = self
            .units
            .get(&self.local_player_id?)?
            .motion
            .target
            .position;
        Some(Vector3::new(target.x, target.y, target.z))
    }

    /// The scene light units are lit by, once the world has one.
    pub fn light(&self) -> Option<&TerrainLight> {
        self.light.as_ref()
    }

    pub fn local_player_transform(&self) -> Option<Transform3D> {
        let unit = self.units.get(&self.local_player_id?)?;
        Some(unit.node.get_transform())
    }

    /// Match the selected character's exact name. Keep an existing match when a duplicate arrives.
    pub fn select_local_player(&mut self, selected_name: Option<&str>) {
        if self.selected_name.as_deref() != selected_name {
            self.selected_name = selected_name.map(str::to_owned);
            self.local_player_id = None;
            self.controlled_unit = None;
        }
        let Some(name) = selected_name else {
            return;
        };
        self.local_player_id = resolve_selected_player(&self.units, self.local_player_id, name);
    }
}

/// Held items and animation reach past a model's bind-pose mesh bounds.
const UNIT_BOX_MARGIN: f32 = 1.0;

/// A creature visual built in parts before it attaches (`WorldUnits::attach_loaded_visuals`).
struct Staged {
    request: u64,
    parts: VisualParts,
    stage: Stage,
}

impl Staged {
    fn shares_template(&self, other: &Staged) -> bool {
        WorldModels::shares_template(&self.parts, &other.parts)
    }
}

/// Where a staged visual's build is; each frame takes it one stage further.
enum Stage {
    /// Waits for the template a queued visual of its display makes.
    Waiting,
    /// Not started.
    Queued,
    /// Its body built, and some of its items attached (`CreatureBuild`).
    Building(CreatureBuild),
    /// Built; its template is not made yet.
    Built(Gd<Node3D>),
    /// Built, and its template made: it attaches next.
    Templated(Gd<Node3D>),
}

impl Stage {
    /// Frees the nodes built so far.
    fn free(self) {
        match self {
            Self::Building(build) => build.free(),
            Self::Built(visual) | Self::Templated(visual) => visual.free(),
            Self::Waiting | Self::Queued => {}
        }
    }
}

impl Drop for WorldUnits {
    fn drop(&mut self) {
        self.discard_staged();
    }
}

/// Applies camera admission and shadow radius `admission` to the unit subtree `node`,
/// whose last applied pair was `applied`; new geometry (`applied` `None`) also has its
/// batch materials marked as unit batches, whose shadow the M2 shader fades.
pub(crate) fn apply_unit_admission(
    node: &Gd<godot::classes::Node>,
    (admitted, in_shadow_range): (bool, bool),
    applied: Option<(bool, bool)>,
) {
    if applied.is_none() {
        mark_unit_shadow_fade(node);
    }
    if applied != Some((admitted, in_shadow_range)) {
        let mut node = node.clone();
        crate::animation::set_unit_admission(&mut node, admitted, in_shadow_range);
        crate::animation::refresh_unit_shadows(&node);
    }
}

/// Sets the M2 shader's `unit_shadow_fade` on every distinct batch material under `node`
/// that does not have it yet: units of one creature template share their materials.
fn mark_unit_shadow_fade(node: &Gd<godot::classes::Node>) {
    let _span = crate::profile::span(|| "unit.mark_shadow_fade".to_owned());
    let mut materials = std::collections::HashSet::new();
    let mut marked = 0;
    for mesh in node
        .find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done()
        .iter_shared()
    {
        let Some(mut material) = mesh
            .cast::<godot::classes::MeshInstance3D>()
            .get_active_material(0)
            .and_then(|material| material.try_cast::<godot::classes::ShaderMaterial>().ok())
        else {
            continue;
        };
        if materials.insert(material.instance_id())
            && !material
                .get_shader_parameter("unit_shadow_fade")
                .booleanize()
        {
            material.set_shader_parameter("unit_shadow_fade", &true.to_variant());
            marked += 1;
        }
    }
    crate::rebuild_guard::count(crate::rebuild_guard::Rebuild::MaterialRebind, marked);
}

/// World box of a unit's model and its mount's model, grown by `UNIT_BOX_MARGIN`;
/// `None` while it shows neither.
fn unit_world_box(unit: &UnitNode) -> Option<(Vec3, Vec3)> {
    let mount = unit.mount.as_ref().and_then(|mount| mount.bounds.as_ref());
    [unit.model_bounds.as_ref(), mount]
        .into_iter()
        .flatten()
        .map(model_world_box)
        .reduce(|(low, high), (min, max)| (low.min(min), high.max(max)))
        .map(|(min, max)| {
            (
                min - Vec3::splat(UNIT_BOX_MARGIN),
                max + Vec3::splat(UNIT_BOX_MARGIN),
            )
        })
}

/// The NPC animation rate for model-space `bounds` placed by `world_from_model`: by
/// the model's camera distance and whether its world box is in the view `frustum`,
/// the doodad box-vs-frustum test (`SceneryDistance::box_in_frustum`).
fn npc_animation_lod(
    (min, max): (Vector3, Vector3),
    world_from_model: Affine3A,
    camera: Vec3,
    frustum: &[HalfSpace],
) -> AnimationLod {
    let to_glam = |v: Vector3| Vec3::new(v.x, v.y, v.z);
    let in_frustum =
        SceneryDistance::new(to_glam(min), to_glam(max), world_from_model).box_in_frustum(frustum);
    AnimationLod::new(
        Vec3::from(world_from_model.translation).distance(camera),
        in_frustum,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_work_pose_keeps_the_emote_but_not_npc_stand_state() {
        let pose = UnitPose {
            stand_state: StandState::Kneel,
            sheath_state: SheathState::Melee,
            emote_state: 234,
        };
        let work = player_work_pose(true, pose);
        assert_eq!(work.stand_state, StandState::Stand);
        assert_eq!(work.sheath_state, SheathState::Melee);
        assert_eq!(work.emote_state, 234, "STATE_WORK_CHOPWOOD");
        assert_eq!(player_work_pose(false, pose), pose);
    }

    /// A camera at the origin looking down -Z with a 90° view, near 0.05, far 1000.
    fn forward_frustum() -> Vec<HalfSpace> {
        [
            (Vec3::new(0.0, 0.0, -1.0), -0.05),
            (Vec3::new(0.0, 0.0, 1.0), 1000.0),
            (Vec3::new(1.0, 0.0, -1.0), 0.0),
            (Vec3::new(-1.0, 0.0, -1.0), 0.0),
            (Vec3::new(0.0, 1.0, -1.0), 0.0),
            (Vec3::new(0.0, -1.0, -1.0), 0.0),
        ]
        .into_iter()
        .map(|(normal, d)| HalfSpace { normal, d })
        .collect()
    }

    /// The rate of a 1-yard NPC box centered at `position` seen from the origin.
    fn lod_at(position: Vec3) -> AnimationLod {
        npc_animation_lod(
            (Vector3::splat(-0.5), Vector3::splat(0.5)),
            Affine3A::from_translation(position),
            Vec3::ZERO,
            &forward_frustum(),
        )
    }

    /// NPC animation LOD from bounds and the view frustum alone, so it is the same with
    /// or without a renderer: in view it samples by distance, out of view or beyond
    /// 60 yd it freezes.
    #[test]
    fn npc_animation_lod_samples_in_the_frustum_and_freezes_outside_or_far() {
        assert_eq!(lod_at(Vec3::new(0.0, 0.0, -10.0)), AnimationLod::Full);
        assert_eq!(lod_at(Vec3::new(0.0, 0.0, -35.0)), AnimationLod::Strided(2));
        assert_eq!(lod_at(Vec3::new(0.0, 0.0, -45.0)), AnimationLod::Strided(3));
        assert_eq!(lod_at(Vec3::new(0.0, 0.0, -57.0)), AnimationLod::Strided(6));
        assert_eq!(lod_at(Vec3::new(0.0, 0.0, -70.0)), AnimationLod::Frozen);
        assert_eq!(lod_at(Vec3::new(0.0, 0.0, 10.0)), AnimationLod::Frozen);
        assert_eq!(lod_at(Vec3::new(13.0, 0.0, -10.0)), AnimationLod::Frozen);
        // A box straddling the frustum edge is in view.
        assert_eq!(lod_at(Vec3::new(10.3, 0.0, -10.0)), AnimationLod::Full);
        assert!(lod_at(Vec3::new(0.0, 0.0, -10.0)).samples_frame(7, 3));
        assert!(!lod_at(Vec3::new(0.0, 0.0, 10.0)).samples_frame(7, 3));
    }

    /// q and -q are one rotation; a visible turn is not absorbed by the tolerance.
    #[test]
    fn same_facing_ignores_quaternion_sign_and_rounding_but_not_turns() {
        let facing = glam::Quat::from_rotation_y(1.3);
        assert!(same_facing(facing, -facing));
        assert!(same_facing(facing, glam::Quat::from_rotation_y(1.3 + 1e-6)));
        assert!(!same_facing(
            facing,
            glam::Quat::from_rotation_y(1.3 + 1e-3)
        ));
    }

    const PLAYER_ID: u64 = 42;

    fn player_replica() -> Replica {
        let mut replica = Replica::for_tests();
        replica.insert(
            PLAYER_ID,
            Player {
                name: "Alice".into(),
                race: 1,
                class: 2,
                appearance: Default::default(),
            },
        );
        let visual =
            CharacterVisual::from(replica.unit(PLAYER_ID).unwrap().get::<Player>().unwrap());
        replica.insert(PLAYER_ID, visual);
        replica.insert(
            PLAYER_ID,
            Position {
                x: 10.0,
                y: 20.0,
                z: -30.0,
            },
        );
        replica
    }

    #[test]
    fn missing_local_character_visual_is_reported_after_the_grace_period() {
        let mut replica = player_replica();
        let mut monitor = LocalVisualMonitor::default();
        for _ in 0..400 {
            assert!(monitor.observe(replica.unit(PLAYER_ID), 0.02).is_none());
        }
        replica.remove::<CharacterVisual>(PLAYER_ID);
        for _ in 0..299 {
            assert!(monitor.observe(replica.unit(PLAYER_ID), 0.02).is_none());
        }
        let error = monitor.observe(replica.unit(PLAYER_ID), 0.02).unwrap();
        assert!(error.contains("has Player but no CharacterVisual"));
        assert!(monitor.observe(replica.unit(PLAYER_ID), 0.02).is_none());

        let visual =
            CharacterVisual::from(replica.unit(PLAYER_ID).unwrap().get::<Player>().unwrap());
        replica.insert(PLAYER_ID, visual);
        assert!(monitor.observe(replica.unit(PLAYER_ID), 0.02).is_none());
        replica.remove::<CharacterVisual>(PLAYER_ID);
        for _ in 0..299 {
            assert!(monitor.observe(replica.unit(PLAYER_ID), 0.02).is_none());
        }
        assert!(monitor.observe(replica.unit(PLAYER_ID), 0.02).is_some());
    }

    #[test]
    fn recruited_transient_uses_the_unchanged_creature_display_path() {
        let id = 42;
        let mut replica = Replica::for_tests();
        replica.insert(
            id,
            Npc {
                template_id: 42383,
                name: "Transient".into(),
            },
        );
        replica.insert(id, ModelDisplay { display_id: 32816 });
        replica.insert(id, UnitFlags(33024));
        replica.insert(id, shared::components::UnitFlags2(2048));
        let expected = Some(UnitAppearance::Creature {
            display_id: 32816,
            items: EquipmentAppearance::default(),
        });
        for position in [
            Position {
                x: -10504.7,
                y: 60.6,
                z: -1042.87,
            },
            Position {
                x: -9952.0,
                y: 33.574837,
                z: -70.005844,
            },
        ] {
            replica.insert(id, position);
            let unit = replica.unit(id).unwrap();
            assert!(!unit.has::<Player>());
            assert!(!unit.has::<CharacterVisual>());
            assert_eq!(unit_appearance(unit, None), expected);
        }
    }

    #[test]
    fn character_visual_selects_equipped_model_for_npc_and_player() {
        use shared::components::{EquipmentVisualSlot, EquippedAppearanceEntry};

        let mut replica = player_replica();
        let visual = replica
            .unit(PLAYER_ID)
            .unwrap()
            .get::<CharacterVisual>()
            .unwrap()
            .clone();
        let equipment = EquipmentAppearance {
            entries: vec![EquippedAppearanceEntry {
                slot: EquipmentVisualSlot::MainHand,
                item_id: Some(19019),
                definition_source: Some(shared::item_data::ItemDefinitionSource::Retail),
                display_info_id: None,
                inventory_type: 13,
                hidden: false,
            }],
        };
        replica.insert(PLAYER_ID, equipment.clone());
        let follower_id = 43;
        replica.insert(
            follower_id,
            Npc {
                template_id: 123,
                name: "Follower".into(),
            },
        );
        replica.insert(follower_id, visual.clone());
        replica.insert(follower_id, equipment.clone());
        let form_race = visual.race;
        let form_class = visual.class;
        let native = 57899;
        replica.insert(follower_id, ModelDisplay { display_id: native });
        let expected = Some(UnitAppearance::Player(visual, equipment, None));
        assert_eq!(
            unit_appearance(replica.unit(PLAYER_ID).unwrap(), None),
            expected
        );
        assert_eq!(
            unit_appearance(replica.unit(follower_id).unwrap(), Some(native)),
            expected
        );
        replica.insert(follower_id, ModelDisplay { display_id: 115603 });
        assert_eq!(
            unit_appearance(replica.unit(follower_id).unwrap(), Some(native)),
            Some(UnitAppearance::ShapeshiftForm {
                display_id: 115603,
                race: form_race,
                class: form_class,
                items: EquipmentAppearance::default()
            })
        );
    }

    #[test]
    fn guild_tabard_replication_changes_and_removal_invalidate_the_player_visual() {
        use shared::guild_creation::GuildTabardDesign;
        let mut replica = player_replica();
        let original = unit_appearance(replica.unit(PLAYER_ID).unwrap(), None);
        let design = GuildTabardDesign {
            icon: 1,
            icon_color: 2,
            border: 3,
            border_color: 4,
            background_color: 5,
        };
        replica.insert(PLAYER_ID, design);
        let registered = unit_appearance(replica.unit(PLAYER_ID).unwrap(), None);
        assert!(
            original != registered,
            "Registered guild appearance must repaint worn tabards"
        );
        replica.insert(PLAYER_ID, GuildTabardDesign { icon: 2, ..design });
        let changed = unit_appearance(replica.unit(PLAYER_ID).unwrap(), None);
        assert!(
            registered != changed,
            "Subsequent saves must repaint worn tabards"
        );
        replica.remove::<GuildTabardDesign>(PLAYER_ID);
        let removed = unit_appearance(replica.unit(PLAYER_ID).unwrap(), None);
        assert!(
            removed == original,
            "Leaving guild removes its tabard appearance"
        );
    }

    #[test]
    fn player_model_display_consumes_cat_bear_and_native_restoration() {
        // Human male ChrModel 1; Cat/Bear SpellShapeshiftForm 1/5 in build 69933.
        let native = 57899;
        let mut replica = player_replica();
        for expected in [native, 115603, 115602, native] {
            replica.insert(
                PLAYER_ID,
                ModelDisplay {
                    display_id: expected,
                },
            );
            let unit = replica.unit(PLAYER_ID).unwrap();
            let actual = match unit_appearance(unit, Some(native)).expect("player appearance") {
                UnitAppearance::Creature { display_id, .. }
                | UnitAppearance::ShapeshiftForm { display_id, .. } => display_id,
                UnitAppearance::Player(_, _, _) => native,
            };
            assert_eq!(actual, expected);
            assert!(
                unit.has::<Player>(),
                "form must not change replicated player identity"
            );
        }
    }

    #[test]
    fn local_facing_starts_at_spawn_yaw_and_changes_only_for_controlled_yaw() {
        let spawn_yaw = 5.10444 + std::f32::consts::FRAC_PI_2;
        let mut motion = UnitMotion::new([0.0; 3], spawn_yaw);
        assert_eq!(motion.facing_yaw, spawn_yaw);
        let pose = MotionPose {
            position: glam::Vec3::ZERO,
            rotation: glam::Quat::IDENTITY,
        };
        motion.set_target(
            [0.0; 3],
            Some(1.25),
            Some(MovementControl {
                epoch: 1,
                controlled: false,
            }),
        );
        motion.advance(pose, true, 0.1);
        assert_eq!(motion.facing_yaw, spawn_yaw);
        motion.set_target(
            [0.0; 3],
            Some(1.25),
            Some(MovementControl {
                epoch: 2,
                controlled: true,
            }),
        );
        motion.advance(pose, true, 0.1);
        assert_eq!(motion.facing_yaw, 1.25);
        motion.set_target(
            [0.0; 3],
            None,
            Some(MovementControl {
                epoch: 2,
                controlled: true,
            }),
        );
        motion.advance(pose, true, 0.1);
        assert_eq!(motion.facing_yaw, 1.25);
    }

    #[test]
    fn compass_facing_is_adopted_once_without_overriding_later_turns_or_teleports() {
        use shared::components::ForcedFacing;
        let mut motion = UnitMotion::new([1.0, 2.0, 3.0], 0.0);
        let pose = MotionPose {
            position: [1.0, 2.0, 3.0].into(),
            rotation: glam::Quat::IDENTITY,
        };
        motion.set_target(
            [1.0, 2.0, 3.0],
            Some(0.0),
            Some(MovementControl {
                epoch: 7,
                controlled: false,
            }),
        );
        motion.advance(pose, true, 0.05);
        motion.forced_facing = Some(ForcedFacing {
            epoch: 8,
            yaw: 1.25,
        });
        motion.set_target(
            [1.0, 2.0, 3.0],
            Some(0.0),
            Some(MovementControl {
                epoch: 8,
                controlled: false,
            }),
        );
        let turned = motion.advance(pose, true, 0.05);
        assert_eq!(turned.position, pose.position);
        assert!(turned.rotation.dot(glam::Quat::from_rotation_y(1.25)).abs() > 0.99999);
        assert_eq!(motion.facing_yaw, 1.25);
        let player_turn = MotionPose {
            rotation: glam::Quat::from_rotation_y(2.25),
            ..turned
        };
        motion.facing_yaw = 2.25;
        let retained = motion.advance(player_turn, true, 0.05);
        assert_eq!(retained, player_turn);
        assert_eq!(motion.facing_yaw, 2.25);
        motion.forced_facing = Some(ForcedFacing {
            epoch: 7,
            yaw: 0.25,
        });
        motion.set_target(
            [10.0, 2.0, 3.0],
            Some(0.25),
            Some(MovementControl {
                epoch: 9,
                controlled: false,
            }),
        );
        let teleported = motion.advance(retained, true, 0.05);
        assert_eq!(teleported.position.to_array(), [10.0, 2.0, 3.0]);
        assert_eq!(teleported.rotation, player_turn.rotation);
        assert_eq!(motion.facing_yaw, 2.25);
    }

    #[test]
    fn unit_motion_preserves_prediction_then_applies_changed_control_epoch() {
        use game_engine_core::unit_motion_data::MotionPose;
        use shared::components::MovementControl;

        let mut motion = UnitMotion::new([1.0, 2.0, 3.0], 0.0);
        motion.set_target(
            [10.0, 20.0, 30.0],
            Some(1.5),
            Some(MovementControl {
                epoch: 7,
                controlled: false,
            }),
        );
        let predicted = MotionPose {
            position: [4.0, 5.0, 6.0].into(),
            rotation: Default::default(),
        };
        let adopted = motion.advance(predicted, true, 0.05);
        assert_eq!(adopted.position, predicted.position);
        assert_eq!(adopted.rotation, predicted.rotation);
        assert_eq!(motion.adopted_epoch, Some(7));

        motion.set_target(
            [40.0, 50.0, 60.0],
            Some(2.0),
            Some(MovementControl {
                epoch: 7,
                controlled: false,
            }),
        );
        assert_eq!(
            motion.advance(predicted, true, 0.05).position,
            predicted.position
        );
        motion.set_target(
            [40.0, 50.0, 60.0],
            Some(2.0),
            Some(MovementControl {
                epoch: 8,
                controlled: false,
            }),
        );
        let corrected = motion.advance(predicted, true, 0.05);
        assert_eq!(corrected.position.to_array(), [40.0, 50.0, 60.0]);
        assert_eq!(corrected.rotation, predicted.rotation);
        assert_eq!(motion.adopted_epoch, Some(8));
    }

    /// Another player swimming at the Northshire lake (seabed 140.07, surface 143.99): its
    /// node follows the server's replicated height, floating or mid-water, never the seabed.
    #[test]
    fn remote_swimmer_follows_replicated_height_not_the_seabed() {
        use game_engine_core::unit_motion_data::MotionPose;

        let seabed = [-8558.0, 140.07, 500.0];
        let floating = [-8558.0, shared::movement::swim_top(143.99), 500.0];
        let mut motion = UnitMotion::new(seabed, 0.0);
        motion.set_target(floating, None, None);
        let mut pose = MotionPose {
            position: seabed.into(),
            rotation: Default::default(),
        };
        for _ in 0..60 {
            pose = motion.advance(pose, false, 1.0 / 30.0);
        }
        assert!(
            (pose.position.y - floating[1]).abs() < 0.001,
            "remote swimmer at {}",
            pose.position
        );
        motion.set_target([-8558.0, 141.5, 500.0], None, None);
        for _ in 0..60 {
            pose = motion.advance(pose, false, 1.0 / 30.0);
        }
        assert!(
            (pose.position.y - 141.5).abs() < 0.001,
            "mid-water {}",
            pose.position
        );
    }

    #[test]
    fn unit_motion_remote_target_survives_missing_yaw_and_local_control_absence() {
        use game_engine_core::unit_motion_data::MotionPose;

        let mut motion = UnitMotion::new([0.0; 3], 0.0);
        motion.set_target([10.0, 0.0, 0.0], Some(1.0), None);
        motion.set_target([20.0, 0.0, 0.0], None, None);
        let current = MotionPose {
            position: [0.0; 3].into(),
            rotation: Default::default(),
        };
        let local = motion.advance(current, true, 0.05);
        assert_eq!(local.position, current.position);
        assert_eq!(motion.adopted_epoch, None);
        let remote = motion.advance(current, false, 0.05);
        assert_eq!(remote.position.to_array(), [10.0, 0.0, 0.0]);
        let rotation = remote.rotation.to_array();
        assert!((rotation[1] - 0.25_f32.sin()).abs() < 0.00001);
        assert!((rotation[3] - 0.25_f32.cos()).abs() < 0.00001);
    }

    #[test]
    fn unit_motion_controlled_follow_does_not_reuse_a_removed_rotation() {
        use game_engine_core::unit_motion_data::MotionPose;
        use shared::components::MovementControl;

        let mut motion = UnitMotion::new([0.0; 3], 0.0);
        let control = Some(MovementControl {
            epoch: 2,
            controlled: true,
        });
        motion.set_target([10.0, 0.0, 0.0], Some(1.0), control);
        let first = motion.advance(
            MotionPose {
                position: [0.0; 3].into(),
                rotation: Default::default(),
            },
            true,
            0.05,
        );
        assert_eq!(first.position.to_array(), [5.0, 0.0, 0.0]);
        motion.set_target([15.0, 0.0, 0.0], None, control);
        let second = motion.advance(first, true, 0.05);
        assert_eq!(second.position.to_array(), [10.0, 0.0, 0.0]);
        assert_eq!(second.rotation, first.rotation);
    }

    #[test]
    fn replicated_position_uses_authoritative_axes_without_conversion() {
        let mut replica = player_replica();
        assert_eq!(
            unit_position(replica.unit(PLAYER_ID).unwrap()),
            Some(Vector3::new(10.0, 20.0, -30.0))
        );
        replica.remove::<Position>(PLAYER_ID);
        assert_eq!(unit_position(replica.unit(PLAYER_ID).unwrap()), None);
    }

    #[test]
    fn newest_matching_node_wins_initial_duplicate_selection_not_largest_server_id() {
        let units = [
            (900, "Alice", true, 0),
            (2, "Alice", true, 1),
            (7, "Alice", false, 2),
            (11, "Bob", true, 3),
        ];
        assert_eq!(
            newest_matching_player(units.into_iter(), "Alice"),
            (Some(2), 2)
        );
        assert_eq!(
            newest_matching_player(units.into_iter(), "Bob"),
            (Some(11), 1)
        );
        assert_eq!(
            newest_matching_player(units.into_iter(), "Missing"),
            (None, 0)
        );
    }

    #[test]
    fn yaw_uses_wire_y_and_original_spawn_defaults_without_resetting_updates() {
        let mut replica = player_replica();
        let yaw = |replica: &Replica, is_new| unit_yaw(replica.unit(PLAYER_ID).unwrap(), is_new);
        assert_eq!(yaw(&replica, true), Some(PI));
        assert_eq!(yaw(&replica, false), None);
        replica.remove::<Player>(PLAYER_ID);
        assert_eq!(yaw(&replica, true), Some(0.0));
        replica.insert(
            PLAYER_ID,
            Rotation {
                x: 0.5,
                y: 1.25,
                z: -0.75,
            },
        );
        assert_eq!(yaw(&replica, true), Some(1.25));
        assert_eq!(yaw(&replica, false), Some(1.25));
    }
}
