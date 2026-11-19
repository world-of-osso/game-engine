//! Bevy-free original player movement input decisions.

use crate::input_bindings_data::{BindingMouseButton, InputAction, InputBindingsData, InputState};
use glam::Vec3;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    #[default]
    None,
    Forward,
    Backward,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrafeDirection {
    Left,
    Right,
}

/// The primary direction determines movement speed. The lateral intent also steers the
/// rendered body on diagonals.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovementIntent {
    pub primary: MoveDirection,
    pub strafe: Option<StrafeDirection>,
}

impl MovementIntent {
    pub fn from_axes(forward: bool, backward: bool, left: bool, right: bool) -> Self {
        let primary = match (forward, backward, left, right) {
            (true, _, _, _) => MoveDirection::Forward,
            (_, true, _, _) => MoveDirection::Backward,
            (_, _, true, _) => MoveDirection::Left,
            (_, _, _, true) => MoveDirection::Right,
            _ => MoveDirection::None,
        };
        let strafe = match (left, right) {
            (true, false) => Some(StrafeDirection::Left),
            (false, true) => Some(StrafeDirection::Right),
            _ => None,
        };
        Self { primary, strafe }
    }

    /// Report both axes of a diagonal. Server movement speed still uses its primary
    /// speed class: a diagonal's facing dot is ±cos(π/4), beyond the ±0.5 threshold.
    pub fn wire_direction(self, yaw: f32) -> [f32; 3] {
        let primary = movement_to_direction(self.primary, yaw);
        if !matches!(
            self.primary,
            MoveDirection::Forward | MoveDirection::Backward
        ) {
            return primary;
        }
        let lateral = match self.strafe {
            Some(StrafeDirection::Left) => MoveDirection::Left,
            Some(StrafeDirection::Right) => MoveDirection::Right,
            None => return primary,
        };
        let strafe = movement_to_direction(lateral, yaw);
        std::array::from_fn(|i| (primary[i] + strafe[i]) * std::f32::consts::FRAC_1_SQRT_2)
    }
}

/// Return the unnormalized world-space direction and both axes of movement intent.
/// Forward binding and both mouse buttons deliberately contribute separately.
pub fn compute_movement_input(
    bindings: &InputBindingsData,
    state: &impl InputState,
    autorun: bool,
    scripted_forward: bool,
    facing_yaw: f32,
) -> ([f32; 3], MovementIntent) {
    let forward = Vec3::new(facing_yaw.sin(), 0.0, facing_yaw.cos());
    let right = Vec3::new(-forward.z, 0.0, forward.x);
    let both_mouse = state.mouse_pressed(BindingMouseButton::Left)
        && state.mouse_pressed(BindingMouseButton::Right);
    let forward_pressed = bindings.is_pressed(InputAction::MoveForward, state);
    let backward_pressed = bindings.is_pressed(InputAction::MoveBackward, state);
    let left_pressed = bindings.is_pressed(InputAction::StrafeLeft, state);
    let right_pressed = bindings.is_pressed(InputAction::StrafeRight, state);

    let mut direction = Vec3::ZERO;
    if forward_pressed || autorun || scripted_forward {
        direction += forward;
    }
    if backward_pressed {
        direction -= forward;
    }
    if left_pressed {
        direction -= right;
    }
    if right_pressed {
        direction += right;
    }
    if both_mouse {
        direction += forward;
    }

    let intent = MovementIntent::from_axes(
        forward_pressed || autorun || scripted_forward || both_mouse,
        backward_pressed,
        left_pressed,
        right_pressed,
    );
    (direction.to_array(), intent)
}

/// Apply the original autorun/run-toggle ordering without changing jump state.
pub fn sync_movement_toggles(
    bindings: &InputBindingsData,
    state: &impl InputState,
    mut autorun: bool,
    mut running: bool,
) -> (bool, bool) {
    if bindings.is_just_pressed(InputAction::AutoRun, state) {
        autorun = !autorun;
    }
    if bindings.is_pressed(InputAction::MoveBackward, state) {
        autorun = false;
    }
    if bindings.is_just_pressed(InputAction::RunToggle, state) {
        running = !running;
    }
    (autorun, running)
}

pub fn has_manual_movement_override(bindings: &InputBindingsData, state: &impl InputState) -> bool {
    bindings.is_pressed(InputAction::MoveForward, state)
        || bindings.is_pressed(InputAction::MoveBackward, state)
        || bindings.is_pressed(InputAction::StrafeLeft, state)
        || bindings.is_pressed(InputAction::StrafeRight, state)
        || bindings.is_just_pressed(InputAction::Jump, state)
        || bindings.is_just_pressed(InputAction::AutoRun, state)
        || (state.mouse_pressed(BindingMouseButton::Left)
            && state.mouse_pressed(BindingMouseButton::Right))
}

/// Convert a facing-relative direction to its horizontal world-space axis.
pub fn movement_to_direction(direction: MoveDirection, facing_yaw: f32) -> [f32; 3] {
    let forward = [facing_yaw.sin(), 0.0, facing_yaw.cos()];
    let right = [-forward[2], 0.0, forward[0]];
    let mut result = [0.0; 3];
    let contribution = match direction {
        MoveDirection::Forward => forward,
        MoveDirection::Backward => [-forward[0], 0.0, -forward[2]],
        MoveDirection::Left => [-right[0], 0.0, -right[2]],
        MoveDirection::Right => right,
        MoveDirection::None => [0.0; 3],
    };
    result[0] += contribution[0];
    result[2] += contribution[2];
    result
}

pub fn movement_speed_multiplier(direction: MoveDirection) -> f32 {
    match direction {
        MoveDirection::Backward => 0.6, // shared::movement::BACKPEDAL_MULTIPLIER
        MoveDirection::Left | MoveDirection::Right => 0.8, // shared::movement::STRAFE_MULTIPLIER
        MoveDirection::None | MoveDirection::Forward => 1.0,
    }
}
