//! Sequence-local M2 bone playback on Godot's native Skeleton3D palette.
//! Poses use local pivots matching the skeleton's rest and absolute inverse binds.
use game_engine_core::movement_animation_data::locomotion_playback_rate;
use game_engine_core::{
    asset::m2_format::m2_anim,
    m2,
    m2_material::{
        self, BatchBinding, MaterialSample, MaterialSnapshot, MaterialSource, MaterialTime,
        MaterialTracks, MaterialTransition,
    },
};
use godot::{
    builtin::{Basis, Quaternion, Vector3},
    classes::{INode, MeshInstance3D, Node, Skeleton3D},
    prelude::*,
};

#[cfg(test)]
use godot::builtin::Transform3D;

mod action;
mod attachment;
mod billboard;
mod footfall;
pub(crate) use attachment::{refresh_unit_shadows, set_unit_admission, take_gate_time_ms};
pub(crate) use footfall::FootfallClock;
mod momentum;
mod mount_special;
mod parent;
#[cfg(test)]
mod parent_affine_tests;
#[cfg(test)]
mod parent_tests;
mod pose_frame;
mod pose_writer;
use pose_frame::{AffineBanks, PoseFrame};
#[cfg(test)]
mod replacement_tests;
mod sequence_plan;
pub(crate) use action::ActionPriority;
pub(crate) mod lod;

const MIN_MOVEMENT_BLEND_MS: f32 = 150.0;
/// Death plays once, then an authored Dead clip holds the corpse pose.
const ANIM_DEATH: u16 = 1;
const ANIM_DEAD: u16 = 6;
const ANIM_STAND: u16 = 0;
// GameObject spawn (solarityclient GameObjectAnimationState) and creature Birth.
const ANIM_SPAWN: u16 = 145;
const ANIM_BIRTH: u16 = 158;
const ANIM_CLOSE: u16 = 146;
const ANIM_OPEN: u16 = 148;
const ANIM_OPENED: u16 = 149;
const ANIM_JUMP_START: u16 = 37;
const ANIM_JUMP: u16 = 38;
const ANIM_JUMP_END: u16 = 39;
pub(crate) const ANIM_FALL: u16 = 40;
const ANIM_SWIM_IDLE: u16 = 41;
const ANIM_SWIM_BACKWARDS: u16 = 45;
const ANIM_JUMP_LAND_RUN: u16 = 187;

/// A stand state pose loop with its one-shot down and up clips (wowdev AnimationList;
/// AnimationData.db2 12.1.0.69933 falls the loop and up clip back to the down clip).
struct PoseClips {
    down: u16,
    pose: u16,
    up: u16,
}

const POSE_CLIPS: [PoseClips; 3] = [
    // SitGroundDown, SitGround, SitGroundUp.
    PoseClips {
        down: 96,
        pose: 97,
        up: 98,
    },
    // SleepDown, Sleep, SleepUp.
    PoseClips {
        down: 99,
        pose: 100,
        up: 101,
    },
    // KneelStart, KneelLoop, KneelEnd.
    PoseClips {
        down: 114,
        pose: 115,
        up: 116,
    },
];

fn pose_clips(matches: impl Fn(&PoseClips) -> bool) -> Option<&'static PoseClips> {
    POSE_CLIPS.iter().find(|clips| matches(clips))
}

fn constant_or<T: Copy>(component: sequence_plan::Component<T>, sample: impl FnOnce() -> T) -> T {
    match component {
        sequence_plan::Component::Constant(value) => value,
        sequence_plan::Component::Sampled => sample(),
    }
}

fn wow_vec3(value: [f32; 3]) -> Vector3 {
    Vector3::new(value[0], value[2], -value[1])
}

pub(crate) struct PoseDiagnosticSample {
    pub animation_id: u16,
    pub sequence_id: u16,
    pub sequence_index: usize,
    pub sampled_rotations: Vec<Quaternion>,
    pub sampling: bool,
    pub pose_varies: bool,
    pub pose_stale: bool,
    pub pose_written_this_frame: bool,
    pub pose_writes: u64,
}

#[derive(Clone, Copy)]
struct BonePose {
    position: Vector3,
    rotation: Quaternion,
    scale: Vector3,
}

impl BonePose {
    #[cfg(test)]
    fn transform(self) -> Transform3D {
        Transform3D::new(
            Basis::from_quaternion(self.rotation).scaled(self.scale),
            self.position,
        )
    }

    fn blend(self, target: Self, weight: f32) -> Self {
        Self {
            position: self.position.lerp(target.position, weight),
            rotation: blend_rotation(self.rotation, target.rotation, weight),
            scale: self.scale.lerp(target.scale, weight),
        }
    }
}

fn blend_rotation(start: Quaternion, target: Quaternion, weight: f32) -> Quaternion {
    let mut end = target;
    let mut dot = start.dot(end);
    if dot < 0.0 {
        end = -end;
        dot = -dot;
    }
    let (start_weight, end_weight) = if dot > 0.9995 {
        (1.0 - weight, weight)
    } else {
        let angle = dot.acos();
        let denominator = angle.sin();
        (
            ((1.0 - weight) * angle).sin() / denominator,
            (weight * angle).sin() / denominator,
        )
    };
    Quaternion::new(
        start.x * start_weight + end.x * end_weight,
        start.y * start_weight + end.y * end_weight,
        start.z * start_weight + end.z * end_weight,
        start.w * start_weight + end.w * end_weight,
    )
    .normalized()
}

enum Outgoing {
    Sequence { index: usize, time_ms: f64 },
    Snapshot(PoseFrame),
}

struct Transition {
    outgoing: Outgoing,
    elapsed_ms: f32,
    duration_ms: f32,
}

impl Transition {
    fn weight(&self) -> f32 {
        (self.elapsed_ms / self.duration_ms).clamp(0.0, 1.0)
    }
}

fn sample_roll(state: &mut u64, upper: u32) -> u32 {
    let threshold = upper.wrapping_neg() % upper;
    loop {
        *state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut value = *state;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
        let value = (value ^ (value >> 31)) as u32;
        if value >= threshold {
            return value % upper;
        }
    }
}

/// Global-sequence tracks keep their keys in timeline 0 for every sequence.
fn keyframed<T>(track: &m2_anim::AnimTrack<T>, sequence: usize) -> bool {
    let timeline = if track.global_sequence < 0 {
        sequence
    } else {
        0
    };
    track
        .sequences
        .get(timeline)
        .is_some_and(|(times, _)| times.len() > 1)
}

/// Deterministic M2 sequence controller, independent of Godot frame timing.
/// The caller owns explicit clip selection, time advancement and pause policy.
pub struct AnimationState {
    sequences: Vec<m2::Sequence>,
    tracks: std::sync::Arc<Vec<m2::BoneAnimTracks>>,
    /// Per own sequence: the bone components that do not depend on time.
    plans: std::sync::Arc<sequence_plan::SequencePlans>,
    parent: Option<parent::ParentBank>,
    affine_banks: Option<AffineBanks>,
    pose_context: billboard::PoseContext,
    material_tracks: MaterialTracks,
    material_snapshot: MaterialSnapshot,
    /// Global sequence durations (ms) and the model's global clock, which runs
    /// whichever sequence plays.
    global_sequences: Vec<u32>,
    global_ms: f64,
    local_pivots: Vec<Vector3>,
    current: usize,
    replacements: std::collections::HashMap<u16, u16>,
    source_id: u16,
    /// Resolved successor for an explicitly selected game-object transition.
    completion_id: Option<u16>,
    time_ms: f64,
    looping: bool,
    /// World idles vary; a staged battle repeats its base idle without roaming flourishes.
    vary_loops: bool,
    transition: Option<Transition>,
    random_state: u64,
    /// Per sequence: whether any bone track has more than one keyframe.
    sequence_animated: Vec<bool>,
    /// Combat/spell clip layered over the selected sequence.
    action: Option<action::ActionLayer>,
    mount_special_end: Option<f64>,
    rider_kits: Option<mount_special::RiderKits>,
    kit_bones: std::collections::HashMap<i32, Vec<bool>>,
    /// Per bone: in the upper-body set an action always drives.
    upper_body: Vec<bool>,
    /// Per sequence: its first missile release event (ms).
    release_ms: Vec<Option<u32>>,
    /// Per sequence: its reported events (ms, identifier), in time order.
    action_events: Vec<Vec<(u32, [u8; 4])>>,
    footfall_tracks: Vec<std::sync::Arc<[u32]>>,
    /// Reported events action clips passed, not yet taken.
    fired_events: Vec<[u8; 4]>,
    /// Locomotion is standing still, so an action also drives the legs.
    legs_free: bool,
    /// The unit's current ground speed for its movement clip, yd/s.
    locomotion_speed: Option<f32>,
    /// Server period of an active, stationary work loop, not a velocity-based clip.
    work_period_ms: Option<std::num::NonZeroU32>,
    /// The next `update_locomotion` may enter or leave a stand state pose through its
    /// down or up clip.
    pose_transition: bool,
    /// Arms, spine and head swing against changes in the unit's velocity.
    momentum: momentum::MomentumSway,
}

impl AnimationState {
    pub fn new(model: &m2::Model) -> Result<Self, String> {
        if model.sequences.is_empty() || model.bones.len() != model.bone_tracks.len() {
            return Err("M2 animation requires sequences and a track for each bone".into());
        }
        let globals = model.global_sequences.len();
        let unknown_global = |global: i16| usize::try_from(global).is_ok_and(|g| g >= globals);
        if model
            .attachments
            .iter()
            .any(|attachment| unknown_global(attachment.activation.global_sequence))
        {
            return Err(format!(
                "M2 attachment track names a global sequence beyond the model's {globals}"
            ));
        }
        if model.bone_tracks.iter().any(|track| {
            unknown_global(track.translation.global_sequence)
                || unknown_global(track.rotation.global_sequence)
                || unknown_global(track.scale.global_sequence)
        }) {
            return Err(format!(
                "M2 bone track names a global sequence beyond the model's {globals}"
            ));
        }
        let local_pivots = model
            .bones
            .iter()
            .map(|bone| {
                let pivot = wow_vec3(bone.pivot);
                let parent = bone.parent_bone_id;
                if parent < 0 {
                    pivot
                } else {
                    pivot - wow_vec3(model.bones[parent as usize].pivot)
                }
            })
            .collect();
        let mut sequence_animated: Vec<bool> = (0..model.sequences.len())
            .map(|index| {
                model.bone_tracks.iter().any(|track| {
                    keyframed(&track.translation, index)
                        || keyframed(&track.rotation, index)
                        || keyframed(&track.scale, index)
                })
            })
            .collect();
        let mut sequences = model.sequences.clone();
        let parent = parent::ParentBank::new(model, &mut sequences, &mut sequence_animated)?;
        let affine_banks = parent
            .as_ref()
            .filter(|parent| parent.affine)
            .map(|_| AffineBanks::new(model));
        let mut release_ms = action::missile_release_times(model);
        release_ms.resize(sequences.len(), None);
        let mut action_events = action::reported_events(model);
        action_events.resize(sequences.len(), Vec::new());
        let material_tracks = MaterialTracks::of(model);
        let material_snapshot = MaterialSnapshot::new(&material_tracks);
        Ok(Self {
            material_tracks,
            material_snapshot,
            sequences,
            tracks: model.bone_tracks.clone(),
            plans: sequence_plan::SequencePlans::shared(&model.bone_tracks, model.sequences.len()),
            parent,
            affine_banks,
            pose_context: Default::default(),
            global_sequences: model.global_sequences.clone(),
            global_ms: 0.0,
            local_pivots,
            current: model
                .sequences
                .iter()
                .position(|sequence| sequence.id == 0)
                .unwrap_or(0),
            replacements: Default::default(),
            source_id: model
                .sequences
                .iter()
                .find(|sequence| sequence.id == ANIM_STAND)
                .unwrap_or(&model.sequences[0])
                .id,
            completion_id: None,
            time_ms: 0.0,
            looping: true,
            vary_loops: true,
            transition: None,
            random_state: 0,
            sequence_animated,
            action: None,
            mount_special_end: None,
            rider_kits: None,
            kit_bones: mount_special::bone_masks(model),
            upper_body: action::upper_body_bones(model),
            release_ms,
            action_events,
            footfall_tracks: footfall::tracks(model),
            fired_events: Vec::new(),
            legs_free: true,
            locomotion_speed: None,
            work_period_ms: None,
            pose_transition: false,
            momentum: momentum::MomentumSway::new(model),
        })
    }

    fn material_time(&self, global_ms: u32) -> MaterialTime {
        MaterialTime {
            sequence: self.current,
            time_ms: self.time_ms as u32,
            global_ms,
        }
    }

    fn sample_material(&self, binding: &BatchBinding, global_ms: u32) -> MaterialSample {
        let transition = self
            .transition
            .as_ref()
            .map(|transition| MaterialTransition {
                source: match &transition.outgoing {
                    Outgoing::Sequence { index, time_ms } => {
                        MaterialSource::Sequence(MaterialTime {
                            sequence: *index,
                            time_ms: *time_ms as u32,
                            global_ms,
                        })
                    }
                    Outgoing::Snapshot(_) => MaterialSource::Snapshot(&self.material_snapshot),
                },
                weight: transition.weight(),
            });
        m2_material::sample_material_transition(
            &self.material_tracks,
            binding,
            self.material_time(global_ms),
            transition,
        )
    }

    /// Current selected clip and clock, not the outgoing crossfade clip.
    fn footstep_phase(&self) -> (usize, u16, f32, f32) {
        let sequence = &self.sequences[self.current];
        (
            self.current,
            sequence.id,
            sequence.duration as f32,
            self.time_ms as f32,
        )
    }

    /// Whether the sampled pose can change as time advances: a crossfade, or a
    /// current sequence with keyframed motion. Static props hold one pose.
    pub fn pose_varies(&self) -> bool {
        self.transition.is_some()
            || self.action.is_some()
            || self.rider_kits.is_some()
            || self.momentum.active()
            || self.sequence_animated[self.current]
            || (self
                .parent
                .as_ref()
                .is_some_and(|parent| parent.contains(self.current))
                && self
                    .affine_banks
                    .as_ref()
                    .is_some_and(AffineBanks::parent_follows_camera))
    }

    /// The unit's horizontal velocity changed by `change` (yd/s, skeleton space) since
    /// the last frame; the momentum sway swings against it.
    pub fn add_velocity_change(&mut self, change: Vector3) {
        self.momentum.kick(change);
    }

    /// Timeline and time a track samples: a global-sequence track reads timeline 0
    /// at the global clock (`m2::global_track_time`), others the given sequence at its time.
    fn track_time<T>(
        &self,
        track: &m2_anim::AnimTrack<T>,
        index: usize,
        time_ms: f64,
    ) -> (usize, u32) {
        m2::global_track_time(track, &self.global_sequences, self.global_ms)
            .unwrap_or((index, time_ms as u32))
    }

    fn sample_sequence(&self, index: usize, time_ms: f64) -> Vec<BonePose> {
        if let Some(parent) = &self.parent
            && parent.contains(index)
        {
            return parent.sample(index, time_ms, self.global_ms);
        }
        let Some(plans) = self.plans.sequence(index) else {
            return self.sample_unplanned(index, time_ms);
        };
        self.tracks
            .iter()
            .zip(&self.local_pivots)
            .zip(plans)
            .map(|((track, &pivot), plan)| BonePose {
                position: pivot
                    + constant_or(plan.translation, || {
                        self.sample_translation(track, index, time_ms)
                    }),
                rotation: match &plan.rotation {
                    sequence_plan::RotationPlan::Constant(rotation) => *rotation,
                    sequence_plan::RotationPlan::Keyed(keys) => keys.sample(time_ms as u32),
                    sequence_plan::RotationPlan::Sampled => {
                        self.sample_rotation(track, index, time_ms)
                    }
                },
                scale: constant_or(plan.scale, || self.sample_scale(track, index, time_ms)),
            })
            .collect()
    }

    /// A sequence without a plan (one the model does not own) samples every track.
    fn sample_unplanned(&self, index: usize, time_ms: f64) -> Vec<BonePose> {
        self.tracks
            .iter()
            .zip(&self.local_pivots)
            .map(|(track, &pivot)| BonePose {
                position: pivot + self.sample_translation(track, index, time_ms),
                rotation: self.sample_rotation(track, index, time_ms),
                scale: self.sample_scale(track, index, time_ms),
            })
            .collect()
    }

    fn sample_translation(
        &self,
        track: &m2::BoneAnimTracks,
        index: usize,
        time_ms: f64,
    ) -> Vector3 {
        let (timeline, time) = self.track_time(&track.translation, index, time_ms);
        m2_anim::evaluate_vec3_track(&track.translation, timeline, time)
            .map(wow_vec3)
            .unwrap_or(Vector3::ZERO)
    }

    fn sample_rotation(
        &self,
        track: &m2::BoneAnimTracks,
        index: usize,
        time_ms: f64,
    ) -> Quaternion {
        let (timeline, time) = self.track_time(&track.rotation, index, time_ms);
        m2_anim::evaluate_rotation_track(&track.rotation, timeline, time)
            .map(|q| Quaternion::new(q[0], q[1], q[2], q[3]).normalized())
            .unwrap_or(Quaternion::IDENTITY)
    }

    fn sample_scale(&self, track: &m2::BoneAnimTracks, index: usize, time_ms: f64) -> Vector3 {
        let (timeline, time) = self.track_time(&track.scale, index, time_ms);
        m2_anim::evaluate_vec3_track(&track.scale, timeline, time)
            .map(|s| Vector3::new(s[0], s[2], s[1]))
            .unwrap_or(Vector3::ONE)
    }

    fn sampled_frame(&self) -> PoseFrame {
        self.with_momentum(self.apply_mount_kits(self.apply_action(self.sampled_base_frame())))
    }

    #[cfg(test)]
    fn sampled_poses(&self) -> Vec<BonePose> {
        let PoseFrame::Child(poses) = self.sampled_frame() else {
            panic!("Sampled frame does not use the child's local TRS");
        };
        poses
    }

    fn sampled_base_frame(&self) -> PoseFrame {
        let current = self.sample_frame(self.current, self.time_ms);
        let Some(transition) = &self.transition else {
            return current;
        };
        let outgoing = match &transition.outgoing {
            Outgoing::Sequence { index, time_ms } => self.sample_frame(*index, *time_ms),
            Outgoing::Snapshot(poses) => poses.clone(),
        };
        self.blend_frames(outgoing, current, transition.weight())
    }

    /// Local Godot bone poses, including rest-relative pivot translations.
    #[cfg(test)]
    pub fn poses(&self) -> Vec<Transform3D> {
        self.sampled_poses()
            .into_iter()
            .map(BonePose::transform)
            .collect()
    }

    pub fn select(&mut self, index: usize, looping: bool) -> Result<(), String> {
        if self.sequences.get(index).is_none() {
            return Err(format!("M2 sequence index {index} is out of range"));
        }
        self.completion_id = None;
        if self.current == index {
            self.looping = looping;
            return Ok(());
        }
        self.start_transition(index, looping);
        self.source_id = self.sequences[index].id;
        Ok(())
    }

    /// Missing destination keeps source, without following destination's fallback chain.
    fn replacement_id(&self, source: u16) -> u16 {
        self.replacements
            .get(&source)
            .copied()
            .filter(|&destination| self.has_base_sequence(destination))
            .unwrap_or(source)
    }

    pub fn set_replacements(
        &mut self,
        map: std::collections::HashMap<u16, u16>,
    ) -> Result<(), String> {
        if self.replacements == map {
            return Ok(());
        }
        self.replacements = map;
        self.select_animation_id(self.source_id, self.looping)?;
        if let Some(action) = &self.action {
            let (source, looping, priority) = (action.source_id, action.looping, action.priority);
            let held = action.followup_loop.map(|(held, _)| held);
            if !action.releasing && self.sequences[action.index].id != self.replacement_id(source) {
                if let Some(held) = held {
                    self.play_action_then_loop(source, held, priority)?;
                } else {
                    self.play_action(source, looping, priority)?;
                }
            } else if let Some(held) = held {
                let index = self.action_sequence(held)?;
                self.action.as_mut().expect("playing intro").followup_loop = Some((held, index));
            }
        }
        Ok(())
    }

    pub fn select_animation_id(&mut self, id: u16, looping: bool) -> Result<bool, String> {
        let source = id;
        let id = self.replacement_id(source);
        let index = self
            .sequences
            .iter()
            .position(|sequence| sequence.id == id && sequence.variation_id == 0)
            .ok_or_else(|| format!("M2 animation ID {id} has no base variation"))?;
        self.completion_id = None;
        self.source_id = source;
        if self.sequences[self.current].id == id && self.looping == looping {
            return Ok(false);
        }
        self.start_transition(index, looping);
        Ok(true)
    }

    fn select_game_object_animation(
        &mut self,
        requested: u16,
        looping: bool,
        fallbacks: &std::collections::HashMap<u16, u16>,
    ) -> Result<(), String> {
        let available = self
            .sequences
            .iter()
            .filter(|sequence| sequence.variation_id == 0)
            .map(|sequence| sequence.id)
            .collect();
        let resolve = |id| {
            game_engine_core::adventure_guide::resolve_plain_animation_clip(
                id, &available, fallbacks,
            )
        };
        let resolved = resolve(requested)?;
        let successor = match (requested, looping) {
            (ANIM_OPEN, false) => Some(resolve(ANIM_OPENED)?),
            (ANIM_CLOSE, false) => Some(resolve(ANIM_STAND)?),
            _ => None,
        };
        self.select_animation_id(resolved, looping)?;
        self.source_id = requested;
        self.completion_id = successor;
        Ok(())
    }

    fn select_authored_spawn(&mut self) -> Result<bool, String> {
        let clip = [ANIM_SPAWN, ANIM_BIRTH]
            .into_iter()
            .find(|&id| self.has_base_sequence(id));
        let Some(clip) = clip else {
            return Ok(false);
        };
        self.select_animation_id(clip, false)?;
        self.completion_id = self.has_base_sequence(ANIM_STAND).then_some(ANIM_STAND);
        Ok(true)
    }

    fn repeat_base_animation(&mut self, id: u16) -> Result<(), String> {
        let index = self
            .sequences
            .iter()
            .position(|sequence| sequence.id == id && sequence.variation_id == 0)
            .ok_or_else(|| format!("M2 animation ID {id} has no base variation"))?;
        self.select(index, true)?;
        self.vary_loops = false;
        Ok(())
    }

    fn has_base_sequence(&self, id: u16) -> bool {
        self.sequences
            .iter()
            .any(|sequence| sequence.id == id && sequence.variation_id == 0)
    }

    /// JumpStart → Jump → landing; Fall returns directly to movement on touchdown.
    /// Swimming preempts every air/landing clip immediately. Stand state poses use their
    /// down/up clips; moving cuts those short. Call after advancing animation time.
    pub fn update_locomotion(
        &mut self,
        movement_id: u16,
        jumping: bool,
        running_forward: bool,
    ) -> Result<bool, String> {
        if let Some(end) = self.mount_special_end {
            if self.global_ms < end && movement_id == ANIM_STAND && !jumping {
                return Ok(false);
            }
            self.mount_special_end = None;
        }
        let swimming = (ANIM_SWIM_IDLE..=ANIM_SWIM_BACKWARDS).contains(&movement_id);
        self.set_locomotion_stationary(movement_id, jumping && !swimming);
        let armed = std::mem::take(&mut self.pose_transition);
        if swimming {
            return self.select_animation_id(movement_id, true);
        }
        let current_id = self.source_id;
        let finished = self.time_ms >= f64::from(self.sequences[self.current].duration);
        if !jumping
            && let Some(selected) = self.update_pose(current_id, movement_id, finished, armed)
        {
            return selected;
        }
        match current_id {
            ANIM_JUMP_START | ANIM_JUMP if !jumping => {
                let landing_id = if running_forward
                    && self.sequences.iter().any(|sequence| {
                        sequence.id == ANIM_JUMP_LAND_RUN && sequence.variation_id == 0
                    }) {
                    ANIM_JUMP_LAND_RUN
                } else {
                    ANIM_JUMP_END
                };
                self.select_animation_id(landing_id, false)
            }
            ANIM_JUMP_START if finished => self.select_animation_id(ANIM_JUMP, true),
            ANIM_JUMP_START | ANIM_JUMP => Ok(false),
            ANIM_JUMP_END | ANIM_JUMP_LAND_RUN if finished => {
                self.select_animation_id(movement_id, true)
            }
            ANIM_JUMP_END | ANIM_JUMP_LAND_RUN => Ok(false),
            _ if jumping => self.select_animation_id(ANIM_JUMP_START, false),
            // A corpse pose whose Dead clip falls back to Death lies at Death's end.
            _ => self.select_animation_id(movement_id, movement_id != ANIM_DEATH),
        }
    }

    /// The pose transition `update_locomotion` selects, if any: a down clip held until
    /// its pose loop, an up clip held while the unit stands still, and, when `armed` by
    /// a stand state change, the up clip on leaving a pose for Stand or the down clip on
    /// entering a pose.
    fn update_pose(
        &mut self,
        current_id: u16,
        movement_id: u16,
        finished: bool,
        armed: bool,
    ) -> Option<Result<bool, String>> {
        if let Some(clips) = pose_clips(|clips| clips.down == current_id)
            && movement_id == clips.pose
        {
            return Some(if finished {
                self.select_animation_id(clips.pose, true)
            } else {
                Ok(false)
            });
        }
        if pose_clips(|clips| clips.up == current_id).is_some()
            && movement_id == ANIM_STAND
            && !finished
        {
            return Some(Ok(false));
        }
        if !armed {
            return None;
        }
        if let Some(clips) = pose_clips(|clips| clips.pose == current_id)
            && movement_id == ANIM_STAND
            && self.has_base_sequence(clips.up)
        {
            return Some(self.select_animation_id(clips.up, false));
        }
        if let Some(clips) = pose_clips(|clips| clips.pose == movement_id)
            && current_id != clips.pose
            && self.has_base_sequence(clips.down)
        {
            return Some(self.select_animation_id(clips.down, false));
        }
        None
    }

    fn hold_corpse_pose(&mut self) -> Result<u16, String> {
        // TC SharedDefines.h: ANIM_DEAD is the pose after ANIM_DEATH. Some HD
        // character models only have Death; they hold its final bone sample.
        if self.has_base_sequence(ANIM_DEAD) {
            self.select_animation_id(ANIM_DEAD, false)?;
            return Ok(ANIM_DEAD);
        }
        self.select_animation_id(ANIM_DEATH, false)?;
        let duration = self.sequences[self.current].duration;
        self.advance(f64::from(duration))?;
        Ok(ANIM_DEATH)
    }

    fn play_death(&mut self) {
        self.action = None;
        self.mount_special_end = None;
        self.rider_kits = None;
        let death = self.replacement_id(ANIM_DEATH);
        if let Some(index) = self
            .sequences
            .iter()
            .position(|sequence| sequence.id == death && sequence.variation_id == 0)
        {
            self.start_transition(index, false);
            self.source_id = ANIM_DEATH;
        }
    }

    fn capture_material_transition(&mut self) {
        let Some(transition) = &self.transition else {
            return;
        };
        let global_ms = self.global_ms as u32;
        let time = self.material_time(global_ms);
        let outgoing = match &transition.outgoing {
            Outgoing::Sequence { index, time_ms } => Some(MaterialTime {
                sequence: *index,
                time_ms: *time_ms as u32,
                global_ms,
            }),
            Outgoing::Snapshot(_) => None,
        };
        self.material_snapshot
            .capture(&self.material_tracks, time, outgoing, transition.weight());
    }

    fn start_transition(&mut self, index: usize, looping: bool) {
        self.capture_material_transition();
        let outgoing = if self.transition.is_some() {
            Outgoing::Snapshot(self.sampled_base_frame())
        } else {
            Outgoing::Sequence {
                index: self.current,
                time_ms: self.time_ms,
            }
        };
        self.transition = Some(Transition {
            outgoing,
            elapsed_ms: 0.0,
            duration_ms: (self.sequences[index].blend_time as f32).max(MIN_MOVEMENT_BLEND_MS),
        });
        self.current = index;
        self.time_ms = 0.0;
        self.looping = looping;
    }

    /// The speed the unit moves at, which scales its movement clip's playback
    /// (`locomotion_playback_rate`); `None` plays clips at their authored rate.
    pub fn set_locomotion_speed(&mut self, speed: Option<f32>) {
        self.locomotion_speed = speed;
    }

    /// The work cadence takes precedence over the ordinary movement-speed mapping.
    pub fn playback_rate(&self) -> f32 {
        if let Some(period) = self.work_period_ms {
            return self.sequences[self.current].duration as f32 / period.get() as f32;
        }
        locomotion_playback_rate(
            self.sequences[self.current].movespeed,
            self.locomotion_speed,
        )
    }

    /// Sample an explicitly forced sky phase without ordinary clip advancement.
    pub(crate) fn seek_fixed_time_ms(&mut self, time_ms: f64) -> Result<(), String> {
        if !time_ms.is_finite() || time_ms < 0.0 {
            return Err("Fixed sky animation time must be finite and nonnegative".into());
        }
        self.time_ms = time_ms;
        self.transition = None;
        Ok(())
    }

    pub fn advance(&mut self, delta_ms: f64) -> Result<(), String> {
        let mut state = self.random_state;
        let result = self.advance_with_roll(delta_ms, |upper| sample_roll(&mut state, upper));
        self.random_state = state;
        result?;
        // Global sequences run at real time, not the clip's playback rate
        // (WebWowViewerCpp animationManager.cpp updateSequencing `deltaTimeForGS`).
        self.global_ms += delta_ms;
        if self
            .rider_kits
            .as_ref()
            .is_some_and(|kits| self.global_ms >= kits.end_ms + 150.0)
        {
            self.rider_kits = None;
        }
        self.tick_action(delta_ms);
        self.momentum.advance(delta_ms);
        Ok(())
    }

    fn finish_non_looping(&mut self, remaining_ms: f64) {
        let (next_id, looping) = match self.source_id {
            ANIM_DEATH => (ANIM_DEAD, false),
            ANIM_OPEN if self.completion_id.is_some() => (ANIM_OPENED, true),
            ANIM_CLOSE if self.completion_id.is_some() => (ANIM_STAND, true),
            ANIM_SPAWN | ANIM_BIRTH if self.completion_id.is_some() => (ANIM_STAND, true),
            _ => return,
        };
        let completion_id = self.completion_id.take().unwrap_or(next_id);
        let resolved_id = self.replacement_id(completion_id);
        let Some(next) = self
            .sequences
            .iter()
            .position(|clip| clip.id == resolved_id && clip.variation_id == 0)
        else {
            return;
        };
        self.start_transition(next, looping);
        self.source_id = next_id;
        let duration = f64::from(self.sequences[next].duration);
        self.time_ms = if looping && duration > 0.0 {
            remaining_ms % duration
        } else {
            remaining_ms.min(duration)
        };
        self.tick_transition(remaining_ms);
    }

    fn advance_with_roll(
        &mut self,
        delta_ms: f64,
        mut roll: impl FnMut(u32) -> u32,
    ) -> Result<(), String> {
        let rate = f64::from(self.playback_rate());
        let delta_ms = delta_ms * rate;
        if !delta_ms.is_finite() || delta_ms < 0.0 || delta_ms > f32::MAX as f64 {
            return Err(format!("Invalid M2 elapsed animation time {delta_ms}"));
        }
        let duration = f64::from(self.sequences[self.current].duration);
        let elapsed = self.time_ms + delta_ms;
        if !elapsed.is_finite() {
            return Err("M2 animation time overflow".into());
        }
        if !self.looping || duration == 0.0 || elapsed < duration {
            self.time_ms = if duration > 0.0 {
                elapsed.min(duration)
            } else {
                0.0
            };
            self.tick_transition(delta_ms / rate);
            if !self.looping && elapsed >= duration {
                self.finish_non_looping(elapsed - duration);
            }
            return Ok(());
        }
        if !self.vary_loops || self.work_period_ms.is_some() {
            self.time_ms = elapsed % duration;
            self.tick_transition(delta_ms / rate);
            return Ok(());
        }
        let family = m2::VariationFamily::read(&self.sequences, self.current)?;
        if family.is_single() {
            self.time_ms = elapsed % duration;
            self.tick_transition(delta_ms / rate);
            return Ok(());
        }
        family.validate_elapsed(elapsed)?;
        let mut remaining = delta_ms;
        loop {
            let duration = f64::from(self.sequences[self.current].duration);
            let until_boundary = (duration - self.time_ms).max(0.0);
            if remaining < until_boundary {
                self.time_ms += remaining;
                self.tick_transition(remaining / rate);
                return Ok(());
            }
            remaining -= until_boundary;
            self.time_ms = duration;
            self.tick_transition(until_boundary / rate);
            let next = family.choose(&mut roll)?;
            if next != self.current {
                self.select(next, true)?;
            }
            self.time_ms = 0.0;
            if remaining == 0.0 {
                return Ok(());
            }
        }
    }

    fn tick_transition(&mut self, delta_ms: f64) {
        let Some(transition) = &mut self.transition else {
            return;
        };
        transition.elapsed_ms += delta_ms as f32;
        if let Outgoing::Sequence { index, time_ms } = &mut transition.outgoing {
            let source_duration = f64::from(self.sequences[*index].duration);
            let source_rate =
                locomotion_playback_rate(self.sequences[*index].movespeed, self.locomotion_speed);
            *time_ms = (*time_ms + delta_ms * f64::from(source_rate)).min(source_duration);
        }
        if transition.elapsed_ms >= transition.duration_ms {
            self.transition = None;
        }
    }
}

/// Godot node bound to one model's native Skeleton3D, with explicit deterministic ticking.
#[derive(GodotClass)]
#[class(base = Node)]
pub struct WowAnimationPlayer {
    base: Base<Node>,
    animation: Option<AnimationState>,
    skeleton: Option<Gd<Skeleton3D>>,
    paused: bool,
    /// Whether advancing may sample the pose (NPC animation LOD).
    sampling: bool,
    /// Whether playback skipped a pose change while sampling was disabled.
    stale: bool,
    /// Whether the most recent advance called `write_poses` successfully.
    pose_written_this_frame: bool,
    /// Some bone track changes over time, or a billboard follows the camera; a static
    /// model keeps its first pose and never processes.
    animates: bool,
    billboards: Option<billboard::Billboards>,
    attachments: Option<attachment::AttachmentGates>,
    /// The sequence whose bounds the sibling skinned batches cull by.
    bounds_sequence: Option<usize>,
    /// The skeleton's motion, fed to the momentum sway each processed frame.
    velocity: momentum::VelocityTracker,
    /// The two foot chains found from attachment points 47/48, for client-side foot IK.
    leg_rig: Option<game_engine_core::foot_ik::LegRig>,
    /// The M2 Head key bone, for pose diagnostics and body measurements.
    head_bone: Option<usize>,
    /// Attachment participation and the participation epoch it was read at.
    participation: std::cell::Cell<Option<(u64, bool)>>,
    /// The pose last written to each bone; an unchanged component is not written again.
    written: Vec<BonePose>,
    /// Exact global overrides while a differently authored animation bank is active.
    written_affine: Option<Vec<glam::Affine3A>>,
    /// Poses written to the skeleton so far; a reader holding bone poses re-reads them
    /// when it changes.
    pose_writes: u64,
}

#[godot_api]
impl INode for WowAnimationPlayer {
    fn init(base: Base<Node>) -> Self {
        Self {
            base,
            animation: None,
            skeleton: None,
            paused: false,
            sampling: true,
            stale: false,
            pose_written_this_frame: false,
            animates: true,
            billboards: None,
            attachments: None,
            bounds_sequence: None,
            velocity: Default::default(),
            leg_rig: None,
            head_bone: None,
            participation: std::cell::Cell::new(None),
            written: Vec::new(),
            written_affine: None,
            pose_writes: 0,
        }
    }

    fn ready(&mut self) {
        // A parent's attachment keys must be current before a deeper child's tick.
        let depth = self.base().get_path().get_name_count() as i32;
        self.base_mut().set_process_priority(i32::MIN + depth);
        if !self.animates {
            self.base_mut().set_process(false);
        }
    }

    fn process(&mut self, delta: f64) {
        let _timing = crate::profile::node_span("WowAnimationPlayer.process");
        // A pose that is not sampled cannot show the sway, and the frozen interval must
        // not count as motion when sampling resumes: the tracker restarts instead.
        if self.sampling {
            self.feed_velocity_change(delta);
        } else {
            self.velocity.reset();
        }
        self.advance_time_ms(delta * 1000.0);
    }
}

/// Attachment lookup ids of the two feet in every local playable character M2.
pub(crate) fn detect_leg_rig(model: &m2::Model) -> Option<game_engine_core::foot_ik::LegRig> {
    let foot = |attachment: u32| -> Option<u16> {
        let index = *model.attachment_lookup.get(attachment as usize)?;
        if index < 0 {
            return None;
        }
        model
            .attachments
            .get(index as usize)
            .map(|attachment| attachment.bone)
    };
    let parents: Vec<i16> = model.bones.iter().map(|bone| bone.parent_bone_id).collect();
    let pivots: Vec<[f32; 3]> = model
        .bones
        .iter()
        .map(|bone| {
            let pivot = wow_vec3(bone.pivot);
            [pivot.x, pivot.y, pivot.z]
        })
        .collect();
    let mut rig = game_engine_core::foot_ik::detect_legs(
        &parents,
        &pivots,
        [
            foot(game_engine_core::foot_ik::FOOT_ATTACHMENTS[0]),
            foot(game_engine_core::foot_ik::FOOT_ATTACHMENTS[1]),
        ],
    )?;
    let weighted_bones = skin_weighted_bones(model);
    attach_skin_weighted_sole_data(model, &parents, &weighted_bones, &mut rig)?;
    Some(rig)
}

fn attach_skin_weighted_sole_data(
    model: &m2::Model,
    parents: &[i16],
    weighted_bones: &[bool],
    rig: &mut game_engine_core::foot_ik::LegRig,
) -> Option<()> {
    for leg in &mut rig.legs {
        let sole_bone = nearest_weighted_foot_bone(parents, weighted_bones, leg.end, leg.lower)?;
        let sole_height = sole_height_from_model(model, parents, sole_bone, leg.end)?;
        leg.sole_bone = Some(sole_bone);
        leg.sole_height = Some(sole_height);
    }
    Some(())
}

fn skin_weighted_bones(model: &m2::Model) -> Vec<bool> {
    let mut weighted = vec![false; model.bones.len()];
    for vertex in &model.vertices {
        for (&bone, &weight) in vertex.bone_indices.iter().zip(&vertex.bone_weights) {
            if weight > 0 {
                weighted[usize::from(bone)] = true;
            }
        }
    }
    weighted
}

fn nearest_weighted_foot_bone(
    parents: &[i16],
    weighted_bones: &[bool],
    end: usize,
    lower: usize,
) -> Option<usize> {
    let mut bone = end;
    while bone != lower {
        if weighted_bones.get(bone).copied().unwrap_or(false) {
            return Some(bone);
        }
        let parent = *parents.get(bone)?;
        if parent < 0 {
            return None;
        }
        bone = parent as usize;
    }
    None
}

const MIN_SOLE_SKIN_WEIGHT: f32 = 0.25;
const MAX_SOLE_LOCAL_X: f32 = 0.75;
const MAX_SOLE_LOCAL_Y: f32 = 0.5;
const MAX_SOLE_LOCAL_Z: f32 = 0.65;
const MAX_SOLE_END_DISTANCE_SQUARED: f32 = 0.85 * 0.85;

fn sole_height_from_model(
    model: &m2::Model,
    parents: &[i16],
    sole_bone: usize,
    end_bone: usize,
) -> Option<f32> {
    let sole_pivot = wow_vec3(model.bones.get(sole_bone)?.pivot);
    let end_pivot = wow_vec3(model.bones.get(end_bone)?.pivot);
    let minimum_y = model
        .vertices
        .iter()
        .filter_map(|vertex| {
            let skin_weight = skin_weight_in_subtree(vertex, parents, sole_bone);
            if skin_weight < MIN_SOLE_SKIN_WEIGHT {
                return None;
            }
            let point = wow_vec3(vertex.position);
            let local = point - sole_pivot;
            let xz_distance_squared =
                (point.x - end_pivot.x).powi(2) + (point.z - end_pivot.z).powi(2);
            let inside_sole_bounds = local.x.abs() <= MAX_SOLE_LOCAL_X
                && local.y.abs() <= MAX_SOLE_LOCAL_Y
                && local.z.abs() <= MAX_SOLE_LOCAL_Z;
            let near_foot_attachment = xz_distance_squared <= MAX_SOLE_END_DISTANCE_SQUARED;
            (inside_sole_bounds && near_foot_attachment).then_some(point.y)
        })
        .min_by(f32::total_cmp)?;
    Some(end_pivot.y - minimum_y)
}

fn skin_weight_in_subtree(vertex: &m2::Vertex, parents: &[i16], root: usize) -> f32 {
    let mut total = 0.0;
    for (&bone, &weight) in vertex.bone_indices.iter().zip(&vertex.bone_weights) {
        if weight == 0 {
            continue;
        }
        if bone_is_descendant(parents, usize::from(bone), root) {
            total += f32::from(weight) / 255.0;
        }
    }
    total
}

fn bone_is_descendant(parents: &[i16], mut bone: usize, ancestor: usize) -> bool {
    loop {
        if bone == ancestor {
            return true;
        }
        let Some(parent) = parents.get(bone).copied().filter(|parent| *parent >= 0) else {
            return false;
        };
        bone = parent as usize;
    }
}

pub(crate) fn apply_rest_bone_set(
    model: &m2::Model,
    set: game_engine_core::asset::m2_bone_set::BoneSet,
    skeleton: &mut Gd<Skeleton3D>,
) {
    billboard::Billboards::from_model(model, Some(std::sync::Arc::new(set))).apply_rest(skeleton);
}

impl WowAnimationPlayer {
    pub(crate) fn install_bone_set(
        &mut self,
        model: &m2::Model,
        set: game_engine_core::asset::m2_bone_set::BoneSet,
    ) {
        let set = std::sync::Arc::new(set);
        self.billboards = Some(billboard::Billboards::from_model(model, Some(set.clone())));
        if let Some(banks) = self
            .animation
            .as_mut()
            .and_then(|animation| animation.affine_banks.as_mut())
        {
            banks.set_bone_set(set);
        }
        self.write_poses();
    }

    pub fn from_model(model: &m2::Model, skeleton: Gd<Skeleton3D>) -> Result<Gd<Self>, String> {
        let animation = AnimationState::new(model)?;
        let billboards = billboard::Billboards::new(model);
        let parent_follows_camera = animation
            .affine_banks
            .as_ref()
            .is_some_and(AffineBanks::parent_follows_camera);
        let attachments = attachment::AttachmentGates::new(model, &skeleton)?;
        if skeleton.get_bone_count() as usize != model.bones.len() {
            return Err(format!(
                "M2 animation has {} bones but Skeleton3D has {}",
                model.bones.len(),
                skeleton.get_bone_count()
            ));
        }
        let mut player = Gd::<Self>::from_init_fn(|base| Self {
            base,
            animation: Some(animation),
            skeleton: Some(skeleton),
            paused: false,
            sampling: true,
            stale: false,
            animates: !m2::bones_are_static(model)
                || billboards.is_some()
                || parent_follows_camera
                || attachments.is_some(),
            billboards,
            attachments,
            bounds_sequence: None,
            velocity: Default::default(),
            leg_rig: detect_leg_rig(model),
            head_bone: momentum::key_bone(model, momentum::HEAD),
            participation: std::cell::Cell::new(None),
            written: Vec::new(),
            written_affine: None,
            pose_writes: 0,
            pose_written_this_frame: false,
        });
        player.set_name("WowAnimationPlayer");
        player.bind_mut().write_poses();
        Ok(player)
    }

    /// Whether playback is paused or animation sampling is disabled. An unchanged sampled
    /// pose is not stale by this definition; check `pose_written_this_frame` for that case.
    pub(crate) fn pose_stale(&self) -> bool {
        self.paused || !self.sampling
    }

    /// Restore every sampled transform, including the sole and end changed by foot IK.
    pub(crate) fn restore_sampled_pose(&mut self) {
        if self.callbacks_eligible() {
            self.written.clear();
        }
        self.write_poses();
    }

    /// Reapply the last pose's exact affine overrides after a skeleton rebuild.
    pub(crate) fn reapply_bone_overrides(&mut self) {
        if let Some(skeleton) = &mut self.skeleton {
            if let Some(palette) = &self.written_affine {
                billboard::override_palette(skeleton, palette);
            } else if let Some(billboards) = &self.billboards {
                billboards.apply(&self.written, skeleton);
            }
        }
    }

    /// The displayed skeleton, for client-side pose passes such as foot IK.
    pub(crate) fn skeleton(&self) -> Option<Gd<Skeleton3D>> {
        self.skeleton.clone()
    }

    /// The leg chains foot IK can solve, when the model defines both feet.
    pub(crate) fn leg_rig(&self) -> Option<game_engine_core::foot_ik::LegRig> {
        // The IK pass writes child-local TRS, not the independent full palette.
        self.written_affine
            .is_none()
            .then_some(self.leg_rig)
            .flatten()
    }

    pub(crate) fn head_bone(&self) -> Option<usize> {
        self.head_bone
    }

    /// Kick the momentum sway with the skeleton's horizontal velocity change since the
    /// last processed frame: one path for the local player, remote players and NPCs.
    fn feed_velocity_change(&mut self, delta: f64) {
        let (Some(animation), Some(skeleton)) = (&mut self.animation, &self.skeleton) else {
            return;
        };
        if self.paused || delta <= 0.0 {
            self.velocity.reset();
            return;
        }
        if let Some(change) = self
            .velocity
            .change(skeleton.get_global_transform(), delta as f32)
        {
            animation.add_velocity_change(change);
        }
    }

    pub fn animates(&self) -> bool {
        self.animates
    }

    fn validated_bone_count(&self, label: &str) -> Result<usize, String> {
        let bones = self
            .skeleton
            .as_ref()
            .ok_or_else(|| format!("{label} M2 animation has no bound Skeleton3D"))?
            .get_bone_count() as usize;
        let tracks = self
            .animation
            .as_ref()
            .ok_or_else(|| format!("{label} M2 animation has no bound model"))?
            .tracks
            .len();
        if bones != tracks {
            return Err(format!(
                "{label} M2 animation bone mismatch: Skeleton3D has {bones}, model has {tracks} tracks"
            ));
        }
        Ok(bones)
    }

    pub(crate) fn transfer_playback_from(&mut self, previous: &mut Self) -> Result<(), String> {
        let previous_bones = previous.validated_bone_count("Previous")?;
        let new_bones = self.validated_bone_count("New")?;
        if previous_bones != new_bones {
            return Err(format!(
                "M2 playback transfer bone mismatch: previous has {previous_bones}, new has {new_bones}"
            ));
        }
        self.animation = previous.animation.take();
        self.paused = previous.paused;
        self.velocity = std::mem::take(&mut previous.velocity);
        self.write_poses();
        Ok(())
    }

    pub(crate) fn update_locomotion(
        &mut self,
        movement_id: u16,
        jumping: bool,
        running_forward: bool,
    ) -> Result<(), String> {
        self.update_paced_locomotion(movement_id, jumping, running_forward, None)
    }

    pub(crate) fn update_paced_locomotion(
        &mut self,
        movement_id: u16,
        jumping: bool,
        running_forward: bool,
        period_ms: Option<u32>,
    ) -> Result<(), String> {
        let state = self
            .animation
            .as_mut()
            .ok_or("M2 animation has no bound model")?;
        let changed = state.update_locomotion(movement_id, jumping, running_forward)?;
        let work_selected = state.source_id == movement_id && !jumping;
        state.work_period_ms = period_ms
            .filter(|_| work_selected)
            .and_then(std::num::NonZeroU32::new);
        if changed {
            self.write_poses();
        }
        Ok(())
    }

    /// The next `update_locomotion` plays the down or up clip into or out of a stand
    /// state pose: the unit's stand state just changed (a unit first seen in a pose
    /// holds it without one).
    pub(crate) fn arm_pose_transition(&mut self) {
        if let Some(animation) = self.animation.as_mut() {
            animation.pose_transition = true;
        }
    }

    pub(crate) fn set_replacements(
        &mut self,
        map: std::collections::HashMap<u16, u16>,
    ) -> Result<(), String> {
        let animation = self
            .animation
            .as_mut()
            .ok_or_else(|| "M2 animation has no bound model".to_string())?;
        if animation.replacements == map {
            return Ok(());
        }
        animation.set_replacements(map)?;
        self.write_poses();
        Ok(())
    }

    pub(crate) fn playback_rate(&self) -> Option<f32> {
        self.animation.as_ref().map(AnimationState::playback_rate)
    }

    pub(crate) fn set_locomotion_speed(&mut self, speed: Option<f32>) {
        if let Some(animation) = self.animation.as_mut() {
            animation.set_locomotion_speed(speed);
        }
    }

    /// Play combat/spell clip `id` (or its `AnimationData` fallback) over locomotion,
    /// once or held while `looping`. `Ok(None)`: the model has no such clip.
    pub(crate) fn play_action(
        &mut self,
        id: u16,
        looping: bool,
        priority: ActionPriority,
        fallbacks: &std::collections::HashMap<u16, u16>,
        intro: Option<u16>,
    ) -> Result<Option<u16>, String> {
        let animation = self
            .animation
            .as_mut()
            .ok_or_else(|| "M2 animation has no bound model".to_string())?;
        let Some(clip) = animation.resolve_clip(id, fallbacks) else {
            return Ok(None);
        };
        let played = if let Some(intro) = intro {
            let Some(intro) = animation.resolve_clip(intro, fallbacks) else {
                return Ok(None);
            };
            animation.play_action_then_loop(intro, clip, priority)?
        } else {
            animation.play_action(clip, looping, priority)?
        };
        if !played {
            return Ok(None);
        }
        self.write_poses();
        Ok(Some(clip))
    }

    /// Play the authored emote once over locomotion, without an AnimationData fallback.
    pub(crate) fn play_exact_unit_emote(&mut self, id: u16) -> Result<(), String> {
        let animation = self
            .animation
            .as_mut()
            .ok_or_else(|| "M2 animation has no bound model".to_string())?;
        animation.play_exact_unit_emote(id)?;
        self.write_poses();
        Ok(())
    }

    /// The playing sequence index and its time (ms), for keyframed particle emission.
    pub(crate) fn playback(&self) -> Option<(usize, u32)> {
        let animation = self.animation.as_ref()?;
        Some((animation.current, animation.time_ms as u32))
    }

    /// The authored local rotations retained before the later foot-IK pose pass.
    pub(crate) fn pose_diagnostic_sample(&self) -> Option<PoseDiagnosticSample> {
        let animation = self.animation.as_ref()?;
        if self.written_affine.is_some() {
            return None;
        }
        let sequence_index = animation.current;
        let sequence_id = animation.sequences.get(sequence_index)?.id;
        Some(PoseDiagnosticSample {
            animation_id: animation.source_id,
            sequence_id,
            sequence_index,
            sampled_rotations: self.written.iter().map(|pose| pose.rotation).collect(),
            sampling: self.samples_poses(),
            pose_varies: animation.pose_varies(),
            pose_stale: self.pose_stale(),
            pose_written_this_frame: self.pose_written_this_frame(),
            pose_writes: self.pose_writes(),
        })
    }

    pub(crate) fn sample_material(
        &self,
        binding: &BatchBinding,
        global_ms: u32,
    ) -> Option<MaterialSample> {
        Some(self.animation.as_ref()?.sample_material(binding, global_ms))
    }

    /// The model's global clock, which global-sequence tracks run on.
    pub(crate) fn global_ms(&self) -> Option<f64> {
        Some(self.animation.as_ref()?.global_ms)
    }

    /// Select model clip `id` (base variation) as its own sequence, crossfading.
    pub(crate) fn play_clip(&mut self, id: u16, looping: bool) -> Result<(), String> {
        let changed = self
            .animation
            .as_mut()
            .ok_or_else(|| "M2 animation has no bound model".to_string())?
            .select_animation_id(id, looping)?;
        if changed {
            self.write_poses();
        }
        Ok(())
    }

    /// Plain ModelScene clips use the first existing authored fallback, including0.
    /// Keep the gameplay/action resolver's distinct Stand-is-no-action rule intact.
    pub(crate) fn play_plain_clip(
        &mut self,
        requested: u16,
        looping: bool,
        fallbacks: &std::collections::HashMap<u16, u16>,
    ) -> Result<u16, String> {
        let animation = self
            .animation
            .as_ref()
            .ok_or("M2 animation has no bound model")?;
        let available = animation
            .sequences
            .iter()
            .filter(|sequence| sequence.variation_id == 0)
            .map(|sequence| sequence.id)
            .collect();
        let resolved = game_engine_core::adventure_guide::resolve_plain_animation_clip(
            requested, &available, fallbacks,
        )?;
        self.play_clip(resolved, looping)?;
        Ok(resolved)
    }

    /// Play a game-object clip and its resolved settled successor.
    pub(crate) fn play_game_object_clip(
        &mut self,
        requested: u16,
        looping: bool,
        fallbacks: &std::collections::HashMap<u16, u16>,
    ) -> Result<(), String> {
        self.animation
            .as_mut()
            .ok_or("M2 animation has no bound model")?
            .select_game_object_animation(requested, looping, fallbacks)?;
        self.write_poses();
        Ok(())
    }

    /// Start an actual M2 placement clip, not an AnimationData fallback to Stand.
    pub(crate) fn play_authored_spawn(&mut self) -> Result<bool, String> {
        let Some(animation) = self.animation.as_mut() else {
            return Ok(false);
        };
        let played = animation.select_authored_spawn()?;
        if played {
            self.write_poses();
        }
        Ok(played)
    }

    /// `id`, or the first clip of its `AnimationData.Fallback` chain the model has.
    pub(crate) fn resolve_clip(
        &self,
        id: u16,
        fallbacks: &std::collections::HashMap<u16, u16>,
    ) -> Option<u16> {
        self.animation.as_ref()?.resolve_clip(id, fallbacks)
    }

    /// The playing action clip has yet to fire its missile release event.
    pub(crate) fn awaits_missile_release(&self) -> bool {
        self.animation
            .as_ref()
            .is_some_and(AnimationState::awaits_missile_release)
    }

    /// Reported M2 events (`$SCD`) its action clips passed since the last call.
    pub(crate) fn take_fired_events(&mut self) -> Vec<[u8; 4]> {
        let active = self.callbacks_eligible();
        self.animation
            .as_mut()
            .map(|animation| attachment::take_callbacks(animation, active))
            .unwrap_or_default()
    }

    /// Fade out held action clip `id`.
    pub(crate) fn stop_action(&mut self, id: u16) {
        if let Some(animation) = self.animation.as_mut() {
            animation.stop_action(id);
        }
    }

    /// Selected clip phase for the native local-player footstep observer.
    pub fn footstep_phase(&self) -> Option<(usize, u16, f32, f32)> {
        self.animation.as_ref().map(AnimationState::footstep_phase)
    }

    pub(crate) fn footfall_clock(&self, model: godot::obj::InstanceId) -> Option<FootfallClock> {
        self.animation
            .as_ref()
            .map(|animation| FootfallClock::sample(animation, model))
    }

    pub(crate) fn play_death(&mut self) -> Result<(), String> {
        self.animation
            .as_mut()
            .ok_or_else(|| "M2 animation has no bound model".to_string())?
            .play_death();
        self.write_poses();
        Ok(())
    }

    /// Project a corpse that has already died. Use its authored hold, or finish Death
    /// on character models without a separate Dead clip.
    pub(crate) fn hold_corpse_pose(&mut self) -> Result<u16, String> {
        let state = self
            .animation
            .as_mut()
            .ok_or("Corpse has no bound M2 animation")?;
        let clip = state.hold_corpse_pose()?;
        self.write_poses();
        Ok(clip)
    }

    /// When off, advancing keeps the clock, sequence and crossfade running but writes
    /// no bone pose; the next sampled advance writes any change it skipped.
    pub(crate) fn set_sampling(&mut self, sampling: bool) {
        self.sampling = sampling;
    }

    /// Whether animation sampling is enabled, not whether the last advance wrote a pose.
    pub(crate) fn samples_poses(&self) -> bool {
        self.sampling
    }

    pub(crate) fn pose_written_this_frame(&self) -> bool {
        self.pose_written_this_frame
    }

    pub(crate) fn seek_fixed_time_ms(&mut self, time_ms: f64) -> Result<(), String> {
        self.validated_bone_count("Fixed sky animation time")?;
        let animation = self
            .animation
            .as_mut()
            .ok_or("Fixed sky animation has no state")?;
        animation.seek_fixed_time_ms(time_ms)?;
        self.write_poses();
        self.stale = false;
        Ok(())
    }

    fn write_poses(&mut self) {
        self.write_attachment_gates();
        if !self.callbacks_eligible() {
            self.stale = true;
            return;
        }
        let (Some(animation), Some(skeleton)) = (&mut self.animation, &mut self.skeleton) else {
            return;
        };
        if animation.affine_banks.is_some() {
            animation.pose_context = billboard::PoseContext::of(skeleton);
        }
        let frame = animation.sampled_frame();
        let PoseFrame::Child(poses) = frame else {
            let palette = animation.compose_frame(frame);
            billboard::override_palette(skeleton, &palette);
            self.written_affine = Some(palette);
            self.pose_writes += 1;
            self.apply_sequence_bounds();
            return;
        };
        if self.written_affine.take().is_some() {
            skeleton.clear_bones_global_pose_override();
            self.written.clear();
        }
        // Foot IK rewrites these bones after the pose pass, so the skeleton no longer
        // holds what was written to them.
        let solved = self.leg_rig.map(|rig| {
            [
                rig.pelvis,
                rig.legs[0].upper,
                rig.legs[0].lower,
                rig.legs[1].upper,
                rig.legs[1].lower,
            ]
        });
        let mut writer = pose_writer::PoseWriter::new(skeleton);
        for (index, pose) in poses.iter().enumerate() {
            let bone = index as i32;
            let last = self
                .written
                .get(index)
                .filter(|_| !solved.is_some_and(|bones| bones.contains(&index)));
            if last.is_none_or(|last| last.position != pose.position) {
                writer.position(bone, pose.position);
            }
            if last.is_none_or(|last| last.rotation != pose.rotation) {
                writer.rotation(bone, pose.rotation);
            }
            if last.is_none_or(|last| last.scale != pose.scale) {
                writer.scale(bone, pose.scale);
            }
        }
        if let Some(billboards) = &self.billboards {
            billboards.apply(&poses, skeleton);
        }
        self.written = poses;
        self.pose_writes += 1;
        self.apply_sequence_bounds();
    }

    pub(crate) fn pose_writes(&self) -> u64 {
        self.pose_writes
    }

    fn write_attachment_gates(&mut self) {
        if let (Some(gates), Some(animation)) = (&mut self.attachments, &self.animation) {
            gates.apply(animation);
        }
    }

    pub(crate) fn use_battle_idle(&mut self) -> Result<(), String> {
        self.animation
            .as_mut()
            .ok_or("Battle idle has no animation state")?
            .repeat_base_animation(ANIM_STAND)?;
        self.write_poses();
        Ok(())
    }

    /// A preview's camera must also fit later loop variations of the current animation.
    pub(crate) fn preview_loop_bounds(&self) -> Option<Aabb> {
        let animation = self.animation.as_ref()?;
        if !animation.vary_loops {
            return sequence_bounds(&animation.sequences[animation.current]);
        }
        let id = animation.sequences[animation.current].id;
        animation
            .sequences
            .iter()
            .filter(|sequence| sequence.id == id)
            .filter_map(sequence_bounds)
            .reduce(|bounds, next| bounds.merge(next))
    }

    /// Sibling skinned batches cull by the playing sequence's `M2Sequence.bounds`, set on
    /// every sequence change like WebWowViewerCpp `M2Object` (`isNeedUpdateBB`,
    /// `getAnimatinonBB`); an empty box keeps the previous one.
    pub(crate) fn apply_sequence_bounds(&mut self) {
        let Some(animation) = &self.animation else {
            return;
        };
        let current = animation.current;
        if self.bounds_sequence == Some(current) {
            return;
        }
        let bounds = sequence_bounds(&animation.sequences[current]);
        let Some(parent) = self.base().get_parent() else {
            return;
        };
        self.bounds_sequence = Some(current);
        let Some(bounds) = bounds else {
            return;
        };
        for child in parent.get_children().iter_shared() {
            if let Ok(mut batch) = child.try_cast::<MeshInstance3D>()
                && batch.get_skin().is_some()
            {
                batch.set_custom_aabb(bounds);
            }
        }
    }
}

/// A sequence's bounds in engine axes, unless empty (WebWowViewerCpp `m2Object.cpp`
/// `boundsValid`: min <= max and a diagonal over 0.001 squared).
fn sequence_bounds(sequence: &m2::Sequence) -> Option<Aabb> {
    let [min, max] = sequence.bounds;
    let ordered = (0..3).all(|axis| min[axis] <= max[axis]);
    let diagonal: f32 = (0..3).map(|axis| (max[axis] - min[axis]).powi(2)).sum();
    (ordered && diagonal > 0.001).then(|| crate::assets::wow_aabb(min, max))
}

#[godot_api]
impl WowAnimationPlayer {
    /// Attached children may retain color/identity/clock while callbacks are ineligible.
    #[func]
    fn callbacks_eligible(&self) -> bool {
        let node = self.base().clone();
        let epoch = attachment::participation_epoch(&node);
        if let (Some(epoch), Some((read_at, participates))) = (epoch, self.participation.get())
            && read_at == epoch
        {
            return participates;
        }
        let participates = attachment::participates(&node);
        self.participation
            .set(epoch.map(|epoch| (epoch, participates)));
        participates
    }

    #[func]
    fn current_animation_id(&self) -> i32 {
        self.footstep_phase()
            .map(|(_, id, _, _)| i32::from(id))
            .unwrap_or(-1)
    }

    /// Read-only playback state for native animation diagnostics.
    #[cfg(debug_assertions)]
    #[func]
    fn animation_trace(&self) -> VarDictionary {
        let mut trace = VarDictionary::new();
        let Some(animation) = &self.animation else {
            return trace;
        };
        trace.set(
            "sequence",
            i32::from(animation.sequences[animation.current].id),
        );
        trace.set("source", i32::from(animation.source_id));
        trace.set("time_ms", animation.time_ms);
        trace.set("sequence_index", animation.current as i64);
        trace.set("sequence_count", animation.sequences.len() as i64);
        trace.set("pose_varies", animation.pose_varies());
        trace.set("sampling", self.sampling);
        trace.set("pose_stale", self.pose_stale());
        trace.set("pose_written_this_frame", self.pose_written_this_frame);
        trace.set("pose_writes", self.pose_writes as i64);
        if let Some(transition) = &animation.transition {
            let outgoing = match &transition.outgoing {
                Outgoing::Sequence { index, .. } => i32::from(animation.sequences[*index].id),
                Outgoing::Snapshot(_) => -1,
            };
            trace.set("outgoing", outgoing);
            trace.set("incoming_weight", transition.weight());
            trace.set("blend_duration_ms", transition.duration_ms);
        } else {
            trace.set("outgoing", -1);
            trace.set("incoming_weight", 1.0f32);
            trace.set("blend_duration_ms", 0.0f32);
        }
        trace
    }

    /// Read-only base-variation inventory for source-qualified native fixtures.
    #[cfg(debug_assertions)]
    #[func]
    fn base_animation_ids(&self) -> PackedInt32Array {
        self.animation
            .as_ref()
            .map(|animation| {
                animation
                    .sequences
                    .iter()
                    .filter(|sequence| sequence.variation_id == 0)
                    .map(|sequence| i32::from(sequence.id))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The combat/spell clip layered over locomotion, or -1.
    pub(crate) fn action_id(&self) -> i32 {
        self.current_action_id()
    }

    /// Read-only authored clip phase for source-qualified native captures.
    #[func]
    fn animation_phase(&self) -> VarDictionary {
        let mut phase = VarDictionary::new();
        if let Some((_, id, duration, time)) = self.footstep_phase() {
            phase.set("animation_id", i64::from(id));
            phase.set("time_ms", f64::from(time));
            phase.set("duration_ms", f64::from(duration));
        }
        phase
    }

    /// The combat/spell clip layered over locomotion, or -1.
    #[func]
    fn current_action_id(&self) -> i32 {
        self.animation
            .as_ref()
            .and_then(AnimationState::action_id)
            .map(i32::from)
            .unwrap_or(-1)
    }

    #[func]
    fn play_sequence(&mut self, index: i32, looping: bool) -> bool {
        let result = usize::try_from(index)
            .map_err(|_| format!("Invalid M2 sequence index {index}"))
            .and_then(|index| {
                self.animation
                    .as_mut()
                    .ok_or_else(|| "M2 animation has no bound model".to_string())?
                    .select(index, looping)
            });
        if let Err(error) = result {
            godot_error!("{error}");
            return false;
        }
        self.write_poses();
        true
    }

    /// Play model clip `id` (base variation), crossfading as gameplay does.
    #[func]
    fn play_animation(&mut self, id: i32, looping: bool) -> bool {
        let played = u16::try_from(id)
            .map_err(|_| format!("Invalid animation ID {id}"))
            .and_then(|id| self.play_clip(id, looping));
        if let Err(error) = played {
            godot_error!("{error}");
            return false;
        }
        true
    }

    #[func]
    pub(crate) fn advance_time_ms(&mut self, delta_ms: f64) -> bool {
        self.pose_written_this_frame = false;
        if self.paused {
            return true;
        }
        let pose_writes_before = self.pose_writes;
        let active = self.callbacks_eligible();
        let result = self
            .animation
            .as_mut()
            .ok_or("M2 animation has no bound model".to_string())
            .and_then(|animation| {
                // A pose that varied before or after this step must be rewritten;
                // static props keep the pose already on the skeleton.
                let varied = animation.pose_varies();
                animation.advance(delta_ms)?;
                if !active {
                    attachment::take_callbacks(animation, false);
                }
                Ok(varied || animation.pose_varies() || self.billboards.is_some())
            });
        match result {
            Ok(changed) => {
                if pose_write_due(changed, self.sampling && active, &mut self.stale) {
                    self.write_poses();
                } else {
                    self.write_attachment_gates();
                }
            }
            Err(error) => {
                godot_error!("{error}");
                return false;
            }
        }
        self.pose_written_this_frame = self.pose_writes != pose_writes_before;
        true
    }

    #[func]
    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }
}

/// Whether an advance whose pose `changed` writes it; a change skipped while not
/// `sampling` stays due until the next sampled advance.
fn pose_write_due(changed: bool, sampling: bool, stale: &mut bool) -> bool {
    let due = changed || *stale;
    *stale = due && !sampling;
    due && sampling
}

#[cfg(test)]
mod action_tests;
#[cfg(test)]
mod mount_special_tests;

#[cfg(test)]
mod global_sequence_tests;
#[cfg(test)]
mod material_tests;

#[cfg(test)]
mod jump_tests;
#[cfg(test)]
mod locomotion_capture_tests;
#[cfg(test)]
mod momentum_tests;

#[cfg(test)]
mod npc_locomotion_tests;

#[cfg(test)]
mod npc_pose_tests;
#[cfg(test)]
mod sequence_plan_tests;
#[cfg(test)]
mod stand_pose_tests;

#[cfg(test)]
mod sampling_tests {
    use super::pose_write_due;

    #[test]
    fn skipped_changes_are_written_on_the_next_sampled_advance() {
        let mut stale = false;
        assert!(pose_write_due(true, true, &mut stale));
        // Frozen: the pose moves, nothing is written.
        assert!(!pose_write_due(true, false, &mut stale));
        // The sequence settled while frozen; the missed final pose is still written.
        assert!(!pose_write_due(false, false, &mut stale));
        assert!(pose_write_due(false, true, &mut stale));
        assert!(!pose_write_due(false, true, &mut stale));
    }
}

#[cfg(test)]
mod tests {
    use super::AnimationState;
    use game_engine_core::m2;
    use godot::builtin::{Basis, Quaternion, Transform3D, Vector3};
    use std::{fs, path::PathBuf};

    fn model() -> m2::Model {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/models");
        let read = |name| fs::read(root.join(name)).expect("authored fixture");
        m2::parse_model_with_skeleton(
            &read("humanmale_hd.m2"),
            &read("humanmale_hd00.skin"),
            Some(&read("humanmale_hd.skel")),
            |fdid| fs::read(root.join(format!("{fdid}.anim"))).ok(),
        )
        .expect("HD model with authored tracks")
    }

    #[test]
    fn fixed_sky_zero_duration_keeps_requested_sampled_pose() {
        let mut model = model();
        model.sequences.truncate(1);
        model.sequences[0].id = 0;
        model.sequences[0].duration = 0;
        model.bones.truncate(1);
        model.bones[0].parent_bone_id = -1;
        model.bones[0].pivot = [0.0; 3];
        let mut tracks = model.bone_tracks.as_ref().clone();
        tracks.truncate(1);
        tracks[0].translation = m2::AnimTrack {
            interpolation_type: 1,
            global_sequence: -1,
            sequences: vec![(vec![0, 2000], vec![[0.0; 3], [20.0, 0.0, 0.0]])],
        };
        model.bone_tracks = std::sync::Arc::new(tracks);
        let mut player = AnimationState::new(&model).unwrap();
        player.seek_fixed_time_ms(1234.0).unwrap();
        let sampled = player.poses()[0].origin.x;
        assert!((sampled - 12.34).abs() < 0.00001, "sampled={sampled}");
    }

    #[test]
    fn fixed_sky_seek_rejects_invalid_time_without_pose_mutation() {
        let mut player = AnimationState::new(&model()).unwrap();
        player.seek_fixed_time_ms(1234.0).unwrap();
        let before = player.poses();
        for invalid in [f64::NAN, f64::INFINITY, -1.0] {
            assert!(player.seek_fixed_time_ms(invalid).is_err());
            assert_eq!(player.poses(), before);
        }
    }

    fn basis(v: [f32; 3]) -> Vector3 {
        Vector3::new(v[0], v[2], -v[1])
    }

    fn near(a: Vector3, b: Vector3) -> bool {
        a.distance_to(b) < 0.0001
    }

    fn near_pose(a: Transform3D, b: Transform3D) -> bool {
        near(a.origin, b.origin)
            && a.basis
                .rows
                .iter()
                .zip(b.basis.rows)
                .all(|(a, b)| near(*a, b))
    }

    #[test]
    fn active_phase_reports_selected_sequence_and_advanced_time() {
        let model = model();
        let mut player = AnimationState::new(&model).expect("animated model");
        player.select_animation_id(5, true).expect("Run ID");
        player.advance(75.0).expect("advance Run");
        assert_eq!(player.footstep_phase(), (2, 5, 667.0, 75.0));
    }

    #[test]
    fn authored_id_run_selects_base_sequence_and_repeated_request_keeps_time() {
        let model = model();
        assert_eq!(model.sequences[2].id, 5);
        assert_eq!(model.sequences[2].variation_id, 0);
        assert_eq!(model.sequences[2].duration, 667);
        let mut player = AnimationState::new(&model).expect("animated model");
        assert!(
            !player
                .select_animation_id(0, true)
                .expect("already standing")
        );
        assert!(player.select_animation_id(5, true).expect("Run ID"));
        assert_eq!(player.current, 2);
        player.advance(75.0).expect("advance Run crossfade");
        let before = player.poses();
        let blend_elapsed = player.transition.as_ref().expect("crossfade").elapsed_ms;
        assert!(!player.select_animation_id(5, true).expect("same Run ID"));
        assert_eq!(player.current, 2);
        assert_eq!(player.time_ms, 75.0);
        assert_eq!(
            player.transition.as_ref().expect("crossfade").elapsed_ms,
            blend_elapsed
        );
        assert!(
            before
                .iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
    }

    #[test]
    fn authored_id_repeated_stand_preserves_selected_variation_and_crossfade() {
        let model = model();
        for index in [0, 26, 217, 376] {
            assert_eq!(model.sequences[index].id, 0);
        }
        let mut player = AnimationState::new(&model).expect("animated model");
        let duration = f64::from(model.sequences[0].duration);
        let next_variation_roll = model.sequences[0].frequency as u32;
        player
            .advance_with_roll(duration, |_| next_variation_roll)
            .expect("authored Stand variation boundary");
        assert_eq!(player.current, 26);
        player.advance(40.0).expect("advance variation crossfade");
        let before = player.poses();
        let blend_elapsed = player.transition.as_ref().expect("crossfade").elapsed_ms;
        assert!(
            !player
                .select_animation_id(0, true)
                .expect("same Stand family")
        );
        assert_eq!(player.current, 26);
        assert_eq!(player.time_ms, 40.0);
        assert_eq!(
            player.transition.as_ref().expect("crossfade").elapsed_ms,
            blend_elapsed
        );
        assert!(
            before
                .iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
    }

    #[test]
    fn authored_id_missing_does_not_mutate_playback() {
        let model = model();
        assert!(
            !model
                .sequences
                .iter()
                .any(|sequence| sequence.id == u16::MAX)
        );
        let mut player = AnimationState::new(&model).expect("animated model");
        player.select_animation_id(5, true).expect("Run ID");
        player.advance(75.0).expect("advance crossfade");
        let before = player.poses();
        let elapsed = player.transition.as_ref().expect("crossfade").elapsed_ms;
        assert!(player.select_animation_id(u16::MAX, false).is_err());
        assert_eq!(player.current, 2);
        assert!(player.looping);
        assert_eq!(player.time_ms, 75.0);
        assert_eq!(
            player.transition.as_ref().expect("crossfade").elapsed_ms,
            elapsed
        );
        assert!(
            before
                .iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
    }

    #[test]
    fn authored_id_loop_mode_change_and_interruption_keep_blended_pose() {
        let model = model();
        let mut player = AnimationState::new(&model).expect("animated model");
        player.advance(1000.0).expect("advance Stand");
        let before = player.poses();
        assert!(
            player
                .select_animation_id(0, false)
                .expect("change loop mode")
        );
        assert!(!player.looping);
        assert_eq!(player.time_ms, 0.0);
        assert!(player.transition.as_ref().expect("crossfade").duration_ms >= 150.0);
        assert!(
            before
                .iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
        player.advance(75.0).expect("advance first crossfade");
        let midblend = player.poses();
        assert!(
            player
                .select_animation_id(5, true)
                .expect("interrupt with Run")
        );
        assert_eq!(player.current, 2);
        assert!(player.looping);
        assert_eq!(player.time_ms, 0.0);
        assert!(player.transition.as_ref().expect("crossfade").duration_ms >= 150.0);
        assert!(
            midblend
                .iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
    }

    #[test]
    fn hd_stand_samples_authored_bone_and_local_pivot() {
        let model = model();
        let mut player = AnimationState::new(&model).expect("animated model");
        let initial = player.poses();
        player.advance(1000.0).expect("valid time");
        let sampled = player.poses();
        assert_eq!(sampled.len(), 216);
        assert_eq!(model.sequences[0].id, 0);
        assert_eq!(model.sequences[0].duration, 2667);
        let local_pivot = basis(model.bones[1].pivot) - basis(model.bones[0].pivot);
        let translated = Vector3::new(-0.011336661, -0.0016739104, -0.003007821);
        assert!(near(sampled[1].origin, local_pivot + translated));
        assert!(!near_pose(sampled[1], initial[1]));
        let authored_rotation =
            Quaternion::new(-0.024109622, 0.04464858, 0.12179937, 0.9912412).normalized();
        assert!(near(
            sampled[6].basis.rows[0],
            Basis::from_quaternion(authored_rotation).rows[0]
        ));
    }

    fn compose_godot_skin(index: usize, model: &m2::Model, poses: &[Transform3D]) -> Transform3D {
        let parent = model.bones[index].parent_bone_id;
        let parent_global = if parent < 0 {
            Transform3D::IDENTITY
        } else {
            compose_godot_global(parent as usize, model, poses)
        };
        let global = parent_global * poses[index];
        global * Transform3D::IDENTITY.translated(-basis(model.bones[index].pivot))
    }

    fn compose_godot_global(index: usize, model: &m2::Model, poses: &[Transform3D]) -> Transform3D {
        let parent = model.bones[index].parent_bone_id;
        if parent < 0 {
            poses[index]
        } else {
            compose_godot_global(parent as usize, model, poses) * poses[index]
        }
    }

    fn compose_bevy_skin(index: usize, model: &m2::Model, poses: &[Transform3D]) -> Transform3D {
        let bone = &model.bones[index];
        let absolute_pivot = basis(bone.pivot);
        let local_pivot = if bone.parent_bone_id < 0 {
            absolute_pivot
        } else {
            absolute_pivot - basis(model.bones[bone.parent_bone_id as usize].pivot)
        };
        let raw_translation = poses[index].origin - local_pivot;
        let bevy_origin = raw_translation + absolute_pivot - poses[index].basis * absolute_pivot;
        let local = Transform3D::new(poses[index].basis, bevy_origin);
        if bone.parent_bone_id < 0 {
            local
        } else {
            compose_bevy_skin(bone.parent_bone_id as usize, model, poses) * local
        }
    }

    #[test]
    fn authored_parent_child_rotations_match_bevy_pivot_skin_matrices() {
        let model = model();
        let mut player = AnimationState::new(&model).expect("animated model");
        player.advance(1000.0).expect("authored Stand at 1000ms");
        let poses = player.poses();
        let child = model
            .bones
            .iter()
            .enumerate()
            .find(|(index, bone)| {
                bone.parent_bone_id >= 0
                    && bone.pivot != [0.0; 3]
                    && !near(poses[*index].basis.rows[0], Vector3::RIGHT)
            })
            .map(|(index, _)| index)
            .expect("HD rotating child with a nonzero pivot");
        let parent = model.bones[child].parent_bone_id as usize;
        for index in [parent, child] {
            let native = compose_godot_skin(index, &model, &poses);
            let original = compose_bevy_skin(index, &model, &poses);
            assert!(
                near_pose(native, original),
                "bone {index} differs in skinning basis"
            );
        }
    }

    #[test]
    fn retransition_starts_at_blended_pose_and_rejects_invalid_time_and_index() {
        let model = model();
        let mut player = AnimationState::new(&model).expect("animated model");
        player.advance(1000.0).expect("idle playback");
        player.select(4, true).expect("authored clip");
        let at_start = player.poses();
        player.advance(75.0).expect("half of minimum blend");
        let midblend = player.poses();
        assert!(
            at_start
                .iter()
                .zip(&midblend)
                .any(|(a, b)| !near_pose(*a, *b))
        );
        player.select(1, true).expect("interrupt blend");
        assert!(
            midblend
                .iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
        assert!(player.select(usize::MAX, true).is_err());
        assert!(player.advance(-1.0).is_err());
        assert!(
            midblend
                .iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
    }

    #[test]
    fn ruby_fire_barrier_open_and_close_advance_to_looping_states() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/models");
        let model = m2::parse_model(
            &fs::read(root.join("4558758.m2")).expect("Ruby fire barrier"),
            &fs::read(root.join("4558793.skin")).expect("Ruby fire barrier skin"),
        )
        .expect("authored fire barrier model");
        let mut player = AnimationState::new(&model).expect("animated fire barrier");
        player
            .select_game_object_animation(148, false, &Default::default())
            .expect("Open");
        player.advance(2_999.0).unwrap();
        assert_eq!(model.sequences[player.current].id, 148);
        assert!(!player.looping);
        player.advance(1.0).unwrap();
        assert_eq!(model.sequences[player.current].id, 149);
        assert!(player.looping);
        player.advance(700.0).unwrap();
        assert_eq!(model.sequences[player.current].id, 149);
        assert!((player.time_ms - 33.0).abs() < 0.001);

        player
            .select_game_object_animation(146, false, &Default::default())
            .expect("Close");
        player.advance(4_001.0).unwrap();
        assert_eq!(model.sequences[player.current].id, 0);
        assert!(player.looping);
        assert_eq!(player.time_ms, 1.0);

        player.select_animation_id(148, false).expect("plain Open");
        player.advance(3_000.0).unwrap();
        assert_eq!(model.sequences[player.current].id, 148);
        assert!(!player.looping);
    }

    #[test]
    fn game_object_animation_uses_authored_fallback_chains() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let fallbacks =
            game_engine_core::spell_visual::read_animation_fallbacks(&data.join("db2/active"))
                .expect("AnimationData");
        let load = |fdid: u32| {
            m2::parse_model(
                &fs::read(data.join(format!("models/{fdid}.m2"))).unwrap(),
                &fs::read(data.join(format!("models/{fdid}00.skin"))).unwrap(),
            )
            .unwrap()
        };
        for fdid in [198445, 201103] {
            let model = load(fdid);
            let mut player = AnimationState::new(&model).unwrap();
            assert!(
                player
                    .select_game_object_animation(148, false, &fallbacks)
                    .is_err(),
                "{fdid}: Open/Close fallback cycle has no authored clip"
            );
            assert_eq!(model.sequences[player.current].id, 0);
            assert!(player.looping);
        }

        let model = load(200898);
        let mut player = AnimationState::new(&model).unwrap();
        player
            .select_game_object_animation(148, false, &fallbacks)
            .unwrap();
        let duration = f64::from(model.sequences[player.current].duration);
        player.advance(duration).unwrap();
        assert_eq!(model.sequences[player.current].id, 148);
        assert!(
            player.looping,
            "Opened falls back to the authored Open clip"
        );
    }

    #[test]
    fn death_finishes_in_dead_and_holds_the_authored_corpse_pose() {
        let mut model = model();
        model.sequences.truncate(2);
        model.sequences[0].id = 1;
        model.sequences[0].duration = 1000;
        model.sequences[1].id = 6;
        model.sequences[1].duration = 0;
        model.bones.truncate(1);
        model.bones[0].parent_bone_id = -1;
        model.bones[0].pivot = [0.0; 3];
        let mut tracks = model.bone_tracks.as_ref().clone();
        tracks.truncate(1);
        tracks[0].translation = m2::AnimTrack {
            interpolation_type: 1,
            global_sequence: -1,
            sequences: vec![
                (vec![0, 1000], vec![[0.0; 3], [5.0, 0.0, 0.0]]),
                (vec![0], vec![[10.0, 0.0, 0.0]]),
            ],
        };
        tracks[0].rotation.global_sequence = -1;
        tracks[0].rotation.sequences.clear();
        tracks[0].scale.global_sequence = -1;
        tracks[0].scale.sequences.clear();
        model.bone_tracks = std::sync::Arc::new(tracks);
        let death = 0;
        let dead = 1;
        let mut player = AnimationState::new(&model).unwrap();
        player.play_death();
        let duration = f64::from(model.sequences[death].duration);
        player.advance(duration - 1.0).unwrap();
        assert_eq!(model.sequences[player.current].id, 1);
        player.advance(1.0).unwrap();
        assert_eq!(model.sequences[player.current].id, 6);
        assert!(!player.looping);
        player
            .advance(f64::from(model.sequences[dead].duration) + 500.0)
            .unwrap();
        let authored = player.sample_sequence(dead, f64::from(model.sequences[dead].duration));
        let corpse = player.poses();
        assert!(
            corpse
                .iter()
                .zip(authored)
                .all(|(a, b)| near_pose(*a, b.transform()))
        );
        player.advance(10_000.0).unwrap();
        assert_eq!(model.sequences[player.current].id, 6);
        assert!(
            corpse
                .iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
    }

    #[test]
    fn death_restarts_from_zero_with_authored_crossfade_and_holds_last_pose() {
        let model = model();
        let death = model
            .sequences
            .iter()
            .position(|sequence| sequence.id == 1)
            .expect("authored Death");
        let mut player = AnimationState::new(&model).expect("animated model");
        player.select(death, true).expect("select Death initially");
        player.advance(300.0).expect("advance Death");
        let outgoing = player.poses();
        player.play_death();
        assert_eq!(player.current, death);
        assert_eq!(player.time_ms, 0.0);
        assert!(!player.looping);
        let transition = player.transition.as_ref().expect("Death crossfade");
        assert_eq!(
            transition.duration_ms,
            (model.sequences[death].blend_time as f32).max(150.0)
        );
        assert!(
            outgoing
                .iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
        player
            .advance(model.sequences[death].duration as f64 + 500.0)
            .expect("finish Death");
        assert_eq!(player.time_ms, model.sequences[death].duration as f64);
        assert!(player.transition.is_none());
        let held = player.poses();
        player.advance(500.0).expect("hold corpse pose");
        assert!(
            held.iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
    }

    #[test]
    fn wolf_loop_chooses_authored_weighted_variation_not_next_link_as_time() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/models");
        let wolf = m2::parse_model(
            &fs::read(root.join("126487.m2")).expect("wolf model"),
            &fs::read(root.join("12648700.skin")).expect("wolf skin"),
        )
        .expect("authored wolf");
        let mut player = AnimationState::new(&wolf).expect("wolf animation");
        player.select(2, true).expect("Stand base variation");
        assert_eq!(wolf.sequences[2].variation_next, 9);
        assert_eq!(wolf.sequences[2].frequency, 30445);
        let duration = wolf.sequences[2].duration as f64;
        player
            .advance_with_roll(duration, |_| 30445)
            .expect("weighted boundary");
        assert_eq!(player.current, 9);
        assert_eq!(player.time_ms, 0.0);
        assert_eq!(wolf.sequences[player.current].id, wolf.sequences[2].id);
    }

    #[test]
    fn outgoing_sequence_advances_during_first_crossfade() {
        let model = model();
        let mut player = AnimationState::new(&model).expect("animated model");
        player.advance(1000.0).expect("idle playback");
        player.select(4, true).expect("authored clip");
        let half = player.transition.as_ref().expect("crossfade").duration_ms / 2.0;
        let source = player.sample_sequence(0, 1000.0 + f64::from(half));
        let target = player.sample_sequence(4, f64::from(half));
        player.advance(f64::from(half)).expect("crossfade playback");
        let actual = player.sampled_poses();
        let moving_bone = model
            .bone_tracks
            .iter()
            .enumerate()
            .find(|(index, _)| {
                !near(
                    source[*index].position,
                    player.sample_sequence(0, 1000.0)[*index].position,
                )
            })
            .map(|(index, _)| index)
            .expect("outgoing idle translates");
        let expected = source[moving_bone]
            .position
            .lerp(target[moving_bone].position, 0.5);
        assert!(near(actual[moving_bone].position, expected));
    }

    #[test]
    fn single_key_sequence_holds_its_pose_and_reports_static() {
        let mut model = model();
        let walk = 1;
        let authored = AnimationState::new(&model).expect("animated model");
        assert!(
            authored.sequence_animated[walk],
            "authored Walk moves bones"
        );
        // Global-sequence tracks (HD bones 186/187/210 scale over the 1518667 ms
        // global sequence 0) play in timeline 0 during Walk too.
        let timeline = |global: i16| if global < 0 { walk } else { 0 };
        for track in std::sync::Arc::make_mut(&mut model.bone_tracks) {
            let rotation = timeline(track.rotation.global_sequence);
            if let Some((times, values)) = track.rotation.sequences.get_mut(rotation) {
                times.truncate(1);
                values.truncate(1);
            }
            for vec3 in [&mut track.translation, &mut track.scale] {
                let index = timeline(vec3.global_sequence);
                if let Some((times, values)) = vec3.sequences.get_mut(index) {
                    times.truncate(1);
                    values.truncate(1);
                }
            }
        }
        let mut player = AnimationState::new(&model).expect("animated model");
        player.select(walk, true).expect("Walk clip");
        assert!(player.pose_varies(), "crossfade from Stand still moves");
        player.advance(1000.0).expect("finish crossfade");
        assert!(!player.pose_varies());
        let held = player.poses();
        player.advance(430.0).expect("advance static clip");
        assert!(
            held.iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
    }

    #[test]
    fn looping_and_nonlooping_advance_are_deterministic() {
        let model = model();
        let mut looping = AnimationState::new(&model).expect("animated model");
        let mut direct = AnimationState::new(&model).expect("animated model");
        // HD Stand has linked weighted variations; use the authored unlinked Walk clip
        // to assert single-clip modulo independent of random variation selection.
        assert_eq!(model.sequences[1].duration, 1000);
        assert_eq!(model.sequences[1].variation_next, -1);
        looping.select(1, true).expect("Walk clip");
        direct.select(1, true).expect("Walk clip");
        looping.advance(2100.0).expect("two wraps");
        direct.advance(1100.0).expect("one wrap");
        assert!(
            looping
                .poses()
                .iter()
                .zip(direct.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
        direct.select(2, false).expect("nonlooping clip");
        direct.advance(1_000_000.0).expect("clamped endpoint");
        let at_end = direct.poses();
        direct.advance(100.0).expect("hold endpoint");
        assert!(
            at_end
                .iter()
                .zip(direct.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
    }

    /// FDID 588287 pa_redbird_stand.m2: Stand variation 1 is weighted 30583 of
    /// 32767 but lasts 0 ms, so it plays for no time and Stand variation 0 loops.
    #[test]
    fn redbird_zero_duration_stand_variation_keeps_the_bird_animating() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/models");
        let read = |name| fs::read(root.join(name)).expect("authored fixture");
        let model =
            m2::parse_model(&read("588287.m2"), &read("58828700.skin")).expect("redbird model");
        let stand = &model.sequences;
        assert_eq!(
            [
                (stand[0].duration, stand[0].frequency),
                (stand[1].duration, stand[1].frequency)
            ],
            [(3333, 2184), (0, 30583)]
        );
        let mut player = AnimationState::new(&model).expect("animated model");
        let start = player.poses();
        for roll in [30000, 0, 32766] {
            player
                .advance_with_roll(3333.0, |_| roll)
                .expect("Stand loops past its zero-duration variation");
            assert_eq!(player.current, 0);
            assert_eq!(player.time_ms, 0.0);
        }
        player.advance(1000.0).expect("advance within Stand");
        assert_eq!(player.time_ms, 1000.0);
        assert!(player.pose_varies());
        assert!(
            !start
                .iter()
                .zip(player.poses())
                .all(|(a, b)| near_pose(*a, b))
        );
    }
}

#[cfg(test)]
mod remote_player_tests;
