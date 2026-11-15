//! Footprints in snow (game-server `docs/specs/survival-mode.md` section 10 winter,
//! section 19): the server sends each survivor the footprints around it
//! (`SurvivalFootprints`); they lie flat on the ground with their FootprintTextures.db2
//! print until their game hour is up. A print lies on the client's own ground under the
//! place it was made (the highest collision floor, as ground rings and foot IK drape),
//! so it shows where the server samples the ground lower. Each print kind is one
//! `MultiMeshInstance3D` whose instances are rewritten only when footprints arrive or
//! fade.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use godot::{
    classes::{
        ImageTexture, MultiMesh, MultiMeshInstance3D, PlaneMesh, ResourceLoader, Shader,
        ShaderMaterial, geometry_instance_3d, image, multi_mesh,
    },
    prelude::*,
};
use shared::protocol::SurvivalFootprints;

const SHADER: &str = "res://shaders/footprint.gdshader";
/// Prints lie this far above the ground, clear of its surface.
const GROUND_OFFSET: f32 = 0.05;
/// The floor under a print is searched from this far above where it was made.
const FLOOR_SEARCH: f32 = 1.0;
/// Print colour and opacity in daylight: packed snow, readable on any ground the world
/// shows (chosen here, TUNABLE); the scene light dims it.
const TINT: [f32; 4] = [0.88, 0.91, 0.97, 0.9];
const NIGHT_FLOOR: f32 = 0.3;

/// Print length and width in yards by FootprintTextures.db2 ID: CreatureModelData's
/// FootprintTextureLength/Width of the human models (7661, 7599: 12 and 10), read as
/// inches (INFERRED: a 12-inch print is a boot's length).
fn print_size(print: u16) -> Result<[f32; 2], String> {
    match print {
        1 => Ok([12.0 / 36.0, 10.0 / 36.0]),
        other => Err(format!("No footprint size for FootprintTextures {other}")),
    }
}

/// FootprintTextures.db2 FileDataID of `print` (`db2/active/FootprintTextures.csv`).
fn print_texture_fdid(data_root: &Path, print: u16) -> Result<u32, String> {
    let path = data_root.join("db2/active/FootprintTextures.csv");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("Read {}: {error}", path.display()))?;
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap_or_default().split(',').collect();
    let column = |name: &str| {
        header
            .iter()
            .position(|field| *field == name)
            .ok_or_else(|| format!("{} has no {name} column", path.display()))
    };
    let (id, fdid) = (column("ID")?, column("FileDataID")?);
    lines
        .map(|line| line.split(',').collect::<Vec<_>>())
        .find(|fields| fields.get(id).and_then(|value| value.parse::<u16>().ok()) == Some(print))
        .and_then(|fields| fields.get(fdid)?.parse::<u32>().ok())
        .filter(|&fdid| fdid != 0)
        .ok_or_else(|| format!("FootprintTextures {print} has no texture file"))
}

/// The print texture, uploaded in its BLP's GPU format (basefootprint.blp is DXT3) like
/// every model texture, copied from local CASC when absent, and its peak alpha in 0..1.
fn print_texture(data_root: &Path, fdid: u32) -> Result<(Gd<ImageTexture>, f32), String> {
    let textures = data_root.join("textures");
    let path = textures.join(format!("{fdid}.blp"));
    if !path.exists()
        && crate::assets::creature::local_resolver(data_root)
            .ensure_cached(fdid, &path)?
            .is_none()
    {
        return Err(format!("footprint texture {fdid} is not in local CASC"));
    }
    let mut missing = PackedInt32Array::new();
    let texture = crate::assets::material::shared_texture(fdid, &textures, &mut missing)?
        .ok_or_else(|| format!("missing footprint texture {fdid}"))?;
    let mut image = texture
        .get_image()
        .ok_or_else(|| format!("Footprint texture {fdid} has no image"))?;
    if image.is_compressed() && image.decompress() != godot::global::Error::OK {
        return Err(format!("Cannot decompress footprint texture {fdid}"));
    }
    image.convert(image::Format::RGBA8);
    let peak = image
        .get_data()
        .as_slice()
        .chunks_exact(4)
        .map(|pixel| pixel[3])
        .max()
        .unwrap_or(0);
    if peak == 0 {
        return Err(format!("Footprint texture {fdid} is fully transparent"));
    }
    Ok((texture, f32::from(peak) / 255.0))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Print {
    position: Vector3,
    facing: f32,
    /// When its game hour is up; never while the server holds the time.
    expires: Option<Instant>,
}

/// One print kind's footprints and their node.
struct PrintLayer {
    prints: Vec<Print>,
    node: Option<(Gd<MultiMeshInstance3D>, Gd<MultiMesh>, Gd<ShaderMaterial>)>,
}

#[derive(Default)]
pub(crate) struct Footprints {
    layers: HashMap<u16, PrintLayer>,
    /// Footprints arrived or faded since the instances were written.
    dirty: bool,
    next_expiry: Option<Instant>,
    /// The light scale the prints are tinted for.
    tinted: Option<f32>,
}

impl Footprints {
    /// Footprints the server sent; they fade `lifetime - age` game minutes from now at
    /// `minutes_per_second`.
    pub fn receive(&mut self, message: SurvivalFootprints, minutes_per_second: f32, now: Instant) {
        for footprint in message.footprints {
            let left = (message.lifetime_minutes - footprint.age_minutes).max(0.0);
            let expires = (minutes_per_second > 0.0)
                .then(|| now + Duration::from_secs_f32(left / minutes_per_second));
            if let Some(expires) = expires {
                self.next_expiry = Some(self.next_expiry.map_or(expires, |next| next.min(expires)));
            }
            self.layers
                .entry(footprint.print)
                .or_insert_with(|| PrintLayer {
                    prints: Vec::new(),
                    node: None,
                })
                .prints
                .push(Print {
                    position: Vector3::new(footprint.x, footprint.y, footprint.z),
                    facing: footprint.facing,
                    expires,
                });
            self.dirty = true;
        }
    }

    pub fn count(&self) -> usize {
        self.layers.values().map(|layer| layer.prints.len()).sum()
    }

    /// Faded footprints leave, then changed layers are rewritten on the ground `floor`
    /// finds under a point; the tint follows the scene light.
    pub fn sync(
        &mut self,
        parent: &mut Gd<Node3D>,
        data_root: &Path,
        light_scale: f32,
        now: Instant,
        floor: &dyn Fn(Vector3) -> Option<f32>,
    ) -> Result<(), String> {
        if self.next_expiry.is_some_and(|next| next <= now) {
            self.next_expiry = None;
            for layer in self.layers.values_mut() {
                layer
                    .prints
                    .retain(|print| print.expires.is_none_or(|at| at > now));
                for at in layer.prints.iter().filter_map(|print| print.expires) {
                    self.next_expiry = Some(self.next_expiry.map_or(at, |next| next.min(at)));
                }
            }
            self.dirty = true;
        }
        let shade = NIGHT_FLOOR + (1.0 - NIGHT_FLOOR) * light_scale.min(1.0);
        let retint = self.tinted != Some(shade);
        if !self.dirty && !retint {
            return Ok(());
        }
        for (&print, layer) in &mut self.layers {
            if self.dirty {
                write_layer(parent, data_root, print, layer, floor)?;
            }
            if let Some((_, _, material)) = layer.node.as_mut() {
                let [r, g, b, a] = TINT;
                material.set_shader_parameter(
                    "tint",
                    &Color::from_rgba(r * shade, g * shade, b * shade, a).to_variant(),
                );
                crate::rebuild_guard::count(crate::rebuild_guard::Rebuild::MaterialRebind, 1);
            }
        }
        self.dirty = false;
        self.tinted = Some(shade);
        Ok(())
    }

    pub fn reset(&mut self) {
        for layer in self.layers.values_mut() {
            if let Some((node, _, _)) = layer.node.take() {
                node.free();
            }
        }
        *self = Self::default();
    }
}

fn build_layer(
    parent: &mut Gd<Node3D>,
    data_root: &Path,
    print: u16,
) -> Result<(Gd<MultiMeshInstance3D>, Gd<MultiMesh>, Gd<ShaderMaterial>), String> {
    let shader = ResourceLoader::singleton()
        .load(SHADER)
        .and_then(|resource| resource.try_cast::<Shader>().ok())
        .ok_or_else(|| format!("Footprint shader {SHADER} failed to load"))?;
    let mut material = crate::rebuild_guard::new_shader_material();
    material.set_shader(&shader);
    let (texture, peak) = print_texture(data_root, print_texture_fdid(data_root, print)?)?;
    material.set_shader_parameter("print_texture", &texture.to_variant());
    material.set_shader_parameter("mask_peak", &peak.to_variant());
    let mut plane = PlaneMesh::new_gd();
    plane.set_size(Vector2::ONE);
    plane.set_material(&material);
    let mut multimesh = MultiMesh::new_gd();
    multimesh.set_transform_format(multi_mesh::TransformFormat::TRANSFORM_3D);
    multimesh.set_mesh(&plane);
    let mut node = MultiMeshInstance3D::new_alloc();
    node.set_name(&format!("SurvivalFootprints{print}"));
    node.set_multimesh(&multimesh);
    node.set_cast_shadows_setting(geometry_instance_3d::ShadowCastingSetting::OFF);
    parent.add_child(&node);
    Ok((node, multimesh, material))
}

fn write_layer(
    parent: &mut Gd<Node3D>,
    data_root: &Path,
    print: u16,
    layer: &mut PrintLayer,
    floor: &dyn Fn(Vector3) -> Option<f32>,
) -> Result<(), String> {
    if layer.node.is_none() {
        layer.node = Some(build_layer(parent, data_root, print)?);
    }
    let [length, width] = print_size(print)?;
    let (_, multimesh, _) = layer.node.as_mut().expect("built above");
    multimesh.set_instance_count(layer.prints.len() as i32);
    for (index, footprint) in layer.prints.iter().enumerate() {
        // Units face local +Z (`forward = (sin yaw, 0, cos yaw)`): the print's length runs
        // along the facing.
        let basis = Basis::from_euler(EulerOrder::YXZ, Vector3::new(0.0, footprint.facing, 0.0))
            * Basis::from_scale(Vector3::new(width, 1.0, length));
        let ground =
            floor(footprint.position + Vector3::UP * FLOOR_SEARCH).unwrap_or(footprint.position.y);
        let origin = Vector3::new(
            footprint.position.x,
            ground + GROUND_OFFSET,
            footprint.position.z,
        );
        multimesh.set_instance_transform(index as i32, Transform3D::new(basis, origin));
    }
    crate::rebuild_guard::count(crate::rebuild_guard::Rebuild::MeshBuild, 1);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::SurvivalFootprint;

    fn footprint(x: f32, age_minutes: f32) -> SurvivalFootprint {
        SurvivalFootprint {
            x,
            y: 56.0,
            z: -74.0,
            facing: 0.5,
            age_minutes,
            print: 1,
        }
    }

    #[test]
    fn footprints_fade_when_their_game_hour_is_up() {
        let now = Instant::now();
        let mut prints = Footprints::default();
        prints.receive(
            SurvivalFootprints {
                world_id: 1,
                lifetime_minutes: 60.0,
                footprints: vec![footprint(-9465.0, 0.0), footprint(-9460.0, 59.0)],
            },
            0.2,
            now,
        );
        assert_eq!(prints.count(), 2);
        // The older one has a game minute left: 5 real seconds at 0.2 minutes a second.
        assert_eq!(prints.next_expiry, Some(now + Duration::from_secs(5)));
        let layer = &prints.layers[&1];
        assert_eq!(
            layer.prints[0].expires,
            Some(now + Duration::from_secs(300))
        );
        // A held clock never fades them.
        let mut held = Footprints::default();
        held.receive(
            SurvivalFootprints {
                world_id: 1,
                lifetime_minutes: 60.0,
                footprints: vec![footprint(-9465.0, 30.0)],
            },
            0.0,
            now,
        );
        assert_eq!(held.next_expiry, None);
    }

    #[test]
    fn the_human_print_is_a_boot_long() {
        let [length, width] = print_size(1).unwrap();
        assert!((length - 0.3333).abs() < 1e-3 && (width - 0.2778).abs() < 1e-3);
        assert!(print_size(6).is_err());
        let data_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        assert_eq!(print_texture_fdid(&data_root, 1), Ok(180_055));
        assert!(
            print_texture_fdid(&data_root, 9).is_err(),
            "row 9 is a texture blend set"
        );
    }
}
