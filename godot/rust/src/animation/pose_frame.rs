//! Cross-bank poses keep the authored hierarchy until the pose reaches the common
//! indexed model-space palette. Mixed palettes never decompose affine matrices.
use std::sync::Arc;

use game_engine_core::{asset::m2_bone_set::BoneSet, m2};
use glam::{Affine3A, Mat3A};

use super::{
    AnimationState, BonePose,
    billboard::{Billboards, PoseContext},
};

#[derive(Clone)]
pub(super) enum PoseFrame {
    Child(Vec<BonePose>),
    Parent(Vec<BonePose>),
    /// Absolute poses of the child's native bones, including its bind pivots.
    Palette(Vec<Affine3A>),
}

pub(super) struct AffineBanks {
    child: Billboards,
    parent: Billboards,
}

impl AffineBanks {
    pub fn new(model: &m2::Model) -> Self {
        Self {
            child: Billboards::from_model(model, None),
            parent: Billboards::from_bones(&model.parent_animation.as_ref().unwrap().bones, None),
        }
    }

    pub fn parent_follows_camera(&self) -> bool {
        self.parent.follows_camera()
    }

    pub fn set_bone_set(&mut self, set: Arc<BoneSet>) {
        self.child.set_bone_set(set.clone());
        self.parent.set_bone_set(set);
    }

    fn parent_globals(&self, poses: &[BonePose], context: PoseContext) -> Vec<Affine3A> {
        let mut globals = self.parent.compose(poses, context);
        for (global, (&parent, &child)) in globals
            .iter_mut()
            .zip(self.parent.pivots().iter().zip(self.child.pivots()))
        {
            // Parent global = parent skin matrix * T(parent pivot). Replace only
            // the bind pivot, not the selected bank's transform or bone index.
            *global *= Affine3A::from_translation(child - parent);
        }
        globals
    }
}

impl AnimationState {
    pub(super) fn sample_frame(&self, index: usize, time_ms: f64) -> PoseFrame {
        let poses = self.sample_sequence(index, time_ms);
        if self
            .parent
            .as_ref()
            .is_some_and(|parent| parent.affine && parent.contains(index))
        {
            PoseFrame::Parent(poses)
        } else {
            PoseFrame::Child(poses)
        }
    }

    pub(super) fn with_momentum(&self, pose: PoseFrame) -> PoseFrame {
        match pose {
            PoseFrame::Child(poses) => PoseFrame::Child(self.momentum.apply(poses)),
            PoseFrame::Parent(poses) => {
                let banks = self.affine_banks.as_ref().unwrap();
                PoseFrame::Parent(
                    self.momentum
                        .apply_in_hierarchy(poses, banks.parent.parents()),
                )
            }
            // Momentum was applied to the local endpoints before mixing banks.
            PoseFrame::Palette(_) => pose,
        }
    }

    pub(super) fn compose_frame(&self, pose: PoseFrame) -> Vec<Affine3A> {
        match pose {
            PoseFrame::Child(poses) => self
                .affine_banks
                .as_ref()
                .unwrap()
                .child
                .compose(&poses, self.pose_context),
            PoseFrame::Parent(poses) => self
                .affine_banks
                .as_ref()
                .unwrap()
                .parent_globals(&poses, self.pose_context),
            PoseFrame::Palette(palette) => palette,
        }
    }

    pub(super) fn blend_frames(&self, from: PoseFrame, to: PoseFrame, weight: f32) -> PoseFrame {
        if weight == 0.0 {
            return from;
        }
        if weight == 1.0 {
            return to;
        }
        self.blend_frame_bones(from, to, |_| weight)
    }

    pub(super) fn blend_frame_bones(
        &self,
        from: PoseFrame,
        to: PoseFrame,
        weight: impl Fn(usize) -> f32,
    ) -> PoseFrame {
        match (from, to) {
            (PoseFrame::Child(from), PoseFrame::Child(to)) => {
                PoseFrame::Child(blend_local(from, to, weight))
            }
            (PoseFrame::Parent(from), PoseFrame::Parent(to)) => {
                PoseFrame::Parent(blend_local(from, to, weight))
            }
            (from, to) => {
                let from = self.compose_frame(self.with_momentum(from));
                let to = self.compose_frame(self.with_momentum(to));
                PoseFrame::Palette(
                    from.into_iter()
                        .zip(to)
                        .enumerate()
                        .map(|(index, (from, to))| blend_affine(from, to, weight(index)))
                        .collect(),
                )
            }
        }
    }
}

fn blend_local(
    from: Vec<BonePose>,
    to: Vec<BonePose>,
    weight: impl Fn(usize) -> f32,
) -> Vec<BonePose> {
    from.into_iter()
        .zip(to)
        .enumerate()
        .map(|(index, (from, to))| from.blend(to, weight(index)))
        .collect()
}

fn blend_affine(from: Affine3A, to: Affine3A, weight: f32) -> Affine3A {
    if weight == 0.0 {
        return from;
    }
    if weight == 1.0 {
        return to;
    }
    Affine3A {
        matrix3: Mat3A::from_cols(
            from.matrix3.x_axis.lerp(to.matrix3.x_axis, weight),
            from.matrix3.y_axis.lerp(to.matrix3.y_axis, weight),
            from.matrix3.z_axis.lerp(to.matrix3.z_axis, weight),
        ),
        translation: from.translation.lerp(to.translation, weight),
    }
}
