//! Authored M2 batch material: shader variants plus the original CPU texture-composition route.

#[path = "texture_file.rs"]
mod texture_file;
type BatchShaders = RefCell<HashMap<Pipeline, (Gd<Shader>, Option<Gd<Shader>>)>>;

use texture_file::read_texture_file;

use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};

use game_engine_core::{
    blp, m2,
    m2_batch_data::{OverlayScale, ResolvedBatch, TextureOverlay},
    m2_material::{self, BatchBinding, MaterialTracks, TextureMatrix},
    m2_texture_composite_data,
};
use godot::{
    classes::{
        Image, ImageTexture, MeshInstance3D, Node3D, ProjectSettings, RenderingServer,
        ResourceLoader, Shader, ShaderMaterial, geometry_instance_3d::ShadowCastingSetting, image,
    },
    prelude::*,
};

const SHADER_PATH: &str = "res://shaders/m2.gdshader";
const RENDER_MODE: &str = "render_mode fog_disabled, specular_disabled, cull_back, blend_mix;";
const PROJECTED_TEXTURE_COUNT: usize = 3;
/// The shader's texture uniforms, one per batch texture slot.
const TEXTURE_SLOTS: [&str; 4] = [
    "base_texture",
    "second_texture",
    "third_texture",
    "fourth_texture",
];
type DecodedTexture = (Vec<u8>, u32, u32);

thread_local! {
    /// Compiled shaders by exact variant source, shared by every material.
    static SHADERS: RefCell<HashMap<String, Gd<Shader>>> = RefCell::new(HashMap::new());
    /// One GPU texture per texture file or per distinct composite, shared by every
    /// placement: building textures per material uploaded a copy for every doodad.
    static TEXTURES: RefCell<HashMap<TextureKey, Gd<ImageTexture>>> =
        RefCell::new(HashMap::new());
    /// The 1×1 opaque white an unbound replaceable item slot samples.
    static WHITE_TEXTURE: RefCell<Option<Gd<ImageTexture>>> = const { RefCell::new(None) };
    /// `batch_shaders` by pipeline state.
    static BATCH_SHADERS: BatchShaders =
        RefCell::new(HashMap::new());
    static SCENERY_MATERIALS: RefCell<HashMap<u64, Vec<SharedSceneryMaterial>>> =
        RefCell::new(HashMap::new());
    static SCENERY_SHADER_DEFAULTS: RefCell<HashMap<i64, Vec<(String, Variant)>>> =
        RefCell::new(HashMap::new());
    /// The fade-shader copy of each shared scenery material, shared by its fading placements.
    static SCENERY_FADE_MATERIALS: RefCell<HashMap<InstanceId, Gd<ShaderMaterial>>> =
        RefCell::new(HashMap::new());
}

/// A batch's base texture: the file itself, or the file with its character overlays
/// composited onto it on the CPU.
#[derive(Clone, PartialEq, Eq, Hash)]
struct TextureKey {
    dir: PathBuf,
    fdid: u32,
    overlays: Vec<TextureOverlay>,
}

impl TextureKey {
    fn plain(fdid: u32, dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            fdid,
            overlays: Vec::new(),
        }
    }
}

/// One Godot `Shader` per distinct source: each new resource is compiled
/// separately, which dominated model loading when created per batch.
pub(crate) fn shared_shader(code: &str) -> Gd<Shader> {
    SHADERS.with_borrow_mut(|shaders| {
        shaders
            .entry(code.to_owned())
            .or_insert_with(|| {
                let mut shader = Shader::new_gd();
                shader.set_code(code);
                shader
            })
            .clone()
    })
}

/// CRibbonEmitter preserves authored state but promotes opaque ribbons to alpha.
pub(crate) fn ribbon_material_shader(material: &m2::Material) -> Result<(Gd<Shader>, u8), String> {
    let authored_blend = m2_material::gx_blend(material.blend_mode)?;
    let ribbon_blend = if authored_blend == 0 {
        2
    } else {
        authored_blend
    };
    let pipeline = Pipeline {
        gx_blend: ribbon_blend,
        two_sided: material.flags & 0x4 != 0,
        depth_test: material.flags & 0x8 == 0,
        depth_write: material.flags & 0x10 == 0,
    };
    let mut mode = pipeline.render_mode(false);
    if material.flags & m2_material::MATERIAL_FLAG_UNLIT != 0 {
        mode = mode.replace("specular_disabled", "specular_disabled, unshaded");
    }
    if material.flags & 0x2 == 0 {
        mode = mode.replace("fog_disabled, ", "");
    }
    let source = include_str!("../../../shaders/m2_ribbon.gdshader").replace(RENDER_MODE, &mode);
    Ok((shared_shader(&source), pipeline.gx_blend))
}

pub(crate) fn clear_shared_shaders() {
    SHADERS.with_borrow_mut(HashMap::clear);
    TEXTURES.with_borrow_mut(HashMap::clear);
    WHITE_TEXTURE.take();
    BATCH_SHADERS.with_borrow_mut(HashMap::clear);
    SCENERY_MATERIALS.with_borrow_mut(HashMap::clear);
    SCENERY_SHADER_DEFAULTS.with_borrow_mut(HashMap::clear);
    SCENERY_FADE_MATERIALS.with_borrow_mut(HashMap::clear);
}

/// Release the GPU resources a map built: its uploaded textures, scenery materials and
/// per-placement fade copies. The shader objects stay because their variants are bounded
/// by the shader source, not by the map.
pub(crate) fn clear_world_resource_caches() {
    TEXTURES.with_borrow_mut(HashMap::clear);
    SCENERY_MATERIALS.with_borrow_mut(HashMap::clear);
    SCENERY_SHADER_DEFAULTS.with_borrow_mut(HashMap::clear);
    SCENERY_FADE_MATERIALS.with_borrow_mut(HashMap::clear);
}

/// Uploaded textures, scenery materials, fade materials and compiled shader variants.
pub(crate) fn cache_counts() -> (usize, usize, usize, usize) {
    (
        TEXTURES.with_borrow(HashMap::len),
        SCENERY_MATERIALS.with_borrow(HashMap::len),
        SCENERY_FADE_MATERIALS.with_borrow(HashMap::len),
        SHADERS.with_borrow(HashMap::len),
    )
}

/// Compiles `pipeline`'s shader and, when opaque, its scenery-fade shader: Godot
/// compiles a shader when a material first takes it.
pub(crate) fn compile_pipeline(pipeline: Pipeline) -> Result<(), String> {
    let (shader, fade) = batch_shaders(pipeline)?;
    for shader in std::iter::once(shader).chain(fade) {
        // The RID creates the rendering server's shader, which compiles it.
        shader.get_rid();
    }
    Ok(())
}

/// The material of `batch`, which binds `binding`.
pub(super) fn load_material(
    resolver: &osso_asset_resolver::CascListfileResolver,
    tracks: &MaterialTracks,
    batch: &ResolvedBatch,
    binding: &BatchBinding,
    path: &GString,
    missing: &mut PackedInt32Array,
    replacements: Option<&HashMap<u32, Gd<ImageTexture>>>,
) -> Result<Gd<ShaderMaterial>, String> {
    let _material = crate::profile::span(|| "phase.material.m2".to_owned());
    let texture_dir = Path::new(
        &ProjectSettings::singleton()
            .globalize_path(path)
            .to_string(),
    )
    .parent()
    .and_then(Path::parent)
    .ok_or("Model path has no asset root")?
    .join("textures");
    let pipeline = Pipeline::of(batch)?;
    let (shader, fade) = batch_shaders(pipeline)?;
    let span = crate::profile::span(|| "material.set_shader".to_owned());
    let mut material = crate::rebuild_guard::new_shader_material();
    material.set_shader(&shader);
    material.set_render_priority(i32::from(batch.priority_plane));
    drop(span);
    let _span = crate::profile::span(|| "material.parameters".to_owned());
    if let Some(fade) = fade {
        material.set_meta(SCENERY_FADE_SHADER_META, &fade.to_variant());
    }
    // Every slot of a replaceable type takes that type's texture, the second eye slot
    // as much as the first (WebWowViewerCpp getBlpTextureData per texture index).
    let mut bound_slots = 0;
    let mut bound_texture_slots = [false; TEXTURE_SLOTS.len()];
    for (slot, fdid) in binding.textures.iter().enumerate() {
        let replacement = replacements
            .zip(binding.texture_types.get(slot).filter(|kind| **kind != 0))
            .and_then(|(textures, kind)| textures.get(kind));
        let texture = match (slot, replacement) {
            (_, Some(texture)) => Some(texture.clone()),
            (0, None) => fdid
                .map(|fdid| base_texture(fdid, &batch.overlays, &texture_dir, resolver, missing))
                .transpose()?
                .flatten(),
            _ => fdid
                .map(|fdid| shared_texture_with_resolver(fdid, &texture_dir, resolver, missing))
                .transpose()?
                .flatten(),
        };
        if let Some(texture) = texture {
            material.set_shader_parameter(TEXTURE_SLOTS[slot], &texture.to_variant());
            bound_slots = slot + 1;
            bound_texture_slots[slot] = true;
        }
    }
    let has_three_projected_textures =
        binding.projected_batch && binding.textures.len() == PROJECTED_TEXTURE_COUNT;
    let is_unlit_material = batch.render_flags & m2_material::MATERIAL_FLAG_UNLIT != 0;
    let projected_ground_batch = has_three_projected_textures && is_unlit_material;
    let all_projected_textures_bound = bound_texture_slots[..PROJECTED_TEXTURE_COUNT]
        .iter()
        .all(|is_bound| *is_bound);
    if projected_ground_batch && !all_projected_textures_bound {
        return Err(format!(
            "Projected M2 batch {} is missing one of its three textures",
            batch.source_unit_index
        ));
    }
    material.set_shader_parameter(
        "projected_ground_batch",
        &projected_ground_batch.to_variant(),
    );
    material.set_meta(
        "m2_texture_count",
        &i64::try_from(binding.textures.len())
            .expect("at most four textures")
            .to_variant(),
    );
    material.set_shader_parameter(
        "pixel_shader",
        &i32::from(binding.pixel_shader).to_variant(),
    );
    material.set_shader_parameter(
        "vertex_shader",
        &i32::from(binding.vertex_shader).to_variant(),
    );
    material.set_shader_parameter(
        "texture_address",
        &(binding.texture_address as i32).to_variant(),
    );
    // texture_count: the slots that resolved, so a combiner reads only bound samplers.
    material.set_shader_parameter(
        "texture_count",
        &i32::try_from(bound_slots).unwrap_or(0).to_variant(),
    );
    material.set_shader_parameter("render_flags", &i32::from(batch.render_flags).to_variant());
    material.set_shader_parameter("gx_blend", &i32::from(pipeline.gx_blend).to_variant());
    apply_sample(
        &mut material,
        &m2_material::sample_material(tracks, binding, m2_material::MaterialTime::default()),
        None,
    );
    Ok(material)
}

/// Sets the animated inputs of a batch material at one time that differ from `applied`,
/// the sample last set on it (every input when `None`). Each set makes Godot rebuild the
/// material's uniform buffer, so unchanged inputs are not set again.
pub(super) fn apply_sample(
    material: &mut Gd<ShaderMaterial>,
    sample: &m2_material::MaterialSample,
    applied: Option<&m2_material::MaterialSample>,
) {
    if applied.is_none_or(|applied| applied.mesh_color != sample.mesh_color) {
        material.set_shader_parameter(
            "mesh_color",
            &Vector3::from_array(sample.mesh_color).to_variant(),
        );
    }
    if applied.is_none_or(|applied| applied.opacity != sample.opacity) {
        material.set_shader_parameter("transparency", &sample.opacity.to_variant());
    }
    if applied.is_none_or(|applied| applied.texture_weights != sample.texture_weights) {
        material.set_shader_parameter(
            "texture_weights",
            &Vector3::from_array(sample.texture_weights).to_variant(),
        );
    }
    for (index, name) in ["texture_matrix_1", "texture_matrix_2"]
        .into_iter()
        .enumerate()
    {
        let matrix = sample.texture_matrices[index];
        if applied.is_none_or(|applied| applied.texture_matrices[index] != matrix) {
            material.set_shader_parameter(name, &texture_basis(matrix).to_variant());
        }
    }
}

/// A texture matrix as the shader's `mat3` acting on (u, v, 1).
fn texture_basis([m00, m10, m01, m11, tx, ty]: TextureMatrix) -> Basis {
    Basis::from_cols(
        Vector3::new(m00, m10, 0.0),
        Vector3::new(m01, m11, 0.0),
        Vector3::new(tx, ty, 1.0),
    )
}

/// The GPU state WebWowViewer's createM2Material derives from a batch's material:
/// GX blend, backface culling off for render flag 0x4, depth test off for 0x8 and depth
/// write off for 0x10.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Pipeline {
    gx_blend: u8,
    two_sided: bool,
    depth_test: bool,
    depth_write: bool,
}

impl Pipeline {
    fn of(batch: &ResolvedBatch) -> Result<Self, String> {
        Ok(Self {
            gx_blend: m2_material::gx_blend(batch.blend_mode)?,
            two_sided: batch.render_flags & 0x4 != 0,
            depth_test: batch.render_flags & 0x8 == 0,
            depth_write: batch.render_flags & 0x10 == 0,
        })
    }

    /// GX blend, then two-sided, depth test and depth write as 0/1.
    pub(crate) fn line(self) -> String {
        format!(
            "{} {} {} {}",
            self.gx_blend,
            u8::from(self.two_sided),
            u8::from(self.depth_test),
            u8::from(self.depth_write)
        )
    }

    pub(crate) fn parse(line: &str) -> Option<Self> {
        let flag = |field: &str| match field {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        };
        match line.split(' ').collect::<Vec<_>>()[..] {
            [gx_blend, two_sided, depth_test, depth_write] => Some(Self {
                gx_blend: gx_blend.parse().ok()?,
                two_sided: flag(two_sided)?,
                depth_test: flag(depth_test)?,
                depth_write: flag(depth_write)?,
            }),
            _ => None,
        }
    }

    fn opaque(self) -> bool {
        self.gx_blend <= 1
    }

    /// Godot blend state for the GX blend and its GL factors: Alpha (SRC_ALPHA,
    /// 1-SRC_ALPHA), NoAlphaAdd (ONE, ONE), Add (SRC_ALPHA, ONE), Mod (DST_COLOR, ZERO),
    /// Mod2x (DST_COLOR, SRC_COLOR), BlendAdd (ONE, 1-SRC_ALPHA). Mod2x multiplies by
    /// twice the output (the shader doubles it); NoAlphaAdd writes alpha 1 so the add
    /// ignores it.
    fn blend(self) -> &'static str {
        match self.gx_blend {
            0..=2 => "blend_mix",
            3 | 10 => "blend_add",
            4 | 5 => "blend_mul",
            _ => "blend_premul_alpha",
        }
    }

    /// `depth_write` decides the draw for blended batches too: the reference keeps
    /// writing depth for them unless flag 0x10 clears it, so later triangles of the same
    /// batch behind earlier ones fail the depth test.
    fn render_mode(self, fading: bool) -> String {
        let cull = if self.two_sided {
            "cull_disabled"
        } else {
            "cull_back"
        };
        let depth = match (self.depth_write, self.opaque() && !fading) {
            (false, _) => ", depth_draw_never",
            (true, true) => "",
            (true, false) => ", depth_draw_always",
        };
        let test = if self.depth_test {
            ""
        } else {
            ", depth_test_disabled"
        };
        format!(
            "render_mode fog_disabled, specular_disabled, {cull}, {}{depth}{test};",
            self.blend()
        )
    }
}

/// A batch's shader and, when opaque, its scenery-fade shader, made once per pipeline.
fn batch_shaders(pipeline: Pipeline) -> Result<(Gd<Shader>, Option<Gd<Shader>>), String> {
    if let Some(shaders) = BATCH_SHADERS.with_borrow(|shaders| shaders.get(&pipeline).cloned()) {
        return Ok(shaders);
    }
    let _span = crate::profile::span(|| format!("material.shaders {pipeline:?}"));
    let source = ResourceLoader::singleton()
        .load(SHADER_PATH)
        .ok_or_else(|| format!("Cannot load M2 shader {SHADER_PATH}"))?
        .try_cast::<Shader>()
        .map_err(|_| format!("M2 shader {SHADER_PATH} has wrong resource type"))?
        .get_code()
        .to_string();
    let authored = shader_variant(&source, pipeline)?;
    let mut shader = shared_shader(&authored);
    if let Some(preview) = preview_additive_variant(&authored, pipeline.gx_blend)? {
        let preview = shared_shader(&preview);
        shader.set_meta(PREVIEW_ADDITIVE_SHADER_META, &preview.to_variant());
    }
    let fade = scenery_fade_variant(&source, pipeline)?.map(|fade| shared_shader(&fade));
    BATCH_SHADERS
        .with_borrow_mut(|shaders| shaders.insert(pipeline, (shader.clone(), fade.clone())));
    crate::shader_warmup::record(crate::shader_warmup::UsedShader::M2(pipeline));
    Ok((shader, fade))
}

/// Metadata of an opaque (blend 0/1) M2 material: the shader variant a placement
/// swaps in while it fades by distance. Godot draws any material that writes ALPHA
/// in its transparent pass, so the authored opaque variant writes none and only
/// fading placements take the blended one (solarityclient `with_runtime_alpha_fade`).
pub(crate) const SCENERY_FADE_SHADER_META: &str = "scenery_fade_shader";
/// Additive light writes RGB but no coverage in a transparent preview target.
/// Its TextureRect must composite the resulting premultiplied RGB/coverage.
pub(crate) const PREVIEW_ADDITIVE_SHADER_META: &str = "preview_additive_shader";

/// A placed model's batch materials, faded together by retail scenery distance.
pub(crate) struct SceneryFade {
    /// Each batch mesh with its authored shadow casting, material, authored shader
    /// and, when opaque, its fade shader.
    batches: Vec<FadedBatch>,
    opacity: f32,
    scenery_shader_active: bool,
    camera_admitted: bool,
    shadow_admitted: bool,
}

struct FadedBatch {
    mesh: Gd<MeshInstance3D>,
    shadows: ShadowCastingSetting,
    visible_before_cull: Option<bool>,
    material: Gd<ShaderMaterial>,
    shared: Option<Gd<ShaderMaterial>>,
    authored: Gd<Shader>,
    fade: Option<Gd<Shader>>,
}

struct SharedSceneryMaterial {
    signature: Vec<Variant>,
    material: Gd<ShaderMaterial>,
}

/// Read each immutable shader's uniform names and defaults once.
fn scenery_shader_defaults(shader: &Gd<Shader>) -> Vec<(String, Variant)> {
    SCENERY_SHADER_DEFAULTS.with_borrow_mut(|cache| {
        cache
            .entry(shader.instance_id().to_i64())
            .or_insert_with(|| {
                shader
                    .get_shader_uniform_list()
                    .iter_shared()
                    .map(|uniform| {
                        let info = uniform.to::<VarDictionary>();
                        let name = info
                            .get("name")
                            .expect("shader uniform has a name")
                            .to::<GString>()
                            .to_string();
                        let value = RenderingServer::singleton()
                            .shader_get_parameter_default(shader.get_rid(), name.as_str());
                        (name, value)
                    })
                    .collect()
            })
            .clone()
    })
}

/// Intern only immutable scenery materials, comparing full values after hashing.
fn share_scenery_material(
    material: &Gd<ShaderMaterial>,
    shader: &Gd<Shader>,
) -> Gd<ShaderMaterial> {
    let mut signature = vec![
        shader.to_variant(),
        material.get_render_priority().to_variant(),
        material.get_next_pass().to_variant(),
    ];
    for (name, default) in scenery_shader_defaults(shader) {
        let value = material.get_shader_parameter(name.as_str());
        signature.push(if value.is_nil() { default } else { value });
    }
    for name in [SCENERY_FADE_SHADER_META, "m2_texture_count"] {
        signature.push(if material.has_meta(name) {
            material.get_meta(name)
        } else {
            Variant::nil()
        });
    }
    let mut hash = DefaultHasher::new();
    for value in &signature {
        value.hash_u32().hash(&mut hash);
    }
    SCENERY_MATERIALS.with_borrow_mut(|cache| {
        let entries = cache.entry(hash.finish()).or_default();
        if let Some(entry) = entries.iter().find(|entry| entry.signature == signature) {
            return entry.material.clone();
        }
        entries.push(SharedSceneryMaterial {
            signature,
            material: material.clone(),
        });
        material.clone()
    })
}

/// The fade-shader copy of `shared`, made once. Its parameters are copied by uniform name:
/// `Resource::duplicate` reads the shader's uniform list from the render thread, and that
/// blocking call stalled the main thread for each placement that started to fade.
fn shared_fade_material(
    shared: &Gd<ShaderMaterial>,
    authored: &Gd<Shader>,
    fade: &Gd<Shader>,
) -> Gd<ShaderMaterial> {
    SCENERY_FADE_MATERIALS.with_borrow_mut(|cache| {
        cache
            .entry(shared.instance_id())
            .or_insert_with(|| copy_with_shader(shared, authored, fade))
            .clone()
    })
}

/// A copy of `material` that its holder may change alone, made like `shared_fade_material`.
pub(crate) fn copy_material(material: &Gd<ShaderMaterial>) -> Gd<ShaderMaterial> {
    let shader = material
        .get_shader()
        .expect("an M2 batch material has its shader");
    copy_with_shader(material, &shader, &shader)
}

/// `source` drawn with `shader`, its parameters copied by the uniform names of `authored`,
/// the shader `source` draws with.
fn copy_with_shader(
    source: &Gd<ShaderMaterial>,
    authored: &Gd<Shader>,
    shader: &Gd<Shader>,
) -> Gd<ShaderMaterial> {
    let mut copy = crate::rebuild_guard::new_shader_material();
    copy.set_shader(shader);
    copy.set_render_priority(source.get_render_priority());
    if let Some(next) = source.get_next_pass() {
        copy.set_next_pass(&next);
    }
    for (name, _) in scenery_shader_defaults(authored) {
        let value = source.get_shader_parameter(name.as_str());
        if !value.is_nil() {
            copy.set_shader_parameter(name.as_str(), &value);
        }
    }
    for name in source.get_meta_list().iter_shared() {
        copy.set_meta(&name, &source.get_meta(&name));
    }
    copy
}

impl SceneryFade {
    /// The `Batch*` mesh materials under a `build_model` root.
    pub fn from_model(root: &Gd<Node3D>, light_bound: bool) -> Self {
        // Changing material animation and elastic trees retain and mutate their handles.
        let animated = root.has_node("M2MaterialAnimation");
        let share = light_bound && !animated && !root.has_node("ElasticTree");
        let batches = root
            .get_children()
            .iter_shared()
            .filter_map(|child| child.try_cast::<MeshInstance3D>().ok())
            .filter_map(|mut mesh| {
                let mut material: Gd<ShaderMaterial> =
                    mesh.get_active_material(0)?.try_cast().ok()?;
                let authored = material.get_shader()?;
                let shared = share.then(|| {
                    let shared = share_scenery_material(&material, &authored);
                    mesh.set_material_override(&shared);
                    material = shared.clone();
                    shared
                });
                let fade = material
                    .has_meta(SCENERY_FADE_SHADER_META)
                    .then(|| material.get_meta(SCENERY_FADE_SHADER_META).try_to().ok())
                    .flatten();
                Some(FadedBatch {
                    shadows: mesh.get_cast_shadows_setting(),
                    visible_before_cull: None,
                    mesh,
                    material,
                    shared,
                    authored,
                    fade,
                })
            })
            .collect();
        Self {
            batches,
            opacity: 1.0,
            scenery_shader_active: false,
            camera_admitted: true,
            shadow_admitted: true,
        }
    }

    /// An opaque placement inside its shadow radius casts its authored shadows. A fading
    /// placement casts none: retail admits scenery shadows only within the fade-start
    /// radius (solarityclient `SceneryDistance::admits_shadow`).
    fn casts_shadows(&self) -> bool {
        self.opacity >= 1.0 && self.shadow_admitted
    }

    fn apply_shadows(&mut self) {
        let (admitted, casts) = (self.camera_admitted, self.casts_shadows());
        for batch in &mut self.batches {
            batch.apply_camera_admission(admitted, casts);
        }
    }

    /// Admit or drop the placement's shadows, independently of its fade band.
    pub fn set_shadow_admitted(&mut self, admitted: bool) {
        if self.shadow_admitted == admitted {
            return;
        }
        self.shadow_admitted = admitted;
        self.apply_shadows();
    }

    /// Hide camera-rejected batches without discarding their admitted shadows.
    /// Godot cannot combine shadows-only and double-sided casting, so keep those
    /// batches visible until a representation that preserves both is available.
    pub fn set_camera_admitted(&mut self, admitted: bool) {
        if self.camera_admitted == admitted {
            return;
        }
        self.camera_admitted = admitted;
        let casts = self.casts_shadows();
        for batch in &mut self.batches {
            if admitted {
                if let Some(visible) = batch.visible_before_cull.take() {
                    batch.mesh.set_visible(visible);
                }
            } else {
                batch.visible_before_cull = Some(batch.mesh.is_visible());
            }
            batch.apply_camera_admission(admitted, casts);
        }
    }

    /// Distance fades retain authored depth writes through the scenery shader.
    pub fn set_opacity(&mut self, opacity: f32) {
        self.set_instance_opacity(opacity, opacity < 1.0);
    }

    /// Forward+ blends an opaque batch with instance transparency alone. Leaving
    /// its authored shader in place avoids the scenery shader's transparent depth
    /// writes: a nearly invisible layer must not occlude the other crop model.
    pub(crate) fn set_crossfade_opacity(&mut self, opacity: f32) {
        self.set_instance_opacity(opacity, false);
    }

    fn set_instance_opacity(&mut self, opacity: f32, scenery_shader: bool) {
        let shader_changed = scenery_shader != self.scenery_shader_active;
        let opacity_changed = opacity != self.opacity;
        if !shader_changed && !opacity_changed {
            return;
        }
        let cast_before = self.casts_shadows();
        for batch in &mut self.batches {
            if shader_changed {
                batch.swap_fade_shader(scenery_shader);
            }
            if opacity_changed {
                batch.mesh.set_transparency(1.0 - opacity);
            }
        }
        self.scenery_shader_active = scenery_shader;
        self.opacity = opacity;
        if cast_before != self.casts_shadows() {
            self.apply_shadows();
        }
    }
}

impl FadedBatch {
    /// Opaque batches draw with their fade shader while fading. A shared material switches
    /// to its shared fade copy; an own material swaps its shader. Blended batches keep their
    /// material: the opacity is the instance transparency.
    fn swap_fade_shader(&mut self, fading: bool) {
        if let Some(fade) = &self.fade {
            match &self.shared {
                Some(shared) => {
                    self.material = if fading {
                        shared_fade_material(shared, &self.authored, fade)
                    } else {
                        shared.clone()
                    };
                    self.mesh.set_material_override(&self.material);
                }
                None => self
                    .material
                    .set_shader(if fading { fade } else { &self.authored }),
            }
        }
    }

    fn apply_camera_admission(&mut self, admitted: bool, casts: bool) {
        let shadows = if casts {
            self.shadows
        } else {
            ShadowCastingSetting::OFF
        };
        if admitted || shadows == ShadowCastingSetting::DOUBLE_SIDED {
            self.mesh.set_cast_shadows_setting(shadows);
            if let Some(visible) = self.visible_before_cull {
                self.mesh.set_visible(visible);
            }
        } else if shadows == ShadowCastingSetting::OFF {
            self.mesh.set_visible(false);
            self.mesh.set_cast_shadows_setting(shadows);
        } else {
            if let Some(visible) = self.visible_before_cull {
                self.mesh.set_visible(visible);
            }
            self.mesh
                .set_cast_shadows_setting(ShadowCastingSetting::SHADOWS_ONLY);
        }
    }
}

/// Drives the same scenery fade path from an isolated native fixture.
#[derive(GodotClass)]
#[class(base = RefCounted)]
struct WowSceneryFadeProbe {
    base: Base<godot::classes::RefCounted>,
    fade: Option<SceneryFade>,
}

#[godot_api]
impl godot::classes::IRefCounted for WowSceneryFadeProbe {
    fn init(base: Base<godot::classes::RefCounted>) -> Self {
        Self { base, fade: None }
    }
}

#[godot_api]
impl WowSceneryFadeProbe {
    #[func]
    fn track(&mut self, root: Gd<Node3D>) {
        self.fade = Some(SceneryFade::from_model(&root, true));
    }

    #[func]
    fn set_camera_admitted(&mut self, admitted: bool) {
        self.fade
            .as_mut()
            .expect("scenery probe is not tracking a model")
            .set_camera_admitted(admitted);
    }

    #[func]
    fn set_opacity(&mut self, opacity: f32) {
        self.fade
            .as_mut()
            .expect("scenery probe is not tracking a model")
            .set_opacity(opacity);
    }

    #[func]
    fn set_crossfade_opacity(&mut self, opacity: f32) {
        self.fade
            .as_mut()
            .expect("scenery probe is not tracking a model")
            .set_crossfade_opacity(opacity);
    }

    #[func]
    fn set_shadow_admitted(&mut self, admitted: bool) {
        self.fade
            .as_mut()
            .expect("scenery probe is not tracking a model")
            .set_shadow_admitted(admitted);
    }
}

fn preview_additive_variant(source: &str, gx_blend: u8) -> Result<Option<String>, String> {
    let (alpha, opacity) = match gx_blend {
        3 => ("ALPHA *= color.a;", "ALPHA * color.a"),
        10 => ("ALPHA = 1.0;", "1.0"),
        _ => return Ok(None),
    };
    let output = format!("preview_opacity = {opacity}; ALPHA = 0.0;");
    replace_shader_fragments(
        source,
        &[
            ("blend_add", "blend_premul_alpha", 1),
            (
                "varying vec3 authored_color;",
                "varying vec3 authored_color;\nvarying float preview_opacity;",
                1,
            ),
            (alpha, &output, 1),
            (
                "blend_output(rgb)",
                "blend_output(rgb) * preview_opacity",
                2,
            ),
        ],
    )
    .map(Some)
}

fn replace_shader_fragments(
    source: &str,
    replacements: &[(&str, &str, usize)],
) -> Result<String, String> {
    let mut variant = source.to_owned();
    for (fragment, replacement, expected) in replacements {
        let count = variant.matches(fragment).count();
        if count != *expected {
            return Err(format!(
                "M2 preview shader expected {expected} occurrences of {fragment:?}, found {count}"
            ));
        }
        variant = variant.replace(fragment, replacement);
    }
    Ok(variant)
}

fn shader_variant(source: &str, pipeline: Pipeline) -> Result<String, String> {
    let variant = with_render_mode(source, pipeline, false)?;
    match pipeline.gx_blend {
        0 | 1 => replace_opaque_alpha(&variant, ""),
        10 => replace_alpha(&variant, "ALPHA = 1.0;"),
        _ => Ok(variant),
    }
}

/// The blended variant of an opaque batch: source-alpha blending by the placement's fade
/// (its GeometryInstance3D transparency) alone, as the opaque combiners ignore texture
/// alpha. Blended batches already multiply their alpha by it. It keeps the opaque depth write, as the
/// fade only enables blending: without it the overlapping cards of a fading tree
/// compound their coverage toward opaque.
fn scenery_fade_variant(source: &str, pipeline: Pipeline) -> Result<Option<String>, String> {
    if !pipeline.opaque() {
        return Ok(None);
    }
    let variant = with_render_mode(source, pipeline, true)?;
    replace_opaque_alpha(&variant, SCENERY_FADE_ALPHA).map(Some)
}

/// The fade variant's alpha output: the instance fade, with no texel alpha.
pub(crate) const SCENERY_FADE_ALPHA: &str = "ALPHA *= 1.0;";

fn replace_alpha(variant: &str, alpha: &str) -> Result<String, String> {
    const AUTHORED: &str = "ALPHA *= color.a;";
    if variant.matches(AUTHORED).count() != 1 {
        return Err("Expected one M2 alpha output".into());
    }
    Ok(variant.replace(AUTHORED, alpha))
}

/// An opaque combiner's alpha output and a premultiply that reads no ALPHA.
fn replace_opaque_alpha(variant: &str, alpha: &str) -> Result<String, String> {
    const PREMULTIPLIED: &str = "premultiplied = gx_blend == 13 ? ALPHA * premultiply_alpha : 1.0;";
    if variant.matches(PREMULTIPLIED).count() != 1 {
        return Err("Expected one M2 premultiply".into());
    }
    replace_alpha(
        &variant.replace(PREMULTIPLIED, "premultiplied = 1.0;"),
        alpha,
    )
}

fn with_render_mode(source: &str, pipeline: Pipeline, fading: bool) -> Result<String, String> {
    let count = source.matches(RENDER_MODE).count();
    if count != 1 {
        return Err(format!(
            "Expected one M2 render_mode declaration, found {count}"
        ));
    }
    Ok(source.replace(RENDER_MODE, &pipeline.render_mode(fading)))
}

/// Texture `fdid` in `dir`, or in its owning product build when `dir` is published.
fn texture_path(
    fdid: u32,
    dir: &Path,
    resolver: &osso_asset_resolver::CascListfileResolver,
) -> Result<PathBuf, String> {
    super::creature::cache_required(resolver, fdid, &dir.join(format!("{fdid}.blp")))
}

pub(crate) fn load_texture(
    fdid: u32,
    dir: &Path,
    missing: &mut PackedInt32Array,
) -> Result<Option<DecodedTexture>, String> {
    let asset_root = dir.parent().ok_or("Texture directory has no asset root")?;
    let resolver = super::model_asset_resolver_for_asset_root(asset_root)?;
    load_texture_with_resolver(fdid, dir, &resolver, missing)
}

fn load_texture_with_resolver(
    fdid: u32,
    dir: &Path,
    resolver: &osso_asset_resolver::CascListfileResolver,
    missing: &mut PackedInt32Array,
) -> Result<Option<DecodedTexture>, String> {
    let path = texture_path(fdid, dir, resolver)?;
    let Some(bytes) = read_texture_file(fdid, &path, |fdid| missing.push(fdid as i32))? else {
        return Ok(None);
    };
    let rgba = blp::decode_rgba(&bytes).map_err(|error| format!("Texture {fdid}: {error}"))?;
    Ok(Some((rgba.pixels, rgba.width, rgba.height)))
}

/// A batch's base texture: the file, with its character overlays composited on the CPU.
fn base_texture(
    fdid: u32,
    overlays: &[TextureOverlay],
    dir: &Path,
    resolver: &osso_asset_resolver::CascListfileResolver,
    missing: &mut PackedInt32Array,
) -> Result<Option<Gd<ImageTexture>>, String> {
    if overlays.is_empty() {
        return shared_texture_with_resolver(fdid, dir, resolver, missing);
    }
    let key = TextureKey {
        overlays: overlays.to_vec(),
        ..TextureKey::plain(fdid, dir)
    };
    if let Some(texture) = TEXTURES.with_borrow(|textures| textures.get(&key).cloned()) {
        return Ok(Some(texture));
    }
    let _span = crate::profile::span(|| format!("material.base_texture {fdid}"));
    let Some((mut pixels, width, height)) =
        load_texture_with_resolver(fdid, dir, resolver, missing)?
    else {
        return Ok(None);
    };
    let missing_before = missing.len();
    compose_overlays(&mut pixels, width, &key, resolver, missing)?;
    let texture = texture_from_rgba(&pixels, width, height)?;
    // A composite missing a layer is reported again to every model that uses it.
    if missing.len() == missing_before {
        TEXTURES.with_borrow_mut(|textures| textures.insert(key, texture.clone()));
    }
    Ok(Some(texture))
}

/// The texture file as authored, block-compressed when it is DXT, shared by every user.
pub(crate) fn shared_texture(
    fdid: u32,
    dir: &Path,
    missing: &mut PackedInt32Array,
) -> Result<Option<Gd<ImageTexture>>, String> {
    let asset_root = dir.parent().ok_or("Texture directory has no asset root")?;
    let resolver = super::model_asset_resolver_for_asset_root(asset_root)?;
    shared_texture_with_resolver(fdid, dir, &resolver, missing)
}

fn shared_texture_with_resolver(
    fdid: u32,
    dir: &Path,
    resolver: &osso_asset_resolver::CascListfileResolver,
    missing: &mut PackedInt32Array,
) -> Result<Option<Gd<ImageTexture>>, String> {
    let key = TextureKey::plain(fdid, dir);
    if let Some(texture) = TEXTURES.with_borrow(|textures| textures.get(&key).cloned()) {
        return Ok(Some(texture));
    }
    let _span = crate::profile::span(|| format!("material.shared_texture {fdid}"));
    let io = crate::profile::span(|| "phase.asset_io.blp_main".to_owned());
    let path = texture_path(fdid, dir, resolver)?;
    let Some(bytes) = read_texture_file(fdid, &path, |fdid| missing.push(fdid as i32))? else {
        return Ok(None);
    };
    drop(io);
    let decode = crate::profile::span(|| "phase.blp_decode.main".to_owned());
    let image = blp::decode_gpu(&bytes).map_err(|error| format!("Texture {fdid}: {error}"))?;
    drop(decode);
    let texture = texture_from_gpu_image(image)?;
    TEXTURES.with_borrow_mut(|textures| textures.insert(key, texture.clone()));
    Ok(Some(texture))
}

/// The cached 1×1 opaque white (0xFFFFFFFF) retail binds to a replaceable item slot
/// whose display has no ItemDisplayInfoModelMatRes row for its type; the batch's
/// material modulates it.
pub(crate) fn white_texture() -> Result<Gd<ImageTexture>, String> {
    if let Some(texture) = WHITE_TEXTURE.with_borrow(Clone::clone) {
        return Ok(texture);
    }
    let texture = texture_from_rgba(&[0xFF; 4], 1, 1)?;
    WHITE_TEXTURE.with_borrow_mut(|white| *white = Some(texture.clone()));
    Ok(texture)
}

/// Make `image`, decoded off the main thread, the shared texture of file `fdid` in
/// `dir`, so the first material or particle that uses it does no file work.
pub(crate) fn insert_shared_texture(
    fdid: u32,
    dir: &Path,
    image: blp::GpuImage,
) -> Result<(), String> {
    let key = TextureKey::plain(fdid, dir);
    if TEXTURES.with_borrow(|textures| textures.contains_key(&key)) {
        return Ok(());
    }
    let mut texture =
        texture_from_gpu_image(image).map_err(|error| format!("Texture {fdid}: {error}"))?;
    let asset_root = dir.parent().ok_or("Texture directory has no asset root")?;
    let resolver = super::model_asset_resolver_for_asset_root(asset_root)?;
    let asset_path = texture_path(fdid, dir, &resolver)?
        .to_string_lossy()
        .into_owned();
    texture.set_meta("asset_path", &asset_path.to_variant());
    TEXTURES.with_borrow_mut(|textures| textures.insert(key, texture));
    Ok(())
}

pub(crate) fn texture_from_gpu_image(image: blp::GpuImage) -> Result<Gd<ImageTexture>, String> {
    let _upload = crate::profile::span(|| "phase.texture_upload.objects".to_owned());
    let format = match image.format {
        blp::GpuFormat::Dxt1 => image::Format::DXT1,
        blp::GpuFormat::Dxt3 => image::Format::DXT3,
        blp::GpuFormat::Dxt5 => image::Format::DXT5,
        blp::GpuFormat::Rgba8 => image::Format::RGBA8,
    };
    let (width, height) = (image.width, image.height);
    let godot_image = Image::create_from_data(
        width as i32,
        height as i32,
        image.mipmaps,
        format,
        &PackedByteArray::from(image.data.as_slice()),
    )
    .ok_or_else(|| format!("Godot rejected {width}x{height} {format:?} image"))?;
    ImageTexture::create_from_image(&godot_image)
        .ok_or_else(|| format!("Godot rejected {width}x{height} {format:?} texture"))
}

fn compose_overlays(
    pixels: &mut [u8],
    width: u32,
    key: &TextureKey,
    resolver: &osso_asset_resolver::CascListfileResolver,
    missing: &mut PackedInt32Array,
) -> Result<(), String> {
    for overlay in &key.overlays {
        if let Some((bytes, w, h)) =
            load_texture_with_resolver(overlay.fdid, &key.dir, resolver, missing)?
        {
            m2_texture_composite_data::composite_overlay_pixels(
                pixels,
                width,
                &bytes,
                w,
                h,
                overlay.x,
                overlay.y,
                overlay.scale == OverlayScale::Uniform2x,
            );
        }
    }
    Ok(())
}

pub(crate) fn texture_from_rgba(
    pixels: &[u8],
    width: u32,
    height: u32,
) -> Result<Gd<ImageTexture>, String> {
    let image = Image::create_from_data(
        width as i32,
        height as i32,
        false,
        image::Format::RGBA8,
        &PackedByteArray::from(pixels),
    )
    .ok_or_else(|| format!("Godot rejected {width}x{height} M2 image"))?;
    ImageTexture::create_from_image(&image).ok_or_else(|| "Godot rejected M2 texture".into())
}
