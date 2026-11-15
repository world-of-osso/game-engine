//! A lit survival light source on a unit (replicated `SurvivalLight`; game-server
//! `docs/specs/survival-mode.md` section 10 "Light sources"): an omni light around a torch,
//! lantern or campfire, a forward spot for a flashlight. The light is rebuilt only when
//! the replicated light changes.
//!
//! It follows the M2 point-light convention the world shaders decode
//! (`shaders/m2_point_light.gdshaderinc`): range = the light's radius, attenuation exponent
//! 0, no shadow, and the full-brightness start as a fraction of the range in the specular
//! parameter.

use godot::{
    classes::{Light3D, Node3D, OmniLight3D, SpotLight3D, light_3d},
    prelude::*,
};
use shared::protocol::{SurvivalLight, SurvivalLightKind};

/// Height of the light above the unit's feet and how far in front, yards (chosen here):
/// about a raised hand.
const HAND_HEIGHT: f32 = 1.5;
const HAND_FORWARD: f32 = 0.4;
/// Full brightness within this fraction of the radius, then the M2 ramp to none.
const FULL_FRACTION: f32 = 0.2;

/// Colour and energy (chosen here): flames warm, the flashlight white.
fn light_color(kind: SurvivalLightKind) -> (Color, f32) {
    match kind {
        SurvivalLightKind::Torch => (Color::from_rgb(1.0, 0.62, 0.32), 1.6),
        SurvivalLightKind::Lantern => (Color::from_rgb(1.0, 0.78, 0.48), 1.4),
        SurvivalLightKind::Campfire => (Color::from_rgb(1.0, 0.55, 0.25), 1.8),
        SurvivalLightKind::Flashlight => (Color::from_rgb(0.95, 0.97, 1.0), 2.2),
    }
}

/// A unit's lit light: what was built and its node.
pub(crate) struct UnitLight {
    light: SurvivalLight,
    node: Gd<Light3D>,
}

fn build(light: &SurvivalLight) -> Gd<Light3D> {
    let (color, energy) = light_color(light.kind);
    let mut node: Gd<Light3D> = if light.cone_half_angle > 0.0 {
        let mut spot = SpotLight3D::new_alloc();
        spot.set_param(light_3d::Param::SPOT_ANGLE, light.cone_half_angle);
        spot.set_param(light_3d::Param::SPOT_ATTENUATION, 0.5);
        // Units face local +Z; a spot shines along its -Z. Tilt the beam slightly down.
        spot.set_rotation(Vector3::new(-0.12, std::f32::consts::PI, 0.0));
        spot.upcast()
    } else {
        OmniLight3D::new_alloc().upcast()
    };
    node.set_name(&format!("SurvivalLight{:?}", light.kind));
    node.set_position(Vector3::new(0.0, HAND_HEIGHT, HAND_FORWARD));
    node.set_color(color);
    node.set_param(light_3d::Param::ENERGY, energy);
    node.set_param(light_3d::Param::RANGE, light.radius);
    node.set_param(light_3d::Param::ATTENUATION, 0.0);
    node.set_param(light_3d::Param::SPECULAR, FULL_FRACTION);
    node.set_shadow(false);
    node
}

/// Keeps `unit`'s light node in step with its replicated `light`.
pub(crate) fn sync(
    slot: &mut Option<UnitLight>,
    unit: &mut Gd<Node3D>,
    light: Option<&SurvivalLight>,
) {
    if slot.as_ref().map(|lit| &lit.light) == light {
        return;
    }
    if let Some(old) = slot.take() {
        old.node.free();
    }
    if let Some(light) = light {
        let node = build(light);
        unit.add_child(&node);
        *slot = Some(UnitLight {
            light: *light,
            node,
        });
    }
}
