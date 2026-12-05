//! Native local movement state around the shared binding decisions.

use std::sync::OnceLock;

use game_engine_core::{
    input_bindings_data::{BindingMouseButton, InputAction, InputBindingsData, InputState},
    movement_animation_data::{ANIM_STAND, movement_animation},
    movement_input_data::{
        MoveDirection, MovementIntent, compute_movement_input, has_manual_movement_override,
        movement_speed_multiplier, sync_movement_toggles,
    },
    player_physics_data::{
        GroundState, VerticalState, apply_gravity_and_ground_snap, build_proposed_ground_movement,
        update_grounded,
    },
};
use game_engine_network::movement_control::{ScriptedMovement, ScriptedMovementStep};
use game_engine_session::SessionScreen;
use glam::Vec3;
use godot::prelude::godot_error;
use shared::{
    components::{MovementSpeed, PlayerMotion, UnitFlags2},
    movement::{FLIGHT_SPEED, RUN_SPEED, SWIM_SPEED, WALK_SPEED, swim_top},
    protocol::PlayerInput,
    skyriding::{Glider, SKYRIDING, SKYWARD_ASCENT},
};

use crate::swim::{at_swim_surface, swim_height};
use crate::world::Locomotion;

/// Only units this close to the camera pay for foot IK queries.
const FOOT_IK_RANGE: f32 = 45.0;
const DIAGNOSTIC_DISABLE_LOCAL_FOOT_IK_ENV: &str = "GAME_ENGINE_DIAGNOSTIC_DISABLE_LOCAL_FOOT_IK";

fn read_local_foot_ik_diagnostic_disable() -> bool {
    static DISABLED: OnceLock<bool> = OnceLock::new();
    *DISABLED.get_or_init(|| std::env::var_os(DIAGNOSTIC_DISABLE_LOCAL_FOOT_IK_ENV).is_some())
}

/// The longest movement step. A slower frame moves in several, so the walls, slope, step
/// and ground rules apply along its whole path as at 60 frames a second; one long step
/// passed over the hillside at the Jasperlode Mine's mouth into no ground and fell through
/// the world. The original client resolves a frame's travel by continuous collision substeps
/// (solarityclient `player_movement/interval.rs`, 762E00).
const MAX_STEP_SECONDS: f32 = 1.0 / 60.0;
/// Height over the floor at which a descending flyer touches down.
const LANDING_SLACK: f32 = 0.05;
/// Do not hold the player forever when destination assets cannot load.
const TELEPORT_GROUND_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Default)]
pub(crate) struct TeleportGroundWait {
    started: Option<std::time::Instant>,
}

impl TeleportGroundWait {
    fn start(&mut self) {
        self.started = Some(std::time::Instant::now());
    }

    pub(crate) fn waiting(&self) -> bool {
        self.started.is_some()
    }

    /// Returns true only when a wait expires without collision.
    fn finish_if_ready(&mut self, ready: bool) -> bool {
        let Some(started) = self.started else {
            return false;
        };
        let timed_out = !ready && started.elapsed() >= TELEPORT_GROUND_TIMEOUT;
        if ready || timed_out {
            self.started = None;
        }
        timed_out
    }
}

pub(crate) struct PlayerMovement {
    pub running: bool,
    vehicle: Option<shared::components::VehicleDriverMovement>,
    pub autorun: bool,
    pub jumping: bool,
    pub swimming: bool,
    /// The server lets the player fly (its replicated `PlayerMotion::CAN_FLY`, from a
    /// flying mount's speed aura).
    can_fly: bool,
    feather_fall: bool,
    /// Replicated UnitFlags2::FORCE_MOVEMENT (aura241).
    forced_forward: bool,
    /// Flying (`MOVEMENTFLAG_FLYING`): no gravity; Jump ascends, SitOrStand descends and
    /// mouse steering pitches forward movement.
    pub flying: bool,
    /// The server lets the player skyride (its replicated `PlayerMotion::CAN_ADV_FLY`, from
    /// the Skyriding capability aura).
    can_adv_fly: bool,
    /// Skyriding (`MOVEMENTFLAG_ADV_FLYING`): a flight moved by momentum
    /// (`shared::skyriding`) instead of the flight speed.
    glider: Option<Glider>,
    /// A skyrider's takeoff in the air asked the server for Skyward Ascent: the run it
    /// launches with on that cast's `SpellGo` (`skyriding_spell`). Cleared on landing.
    takeoff: Option<Vec3>,
    /// The takeoff's Skyward Ascent cast is yet to be sent (`take_takeoff_request`).
    takeoff_unsent: bool,
    /// The facing and, while mouse-steered, the camera pitch of the newest `resolve`.
    steering: Steering,
    intent: MovementIntent,
    /// Whether the swimmer floats at the water surface.
    at_surface: bool,
    /// Whether the last `predict` changed a swimmer's or flyer's height, for a vertical-only
    /// input.
    rose: bool,
    /// Whether the previous `predict` left the player walking on dry ground.
    wading: bool,
    previous_facing: Option<f32>,
    vertical_velocity: f32,
    grounded: bool,
    ground_rejection: Option<&'static str>,
    /// Aura speed multiplier the server applies: its replicated `MovementSpeed` over the
    /// speed it computes without auras for the newest input reported to it.
    speed_modifier: f32,
    /// The newest replicated `MovementSpeed` of the local player.
    server_speed: Option<f32>,
    /// `unmodified_speed` of the newest input reported to the server.
    reported_speed: f32,
    /// Last body gait before boarding; the body retains that replicated speed while seated.
    body_reported_speed: f32,
    /// Whether the newest report was moving or airborne, so returning to idle reports one stop.
    reported_motion: bool,
    /// Facing of the newest reported input (or of the first idle frame); a turn in place
    /// reports the new facing (`CMSG_MOVE_SET_FACING`, TC MovementHandler).
    reported_yaw: Option<f32>,
    /// Epoch of the newest input (or first idle frame); adoption must report intent again.
    reported_epoch: Option<u32>,
}

/// Where the player steers a skyriding mount.
#[derive(Clone, Copy, Debug, Default)]
struct Steering {
    yaw: f32,
    /// The camera pitch while the right mouse button steers (`MOVEANDSTEER`).
    pitch: Option<f32>,
}

/// Motion to report: a direction, a jump, or another vertical move.
struct ReportedMotion {
    direction: [f32; 3],
    jumping: bool,
    moving_vertically: bool,
}

pub(crate) struct MovementFrame {
    /// World direction; its Y is the pitched part of mouse-steered swimming or flight.
    pub direction: [f32; 3],
    pub speed: f32,
    /// Ascend (+) or descend (-) speed: `SWIM_SPEED` (swimming) or `FLIGHT_SPEED` (able to
    /// fly) × the server's aura modifier.
    pub vertical: f32,
}

impl Default for PlayerMovement {
    fn default() -> Self {
        Self {
            running: true,
            vehicle: None,
            autorun: false,
            jumping: false,
            swimming: false,
            can_fly: false,
            feather_fall: false,
            forced_forward: false,
            flying: false,
            can_adv_fly: false,
            glider: None,
            takeoff: None,
            takeoff_unsent: false,
            steering: Steering::default(),
            intent: MovementIntent::default(),
            at_surface: false,
            rose: false,
            wading: false,
            previous_facing: None,
            vertical_velocity: 0.0,
            grounded: true,
            ground_rejection: None,
            speed_modifier: 1.0,
            server_speed: None,
            // The server spawns players with `MovementSpeed(RUN_SPEED)`.
            reported_speed: RUN_SPEED,
            body_reported_speed: RUN_SPEED,
            reported_motion: false,
            reported_yaw: None,
            reported_epoch: None,
        }
    }
}

fn turn_animation_id(delta: f32) -> Option<u16> {
    const TURN_THRESHOLD: f32 = 0.02;
    if delta >= TURN_THRESHOLD {
        Some(11)
    } else if delta <= -TURN_THRESHOLD {
        Some(12)
    } else {
        None
    }
}

pub(crate) fn facing_turn_animation_id(previous: f32, facing: f32) -> Option<u16> {
    let delta = (facing - previous + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;
    turn_animation_id(delta)
}

fn helm_keys(bindings: &InputBindingsData, input: &impl InputState) -> (i8, i8) {
    let pressed = |key| bindings.is_pressed(key, input);
    let throttle =
        i8::from(pressed(InputAction::MoveForward)) - i8::from(pressed(InputAction::MoveBackward));
    let right = pressed(InputAction::TurnRight) || pressed(InputAction::StrafeRight);
    let left = pressed(InputAction::TurnLeft) || pressed(InputAction::StrafeLeft);
    (throttle, i8::from(right) - i8::from(left))
}

/// Retail `JumpOrAscendStart` / `SitStandOrDescendStart` (Bindings_Standard.xml:53-65, JUMP
/// and SITORSTAND): the held ascend (+1) or descend (-1) of a swimmer or flyer.
fn vertical_input(bindings: &InputBindingsData, input: &impl InputState) -> f32 {
    let ascend = bindings.is_pressed(InputAction::Jump, input);
    let descend = bindings.is_pressed(InputAction::SitOrStand, input);
    f32::from(u8::from(ascend)) - f32::from(u8::from(descend))
}

/// Tilt the forward part of `direction` by the camera `pitch` (the mouse-steered swimmer
/// or flyer follows the view, `MOVEANDSTEER`); the lateral part stays level.
fn pitch_forward(direction: Vec3, yaw: f32, pitch: f32) -> Vec3 {
    let forward = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let along = direction.dot(forward);
    let lateral = direction - forward * along;
    lateral + (forward * pitch.cos() + Vec3::Y * pitch.sin()) * along
}

const VEHICLE_NO_STRAFE: u32 = 0x00000001;
const VEHICLE_NO_JUMPING: u32 = 0x00000002;
const VEHICLE_FIXED_POSITION: u32 = 0x00200000;

impl PlayerMovement {
    fn adopt_vehicle(&mut self, vehicle: Option<shared::components::VehicleDriverMovement>) {
        if self.vehicle == vehicle {
            return;
        }
        if self.vehicle.is_none() {
            self.body_reported_speed = self.reported_speed;
        }
        self.stop();
        self.vehicle = vehicle;
        self.swimming = false;
        self.set_can_fly(false);
        self.set_can_adv_fly(false);
        self.vertical_velocity = 0.0;
        self.grounded = true;
        self.server_speed = None;
        self.speed_modifier = 1.0;
        // Boarding publishes the run gait; exiting restores the body's last
        // reported gait, which need not match the current run/walk toggle.
        self.reported_speed = vehicle.map_or(self.body_reported_speed, |state| state.run_speed);
    }

    fn restrict_vehicle_direction(&mut self, direction: Vec3, yaw: f32) -> Vec3 {
        let Some(vehicle) = self.vehicle else {
            return direction;
        };
        if vehicle.flags & VEHICLE_FIXED_POSITION != 0 {
            self.intent = MovementIntent::default();
            return Vec3::ZERO;
        }
        if vehicle.flags & VEHICLE_NO_STRAFE == 0 {
            return direction;
        }
        self.intent.strafe = None;
        if matches!(
            self.intent.primary,
            MoveDirection::Left | MoveDirection::Right
        ) {
            self.intent.primary = MoveDirection::None;
        }
        let forward = Vec3::new(yaw.sin(), 0.0, yaw.cos());
        forward * direction.dot(forward)
    }

    fn restrict_vehicle_yaw(&self, current: f32, wanted: f32, delta: f32) -> f32 {
        let Some(vehicle) = self.vehicle else {
            return wanted;
        };
        let turn = (wanted - current + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        let limit = vehicle.turn_speed * delta;
        current + turn.clamp(-limit, limit)
    }

    fn locomotion(&mut self, facing: f32) -> Locomotion {
        let previous = self.previous_facing.replace(facing);
        let selected = movement_animation(self.intent, self.running, self.swimming, self.flying);
        let falling = !self.grounded && !self.jumping && !self.swimming && !self.flying;
        let animation_id = if falling {
            crate::animation::ANIM_FALL
        } else if !self.jumping && !self.flying && selected.animation_id == ANIM_STAND {
            previous
                .and_then(|prior| facing_turn_animation_id(prior, facing))
                .unwrap_or(selected.animation_id)
        } else {
            selected.animation_id
        };
        Locomotion {
            animation_id,
            model_yaw: selected.model_yaw,
            jumping: self.jumping,
            running_forward: self.running && self.intent.primary == MoveDirection::Forward,
        }
    }

    /// `pitch` is the camera pitch, steering a swimmer or flyer moved with the right mouse
    /// button;
    /// `scripted_forward` is an IPC `ScriptedMovementForward` step.
    pub fn resolve(
        &mut self,
        bindings: &InputBindingsData,
        input: &impl InputState,
        yaw: f32,
        pitch: f32,
        scripted_forward: bool,
    ) -> MovementFrame {
        (self.autorun, self.running) =
            sync_movement_toggles(bindings, input, self.autorun, self.running);
        let (direction, intent) =
            compute_movement_input(bindings, input, self.autorun, scripted_forward, yaw);
        self.intent = intent;
        let mut direction = Vec3::from_array(direction);
        if self.forced_forward {
            // Source forced movement fixes the forward axis at one; strafe stays independent.
            let forward = Vec3::new(yaw.sin(), 0.0, yaw.cos());
            let lateral = direction - forward * direction.dot(forward);
            direction = lateral + forward;
            self.intent.primary = MoveDirection::Forward;
        }
        let steered = input.mouse_pressed(BindingMouseButton::Right);
        if (self.swimming || self.flying) && steered {
            direction = pitch_forward(direction, yaw, pitch);
        }
        self.steering = Steering {
            yaw,
            pitch: steered.then_some(pitch),
        };
        let vertical_speed = if self.swimming {
            SWIM_SPEED
        } else if self.can_fly {
            FLIGHT_SPEED
        } else {
            0.0
        };
        let direction = self.restrict_vehicle_direction(direction, yaw);
        MovementFrame {
            direction: direction.to_array(),
            speed: self.unmodified_speed() * self.speed_modifier,
            vertical: vertical_input(bindings, input) * vertical_speed * self.speed_modifier,
        }
    }

    /// Adopt the server's `PlayerMotion::CAN_FLY`; losing it ends a flight
    /// (`Unit::SetCanFly(false)` drops `MOVEMENTFLAG_FLYING`), and the player falls.
    pub fn set_can_fly(&mut self, can_fly: bool) {
        self.can_fly = can_fly;
        if !can_fly {
            self.flying = false;
            self.glider = None;
        }
    }

    /// Adopt the server's `PlayerMotion::CAN_ADV_FLY`; losing it ends a skyride
    /// (`Unit::SetCanAdvFly(false)` drops `MOVEMENTFLAG_ADV_FLYING`), and the player falls.
    pub fn set_can_adv_fly(&mut self, can_adv_fly: bool) {
        self.can_adv_fly = can_adv_fly;
        if !can_adv_fly && self.glider.take().is_some() {
            self.flying = false;
        }
    }

    /// A Skyriding ability the server resolved for this player (its `SpellGo`): flap the
    /// glider facing the newest steering (`shared::skyriding::Glider::cast`). Skyward
    /// Ascent off the glider is the takeoff: it launches straight up at `LAUNCH_SPEED` with
    /// the run it was asked with (`Glider::launch`, the same upward flap). `false` when not
    /// skyriding or for any other spell.
    pub fn skyriding_spell(&mut self, spell_id: u32) -> bool {
        if spell_id == SKYWARD_ASCENT && self.can_adv_fly && self.glider.is_none() {
            let run = self.takeoff.take().unwrap_or(Vec3::ZERO);
            self.flying = true;
            self.jumping = false;
            self.vertical_velocity = 0.0;
            self.glider = Some(Glider::launch(run));
            return true;
        }
        let yaw = self.steering.yaw;
        self.glider
            .as_mut()
            .is_some_and(|glider| glider.cast(&SKYRIDING, spell_id, yaw))
    }

    /// The server's speed for the current state without auras (game-server
    /// `compute_movement_speed`): flight, swim, run or walk base × the direction multiplier.
    fn unmodified_speed(&self) -> f32 {
        let base = if let Some(vehicle) = self.vehicle {
            if self.running {
                vehicle.run_speed
            } else {
                vehicle.walk_speed
            }
        } else if self.flying {
            FLIGHT_SPEED
        } else if self.swimming {
            SWIM_SPEED
        } else if self.running {
            RUN_SPEED
        } else {
            WALK_SPEED
        };
        base * movement_speed_multiplier(self.intent.primary)
    }

    /// Adopt the local player's replicated `MovementSpeed` (base × auras × direction of the
    /// input the server applied) as the aura multiplier of the newest reported input. The
    /// server rewrites it only when it applies an input, so an unchanged value is not read
    /// again against a newer input.
    pub fn adopt_server_speed(&mut self, speed: f32) {
        if self.server_speed == Some(speed) {
            return;
        }
        self.server_speed = Some(speed);
        self.speed_modifier = speed / self.reported_speed;
    }

    /// Move `delta` seconds, in steps of at most `MAX_STEP_SECONDS`.
    pub fn predict(
        &mut self,
        position: Vec3,
        frame: MovementFrame,
        jump_pressed: bool,
        ground: &crate::ground::TerrainGround<'_>,
        contacts: &mut dyn FnMut(Vec3, Vec3, f32) -> Vec3,
        delta: f32,
    ) -> Vec3 {
        self.rose = false;
        self.ground_rejection = None;
        let steps = (delta / MAX_STEP_SECONDS).ceil().max(1.0);
        (0..steps as u32).fold(position, |position, _| {
            self.step(
                position,
                &frame,
                jump_pressed,
                ground,
                contacts,
                delta / steps,
            )
        })
    }

    fn step(
        &mut self,
        position: Vec3,
        frame: &MovementFrame,
        jump_pressed: bool,
        ground: &crate::ground::TerrainGround<'_>,
        contacts: &mut dyn FnMut(Vec3, Vec3, f32) -> Vec3,
        delta: f32,
    ) -> Vec3 {
        let position = if self.flying {
            self.fly(position, frame, ground, contacts, delta)
        } else if self.swimming {
            self.swim(position, frame, ground, delta)
        } else {
            self.walk(position, frame, jump_pressed, ground, delta)
        };
        if self.flying {
            return position;
        }
        let was_swimming = self.swimming;
        let wading = self.wading && self.grounded;
        self.swimming = ground.swimming(position);
        self.wading = !self.swimming && self.grounded;
        if !self.swimming {
            return position;
        }
        self.jumping = false;
        self.vertical_velocity = 0.0;
        if was_swimming {
            return position;
        }
        self.enter_water(position, wading, ground)
    }

    /// Wading in turns into swimming at the floating height: a frame's walk can cross the
    /// threshold past it, onto a seabed below it. A fall or a spawn keeps its depth.
    fn enter_water(
        &mut self,
        feet: Vec3,
        wading: bool,
        ground: &crate::ground::TerrainGround<'_>,
    ) -> Vec3 {
        let Some(surface) = ground.water_surface(feet) else {
            return feet;
        };
        let feet = if wading {
            feet.with_y(feet.y.max(swim_top(surface)))
        } else {
            feet
        };
        self.at_surface = at_swim_surface(feet.y, surface);
        feet
    }

    fn walk(
        &mut self,
        mut position: Vec3,
        frame: &MovementFrame,
        jump_pressed: bool,
        ground: &crate::ground::TerrainGround<'_>,
        delta: f32,
    ) -> Vec3 {
        self.grounded = update_grounded(
            position.y,
            ground.probe(position),
            shared::movement::GROUND_SNAP_THRESHOLD,
            self.grounded,
        );
        // Launch from the support under the feet, not the floor beyond the edge.
        let was_airborne = !self.grounded;
        self.start_jump(jump_pressed);
        if let Some(proposed) =
            build_proposed_ground_movement(position, frame.direction.into(), frame.speed, delta)
        {
            let snap = self.grounded && !self.jumping;
            let (allowed, rejection) = ground.validate_move_with_reason(position, proposed, snap);
            position = allowed;
            self.ground_rejection = self.ground_rejection.or(rejection);
            self.grounded &= update_grounded(
                position.y,
                ground.probe(position),
                shared::movement::GROUND_SNAP_THRESHOLD,
                self.grounded,
            );
        }
        // `JumpOrAscendStart` in the air: a player who can fly takes off. A skyrider's
        // takeoff is Skyward Ascent (JUMP, JUMP: Blizzard_Tutorials_RPE.lua:391-395), which
        // spends a Skyriding Charge: ask the server to cast it and keep falling until its
        // `SpellGo` launches (`skyriding_spell`).
        if self.can_fly && was_airborne && frame.vertical > 0.0 {
            if !self.can_adv_fly {
                self.flying = true;
                self.jumping = false;
                self.vertical_velocity = 0.0;
                return position;
            }
            if self.takeoff.is_none() {
                let run = Vec3::from(frame.direction).with_y(0.0).normalize_or_zero();
                self.takeoff = Some(run * frame.speed);
                self.takeoff_unsent = true;
            }
        }
        let vertical = apply_gravity_and_ground_snap(
            VerticalState {
                y: position.y,
                vertical_velocity: self.vertical_velocity,
                grounded: self.grounded,
            },
            ground.probe(position),
            delta,
            shared::movement::GRAVITY,
            self.feather_fall
                .then_some(shared::movement::FEATHER_FALL_SPEED),
        );
        self.vertical_velocity = vertical.vertical_velocity;
        self.grounded = vertical.grounded;
        if self.grounded {
            self.takeoff = None;
            if self.vertical_velocity <= 0.0 {
                self.jumping = false;
            }
        }
        position.y = vertical.y;
        position
    }

    /// Whether a takeoff awaits its Skyward Ascent cast; the caller sends it once.
    pub fn take_takeoff_request(&mut self) -> bool {
        std::mem::take(&mut self.takeoff_unsent) && self.takeoff.is_some()
    }

    /// Fly along `frame` and the held ascend/descend, no faster than the flight speed in
    /// all, over the ground and short of WMO walls. Touching down (not ascending) lands;
    /// reaching swimming depth ends the flight into a swim.
    fn fly(
        &mut self,
        current: Vec3,
        frame: &MovementFrame,
        ground: &crate::ground::TerrainGround<'_>,
        contacts: &mut dyn FnMut(Vec3, Vec3, f32) -> Vec3,
        delta: f32,
    ) -> Vec3 {
        if let Some(glider) = self.glider {
            return self.skyride(glider, current, ground, contacts, delta);
        }
        let direction = Vec3::from(frame.direction).normalize_or_zero();
        let velocity = (direction * frame.speed + Vec3::Y * frame.vertical)
            .clamp_length_max(FLIGHT_SPEED * self.speed_modifier);
        let proposed = contacts(current, current + velocity * delta, delta);
        let moved = ground.validate_swim_move(current, proposed);
        self.rose |= moved.y != current.y;
        let floor = match ground.probe_non_grounded_movement(moved) {
            GroundState::Supported(height) => Some(height),
            _ => None,
        };
        if frame.vertical <= 0.0 && floor.is_some_and(|floor| moved.y <= floor + LANDING_SLACK) {
            self.flying = false;
            self.grounded = true;
        }
        if ground.swimming(moved) {
            self.flying = false;
        }
        moved
    }

    /// Skyride `glider` along the steering (`shared::skyriding`), over the ground and short
    /// of WMO walls. Coming down onto the ground lands; reaching swimming depth ends the
    /// flight into a swim.
    fn skyride(
        &mut self,
        mut glider: Glider,
        current: Vec3,
        ground: &crate::ground::TerrainGround<'_>,
        contacts: &mut dyn FnMut(Vec3, Vec3, f32) -> Vec3,
        delta: f32,
    ) -> Vec3 {
        let floor = |feet: Vec3| match ground.probe_non_grounded_movement(feet) {
            GroundState::Supported(height) => Some(height),
            _ => None,
        };
        let height = floor(current).map_or(f32::INFINITY, |floor| current.y - floor);
        let Steering { yaw, pitch } = self.steering;
        let displacement = glider.step(&SKYRIDING, yaw, pitch, height, delta);
        let proposed = current + displacement;
        let contacted = contacts(current, proposed, delta);
        if contacted != proposed {
            apply_glider_contact(&mut glider, displacement, contacted - current);
        }
        let moved = ground.validate_swim_move(current, contacted);
        self.rose |= moved.y != current.y;
        self.glider = Some(glider);
        let touched_down = floor(moved).is_some_and(|floor| moved.y <= floor + LANDING_SLACK);
        if (touched_down && glider.velocity.y <= 0.0) || ground.swimming(moved) {
            self.flying = false;
            self.glider = None;
            self.grounded = touched_down;
        }
        moved
    }

    /// Swim along `frame` and the held ascend/descend, floating under the water surface.
    fn swim(
        &mut self,
        current: Vec3,
        frame: &MovementFrame,
        ground: &crate::ground::TerrainGround<'_>,
        delta: f32,
    ) -> Vec3 {
        let proposed =
            build_proposed_ground_movement(current, frame.direction.into(), frame.speed, delta)
                .unwrap_or(current);
        let moved = ground.validate_swim_move(current, proposed.with_y(current.y));
        // The server grants a swimmer `SWIM_SPEED` × the aura modifier of vertical travel
        // (pitched movement and ascend/descend together), and cuts a faster report short.
        let limit = SWIM_SPEED * self.speed_modifier * delta;
        let rise = (proposed.y - current.y + frame.vertical * delta).clamp(-limit, limit);
        let Some(surface) = ground.water_surface(moved) else {
            return moved;
        };
        let floor = match ground.probe_non_grounded_movement(moved) {
            GroundState::Supported(height) => Some(height),
            _ => None,
        };
        let y = swim_height(moved.y, rise, surface, floor, self.at_surface);
        self.rose |= y != current.y;
        self.at_surface = at_swim_surface(y, surface);
        self.grounded = floor.is_some_and(|floor| y <= floor + 0.05);
        moved.with_y(y)
    }

    fn start_jump(&mut self, pressed: bool) {
        if pressed && self.grounded && !self.jumping {
            self.jumping = true;
            self.grounded = false;
            self.vertical_velocity = shared::movement::JUMP_IMPULSE;
        }
    }

    /// The input reporting `position`, where `predict` put the player, for the server to
    /// adopt; `epoch` is the server teleport that position follows. The first idle frame
    /// after movement reports one stop; later idle frames report nothing.
    pub fn network_input(
        &mut self,
        yaw: f32,
        position: glam::Vec3,
        epoch: u32,
    ) -> Option<PlayerInput> {
        let direction = self.intent.wire_direction(yaw);
        let falling = !self.grounded && self.vertical_velocity < 0.0;
        let swimming_or_flying = (self.swimming || self.flying) && self.rose;
        // Report the arc even after horizontal input stops. The server derives FALLING
        // from height over support, without mistaking a walk-off for a jump.
        let moving_vertically = falling || swimming_or_flying || self.glider.is_some();
        let motion = ReportedMotion {
            direction,
            jumping: self.jumping,
            moving_vertically,
        };
        self.report(motion, yaw, position, epoch)
    }

    /// The one stop input for movement a modal halted, keeping any airborne state local.
    pub fn stop_input(
        &mut self,
        yaw: f32,
        position: glam::Vec3,
        epoch: u32,
    ) -> Option<PlayerInput> {
        let halted = ReportedMotion {
            direction: [0.0; 3],
            jumping: false,
            moving_vertically: false,
        };
        self.report(halted, yaw, position, epoch)
    }

    fn report(
        &mut self,
        motion: ReportedMotion,
        yaw: f32,
        position: glam::Vec3,
        epoch: u32,
    ) -> Option<PlayerInput> {
        let ReportedMotion {
            direction,
            jumping,
            moving_vertically,
        } = motion;
        let moving = direction != [0.0; 3] || jumping || moving_vertically;
        let turned = self.reported_yaw.is_some_and(|reported| reported != yaw);
        let teleported = self
            .reported_epoch
            .is_some_and(|reported| reported != epoch);
        let report_changed = self.reported_motion || turned || teleported;
        if !moving && !report_changed {
            self.reported_yaw.get_or_insert(yaw);
            self.reported_epoch.get_or_insert(epoch);
            return None;
        }
        self.reported_yaw = Some(yaw);
        self.reported_epoch = Some(epoch);
        self.reported_motion = moving;
        self.reported_speed = self.unmodified_speed();
        Some(PlayerInput {
            transport: None,
            direction,
            facing_yaw: yaw,
            running: self.running,
            jumping,
            swimming: self.swimming,
            flying: self.flying,
            position: position.to_array(),
            epoch,
        })
    }

    fn reset_after_teleport(&mut self) {
        self.stop();
        self.vertical_velocity = 0.0;
        self.grounded = false;
        self.takeoff = None;
        self.takeoff_unsent = false;
    }

    pub fn stop(&mut self) {
        self.autorun = false;
        self.intent = MovementIntent::default();
        self.jumping = false;
    }
}

impl crate::GameClient {
    /// Adopt server teleports before accepting movement, then wait for destination collision.
    pub(super) fn update_teleport_ground(
        &mut self,
        previous_epoch: Option<u32>,
    ) -> Result<(), String> {
        let current_epoch = self.world.local_player_epoch();
        if self.account.session.screen == SessionScreen::InWorld
            && previous_epoch.is_some()
            && current_epoch != previous_epoch
        {
            self.player_movement.reset_after_teleport();
            self.scripted_movement.stop();
            self.teleport_ground.start();
        }
        if !self.teleport_ground.waiting() {
            return Ok(());
        }
        let mut request = Ok(());
        let ready = if let Some(transform) = self.world.local_player_transform() {
            let origin = transform.origin;
            let player = Vec3::new(origin.x, origin.y, origin.z);
            if let Some(map) = self.terrain.map_name().map(str::to_owned) {
                let tile =
                    game_engine_core::terrain_height_data::bevy_to_tile_coords(player.x, player.z);
                request = self.terrain.request_map(map, tile);
            }
            self.wmo_collision.destination_ready(&self.terrain, player)
        } else {
            false
        };
        if self.teleport_ground.finish_if_ready(ready) {
            godot_error!("Teleport destination ground/collision did not load within 60 seconds");
        }
        request
    }

    pub(super) fn update_player_animation(&mut self, delta: f32) -> Result<(), String> {
        // World entry now loads unit visuals asynchronously. Local gameplay animation
        // starts at the same Loading → InWorld barrier as input and footsteps.
        if self.account.session.screen != SessionScreen::InWorld {
            return Ok(());
        }
        let Some(facing) = self.world.local_player_facing() else {
            return Ok(());
        };
        if self
            .world
            .update_local_death(self.death_flow.is_dead(), delta)?
        {
            return Ok(());
        }
        let locomotion = self.player_movement.locomotion(facing);
        self.world
            .update_local_locomotion(locomotion, self.player_movement.flying, delta)
    }

    /// Plant the visible feet of nearby character models on the visible render surface.
    ///
    /// Movement, collision and the server position are untouched: only bone poses change.
    /// The local player's own state (airborne, swimming, flying, dead) disables the solve;
    /// remote players use their replicated movement flags.
    pub(super) fn update_foot_ik(&mut self, delta: f32) -> Result<(), String> {
        if self.account.session.screen != SessionScreen::InWorld {
            return Ok(());
        }
        let enabled = self.player_movement.grounded
            && !self.player_movement.swimming
            && !self.player_movement.flying
            && !self.death_flow.is_dead()
            && !read_local_foot_ik_diagnostic_disable();
        let camera = self
            .world_camera
            .position()
            .map(|position| Vec3::new(position.x, position.y, position.z))
            .or_else(|| {
                self.world.local_player_node().map(|node| {
                    let position = node.get_global_position();
                    Vec3::new(position.x, position.y, position.z)
                })
            })
            .unwrap_or(Vec3::ZERO);
        let frame = self.frame_id;
        let space = self
            .world
            .local_player_node()
            .and_then(|node| node.get_world_3d())
            .and_then(|world| world.get_direct_space_state());
        // No spawned object answers the game-object layer in most of the world; the ray
        // cannot hit then, and the broadphase alone costs more than the terrain lookups.
        let colliding = self.game_objects.has_floor_collision();
        let ground = crate::ground::TerrainGround {
            terrain: &self.terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|feet, up_height| {
                space.as_ref().and_then(|space| {
                    colliding
                        .then(|| {
                            crate::game_objects::floor_hit_with_up_height(space, feet, up_height)
                        })
                        .flatten()
                })
            },
        };
        let collision_floor = |feet: Vec3| ground.collision_floor(feet);
        let ground_epoch = self.ground_epoch(frame);
        self.world.update_foot_ik(
            crate::world::FootIkFrame {
                frame,
                delta,
                camera,
                local_enabled: enabled,
                range: FOOT_IK_RANGE,
                ground_epoch,
            },
            &self.terrain,
            &mut self.world_objects,
            &collision_floor,
        );
        if !self.movement_trace.enabled() {
            return Ok(());
        }
        let diagnostics = self.world.local_pose_diagnostics()?;
        self.movement_trace.annotate_latest(diagnostics);
        Ok(())
    }

    /// Changes whenever a client-side ground sample can have changed: the parsed terrain,
    /// the drawn doodads and WMOs, or the colliding game objects. A transport deck moves
    /// without a replicated change, so its presence makes every frame a new epoch.
    pub(super) fn ground_epoch(&self, frame: u64) -> u64 {
        if self.game_objects.has_transport() {
            frame
        } else {
            self.terrain.data_epoch()
                ^ self.world_objects.surface_epoch().rotate_left(21)
                ^ self.game_objects.collision_epoch().rotate_left(42)
        }
    }

    pub(super) fn update_player_input(&mut self, delta: f32) -> Result<(), String> {
        use game_engine_core::camera_input_data::CameraInput;
        use godot::prelude::*;
        if self.game_menu_ui.is_some() || self.wild_pet_battle.view.state.is_some() {
            // Match original modal movement: stop direction/autorun, retain airborne state.
            self.player_movement.autorun = false;
            self.player_movement.intent = MovementIntent::default();
            self.scripted_movement.stop();
            return Ok(());
        }
        if !self.gameplay_input_allowed() {
            self.halt_player_movement();
            return Ok(());
        }
        if !self.transport_ready()
            || self.teleport_ground.waiting()
            || self.world.local_player_epoch() != self.world.local_player_server_epoch()
        {
            return Ok(());
        }
        self.world.adopt_local_mover();
        self.adopt_server_speed();
        let viewport = self
            .base()
            .get_viewport()
            .ok_or("Gameplay root has no viewport")?;
        if viewport
            .get_embedded_subwindows()
            .iter_shared()
            .any(|window| window.is_visible() && window.is_exclusive())
        {
            self.halt_player_movement();
            return Ok(());
        }
        let keyboard = !viewport.gui_is_dragging()
            && !viewport
                .gui_get_focus_owner()
                .is_some_and(|focus| focus.is_class("LineEdit") || focus.is_class("TextEdit"));
        let Some(facing) = self.world.local_mover_facing() else {
            self.halt_player_movement();
            return Ok(());
        };
        let input = self.physical_input.gameplay_state(keyboard);
        let [delta_x, delta_y] = self.physical_input.motion();
        let options = &self.client_options.camera;
        self.world_camera.configure(options)?;
        let yaw = self.world_camera.apply_input(
            facing,
            &self.client_options.bindings,
            &input,
            CameraInput {
                delta_x,
                delta_y,
                scroll_y: self.physical_input.scroll(),
                dt: delta,
                look_sensitivity: options.look_sensitivity,
                invert_y: options.invert_y,
            },
        );
        if self.survival_npcs.sailing.helm.is_some() {
            let keys = helm_keys(&self.client_options.bindings, &input);
            self.send_helm_keys(keys)?;
            self.halt_player_movement();
            return Ok(());
        }
        let manual = has_manual_movement_override(&self.client_options.bindings, &input);
        let step = scripted_step(
            &mut self.scripted_movement,
            &mut self.player_movement,
            &self.client_options.bindings,
            &input,
            delta,
        );
        // The original applies the waypoint's facing after the scripted step's.
        let waypoint_yaw = follow_waypoint(
            &mut self.waypoint_path,
            &mut self.map_waypoint,
            &self.world,
            &self.terrain,
            manual,
        )?;
        let yaw = waypoint_yaw
            .or(step.and_then(|step| step.facing_yaw))
            .unwrap_or(yaw);
        let yaw = self
            .player_movement
            .restrict_vehicle_yaw(facing, yaw, delta);
        self.world.set_local_mover_facing(yaw);
        if self.world.local_input_blocked() {
            self.halt_player_movement();
            return Ok(());
        }
        let frame = self.player_movement.resolve(
            &self.client_options.bindings,
            &input,
            yaw,
            self.world_camera.pitch(),
            step.is_some() || waypoint_yaw.is_some(),
        );
        let jump = self
            .client_options
            .bindings
            .is_just_pressed(InputAction::Jump, &input);
        let jump = if let Some(vehicle) = self.player_movement.vehicle {
            jump && vehicle.flags & VEHICLE_NO_JUMPING == 0
        } else {
            self.dispatch_jump_action(&frame, jump)?
        };
        if self.player_movement.vehicle.is_none()
            && !self.player_movement.swimming
            && !self.player_movement.flying
            && self
                .client_options
                .bindings
                .is_just_pressed(InputAction::SitOrStand, &input)
            && let Err(error) = self.sit_or_stand()
        {
            godot_error!("Sit or stand: {error}");
        }
        let delta = step.map_or(delta, |step| step.duration_secs);
        self.predict_player(frame, jump, yaw, delta)
    }

    fn send_helm_keys(&mut self, keys: (i8, i8)) -> Result<(), String> {
        let Some(boat) = self.survival_npcs.sailing.helm.and_then(|helm| helm.boat) else {
            return Ok(());
        };
        let (throttle, rudder) = keys;
        if self.survival_npcs.sailing.keys != keys {
            self.account
                .send_survival_boat(
                    boat,
                    shared::protocol::SurvivalBoatAction::Keys { throttle, rudder },
                )
                .map_err(|error| error.0)?;
            self.survival_npcs.sailing.keys = keys;
        }
        Ok(())
    }

    /// Stationary mounted Space and /mountspecial send the same emote intent.
    fn dispatch_jump_action(&self, frame: &MovementFrame, pressed: bool) -> Result<bool, String> {
        use game_engine_core::mount_special::{JumpAction, jump_action};
        if !pressed {
            return Ok(false);
        }
        let grounded = self.player_movement.grounded
            && !self.player_movement.swimming
            && !self.player_movement.flying;
        let action = jump_action(
            self.world.local_player_mounted(),
            frame.direction == [0.0; 3],
            grounded,
        );
        if action == JumpAction::Jump {
            return Ok(true);
        }
        self.send_emote(shared::protocol::EmoteKind::MountSpecial)
            .map_err(|error| error.0)?;
        Ok(false)
    }

    /// Retail `SitStandOrDescendStart` on land: toggle sitting.
    fn sit_or_stand(&self) -> Result<(), String> {
        let current = self
            .world
            .local_player_stand_state()
            .ok_or("Local player has no replicated stand state")?;
        self.account
            .send_stand_state(crate::world::stand::sit_or_stand(current))
            .map_err(|error| error.0)
    }

    fn halt_player_movement(&mut self) {
        self.player_movement.stop();
        self.scripted_movement.stop();
    }

    fn predict_player(
        &mut self,
        frame: MovementFrame,
        jump: bool,
        yaw: f32,
        delta: f32,
    ) -> Result<(), String> {
        use godot::prelude::*;
        let mut player = self
            .world
            .local_mover_node()
            .ok_or("Selected mover vanished during input")?;
        let current = player.get_position();
        let space = player
            .get_world_3d()
            .and_then(|world| world.get_direct_space_state())
            .ok_or("Local player has no physics space")?;
        let walls = |origin, direction, length| {
            crate::wmo::collision::wall_hit(&space, origin, direction, length)
        };
        let ground = crate::ground::TerrainGround {
            terrain: &self.terrain,
            walls: &walls,
            step_wall_blocked: &|from, to, top| {
                crate::wmo::step_clearance::step_wall_blocked(&space, from, to, top)
            },
            game_object_floor: &|feet, up_height| {
                crate::game_objects::floor_hit_with_up_height(&space, feet, up_height)
            },
        };
        let before = glam::Vec3::new(current.x, current.y, current.z);
        let support_before = self
            .movement_trace
            .enabled()
            .then(|| ground.trace_support(before))
            .flatten();
        let mut contacts = |from, to, step_delta| flight_tree_contact(&space, from, to, step_delta);
        let input_direction = frame.direction;
        let input_speed = frame.speed;
        let input_vertical = frame.vertical;
        let next = self.player_movement.predict(
            glam::Vec3::new(current.x, current.y, current.z),
            frame,
            jump,
            &ground,
            &mut contacts,
            delta,
        );
        if self.movement_trace.enabled() {
            let timestamp_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|error| format!("movement trace clock: {error}"))?
                .as_millis();
            self.movement_trace.push(crate::movement_trace::Frame {
                sequence: 0,
                timestamp_ms,
                before: before.to_array(),
                after: next.to_array(),
                input_direction,
                input_speed,
                unmodified_speed: self.player_movement.unmodified_speed(),
                speed_modifier: self.player_movement.speed_modifier,
                server_speed: self.player_movement.server_speed,
                reported_speed: self.player_movement.reported_speed,
                input_vertical,
                input_jump: jump,
                input_yaw: yaw,
                delta_seconds: delta,
                ground_rejection: self.player_movement.ground_rejection,
                support_before,
                support_after: ground.trace_support(next),
                vertical_velocity: self.player_movement.vertical_velocity,
                grounded: self.player_movement.grounded,
                falling: !self.player_movement.grounded
                    && self.player_movement.vertical_velocity < 0.0,
                pose_diagnostics: None,
                pose_diagnostics_missing: None,
            });
        }
        player.set_position(Vector3::new(next.x, next.y, next.z));
        // NPC visuals already carry the M2 alignment under their logical root.
        let root_yaw = if self.player_movement.vehicle.is_some() {
            yaw
        } else {
            yaw - std::f32::consts::FRAC_PI_2
        };
        player.set_rotation(Vector3::new(0.0, root_yaw, 0.0));
        if self.player_movement.take_takeoff_request() {
            self.cast_spell(SKYWARD_ASCENT)
                .map_err(|error| format!("Skyward Ascent takeoff: {error}"))?;
        }
        Ok(())
    }

    fn gameplay_input_allowed(&self) -> bool {
        self.account.session.screen == game_engine_session::SessionScreen::InWorld
            && self.account.session.gameplay_input_allowed()
    }

    pub(super) fn send_player_input(&mut self) -> Result<(), crate::frame_error::FrameError> {
        if !self.gameplay_input_allowed()
            || self.world.local_input_blocked()
            || !self.transport_ready()
            || self.teleport_ground.waiting()
            || self.world.local_player_epoch() != self.world.local_player_server_epoch()
        {
            return Ok(());
        }
        let (Some(yaw), Some(node), Some(epoch)) = (
            self.world.local_mover_facing(),
            self.world.local_mover_node(),
            self.world.local_player_epoch(),
        ) else {
            return Ok(());
        };
        let position = node.get_position();
        let position = glam::Vec3::new(position.x, position.y, position.z);
        let mut input = if self.game_menu_ui.is_some() || self.wild_pet_battle.view.state.is_some()
        {
            self.player_movement.stop_input(yaw, position, epoch)
        } else {
            self.player_movement.network_input(yaw, position, epoch)
        };
        let transport = self.transport_input_frame()?;
        let pending_drop = self
            .local_transport
            .as_ref()
            .is_some_and(|carrier| carrier.pending_disembark);
        let pending_board = self
            .local_transport
            .as_ref()
            .is_some_and(|carrier| carrier.pending_board);
        if input.is_none() && (pending_drop || pending_board) {
            input = Some(PlayerInput {
                direction: [0.0; 3],
                facing_yaw: yaw,
                jumping: false,
                running: self.player_movement.running,
                swimming: self.player_movement.swimming,
                flying: self.player_movement.flying,
                position: position.to_array(),
                epoch,
                transport: None,
            });
        }
        if let Some(mut input) = input {
            input.transport = transport;
            if pending_board {
                self.account.send_transport_board_ack(input)?;
                if let Some(carrier) = &mut self.local_transport {
                    carrier.pending_board = false;
                }
            } else {
                self.account.send_player_input(input)?;
            }
        }
        Ok(())
    }

    /// The local player's replicated `MovementSpeed`, as the aura speed multiplier, and
    /// whether its `PlayerMotion` lets it fly and skyride.
    fn adopt_server_speed(&mut self) {
        self.player_movement
            .adopt_vehicle(self.world.local_vehicle_movement());
        let Some(unit) = self
            .world
            .local_mover_id()
            .and_then(|id| self.replica.unit(id))
        else {
            return;
        };
        if let Some(speed) = unit.get::<MovementSpeed>() {
            self.player_movement.adopt_server_speed(speed.0);
        }
        self.player_movement.forced_forward = unit
            .get::<UnitFlags2>()
            .is_some_and(|flags| flags.0 & UnitFlags2::FORCE_MOVEMENT != 0);
        self.player_movement.feather_fall = unit
            .get::<shared::components::FeatherFall>()
            .is_some_and(|state| state.0);
        let motion = unit.get::<PlayerMotion>().copied().unwrap_or_default();
        self.player_movement
            .set_can_fly(motion.contains(PlayerMotion::CAN_FLY));
        self.player_movement
            .set_can_adv_fly(motion.contains(PlayerMotion::CAN_ADV_FLY));
    }
}

/// Contact removes inward momentum, never tangent velocity or additional energy.
fn apply_glider_contact(glider: &mut Glider, proposed: Vec3, corrected: Vec3) {
    let correction = corrected - proposed;
    let normal = correction.normalize_or_zero();
    let inward = -proposed.dot(normal);
    if inward <= 0.0 {
        return;
    }
    let resistance = correction.length() / inward;
    glider.velocity =
        game_engine_core::elastic_tree::deflect_motion(glider.velocity, normal, resistance);
}

fn flight_tree_contact(
    space: &godot::prelude::Gd<godot::classes::PhysicsDirectSpaceState3D>,
    from: Vec3,
    to: Vec3,
    delta: f32,
) -> Vec3 {
    use crate::terrain::tree_contact::{MOUNT_CONTACT_HEIGHT, MOUNT_CONTACT_RADIUS, move_airborne};
    let offset = Vec3::Y * MOUNT_CONTACT_HEIGHT;
    move_airborne(
        space,
        from + offset,
        to + offset,
        MOUNT_CONTACT_RADIUS,
        delta,
    ) - offset
}

/// The facing toward the map waypoint's next path node while walking to it.
fn follow_waypoint(
    path: &mut crate::waypoint_path::WaypointPath,
    waypoint: &mut Option<(f32, f32)>,
    world: &crate::world::WorldUnits,
    terrain: &crate::terrain::streaming::StreamedTerrain,
    manual_override: bool,
) -> Result<Option<f32>, String> {
    if waypoint.is_none() {
        path.clear();
        return Ok(None);
    }
    let player = world
        .local_player_node()
        .ok_or("Selected player vanished during input")?;
    let position = player.get_position();
    let space = player
        .get_world_3d()
        .and_then(|world| world.get_direct_space_state())
        .ok_or("Local player has no physics space")?;
    let walls = |origin, direction, length| {
        crate::wmo::collision::wall_hit(&space, origin, direction, length)
    };
    let ground = crate::ground::TerrainGround {
        terrain,
        walls: &walls,
        step_wall_blocked: &|from, to, top| {
            crate::wmo::step_clearance::step_wall_blocked(&space, from, to, top)
        },
        game_object_floor: &|feet, up_height| {
            crate::game_objects::floor_hit_with_up_height(&space, feet, up_height)
        },
    };
    Ok(path.follow(
        waypoint,
        Vec3::new(position.x, position.y, position.z),
        manual_override,
        terrain,
        &ground,
    ))
}

/// This frame's IPC scripted movement (Bevy `advance_scripted_movement`): manual
/// movement input cancels it; a step turns autorun off.
fn scripted_step(
    scripted: &mut ScriptedMovement,
    movement: &mut PlayerMovement,
    bindings: &InputBindingsData,
    input: &impl InputState,
    delta: f32,
) -> Option<ScriptedMovementStep> {
    if has_manual_movement_override(bindings, input) {
        scripted.stop();
        return None;
    }
    let step = scripted.next_step(delta)?;
    movement.autorun = false;
    Some(step)
}

#[cfg(test)]
mod tests {
    use super::{PlayerMovement, TELEPORT_GROUND_TIMEOUT, TeleportGroundWait, turn_animation_id};
    use crate::input::PhysicalInput;
    use game_engine_core::input_bindings_data::{
        BindingKey, BindingMouseButton, InputBindingsData,
    };
    use game_engine_core::movement_input_data::{MoveDirection, MovementIntent};
    use glam::Vec3;
    use shared::movement::{FLIGHT_SPEED, SWIM_SPEED, swim_top};

    use crate::ground::TerrainGround;
    use crate::terrain::streaming::StreamedTerrain;

    /// The Stockade entrance (`tdb_world_safe_locs` 3599), world space.
    const FEET: Vec3 = Vec3::new(56.682, -19.269, -0.624);

    #[test]
    fn teleport_wait_releases_on_resident_collision_or_timeout() {
        let mut wait = TeleportGroundWait::default();
        wait.start();
        assert!(!wait.finish_if_ready(false));
        assert!(wait.waiting());
        assert!(!wait.finish_if_ready(true));
        assert!(!wait.waiting());
        wait.started = Some(std::time::Instant::now() - TELEPORT_GROUND_TIMEOUT);
        assert!(wait.finish_if_ready(false));
        assert!(!wait.waiting());
    }

    #[test]
    fn teleport_clears_fall_velocity_and_old_movement() {
        let mut movement = PlayerMovement {
            vertical_velocity: -40.0,
            jumping: true,
            autorun: true,
            ..Default::default()
        };
        movement.intent.primary = MoveDirection::Forward;
        movement.reset_after_teleport();
        assert_eq!(movement.vertical_velocity, 0.0);
        assert!(!movement.jumping);
        assert!(!movement.autorun);
        assert_eq!(movement.intent.primary, MoveDirection::None);
    }

    /// A scripted step runs forward along the facing with no key held and reports it
    /// as forward running on the wire.
    #[test]
    fn scripted_forward_runs_along_the_facing_without_keys() {
        let mut movement = PlayerMovement::default();
        let input = PhysicalInput::default();
        let yaw = std::f32::consts::FRAC_PI_2;
        let frame = movement.resolve(&InputBindingsData::default(), &input, yaw, 0.0, true);
        assert!((frame.direction[0] - 1.0).abs() < 1e-6 && frame.direction[2].abs() < 1e-6);
        assert_eq!(frame.speed, 7.0);
        let packet = movement.network_input(yaw, FEET, 2).unwrap();
        assert!((packet.direction[0] - 1.0).abs() < 1e-6);
        assert_eq!(packet.facing_yaw, yaw);
        assert!(packet.running);
        movement.resolve(&InputBindingsData::default(), &input, yaw, 0.0, false);
        assert_eq!(
            movement.network_input(yaw, FEET, 2).unwrap().direction,
            [0.0; 3]
        );
    }

    #[test]
    fn toyfx62_forced_forward_ignores_backward_preserves_strafe_and_releases() {
        let mut movement = PlayerMovement {
            forced_forward: true,
            ..Default::default()
        };
        let bindings = InputBindingsData::default();
        let mut input = PhysicalInput::default();
        let frame = movement.resolve(&bindings, &input, 0.0, 0.0, false);
        assert_eq!(
            frame.direction,
            [0.0, 0.0, 1.0],
            "forced even without input"
        );
        input.set_key(BindingKey::KeyS, true);
        input.set_key(BindingKey::KeyD, true);
        let frame = movement.resolve(&bindings, &input, 0.0, 0.0, false);
        assert_eq!(frame.direction, [-1.0, 0.0, 1.0]);
        assert_eq!(movement.intent.primary, MoveDirection::Forward);
        assert_eq!(
            movement.network_input(0.0, FEET, 2).unwrap().direction,
            [
                -std::f32::consts::FRAC_1_SQRT_2,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2
            ]
        );
        input.set_mouse(BindingMouseButton::Left, true);
        input.set_mouse(BindingMouseButton::Right, true);
        input.set_key(BindingKey::KeyW, true);
        let frame = movement.resolve(&bindings, &input, 0.0, 0.0, false);
        assert_eq!(
            frame.direction,
            [-1.0, 0.0, 1.0],
            "forced forward axis is exactly one"
        );
        input.clear();
        movement.forced_forward = false;
        let frame = movement.resolve(&bindings, &input, 0.0, 0.0, false);
        assert_eq!(frame.direction, [0.0; 3]);
        assert_eq!(
            movement.network_input(0.0, FEET, 2).unwrap().direction,
            [0.0; 3]
        );
        input.set_key(BindingKey::KeyS, true);
        let frame = movement.resolve(&bindings, &input, 0.0, 0.0, false);
        assert_eq!(frame.direction, [0.0, 0.0, -1.0]);
        assert_eq!(movement.intent.primary, MoveDirection::Backward);
    }

    #[test]
    fn diagonal_prediction_preserves_speed_and_reports_both_axes() {
        let mut movement = PlayerMovement::default();
        let mut input = PhysicalInput::default();
        input.set_key(BindingKey::KeyW, true);
        input.set_key(BindingKey::KeyD, true);
        input.set_mouse(BindingMouseButton::Left, true);
        input.set_mouse(BindingMouseButton::Right, true);
        let frame = movement.resolve(&InputBindingsData::default(), &input, 0.0, 0.0, false);
        assert_eq!(frame.direction, [-1.0, 0.0, 2.0]);
        assert_eq!(frame.speed, 7.0);
        let packet = movement.network_input(0.0, FEET, 3).unwrap();
        let diagonal = std::f32::consts::FRAC_1_SQRT_2;
        assert_eq!(packet.direction, [-diagonal, 0.0, diagonal]);
        assert_eq!(packet.facing_yaw, 0.0);
        assert_eq!(packet.position, FEET.to_array());
        assert_eq!(
            movement.locomotion(packet.facing_yaw).model_yaw,
            -std::f32::consts::FRAC_PI_4
        );
        assert!(packet.running);
        assert!(!packet.jumping);
        assert!(!packet.swimming);
        input.clear();
        movement.resolve(&InputBindingsData::default(), &input, 0.0, 0.0, false);
        let stop = movement.network_input(0.0, FEET, 3).unwrap();
        assert_eq!(stop.direction, [0.0; 3]);
        assert!(movement.network_input(0.0, FEET, 3).is_none());
    }

    /// Releasing W reports exactly one stop: no direction, no jump, the final predicted
    /// position and the adopted epoch; idle frames after it send nothing.
    #[test]
    fn release_sends_exactly_one_stop_input_with_final_position_and_epoch() {
        let mut movement = PlayerMovement::default();
        let mut input = PhysicalInput::default();
        assert!(movement.network_input(0.0, FEET, 4).is_none());
        input.set_key(BindingKey::KeyW, true);
        movement.resolve(&InputBindingsData::default(), &input, 0.0, 0.0, false);
        let moving = movement.network_input(0.0, FEET, 4).unwrap();
        assert_eq!(moving.direction, [0.0, 0.0, 1.0]);
        input.clear();
        movement.resolve(&InputBindingsData::default(), &input, 0.0, 0.0, false);
        let last = FEET + Vec3::new(0.0, 0.0, 0.117);
        let stop = movement.network_input(0.0, last, 4).unwrap();
        assert_eq!(stop.direction, [0.0; 3]);
        assert!(!stop.jumping);
        assert!(stop.running);
        assert_eq!(stop.position, last.to_array());
        assert_eq!(stop.epoch, 4);
        for _ in 0..3 {
            movement.resolve(&InputBindingsData::default(), &input, 0.0, 0.0, false);
            assert!(movement.network_input(0.0, last, 4).is_none());
        }
    }

    /// A pre-teleport stop can be discarded by the server's epoch filter. After adopting
    /// the teleport, report stationary intent once under the new epoch.
    #[test]
    fn stationary_input_reports_again_after_teleport_epoch_changes() {
        let mut movement = PlayerMovement::default();
        let mut input = PhysicalInput::default();
        input.set_key(BindingKey::KeyW, true);
        movement.resolve(&InputBindingsData::default(), &input, 0.0, 0.0, false);
        assert!(movement.network_input(0.0, FEET, 4).is_some());
        movement.stop();
        assert!(movement.network_input(0.0, FEET, 4).is_some());
        let destination = FEET + Vec3::new(10.0, 0.0, 0.0);
        let stopped = movement.network_input(0.0, destination, 5).unwrap();
        assert_eq!(stopped.epoch, 5);
        assert_eq!(stopped.position, destination.to_array());
        assert_eq!(stopped.direction, [0.0; 3]);
        assert!(!stopped.jumping);
        assert!(movement.network_input(0.0, destination, 5).is_none());
    }

    /// A modal stops a running player: `stop_input` reports the stop once, and nothing
    /// while the player never moved.
    #[test]
    fn stop_input_reports_a_modal_stop_once() {
        let mut movement = PlayerMovement::default();
        assert!(movement.stop_input(0.0, FEET, 2).is_none());
        let mut input = PhysicalInput::default();
        input.set_key(BindingKey::KeyW, true);
        movement.resolve(&InputBindingsData::default(), &input, 0.0, 0.0, false);
        assert!(movement.network_input(0.0, FEET, 2).is_some());
        movement.stop();
        let stop = movement.stop_input(0.0, FEET, 2).unwrap();
        assert_eq!(stop.direction, [0.0; 3]);
        assert!(movement.stop_input(0.0, FEET, 2).is_none());
        assert!(movement.network_input(0.0, FEET, 2).is_none());
    }

    /// Turning in place reports the new facing once, with no movement; holding still
    /// at that facing reports nothing more.
    #[test]
    fn turning_in_place_reports_the_new_facing_once() {
        let mut movement = PlayerMovement::default();
        assert!(movement.network_input(0.0, FEET, 2).is_none());
        let turn = movement.network_input(1.25, FEET, 2).unwrap();
        assert_eq!((turn.direction, turn.facing_yaw), ([0.0; 3], 1.25));
        assert!(movement.network_input(1.25, FEET, 2).is_none());
    }

    fn resolve_speed(movement: &mut PlayerMovement, keys: &[BindingKey]) -> f32 {
        let mut input = PhysicalInput::default();
        for key in keys {
            input.set_key(*key, true);
        }
        movement
            .resolve(&InputBindingsData::default(), &input, 0.0, 0.0, false)
            .speed
    }

    /// The server replicates `MovementSpeed` = base × aura × direction for the input it
    /// applied. Running forward, 3.5 yd/s is a 50% snare; it then scales every speed.
    #[test]
    fn replicated_snare_scales_run_walk_backward_strafe_and_swim_speeds() {
        let mut movement = PlayerMovement::default();
        assert_eq!(resolve_speed(&mut movement, &[BindingKey::KeyW]), 7.0);
        movement.network_input(0.0, FEET, 1).unwrap();
        movement.adopt_server_speed(3.5);
        assert_eq!(resolve_speed(&mut movement, &[BindingKey::KeyW]), 3.5);
        assert!((resolve_speed(&mut movement, &[BindingKey::KeyS]) - 2.1).abs() < 1e-5);
        assert!((resolve_speed(&mut movement, &[BindingKey::KeyA]) - 2.8).abs() < 1e-5);
        movement.running = false;
        assert_eq!(resolve_speed(&mut movement, &[BindingKey::KeyW]), 1.25);
        movement.running = true;
        movement.swimming = true;
        let swim = resolve_speed(&mut movement, &[BindingKey::KeyW]);
        assert!(
            (swim - shared::movement::SWIM_SPEED * 0.5).abs() < 1e-5,
            "{swim}"
        );
    }

    #[test]
    fn vehicle_driver_uses_authored_gaits_turn_limit_and_no_strafe() {
        let mut movement = PlayerMovement::default();
        movement.adopt_vehicle(Some(shared::components::VehicleDriverMovement {
            flags: 1594726007,
            turn_speed: std::f32::consts::FRAC_PI_3,
            walk_speed: 3.0,
            run_speed: 0.98571 * 7.0,
        }));
        assert!((resolve_speed(&mut movement, &[BindingKey::KeyW]) - 6.89997).abs() < 0.00001);
        let packet = movement.network_input(0.0, FEET, 12).unwrap();
        assert_eq!(packet.epoch, 12);
        assert!(!packet.jumping && !packet.swimming && !packet.flying);
        movement.running = false;
        assert_eq!(resolve_speed(&mut movement, &[BindingKey::KeyW]), 3.0);
        assert!((resolve_speed(&mut movement, &[BindingKey::KeyS]) - 1.8).abs() < 0.00001);
        let mut keys = PhysicalInput::default();
        keys.set_key(BindingKey::KeyD, true);
        let frame = movement.resolve(&InputBindingsData::default(), &keys, 0.0, 0.0, false);
        assert_eq!(frame.direction, [0.0; 3]);
        assert_eq!(
            movement.network_input(0.0, FEET, 12).unwrap().direction,
            [0.0; 3]
        );
        let turn = movement.restrict_vehicle_yaw(0.0, 2.0, 0.1);
        assert!((turn - 0.104_719_76).abs() < 0.000001);
        let wrapped = movement.restrict_vehicle_yaw(3.12, -3.12, 0.1);
        assert!((wrapped - (std::f32::consts::TAU - 3.12)).abs() < 0.000001);
        movement.adopt_vehicle(None);
        movement.running = true;
        assert_eq!(resolve_speed(&mut movement, &[BindingKey::KeyW]), 7.0);
        assert_eq!(movement.restrict_vehicle_yaw(0.0, 2.0, 0.1), 2.0);
    }

    #[test]
    fn vehicle_boarding_and_exit_pair_speed_with_each_movers_last_gait() {
        let mut movement = PlayerMovement {
            running: false,
            ..Default::default()
        };
        assert_eq!(resolve_speed(&mut movement, &[BindingKey::KeyW]), 2.5);
        movement.network_input(0.0, FEET, 1).unwrap();
        let capabilities = shared::components::VehicleDriverMovement {
            flags: 1594726007,
            turn_speed: std::f32::consts::FRAC_PI_3,
            walk_speed: 3.0,
            run_speed: 0.98571 * 7.0,
        };
        movement.adopt_vehicle(Some(capabilities));
        // Boarding publishes the NPC run gait, regardless of the rider's walk toggle.
        movement.adopt_server_speed(capabilities.run_speed);
        assert_eq!(resolve_speed(&mut movement, &[BindingKey::KeyW]), 3.0);
        movement.running = true;
        movement.network_input(0.0, FEET, 2).unwrap();
        movement.adopt_vehicle(None);
        // The body still publishes its last pre-boarding walk gait, not the NPC run.
        movement.adopt_server_speed(2.5);
        assert_eq!(resolve_speed(&mut movement, &[BindingKey::KeyW]), 7.0);
    }

    /// Unsnared swimming uses the server's swim speed, not run speed.
    #[test]
    fn swimming_predicts_at_swim_speed() {
        let mut movement = PlayerMovement {
            swimming: true,
            ..Default::default()
        };
        let swim = resolve_speed(&mut movement, &[BindingKey::KeyW]);
        assert_eq!(swim, shared::movement::SWIM_SPEED);
        let back = resolve_speed(&mut movement, &[BindingKey::KeyS]);
        assert!(
            (back - shared::movement::SWIM_SPEED * 0.6).abs() < 1e-5,
            "{back}"
        );
    }

    /// The replicated speed pairs with the input it was computed for: backpedalling
    /// unsnared replicates 4.2 = 7 × 0.6, which is no snare; the same value for a forward
    /// input is a 40% snare. An unchanged value does not re-derive against a newer input.
    #[test]
    fn replicated_speed_is_read_against_the_newest_reported_input() {
        let mut movement = PlayerMovement::default();
        resolve_speed(&mut movement, &[BindingKey::KeyS]);
        movement.network_input(0.0, FEET, 1).unwrap();
        movement.adopt_server_speed(4.2);
        assert!((resolve_speed(&mut movement, &[BindingKey::KeyW]) - 7.0).abs() < 1e-5);
        movement.network_input(0.0, FEET, 1).unwrap();
        movement.adopt_server_speed(4.2);
        assert!((resolve_speed(&mut movement, &[BindingKey::KeyW]) - 7.0).abs() < 1e-5);
        movement.adopt_server_speed(4.9);
        assert!((resolve_speed(&mut movement, &[BindingKey::KeyW]) - 4.9).abs() < 1e-5);
    }

    /// A root replicates 0: the player predicts no movement.
    #[test]
    fn replicated_root_stops_prediction() {
        let mut movement = PlayerMovement::default();
        resolve_speed(&mut movement, &[BindingKey::KeyW]);
        movement.network_input(0.0, FEET, 1).unwrap();
        movement.adopt_server_speed(0.0);
        assert_eq!(resolve_speed(&mut movement, &[BindingKey::KeyW]), 0.0);
    }

    /// One second of W from the Stockade entrance under a 50% snare predicts 3.5 yd,
    /// what the server grants in that second.
    #[test]
    fn snared_run_predicts_the_server_distance() {
        let data_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let terrain = StreamedTerrain::new(data_root.clone());
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let yaw = std::f32::consts::FRAC_PI_2;
        let mut movement = PlayerMovement::default();
        let mut input = PhysicalInput::default();
        input.set_key(BindingKey::KeyW, true);
        movement.resolve(&InputBindingsData::default(), &input, yaw, 0.0, false);
        movement.network_input(yaw, FEET, 3).unwrap();
        movement.adopt_server_speed(3.5);
        let mut feet = FEET;
        for _ in 0..60 {
            let frame = movement.resolve(&InputBindingsData::default(), &input, yaw, 0.0, false);
            feet = movement.predict(feet, frame, false, &ground, &mut |_, to, _| to, 1.0 / 60.0);
        }
        let ran = (feet - FEET).length();
        assert!((ran - 3.5).abs() < 0.01, "{ran}");
    }

    /// W+D facing east for one second from the Stockade entrance predicts 7 yd along
    /// forward + right. The packet reports that position and both direction axes.
    #[test]
    fn strafe_run_reports_the_predicted_diagonal_position() {
        let data_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let terrain = StreamedTerrain::new(data_root.clone());
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let yaw = std::f32::consts::FRAC_PI_2;
        let mut movement = PlayerMovement::default();
        let mut input = PhysicalInput::default();
        input.set_key(BindingKey::KeyW, true);
        input.set_key(BindingKey::KeyD, true);
        let mut feet = FEET;
        for _ in 0..60 {
            let frame = movement.resolve(&InputBindingsData::default(), &input, yaw, 0.0, false);
            feet = movement.predict(feet, frame, false, &ground, &mut |_, to, _| to, 1.0 / 60.0);
        }
        let packet = movement.network_input(yaw, feet, 3).unwrap();
        assert_eq!(packet.position, feet.to_array());
        assert_eq!(packet.epoch, 3);
        let ran = feet - FEET;
        let diagonal = Vec3::new(1.0, 0.0, 1.0).normalize();
        assert!((ran.length() - 7.0).abs() < 0.01, "{ran}");
        assert!((ran.normalize() - diagonal).length() < 0.001, "{ran}");
        let wire = Vec3::from_array(packet.direction);
        assert!((wire - diagonal).length() < 1e-6, "{wire}");
    }

    #[test]
    fn turn_threshold_is_inclusive_for_both_directions() {
        assert_eq!(turn_animation_id(0.019), None);
        assert_eq!(turn_animation_id(0.02), Some(11));
        assert_eq!(turn_animation_id(-0.019), None);
        assert_eq!(turn_animation_id(-0.02), Some(12));
    }

    #[test]
    fn locomotion_unjumped_airborne_player_falls_and_lands_into_movement() {
        let mut movement = PlayerMovement {
            grounded: false,
            ..Default::default()
        };
        assert_eq!(movement.locomotion(0.0).animation_id, 40);
        movement.intent.primary = MoveDirection::Forward;
        assert_eq!(movement.locomotion(0.0).animation_id, 40);
        movement.grounded = true;
        assert_eq!(movement.locomotion(0.0).animation_id, 5);
        movement.grounded = false;
        movement.swimming = true;
        assert_eq!(movement.locomotion(0.0).animation_id, 42);
        movement.swimming = false;
        assert_eq!(movement.locomotion(0.0).animation_id, 40);
    }

    #[test]
    fn idle_turn_samples_consecutive_facing_without_hysteresis() {
        let mut movement = PlayerMovement::default();
        assert_eq!(movement.locomotion(0.0).animation_id, 0);
        assert_eq!(movement.locomotion(0.019).animation_id, 0);
        assert_eq!(movement.locomotion(0.040).animation_id, 11);
        assert_eq!(movement.locomotion(-0.080).animation_id, 12);
        assert_eq!(movement.locomotion(-0.080).animation_id, 0);
        assert_eq!(movement.locomotion(-0.101).animation_id, 12);
    }

    #[test]
    fn idle_turn_normalizes_wraparound_and_ignores_subthreshold_motion() {
        let mut movement = PlayerMovement::default();
        let pi = std::f32::consts::PI;
        assert_eq!(movement.locomotion(pi - 0.01).animation_id, 0);
        assert_eq!(movement.locomotion(-pi + 0.02).animation_id, 11);
        assert_eq!(movement.locomotion(pi - 0.01).animation_id, 12);
        assert_eq!(movement.locomotion(pi - 0.005).animation_id, 0);
    }

    #[test]
    fn ineligible_frames_advance_facing_without_selecting_turn() {
        let mut movement = PlayerMovement::default();
        assert_eq!(movement.locomotion(0.0).animation_id, 0);
        movement.intent.primary = MoveDirection::Forward;
        assert_eq!(movement.locomotion(0.5).animation_id, 5);
        movement.intent.primary = MoveDirection::None;
        assert_eq!(movement.locomotion(0.5).animation_id, 0);
        movement.jumping = true;
        assert_eq!(movement.locomotion(1.0).animation_id, 0);
        movement.jumping = false;
        assert_eq!(movement.locomotion(1.0).animation_id, 0);
        movement.swimming = true;
        assert_eq!(movement.locomotion(1.5).animation_id, 41);
        movement.swimming = false;
        assert_eq!(movement.locomotion(1.5).animation_id, 0);
    }

    #[test]
    fn an_unjumped_fall_keeps_reporting_height_after_direction_is_released() {
        let mut movement = PlayerMovement {
            intent: MovementIntent::from_axes(true, false, false, false),
            vertical_velocity: -1.0,
            grounded: false,
            ..Default::default()
        };
        assert!(movement.network_input(0.0, FEET, 3).is_some());
        movement.intent.primary = MoveDirection::None;
        for drop in [0.1, 0.2] {
            let feet = FEET - Vec3::Y * drop;
            let report = movement.network_input(0.0, feet, 3).expect("fall report");
            assert_eq!(report.position, feet.to_array());
            assert_eq!(report.direction, [0.0; 3]);
            assert!(!report.jumping);
        }
        movement.grounded = true;
        movement.vertical_velocity = 0.0;
        assert!(movement.network_input(0.0, FEET, 3).is_some());
        assert!(movement.network_input(0.0, FEET, 3).is_none());
    }

    #[test]
    fn stopping_movement_clears_autorun_direction_and_jump_but_keeps_run_preference() {
        let mut movement = PlayerMovement {
            running: false,
            autorun: true,
            jumping: true,
            ..Default::default()
        };
        movement.resolve(
            &InputBindingsData::default(),
            &PhysicalInput::default(),
            0.0,
            0.0,
            false,
        );
        assert!(movement.network_input(0.0, FEET, 3).is_some());
        movement.stop();
        assert!(!movement.running);
        assert!(!movement.autorun);
        assert!(!movement.jumping);
        assert!(movement.network_input(0.0, FEET, 3).unwrap().direction == [0.0; 3]);
        assert!(movement.network_input(0.0, FEET, 3).is_none());
    }

    /// Cached `azeroth_32_48` at the swimming fixture's X=-8558 line: dry shore at Z522,
    /// water standing at least 3.76 yd deep over the seabed at Z500.
    const SHORE: Vec3 = Vec3::new(-8558.0, 144.960_08, 522.0);
    const DEEP_Z: f32 = 500.0;
    const WATER: f32 = 143.988_92;
    const DT: f32 = 1.0 / 60.0;
    /// Facing -Z (toward deep water): forward is `(sin yaw, 0, cos yaw)`.
    const INTO_WATER: f32 = std::f32::consts::PI;

    fn swimming_terrain() -> StreamedTerrain {
        let data_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut terrain = StreamedTerrain::new(data_root.clone());
        terrain.request_map("azeroth".into(), (32, 48)).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !terrain.parsed_tiles.contains_key(&(32, 48)) {
            terrain.poll().expect("terrain worker alive");
            assert!(
                std::time::Instant::now() < deadline,
                "azeroth_32_48 timed out: {:?}",
                terrain.state().map_error
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        terrain
    }

    #[test]
    fn jump_contact_reports_landing_in_the_same_frame() {
        let terrain = swimming_terrain();
        let floor = terrain.height_at(SHORE.x, SHORE.z).expect("shore height");
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let mut movement = PlayerMovement {
            grounded: false,
            jumping: true,
            vertical_velocity: -3.0,
            reported_motion: true,
            ..Default::default()
        };
        let frame = super::MovementFrame {
            direction: [0.0; 3],
            speed: 0.0,
            vertical: 0.0,
        };
        let feet = movement.predict(
            Vec3::new(SHORE.x, floor + 0.02, SHORE.z),
            frame,
            false,
            &ground,
            &mut |_, to, _| to,
            DT,
        );
        assert!((feet.y - floor).abs() < 0.001);
        assert!(movement.grounded);
        assert!(!movement.jumping);
        assert!(!movement.network_input(0.0, feet, 1).unwrap().jumping);
    }

    /// Hold `input` for `frames` frames at `yaw` and camera `pitch`.
    fn hold(
        movement: &mut PlayerMovement,
        ground: &TerrainGround<'_>,
        input: &PhysicalInput,
        feet: Vec3,
        view: (f32, f32),
        frames: usize,
    ) -> Vec3 {
        hold_at(movement, ground, input, feet, view, frames, DT)
    }

    fn hold_at(
        movement: &mut PlayerMovement,
        ground: &TerrainGround<'_>,
        input: &PhysicalInput,
        mut feet: Vec3,
        (yaw, pitch): (f32, f32),
        frames: usize,
        dt: f32,
    ) -> Vec3 {
        for _ in 0..frames {
            let frame = movement.resolve(&InputBindingsData::default(), input, yaw, pitch, false);
            feet = movement.predict(feet, frame, false, ground, &mut |_, to, _| to, dt);
        }
        feet
    }

    fn seabed(terrain: &StreamedTerrain) -> Vec3 {
        let y = terrain.height_at(SHORE.x, DEEP_Z).expect("seabed height");
        assert!(WATER - y > 3.0, "fixture water too shallow: {y}");
        Vec3::new(SHORE.x, y, DEEP_Z)
    }

    /// Retail `JUMP` runs `JumpOrAscendStart`, `SITORSTAND` `SitStandOrDescendStart`
    /// (Bindings_Standard.xml): in water Space ascends and X descends at swim speed. The
    /// swimmer floats with its feet `SWIM_DEPTH` under the surface and rises no higher.
    #[test]
    fn space_ascends_to_the_surface_and_x_descends_to_the_seabed() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let bed = seabed(&terrain);
        let top = swim_top(WATER);
        let mut movement = PlayerMovement::default();
        let mut input = PhysicalInput::default();
        let idle = hold(&mut movement, &ground, &input, bed, (INTO_WATER, 0.0), 30);
        assert!(movement.swimming);
        assert!((idle - bed).length() < 1e-4, "seabed idle drifted: {idle}");

        input.set_key(BindingKey::Space, true);
        let rising = hold(&mut movement, &ground, &input, idle, (INTO_WATER, 0.0), 12);
        let rate = (rising.y - idle.y) / (12.0 * DT);
        assert!((rate - SWIM_SPEED).abs() < 0.01, "ascend rate {rate}");
        let packet = movement
            .network_input(INTO_WATER, rising, 4)
            .expect("ascend input");
        assert!(packet.swimming && !packet.jumping, "{packet:?}");
        assert_eq!(packet.position, rising.to_array());
        assert_eq!(packet.direction, [0.0; 3]);
        let surfaced = hold(
            &mut movement,
            &ground,
            &input,
            rising,
            (INTO_WATER, 0.0),
            120,
        );
        assert!(
            (surfaced.y - top).abs() < 1e-3,
            "not bobbing at the surface: {surfaced}"
        );
        assert!(movement.swimming && !movement.jumping);
        assert_eq!((surfaced.x, surfaced.z), (bed.x, bed.z));
        // Reaching the surface ends the vertical motion: exactly one stop, then quiet
        // while Space stays held there.
        let stop = movement
            .network_input(INTO_WATER, surfaced, 4)
            .expect("one stop at the surface");
        assert_eq!(stop.direction, [0.0; 3]);
        assert_eq!(stop.position, surfaced.to_array());
        assert!(stop.swimming && !stop.jumping);
        assert!(
            movement.network_input(INTO_WATER, surfaced, 4).is_none(),
            "Space held at the surface moves nothing and sends nothing"
        );

        input.set_key(BindingKey::Space, false);
        let floating = hold(
            &mut movement,
            &ground,
            &input,
            surfaced,
            (INTO_WATER, 0.0),
            60,
        );
        assert!(
            (floating - surfaced).length() < 1e-4,
            "surface idle drifted: {floating}"
        );
        assert!(movement.network_input(INTO_WATER, floating, 4).is_none());

        input.set_key(BindingKey::KeyX, true);
        let sinking = hold(
            &mut movement,
            &ground,
            &input,
            floating,
            (INTO_WATER, 0.0),
            12,
        );
        let rate = (floating.y - sinking.y) / (12.0 * DT);
        assert!((rate - SWIM_SPEED).abs() < 0.01, "descend rate {rate}");
        let descent = movement.network_input(INTO_WATER, sinking, 4).unwrap();
        assert_eq!(descent.position, sinking.to_array());
        // Releasing X mid-water sends exactly one stop.
        input.set_key(BindingKey::KeyX, false);
        let paused = hold(
            &mut movement,
            &ground,
            &input,
            sinking,
            (INTO_WATER, 0.0),
            1,
        );
        assert_eq!(paused, sinking, "released X kept sinking");
        let stop = movement.network_input(INTO_WATER, paused, 4).unwrap();
        assert_eq!(stop.direction, [0.0; 3]);
        assert!(movement.network_input(INTO_WATER, paused, 4).is_none());
        input.set_key(BindingKey::KeyX, true);
        let sunk = hold(
            &mut movement,
            &ground,
            &input,
            sinking,
            (INTO_WATER, 0.0),
            120,
        );
        assert!(
            (sunk.y - bed.y).abs() < 1e-3,
            "did not reach the seabed: {sunk}"
        );
        assert!(movement.swimming);

        input.set_key(BindingKey::KeyX, false);
        input.set_key(BindingKey::Space, true);
        input.set_key(BindingKey::KeyX, true);
        let both = hold(&mut movement, &ground, &input, sunk, (INTO_WATER, 0.0), 30);
        assert!(
            (both - sunk).length() < 1e-4,
            "Space+X should cancel: {both}"
        );
    }

    /// Vertical swim speed carries the server's aura modifier: half speed ascends at
    /// half `SWIM_SPEED`, a root (replicated speed 0) holds the swimmer in place.
    #[test]
    fn vertical_swim_speed_follows_the_server_speed_modifier() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let bed = seabed(&terrain);
        let mut movement = PlayerMovement::default();
        let mut input = PhysicalInput::default();
        let idle = hold(&mut movement, &ground, &input, bed, (INTO_WATER, 0.0), 1);
        input.set_key(BindingKey::Space, true);
        let rising = hold(&mut movement, &ground, &input, idle, (INTO_WATER, 0.0), 1);
        movement.network_input(INTO_WATER, rising, 4).unwrap();
        movement.adopt_server_speed(SWIM_SPEED / 2.0);
        let slowed = hold(
            &mut movement,
            &ground,
            &input,
            rising,
            (INTO_WATER, 0.0),
            12,
        );
        let rate = (slowed.y - rising.y) / (12.0 * DT);
        assert!(
            (rate - SWIM_SPEED / 2.0).abs() < 0.01,
            "slowed ascend {rate}"
        );
        movement.network_input(INTO_WATER, slowed, 4).unwrap();
        movement.adopt_server_speed(0.0);
        let rooted = hold(
            &mut movement,
            &ground,
            &input,
            slowed,
            (INTO_WATER, 0.0),
            12,
        );
        assert_eq!(rooted, slowed, "rooted swimmer ascended");
    }

    /// Walking off the shore turns into swimming where the water reaches `SWIM_DEPTH` over
    /// the feet; from there the swimmer stays at the surface over deeper water, at the
    /// swim speed the server grants (`input.swimming` → `SWIM_SPEED`).
    #[test]
    fn walking_into_deep_water_floats_at_the_surface_at_swim_speed() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let top = swim_top(WATER);
        let mut movement = PlayerMovement::default();
        let mut input = PhysicalInput::default();
        input.set_key(BindingKey::KeyW, true);
        let mut feet = SHORE;
        let mut frames = 0;
        while feet.z > DEEP_Z + 2.0 {
            feet = hold(&mut movement, &ground, &input, feet, (INTO_WATER, 0.0), 1);
            frames += 1;
            assert!(frames < 600, "never reached deep water: {feet}");
        }
        assert!(movement.swimming);
        // Wading turns into swimming at the floating height: no per-frame overshoot below
        // the surface, so Space there moves nothing and sends nothing.
        assert!(
            (feet.y - top).abs() < 1e-4,
            "not floating at the surface: {feet}"
        );
        input.set_key(BindingKey::KeyW, false);
        input.set_key(BindingKey::Space, true);
        let held = hold(&mut movement, &ground, &input, feet, (INTO_WATER, 0.0), 10);
        assert_eq!(held, feet, "Space at the surface moved the swimmer");
        assert!(movement.network_input(INTO_WATER, held, 4).is_none());
        input.set_key(BindingKey::Space, false);
        input.set_key(BindingKey::KeyW, true);
        let start = feet;
        let swum = hold(&mut movement, &ground, &input, start, (INTO_WATER, 0.0), 30);
        let speed = (start.z - swum.z) / (30.0 * DT);
        assert!((speed - SWIM_SPEED).abs() < 0.01, "swim speed {speed}");
        assert!((swum.y - top).abs() < 0.02, "left the surface: {swum}");
        let packet = movement.network_input(INTO_WATER, swum, 4).unwrap();
        assert!(packet.swimming && !packet.jumping);

        // Back to the shore: the rising seabed lifts the swimmer onto it, and it walks.
        input.set_key(BindingKey::KeyW, false);
        input.set_key(BindingKey::KeyS, true);
        let mut feet = swum;
        let mut frames = 0;
        while feet.z < SHORE.z {
            feet = hold(&mut movement, &ground, &input, feet, (INTO_WATER, 0.0), 1);
            frames += 1;
            assert!(frames < 1200, "never returned to the shore: {feet}");
        }
        assert!(!movement.swimming);
        let shore = terrain.height_at(feet.x, feet.z).unwrap();
        assert!(
            (feet.y - shore).abs() < 0.05,
            "not walking on the shore: {feet}"
        );
    }

    /// At 20 fps a frame wades 0.35 yd, far enough for the seabed to drop past the swim
    /// threshold: the swimmer still starts at the floating height, and Space there is quiet.
    #[test]
    fn slow_frames_wade_in_to_the_floating_height() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let top = swim_top(WATER);
        let mut movement = PlayerMovement::default();
        let mut input = PhysicalInput::default();
        input.set_key(BindingKey::KeyW, true);
        let mut feet = SHORE;
        let mut frames = 0;
        while !movement.swimming {
            feet = hold_at(
                &mut movement,
                &ground,
                &input,
                feet,
                (INTO_WATER, 0.0),
                1,
                0.05,
            );
            frames += 1;
            assert!(frames < 200, "never started swimming: {feet}");
        }
        assert!(
            (top..top + 0.02).contains(&feet.y),
            "not wading in at the floating height: {feet}"
        );
        input.set_key(BindingKey::KeyW, false);
        input.set_key(BindingKey::Space, true);
        let held = hold_at(
            &mut movement,
            &ground,
            &input,
            feet,
            (INTO_WATER, 0.0),
            10,
            0.05,
        );
        assert_eq!(held, feet, "Space at the surface moved the swimmer");
        assert!(movement.network_input(INTO_WATER, held, 4).is_none());
    }

    /// Mouse-steered (right button) forward swimming follows the camera pitch; strafing
    /// and keyboard-only forward stay level.
    #[test]
    fn mouse_steered_forward_swim_follows_camera_pitch() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let top = swim_top(WATER);
        let start = Vec3::new(SHORE.x, top - 1.0, DEEP_Z);
        let pitch = -0.5_f32;
        let mut movement = PlayerMovement {
            swimming: true,
            ..Default::default()
        };
        let mut input = PhysicalInput::default();
        input.set_key(BindingKey::KeyW, true);
        let level = hold(
            &mut movement,
            &ground,
            &input,
            start,
            (INTO_WATER, pitch),
            30,
        );
        assert!(
            (level.y - start.y).abs() < 1e-4,
            "keyboard forward pitched: {level}"
        );
        input.set_mouse(BindingMouseButton::Right, true);
        let dove = hold(
            &mut movement,
            &ground,
            &input,
            level,
            (INTO_WATER, pitch),
            30,
        );
        let travel = SWIM_SPEED * 30.0 * DT;
        assert!(
            (level.y - dove.y - travel * 0.5_f32.sin()).abs() < 0.01,
            "dive depth {}",
            level.y - dove.y
        );
        assert!(
            (level.z - dove.z - travel * 0.5_f32.cos()).abs() < 0.01,
            "dive run {}",
            level.z - dove.z
        );
        input.set_key(BindingKey::KeyW, false);
        input.set_key(BindingKey::KeyA, true);
        let strafed = hold(
            &mut movement,
            &ground,
            &input,
            dove,
            (INTO_WATER, pitch),
            30,
        );
        assert!(
            (strafed.y - dove.y).abs() < 1e-4,
            "strafe pitched: {strafed}"
        );
    }

    /// The server grants a swimmer `SWIM_SPEED` × its aura modifier of vertical travel
    /// (game-server `move_toward_reported`), so a mouse-steered climb or dive with Space or
    /// X held changes height no faster than that; the forward part is unchanged.
    #[test]
    fn pitched_swim_with_ascend_or_descend_changes_height_at_most_at_swim_speed() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let bed = seabed(&terrain);
        let pitch = 0.5_f32;
        let mut movement = PlayerMovement::default();
        let mut input = PhysicalInput::default();
        let start = hold(&mut movement, &ground, &input, bed, (INTO_WATER, pitch), 1);
        assert!(movement.swimming);
        input.set_key(BindingKey::KeyW, true);
        input.set_mouse(BindingMouseButton::Right, true);
        input.set_key(BindingKey::Space, true);
        let climbed = hold(
            &mut movement,
            &ground,
            &input,
            start,
            (INTO_WATER, pitch),
            24,
        );
        let seconds = 24.0 * DT;
        let rate = (climbed.y - start.y) / seconds;
        assert!((rate - SWIM_SPEED).abs() < 0.01, "climb rate {rate}");
        let run = (start.z - climbed.z) / seconds;
        assert!(
            (run - SWIM_SPEED * pitch.cos()).abs() < 0.01,
            "climb run {run}"
        );
        let report = movement.network_input(INTO_WATER, climbed, 4).unwrap();
        assert_eq!(report.position, climbed.to_array());

        input.set_key(BindingKey::Space, false);
        input.set_key(BindingKey::KeyX, true);
        let dove = hold(
            &mut movement,
            &ground,
            &input,
            climbed,
            (INTO_WATER, -pitch),
            12,
        );
        let rate = (climbed.y - dove.y) / (12.0 * DT);
        assert!((rate - SWIM_SPEED).abs() < 0.01, "dive rate {rate}");
    }

    /// Inland from `SHORE` (yaw 0 faces +Z, away from the lake).
    const INLAND: f32 = 0.0;

    fn ground_y(terrain: &StreamedTerrain, feet: Vec3) -> f32 {
        terrain.height_at(feet.x, feet.z).expect("ground height")
    }

    /// Press Space once on the ground (`JumpOrAscendStart` jumps), then hold it: in the air
    /// a player who can fly takes off and climbs at `FLIGHT_SPEED`.
    fn take_off(
        movement: &mut PlayerMovement,
        ground: &TerrainGround<'_>,
        input: &mut PhysicalInput,
        feet: Vec3,
    ) -> Vec3 {
        input.set_key(BindingKey::Space, true);
        let frame = movement.resolve(&InputBindingsData::default(), input, INLAND, 0.0, false);
        let feet = movement.predict(feet, frame, true, ground, &mut |_, to, _| to, DT);
        assert!(movement.jumping && !movement.flying);
        let mut feet = feet;
        for _ in 0..30 {
            feet = hold(movement, ground, input, feet, (INLAND, 0.0), 1);
            // A skyrider's takeoff flies on its Skyward Ascent `SpellGo`.
            if movement.take_takeoff_request() {
                assert!(movement.skyriding_spell(shared::skyriding::SKYWARD_ASCENT));
            }
            if movement.flying {
                return feet;
            }
        }
        panic!("never took off: {feet}");
    }

    /// A skyrider's Space in the air asks for Skyward Ascent once and keeps falling: no
    /// `SpellGo` (no charge left) lands it back on the ground. The `SpellGo` launches it
    /// straight up at `LAUNCH_SPEED` with its run.
    #[test]
    fn a_skyriding_takeoff_waits_for_the_skyward_ascent_spell_go() {
        use shared::skyriding::{LAUNCH_SPEED, SKYWARD_ASCENT};
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let mut movement = PlayerMovement::default();
        movement.set_can_fly(true);
        movement.set_can_adv_fly(true);
        let mut input = PhysicalInput::default();
        input.set_key(BindingKey::Space, true);
        let frame = movement.resolve(&InputBindingsData::default(), &input, INLAND, 0.0, false);
        let mut feet = movement.predict(SHORE, frame, true, &ground, &mut |_, to, _| to, DT);
        let mut requests = 0;
        for _ in 0..90 {
            feet = hold(&mut movement, &ground, &input, feet, (INLAND, 0.0), 1);
            requests += usize::from(movement.take_takeoff_request());
        }
        assert_eq!(requests, 1);
        assert!(!movement.flying && movement.glider.is_none());
        assert!((feet.y - ground_y(&terrain, feet)).abs() < 0.06, "{feet}");

        input.set_key(BindingKey::Space, false);
        feet = hold(&mut movement, &ground, &input, feet, (INLAND, 0.0), 30);
        input.set_key(BindingKey::Space, true);
        let frame = movement.resolve(&InputBindingsData::default(), &input, INLAND, 0.0, false);
        feet = movement.predict(feet, frame, true, &ground, &mut |_, to, _| to, DT);
        while !movement.take_takeoff_request() {
            feet = hold(&mut movement, &ground, &input, feet, (INLAND, 0.0), 1);
            assert!(!movement.flying);
        }
        assert!(movement.skyriding_spell(SKYWARD_ASCENT));
        let glider = movement.glider.expect("launched");
        assert!(movement.flying);
        assert_eq!(glider.velocity.y, LAUNCH_SPEED);
    }

    /// Retail `JUMP` (`JumpOrAscendStart`) and `SITORSTAND` (`SitStandOrDescendStart`),
    /// Bindings_Standard.xml:53-65: with a flying mount held Space jumps, takes off and
    /// climbs at flight speed, a released Space hovers without gravity, held X descends
    /// at flight speed and touching the ground lands.
    #[test]
    fn a_flying_mount_takes_off_with_space_hovers_and_lands_with_x() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let mut movement = PlayerMovement::default();
        movement.set_can_fly(true);
        let mut input = PhysicalInput::default();
        let airborne = take_off(&mut movement, &ground, &mut input, SHORE);

        let climbed = hold(&mut movement, &ground, &input, airborne, (INLAND, 0.0), 60);
        let rate = (climbed.y - airborne.y) / (60.0 * DT);
        assert!((rate - FLIGHT_SPEED).abs() < 0.01, "climb rate {rate}");
        assert_eq!((climbed.x, climbed.z), (airborne.x, airborne.z));
        let packet = movement
            .network_input(INLAND, climbed, 1)
            .expect("climb input");
        assert!(
            packet.flying && !packet.jumping && !packet.swimming,
            "{packet:?}"
        );
        assert_eq!(packet.position, climbed.to_array());

        input.set_key(BindingKey::Space, false);
        let hovering = hold(&mut movement, &ground, &input, climbed, (INLAND, 0.0), 120);
        assert_eq!(hovering, climbed, "a flyer has no gravity");
        assert!(movement.flying);
        let stop = movement
            .network_input(INLAND, hovering, 1)
            .expect("one stop");
        assert!(stop.flying);
        assert!(movement.network_input(INLAND, hovering, 1).is_none());

        input.set_key(BindingKey::KeyX, true);
        let descending = hold(&mut movement, &ground, &input, hovering, (INLAND, 0.0), 12);
        let rate = (hovering.y - descending.y) / (12.0 * DT);
        assert!((rate - FLIGHT_SPEED).abs() < 0.01, "descend rate {rate}");
        // Each frame reports as the client loop does: the touchdown frame sends the one
        // stop that tells the server the flight ended on the ground.
        let mut landed = descending;
        let mut last = None;
        for _ in 0..300 {
            landed = hold(&mut movement, &ground, &input, landed, (INLAND, 0.0), 1);
            last = movement.network_input(INLAND, landed, 1).or(last);
            if !movement.flying {
                break;
            }
        }
        assert!(!movement.flying, "never landed: {landed}");
        assert!(
            (landed.y - ground_y(&terrain, landed)).abs() < 0.06,
            "{landed}"
        );
        let touchdown = last.expect("landing input");
        assert!(!touchdown.flying);
        assert_eq!(touchdown.position, landed.to_array());
    }

    #[test]
    fn tree_contact_deflects_flight_and_reports_corrected_position_without_losing_steering() {
        use game_engine_core::elastic_tree::{Capsule, deflect_motion, sweep_capsule};
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let mut movement = PlayerMovement::default();
        movement.set_can_fly(true);
        let mut input = PhysicalInput::default();
        let airborne = take_off(&mut movement, &ground, &mut input, SHORE);
        let high = hold(&mut movement, &ground, &input, airborne, (INLAND, 0.0), 120);
        input.set_key(BindingKey::Space, false);
        input.set_key(BindingKey::KeyW, true);
        let trunk_center = high + Vec3::new(-1.6, 0.0, 2.0);
        let trunk = Capsule {
            start: (trunk_center - Vec3::Y * 4.0).to_array(),
            end: (trunk_center + Vec3::Y * 4.0).to_array(),
            radius: 0.5,
        };
        let mut contacts = |from: Vec3, to: Vec3, _: f32| {
            let Some(hit) = sweep_capsule(from, to, 1.25, &trunk) else {
                return to;
            };
            let motion = to - from;
            from + motion * hit.fraction
                + deflect_motion(motion * (1.0 - hit.fraction), hit.normal, 1.0)
        };
        let mut position = high;
        for _ in 0..60 {
            let frame = movement.resolve(&InputBindingsData::default(), &input, INLAND, 0.0, false);
            position = movement.predict(position, frame, false, &ground, &mut contacts, DT);
        }
        let outside_trunk = trunk_center.x + trunk.radius + 1.25;
        assert!(
            position.x >= outside_trunk,
            "flight did not slide clear of trunk: {position}, required x >= {outside_trunk}"
        );
        assert!(
            position.z > high.z + 2.0,
            "tangential motion stopped: {position}"
        );
        assert!(movement.flying, "tree contact ended flight");
        assert!((position.y - high.y).abs() < 0.01);
        let packet = movement
            .network_input(INLAND, position, 1)
            .expect("moving flight input");
        assert!(packet.flying);
        assert_eq!(packet.position, position.to_array());
        input.set_key(BindingKey::KeyW, false);
        input.set_key(BindingKey::KeyS, true);
        let frame = movement.resolve(&InputBindingsData::default(), &input, INLAND, 0.0, false);
        let reversed = movement.predict(position, frame, false, &ground, &mut contacts, DT);
        assert!(
            reversed.z < position.z,
            "contact removed steering: {reversed}"
        );
    }

    /// Mouse-steered forward flight follows the camera pitch (`MOVEANDSTEER`); keyboard
    /// forward flies level.
    #[test]
    fn mouse_steered_forward_flight_follows_camera_pitch() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let mut movement = PlayerMovement::default();
        movement.set_can_fly(true);
        let mut input = PhysicalInput::default();
        let airborne = take_off(&mut movement, &ground, &mut input, SHORE);
        let high = hold(&mut movement, &ground, &input, airborne, (INLAND, 0.0), 120);
        input.set_key(BindingKey::Space, false);
        input.set_key(BindingKey::KeyW, true);
        let pitch = 0.5_f32;
        let level = hold(&mut movement, &ground, &input, high, (INLAND, pitch), 30);
        assert!(
            (level.y - high.y).abs() < 1e-4,
            "keyboard forward pitched: {level}"
        );
        let travel = FLIGHT_SPEED * 30.0 * DT;
        assert!(
            (level.z - high.z - travel).abs() < 0.01,
            "{}",
            level.z - high.z
        );

        input.set_mouse(BindingMouseButton::Right, true);
        let climbed = hold(&mut movement, &ground, &input, level, (INLAND, pitch), 30);
        assert!(
            (climbed.y - level.y - travel * pitch.sin()).abs() < 0.01,
            "climb {}",
            climbed.y - level.y
        );
        assert!(
            (climbed.z - level.z - travel * pitch.cos()).abs() < 0.01,
            "run {}",
            climbed.z - level.z
        );
    }

    /// Losing `CAN_FLY` in the air (dismounted) ends the flight and the player falls to
    /// the ground.
    #[test]
    fn losing_can_fly_in_the_air_falls_to_the_ground() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let mut movement = PlayerMovement::default();
        movement.set_can_fly(true);
        let mut input = PhysicalInput::default();
        let airborne = take_off(&mut movement, &ground, &mut input, SHORE);
        let high = hold(&mut movement, &ground, &input, airborne, (INLAND, 0.0), 60);
        input.set_key(BindingKey::Space, false);
        movement.set_can_fly(false);
        assert!(!movement.flying);
        let fallen = hold(&mut movement, &ground, &input, high, (INLAND, 0.0), 180);
        assert!(
            (fallen.y - ground_y(&terrain, fallen)).abs() < 0.06,
            "{fallen}"
        );
    }

    /// Inland along the shore (−X, a little +Z): the glide stays inside the loaded tile,
    /// whose +Z edge lies 11 yards past `SHORE`.
    const ALONG_SHORE: f32 = -1.2;

    #[test]
    fn skyriding_tree_contact_preserves_tangential_travel_and_changes_momentum() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let start = SHORE + Vec3::Y * 50.0;
        let wall_x = start.x + 0.25;
        let mut movement = PlayerMovement::default();
        movement.set_can_fly(true);
        movement.set_can_adv_fly(true);
        movement.flying = true;
        movement.glider = Some(shared::skyriding::Glider {
            velocity: Vec3::new(10.0, 0.0, 12.0),
            pitch: 0.0,
            gliding: true,
            halt_secs: 0.0,
        });
        let mut contacts = |_: Vec3, to: Vec3, _: f32| to.with_x(to.x.min(wall_x));
        let mut position = start;
        for _ in 0..60 {
            let frame = super::MovementFrame {
                direction: [0.0, 0.0, 1.0],
                speed: 12.0,
                vertical: 0.0,
            };
            position = movement.predict(position, frame, false, &ground, &mut contacts, DT);
        }
        assert!(
            position.x <= wall_x + 0.001,
            "skyride passed trunk: {position}"
        );
        assert!(
            position.z > start.z + 1.0,
            "tangential momentum stopped: {position}"
        );
        assert!(movement.flying);
        assert!(movement.glider.expect("airborne glider").velocity.x.abs() < 0.1);
        let reported = movement
            .network_input(INLAND, position, 1)
            .expect("skyride input");
        assert!(reported.flying);
        assert_eq!(reported.position, position.to_array());
    }

    /// The skyriding mount's speed over the last frame of `feet` → `next`.
    fn frame_speed(feet: Vec3, next: Vec3) -> f32 {
        feet.distance(next) / DT
    }

    /// A skyriding mount (`CAN_ADV_FLY`) takes off like a flying one (Space jumps, Space in
    /// the air), but launches at 31.5 yd/s and rises ballistically, 31.5² / (2 × (19.29 +
    /// 1.5)) = 23.9 yards, with no climb held; then it glides, a mouse-steered dive builds
    /// speed past the steady flight speed and coming down onto the ground lands.
    #[test]
    fn a_skyriding_mount_launches_dives_with_momentum_and_lands() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let mut movement = PlayerMovement::default();
        movement.set_can_fly(true);
        movement.set_can_adv_fly(true);
        let mut input = PhysicalInput::default();
        let launched = take_off(&mut movement, &ground, &mut input, SHORE);
        assert!(movement.glider.is_some());
        input.set_key(BindingKey::Space, false);

        let mut feet = launched;
        let mut apex = launched;
        for _ in 0..120 {
            feet = hold(&mut movement, &ground, &input, feet, (ALONG_SHORE, 0.0), 1);
            apex = if feet.y > apex.y { feet } else { apex };
        }
        let rise = apex.y - launched.y;
        assert!((rise - 23.9).abs() < 0.3, "rose {rise}");
        assert_eq!(
            (apex.x, apex.z),
            (launched.x, launched.z),
            "no lift before gliding"
        );
        let gliding = movement.glider.expect("still skyriding");
        assert!(gliding.gliding, "{gliding:?}");
        let packet = movement
            .network_input(ALONG_SHORE, feet, 1)
            .expect("glide input");
        assert!(packet.flying && !packet.jumping, "{packet:?}");
        assert_eq!(packet.position, feet.to_array());

        input.set_mouse(BindingMouseButton::Right, true);
        let dive = (ALONG_SHORE, -0.7);
        let mut top_speed = 0.0_f32;
        for _ in 0..600 {
            let next = hold(&mut movement, &ground, &input, feet, dive, 1);
            top_speed = top_speed.max(frame_speed(feet, next));
            feet = next;
            if !movement.flying {
                break;
            }
        }
        // Steady flight caps at 22.4 yd/s (Mount Speed Mod: Standard Flying Mount 86459).
        assert!(top_speed > 25.0, "top speed {top_speed}");
        assert!(
            !movement.flying && movement.glider.is_none(),
            "never landed: {feet}"
        );
        assert!((feet.y - ground_y(&terrain, feet)).abs() < 0.06, "{feet}");
    }

    /// Losing `CAN_ADV_FLY` in the air ends the skyride and the player falls.
    #[test]
    fn losing_can_adv_fly_ends_the_skyride() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let mut movement = PlayerMovement::default();
        movement.set_can_fly(true);
        movement.set_can_adv_fly(true);
        let mut input = PhysicalInput::default();
        let launched = take_off(&mut movement, &ground, &mut input, SHORE);
        input.set_key(BindingKey::Space, false);
        let high = hold(&mut movement, &ground, &input, launched, (INLAND, 0.0), 20);
        movement.set_can_adv_fly(false);
        assert!(!movement.flying && movement.glider.is_none());
        let fallen = hold(&mut movement, &ground, &input, high, (INLAND, 0.0), 240);
        assert!(
            (fallen.y - ground_y(&terrain, fallen)).abs() < 0.06,
            "{fallen}"
        );
    }

    /// The server's `SpellGo` of Surge Forward flaps the skyrider along its facing, 31.5 yd/s
    /// faster (`shared::skyriding::Glider::cast`); Aerial Halt then stops it. On the ground
    /// there is no glider to flap.
    #[test]
    fn skyriding_abilities_flap_the_glider() {
        use shared::skyriding::{AERIAL_HALT, SURGE_FORWARD, facing};
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let mut movement = PlayerMovement::default();
        movement.set_can_fly(true);
        movement.set_can_adv_fly(true);
        assert!(!movement.skyriding_spell(SURGE_FORWARD));
        let mut input = PhysicalInput::default();
        let launched = take_off(&mut movement, &ground, &mut input, SHORE);
        input.set_key(BindingKey::Space, false);
        let feet = hold(
            &mut movement,
            &ground,
            &input,
            launched,
            (ALONG_SHORE, 0.0),
            90,
        );
        let before = movement.glider.expect("skyriding").velocity;

        assert!(movement.skyriding_spell(SURGE_FORWARD));
        let flapped = movement.glider.expect("skyriding").velocity;
        let pitch = movement.glider.unwrap().pitch;
        assert!(
            (flapped - before - facing(ALONG_SHORE, pitch) * 31.5).length() < 1e-3,
            "{before} -> {flapped}"
        );
        let next = hold(&mut movement, &ground, &input, feet, (ALONG_SHORE, 0.0), 1);
        assert!(
            frame_speed(feet, next) > before.length() + 25.0,
            "{} after {}",
            frame_speed(feet, next),
            before.length()
        );

        assert!(movement.skyriding_spell(AERIAL_HALT));
        let halted = hold(&mut movement, &ground, &input, next, (ALONG_SHORE, 0.0), 24);
        let horizontal = movement.glider.expect("skyriding").velocity.with_y(0.0);
        assert!(horizontal.length() < 1.0, "{horizontal} at {halted}");
    }

    /// Without a flying mount held Space only jumps: the player never flies.
    #[test]
    fn held_space_without_can_fly_only_jumps() {
        let terrain = swimming_terrain();
        let ground = TerrainGround {
            terrain: &terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let mut movement = PlayerMovement::default();
        let mut input = PhysicalInput::default();
        input.set_key(BindingKey::Space, true);
        let frame = movement.resolve(&InputBindingsData::default(), &input, INLAND, 0.0, false);
        let feet = movement.predict(SHORE, frame, true, &ground, &mut |_, to, _| to, DT);
        let landed = hold(&mut movement, &ground, &input, feet, (INLAND, 0.0), 120);
        assert!(!movement.flying);
        assert!((landed.y - SHORE.y).abs() < 0.06, "{landed}");
    }
}
