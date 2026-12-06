//! Local-only creature model companions and textures for the native M2 loader.
type ListfileResolvers =
    LazyLock<Mutex<HashMap<(PathBuf, &'static str, String), Arc<CascListfileResolver>>>>;

use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

use game_engine_core::{
    blp,
    creature_display_data::{CreatureDisplay, display_geoset_visible},
    m2,
};
use godot::{classes::Node3D, prelude::*};
use osso_asset_resolver::{AssetResolverConfig, CascListfileResolver};

use super::{
    appearance::PreparedAppearance,
    appearance_shows, build_model_filtered,
    equipment::{attach_each_equipment, place_equipment},
    material::insert_shared_texture,
    read_model_file,
};
use crate::equipment_appearance_data::{RuntimeModelAppearance, model_attachment_id};

/// What a creature model holds: its display's armor item models and its virtual items.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct CreatureGear {
    /// Armor item models, at their slots' default attachments.
    pub(crate) armor_models: Vec<RuntimeModelAppearance>,
    /// Raw CDI geoset rows for a CMD-declared ordinary model; no character profile.
    pub(crate) extra_geosets: Option<Vec<(u16, u16)>>,
    /// Virtual item models, each with the attachment its sheath state places it on
    /// (`None`: not shown).
    pub(crate) items: Vec<(RuntimeModelAppearance, Option<u32>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FormCustomizationKey {
    pub(crate) race: u8,
    pub(crate) class: u8,
}

/// A creature display's model parsed and its textures decoded, off the main thread.
pub(crate) struct CreatureModelParts {
    pub(crate) model: Arc<CachedModel>,
    pub(crate) textures: DecodedTextures,
}

/// A file's complete namespace survives worker decode and GPU publication.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct TextureAddress {
    pub(crate) dir: PathBuf,
    pub(crate) fdid: u32,
}

pub(crate) type DecodedTextures = Vec<(TextureAddress, blp::GpuImage)>;

/// Worker: extract and parse the display's model and its armor and item models, and
/// decode their textures, so `build_creature_model` does no file work.
pub(crate) fn prepare_creature_model(
    data_root: &Path,
    display: &CreatureDisplay,
    gear: &CreatureGear,
) -> Result<CreatureModelParts, String> {
    let model = load_display_model_files(data_root, display)?;
    let resolver = authored_model_resolver(data_root, display.source_product, display.model_fdid)?;
    let fdids = cache_model_textures(&resolver, data_root, &display.skin_fdids, &model.model)?;
    let mut textures = decode_new_textures(model_asset_root(&model)?, &fdids)?;
    let items = gear
        .armor_models
        .iter()
        .chain(gear.items.iter().map(|(item, _)| item));
    for item in items {
        textures.extend(super::equipment::prepare_equipment_model(data_root, item)?);
    }
    Ok(CreatureModelParts { model, textures })
}

/// A creature model built one part per call, so no frame builds a whole creature: its
/// body (`body`), each armor and held item (`attach_next`), then their placement
/// (`finish`). A creature's geosets never change once built, so its body has no batch it
/// hides: no node, material or mesh.
pub(crate) struct CreatureBuild {
    model: Gd<Node3D>,
    missing: PackedInt32Array,
    /// Armor and held item models not attached yet, in attach order.
    pending: VecDeque<RuntimeModelAppearance>,
    /// Held items, each with the attachment it is placed on.
    held: Vec<(RuntimeModelAppearance, Option<u32>)>,
    model_fdid: u32,
    alpha: u8,
}

impl CreatureBuild {
    /// Main thread: the nodes of the display's `model` without its items; the decoded
    /// textures are inserted first (`insert_decoded_textures`).
    pub(crate) fn body(
        data_root: &Path,
        display: &CreatureDisplay,
        model: &CachedModel,
        appearance: Option<&PreparedAppearance>,
        gear: &CreatureGear,
    ) -> Result<Self, String> {
        let span = crate::profile::span(|| "creature.resolver".to_owned());
        let resolver =
            authored_model_resolver(data_root, display.source_product, display.model_fdid)?;
        drop(span);
        let path = GString::from(model.path.to_string_lossy().as_ref());
        let geosets = gear.extra_geosets.as_deref();
        let (model, missing) = build_model_filtered(
            &model.model,
            &path,
            &display.skin_fdids,
            appearance,
            |part| creature_shows(part, appearance, geosets),
        )?;
        let span = crate::profile::span(|| "creature.held_items".to_owned());
        let held: Vec<_> = held_items(&model, &resolver, &gear.items)
            .into_iter()
            .cloned()
            .collect();
        drop(span);
        let pending = gear
            .armor_models
            .iter()
            .chain(held.iter().map(|(item, _)| item))
            .cloned()
            .collect();
        Ok(Self {
            model,
            missing,
            pending,
            held,
            model_fdid: display.model_fdid,
            alpha: display.model_alpha,
        })
    }

    /// Main thread: attaches the next item to the body of `model`; `false` once every item
    /// is attached. An item that fails is reported, and the build goes on without it.
    pub(crate) fn attach_next(
        &mut self,
        data_root: &Path,
        model: &CachedModel,
    ) -> Result<bool, String> {
        let Some(item) = self.pending.pop_front() else {
            return Ok(false);
        };
        let _span = crate::profile::span(|| "creature.equipment".to_owned());
        let fdid = self.model_fdid;
        let report = |item: &RuntimeModelAppearance, error: String| {
            godot_error!(
                "Creature model {fdid}: {:?} item FDID {}: {error}",
                item.slot,
                item.fdid
            );
        };
        attach_each_equipment(
            &mut self.model,
            &model.model,
            data_root,
            std::slice::from_ref(&item),
            report,
        )?;
        Ok(true)
    }

    /// Main thread: the model with its held items placed, and the texture FDIDs it misses.
    pub(crate) fn finish(mut self) -> (Gd<Node3D>, PackedInt32Array) {
        for (item, attachment) in &self.held {
            if let Err(error) = place_equipment(&self.model, item.slot, *attachment) {
                godot_error!("Creature model {}: {error}", self.model_fdid);
            }
        }
        apply_display_alpha(&mut self.model, self.alpha);
        (self.model, self.missing)
    }

    /// Frees the nodes built so far.
    pub(crate) fn free(self) {
        self.model.free();
    }
}

/// Main thread: the nodes of the display's `model` with its armor and held items, in one
/// call (`CreatureBuild`).
pub(crate) fn build_creature_model(
    data_root: &Path,
    display: &CreatureDisplay,
    model: &CachedModel,
    appearance: Option<&PreparedAppearance>,
    gear: &CreatureGear,
) -> Result<(Gd<Node3D>, PackedInt32Array), String> {
    let mut build = CreatureBuild::body(data_root, display, model, appearance, gear)?;
    loop {
        match build.attach_next(data_root, model) {
            Ok(true) => {}
            Ok(false) => return Ok(build.finish()),
            Err(error) => {
                build.free();
                return Err(error);
            }
        }
    }
}

/// Whether a creature shows mesh part `part`: its appearance's geosets, then its display's
/// geoset rows (`extra_geosets`), which apply only to the model's own batches.
fn creature_shows(
    part: u16,
    appearance: Option<&PreparedAppearance>,
    geosets: Option<&[(u16, u16)]>,
) -> bool {
    let shown = appearance_shows(appearance, part);
    geosets.map_or(shown, |geosets| {
        display_geoset_visible(part, shown, geosets)
    })
}

/// Fade this visual's geometry, never materials shared with another creature.
fn apply_display_alpha(model: &mut Gd<Node3D>, alpha: u8) {
    let transparency = 1.0 - f32::from(alpha) / f32::from(u8::MAX);
    let meshes = model
        .find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done();
    for mesh in meshes.iter_shared() {
        mesh.cast::<godot::classes::MeshInstance3D>()
            .set_transparency(transparency);
    }
}

/// The virtual items `model` can hold: it has the attachment of the item's slot
/// (`model_attachment_id`). A transformed unit keeps its virtual items while it shows a
/// creature model without hands (Polymorph's sheep), which then holds none (inferred
/// from the retail client, where a sheep shows no weapons).
fn held_items<'a>(
    model: &Gd<Node3D>,
    resolver: &CascListfileResolver,
    items: &'a [(RuntimeModelAppearance, Option<u32>)],
) -> Vec<&'a (RuntimeModelAppearance, Option<u32>)> {
    items
        .iter()
        .filter(|(item, _)| {
            let Some(authored) = resolver.resolve_path(item.fdid) else {
                // Attaching reports the unresolved path.
                return true;
            };
            let id = model_attachment_id(item.slot, Path::new(&authored));
            super::attachments::attachment_point(model, id).is_some()
        })
        .collect()
}

pub(crate) fn load_display_model_files(
    data_root: &Path,
    display: &CreatureDisplay,
) -> Result<Arc<CachedModel>, String> {
    let resolver = authored_model_resolver(data_root, display.source_product, display.model_fdid)?;
    load_model_files(&resolver, data_root, display.model_fdid)
}

pub(crate) fn authored_model_resolver(
    data_root: &Path,
    product: game_engine_core::asset_product::AssetProduct,
    fdid: u32,
) -> Result<Arc<CascListfileResolver>, String> {
    authored_asset_resolver(data_root, product, fdid, "m2")
}

pub(crate) fn authored_asset_resolver(
    data_root: &Path,
    product: game_engine_core::asset_product::AssetProduct,
    fdid: u32,
    kind: &str,
) -> Result<Arc<CascListfileResolver>, String> {
    let receipt = super::client_receipts::load_or_extract_receipt(data_root, product, fdid, kind)?;
    let key = (
        data_root.to_owned(),
        product.as_str(),
        receipt.build_key.clone(),
    );
    // One resolver per data root and build: a resolver opens its listfile databases and
    // keeps their answers, so a new one per asset reopened them for each model, item and
    // texture (up to 20 ms of a creature's main-thread build on Windows).
    static RESOLVERS: ListfileResolvers = LazyLock::new(|| Mutex::new(HashMap::new()));
    if let Some(resolver) = RESOLVERS.lock().expect("asset resolvers").get(&key) {
        return Ok(Arc::clone(resolver));
    }
    let identity = osso_asset_resolver::AssetIdentity::new(product.as_str(), &receipt.build_key)?;
    let resolver = Arc::new(CascListfileResolver::new(
        AssetResolverConfig::new()
            .with_data_root(data_root)
            .with_shared_data_root(data_root)
            .with_identity(identity),
    ));
    Ok(Arc::clone(
        RESOLVERS
            .lock()
            .expect("asset resolvers")
            .entry(key)
            .or_insert(resolver),
    ))
}

pub(crate) fn load_asset_index(
    data_root: &Path,
) -> Result<Arc<game_engine_core::model_asset_index::ModelAssetIndex>, String> {
    use game_engine_core::model_asset_index::ModelAssetIndex;
    static INDEXES: LazyLock<Mutex<HashMap<PathBuf, Arc<ModelAssetIndex>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    if let Some(index) = INDEXES
        .lock()
        .expect("asset receipt indexes")
        .get(data_root)
        .cloned()
    {
        return Ok(index);
    }
    let index = Arc::new(ModelAssetIndex::load(data_root)?);
    INDEXES
        .lock()
        .expect("asset receipt indexes")
        .insert(data_root.to_owned(), Arc::clone(&index));
    Ok(index)
}

pub(crate) fn cache_authored_texture(
    data_root: &Path,
    texture: game_engine_core::asset_product::AssetTexture,
) -> Result<TextureAddress, String> {
    let resolver = authored_asset_resolver(data_root, texture.product, texture.fdid, "blp")?;
    let path = cache_required(
        &resolver,
        texture.fdid,
        &data_root.join(format!("textures/{}.blp", texture.fdid)),
    )?;
    let dir = path
        .parent()
        .ok_or("Texture path has no directory")?
        .to_owned();
    Ok(TextureAddress {
        dir,
        fdid: texture.fdid,
    })
}

/// Use each WMO texture's receipt when present; otherwise use its legacy flat path.
pub(crate) fn cache_wmo_texture(
    data_root: &Path,
    texture: game_engine_core::asset_product::AssetTexture,
) -> Result<TextureAddress, String> {
    if data_root.join("cache/model-asset-index.json").is_file()
        && load_asset_index(data_root)?
            .receipt(texture.product, texture.fdid, "blp")
            .is_ok()
    {
        return cache_authored_texture(data_root, texture);
    }
    let path = cache_required(
        &local_resolver(data_root),
        texture.fdid,
        &data_root.join(format!("textures/{}.blp", texture.fdid)),
    )?;
    let dir = path
        .parent()
        .ok_or("Texture path has no directory")?
        .to_owned();
    Ok(TextureAddress {
        dir,
        fdid: texture.fdid,
    })
}

/// Use a receipt's product/build namespace when present; legacy flat WMOs have no receipt.
pub(crate) fn wmo_resolver(
    data_root: &Path,
    product: game_engine_core::asset_product::AssetProduct,
    fdid: u32,
) -> Result<Arc<CascListfileResolver>, String> {
    if data_root.join("cache/model-asset-index.json").is_file()
        && load_asset_index(data_root)?
            .receipt(product, fdid, "wmo")
            .is_ok()
    {
        return authored_asset_resolver(data_root, product, fdid, "wmo");
    }
    Ok(Arc::new(local_resolver(data_root)))
}

pub(crate) fn local_resolver(data_root: &Path) -> CascListfileResolver {
    CascListfileResolver::new(
        AssetResolverConfig::new()
            .with_data_root(data_root)
            .with_shared_data_root(data_root),
    )
}

/// A model extracted from local CASC with its companions and parsed.
pub(crate) struct CachedModel {
    pub(crate) path: PathBuf,
    pub(crate) model: m2::Model,
}

pub(crate) fn model_asset_root(model: &CachedModel) -> Result<&Path, String> {
    asset_root(&model.path)
}

pub(crate) fn model_texture_dir(path: &Path) -> Result<PathBuf, String> {
    Ok(asset_root(path)?.join("textures"))
}

/// The asset root a model file lives under: `<root>/models/<fdid>.m2`.
pub(crate) fn asset_root(model_path: &Path) -> Result<&Path, String> {
    model_path
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| format!("Model {} has no asset root", model_path.display()))
}

/// Parsed models by `.m2` path: every unit, item and doodad of a model shares one parse.
static MODELS: LazyLock<Mutex<HashMap<PathBuf, Arc<CachedModel>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Parsed models held by the process-wide cache.
pub(crate) fn model_cache_entries() -> usize {
    MODELS.lock().expect("model cache").len()
}

/// Drop parsed models and the published-texture names when a world ends. Godot nodes still
/// hold the meshes and textures they use; without this, every map of a session kept its
/// models, and their textures could never be published again after the texture cache clear.
pub(crate) fn clear_model_caches() {
    MODELS.lock().expect("model cache").clear();
    PUBLISHED_TEXTURES
        .lock()
        .expect("published textures")
        .clear();
}

/// Model `fdid`, extracted and parsed once per process (workers load it ahead of the
/// main thread); a failure is not kept, so the next use tries again.
pub(crate) fn load_model_files(
    resolver: &CascListfileResolver,
    data_root: &Path,
    fdid: u32,
) -> Result<Arc<CachedModel>, String> {
    let destination = data_root.join("models").join(format!("{fdid}.m2"));
    let key = resolver.cache_path(&destination)?;
    if let Some(cached) = MODELS.lock().expect("model cache").get(&key) {
        return Ok(Arc::clone(cached));
    }
    let io = crate::profile::span(|| "phase.asset_io.m2_cache".to_owned());
    let path = cache_model_files(resolver, data_root, fdid)?;
    drop(io);
    let model = read_model_file(&path)?;
    let cached = Arc::new(CachedModel { path, model });
    MODELS
        .lock()
        .expect("model cache")
        .insert(key, Arc::clone(&cached));
    Ok(cached)
}

/// The parsed model whose files are at `path` (`CachedModel::path`, the cache key, and a
/// model root's `M2_SOURCE_META`), if a worker parsed it.
pub(crate) fn model_at(path: &Path) -> Option<Arc<CachedModel>> {
    MODELS.lock().expect("model cache").get(path).cloned()
}

/// Model `fdid` if a worker already parsed it (`load_model_files`), without file work.
pub(crate) fn cached_model(
    data_root: &Path,
    product: game_engine_core::asset_product::AssetProduct,
    fdid: u32,
) -> Result<Option<Arc<CachedModel>>, String> {
    let resolver = authored_model_resolver(data_root, product, fdid)?;
    let key = resolver.cache_path(&data_root.join("models").join(format!("{fdid}.m2")))?;
    Ok(MODELS.lock().expect("model cache").get(&key).cloned())
}

/// Only successfully published images suppress a later worker decode. A failed
/// prepare or decode cannot mark an image whose pixels never reached the GPU.
static PUBLISHED_TEXTURES: LazyLock<Mutex<HashSet<TextureAddress>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

pub(crate) fn decode_new_textures(
    data_root: &Path,
    fdids: &BTreeSet<u32>,
) -> Result<DecodedTextures, String> {
    let addresses = fdids.iter().map(|&fdid| TextureAddress {
        dir: data_root.join("textures"),
        fdid,
    });
    let resolver = super::model_asset_resolver_for_asset_root(data_root)?;
    decode_unpublished_textures_with_resolver(addresses, &resolver)
}

pub(crate) fn decode_unpublished_textures(
    addresses: impl IntoIterator<Item = TextureAddress>,
) -> Result<DecodedTextures, String> {
    let fresh = fresh_texture_addresses(addresses);
    let asset_roots = fresh
        .iter()
        .map(|address| {
            address.dir.parent().map(Path::to_owned).ok_or_else(|| {
                format!(
                    "Texture directory {} has no asset root",
                    address.dir.display()
                )
            })
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let resolvers = asset_roots
        .into_iter()
        .map(|asset_root| {
            let resolver = super::model_asset_resolver_for_asset_root(&asset_root)?;
            Ok((asset_root, resolver))
        })
        .collect::<Result<HashMap<_, _>, String>>()?;
    decode_textures_with_resolvers(fresh, &resolvers)
}

fn decode_unpublished_textures_with_resolver(
    addresses: impl IntoIterator<Item = TextureAddress>,
    resolver: &CascListfileResolver,
) -> Result<DecodedTextures, String> {
    let fresh = fresh_texture_addresses(addresses);
    fresh
        .into_iter()
        .map(|address| decode_texture_file(resolver, address))
        .collect()
}

fn fresh_texture_addresses(
    addresses: impl IntoIterator<Item = TextureAddress>,
) -> Vec<TextureAddress> {
    let published = PUBLISHED_TEXTURES.lock().expect("published textures");
    addresses
        .into_iter()
        .filter(|address| !published.contains(address))
        .collect()
}

fn decode_textures_with_resolvers(
    addresses: Vec<TextureAddress>,
    resolvers: &HashMap<PathBuf, CascListfileResolver>,
) -> Result<DecodedTextures, String> {
    addresses
        .into_iter()
        .map(|address| {
            let asset_root = address.dir.parent().ok_or_else(|| {
                format!(
                    "Texture directory {} has no asset root",
                    address.dir.display()
                )
            })?;
            let resolver = resolvers.get(asset_root).ok_or_else(|| {
                format!(
                    "No model resolver for texture asset root {}",
                    asset_root.display()
                )
            })?;
            decode_texture_file(resolver, address)
        })
        .collect()
}

fn decode_texture_file(
    resolver: &CascListfileResolver,
    address: TextureAddress,
) -> Result<(TextureAddress, blp::GpuImage), String> {
    let file = cache_required(
        resolver,
        address.fdid,
        &address.dir.join(format!("{}.blp", address.fdid)),
    )?;
    let io = crate::profile::span(|| "phase.asset_io.blp".to_owned());
    let bytes = fs::read(&file)
        .map_err(|error| format!("Texture {} at {}: {error}", address.fdid, file.display()))?;
    drop(io);
    let _decode = crate::profile::span(|| "phase.blp_decode.worker".to_owned());
    let image = blp::decode_gpu(&bytes)
        .map_err(|error| format!("Texture {} at {}: {error}", address.fdid, file.display()))?;
    Ok((address, image))
}

/// Main thread: retain the worker's namespace, never replace it with a caller's root.
pub(crate) fn publish_decoded_texture(
    address: TextureAddress,
    image: blp::GpuImage,
) -> Result<(), String> {
    insert_shared_texture(address.fdid, &address.dir, image)?;
    PUBLISHED_TEXTURES
        .lock()
        .expect("published textures")
        .insert(address);
    Ok(())
}

pub(crate) fn insert_decoded_textures(textures: DecodedTextures) -> Result<(), String> {
    for (address, image) in textures {
        publish_decoded_texture(address, image)?;
    }
    Ok(())
}

pub(crate) fn cache_model_files(
    resolver: &CascListfileResolver,
    data_root: &Path,
    model_fdid: u32,
) -> Result<PathBuf, String> {
    let models = data_root.join("models");
    let model_path = models.join(format!("{model_fdid}.m2"));
    let path = cache_required(resolver, model_fdid, &model_path)?;
    let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    super::model_kind::ModelKind::M2.validate_header(model_fdid, &bytes)?;
    let references = m2::parse_asset_references(&bytes)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let skin_fdid = references
        .skin_fdids
        .first()
        .copied()
        .ok_or_else(|| format!("{}: no primary SFID", path.display()))?;
    cache_required(
        resolver,
        skin_fdid,
        &models.join(format!("{skin_fdid}.skin")),
    )?;
    let skeleton = match references.skeleton_fdid {
        Some(skeleton_fdid) => {
            let skel_path = cache_required(
                resolver,
                skeleton_fdid,
                &models.join(format!("{skeleton_fdid}.skel")),
            )?;
            Some(
                fs::read(&skel_path)
                    .map_err(|error| format!("{}: {error}", skel_path.display()))?,
            )
        }
        None => None,
    };
    let parent = skeleton
        .as_deref()
        .map(game_engine_core::asset::m2_format::parser::parent_skeleton_fdid)
        .transpose()?
        .flatten()
        .map(|fdid| {
            let parent_path = cache_required(resolver, fdid, &models.join(format!("{fdid}.skel")))?;
            fs::read(&parent_path).map_err(|error| format!("{}: {error}", parent_path.display()))
        })
        .transpose()?;
    let mut anim_fdids = m2::external_anim_fdids(&bytes, skeleton.as_deref())
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if let Some(parent) = parent.as_deref() {
        anim_fdids.extend(m2::external_anim_fdids(&bytes, Some(parent))?);
        anim_fdids.sort_unstable();
        anim_fdids.dedup();
    }
    // A `.anim` that can't be extracted leaves its sequence without keyframes (read_model).
    for fdid in anim_fdids {
        let destination = models.join(format!("{fdid}.anim"));
        if let Err(error) = cache_required(resolver, fdid, &destination) {
            godot_error!("{}: .anim FDID {fdid}: {error}", path.display());
        }
    }
    Ok(path)
}

pub(crate) fn cache_required(
    resolver: &CascListfileResolver,
    fdid: u32,
    destination: &Path,
) -> Result<PathBuf, String> {
    let scoped = resolver.cache_path(destination)?;
    let kind = destination
        .extension()
        .and_then(|ext| ext.to_str())
        .ok_or_else(|| format!("Asset {} has no extension", destination.display()))?;
    let owner = super::dependent_asset_path(&scoped, fdid, kind)?;
    if owner == scoped {
        return resolver.ensure_cached_checked(fdid, destination);
    }
    let asset_root = owner
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| format!("Asset {} has no owner root", owner.display()))?;
    let (root, identity) = super::published_model_identity(asset_root)?
        .ok_or_else(|| format!("Asset {} has no owner identity", owner.display()))?;
    let owner_resolver = CascListfileResolver::new(
        AssetResolverConfig::new()
            .with_data_root(&root)
            .with_shared_data_root(&root)
            .with_identity(identity),
    );
    let directory = if kind == "blp" { "textures" } else { "models" };
    owner_resolver.ensure_cached_checked(fdid, &root.join(directory).join(format!("{fdid}.{kind}")))
}

/// Cache the local-CASC textures an already parsed model's batches and particles
/// reference; returns their FDIDs.
pub(crate) fn cache_model_textures(
    resolver: &CascListfileResolver,
    data_root: &Path,
    skin_fdids: &[u32],
    parsed: &m2::Model,
) -> Result<BTreeSet<u32>, String> {
    let textures = creature_texture_fdids(resolver, parsed, skin_fdids)?;
    for &fdid in &textures {
        let path = data_root.join("textures").join(format!("{fdid}.blp"));
        // Local-CASC misses remain optional; shipped misses fail the worker load.
        cache_required(resolver, fdid, &path)?;
    }
    Ok(textures)
}

fn creature_texture_fdids(
    resolver: &CascListfileResolver,
    model: &m2::Model,
    slots: &[u32],
) -> Result<BTreeSet<u32>, String> {
    // The same batches the native material binds, zero-opacity ones included.
    let batches =
        m2::resolve_render_batches(model, slots, true, |fdid| resolver.resolve_path(fdid))?;
    let mut textures = BTreeSet::from_iter(slots.iter().copied().filter(|fdid| *fdid != 0));
    for batch in batches {
        textures.extend(batch.texture_fdid);
        textures.extend(batch.texture_2_fdid);
        textures.extend(batch.extra_texture_fdids);
        textures.extend(batch.overlays.into_iter().map(|overlay| overlay.fdid));
    }
    textures.extend(crate::particles::ModelParticles::texture_fdids(model));
    for ribbon in &model.ribbon_emitters {
        for index in ribbon
            .texture_indices
            .iter()
            .take(ribbon.material_indices.len())
        {
            let fdid = model
                .texture_fdids
                .get(usize::from(*index))
                .ok_or_else(|| format!("Ribbon{} texture index{index} missing", ribbon.id))?;
            textures.insert(*fdid);
        }
    }
    Ok(textures)
}

#[cfg(test)]
#[path = "creature_isolation_tests.rs"]
mod isolation_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn cached_data_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    #[test]
    fn nether_drake_ribbon_texture_is_a_model_dependency() {
        let data = cached_data_root();
        let model = fs::read(data.join("models/125168.m2")).unwrap();
        let skin = fs::read(data.join("models/12516800.skin")).unwrap();
        let parsed = m2::parse_model(&model, &skin).unwrap();
        assert_eq!(parsed.ribbon_emitters.len(), 6);
        let textures = creature_texture_fdids(&local_resolver(&data), &parsed, &[0; 3]).unwrap();
        assert!(textures.contains(&1113849));
    }

    #[test]
    fn model_dependencies_load_from_their_individual_owner_builds() {
        use game_engine_core::asset_product::AssetProduct;
        use serde_json::json;

        let root = std::env::temp_dir().join(format!("model-owner-{}", std::process::id()));
        let model_key = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let owner_key = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let kinds = [
            (11, "m2"),
            (12, "skin"),
            (13, "skel"),
            (14, "anim"),
            (15, "blp"),
            (16, "wmo"),
            (17, "bone"),
        ];
        let mut rows = Vec::new();
        for (fdid, kind) in kinds {
            let key = if kind == "m2" { model_key } else { owner_key };
            let dir = if kind == "blp" { "textures" } else { "models" };
            let path = format!("products/wow/{key}/{dir}/{fdid}.{kind}");
            let file = root.join(&path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, format!("owner-{fdid}")).unwrap();
            rows.push(
                json!({"product": "wow", "build": "fixture", "build_key": key,
                "fdid": fdid, "kind": kind, "path": path,
                "bytes": 1, "sha256": "a".repeat(64), "content_key": "b".repeat(32)}),
            );
        }
        fs::create_dir_all(root.join("cache")).unwrap();
        fs::write(
            root.join("cache/model-asset-index.json"),
            json!({"version":1,"assets":rows}).to_string(),
        )
        .unwrap();
        let resolver = authored_model_resolver(&root, AssetProduct::Retail, 11).unwrap();
        for (fdid, kind) in kinds.into_iter().skip(1) {
            let dir = if kind == "blp" { "textures" } else { "models" };
            let file = cache_required(&resolver, fdid, &root.join(format!("{dir}/{fdid}.{kind}")))
                .unwrap();
            assert_eq!(fs::read(file).unwrap(), format!("owner-{fdid}").as_bytes());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dornogal_model_texture_uses_the_index_owner_build() {
        use game_engine_core::asset::m2_format;
        use game_engine_core::asset_product::AssetProduct;

        let data = cached_data_root();
        let index = load_asset_index(&data).unwrap();
        let model_receipt = index.receipt(AssetProduct::Retail, 645372, "m2").unwrap();
        assert_eq!(model_receipt.build_key, "dcfc90fffd79ba00406ae46f5f657592");
        let bytes = fs::read(data.join(&model_receipt.path)).unwrap();
        let chunks = m2_format::parse_chunks(&bytes).unwrap();
        assert!(m2_format::parse_txid(chunks.txid.unwrap()).contains(&305632));
        let texture = index.receipt(AssetProduct::Retail, 305632, "blp").unwrap();
        assert_eq!(texture.build_key, "d718abcc42604d8efbd35aecfa5bb75b");
        let resolver = authored_model_resolver(&data, AssetProduct::Retail, 645372).unwrap();
        let actual = cache_required(&resolver, 305632, &data.join("textures/305632.blp")).unwrap();
        assert_eq!(actual, data.join(&texture.path));
        assert_eq!(
            fs::read(actual).unwrap(),
            fs::read(data.join(&texture.path)).unwrap()
        );
    }

    #[test]
    fn acquires_cached_creature_skin_from_sfid_not_creature_texture_slots() {
        let data_root = cached_data_root();
        let resolver = local_resolver(&data_root);
        let display = CreatureDisplay {
            source_product: game_engine_core::asset_product::AssetProduct::Retail,
            model_fdid: 126278,
            model_alpha: 255,
            uses_display_geosets: false,
            skin_fdids: [126280, 0, 0, 0],
            scale_milli: 1000,
            model_box_height: Some(2.0),
            pet_instance_scale_milli: 1000,
        };
        let path = cache_model_files(&resolver, &data_root, display.model_fdid).unwrap();
        assert_eq!(path, data_root.join("models/126278.m2"));
        let model = std::fs::read(&path).unwrap();
        let skin = std::fs::read(data_root.join("models/12627800.skin")).unwrap();
        assert!(
            !game_engine_core::m2::parse_model(&model, &skin)
                .unwrap()
                .submeshes
                .is_empty()
        );
    }

    #[test]
    fn collects_authored_batch_textures_and_explicit_creature_slots() {
        let data_root = cached_data_root();
        let resolver = local_resolver(&data_root);
        let model = std::fs::read(data_root.join("models/126278.m2")).unwrap();
        let skin = std::fs::read(data_root.join("models/12627800.skin")).unwrap();
        let parsed = m2::parse_model(&model, &skin).unwrap();
        let textures = creature_texture_fdids(&resolver, &parsed, &[987654321, 0, 0]).unwrap();
        assert!(textures.contains(&987654321));
        assert!(textures.contains(&126280));
        assert!(!textures.contains(&0));
    }

    #[test]
    fn collects_textures_of_batches_whose_opacity_starts_at_zero() {
        // Instance portal 197012 fades its glowball.blp batch in from zero opacity; the
        // native material still binds that batch's texture.
        let data_root = cached_data_root();
        let resolver = local_resolver(&data_root);
        let model = std::fs::read(data_root.join("models/197012.m2")).unwrap();
        let skin = std::fs::read(data_root.join("models/19701200.skin")).unwrap();
        let parsed = m2::parse_model(&model, &skin).unwrap();
        let textures = creature_texture_fdids(&resolver, &parsed, &[0; 3]).unwrap();
        assert!(textures.contains(&1068808), "{textures:?}");
    }

    #[test]
    fn acquires_cached_external_skeleton_from_skid() {
        let data_root = cached_data_root();
        let resolver = local_resolver(&data_root);
        let display = CreatureDisplay {
            source_product: game_engine_core::asset_product::AssetProduct::Retail,
            model_fdid: 1011653,
            model_alpha: 255,
            uses_display_geosets: false,
            skin_fdids: [0; 4],
            scale_milli: 1000,
            model_box_height: Some(2.0),
            pet_instance_scale_milli: 1000,
        };
        let path = cache_model_files(&resolver, &data_root, display.model_fdid).unwrap();
        let model = std::fs::read(path).unwrap();
        let skin = std::fs::read(data_root.join("models/101165300.skin")).unwrap();
        let skel = std::fs::read(data_root.join("models/1011653.skel")).unwrap();
        assert!(
            !game_engine_core::m2::parse_model_with_skeleton(&model, &skin, Some(&skel), |_| None)
                .unwrap()
                .bones
                .is_empty()
        );
    }
}
