//! Native M2/BLP conversion with authored batch resolution and materials.
pub(crate) mod appearance;
pub(crate) mod attachments;
pub(crate) mod batch_merge;
pub(crate) mod client_receipts;
pub(crate) mod creature;
pub(crate) mod creature_template;
pub(crate) mod equipment;
pub(crate) mod m2_lights;
pub(crate) mod material;
pub(crate) mod model_kind;
#[cfg(test)]
#[path = "model_parser_isolation_tests.rs"]
mod parser_isolation_tests;
pub(crate) mod player;
mod player_bone_set;
mod player_request;
pub(crate) mod uv_animation;
use std::{cell::RefCell, collections::HashMap, fs, path::Path};

use crate::animation::WowAnimationPlayer;
use game_engine_core::{blp, m2};
use godot::{
    classes::{
        ArrayMesh, Image, MeshInstance3D, Node3D, ProjectSettings, RefCounted, ShaderMaterial,
        Skeleton3D, Skin, image, mesh,
    },
    prelude::*,
};

use osso_asset_resolver::{AssetResolverConfig, CascListfileResolver};

#[derive(GodotClass)]
#[class(base = RefCounted)]
pub struct WowAssetLoader {
    base: Base<RefCounted>,
    /// The world's unit visuals, made on the first `load_world_creature_display`.
    world: Option<crate::world_models::WorldModels>,
}

#[godot_api]
impl IRefCounted for WowAssetLoader {
    fn init(base: Base<RefCounted>) -> Self {
        Self { base, world: None }
    }
}

#[godot_api]
impl WowAssetLoader {
    #[func]
    fn decode_blp(&self, bytes: PackedByteArray) -> VarDictionary {
        result_image(blp::decode_rgba(bytes.as_slice()))
    }

    #[func]
    fn load_blp(&self, path: GString) -> VarDictionary {
        result_image(read_asset(&path).and_then(|data| blp::decode_rgba(&data)))
    }

    /// Compiles the next used shader (`shader_warmup::compile_next`): `{compiled}`, false
    /// once none remain, or `{error}`.
    #[func]
    fn compile_next_used_shader(&self) -> VarDictionary {
        match crate::shader_warmup::compile_next() {
            Ok(compiled) => {
                let mut result = VarDictionary::new();
                result.set("compiled", compiled);
                result
            }
            Err(error) => error_result(error),
        }
    }

    #[func]
    fn load_m2(&self, path: GString) -> VarDictionary {
        model_result(load_model_node(&path))
    }

    #[func]
    fn load_m2_with_skin_fdids(
        &self,
        path: GString,
        skin_fdids: PackedInt64Array,
    ) -> VarDictionary {
        let slots = parse_skin_texture_slots(skin_fdids.as_slice());
        model_result(slots.and_then(|slots| load_model_node_with_skin_fdids(&path, &slots)))
    }

    /// Offline preview of a source-selected display through the world's complete model/appearance path.
    #[func]
    fn load_creature_display(&self, display_id: i64) -> VarDictionary {
        let loaded = u32::try_from(display_id)
            .map_err(|_| format!("Invalid creature display {display_id}"))
            .and_then(|display| {
                let models = crate::world_models::WorldModels::new(player_request::data_root());
                models.load_display_preview(display)
            });
        match loaded {
            Ok(node) => {
                let mut result = VarDictionary::new();
                result.set("node", &node);
                result
            }
            Err(error) => error_result(error),
        }
    }

    /// A creature display holding `items` (`player_request::equipment`) placed for `sheath`
    /// (0 unarmed, 1 melee, 2 ranged), built as the world builds a unit's visual: a display
    /// and items this loader built before instantiate its first visual's template
    /// (`WorldModels::build_world_visual`).
    #[func]
    fn load_world_creature_display(
        &mut self,
        display_id: i64,
        items: VarArray,
        sheath: i64,
    ) -> VarDictionary {
        let models = self.world.get_or_insert_with(|| {
            crate::world_models::WorldModels::new(player_request::data_root())
        });
        let loaded = u32::try_from(display_id)
            .map_err(|_| format!("Invalid creature display {display_id}"))
            .and_then(|display| {
                let items = player_request::equipment(&items)?;
                let sheath = player_request::sheath_state(sheath)?;
                models.load_world_display(display, &items, sheath)
            });
        match loaded {
            Ok(node) => {
                let mut result = VarDictionary::new();
                result.set("node", &node);
                result
            }
            Err(error) => error_result(error),
        }
    }

    /// Release the map's shared resources as a map change does (`GameClient`'s loading
    /// screen and world transfer).
    #[func]
    fn release_map_resources(&mut self) {
        release_map_resource_caches(self.world.as_mut());
    }

    /// `display_id` holding `items` placed for `sheath`, through the world's visual request
    /// (`WorldModels::request_world` then `poll` in the same call): `ready` is whether it was
    /// ready at once, which only a template's answer is (a worker load arrives in a later
    /// frame), and `node` its visual when it was.
    #[func]
    fn request_world_creature_display(
        &mut self,
        display_id: i64,
        items: VarArray,
        sheath: i64,
    ) -> VarDictionary {
        let models = self.world.get_or_insert_with(|| {
            crate::world_models::WorldModels::new(player_request::data_root())
        });
        let requested = u32::try_from(display_id)
            .map_err(|_| format!("Invalid creature display {display_id}"))
            .and_then(|display| {
                let appearance = crate::world_models::UnitAppearance::Creature {
                    display_id: display,
                    items: player_request::equipment(&items)?,
                };
                let sheath = player_request::sheath_state(sheath)?;
                let request = models.request_world(&appearance, sheath);
                let ready = models.poll().into_iter().find(|(id, _)| *id == request);
                ready
                    .map(|(_, parts)| {
                        parts.and_then(|parts| models.build_world_visual(parts, None, None))
                    })
                    .transpose()
            });
        match requested {
            Ok(node) => {
                let mut result = VarDictionary::new();
                result.set("ready", node.is_some());
                if let Some(node) = node {
                    result.set("node", &node);
                }
                result
            }
            Err(error) => error_result(error),
        }
    }

    /// The attachment point `id` of the model root `model` as world code reaches it
    /// (`attachments::attachment_point`): made on first use, null when the model has none.
    #[func]
    fn attachment_point(&self, model: Gd<Node3D>, id: i64) -> Option<Gd<Node3D>> {
        attachments::attachment_point(&model, u32::try_from(id).ok()?)
    }

    #[func]
    fn asset_runtime_status(&self) -> VarDictionary {
        let resolver = creature::local_resolver(&player_request::data_root());
        let mut result = VarDictionary::new();
        result.set("mode", format!("{:?}", resolver.runtime_mode()));
        result.set(
            "forbidden_casc_accesses",
            osso_asset_resolver::forbidden_casc_access_count() as i64,
        );
        result
    }

    /// The player `race`/`sex`/`class` wearing `items` (`player_request::equipment`),
    /// built by the world's player loader: `{node}` or `{error}`.
    #[func]
    fn load_player(&self, race: i64, sex: i64, class: i64, items: VarArray) -> VarDictionary {
        let loaded = player_request::player(race, sex, class).and_then(|player| {
            let equipment = player_request::equipment(&items)?;
            player::load_player_model(&player_request::data_root(), &player, &equipment)
        });
        match loaded {
            Ok(node) => {
                let mut result = VarDictionary::new();
                result.set("node", &node);
                result
            }
            Err(error) => error_result(error),
        }
    }

    /// `load_player` with customization `choices`, a dictionary of ChrCustomizationOption
    /// ID to ChrCustomizationChoice ID, set as character creation and the barber do.
    #[func]
    fn load_player_customized(
        &self,
        race: i64,
        sex: i64,
        class: i64,
        items: VarArray,
        choices: VarDictionary,
    ) -> VarDictionary {
        let loaded = player_request::player(race, sex, class)
            .and_then(|player| player_request::customized(player, &choices))
            .and_then(|player| {
                let equipment = player_request::equipment(&items)?;
                player::load_player_model(&player_request::data_root(), &player, &equipment)
            });
        match loaded {
            Ok(node) => {
                let mut result = VarDictionary::new();
                result.set("node", &node);
                result
            }
            Err(error) => error_result(error),
        }
    }

    /// Place `model`'s weapons (`items`, as given to `load_player`) for sheath state
    /// `sheath` (0 sheathed, 1 melee drawn, 2 ranged drawn); "" or the error.
    #[func]
    fn place_player_weapons(&self, model: Gd<Node3D>, items: VarArray, sheath: i64) -> GString {
        let placed = player_request::sheath_state(sheath).and_then(|sheath| {
            let equipment = player_request::equipment(&items)?;
            player_request::place_player_weapons(&model, &equipment, sheath)
        });
        GString::from(placed.err().unwrap_or_default().as_str())
    }
}

fn parse_skin_texture_slots(values: &[i64]) -> Result<[u32; 3], String> {
    let [first, second, third] = values else {
        return Err("Expected exactly three creature skin texture FDIDs".into());
    };
    let convert = |value| u32::try_from(value).map_err(|_| format!("Invalid texture FDID {value}"));
    Ok([convert(*first)?, convert(*second)?, convert(*third)?])
}

fn model_result(result: Result<(Gd<Node3D>, PackedInt32Array), String>) -> VarDictionary {
    match result {
        Ok((node, missing)) => {
            let mut result = VarDictionary::new();
            result.set("node", &node);
            result.set("missing_texture_fdids", &missing);
            result
        }
        Err(error) => error_result(error),
    }
}

fn error_result(error: String) -> VarDictionary {
    let mut result = VarDictionary::new();
    result.set("error", error);
    result
}

fn global_path(path: &GString) -> String {
    ProjectSettings::singleton()
        .globalize_path(path)
        .to_string()
}

fn read_asset(path: &GString) -> Result<Vec<u8>, String> {
    fs::read(global_path(path)).map_err(|err| format!("Cannot read {path}: {err}"))
}

pub(crate) fn read_model(path: &GString) -> Result<m2::Model, String> {
    read_model_file(Path::new(&global_path(path)))
}

/// Read the M2's primary SFID and retain its product/build directory.
pub(crate) fn read_primary_skin_path(model_path: &str) -> Result<String, String> {
    let path = Path::new(model_path);
    let model = fs::read(path).map_err(|error| format!("Cannot read {model_path}: {error}"))?;
    let references = m2::parse_asset_references(&model)?;
    Ok(primary_skin_path(path, &references)?
        .to_string_lossy()
        .into_owned())
}

pub(super) fn dependent_asset_path(
    asset_path: &Path,
    fdid: u32,
    kind: &str,
) -> Result<std::path::PathBuf, String> {
    let asset_root = asset_path
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| format!("Asset {} has no asset root", asset_path.display()))?;
    let Some((root, identity)) = published_model_identity(asset_root)? else {
        return Ok(asset_path.with_file_name(format!("{fdid}.{kind}")));
    };
    let product = match identity.product() {
        "wow" => game_engine_core::asset_product::AssetProduct::Retail,
        "wow_classic_beta" => game_engine_core::asset_product::AssetProduct::Forever,
        other => return Err(format!("Unsupported asset product {other}")),
    };
    Ok(root.join(client_receipts::load_or_extract_receipt(&root, product, fdid, kind)?.path))
}

fn primary_skin_path(
    model_path: &Path,
    references: &m2::AssetReferences,
) -> Result<std::path::PathBuf, String> {
    let fdid = references
        .skin_fdids
        .first()
        .ok_or_else(|| format!("{}: no primary SFID", model_path.display()))?;
    dependent_asset_path(model_path, *fdid, "skin")
}

/// Parse an M2 with its SFID skin, optional SKID skeleton and AFID animations.
/// No engine calls, so a worker thread can run it.
pub(crate) fn read_model_file(model_path: &Path) -> Result<m2::Model, String> {
    let read = |path: &Path| {
        let _io = crate::profile::span(|| "phase.asset_io.m2".to_owned());
        fs::read(path).map_err(|err| format!("Cannot read {}: {err}", path.display()))
    };
    let model = read(model_path)?;
    let references = m2::parse_asset_references(&model)?;
    let resolver = model_asset_resolver(model_path)?;
    let skin_fdid = references
        .skin_fdids
        .first()
        .copied()
        .ok_or_else(|| format!("{}: no primary SFID", model_path.display()))?;
    let skin_destination = model_path.with_file_name(format!("{skin_fdid}.skin"));
    let skin_path = creature::cache_required(&resolver, skin_fdid, &skin_destination)?;
    let skin = read(&skin_path)?;
    let skeleton = references
        .skeleton_fdid
        .map(|fdid| {
            let destination = model_path.with_file_name(format!("{fdid}.skel"));
            let path = creature::cache_required(&resolver, fdid, &destination)?;
            read(&path)
        })
        .transpose()?;
    let parent = skeleton
        .as_deref()
        .map(game_engine_core::asset::m2_format::parser::parent_skeleton_fdid)
        .transpose()?
        .flatten()
        .map(|fdid| {
            let destination = model_path.with_file_name(format!("{fdid}.skel"));
            let path = creature::cache_required(&resolver, fdid, &destination)?;
            read(&path)
        })
        .transpose()?;
    let _parse = crate::profile::span(|| "phase.m2_parse".to_owned());
    let mut animation_error = None;
    let mut load_anim = |fdid| match read_animation_asset(model_path, fdid, &resolver) {
        Ok(bytes) => bytes,
        Err(error) => {
            animation_error.get_or_insert(error);
            None
        }
    };
    let parsed = m2::parse_model_with_skeleton(&model, &skin, skeleton.as_deref(), &mut load_anim)
        .and_then(|mut parsed| {
            if let Some(bytes) = parent.as_deref() {
                let metadata = m2::parse_parent_animation(&model, bytes, |_| None)?;
                if m2::parent_animation_supported(&parsed, &metadata) {
                    parsed.parent_animation =
                        Some(m2::parse_parent_animation(&model, bytes, &mut load_anim)?);
                } else {
                    warn_unsupported_parent_once(model_path);
                }
            }
            Ok(parsed)
        });
    // The parser's optional callback cannot carry a required-file error.
    if let Some(error) = animation_error {
        return Err(error);
    }
    parsed
}

fn warn_unsupported_parent_once(model_path: &Path) {
    use std::{
        collections::HashSet,
        path::PathBuf,
        sync::{Mutex, OnceLock},
    };
    static WARNED: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    let mut warned = WARNED
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .expect("parent hierarchy warnings");
    if warned.insert(model_path.to_owned()) {
        godot_warn!(
            "M2 {}: parent skeleton cannot supply a supported affine palette for the child bone indices; parent sequences are unsupported, child sequences remain available",
            model_path.display()
        );
    }
}

fn model_asset_resolver(model_path: &Path) -> Result<CascListfileResolver, String> {
    let asset_root = model_path
        .parent()
        .and_then(Path::parent)
        .ok_or("Model path has no asset root")?;
    model_asset_resolver_for_asset_root(asset_root)
}

pub(super) fn model_asset_resolver_for_asset_root(
    asset_root: &Path,
) -> Result<CascListfileResolver, String> {
    let mut config = AssetResolverConfig::new()
        .with_data_root(asset_root)
        .with_shared_data_root(asset_root);
    if let Some((root, identity)) = published_model_identity(asset_root)? {
        config = config
            .with_data_root(&root)
            .with_shared_data_root(&root)
            .with_identity(identity);
    }
    Ok(CascListfileResolver::new(config))
}

fn published_model_identity(
    asset_root: &Path,
) -> Result<Option<(std::path::PathBuf, osso_asset_resolver::AssetIdentity)>, String> {
    let Some(products) = asset_root
        .parent()
        .and_then(Path::parent)
        .filter(|path| path.file_name() == Some(std::ffi::OsStr::new("products")))
    else {
        return Ok(None);
    };
    let product = asset_root
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .ok_or("Published model path has no UTF-8 product")?;
    let build = asset_root
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Published model path has no UTF-8 build key")?;
    let root = products
        .parent()
        .ok_or("Published model path has no data root")?
        .to_owned();
    let identity = osso_asset_resolver::AssetIdentity::new(product, build)?;
    Ok(Some((root, identity)))
}

fn read_animation_asset(
    model_path: &Path,
    fdid: u32,
    resolver: &CascListfileResolver,
) -> Result<Option<Vec<u8>>, String> {
    let path = dependent_asset_path(model_path, fdid, "anim")?;
    let cached = if path.is_file() {
        Some(path.clone())
    } else {
        Some(creature::cache_required(
            resolver,
            fdid,
            &model_path.with_file_name(format!("{fdid}.anim")),
        )?)
    };
    let loaded = cached
        .ok_or_else(|| format!("Cannot extract animation to {}", path.display()))
        .and_then(|path| fs::read(path).map_err(|error| error.to_string()));
    Ok(loaded
        .map_err(|error| {
            godot_warn!(
                "M2 {}: .anim FDID {fdid}: {error}; its sequence has no keyframes",
                model_path.display()
            );
        })
        .ok())
}

fn result_image(decoded: Result<blp::RgbaImage, String>) -> VarDictionary {
    match decoded.and_then(image_from_rgba) {
        Ok(image) => {
            let mut result = VarDictionary::new();
            result.set("image", &image);
            result
        }
        Err(error) => error_result(error),
    }
}

fn image_from_rgba(decoded: blp::RgbaImage) -> Result<Gd<Image>, String> {
    let pixels = PackedByteArray::from(decoded.pixels.as_slice());
    Image::create_from_data(
        decoded.width as i32,
        decoded.height as i32,
        false,
        image::Format::RGBA8,
        &pixels,
    )
    .ok_or_else(|| "Godot rejected decoded BLP image".into())
}

/// A WoW model-space vector in the model root's Godot axes.
pub(crate) fn wow_vec3(value: [f32; 3]) -> Vector3 {
    Vector3::new(value[0], value[2], -value[1])
}

/// Root metadata: the M2 header bounding box in the model root's axes.
pub(crate) const M2_BOUNDS_META: &str = "m2_bounds";
/// Authored MD20 collision bounds, when the model has static collision geometry.
pub(crate) const M2_COLLISION_BOUNDS_META: &str = "m2_collision_bounds";
/// Root metadata: the bind-pose above-character attachment (`m2::above_character_position`)
/// in the model root's axes, on models that have one.
pub(crate) const M2_ABOVE_CHARACTER_META: &str = "m2_above_character";
/// Model-root metadata: a player bind point or an NPC's non-attachment nameplate offset.
pub(crate) const NAMEPLATE_ANCHOR_META: &str = "nameplate_anchor";
/// Exact model-loader input identifier for semantic scene exports.
pub(crate) const M2_SOURCE_META: &str = "m2_source_path";
/// Batch metadata: the skin section's mesh part (geoset) ID.
const M2_MESH_PART_META: &str = "m2_mesh_part";
/// Batch metadata: the skin submesh the batch draws.
const M2_SUBMESH_META: &str = "m2_submesh";
/// Batch metadata on opaque batches: batches of one model with the same group bind
/// identical materials (`batch_merge`).
const M2_MERGE_GROUP_META: &str = "m2_merge_group";

fn m2_bounds(model: &m2::Model) -> Aabb {
    wow_aabb(model.bounding_box_min, model.bounding_box_max)
}

/// A WoW model-local (min, max) box in engine axes.
pub(crate) fn wow_aabb(min: [f32; 3], max: [f32; 3]) -> Aabb {
    let [min_x, min_y, min_z] = min;
    let [max_x, max_y, max_z] = max;
    // `wow_vec3` negates WoW Y into engine -Z, so the extremes swap on that axis.
    let min = Vector3::new(min_x, min_z, -max_y);
    let max = Vector3::new(max_x, max_z, -min_y);
    Aabb::new(min, max - min)
}

pub(crate) fn build_skeleton(bones: &[m2::Bone]) -> (Gd<Skeleton3D>, Option<Gd<Skin>>) {
    let mut skeleton = Skeleton3D::new_alloc();
    skeleton.set_name("Skeleton3D");
    // M2 skeletons have no SkeletonModifier3D; the default idle mode still runs an
    // internal process per skeleton every frame, about 20 ms for Stormwind's 8k doodads.
    skeleton.set_modifier_callback_mode_process(
        godot::classes::skeleton_3d::ModifierCallbackModeProcess::MANUAL,
    );
    if bones.is_empty() {
        return (skeleton, None);
    }
    let mut skin = Skin::new_gd();
    for i in 0..bones.len() {
        skeleton.add_bone(&format!("Bone{i}"));
    }
    for (i, bone) in bones.iter().enumerate() {
        let pivot = wow_vec3(bone.pivot);
        let parent = bone.parent_bone_id as i32;
        let local = if parent >= 0 {
            pivot - wow_vec3(bones[parent as usize].pivot)
        } else {
            pivot
        };
        skeleton.set_bone_parent(i as i32, parent);
        skeleton.set_bone_rest(i as i32, Transform3D::IDENTITY.translated(local));
        skeleton.set_bone_pose_position(i as i32, local);
        skin.add_bind(i as i32, Transform3D::IDENTITY.translated(-pivot));
    }
    (skeleton, Some(skin))
}

pub fn load_model_node(path: &GString) -> Result<(Gd<Node3D>, PackedInt32Array), String> {
    load_model_node_with_skin_fdids(path, &[0; 3])
}

pub(crate) fn load_model_node_with_skin_fdids(
    path: &GString,
    skin_texture_fdids: &[u32],
) -> Result<(Gd<Node3D>, PackedInt32Array), String> {
    load_model_node_with_appearance(path, skin_texture_fdids, None)
}

pub(super) fn load_model_node_with_appearance(
    path: &GString,
    skin_texture_fdids: &[u32],
    appearance: Option<&appearance::PreparedAppearance>,
) -> Result<(Gd<Node3D>, PackedInt32Array), String> {
    let model = read_model(path)?;
    build_model(&model, path, skin_texture_fdids, appearance)
}

pub(crate) fn build_model(
    model: &m2::Model,
    path: &GString,
    skin_texture_fdids: &[u32],
    appearance: Option<&appearance::PreparedAppearance>,
) -> Result<(Gd<Node3D>, PackedInt32Array), String> {
    build_model_filtered(model, path, skin_texture_fdids, appearance, |_| true)
}

pub(super) fn build_model_filtered(
    model: &m2::Model,
    path: &GString,
    skin_texture_fdids: &[u32],
    appearance: Option<&appearance::PreparedAppearance>,
    allowed: impl Fn(u16) -> bool,
) -> Result<(Gd<Node3D>, PackedInt32Array), String> {
    build_model_filtered_with_textures(model, path, skin_texture_fdids, appearance, None, allowed)
}

/// Equipment supplies per-type item materials without changing character geoset selection.
pub(super) fn build_model_filtered_with_textures(
    model: &m2::Model,
    path: &GString,
    skin_texture_fdids: &[u32],
    appearance: Option<&appearance::PreparedAppearance>,
    textures: Option<&HashMap<u32, Gd<godot::classes::ImageTexture>>>,
    allowed: impl Fn(u16) -> bool,
) -> Result<(Gd<Node3D>, PackedInt32Array), String> {
    let annotation = crate::terrain::elastic_tree::load_annotation(path)?;
    let mut missing = PackedInt32Array::new();
    let model_path = global_path(path);
    let resolver = model_asset_resolver(Path::new(&model_path))?;
    // Every batch is drawn: one whose opacity animates from zero appears later, and
    // the shader skips it while its opacity is zero (WebWowViewerCpp forEachVisibleMesh).
    let resolved: Vec<_> = m2::resolve_render_batches(model, skin_texture_fdids, true, |fdid| {
        resolver.resolve_path(fdid)
    })?
    .into_iter()
    .filter(|batch| allowed(batch.mesh_part_id))
    .collect();
    let tracks = game_engine_core::m2_material::MaterialTracks::of(model);
    let mut batches = Vec::new();
    let mut shared = Vec::new();
    let span = crate::profile::span(|| "model.load_batches".to_owned());
    let context = BatchLoadContext {
        model,
        resolver: &resolver,
        tracks: &tracks,
        skin_texture_fdids,
        path,
        appearance,
        textures,
    };
    for (batch_index, batch) in resolved.iter().enumerate() {
        if let Some(loaded) = load_batch(&context, batch, &mut missing, &mut shared)? {
            batches.push((batch_index, batch.submesh_index, batch.mesh_part_id, loaded));
        }
    }
    drop(span);
    let span = crate::profile::span(|| "model.skeleton".to_owned());
    let (mut skeleton, skin) = build_skeleton(&model.bones);
    if let Err(error) = attachments::record_attachments(&mut skeleton, model) {
        skeleton.free();
        return Err(error);
    }
    drop(span);
    let span = crate::profile::span(|| "model.animation_player".to_owned());
    let player = if model.sequences.is_empty() {
        None
    } else {
        match WowAnimationPlayer::from_model(model, skeleton.clone()) {
            Ok(mut player) => {
                player.set_name("M2Animation");
                Some(player)
            }
            Err(error) => {
                skeleton.free();
                return Err(error);
            }
        }
    };
    drop(span);
    let material_animation = uv_animation::WowMaterialAnimation::from_batches(
        tracks,
        batches
            .iter()
            .map(|(_, _, _, batch)| (batch.material.clone(), batch.binding.clone())),
    );
    let bounds = m2_bounds(model);
    let mut root = Node3D::new_alloc();
    root.set_meta(M2_BOUNDS_META, &bounds.to_variant());
    if let Some(collision) = &model.collision {
        let bounds = wow_aabb(collision.bounds_min, collision.bounds_max);
        root.set_meta(M2_COLLISION_BOUNDS_META, &bounds.to_variant());
    }
    if let Some(position) = m2::above_character_position(model) {
        root.set_meta(M2_ABOVE_CHARACTER_META, &wow_vec3(position).to_variant());
    }
    root.set_meta(M2_SOURCE_META, &path.to_variant());
    root.add_child(&skeleton);
    let mut merge_keys: Vec<batch_merge::MergeKey> = Vec::new();
    let span = crate::profile::span(|| "model.batch_nodes".to_owned());
    for (batch_index, submesh, mesh_part, batch) in batches {
        let LoadedBatch {
            mesh,
            material,
            visible,
            merge,
            ..
        } = batch;
        let mut instance = MeshInstance3D::new_alloc();
        instance.set_name(&format!("Batch{batch_index}"));
        instance.set_meta(M2_MESH_PART_META, &i64::from(mesh_part).to_variant());
        instance.set_meta(M2_SUBMESH_META, &(submesh as i64).to_variant());
        if let Some(key) = merge {
            let group = merge_keys
                .iter()
                .position(|known| *known == key)
                .unwrap_or_else(|| {
                    merge_keys.push(key);
                    merge_keys.len() - 1
                });
            instance.set_meta(M2_MERGE_GROUP_META, &(group as i64).to_variant());
        }
        instance.set_mesh(&mesh);
        instance.set_visible(visible);
        if let Some(skin) = &skin {
            instance.set_skin(skin);
            instance.set_skeleton_path("../Skeleton3D");
            // Culled by the header box like WebWowViewerCpp `M2Object::createAABB` until the
            // animation player sets the playing sequence's bounds; without a custom AABB Godot
            // re-derives it from the bones after every pose write.
            instance.set_custom_aabb(bounds);
        }
        // Bound as the material override, which GeometryInstance3D clears from its
        // RenderingServer instance before releasing: a surface override is released
        // first, and freeing a batch that held its last reference before the instance
        // was next drawn read the freed material (godotengine/godot#85817).
        instance.set_material_override(&material);
        root.add_child(&instance);
    }
    drop(span);
    if let Some(mut player) = player {
        root.add_child(&player);
        player.bind_mut().apply_sequence_bounds();
    }
    if let Some(mut animation) = material_animation {
        animation.set_name("M2MaterialAnimation");
        root.add_child(&animation);
    }
    if let Some(lights) = m2_lights::WowM2Lights::from_model(model) {
        root.add_child(&lights);
    }
    if let Some(annotation) = annotation
        && let Err(error) =
            crate::terrain::elastic_tree::WowElasticTree::attach(&mut root, annotation)
    {
        root.free();
        return Err(error);
    }
    Ok((root, missing))
}

struct LoadedBatch {
    mesh: Gd<ArrayMesh>,
    material: Gd<ShaderMaterial>,
    binding: game_engine_core::m2_material::BatchBinding,
    visible: bool,
    merge: Option<batch_merge::MergeKey>,
}

/// A material one model build already made for a merge key, and the texture files its
/// load reported missing. Batches with equal keys bind identical, identically animated
/// materials (`batch_merge::MergeKey`), so they share one: a creature's sections built
/// one each (~120 for a Stormwind guard), most freed again by the merge.
struct SharedMaterial {
    key: batch_merge::MergeKey,
    material: Gd<ShaderMaterial>,
    missing: Vec<i32>,
}

struct BatchLoadContext<'a> {
    model: &'a m2::Model,
    resolver: &'a CascListfileResolver,
    tracks: &'a game_engine_core::m2_material::MaterialTracks,
    skin_texture_fdids: &'a [u32],
    path: &'a GString,
    appearance: Option<&'a appearance::PreparedAppearance>,
    textures: Option<&'a HashMap<u32, Gd<godot::classes::ImageTexture>>>,
}

fn load_batch(
    context: &BatchLoadContext<'_>,
    batch: &game_engine_core::m2_batch_data::ResolvedBatch,
    missing: &mut PackedInt32Array,
    shared: &mut Vec<SharedMaterial>,
) -> Result<Option<LoadedBatch>, String> {
    let BatchLoadContext {
        model,
        resolver,
        tracks,
        skin_texture_fdids,
        path,
        appearance,
        textures,
    } = *context;
    let submesh = model.submeshes.get(batch.submesh_index).ok_or_else(|| {
        format!(
            "Batch {} references absent submesh",
            batch.source_unit_index
        )
    })?;
    let unit = model
        .batches
        .get(batch.source_unit_index)
        .ok_or("Resolved batch has no skin batch")?;
    let binding = game_engine_core::m2_material::batch_binding(model, unit, skin_texture_fdids)?;
    let visible = appearance_shows(appearance, batch.mesh_part_id);
    check_required_replacement(batch, appearance)?;
    let projected_uv_rows = binding
        .projected_batch
        .then(|| {
            let arrays = m2::submesh_arrays(model, submesh)?;
            m2::projected_uv_rows(&arrays.positions, &arrays.uv)
        })
        .transpose()?;
    let missing_before = missing.len();
    let merge = if binding.projected_batch {
        None
    } else {
        batch_merge::MergeKey::of(batch, &binding)
    };
    let mut material = match merge
        .as_ref()
        .and_then(|key| shared.iter().find(|known| known.key == *key))
    {
        Some(known) => {
            missing.extend(known.missing.iter().copied());
            known.material.clone()
        }
        None => {
            let _span =
                crate::profile::span(|| format!("model.load_material {}", batch.submesh_index));
            let material = material::load_material(
                resolver,
                tracks,
                batch,
                &binding,
                path,
                missing,
                textures.or_else(|| appearance.map(|appearance| &appearance.textures)),
            )?;
            if let Some(key) = &merge {
                shared.push(SharedMaterial {
                    key: key.clone(),
                    material: material.clone(),
                    missing: missing.as_slice()[missing_before..].to_vec(),
                });
            }
            material
        }
    };
    if let Some(rows) = projected_uv_rows {
        material.set_shader_parameter(
            "projected_uv_row_1",
            &Vector4::from_array(rows[0]).to_variant(),
        );
        material.set_shader_parameter(
            "projected_uv_row_2",
            &Vector4::from_array(rows[1]).to_variant(),
        );
    }
    let active = match appearance.and_then(|appearance| {
        appearance
            .inactive_npc_texture_types
            .as_ref()
            .map(|inactive| (appearance, inactive))
    }) {
        Some((appearance, inactive)) => {
            let missing_files: Vec<_> = missing.as_slice()[missing_before..]
                .iter()
                .map(|fdid| *fdid as u32)
                .collect();
            appearance::npc_pass_active(
                &binding.texture_types,
                &binding.textures,
                inactive,
                &appearance.textures,
                visible,
                &missing_files,
            )
            .map_err(|error| format!("NPC batch {}: {error}", batch.source_unit_index))?
        }
        None => true,
    };
    // Required file-backed slots must succeed even when another slot omits the draw.
    if !active {
        return Ok(None);
    }
    let mesh = shared_batch_mesh(model, batch.submesh_index, path)?;
    Ok(Some(LoadedBatch {
        mesh,
        material,
        binding,
        visible,
        merge,
    }))
}

/// Whether `appearance` shows mesh part `part`; a model without one shows every part.
pub(super) fn appearance_shows(
    appearance: Option<&appearance::PreparedAppearance>,
    part: u16,
) -> bool {
    appearance.is_none_or(|appearance| {
        let visible = !appearance.hidden_geoset_ids.contains(&part)
            && game_engine_core::npc_appearance_selection_data::npc_geoset_visible(
                part,
                &appearance.selected_geosets,
                &appearance.authored_geosets,
            );
        game_engine_core::geoset_visibility_data::apply_exact_geoset_overrides(
            part,
            visible,
            &appearance.equipment_geosets,
        )
    })
}

/// A prepared body must bind its own body (1) and hair (6) textures.
fn check_required_replacement(
    batch: &game_engine_core::m2_batch_data::ResolvedBatch,
    appearance: Option<&appearance::PreparedAppearance>,
) -> Result<(), String> {
    let (Some(appearance), Some(kind)) = (appearance, batch.texture_type) else {
        return Ok(());
    };
    if matches!(kind, 1 | 6) && !appearance.textures.contains_key(&kind) {
        return Err(format!(
            "missing {} replacement texture type {kind} for batch {}",
            appearance.source, batch.source_unit_index
        ));
    }
    Ok(())
}

thread_local! {
    /// Batch meshes by model file and submesh: every placement and unit of a model draws
    /// the same vertex streams, so one mesh serves them all.
    static MESHES: RefCell<HashMap<(String, usize), Gd<ArrayMesh>>> =
        RefCell::new(HashMap::new());
}

fn shared_batch_mesh(
    model: &m2::Model,
    submesh_index: usize,
    path: &GString,
) -> Result<Gd<ArrayMesh>, String> {
    let key = (path.to_string(), submesh_index);
    if let Some(mesh) = MESHES.with_borrow(|meshes| meshes.get(&key).cloned()) {
        return Ok(mesh);
    }
    let sub = &model.submeshes[submesh_index];
    let _span = crate::profile::span(|| format!("model.build_batch_mesh {submesh_index}"));
    let mesh = build_batch_mesh(model, sub)?;
    MESHES.with_borrow_mut(|meshes| meshes.insert(key, mesh.clone()));
    Ok(mesh)
}

/// Release the resources a map built: meshes, textures, scenery materials and parsed
/// models are shared for the whole session, so a map change must clear them or the
/// session keeps every map alive. `models`' creature templates go with them: they hold
/// the map's meshes and instantiate from the parsed models cleared here.
pub(crate) fn release_map_resource_caches(models: Option<&mut crate::world_models::WorldModels>) {
    if let Some(models) = models {
        models.release_templates();
    }
    material::clear_world_resource_caches();
    clear_shared_meshes();
    creature::clear_model_caches();
}

pub(crate) fn clear_shared_meshes() {
    MESHES.with_borrow_mut(HashMap::clear);
    batch_merge::clear_merged_meshes();
}

/// Shared batch meshes and merged-unit meshes held for every model seen so far.
pub(crate) fn mesh_cache_counts() -> (usize, usize) {
    (
        MESHES.with_borrow(HashMap::len),
        batch_merge::merged_mesh_count(),
    )
}

pub(crate) fn build_batch_mesh(
    model: &m2::Model,
    sub: &m2::Submesh,
) -> Result<Gd<ArrayMesh>, String> {
    let _mesh = crate::profile::span(|| "phase.mesh_build.m2".to_owned());
    Ok(streams_mesh(&m2::submesh_arrays(model, sub)?))
}

/// One triangle surface of `streams`.
fn streams_mesh(streams: &m2::SubmeshArrays) -> Gd<ArrayMesh> {
    let vectors = |values: &[[f32; 3]]| {
        let values: Vec<_> = values.iter().copied().map(Vector3::from_array).collect();
        PackedVector3Array::from(values.as_slice())
    };
    let uvs = |values: &[[f32; 2]]| {
        let values: Vec<_> = values.iter().map(|&[u, v]| Vector2::new(u, v)).collect();
        PackedVector2Array::from(values.as_slice())
    };
    let positions = vectors(&streams.positions);
    let normals = vectors(&streams.normals);
    let uv = uvs(&streams.uv);
    let uv2 = uvs(&streams.uv2);
    let bones = PackedInt32Array::from(streams.bones.as_slice());
    let weights = PackedFloat32Array::from(streams.weights.as_slice());
    let local_indices = PackedInt32Array::from(streams.indices.as_slice());
    let mut arrays = VarArray::new();
    arrays.resize(mesh::ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(
        mesh::ArrayType::VERTEX.ord() as usize,
        &positions.to_variant(),
    );
    arrays.set(
        mesh::ArrayType::NORMAL.ord() as usize,
        &normals.to_variant(),
    );
    arrays.set(mesh::ArrayType::TEX_UV.ord() as usize, &uv.to_variant());
    arrays.set(mesh::ArrayType::TEX_UV2.ord() as usize, &uv2.to_variant());
    arrays.set(mesh::ArrayType::BONES.ord() as usize, &bones.to_variant());
    arrays.set(
        mesh::ArrayType::WEIGHTS.ord() as usize,
        &weights.to_variant(),
    );
    arrays.set(
        mesh::ArrayType::INDEX.ord() as usize,
        &local_indices.to_variant(),
    );
    let mut mesh = crate::rebuild_guard::new_array_mesh();
    mesh.add_surface_from_arrays(mesh::PrimitiveType::TRIANGLES, &arrays);
    crate::render_surface::store_render_surface_arrays(&mut mesh, &arrays);
    mesh
}
