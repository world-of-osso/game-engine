//! Shared selection and model-only facing for ordinary player locomotion.

use crate::movement_input_data::{MoveDirection, MovementIntent, StrafeDirection};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

pub const ANIM_STAND: u16 = 0;
pub const ANIM_WALK: u16 = 4;
pub const ANIM_RUN: u16 = 5;
pub const ANIM_SHUFFLE_LEFT: u16 = 11;
pub const ANIM_SHUFFLE_RIGHT: u16 = 12;
pub const ANIM_WALK_BACKWARDS: u16 = 13;
pub const ANIM_SWIM_IDLE: u16 = 41;
pub const ANIM_SWIM: u16 = 42;
pub const ANIM_SWIM_LEFT: u16 = 43;
pub const ANIM_SWIM_RIGHT: u16 = 44;
pub const ANIM_SWIM_BACKWARDS: u16 = 45;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovementAnimation {
    pub animation_id: u16,
    /// Relative to logical unit facing; positive Godot Y turns toward strafe left.
    pub model_yaw: f32,
}

/// Ordinary player clips from Retail 70688's ground/swim tables, expressed in this
/// client's humanoid M2 IDs. Flight keeps its existing directional animation path.
pub fn movement_animation(
    intent: MovementIntent,
    running: bool,
    swimming: bool,
    flying: bool,
) -> MovementAnimation {
    let animation_id = if swimming {
        swim_clip(intent)
    } else {
        ground_clip(intent.primary, running, flying)
    };
    let model_yaw = if swimming || flying {
        0.0
    } else {
        strafe_yaw(intent)
    };
    MovementAnimation {
        animation_id,
        model_yaw,
    }
}

fn ground_clip(direction: MoveDirection, running: bool, flying: bool) -> u16 {
    match direction {
        MoveDirection::None => ANIM_STAND,
        MoveDirection::Backward => ANIM_WALK_BACKWARDS,
        MoveDirection::Left if flying => ANIM_SHUFFLE_LEFT,
        MoveDirection::Right if flying => ANIM_SHUFFLE_RIGHT,
        _ if running => ANIM_RUN,
        _ => ANIM_WALK,
    }
}

fn swim_clip(intent: MovementIntent) -> u16 {
    match (intent.primary, intent.strafe) {
        (MoveDirection::Backward, _) => ANIM_SWIM_BACKWARDS,
        (MoveDirection::Left, _) | (_, Some(StrafeDirection::Left)) => ANIM_SWIM_LEFT,
        (MoveDirection::Right, _) | (_, Some(StrafeDirection::Right)) => ANIM_SWIM_RIGHT,
        (MoveDirection::Forward, _) => ANIM_SWIM,
        (MoveDirection::None, _) => ANIM_SWIM_IDLE,
    }
}

fn strafe_yaw(intent: MovementIntent) -> f32 {
    use MoveDirection::{Backward, Forward};
    use StrafeDirection::{Left, Right};
    // Retail 70688 0x14212174f–0x142121839: diagonals take π/4, lateral-only
    // takes π/2; left XOR backward chooses the positive offset.
    match (intent.primary, intent.strafe) {
        (Forward, Some(Left)) | (Backward, Some(Right)) => FRAC_PI_4,
        (Forward, Some(Right)) | (Backward, Some(Left)) => -FRAC_PI_4,
        (_, Some(Left)) => FRAC_PI_2,
        (_, Some(Right)) => -FRAC_PI_2,
        (_, None) => 0.0,
    }
}

/// Stateful render-only angular chase (Retail 70688 0x142121340 → 0x1439c6390).
#[derive(Debug, Default)]
pub struct StrafeFacing {
    pub yaw: f32,
    velocity: f32,
    weight: f32,
}

impl StrafeFacing {
    pub fn advance(&mut self, target: f32, delta: f32) {
        if delta <= 0.0 || (target == 0.0 && self.yaw == 0.0) {
            return;
        }
        // The ordinary return branch decays the strafe blend at 2.5 per second.
        const RETURN_BLEND_RATE: f32 = 2.5;
        self.weight = if target == 0.0 {
            (self.weight - delta * RETURN_BLEND_RATE).max(0.0)
        } else {
            1.0
        };
        self.chase(target, delta);
        self.yaw *= self.weight;
        if self.weight == 0.0 {
            self.velocity = 0.0;
        }
    }

    fn chase(&mut self, target: f32, delta: f32) {
        const RATE: f32 = 20.0;
        const MAX_START_YAW: f32 = 1.570_482_3;
        const TARGET_EPSILON: f32 = 1e-5;
        let offset = self.yaw.clamp(-MAX_START_YAW, MAX_START_YAW) - target;
        let k = RATE * delta;
        let damping = 1.0 / (1.0 + k + 0.48 * k * k + 0.235 * k * k * k);
        let change = (offset * RATE + self.velocity) * delta;
        let remaining = (offset + change) * damping;
        if offset.abs() <= TARGET_EPSILON || remaining * offset <= 0.0 {
            self.yaw = target;
            self.velocity = 0.0;
        } else {
            self.yaw = target + remaining;
            self.velocity = (self.velocity - change * RATE) * damping;
        }
    }
}

/// Playback rate of a movement clip authored for `movespeed` yd/s (M2 sequence
/// `movespeed`) on a unit moving at `speed` yd/s, so its feet keep pace with the ground:
/// a Run authored at 7 yd/s plays at 3/7 on a unit slowed to 3 yd/s. A clip without a
/// movespeed (Stand, emotes) or a unit with no known speed plays at 1.
pub fn locomotion_playback_rate(movespeed: f32, speed: Option<f32>) -> f32 {
    match speed {
        Some(speed) if movespeed > 0.0 && speed > 0.0 => speed / movespeed,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_clips_play_at_the_units_speed_over_their_authored_speed() {
        // Orc male HD (949470.skel) Run: movespeed 7.0; Blackrock Spy chilled 3, free 6.
        assert_eq!(locomotion_playback_rate(7.0, Some(3.0)), 3.0 / 7.0);
        assert_eq!(locomotion_playback_rate(7.0, Some(6.0)), 6.0 / 7.0);
        // Sheep (1377131.m2) Walk: movespeed 1.1111; wandering at 2.5 yd/s.
        assert!((locomotion_playback_rate(1.111_111_2, Some(2.5)) - 2.25).abs() < 1e-5);
    }

    #[test]
    fn clips_without_a_movespeed_or_units_without_a_speed_play_at_one() {
        assert_eq!(locomotion_playback_rate(0.0, Some(6.0)), 1.0);
        assert_eq!(locomotion_playback_rate(7.0, None), 1.0);
        assert_eq!(locomotion_playback_rate(7.0, Some(0.0)), 1.0);
    }
}
