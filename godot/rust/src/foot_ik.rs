//! Client glue for foot IK: reads the animated leg joints, queries the visible surface
//! under each foot and writes the solved thigh, knee and foot poses back to the skeleton.
//!
//! The unit node, the collision capsule and the server position never change. The whole
//! visible skeleton takes one vertical offset so the lower planted foot reaches its surface,
//! and only the difference between the two feet bends a leg.

type SampledFootGround = [Option<(f32, f32, f32, Option<Vec3>)>; 2];

use crate::terrain::objects::VisibleSurfaceSample;
use game_engine_core::foot_ik::{
    LegChain, LegJoints, LegRig, LegSolution, MAX_KNEE_EXTRA_BEND, MAX_ROOT_OFFSET, is_stance,
    knee_flexion, reuses_ground, root_offset, solve_two_bone,
};
use glam::{Quat, Vec3};
use godot::{classes::Skeleton3D, prelude::*};
use serde::Serialize;
use shared::ground::FLOOR_SEARCH_UP_HEIGHT;

/// A foot above the lower foot by more than this is swinging, not planted.
pub const STANCE_LIFT: f32 = 0.12;
/// Ground target smoothing time constant, in seconds: stairs change height abruptly.
const GROUND_SMOOTHING: f32 = 0.07;
/// Blend in/out time constant, in seconds.
const BLEND_SMOOTHING: f32 = 0.12;
/// The most a foot is raised or lowered inside one animation frame before smoothing.
const MAX_TARGET_STEP: f32 = 0.35;

/// Per-unit foot IK state: blend weight and smoothed ground height for each leg, plus the
/// smoothed visual root offset.
#[derive(Default)]
pub(crate) struct FootIkState {
    legs: [LegState; 2],
    root_offset: f32,
    /// The values of the last solve, for fixture and diagnostic state.
    pub(crate) last: FootSnapshot,
}

/// The last frame's solve values, per foot, in world yards.
#[derive(Default, Clone, Copy, Debug, Serialize)]
pub(crate) struct FootSnapshot {
    /// Blend weight applied to each foot.
    pub weights: [f32; 2],
    /// Smoothed target foot height (visible surface plus the bind-pose foot offset).
    pub targets: [f32; 2],
    /// Animated foot height before the solve, at the server position.
    pub animated: [f32; 2],
    /// Collision floor under each foot.
    pub floors: [f32; 2],
    /// Vertical offset applied to the visible skeleton this frame.
    pub root_offset: f32,
    /// Foot pivot height after the solve, in world yards.
    pub solved: [f32; 2],
    /// Knee bend after the solve, in radians past straight.
    pub knee_bend: [f32; 2],
    /// Knee bend of the animated pose before the solve, in radians past straight.
    pub knee_rest: [f32; 2],
}

/// A visible surface under one foot and the collision floor at the same point, if any.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FootGround {
    target: f32,
    floor: Option<f32>,
    normal: Option<Vec3>,
}

/// The last ground query, including its position when no surface was found.
#[derive(Debug, Clone, Copy)]
struct FootSample {
    x: f32,
    z: f32,
    epoch: u64,
    ground: Option<FootGround>,
}

#[derive(Default)]
struct LegState {
    weight: f32,
    ground: Option<f32>,
    sample: Option<FootSample>,
}

impl FootIkState {
    /// Remove the ground solve before a seated pose takes over.
    pub(crate) fn restore_authored_pose(
        self,
        animation: &mut crate::animation::WowAnimationPlayer,
    ) {
        if self.root_offset != 0.0
            && let Some(mut skeleton) = animation.skeleton()
        {
            offset_skeleton(&mut skeleton, -self.root_offset);
        }
        animation.restore_sampled_pose();
    }

    /// Applies this frame's foot IK to `skeleton`.
    ///
    /// `enabled` is false while airborne, swimming or flying; the solve then fades out and
    /// the authored pose returns without a snap. `floor_at(x, z)` records point collision
    /// support; `surface_at(x, z, ceiling, floor)` queries the visible render surface.
    ///
    /// `query_ground` false reuses each foot's last query until its distance stride is due.
    /// A miss still stores the queried position, so movement triggers a fresh query when
    /// that stride is due. A changed `ground_epoch` always asks again.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply(
        &mut self,
        skeleton: &mut Gd<Skeleton3D>,
        rig: LegRig,
        model_from_world_scale: f32,
        enabled: bool,
        delta: f32,
        query_ground: bool,
        ground_epoch: u64,
        floor_at: &dyn Fn(f32, f32) -> Option<f32>,
        surface_at: &mut dyn FnMut(f32, f32, f32, f32) -> Option<VisibleSurfaceSample>,
    ) {
        // All joint math stays in skeleton (model) space. The skeleton's own placement can
        // be rotated and scaled, so a world-space solve would have to undo that orientation
        // twice; this keeps the bone rotations directly writable. The caller restored the
        // sampled pose first when the animation was not rewriting it, so the joints below
        // are the authored pose, with the server position as the world anchor.
        let previous_offset = self.root_offset;
        let mut world_from_model = skeleton.get_global_transform();
        world_from_model.origin.y -= previous_offset;
        let authored = [
            leg_joints(skeleton, rig.legs[0]),
            leg_joints(skeleton, rig.legs[1]),
        ];
        let foot_rest_rotations = rig.legs.map(|leg| {
            leg.sole_bone
                .map(|bone| bone_global_rest_rotation(skeleton, bone))
        });
        let mut joints = authored;
        let world_end = |joints: &LegJoints| {
            let end = joints.end;
            let origin = world_from_model * Vector3::new(end.x, end.y, end.z);
            Vec3::new(origin.x, origin.y, origin.z)
        };
        let lowest = world_end(&joints[0]).y.min(world_end(&joints[1]).y);
        // Targets follow the visible surface; a foot the animation lifted stays lifted.
        let mut target_worlds = [Vec3::ZERO; 2];
        let mut target_normals = [None; 2];
        let mut deltas: [Option<f32>; 2] = [None; 2];
        let mut weights = [0.0f32; 2];
        let mut floors = [f32::NAN; 2];
        for (index, leg) in rig.legs.iter().enumerate() {
            let foot = world_end(&joints[index]);
            let sole_height = leg
                .sole_height
                .expect("detected foot IK rig has no mesh-derived sole height")
                * model_from_world_scale;
            let state = &mut self.legs[index];
            // Retain the last query position even when it found no surface. Otherwise a
            // failed query cannot notice that the foot moved onto a new tread.
            let reuse =
                reuses_ground_sample(state.sample, (foot.x, foot.z), ground_epoch, query_ground);
            if !reuse {
                let floor = floor_at(foot.x, foot.z);
                let ground =
                    surface_target(foot, sole_height, surface_at).map(|(target, normal)| {
                        FootGround {
                            target,
                            floor,
                            normal,
                        }
                    });
                state.sample = Some(FootSample {
                    x: foot.x,
                    z: foot.z,
                    epoch: ground_epoch,
                    ground,
                });
            }
            let ground = state.sample.and_then(|sample| sample.ground);
            let desired = ground
                .map(|sample| sample.target)
                .filter(|target| target_is_within_step(*target, foot.y));
            target_normals[index] = if desired.is_some() {
                ground.and_then(|sample| sample.normal)
            } else {
                None
            };
            floors[index] = ground.and_then(|sample| sample.floor).unwrap_or(f32::NAN);
            let smoothed = match desired {
                Some(target) => {
                    let previous = state
                        .ground
                        .filter(|previous| target_is_within_step(*previous, foot.y))
                        .unwrap_or(target);
                    let limited =
                        previous + (target - previous).clamp(-MAX_TARGET_STEP, MAX_TARGET_STEP);
                    let smoothed =
                        previous + (limited - previous) * smoothing(delta, GROUND_SMOOTHING);
                    state.ground = Some(smoothed);
                    smoothed
                }
                None => {
                    state.ground = None;
                    foot.y
                }
            };
            let planted = desired.is_some()
                && (is_stance(foot.y, lowest, STANCE_LIFT) || smoothed > foot.y + 0.01);
            let want = if enabled && planted { 1.0 } else { 0.0 };
            state.weight += (want - state.weight) * smoothing(delta, BLEND_SMOOTHING);
            weights[index] = state.weight;
            // Only a planted foot asks the body to rise or sink. A swing foot is deliberately
            // above or below its surface and must not drag the whole body with it.
            if enabled && planted {
                deltas[index] = Some(smoothed - foot.y);
            }
            target_worlds[index] = Vec3::new(foot.x, smoothed, foot.z);
        }
        let wanted_offset = root_offset(deltas, MAX_ROOT_OFFSET);
        self.root_offset += (wanted_offset - self.root_offset) * smoothing(delta, BLEND_SMOOTHING);
        let offset = self.root_offset.clamp(-MAX_ROOT_OFFSET, MAX_ROOT_OFFSET);
        self.root_offset = offset;
        let offset_delta = offset - previous_offset;
        if offset_delta != 0.0 {
            offset_skeleton(skeleton, offset_delta);
        }
        let mut solved_world_from_model = world_from_model;
        solved_world_from_model.origin.y += offset;
        let solved_model_from_world = solved_world_from_model.affine_inverse();
        let world_end_solved = |joints: &LegJoints| {
            let end = joints.end;
            let origin = solved_world_from_model * Vector3::new(end.x, end.y, end.z);
            Vec3::new(origin.x, origin.y, origin.z)
        };
        joints = [
            leg_joints(skeleton, rig.legs[0]),
            leg_joints(skeleton, rig.legs[1]),
        ];
        let mut snapshot = FootSnapshot {
            weights,
            targets: [0.0; 2],
            animated: [world_end(&authored[0]).y, world_end(&authored[1]).y],
            floors,
            root_offset: offset,
            solved: [
                world_end_solved(&joints[0]).y,
                world_end_solved(&joints[1]).y,
            ],
            knee_bend: [
                knee_flexion(authored[0], LegSolution::identity(authored[0])),
                knee_flexion(authored[1], LegSolution::identity(authored[1])),
            ],
            knee_rest: [
                knee_flexion(authored[0], LegSolution::identity(authored[0])),
                knee_flexion(authored[1], LegSolution::identity(authored[1])),
            ],
        };
        for index in 0..2 {
            snapshot.targets[index] = target_worlds[index].y;
        }
        self.last = snapshot;
        if weights[0] <= 0.001 && weights[1] <= 0.001 {
            return;
        }
        for (index, leg) in rig.legs.iter().enumerate() {
            if weights[index] <= 0.001 {
                continue;
            }
            let target_world = target_worlds[index];
            let target_model = solved_model_from_world
                * Vector3::new(target_world.x, target_world.y, target_world.z);
            let target = Vec3::new(target_model.x, target_model.y, target_model.z);
            let solution = solve_two_bone(
                joints[index],
                target,
                joints[index].lower,
                weights[index],
                MAX_KNEE_EXTRA_BEND,
            );
            let target_normal = target_normals[index].map(|world_normal| {
                let model_normal = solved_model_from_world.basis
                    * Vector3::new(world_normal.x, world_normal.y, world_normal.z);
                Vec3::new(model_normal.x, model_normal.y, model_normal.z).normalize_or_zero()
            });
            apply_leg(
                skeleton,
                *leg,
                solution.upper_rotation,
                solution.lower_rotation,
                foot_rest_rotations[index],
                target_normal,
                weights[index],
            );
            let foot = solved_world_from_model
                * Vector3::new(solution.end.x, solution.end.y, solution.end.z);
            self.last.solved[index] = foot.y;
            self.last.knee_bend[index] = knee_flexion(joints[index], solution);
        }
    }

    /// Returns each foot's last sampled query point and target-pivot height for fixtures.
    pub(crate) fn sampled_ground(&self) -> SampledFootGround {
        std::array::from_fn(|index| {
            let sample = self.legs[index].sample?;
            let ground = sample.ground?;
            Some((sample.x, sample.z, ground.target, ground.normal))
        })
    }
}

fn reuses_ground_sample(
    sample: Option<FootSample>,
    foot: (f32, f32),
    ground_epoch: u64,
    query_ground: bool,
) -> bool {
    sample.is_some_and(|sample| {
        sample.epoch == ground_epoch && (!query_ground || reuses_ground((sample.x, sample.z), foot))
    })
}

fn target_is_within_step(target: f32, foot_y: f32) -> bool {
    let lowest = foot_y - FLOOR_SEARCH_UP_HEIGHT;
    let highest = foot_y + FLOOR_SEARCH_UP_HEIGHT;
    (lowest..=highest).contains(&target)
}

fn smoothing(delta: f32, time_constant: f32) -> f32 {
    if time_constant <= 0.0 {
        return 1.0;
    }
    1.0 - (-delta.max(0.0) / time_constant).exp()
}

/// The visible-surface target for the foot attachment pivot, using the skinned sole height.
///
/// The point collision query can miss a WMO tread that movement finds through its body
/// footprint probes. Search the rendered surface around the animated sole instead.
fn surface_target(
    foot: Vec3,
    sole_height: f32,
    surface_at: &mut dyn FnMut(f32, f32, f32, f32) -> Option<VisibleSurfaceSample>,
) -> Option<(f32, Option<Vec3>)> {
    let surface_floor = foot.y - sole_height - FLOOR_SEARCH_UP_HEIGHT;
    let surface_ceiling = foot.y - sole_height + FLOOR_SEARCH_UP_HEIGHT;
    let surface = surface_at(foot.x, foot.z, surface_ceiling, surface_floor)?;
    let target = surface.height + sole_height;
    target_is_within_step(target, foot.y).then_some((target, surface.normal))
}

fn leg_joints(skeleton: &Gd<Skeleton3D>, leg: LegChain) -> LegJoints {
    let pose = |index: usize| {
        let origin = skeleton.get_bone_global_pose(index as i32).origin;
        Vec3::new(origin.x, origin.y, origin.z)
    };
    LegJoints {
        upper: pose(leg.upper),
        lower: pose(leg.lower),
        end: pose(leg.end),
    }
}

/// Moves the visible skeleton along world up without changing the unit's position.
fn offset_skeleton(skeleton: &mut Gd<Skeleton3D>, offset: f32) {
    let mut position = skeleton.get_global_position();
    position.y += offset;
    skeleton.set_global_position(position);
}

/// Writes the solved leg and foot rotations as local bone poses, blended by `weight`.
fn apply_leg(
    skeleton: &mut Gd<Skeleton3D>,
    leg: LegChain,
    upper_rotation: Quat,
    lower_rotation: Quat,
    foot_rest_rotation: Option<Quat>,
    target_normal: Option<Vec3>,
    weight: f32,
) {
    let parent = skeleton.get_bone_parent(leg.upper as i32);
    if parent < 0 {
        return;
    }
    let parent_rotation = bone_global_rotation(skeleton, parent as usize);
    let upper = bone_global_rotation(skeleton, leg.upper);
    let lower = bone_global_rotation(skeleton, leg.lower);
    let wanted_upper = upper_rotation * upper;
    let wanted_lower = lower_rotation * lower;
    set_bone_rotation(
        skeleton,
        leg.upper,
        parent_rotation.inverse() * wanted_upper,
        weight,
    );
    set_bone_rotation(
        skeleton,
        leg.lower,
        wanted_upper.inverse() * wanted_lower,
        weight,
    );
    if let (Some(sole_bone), Some(rest_rotation), Some(normal)) =
        (leg.sole_bone, foot_rest_rotation, target_normal)
    {
        skeleton.force_update_all_bone_transforms();
        apply_foot_normal(skeleton, leg.end, sole_bone, rest_rotation, normal, weight);
    }
}

fn bone_global_rotation(skeleton: &Gd<Skeleton3D>, bone: usize) -> Quat {
    let quaternion = skeleton
        .get_bone_global_pose(bone as i32)
        .basis
        .get_quaternion();
    Quat::from_xyzw(quaternion.x, quaternion.y, quaternion.z, quaternion.w)
}

fn bone_global_rest_rotation(skeleton: &Gd<Skeleton3D>, bone: usize) -> Quat {
    let quaternion = skeleton
        .get_bone_global_rest(bone as i32)
        .basis
        .get_quaternion();
    Quat::from_xyzw(quaternion.x, quaternion.y, quaternion.z, quaternion.w)
}

fn apply_foot_normal(
    skeleton: &mut Gd<Skeleton3D>,
    end: usize,
    sole_bone: usize,
    sole_rest_rotation: Quat,
    target_normal: Vec3,
    weight: f32,
) {
    let end_position = skeleton.get_bone_global_pose(end as i32).origin;
    let rest_normal = sole_rest_rotation * Vec3::Y;
    let alignment = Quat::from_rotation_arc(rest_normal, target_normal);
    let wanted_global = alignment * sole_rest_rotation;
    let parent = skeleton.get_bone_parent(sole_bone as i32);
    if parent < 0 {
        return;
    }
    let parent_rotation = bone_global_rotation(skeleton, parent as usize);
    set_bone_rotation(
        skeleton,
        sole_bone,
        parent_rotation.inverse() * wanted_global,
        weight,
    );
    skeleton.force_update_all_bone_transforms();
    preserve_bone_position(skeleton, end, end_position);
}

fn preserve_bone_position(skeleton: &mut Gd<Skeleton3D>, bone: usize, target: Vector3) {
    let parent = skeleton.get_bone_parent(bone as i32);
    if parent < 0 {
        return;
    }
    let current = skeleton.get_bone_global_pose(bone as i32).origin;
    let parent_basis = skeleton.get_bone_global_pose(parent).basis;
    let correction = parent_basis.inverse() * (target - current);
    if correction.length_squared() <= f32::EPSILON {
        return;
    }
    let position = skeleton.get_bone_pose_position(bone as i32) + correction;
    skeleton.set_bone_pose_position(bone as i32, position);
    skeleton.force_update_all_bone_transforms();
}

fn set_bone_rotation(skeleton: &mut Gd<Skeleton3D>, bone: usize, wanted: Quat, weight: f32) {
    let current = skeleton.get_bone_pose_rotation(bone as i32);
    let current = Quat::from_xyzw(current.x, current.y, current.z, current.w);
    let blended = current.slerp(wanted.normalize(), weight);
    let blended = blended.normalize();
    skeleton.set_bone_pose_rotation(
        bone as i32,
        Quaternion::new(blended.x, blended.y, blended.z, blended.w),
    );
}

#[cfg(test)]
mod tests {
    use super::{
        FLOOR_SEARCH_UP_HEIGHT, FootSample, VisibleSurfaceSample, reuses_ground_sample,
        surface_target, target_is_within_step,
    };
    use glam::Vec3;

    fn model(fdid: u32) -> game_engine_core::m2::Model {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/models");
        crate::assets::read_model_file(&root.join(format!("{fdid}.m2"))).expect("model")
    }

    #[test]
    fn visible_stair_surface_is_queried_around_the_animated_foot() {
        let foot = Vec3::new(-1129.21, 500.45, -806.02);
        let ankle = 0.22;
        let mut queried = None;
        let normal = Vec3::new(0.0, 0.8, 0.6);
        let mut surface_at = |x, z, ceiling, floor| {
            queried = Some((x, z, floor, ceiling));
            Some(VisibleSurfaceSample {
                height: 500.23,
                normal: Some(normal),
            })
        };
        let (target, sampled_normal) = surface_target(foot, ankle, &mut surface_at).unwrap();
        let (x, z, floor, ceiling) = queried.unwrap();
        assert_eq!((x, z), (foot.x, foot.z));
        assert!((floor - (foot.y - ankle - FLOOR_SEARCH_UP_HEIGHT)).abs() < 1e-5);
        assert!((ceiling - (foot.y - ankle + FLOOR_SEARCH_UP_HEIGHT)).abs() < 1e-5);
        assert!((target - (500.23 + ankle)).abs() < 1e-5);
        assert!((target - foot.y).abs() <= FLOOR_SEARCH_UP_HEIGHT);
        assert_eq!(sampled_normal, Some(normal));
    }

    #[test]
    fn cached_surface_target_is_rejected_after_the_foot_moves_outside_one_step() {
        assert!(target_is_within_step(500.23, 500.45));
        assert!(!target_is_within_step(497.513, 500.45));
    }

    #[test]
    fn lower_platform_outside_the_animated_foot_window_is_rejected() {
        let foot = Vec3::new(-1129.21, 500.45, -806.02);
        let mut surface_at = |_, _, _, _| {
            Some(VisibleSurfaceSample {
                height: 497.293,
                normal: Some(Vec3::Y),
            })
        };
        assert_eq!(surface_target(foot, 0.22, &mut surface_at), None);
    }

    #[test]
    fn failed_ground_query_retries_after_the_foot_moves() {
        let failed = FootSample {
            x: -1116.61,
            z: -806.02,
            epoch: 7,
            ground: None,
        };
        assert!(!reuses_ground_sample(
            Some(failed),
            (-1129.21, -806.02),
            7,
            true
        ));
        assert!(reuses_ground_sample(
            Some(failed),
            (-1116.6096, -806.0203),
            7,
            true
        ));
        assert!(!reuses_ground_sample(
            Some(failed),
            (-1116.61, -806.02),
            8,
            false
        ));
    }

    /// Real playable bodies expose both feet through attachment 47/48 and a thigh/knee/foot
    /// chain that descends to the sole.
    #[test]
    fn real_character_models_expose_two_leg_chains() {
        // Human female, human male HD, vrykul male, and Zandalari male.
        for fdid in [119_563u32, 1_011_653, 122_815, 1_630_447] {
            let model = model(fdid);
            let rig = crate::animation::detect_leg_rig(&model)
                .unwrap_or_else(|| panic!("{fdid} has no leg rig"));
            assert_ne!(rig.legs[0].end, rig.legs[1].end, "{fdid}");
            assert_ne!(rig.legs[0].upper, rig.legs[1].upper, "{fdid}");
            for leg in rig.legs {
                assert!(leg.end_height >= 0.0, "{fdid} end height");
                assert!(leg.sole_height.is_some(), "{fdid} has no sole height");
            }
            if fdid == 1_630_447 {
                const MIN_SOLE_DEPTH_MODEL_UNITS: f32 = 0.005;

                assert_eq!(rig.legs.map(|leg| leg.sole_bone), [Some(26), Some(25)]);
                for (leg, expected) in rig.legs.iter().zip([26usize, 25]) {
                    let sole_height = leg.sole_height.expect("skinned sole height");
                    assert!(
                        sole_height - leg.end_height > MIN_SOLE_DEPTH_MODEL_UNITS,
                        "{fdid} sole height omitted mesh depth"
                    );
                    let has_weighted_sole_vertex = model.vertices.iter().any(|vertex| {
                        vertex
                            .bone_indices
                            .iter()
                            .zip(&vertex.bone_weights)
                            .any(|(&bone, &weight)| usize::from(bone) == expected && weight > 0)
                    });
                    assert!(
                        has_weighted_sole_vertex,
                        "{fdid} selected an unweighted sole bone {:?}",
                        leg.sole_bone
                    );
                }
            }
        }
    }

    /// A model without the foot attachments keeps its authored pose.
    #[test]
    fn a_model_without_foot_attachments_has_no_rig() {
        let mut model = model(119_563);
        model.attachments.retain(|attachment| attachment.id != 47);
        assert!(crate::animation::detect_leg_rig(&model).is_none());
    }
}
