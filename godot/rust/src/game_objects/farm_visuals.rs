//! Survival-only model blends. Replication selects the next visual; the old one stays
//! opaque until its replacement is ready. Only active blends get a per-frame update.

use crate::{
    animation::WowAnimationPlayer, assets::material::SceneryFade, spell_effects::SpellEffects,
};
use godot::classes::Node3D;
use godot::prelude::*;
use std::collections::HashMap;

// Chosen for Survival, not measured from Retail; see the survival fields client spec.
const BLEND_SECONDS: f32 = 0.60;
const CROP_ENTRY_SCALE: f32 = 0.65;

// SpellXSpellVisual 51345 and SpellVisualEvent 53163: Player Farm - Crop Appears Poof.
// The match to the puff seen at ripening in the EZ-Gro tutorial is inferred.
const RIPENING_DUST: (u32, u32, u32) = (23681, 23768, 115571);

// GameObjectDisplayInfo: pa_farmsoil_untilled / pa_farmsoil_tilled. The farm server
// uses the same GO entry for these two soil models, invisible anchors and crop models.
pub(super) fn is_crop(display: u32) -> bool {
    !matches!(display, 0 | 12093 | 25548)
}

pub(super) fn play_ripening_dust(
    effects: &mut SpellEffects,
    anchor: &Gd<Node3D>,
) -> Result<bool, String> {
    effects.play_placed_kit(RIPENING_DUST, anchor, 0.0, true, None)
}

pub(super) fn play_authored_spawn(model: &Gd<Node3D>) -> Result<bool, String> {
    let Some(mut player) = model.try_get_node_as::<WowAnimationPlayer>("M2Animation") else {
        return Ok(false);
    };
    let played = player.bind_mut().play_authored_spawn()?;
    Ok(played)
}

#[derive(Default)]
pub(crate) struct FarmBlendClock(f32);

impl FarmBlendClock {
    pub(crate) fn advance(&mut self, delta: f32) {
        self.0 = (self.0 + delta / BLEND_SECONDS).min(1.0);
    }

    pub(crate) fn weight(&self) -> f32 {
        let t = self.0;
        t * t * (3.0 - 2.0 * t)
    }

    pub(crate) fn finished(&self) -> bool {
        self.0 == 1.0
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Pose {
    alpha: f32,
    scale: f32,
}

#[derive(Clone, Copy)]
struct Motion {
    from: Pose,
    to: Pose,
}

impl Motion {
    fn reveal(scale: f32, grow_in: bool) -> Self {
        Self {
            from: Pose {
                alpha: 0.0,
                scale: if grow_in {
                    scale * CROP_ENTRY_SCALE
                } else {
                    scale
                },
            },
            to: Pose { alpha: 1.0, scale },
        }
    }

    fn retire(from: Pose) -> Self {
        Self {
            from,
            to: Pose { alpha: 0.0, ..from },
        }
    }

    fn resize(from: Pose, scale: f32) -> Self {
        Self {
            from,
            to: Pose { alpha: 1.0, scale },
        }
    }

    fn sample(self, clock: &FarmBlendClock) -> Pose {
        if clock.finished() {
            return self.to;
        }
        let w = clock.weight();
        let mix = |from, to| from + (to - from) * w;
        Pose {
            alpha: mix(self.from.alpha, self.to.alpha),
            scale: mix(self.from.scale, self.to.scale),
        }
    }
}

struct Layer {
    model: Gd<Node3D>,
    fade: SceneryFade,
    pose: Pose,
    motion: Motion,
}

impl Layer {
    fn new(model: Gd<Node3D>, motion: Motion) -> Self {
        let pose = Pose {
            alpha: 1.0,
            scale: model.get_scale().x,
        };
        // Keep the model's own materials. SceneryFade swaps the opaque shader only at
        // the blend boundaries; intermediate samples use geometry transparency.
        let fade = SceneryFade::from_model(&model, false);
        Self {
            model,
            fade,
            pose,
            motion,
        }
    }

    fn update(&mut self, clock: &FarmBlendClock) {
        let next = self.motion.sample(clock);
        if next.scale != self.pose.scale {
            self.model.set_scale(Vector3::ONE * next.scale);
        }
        self.fade.set_opacity(next.alpha);
        self.pose = next;
    }

    fn retire(&mut self) {
        self.motion = Motion::retire(self.pose);
        self.model.set_name("RetiringFarmModel");
        for name in ["UnitPick", "M2Collision"] {
            if let Some(node) = self.model.get_node_or_null(name) {
                node.free();
            }
        }
    }
}

#[derive(Default)]
struct Blend {
    clock: FarmBlendClock,
    incoming: Option<Layer>,
    retiring: Vec<Layer>,
    despawned_root: Option<Gd<Node3D>>,
}

impl Blend {
    fn restart_from_current_pose(&mut self) {
        self.clock = FarmBlendClock::default();
        for layer in &mut self.retiring {
            layer.motion = Motion::retire(layer.pose);
        }
    }

    fn current_layer(&mut self, model: Gd<Node3D>) -> Layer {
        self.incoming.take().unwrap_or_else(|| {
            let scale = model.get_scale().x;
            Layer::new(model, Motion::reveal(scale, false))
        })
    }

    fn retire_current(&mut self, model: Gd<Node3D>) {
        let mut layer = self.current_layer(model);
        layer.retire();
        self.retiring.push(layer);
    }

    fn advance(&mut self, delta: f32) -> bool {
        self.clock.advance(delta);
        for layer in self.retiring.iter_mut().chain(self.incoming.iter_mut()) {
            layer.update(&self.clock);
        }
        !self.clock.finished()
    }

    fn release_retired(self) {
        if let Some(root) = self.despawned_root {
            root.free();
            return;
        }
        for layer in self.retiring {
            layer.model.free();
        }
    }
}

#[derive(Default)]
pub(super) struct FarmVisuals {
    active: HashMap<u64, Blend>,
}

impl FarmVisuals {
    pub(super) fn retire_model(&mut self, id: u64, previous: Gd<Node3D>) {
        let blend = self.active.entry(id).or_default();
        blend.restart_from_current_pose();
        blend.retire_current(previous);
    }

    pub(super) fn reveal_model(&mut self, id: u64, model: Gd<Node3D>, scale: f32, grow: bool) {
        let blend = self.active.entry(id).or_default();
        let mut layer = Layer::new(model, Motion::reveal(scale, grow));
        layer.update(&blend.clock);
        blend.incoming = Some(layer);
    }

    pub(super) fn resize_model(&mut self, id: u64, model: Gd<Node3D>, scale: f32) {
        let blend = self.active.entry(id).or_default();
        blend.restart_from_current_pose();
        let mut layer = blend.current_layer(model);
        layer.motion = Motion::resize(layer.pose, scale);
        blend.incoming = Some(layer);
    }

    pub(super) fn fade_despawn(&mut self, id: u64, root: Gd<Node3D>, model: Gd<Node3D>) {
        self.retire_model(id, model);
        self.active
            .get_mut(&id)
            .expect("retired model")
            .despawned_root = Some(root);
    }

    pub(super) fn advance(&mut self, delta: f32) {
        self.active.retain(|_, blend| {
            if blend.advance(delta) {
                return true;
            }
            std::mem::take(blend).release_retired();
            false
        });
    }

    pub(super) fn clear(&mut self, id: u64) {
        if let Some(blend) = self.active.remove(&id) {
            blend.release_retired();
        }
    }

    pub(super) fn reset(&mut self) {
        for (_, blend) in self.active.drain() {
            blend.release_retired();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_pose(pose: Pose, alpha: f32, scale: f32) {
        assert_eq!(pose.alpha, alpha);
        assert!((pose.scale - scale).abs() < 1e-6, "{pose:?} != {scale}");
    }

    #[test]
    fn seedling_to_cabbage_blends_alpha_and_grows_to_the_server_scale() {
        let mut clock = FarmBlendClock::default();
        // Planted 11006 at 2.0 → cabbage sprout 11271 at 1.3 (crops.tsv).
        let old = Motion::retire(Pose {
            alpha: 1.0,
            scale: 2.0,
        });
        let new = Motion::reveal(1.3, true);
        assert_eq!(clock.weight(), 0.0);
        assert_pose(old.sample(&clock), 1.0, 2.0);
        assert_pose(new.sample(&clock), 0.0, 0.845);
        clock.advance(0.30);
        assert_eq!(clock.weight(), 0.5);
        assert_pose(old.sample(&clock), 0.5, 2.0);
        assert_pose(new.sample(&clock), 0.5, 1.0725);
        clock.advance(0.31);
        assert_eq!(clock.weight(), 1.0);
        assert!(clock.finished());
        assert_pose(old.sample(&clock), 0.0, 2.0);
        assert_pose(new.sample(&clock), 1.0, 1.3);
    }

    #[test]
    fn same_model_ripens_then_wither_and_harvest_retarget_without_a_pop() {
        let mut clock = FarmBlendClock::default();
        let ripe = Motion::resize(
            Pose {
                alpha: 1.0,
                scale: 2.0,
            },
            2.5,
        );
        assert_pose(ripe.sample(&clock), 1.0, 2.0);
        clock.advance(0.30);
        let cabbage = ripe.sample(&clock);
        assert_pose(cabbage, 1.0, 2.25);
        clock.advance(0.30);
        assert_pose(ripe.sample(&clock), 1.0, 2.5);

        // The ripe scale hasn't settled when withering interrupts it (114295 at 0.8).
        let old = Motion::retire(cabbage);
        let withered = Motion::reveal(0.8, true);
        let mut clock = FarmBlendClock::default();
        assert_eq!(old.sample(&clock), cabbage);
        clock.advance(0.30);
        let dead_crop = withered.sample(&clock);
        assert_pose(dead_crop, 0.5, 0.66);
        // Clearing/harvesting drops the crop object, not the soil under it.
        let removed = Motion::retire(dead_crop);
        let mut clock = FarmBlendClock::default();
        assert_eq!(removed.sample(&clock), dead_crop);
        clock.advance(0.30);
        assert_pose(removed.sample(&clock), 0.25, 0.66);
        clock.advance(0.30);
        assert_pose(removed.sample(&clock), 0.0, 0.66);
    }
}
