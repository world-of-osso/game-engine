//! Native ship-frame carrying and movement reports, using rendered authored decks.
use crate::{GameClient, ground::floor_footprint, transport_motion::LocalTransport};
use glam::Vec3;
use godot::prelude::*;
use shared::{
    components::TransportPassenger, movement::GROUND_SNAP_THRESHOLD, transport_route::TransportPose,
};

/// Sailing uses the same body footprint as ground prediction. A stair rail can be the
/// first hit of the centre ray while a walkable landing still supports the survivor.
fn on_transport(
    feet: Vec3,
    ship: u64,
    sailing: bool,
    contact: impl Fn(Vec3) -> Option<(u64, f32)>,
) -> bool {
    if contact(feet).is_some_and(|(object, _)| object == ship) {
        return true;
    }
    sailing
        && floor_footprint(feet)
            .filter_map(contact)
            .any(|(object, height)| {
                object == ship && (height - feet.y).abs() <= GROUND_SNAP_THRESHOLD
            })
}

impl GameClient {
    fn replicated_transport_passenger(&self) -> Option<TransportPassenger> {
        self.world
            .local_player_id()
            .and_then(|id| self.replica.unit(id))
            .and_then(|unit| unit.get::<TransportPassenger>())
            .copied()
    }

    pub(crate) fn aboard_survival_ship(&self) -> bool {
        self.replicated_transport_passenger()
            .is_some_and(|frame| self.game_objects.is_sailing_hull(frame.transport))
    }

    pub(super) fn transport_ready(&self) -> bool {
        self.replicated_transport_passenger()
            .is_none_or(|frame| self.game_objects.transport_pose(frame.transport).is_some())
    }

    pub(super) fn update_transport_motion(&mut self, delta: f32) -> Result<(), String> {
        self.game_objects.advance_transports(delta);
        let Some(frame) = self.replicated_transport_passenger() else {
            self.local_transport = None;
            return Ok(());
        };
        let (Some(ship), Some(epoch), Some(mut player), Some(yaw)) = (
            self.game_objects.transport_pose(frame.transport),
            self.world.local_player_epoch(),
            self.world.local_player_node(),
            self.world.local_player_facing(),
        ) else {
            return Ok(());
        };
        let pose = match &mut self.local_transport {
            Some(carrier) if carrier.ship == frame.transport && carrier.epoch == epoch => {
                if !carrier.attached {
                    return Ok(());
                }
                let at = player.get_position();
                carrier.carry(
                    TransportPose {
                        position: [at.x, -at.z, at.y],
                        orientation: yaw - std::f32::consts::FRAC_PI_2,
                    },
                    ship,
                )
            }
            _ => {
                self.local_transport = Some(LocalTransport::new(frame.transport, epoch, ship));
                ship.local_to_world(TransportPose {
                    position: frame.position,
                    orientation: frame.orientation,
                })
            }
        };
        player.set_position(Vector3::new(
            pose.position[0],
            pose.position[2],
            -pose.position[1],
        ));
        player.set_rotation(Vector3::new(0.0, pose.orientation, 0.0));
        self.world
            .set_local_player_facing(pose.orientation + std::f32::consts::FRAC_PI_2);
        Ok(())
    }

    pub(super) fn transport_input_frame(&mut self) -> Result<Option<TransportPassenger>, String> {
        let Some(carrier) = &mut self.local_transport else {
            return Ok(None);
        };
        if !carrier.attached {
            return Ok(None);
        }
        let player = self
            .world
            .local_player_node()
            .ok_or("transport passenger node unavailable")?;
        let ship = self
            .game_objects
            .transport_pose(carrier.ship)
            .ok_or("rendered ship frame unavailable")?;
        let space = player
            .get_world_3d()
            .and_then(|world| world.get_direct_space_state())
            .ok_or("transport passenger physics space unavailable")?;
        let at = player.get_position();
        let feet = Vec3::from_array(at.to_array());
        let sailing = self.game_objects.is_sailing_hull(carrier.ship);
        let contact = |point| {
            let (id, height) = crate::game_objects::floor_object_contact(&space, point)?;
            Some((self.game_objects.carrying_object(id), height))
        };
        if !carrier.pending_board && !on_transport(feet, carrier.ship, sailing, contact) {
            carrier.attached = false;
            carrier.pending_disembark = true;
            return Ok(None);
        }
        let yaw = self
            .world
            .local_player_facing()
            .ok_or("transport passenger facing unavailable")?;
        let local = ship.world_to_local(TransportPose {
            position: [at.x, -at.z, at.y],
            orientation: yaw - std::f32::consts::FRAC_PI_2,
        });
        Ok(Some(TransportPassenger {
            transport: carrier.ship,
            position: local.position,
            orientation: local.orientation,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survival_boat_keeps_a_passenger_supported_at_the_stair_edge() {
        // Recorded while walking down the Westfall transport's aft stairs. The centre
        // ray hits a nonwalkable face; the landing to the side is level with the feet.
        let feet = Vec3::new(-11492.263, 12.337733, -2052.8416);
        let ship = 100017;
        let landing = |point: Vec3| (point.z > feet.z + 0.3).then_some((ship, 12.337953));
        assert!(on_transport(feet, ship, true, landing));
        assert!(!on_transport(feet, ship, false, landing));
        assert!(!on_transport(feet, ship, true, |point| {
            landing(point).map(|(object, _)| (object, 11.143822))
        }));
        assert!(!on_transport(feet, ship, true, |point| {
            landing(point).map(|(_, height)| (ship + 1, height))
        }));
    }
}
