//! Survival rain and snow (game-server `docs/specs/survival-mode.md` section 10, 19): GPU
//! particles in a box that follows the camera, drawn additively with
//! `textures/weather/raindrop01.blp` (FDID 186226) or `snowflake01.blp` (186228) from the
//! community listfile, each normalised by its peak alpha. The node is built when the
//! precipitation changes, its tint written when the light changes; each frame only moves
//! the emitter.

use std::path::Path;

use game_engine_core::survival_sky::Precipitation as Fall;
use godot::{
    classes::{
        GpuParticles3D, Image, ImageTexture, QuadMesh, ResourceLoader, Shader, ShaderMaterial,
        geometry_instance_3d, image,
    },
    prelude::*,
};

const PROCESS_SHADER: &str = "res://shaders/precipitation_process.gdshader";
const DRAW_SHADER: &str = "res://shaders/precipitation_draw.gdshader";
const RAINDROP_FDID: u32 = 186_226;
const SNOWFLAKE_FDID: u32 = 186_228;

/// Night keeps this much of the drops' daylight brightness (chosen here, TUNABLE): rain
/// catches what light there is.
const NIGHT_FLOOR: f32 = 0.4;

/// How one kind of precipitation falls (chosen here, TUNABLE).
struct FallLook {
    texture: u32,
    count: u32,
    half_width: f32,
    height: f32,
    fall_speed: f32,
    sway: f32,
    /// Horizontal drift, yards per second along Bevy x and z (a blizzard's wind).
    wind: [f32; 2],
    /// Quad width and length, yards.
    size: [f32; 2],
    /// Colour and opacity in full daylight.
    color: [f32; 4],
    face_camera: bool,
}

fn fall_look(fall: Fall) -> FallLook {
    match fall {
        Fall::Rain { drops } => FallLook {
            texture: RAINDROP_FDID,
            count: drops,
            half_width: 25.0,
            height: 22.0,
            fall_speed: 24.0,
            sway: 0.0,
            wind: [0.0, 0.0],
            // raindrop01.blp is 16 × 128: a 1:8 streak.
            size: [0.07, 0.56],
            color: [0.75, 0.8, 0.85, 0.45],
            face_camera: false,
        },
        Fall::Snow { flakes } => FallLook {
            texture: SNOWFLAKE_FDID,
            count: flakes,
            half_width: 22.0,
            height: 16.0,
            fall_speed: 1.8,
            sway: 0.6,
            wind: [0.0, 0.0],
            size: [0.12, 0.12],
            color: [1.0, 1.0, 1.0, 0.85],
            face_camera: true,
        },
        // A blizzard drives dense snow sideways: flakes fall at 5 yd/s on a 7 yd/s wind in a
        // smaller box, so the whiteout is thick around the eye.
        Fall::Blizzard { flakes } => FallLook {
            texture: SNOWFLAKE_FDID,
            count: flakes,
            half_width: 16.0,
            height: 14.0,
            fall_speed: 5.0,
            sway: 1.2,
            wind: [6.0, 3.5],
            size: [0.14, 0.14],
            color: [1.0, 1.0, 1.0, 0.9],
            face_camera: true,
        },
    }
}

#[derive(Default)]
pub(crate) struct Precipitation {
    fall: Option<Fall>,
    node: Option<Gd<GpuParticles3D>>,
    draw: Option<Gd<ShaderMaterial>>,
    /// The light scale and colour the tint was written for.
    tinted: Option<(f32, [f32; 4])>,
    visible: bool,
}

fn shader(path: &str) -> Result<Gd<Shader>, String> {
    ResourceLoader::singleton()
        .load(path)
        .and_then(|resource| resource.try_cast::<Shader>().ok())
        .ok_or_else(|| format!("Precipitation shader {path} failed to load"))
}

/// Texture `fdid` under `data/textures` (copied from local CASC when absent) and its peak
/// alpha in 0..1.
fn drop_texture(data_root: &Path, fdid: u32) -> Result<(Gd<ImageTexture>, f32), String> {
    let path = data_root.join("textures").join(format!("{fdid}.blp"));
    if !path.exists()
        && crate::assets::creature::local_resolver(data_root)
            .ensure_cached(fdid, &path)?
            .is_none()
    {
        return Err(format!("weather texture {fdid} is not in local CASC"));
    }
    let bytes =
        std::fs::read(&path).map_err(|error| format!("Read {}: {error}", path.display()))?;
    let rgba = game_engine_core::blp::decode_rgba(&bytes)
        .map_err(|error| format!("Weather texture {fdid}: {error}"))?;
    let peak = rgba
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[3])
        .max()
        .unwrap_or(0);
    if peak == 0 {
        return Err(format!("Weather texture {fdid} is fully transparent"));
    }
    let mut image = Image::create_from_data(
        rgba.width as i32,
        rgba.height as i32,
        false,
        image::Format::RGBA8,
        &PackedByteArray::from(rgba.pixels.as_slice()),
    )
    .ok_or_else(|| format!("Godot rejected weather texture {fdid}"))?;
    if image.generate_mipmaps() != godot::global::Error::OK {
        return Err(format!("Cannot generate weather texture {fdid} mipmaps"));
    }
    let texture = ImageTexture::create_from_image(&image)
        .ok_or_else(|| format!("Cannot upload weather texture {fdid}"))?;
    Ok((texture, f32::from(peak) / 255.0))
}

fn build(
    parent: &mut Gd<Node3D>,
    data_root: &Path,
    look: &FallLook,
) -> Result<(Gd<GpuParticles3D>, Gd<ShaderMaterial>), String> {
    let mut process = crate::rebuild_guard::new_shader_material();
    process.set_shader(&shader(PROCESS_SHADER)?);
    process.set_shader_parameter("half_width", &look.half_width.to_variant());
    process.set_shader_parameter("height", &look.height.to_variant());
    process.set_shader_parameter("fall_speed", &look.fall_speed.to_variant());
    process.set_shader_parameter("sway", &look.sway.to_variant());
    process.set_shader_parameter("wind", &Vector2::from_array(look.wind).to_variant());
    let mut draw = crate::rebuild_guard::new_shader_material();
    draw.set_shader(&shader(DRAW_SHADER)?);
    let (texture, peak) = drop_texture(data_root, look.texture)?;
    draw.set_shader_parameter("drop_texture", &texture.to_variant());
    draw.set_shader_parameter("mask_peak", &peak.to_variant());
    draw.set_shader_parameter("size", &Vector2::from_array(look.size).to_variant());
    draw.set_shader_parameter("face_camera", &look.face_camera.to_variant());
    let mut quad = QuadMesh::new_gd();
    quad.set_material(&draw);
    let mut node = GpuParticles3D::new_alloc();
    node.set_name("SurvivalPrecipitation");
    node.set_amount(look.count as i32);
    // A drop falls through the whole box in its lifetime; the box starts full.
    let lifetime = f64::from(look.height / look.fall_speed);
    node.set_lifetime(lifetime);
    node.set_pre_process_time(lifetime);
    node.set_use_local_coordinates(false);
    node.set_process_material(&process);
    node.set_draw_pass_mesh(0, &quad);
    node.set_cast_shadows_setting(geometry_instance_3d::ShadowCastingSetting::OFF);
    // The drops stay within the box around the emitter, whose fall starts at its top,
    // widened by half the wind's drift over a fall on each side.
    let drift = look
        .wind
        .map(|speed| speed.abs() * look.height / look.fall_speed * 0.5);
    let (reach_x, reach_z) = (look.half_width + drift[0], look.half_width + drift[1]);
    node.set_visibility_aabb(Aabb::new(
        Vector3::new(-reach_x, -look.height, -reach_z),
        Vector3::new(2.0 * reach_x, 2.0 * look.height + 2.0, 2.0 * reach_z),
    ));
    parent.add_child(&node);
    Ok((node, draw))
}

impl Precipitation {
    /// Shows `fall`, building its node when it changed; tints it for `light_scale`.
    pub fn sync(
        &mut self,
        parent: &mut Gd<Node3D>,
        data_root: &Path,
        fall: Option<Fall>,
        light_scale: f32,
    ) -> Result<(), String> {
        if self.fall != fall {
            self.reset();
            if let Some(fall) = fall {
                let (node, draw) = build(parent, data_root, &fall_look(fall))?;
                self.node = Some(node);
                self.draw = Some(draw);
                self.visible = true;
            }
            self.fall = fall;
        }
        let (Some(fall), Some(draw)) = (self.fall, self.draw.as_mut()) else {
            return Ok(());
        };
        let [r, g, b, a] = fall_look(fall).color;
        let shade = NIGHT_FLOOR + (1.0 - NIGHT_FLOOR) * light_scale.min(1.0);
        let tint = [r * shade, g * shade, b * shade, a];
        if self.tinted != Some((light_scale, tint)) {
            draw.set_shader_parameter(
                "tint",
                &Color::from_rgba(tint[0], tint[1], tint[2], tint[3]).to_variant(),
            );
            crate::rebuild_guard::count(crate::rebuild_guard::Rebuild::MaterialRebind, 1);
            self.tinted = Some((light_scale, tint));
        }
        Ok(())
    }

    /// The box over the camera; hidden by the WMO camera check or the server's Indoors state.
    pub fn place(&mut self, camera: Vector3, indoors: bool) {
        let Some(node) = self.node.as_mut() else {
            return;
        };
        node.set_global_position(camera);
        if self.visible == indoors {
            self.visible = !indoors;
            node.set_visible(self.visible);
            node.set_emitting(self.visible);
        }
    }

    pub fn falling(&self) -> Option<Fall> {
        self.fall
    }

    pub fn reset(&mut self) {
        if let Some(node) = self.node.take() {
            node.free();
        }
        self.draw = None;
        self.fall = None;
        self.tinted = None;
        self.visible = false;
    }
}
