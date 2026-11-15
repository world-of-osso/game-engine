//! The survival needs HUD canvas (game-server docs/specs/survival-mode.md section 19): the
//! `game-engine-ui-survival` frame plus native shader overlays for what the registry cannot
//! draw — each ring's bronze frame and clockwise fill, the waterskin's water level and
//! the beating heart. Overlays are created once; their uniforms change only when a shown
//! value changes, and the heart beats on the shader clock.

use game_engine_ui_model::survival_needs_hud::{NeedRing, SurvivalNeedsHud};
use game_engine_ui_survival::needs_hud_component::{
    HEART_ART, HEART_FRAME, ICON_FRACTION, SURVIVAL_NEEDS_FRAME, WATERSKIN_FRAME,
    WATERSKIN_ICON_FRACTION, comfort_frame, ring_frame, survival_needs_hud_screen,
};
use godot::classes::{ColorRect, Shader, ShaderMaterial};
use godot::prelude::*;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::widgets::texture::TextureSource;

use super::{RegistryModel, RegistryUi, ScreenPostsetup};
use crate::rebuild_guard::{self, Rebuild};

const OVERLAY: &str = "SurvivalOverlay";

/// A bronze-framed ring: dark track, clockwise fill from 12 o'clock, thin inner rim,
/// transparent over the icon disc; or (`level`) a thin rim with a water level rising over
/// the icon.
const RING_SHADER: &str = r#"shader_type canvas_item;
uniform float fill = 0.0;
uniform vec3 fill_color = vec3(1.0);
uniform float inner = 0.56;
uniform bool level = false;
vec3 bronze(vec2 p, float r, float centre, float half_width) {
    float ridge = 1.0 - abs(r - centre) / half_width;
    float light = clamp(dot(normalize(p + 1e-5), vec2(-0.55, -0.83)) * 0.5 + 0.5, 0.0, 1.0);
    vec3 dark = vec3(0.30, 0.19, 0.09);
    vec3 bright = vec3(0.86, 0.66, 0.38);
    return mix(dark, bright, clamp(0.25 + 0.45 * ridge + 0.4 * light, 0.0, 1.0));
}
// A round icon in a thin rim; its water tints it from the bottom up.
vec4 level_ring(vec2 uv, vec2 p, float r, float aa) {
    float height = clamp((0.5 + 0.5 * inner - uv.y) / inner, 0.0, 1.0);
    float inside = 1.0 - smoothstep(inner - aa, inner, r);
    float water = inside * step(height, fill) * step(0.0001, fill);
    float rim = smoothstep(inner - aa, inner, r);
    vec3 shade = mix(fill_color, bronze(p, r, 0.5 * (inner + 1.0), 0.5 * (1.0 - inner)), rim);
    return vec4(shade, max(water * 0.38, rim));
}
// Dark track, clockwise fill from 12 o'clock, bronze outer and inner rims; clear over
// the icon disc.
vec4 need_ring(vec2 p, float r, float aa) {
    float inner_edge = smoothstep(inner - aa, inner, r);
    vec3 color = vec3(0.05, 0.04, 0.035);
    float alpha = 0.94;
    float band_in = inner + 0.04;
    float band_out = 0.85;
    float band = smoothstep(band_in - aa, band_in, r) * (1.0 - smoothstep(band_out - aa, band_out, r));
    float progress = mod(atan(p.x, -p.y) + 6.28318530718, 6.28318530718) / 6.28318530718;
    float filled = band * step(progress, fill) * step(0.0001, fill);
    vec3 tint = fill_color * mix(0.78, 1.08, clamp((r - band_in) / (band_out - band_in), 0.0, 1.0));
    color = mix(color, tint, filled);
    float rim_out = smoothstep(0.86 - aa, 0.86, r);
    color = mix(color, bronze(p, r, 0.93, 0.07), rim_out);
    float rim_in = 1.0 - smoothstep(inner + 0.025 - aa, inner + 0.025, r);
    color = mix(color, bronze(p, r, inner + 0.0125, 0.0125), rim_in);
    // The 12 o'clock mark where every fill starts.
    float tick = (1.0 - smoothstep(0.02 - aa, 0.02, abs(p.x) * 2.0)) * step(p.y, 0.0)
        * smoothstep(inner - aa, inner, r);
    color = mix(color, bronze(p, r, 0.93, 0.07), tick);
    float outline = smoothstep(0.975 - aa, 0.975, r) + (1.0 - smoothstep(0.865 - aa, 0.865, r)) * smoothstep(0.85 - aa, 0.85, r);
    color = mix(color, vec3(0.08, 0.05, 0.02), clamp(outline, 0.0, 1.0) * 0.8);
    alpha = mix(alpha, 1.0, max(max(rim_out, rim_in), tick));
    return vec4(color, alpha * inner_edge);
}
void fragment() {
    vec2 p = UV - vec2(0.5);
    float r = length(p) * 2.0;
    float aa = fwidth(r) * 1.2;
    float outer_edge = 1.0 - smoothstep(1.0 - aa, 1.0, r);
    vec4 shown = level ? level_ring(UV, p, r, aa) : need_ring(p, r, aa);
    COLOR = vec4(shown.rgb, shown.a * outer_edge);
}
"#;

/// The heart beats at `bpm`: a strong then a weaker pulse each beat (lub-dub).
const HEART_SHADER: &str = r#"shader_type canvas_item;
uniform sampler2D art : filter_linear;
uniform float bpm = 70.0;
uniform bool has_art = false;
void fragment() {
    float beat = fract(TIME * bpm / 60.0);
    float pulse = 0.10 * exp(-pow((beat - 0.06) / 0.05, 2.0))
        + 0.05 * exp(-pow((beat - 0.26) / 0.06, 2.0));
    vec2 uv = (UV - vec2(0.5)) / (0.86 + pulse) + vec2(0.5);
    float inside = step(0.0, uv.x) * step(uv.x, 1.0) * step(0.0, uv.y) * step(uv.y, 1.0);
    vec4 sampled = has_art ? texture(art, uv) : vec4(0.0);
    COLOR = sampled * inside;
}
"#;

/// The waterskin's level colour.
const WATER_RGB: [f32; 3] = [0.36, 0.66, 0.95];

/// One overlay's uniforms.
#[derive(Clone, Copy, PartialEq)]
enum Overlay {
    Ring {
        fill: f32,
        rgb: [f32; 3],
        level: bool,
    },
    Heart {
        bpm: f32,
    },
}

fn overlays(hud: &SurvivalNeedsHud) -> Vec<(String, Overlay)> {
    let status = hud.status.as_ref();
    let mut overlays: Vec<(String, Overlay)> = NeedRing::ALL
        .iter()
        .map(|&ring| {
            let fill = status.map_or(0.0, |status| {
                ring.fill(status.hunger, status.thirst, status.body_temperature_c)
            });
            let overlay = Overlay::Ring {
                fill,
                rgb: ring.color(),
                level: false,
            };
            (ring_frame(ring), overlay)
        })
        .collect();
    let (water, _) = hud.waterskin();
    overlays.push((
        WATERSKIN_FRAME.into(),
        Overlay::Ring {
            fill: water,
            rgb: WATER_RGB,
            level: true,
        },
    ));
    overlays.push((
        HEART_FRAME.into(),
        Overlay::Heart {
            bpm: hud.heart_bpm().unwrap_or(0) as f32,
        },
    ));
    for (index, comfort) in hud.comforts.iter().enumerate() {
        let elapsed = if comfort.duration_secs > 0.0 {
            1.0 - comfort.remaining_secs / comfort.duration_secs
        } else {
            1.0
        };
        overlays.push((
            comfort_frame(index),
            Overlay::Ring {
                fill: elapsed.clamp(0.0, 1.0),
                rgb: [0.93, 0.8, 0.52],
                level: false,
            },
        ));
    }
    overlays
}

fn set_parameter(material: &mut Gd<ShaderMaterial>, name: &str, value: Variant) {
    if material.get_shader_parameter(name) != value {
        material.set_shader_parameter(name, &value);
        rebuild_guard::count(Rebuild::MaterialRebind, 1);
    }
}

impl RegistryUi {
    pub fn show_survival_needs(&mut self) -> Result<(), String> {
        if self.model.is_some() {
            return Err("RegistryUi already has a screen".into());
        }
        let parent = self.hud_parent()?;
        let mut shared = SharedContext::new();
        shared.insert(SurvivalNeedsHud::default());
        let mut model = RegistryModel {
            screen: Screen::new(survival_needs_hud_screen),
            shared,
            registry: parent.registry(),
            icon_masks: Default::default(),
            postsetup: ScreenPostsetup::SurvivalNeeds,
        };
        model.sync();
        self.initialize_hud_model(model, parent)
    }

    /// Show `hud`; an unchanged HUD does not resync.
    pub fn update_survival_needs(&mut self, hud: SurvivalNeedsHud) -> Result<(), String> {
        let model = self
            .model
            .as_ref()
            .ok_or("Survival needs UI is not initialized")?;
        if model.registry.get_by_name(SURVIVAL_NEEDS_FRAME).is_none() {
            return Err("RegistryUi is not the survival needs HUD".into());
        }
        self.set_state(hud)
    }

    /// Attach and update the shader overlays; false while a frame is not projected yet or
    /// the heart's art is still loading (call again next frame).
    pub fn sync_survival_overlays(&mut self) -> Result<bool, String> {
        let Some(hud) = self
            .model
            .as_ref()
            .and_then(|model| model.shared.get::<SurvivalNeedsHud>())
            .cloned()
        else {
            return Ok(false);
        };
        let mut complete = true;
        for (frame, overlay) in overlays(&hud) {
            complete &= self.sync_overlay(&frame, overlay)?;
        }
        Ok(complete)
    }

    fn sync_overlay(&mut self, frame: &str, overlay: Overlay) -> Result<bool, String> {
        let Some(mut parent) = self.frame_control(frame) else {
            return Ok(false);
        };
        let mut rect = match parent.get_node_or_null(OVERLAY) {
            Some(node) => node
                .try_cast::<ColorRect>()
                .map_err(|_| format!("{frame} overlay is no ColorRect"))?,
            None => {
                let mut shader = Shader::new_gd();
                shader.set_code(match overlay {
                    Overlay::Ring { .. } => RING_SHADER,
                    Overlay::Heart { .. } => HEART_SHADER,
                });
                let mut material = rebuild_guard::new_shader_material();
                material.set_shader(&shader);
                let mut rect = ColorRect::new_alloc();
                rect.set_name(OVERLAY);
                rect.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
                rect.set_material(&material);
                parent.add_child(&rect);
                rebuild_guard::count(Rebuild::UiTree, 1);
                rect
            }
        };
        if rect.get_size() != parent.get_size() {
            rect.set_size(parent.get_size());
        }
        let mut material = rect
            .get_material()
            .ok_or("Survival overlay material missing")?
            .try_cast::<ShaderMaterial>()
            .map_err(|_| "Survival overlay material is no ShaderMaterial")?;
        match overlay {
            Overlay::Ring { fill, rgb, level } => {
                set_parameter(&mut material, "fill", fill.to_variant());
                let [r, g, b] = rgb;
                set_parameter(
                    &mut material,
                    "fill_color",
                    Vector3::new(r, g, b).to_variant(),
                );
                set_parameter(&mut material, "level", level.to_variant());
                let inner = if level {
                    WATERSKIN_ICON_FRACTION
                } else {
                    ICON_FRACTION
                };
                set_parameter(&mut material, "inner", inner.to_variant());
                Ok(true)
            }
            Overlay::Heart { bpm } => {
                set_parameter(&mut material, "bpm", bpm.to_variant());
                if material.get_shader_parameter("has_art").booleanize() {
                    return Ok(true);
                }
                let registry = &self.model.as_ref().expect("checked").registry;
                let source = TextureSource::File(HEART_ART.into());
                let Some((art, _)) = super::assets::load_source(&source, registry)? else {
                    return Ok(false);
                };
                material.set_shader_parameter("art", &art.to_variant());
                material.set_shader_parameter("has_art", &true.to_variant());
                rebuild_guard::count(Rebuild::MaterialRebind, 2);
                Ok(true)
            }
        }
    }
}
