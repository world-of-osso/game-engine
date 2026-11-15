use std::collections::HashMap;

use game_engine_core::spell_visual::ShadowyEffect;
use godot::{classes::MeshInstance3D, prelude::*};

use crate::{rebuild_guard, world::WorldUnits};

#[derive(Clone, Copy)]
struct TimedEffect {
    effect: ShadowyEffect,
    started_at: f32,
}

#[derive(Default)]
struct UnitEffects {
    effects: Vec<TimedEffect>,
    visual_id: Option<i64>,
    meshes: Vec<Gd<MeshInstance3D>>,
    applied_effect: Option<u32>,
    applied_strength: Option<f32>,
}

#[derive(Default)]
pub(super) struct ShadowyEffects {
    units: HashMap<u64, UnitEffects>,
}

impl ShadowyEffects {
    pub(super) fn start(&mut self, unit: u64, effects: &[ShadowyEffect], clock: f32) {
        for &effect in effects {
            let active = self.units.entry(unit).or_default();
            active.effects.retain(|known| known.effect.id != effect.id);
            active.effects.push(TimedEffect {
                effect,
                started_at: clock,
            });
        }
    }

    pub(super) fn advance(&mut self, clock: f32, world: &WorldUnits) {
        let units: Vec<u64> = self.units.keys().copied().collect();
        for unit in units {
            let Some(active) = self.units.get_mut(&unit) else {
                continue;
            };
            active.refresh_meshes(unit, world);
            match active.current_effect(clock) {
                Some(effect) => active.apply(effect, clock),
                None => active.clear_render(),
            }
        }
        self.units.retain(|_, active| !active.effects.is_empty());
    }

    pub(super) fn reset(&mut self) {
        for active in self.units.values_mut() {
            active.clear_render();
        }
        self.units.clear();
    }
}

impl UnitEffects {
    fn current_effect(&mut self, clock: f32) -> Option<TimedEffect> {
        self.effects.retain(|active| {
            clock - active.started_at < active.effect.initial_delay + active.effect.duration
        });
        // INFERRED: the highest DB2 Priority wins; the newest effect wins a tie.
        self.effects
            .iter()
            .max_by(|left, right| {
                left.effect
                    .priority
                    .cmp(&right.effect.priority)
                    .then_with(|| left.started_at.total_cmp(&right.started_at))
            })
            .copied()
    }

    fn refresh_meshes(&mut self, unit: u64, world: &WorldUnits) {
        let visual = world.unit_visual(unit);
        let visual_id = visual.as_ref().map(|visual| visual.instance_id().to_i64());
        if self.visual_id == visual_id {
            return;
        }
        self.clear_render();
        self.meshes = visual.map_or_else(Vec::new, |visual| meshes_in(&visual));
        self.visual_id = visual_id;
        self.applied_effect = None;
        self.applied_strength = None;
    }

    fn apply(&mut self, active: TimedEffect, clock: f32) {
        if self.meshes.is_empty() {
            return;
        }
        let strength = active.effect.render_strength_at(clock - active.started_at);
        let effect_changed = self.applied_effect != Some(active.effect.id);
        let strength_changed = self
            .applied_strength
            .is_none_or(|last| last.to_bits() != strength.to_bits());
        if !effect_changed && !strength_changed {
            return;
        }
        rebuild_guard::count(
            rebuild_guard::Rebuild::MaterialRebind,
            self.meshes.len() as u64,
        );
        for mesh in &mut self.meshes {
            if effect_changed {
                apply_colors(mesh, active.effect);
            }
            if strength_changed {
                set_float(mesh, "shadowy_strength", strength);
            }
        }
        self.applied_effect = Some(active.effect.id);
        self.applied_strength = Some(strength);
    }

    fn clear_render(&mut self) {
        if self.meshes.is_empty() || self.applied_strength.is_none_or(|strength| strength == 0.0) {
            self.applied_effect = None;
            self.applied_strength = None;
            return;
        }
        rebuild_guard::count(
            rebuild_guard::Rebuild::MaterialRebind,
            self.meshes.len() as u64,
        );
        for mesh in &mut self.meshes {
            set_float(mesh, "shadowy_strength", 0.0);
        }
        self.applied_effect = None;
        self.applied_strength = None;
    }
}

fn meshes_in(visual: &Gd<Node3D>) -> Vec<Gd<MeshInstance3D>> {
    let mut meshes: Vec<Gd<MeshInstance3D>> = visual
        .clone()
        .try_cast::<MeshInstance3D>()
        .into_iter()
        .collect();
    meshes.extend(
        visual
            .find_children_ex("*")
            .type_("MeshInstance3D")
            .owned(false)
            .done()
            .iter_shared()
            .filter_map(|node| node.try_cast::<MeshInstance3D>().ok()),
    );
    meshes
}

fn apply_colors(mesh: &mut Gd<MeshInstance3D>, effect: ShadowyEffect) {
    set_color(mesh, "shadowy_primary_color", effect.primary_color);
    set_color(mesh, "shadowy_secondary_color", effect.secondary_color);
    set_float(mesh, "shadowy_inner_strength", effect.inner_strength);
    set_float(mesh, "shadowy_outer_strength", effect.outer_strength);
}

fn set_color(mesh: &mut Gd<MeshInstance3D>, name: &str, color: u32) {
    let rgb = Vector3::new(
        ((color >> 16) & 0xFF) as f32 / 255.0,
        ((color >> 8) & 0xFF) as f32 / 255.0,
        (color & 0xFF) as f32 / 255.0,
    );
    mesh.set_instance_shader_parameter(name, &rgb.to_variant());
}

fn set_float(mesh: &mut Gd<MeshInstance3D>, name: &str, value: f32) {
    mesh.set_instance_shader_parameter(name, &value.to_variant());
}
