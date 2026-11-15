use std::collections::HashMap;

use game_engine_core::spell_visual::ShadowyEffect;
use godot::{
    classes::{Material, MeshInstance3D, ResourceLoader, Shader, ShaderMaterial},
    prelude::*,
};

use crate::{rebuild_guard, world::WorldUnits};

const OVERLAY_SHADER_PATH: &str = "res://shaders/shadowy_overlay.gdshader";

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
    overlay: Option<Gd<ShaderMaterial>>,
    applied_effect: Option<u32>,
    applied_strength: Option<f32>,
}

#[derive(Default)]
pub(super) struct ShadowyEffects {
    units: HashMap<u64, UnitEffects>,
    overlay_shader: Option<Gd<Shader>>,
}

impl ShadowyEffects {
    pub(super) fn start(
        &mut self,
        unit: u64,
        effects: &[ShadowyEffect],
        clock: f32,
    ) -> Result<(), String> {
        if effects.is_empty() {
            return Ok(());
        }
        if self.overlay_shader.is_none() {
            self.overlay_shader = Some(load_overlay_shader()?);
        }
        for &effect in effects {
            let active = self.units.entry(unit).or_default();
            active.effects.retain(|known| known.effect.id != effect.id);
            active.effects.push(TimedEffect {
                effect,
                started_at: clock,
            });
        }
        Ok(())
    }

    pub(super) fn advance(&mut self, clock: f32, world: &WorldUnits) -> Result<(), String> {
        if self.units.is_empty() {
            return Ok(());
        }
        let shader = self
            .overlay_shader
            .as_ref()
            .ok_or("ShadowyEffect overlay shader was not loaded")?
            .clone();
        for (&unit, active) in &mut self.units {
            active.refresh_meshes(unit, world);
            match active.current_effect(clock) {
                Some(effect) => active.apply(effect, clock, &shader),
                None => active.clear_overlay(),
            }
        }
        self.units.retain(|_, active| !active.effects.is_empty());
        Ok(())
    }

    pub(super) fn reset(&mut self) {
        for active in self.units.values_mut() {
            active.clear_overlay();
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
        self.clear_overlay();
        self.meshes = visual.map_or_else(Vec::new, |visual| meshes_in(&visual));
        self.visual_id = visual_id;
    }

    fn apply(&mut self, active: TimedEffect, clock: f32, shader: &Gd<Shader>) {
        if self.meshes.is_empty() {
            return;
        }
        let strength = active.effect.render_strength_at(clock - active.started_at);
        if strength <= 0.0 {
            self.clear_overlay();
            return;
        }
        self.update_overlay(active.effect, strength, shader);
    }

    fn update_overlay(&mut self, effect: ShadowyEffect, strength: f32, shader: &Gd<Shader>) {
        let effect_changed = self.applied_effect != Some(effect.id);
        let strength_changed = self
            .applied_strength
            .is_none_or(|last| last.to_bits() != strength.to_bits());
        if !effect_changed && !strength_changed {
            return;
        }
        let creating_overlay = self.overlay.is_none();
        if creating_overlay {
            self.create_overlay_material(shader);
        }
        let material = self
            .overlay
            .as_mut()
            .expect("created ShadowyEffect overlay");
        if effect_changed {
            apply_colors(material, effect);
        }
        if strength_changed {
            set_float(material, "shadowy_strength", strength);
        }
        rebuild_guard::count(rebuild_guard::Rebuild::MaterialRebind, 1);
        if creating_overlay {
            self.attach_overlay();
        }
        self.applied_effect = Some(effect.id);
        self.applied_strength = Some(strength);
    }

    fn create_overlay_material(&mut self, shader: &Gd<Shader>) {
        let mut material = rebuild_guard::new_shader_material();
        material.set_shader(shader);
        self.overlay = Some(material);
    }

    fn attach_overlay(&mut self) {
        let overlay: Gd<Material> = self
            .overlay
            .as_ref()
            .expect("ShadowyEffect overlay material")
            .clone()
            .upcast();
        let mut attached = 0;
        for mesh in &mut self.meshes {
            if !mesh.is_instance_valid() {
                continue;
            }
            mesh.set_material_overlay(Some(&overlay));
            attached += 1;
        }
        if attached > 0 {
            rebuild_guard::count(rebuild_guard::Rebuild::MaterialRebind, attached);
        }
    }

    fn clear_overlay(&mut self) {
        if self.overlay.take().is_some() {
            let mut detached = 0;
            for mesh in &mut self.meshes {
                if !mesh.is_instance_valid() {
                    continue;
                }
                mesh.set_material_overlay(None::<&Gd<Material>>);
                detached += 1;
            }
            if detached > 0 {
                rebuild_guard::count(rebuild_guard::Rebuild::MaterialRebind, detached);
            }
        }
        self.applied_effect = None;
        self.applied_strength = None;
    }
}

fn load_overlay_shader() -> Result<Gd<Shader>, String> {
    ResourceLoader::singleton()
        .load(OVERLAY_SHADER_PATH)
        .ok_or_else(|| format!("Cannot load ShadowyEffect overlay shader {OVERLAY_SHADER_PATH}"))?
        .try_cast::<Shader>()
        .map_err(|_| format!("ShadowyEffect resource {OVERLAY_SHADER_PATH} is not a Shader"))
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

fn apply_colors(material: &mut Gd<ShaderMaterial>, effect: ShadowyEffect) {
    set_color(material, "shadowy_primary_color", effect.primary_color);
    set_color(material, "shadowy_secondary_color", effect.secondary_color);
    set_float(material, "shadowy_inner_strength", effect.inner_strength);
    set_float(material, "shadowy_outer_strength", effect.outer_strength);
}

fn set_color(material: &mut Gd<ShaderMaterial>, name: &str, color: u32) {
    // ShadowyEffect DB2 colors are 24-bit RGB values in the authored byte order.
    let color = Vector3::new(
        ((color >> 16) & 0xFF) as f32 / 255.0,
        ((color >> 8) & 0xFF) as f32 / 255.0,
        (color & 0xFF) as f32 / 255.0,
    );
    material.set_shader_parameter(name, &color.to_variant());
}

fn set_float(material: &mut Gd<ShaderMaterial>, name: &str, value: f32) {
    material.set_shader_parameter(name, &value.to_variant());
}
