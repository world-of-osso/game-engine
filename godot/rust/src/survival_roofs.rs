//! The camera and a base's roofs (game-server `docs/specs/survival-mode.md` section 12
//! "Roofs and heights"; game-engine `docs/specs/survival-bases-client.md`): the survivor's
//! own base's roofs, lean-tos and watchtowers fade while one of their roofs (from its
//! underside up, over the survivor's head) stands between the camera and the head (World
//! of Warcraft fades what hides the player the same way), and the camera's collision
//! passes through them so they never pull it in. Nothing else about the camera changes:
//! other structures, the world and other bases collide as before.
//!
//! A roof's fade is its meshes' `GeometryInstance3D.transparency`, written only when it
//! starts or stops hiding the survivor or its model is rebuilt, and counted by
//! `rebuild_guard`.

use std::collections::HashMap;

use godot::obj::InstanceId;
use godot::prelude::*;

use crate::rebuild_guard::{self, Rebuild};

/// A hiding roof's transparency (chosen here, TUNABLE): about a third of it still shows.
pub(crate) const FADED: f32 = 0.7;
/// The survivor's head over its feet, where the camera looks (yards).
const HEAD_HEIGHT: f32 = 2.0;

/// A roof's fade as last written: whether it hides the survivor, and the model it was
/// written to (a rebuilt model starts opaque).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    faded: bool,
    model: InstanceId,
}

/// The own roofs' fades.
#[derive(Debug, Default)]
pub(crate) struct RoofFade {
    shown: HashMap<u64, Shown>,
}

impl RoofFade {
    /// The transparencies to write for this frame's own roofs: `(object, hides the
    /// survivor, its loaded model)`. Only changes are written; a roof that stopped being
    /// the survivor's own comes back opaque.
    pub(crate) fn plan(&mut self, roofs: &[(u64, bool, Option<InstanceId>)]) -> Vec<(u64, f32)> {
        let mut writes = Vec::new();
        let mut kept = HashMap::new();
        for &(object, faded, model) in roofs {
            let Some(model) = model else {
                continue;
            };
            let now = Shown { faded, model };
            let before = self.shown.get(&object).copied();
            let fresh_model = before.is_none_or(|before| before.model != model);
            if before != Some(now) && (faded || !fresh_model) {
                writes.push((object, if faded { FADED } else { 0.0 }));
            }
            kept.insert(object, now);
        }
        for (object, shown) in &self.shown {
            if shown.faded && !kept.contains_key(object) {
                writes.push((*object, 0.0));
            }
        }
        self.shown = kept;
        writes
    }
}

impl crate::GameClient {
    /// After the camera: fade the own roofs between it and the survivor, and keep the snow
    /// off the ground under them.
    pub(crate) fn update_survival_roofs(&mut self) -> Result<(), String> {
        if !self.account.survival_bases.active() {
            return Ok(());
        }
        self.update_roof_snow();
        let own = self.account.survival_bases.own_roofs();
        let (Some(eye), Some(player)) = (
            self.world_camera.position(),
            self.world.controlled_unit_node(),
        ) else {
            return Ok(());
        };
        let feet = player.get_global_position();
        // WoW axes, as the structures' shapes.
        let eye = [eye.x, -eye.z, eye.y];
        let head = [feet.x, -feet.z, feet.y + HEAD_HEIGHT];
        let bases = &self.account.survival_bases;
        let roofs: Vec<(u64, bool, Option<InstanceId>)> = own
            .iter()
            .map(|&object| {
                let hides = bases.hides_survivor(object, eye, head);
                (object, hides, self.game_objects.model_instance(object))
            })
            .collect();
        for (object, transparency) in self.survival_bases.roof_fade.plan(&roofs) {
            let meshes = self.game_objects.set_transparency(object, transparency);
            rebuild_guard::count(Rebuild::MaterialRebind, meshes as u64);
        }
        Ok(())
    }

    /// The collision bodies of the survivor's own base's roofs, lean-tos and watchtowers:
    /// the camera passes through them.
    pub(crate) fn camera_passes(&self) -> Vec<Rid> {
        if !self.account.survival_bases.active() {
            return Vec::new();
        }
        self.account
            .survival_bases
            .own_roofs()
            .into_iter()
            .filter_map(|object| self.game_objects.collision_rid(object))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_are_written_only_when_a_roof_starts_or_stops_hiding_or_its_model_changes() {
        let mut fade = RoofFade::default();
        let model = InstanceId::from_i64(101);
        let rebuilt = InstanceId::from_i64(202);
        // Not loaded yet: nothing to write.
        assert!(fade.plan(&[(7, true, None)]).is_empty());
        assert_eq!(fade.plan(&[(7, true, Some(model))]), vec![(7, FADED)]);
        assert!(
            fade.plan(&[(7, true, Some(model))]).is_empty(),
            "a steady frame"
        );
        assert_eq!(fade.plan(&[(7, false, Some(model))]), vec![(7, 0.0)]);
        assert!(fade.plan(&[(7, false, Some(model))]).is_empty());
        // A rebuilt model starts opaque: written only when it hides the survivor.
        assert!(fade.plan(&[(7, false, Some(rebuilt))]).is_empty());
        assert_eq!(fade.plan(&[(7, true, Some(rebuilt))]), vec![(7, FADED)]);
        // No longer the survivor's own (granted away, or gone): opaque again.
        assert_eq!(fade.plan(&[]), vec![(7, 0.0)]);
        assert!(fade.plan(&[]).is_empty());
    }
}
