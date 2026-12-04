//! Footprints in snow (game-server `docs/specs/survival-mode.md` section 10 winter,
//! section 19): the server sends each survivor the footprints around it
//! (`SurvivalFootprints`); they lie on the ground with their FootprintTextures.db2 print
//! until their game hour is up, the toe along the maker's facing, a left foot's print
//! mirrored. A print lies on the client's own ground under the place it was made (the
//! highest collision floor, as ground rings and foot IK drape), tilted to the ground's
//! slope under its toe, heel and sides, so it shows where the server samples the ground
//! lower. Each print kind is one `MultiMeshInstance3D` whose instances are rewritten only
//! when footprints arrive or fade.
//!
//! Like the client, the print darkens the ground: Forever 1.60.1.70707 builds its
//! `Footprint`/`FootprintMultiTex` pipelines (fn 0x141c230a0, `"Footprint%s"`) with
//! descriptor word +0x3e = 0xf002, which the pipeline builder (0x1433c5ff0) copies to the
//! render target's blend byte: GxBlend 2, Alpha, whose D3D factors (tables 0x143f8bfb0
//! and 0x143f8bea0, read at 0x1433db348) are SRC_ALPHA and INV_SRC_ALPHA. Retail 12.1.5
//! 70688 stores the same 0x02/0xf0 bytes (fn 0x141c2d0c0). `basefootprint.blp` is a black
//! mask whose alpha peaks at 136/255, so a print shades the ground by up to 53%.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use godot::{
    classes::{
        ImageTexture, MultiMesh, MultiMeshInstance3D, PlaneMesh, ResourceLoader, Shader,
        geometry_instance_3d, multi_mesh,
    },
    prelude::*,
};
use shared::protocol::SurvivalFootprints;

const SHADER: &str = "res://shaders/footprint.gdshader";
/// Prints lie this far above the ground, clear of its surface.
const GROUND_OFFSET: f32 = 0.03;
/// The floor under a print is searched from this far above where it was made.
const FLOOR_SEARCH: f32 = 1.0;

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
    let text = game_engine_core::csv_util::read_csv_text(&path)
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
/// every model texture, copied from local CASC when absent.
fn print_texture(data_root: &Path, fdid: u32) -> Result<Gd<ImageTexture>, String> {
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
    crate::assets::material::shared_texture(fdid, &textures, &mut missing)?
        .ok_or_else(|| format!("missing footprint texture {fdid}"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Print {
    position: Vector3,
    facing: f32,
    left: bool,
    /// When its game hour is up; never while the server holds the time.
    expires: Option<Instant>,
}

/// One print kind's footprints and their node.
struct PrintLayer {
    prints: Vec<Print>,
    node: Option<(Gd<MultiMeshInstance3D>, Gd<MultiMesh>)>,
}

#[derive(Default)]
pub(crate) struct Footprints {
    layers: HashMap<u16, PrintLayer>,
    /// Footprints arrived or faded since the instances were written.
    dirty: bool,
    next_expiry: Option<Instant>,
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
                    left: footprint.left,
                    expires,
                });
            self.dirty = true;
        }
    }

    pub fn count(&self) -> usize {
        self.layers.values().map(|layer| layer.prints.len()).sum()
    }

    /// A blizzard fills every print within `minutes` game minutes from `now` at
    /// `minutes_per_second` (the server's prints last that long while it rages); a held
    /// clock keeps them.
    pub fn fill_within(&mut self, minutes: f32, minutes_per_second: f32, now: Instant) {
        if minutes_per_second <= 0.0 {
            return;
        }
        let filled = now + Duration::from_secs_f32(minutes / minutes_per_second);
        for print in self.layers.values_mut().flat_map(|layer| &mut layer.prints) {
            print.expires = Some(print.expires.map_or(filled, |at| at.min(filled)));
        }
        if self.count() > 0 {
            self.next_expiry = Some(self.next_expiry.map_or(filled, |next| next.min(filled)));
        }
    }

    /// Faded footprints leave, then changed layers are rewritten on the ground `floor`
    /// finds under a point.
    pub fn sync(
        &mut self,
        parent: &mut Gd<Node3D>,
        data_root: &Path,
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
        if !self.dirty {
            return Ok(());
        }
        for (&print, layer) in &mut self.layers {
            write_layer(parent, data_root, print, layer, floor)?;
        }
        self.dirty = false;
        Ok(())
    }

    pub fn reset(&mut self) {
        for layer in self.layers.values_mut() {
            if let Some((node, _)) = layer.node.take() {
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
) -> Result<(Gd<MultiMeshInstance3D>, Gd<MultiMesh>), String> {
    let shader = ResourceLoader::singleton()
        .load(SHADER)
        .and_then(|resource| resource.try_cast::<Shader>().ok())
        .ok_or_else(|| format!("Footprint shader {SHADER} failed to load"))?;
    let mut material = crate::rebuild_guard::new_shader_material();
    material.set_shader(&shader);
    let texture = print_texture(data_root, print_texture_fdid(data_root, print)?)?;
    material.set_shader_parameter("print_texture", &texture.to_variant());
    let mut plane = PlaneMesh::new_gd();
    plane.set_size(Vector2::ONE);
    plane.set_material(&material);
    let mut multimesh = MultiMesh::new_gd();
    multimesh.set_transform_format(multi_mesh::TransformFormat::TRANSFORM_3D);
    // Custom data `x` is 1 for a left foot (`footprint.gdshader` mirrors it).
    multimesh.set_use_custom_data(true);
    multimesh.set_mesh(&plane);
    let mut node = MultiMeshInstance3D::new_alloc();
    node.set_name(&format!("SurvivalFootprints{print}"));
    node.set_multimesh(&multimesh);
    node.set_cast_shadows_setting(geometry_instance_3d::ShadowCastingSetting::OFF);
    parent.add_child(&node);
    Ok((node, multimesh))
}

/// Where a print of `length` × `width` yards lies at `position` facing `facing`: its
/// centre on the ground `floor` finds and its plane through the ground under its toe,
/// heel and sides. The plane's local +Z (its texture's top) runs along the facing, local
/// +X to the maker's left.
fn print_transform(
    position: Vector3,
    facing: f32,
    [length, width]: [f32; 2],
    floor: &dyn Fn(Vector3) -> Option<f32>,
) -> Transform3D {
    // Units face `(sin yaw, 0, cos yaw)`; with +Y up their left is `(cos yaw, 0, -sin yaw)`.
    let forward = Vector3::new(facing.sin(), 0.0, facing.cos());
    let left = Vector3::new(facing.cos(), 0.0, -facing.sin());
    let centre = floor(position + Vector3::UP * FLOOR_SEARCH).unwrap_or(position.y);
    let ground = |offset: Vector3| {
        floor(position + offset + Vector3::UP * FLOOR_SEARCH)
            .filter(|height| (height - centre).abs() < FLOOR_SEARCH)
            .unwrap_or(centre)
    };
    let along = forward * length
        + Vector3::UP * (ground(forward * (length / 2.0)) - ground(-forward * (length / 2.0)));
    let across =
        left * width + Vector3::UP * (ground(left * (width / 2.0)) - ground(-left * (width / 2.0)));
    let up = along.cross(across).normalized();
    let origin = Vector3::new(position.x, centre, position.z) + up * GROUND_OFFSET;
    Transform3D::new(Basis::from_cols(across, up, along), origin)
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
    let size = print_size(print)?;
    let (_, multimesh) = layer.node.as_mut().expect("built above");
    multimesh.set_instance_count(layer.prints.len() as i32);
    for (index, footprint) in layer.prints.iter().enumerate() {
        let transform = print_transform(footprint.position, footprint.facing, size, floor);
        multimesh.set_instance_transform(index as i32, transform);
        let foot = if footprint.left { 1.0 } else { 0.0 };
        multimesh.set_instance_custom_data(index as i32, Color::from_rgba(foot, 0.0, 0.0, 0.0));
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
            left: false,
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
    fn a_blizzard_fills_every_print_within_its_minutes() {
        let now = Instant::now();
        let mut prints = Footprints::default();
        prints.receive(
            SurvivalFootprints {
                world_id: 1,
                lifetime_minutes: 60.0,
                footprints: vec![footprint(-9465.0, 0.0), footprint(-9460.0, 58.0)],
            },
            0.2,
            now,
        );
        // Ten game minutes are 50 real seconds; the print with two minutes left keeps them.
        prints.fill_within(10.0, 0.2, now);
        let expiries: Vec<_> = prints.layers[&1]
            .prints
            .iter()
            .map(|print| print.expires)
            .collect();
        assert_eq!(
            expiries,
            vec![
                Some(now + Duration::from_secs(50)),
                Some(now + Duration::from_secs(10))
            ]
        );
        assert_eq!(prints.next_expiry, Some(now + Duration::from_secs(10)));
        // A held clock keeps them.
        let mut held = Footprints::default();
        held.receive(
            SurvivalFootprints {
                world_id: 1,
                lifetime_minutes: 60.0,
                footprints: vec![footprint(-9465.0, 0.0)],
            },
            0.0,
            now,
        );
        held.fill_within(10.0, 0.0, now);
        assert_eq!(held.layers[&1].prints[0].expires, None);
    }

    #[test]
    fn a_print_lies_toe_forward_on_the_slope_under_it() {
        let size = print_size(1).unwrap();
        let at = Vector3::new(-9465.0, 56.0, -74.0);
        // Level ground facing east (+X): the toe runs along +X, the maker's left is −Z.
        let level = print_transform(at, std::f32::consts::FRAC_PI_2, size, &|_| Some(55.5));
        assert!((level.basis.col_c() - Vector3::new(size[0], 0.0, 0.0)).length() < 1e-5);
        assert!((level.basis.col_a() - Vector3::new(0.0, 0.0, -size[1])).length() < 1e-5);
        assert!((level.basis.col_b() - Vector3::UP).length() < 1e-5);
        assert!((level.origin - Vector3::new(-9465.0, 55.53, -74.0)).length() < 1e-3);
        // Ground rising half a yard a yard to the east: the toe is higher than the heel,
        // the print's up leans west.
        let slope = |point: Vector3| Some(56.0 + 0.5 * (point.x + 9465.0));
        let tilted = print_transform(at, std::f32::consts::FRAC_PI_2, size, &slope);
        assert!((tilted.basis.col_c().y - 0.5 * size[0]).abs() < 1e-3);
        assert!(tilted.basis.col_b().x < -0.4 && tilted.basis.col_b().y > 0.85);
        // A wall's top far above one side is not ground: that side lies level.
        let ledge = |point: Vector3| Some(if point.z < -74.1 { 60.0 } else { 56.0 });
        let beside = print_transform(at, std::f32::consts::FRAC_PI_2, size, &ledge);
        assert!((beside.basis.col_b() - Vector3::UP).length() < 1e-5);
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
