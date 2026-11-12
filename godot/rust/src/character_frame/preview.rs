//! `CharacterModelScene`: the local player's current visual rendered in its own world
//! behind the paperdoll, re-dressed whenever the replicated appearance changes.

use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::texture_rect::{ExpandMode, StretchMode};
use godot::classes::{
    Camera3D, CanvasItemMaterial, Control, DirectionalLight3D, MeshInstance3D, Node, Node3D,
    ShaderMaterial, SubViewport, TextureRect,
};
use godot::prelude::*;
use shared::components::SheathState;

use crate::world_models::{UnitAppearance, mesh_bounds};
use crate::{GameClient, animation::WowAnimationPlayer};

/// Vertical field of view of the sheet camera, degrees.
const CAMERA_FOV: f32 = 30.0;
/// Space kept above and below the model, as a fraction of its height.
const FRAME_MARGIN: f32 = 0.08;
/// Uniform model-scene light: ambient fill plus a frontal key light.
const AMBIENT: Vector3 = Vector3::new(0.55, 0.55, 0.55);
const DIRECT: Vector3 = Vector3::new(0.65, 0.62, 0.58);
const DEFAULT_LIGHT_RAYS: Vector3 = Vector3::new(1.0, 0.6, 0.3);
const PAPERDOLL_MODEL_SCENE_ID: u32 = 595;

#[derive(Default)]
pub(crate) struct ModelPreview {
    scene: Option<Scene>,
    /// The appearance the shown model was built from.
    shown: Option<UnitAppearance>,
    /// Detached world request still loading, and its appearance.
    pub(super) pending: Option<(u64, UnitAppearance)>,
    /// User turn from the rotate drag, radians.
    pub(crate) yaw: f32,
}

pub(crate) struct Scene {
    view: Gd<TextureRect>,
    viewport: Gd<SubViewport>,
    root: Gd<Node3D>,
    camera: Gd<Camera3D>,
    model: Option<Gd<Node3D>>,
    align_light_to_camera: bool,
}

impl ModelPreview {
    /// Free the scene; a pending request stays for the closed-frame sync to cancel.
    pub(crate) fn reset(&mut self) {
        if let Some(scene) = self.scene.take() {
            scene.view.free();
        }
        self.shown = None;
        self.yaw = 0.0;
    }
}

/// Engine-backed fixture for the paperdoll's parent/preview teardown boundary.
#[derive(GodotClass)]
#[class(base = RefCounted)]
struct WowCharacterFrameLifecycleProbe {
    base: Base<RefCounted>,
    frame: super::CharacterFrame,
}

#[godot_api]
impl IRefCounted for WowCharacterFrameLifecycleProbe {
    fn init(base: Base<RefCounted>) -> Self {
        Self {
            base,
            frame: super::CharacterFrame::default(),
        }
    }
}

#[godot_api]
impl WowCharacterFrameLifecycleProbe {
    #[func]
    fn attach_preview(&mut self, mut parent: Gd<Node3D>) -> Gd<TextureRect> {
        self.frame.reset();
        let mut ui = crate::ui::RegistryUi::new_alloc();
        let host = Control::new_alloc();
        ui.add_child(&host);
        parent.add_child(&ui);
        let scene = Scene::new(host);
        let view = scene.view.clone();
        self.frame.ui = Some(ui);
        self.frame.preview.scene = Some(scene);
        view
    }

    #[func]
    fn reset_frame(&mut self) -> bool {
        self.frame.reset();
        true
    }
}

impl GameClient {
    pub(super) fn sync_character_model(&mut self) -> Result<(), String> {
        if !self.character_frame.paperdoll_shown() {
            if let Some((id, _)) = self.character_frame.preview.pending.take() {
                self.world.cancel_detached_visual(id);
            }
            self.character_frame.preview.reset();
            return Ok(());
        }
        let Some(host) = self.character_model_host()? else {
            return Ok(());
        };
        let preview = &mut self.character_frame.preview;
        if preview.scene.is_none() {
            let camera_flags = game_engine_core::model_scene_camera::read_scene_camera_flags(
                &self.data_root,
                PAPERDOLL_MODEL_SCENE_ID,
            )?;
            let mut scene = Scene::new(host);
            scene.set_camera_flags(camera_flags);
            preview.scene = Some(scene);
        }
        self.request_character_model();
        self.attach_character_model()?;
        let preview = &mut self.character_frame.preview;
        let scene = preview.scene.as_mut().expect("scene created above");
        scene.fit_viewport();
        if let Some(model) = scene.model.as_mut() {
            model.set_rotation(Vector3::new(0.0, preview.yaw, 0.0));
        }
        Ok(())
    }

    fn character_model_host(&self) -> Result<Option<Gd<Control>>, String> {
        let Some(ui) = self.character_frame.ui.as_ref() else {
            return Ok(None);
        };
        let ui = ui.bind();
        let host = ui
            .frame_control(game_engine_ui_model::character_frame::MODEL_SCENE)
            .ok_or("CharacterModelScene control missing")?;
        Ok(Some(host))
    }

    fn request_character_model(&mut self) {
        let Some(appearance) = self.world.local_player_appearance().cloned() else {
            return;
        };
        let preview = &self.character_frame.preview;
        let current = preview
            .pending
            .as_ref()
            .map(|(_, appearance)| appearance)
            .or(preview.shown.as_ref());
        if current == Some(&appearance) {
            return;
        }
        if let Some((superseded, _)) = self.character_frame.preview.pending.take() {
            self.world.cancel_detached_visual(superseded);
        }
        let id = self.world.request_detached_visual(&appearance);
        self.character_frame.preview.pending = Some((id, appearance));
    }

    fn attach_character_model(&mut self) -> Result<(), String> {
        let Some((id, _)) = self.character_frame.preview.pending else {
            return Ok(());
        };
        let Some(loaded) = self.world.take_detached_visual(id) else {
            return Ok(());
        };
        let (_, appearance) = self
            .character_frame
            .preview
            .pending
            .take()
            .expect("pending");
        let model = loaded?;
        // Retail's character sheet shows the weapons sheathed.
        if let Err(error) =
            self.world
                .place_player_weapons(&model, &appearance, SheathState::Unarmed)
        {
            model.free();
            return Err(error);
        }
        let preview = &mut self.character_frame.preview;
        preview.shown = Some(appearance);
        preview
            .scene
            .as_mut()
            .ok_or("Character model scene missing")?
            .replace_model(model);
        Ok(())
    }
}

impl Scene {
    pub(crate) fn new(mut host: Gd<Control>) -> Self {
        let (viewport, root, camera) = model_viewport();
        let mut view = TextureRect::new_alloc();
        view.set_name("CharacterModelView");
        view.set_mouse_filter(MouseFilter::IGNORE);
        view.set_expand_mode(ExpandMode::IGNORE_SIZE);
        view.set_stretch_mode(StretchMode::SCALE);
        let mut composite = CanvasItemMaterial::new_gd();
        composite.set_blend_mode(godot::classes::canvas_item_material::BlendMode::PREMULT_ALPHA);
        view.set_material(&composite);
        view.add_child(&viewport);
        host.add_child(&view);
        view.set_anchors_and_offsets_preset(LayoutPreset::FULL_RECT);
        view.set_texture(&viewport.get_texture().expect("SubViewport has a texture"));
        Self {
            view,
            viewport,
            root,
            camera,
            model: None,
            align_light_to_camera: true,
        }
    }

    /// Render at the scene's physical pixel size.
    pub(crate) fn fit_viewport(&mut self) {
        let size = self.view.get_global_rect().size;
        let size = Vector2i::new(
            size.x.round().max(1.0) as i32,
            size.y.round().max(1.0) as i32,
        );
        if self.viewport.get_size() != size {
            self.viewport.set_size(size);
        }
    }

    pub(crate) fn free(self) {
        self.view.free();
    }

    pub(crate) fn replace_model(&mut self, model: Gd<Node3D>) {
        self.replace_unframed_model(model.clone());
        self.frame_camera(&model);
    }

    /// Authored scenes install actors without a transient mesh-fit camera.
    pub(crate) fn replace_unframed_model(&mut self, model: Gd<Node3D>) {
        if let Some(previous) = self.model.take() {
            previous.free();
        }
        self.root.add_child(&model);
        self.fit_viewport();
        self.model = Some(model);
        self.refresh_model_scene_light();
    }

    pub(crate) fn set_authored_camera(
        &mut self,
        authored: &game_engine_core::model_scene_camera::ModelSceneCamera,
        yaw_offset: f32,
        zoom_percent: f32,
    ) {
        self.align_light_to_camera = authored.aligns_light_to_camera();
        let (eye, _, _) = authored.vectors(yaw_offset, zoom_percent);
        let rotation = authored.orientation(yaw_offset);
        let rotation = Basis::from_quaternion(Quaternion::new(
            rotation.x, rotation.y, rotation.z, rotation.w,
        ));
        // WoW's camera faces +X; Godot's camera faces -Z. Set orientation
        // independently of eye-target distance so authored zoom0 remains valid.
        let basis = Basis::from_cols(
            rotation * Vector3::BACK,
            rotation * Vector3::UP,
            rotation * Vector3::LEFT,
        );
        self.camera
            .set_transform(Transform3D::new(basis, Vector3::new(eye.x, eye.y, eye.z)));
        self.refresh_model_scene_light();
    }

    /// PetJournal camera and actor framing are DB2-authored, not paperdoll bounds fitting.
    pub(crate) fn replace_pet_model(
        &mut self,
        mut model: Gd<Node3D>,
        authored: &game_engine_core::pet_model_scene::PetModelScene,
    ) -> Result<(), String> {
        self.align_light_to_camera = authored.camera_flags
            & game_engine_core::model_scene_camera::ALIGN_LIGHT_TO_ORBIT_DELTA
            != 0;
        let bounds = match pet_actor_bounds(&model) {
            Ok(bounds) => bounds,
            Err(error) => {
                model.free();
                return Err(error);
            }
        };
        let size = glam::Vec3::new(bounds.size.x, bounds.size.y, bounds.size.z);
        let center = bounds.center();
        let center = glam::Vec3::new(center.x, center.y, center.z);
        let scale = authored.actor_scale(size);
        let rotation = authored.actor_rotation();
        let rotation = Basis::from_quaternion(Quaternion::new(
            rotation.x, rotation.y, rotation.z, rotation.w,
        ));
        let basis = rotation * model.get_basis().scaled(Vector3::ONE * scale);
        model.set_basis(basis);
        let origin = authored.actor_origin(center, scale);
        model.set_position(Vector3::new(origin.x, origin.y, origin.z));
        self.replace_model(model);
        let (eye, target, up) = authored.camera_vectors();
        self.camera
            .look_at_from_position_ex(
                Vector3::new(eye.x, eye.y, eye.z),
                Vector3::new(target.x, target.y, target.z),
            )
            .up(Vector3::new(up.x, up.y, up.z))
            .done();
        self.refresh_model_scene_light();
        Ok(())
    }

    /// A weapon's largest two extents belong in the portrait plane, not along its depth.
    pub(crate) fn replace_item_model(&mut self, model: Gd<Node3D>) {
        self.replace_model(model);
        let mut model = self.model.clone().expect("item model installed");
        let size = mesh_bounds(&model).size;
        model.set_basis(portrait_item_basis(size));
        self.frame_camera(&model);
    }

    pub(crate) fn model(&self) -> Option<Gd<Node3D>> {
        self.model.clone()
    }

    pub(crate) fn set_model_yaw(&mut self, yaw: f32) {
        let Some(mut model) = self.model.clone() else {
            return;
        };
        let rotation = Basis::from_axis_angle(Vector3::UP, yaw);
        if model.get_basis() != rotation {
            model.set_basis(rotation);
            self.frame_camera(&model);
        }
    }

    /// Publish one independently completed pet using the fixed battlefield camera.
    pub(crate) fn add_model_child(&mut self, child: &Gd<Node3D>) {
        let mut model = self.model.clone().expect("preview model group installed");
        model.add_child(child);
        self.fit_viewport();
        self.frame_battlefield();
    }

    /// Battle pads use a fixed projection, never the combined pets' idle envelope.
    pub(crate) fn frame_battlefield(&mut self) {
        self.camera.set_orthogonal(3.0, 0.05, 100.0);
        let center = Vector3::new(0.0, 0.72, 0.0);
        self.camera
            .look_at_from_position(center + Vector3::new(10.0, 0.0, 0.0), center);
        self.refresh_model_scene_light();
    }

    /// Face the model and fit its height into the frame.
    fn frame_camera(&mut self, model: &Gd<Node3D>) {
        self.frame_bounds(preview_model_bounds(model));
    }

    /// Fit explicit authored bounds (e.g. HousingModelPreview's collision preference).
    pub(crate) fn frame_bounds(&mut self, bounds: Aabb) {
        let size = self.viewport.get_size();
        let aspect = size.x as f32 / size.y as f32;
        let extent = bounds.size.y.max(bounds.size.z / aspect).max(0.1);
        let height = extent * (1.0 + 2.0 * FRAME_MARGIN);
        let center = bounds.center();
        let distance = height / 2.0 / (CAMERA_FOV.to_radians() / 2.0).tan() + bounds.size.x / 2.0;
        let eye = center + Vector3::new(distance, 0.0, 0.0);
        self.camera.look_at_from_position(eye, center);
        self.refresh_model_scene_light();
    }

    pub(crate) fn set_camera_flags(&mut self, flags: u32) {
        self.align_light_to_camera =
            flags & game_engine_core::model_scene_camera::ALIGN_LIGHT_TO_ORBIT_DELTA != 0;
        self.refresh_model_scene_light();
    }

    fn refresh_model_scene_light(&self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let rays = if self.align_light_to_camera {
            camera_light_direction(self.camera.get_global_transform())
        } else {
            DEFAULT_LIGHT_RAYS
        };
        bind_preview_light(model, rays);
    }
}

/// Detached creatures wrap meshes beneath NpcVisualRoot -> NpcModel, including display transforms.
pub(crate) fn pet_actor_bounds(model: &Gd<Node3D>) -> Result<Aabb, String> {
    let mut stack = vec![(model.clone().upcast::<Node>(), Transform3D::IDENTITY)];
    let mut bounds: Option<Aabb> = None;
    while let Some((node, parent_transform)) = stack.pop() {
        let transform = if let Ok(spatial) = node.clone().try_cast::<Node3D>() {
            if !spatial.is_visible() {
                continue;
            }
            parent_transform * spatial.get_transform()
        } else {
            parent_transform
        };
        if let Ok(mesh) = node.clone().try_cast::<MeshInstance3D>() {
            let next = transform * mesh.get_aabb();
            bounds = Some(match bounds {
                Some(bounds) => bounds.merge(next),
                None => next,
            });
        }
        stack.extend(
            node.get_children()
                .iter_shared()
                .map(|child| (child, transform)),
        );
    }
    bounds.ok_or_else(|| "Pet actor contains no visible mesh bounds".into())
}

fn portrait_item_basis(size: Vector3) -> Basis {
    let mut axes = [
        (size.x, Vector3::RIGHT),
        (size.y, Vector3::UP),
        (size.z, Vector3::BACK),
    ];
    axes.sort_by(|left, right| right.0.total_cmp(&left.0));
    let vertical = axes[0].1;
    let horizontal = axes[1].1;
    Basis::from_rows(vertical.cross(horizontal), vertical, horizontal)
}

#[cfg(test)]
mod transmog_tests {
    use super::*;

    #[test]
    fn transmog_portrait_item_basis_projects_length_and_width_not_depth() {
        for (size, length, width) in [
            (Vector3::new(0.8, 0.1, 0.05), Vector3::RIGHT, Vector3::UP),
            (Vector3::new(0.05, 0.8, 0.1), Vector3::UP, Vector3::BACK),
            (Vector3::new(0.1, 0.05, 0.8), Vector3::BACK, Vector3::RIGHT),
        ] {
            let basis = portrait_item_basis(size);
            assert_eq!(basis * length, Vector3::UP);
            assert_eq!(basis * width, Vector3::BACK);
            assert_eq!(basis * length.cross(width), Vector3::RIGHT);
            assert_eq!(basis.determinant(), 1.0);
        }
    }
}

fn preview_model_bounds(model: &Gd<Node3D>) -> Aabb {
    let meshes = model
        .find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done();
    let mut bounds = meshes
        .iter_shared()
        .map(|node| {
            let mesh = node.cast::<MeshInstance3D>();
            let local = mesh.get_aabb().merge(mesh.get_custom_aabb());
            mesh.get_global_transform() * local
        })
        .reduce(|bounds, next| bounds.merge(next))
        .unwrap_or_default();
    let animations = model
        .find_children_ex("*")
        .type_("WowAnimationPlayer")
        .owned(false)
        .done();
    for node in animations.iter_shared() {
        let animation = node.cast::<WowAnimationPlayer>();
        let Some(local) = animation.bind().preview_loop_bounds() else {
            continue;
        };
        let parent = animation
            .get_parent()
            .expect("M2 animation parent")
            .cast::<Node3D>();
        bounds = bounds.merge(parent.get_global_transform() * local);
    }
    bounds
}

/// A transparent own-world viewport with the sheet camera and its light.
fn model_viewport() -> (Gd<SubViewport>, Gd<Node3D>, Gd<Camera3D>) {
    let mut viewport = SubViewport::new_alloc();
    viewport.set_name("CharacterModelViewport");
    viewport.set_use_own_world_3d(true);
    viewport.set_transparent_background(true);
    viewport.set_update_mode(UpdateMode::ALWAYS);
    let mut root = Node3D::new_alloc();
    root.set_name("CharacterModelSceneRoot");
    let mut camera = Camera3D::new_alloc();
    camera.set_name("Camera");
    camera.set_fov(CAMERA_FOV);
    camera.set_near(0.05);
    camera.set_far(100.0);
    // m2.gdshader lights opaque batches inside a directional light pass.
    let mut light = DirectionalLight3D::new_alloc();
    light.set_name("SceneLight");
    root.add_child(&camera);
    root.add_child(&light);
    viewport.add_child(&root);
    (viewport, root, camera)
}

fn camera_light_direction(camera_transform: Transform3D) -> Vector3 {
    (camera_transform.basis * Vector3::new(0.0, 0.0, -1.0)).normalized()
}

/// Preview fill and a key whose direction is the direction light travels.
pub(crate) fn bind_preview_light(visual: &Gd<Node3D>, rays: Vector3) {
    let meshes = visual
        .find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done();
    for node in meshes.iter_shared() {
        let mesh = node.cast::<MeshInstance3D>();
        let Some(material) = mesh.get_active_material(0) else {
            continue;
        };
        bind_preview_batch(material.cast::<ShaderMaterial>(), rays);
    }
}

fn bind_preview_batch(mut material: Gd<ShaderMaterial>, rays: Vector3) {
    let key = crate::assets::material::PREVIEW_ADDITIVE_SHADER_META;
    if let Some(shader) = material.get_shader()
        && shader.has_meta(key)
    {
        let preview = shader.get_meta(key).to::<Gd<godot::classes::Shader>>();
        material.set_shader(&preview);
    }
    for name in ["ambient", "horizon_ambient", "ground_ambient"] {
        material.set_shader_parameter(name, &AMBIENT.to_variant());
    }
    material.set_shader_parameter("direct", &DIRECT.to_variant());
    material.set_shader_parameter("sun_direction", &rays.to_variant());
}

#[cfg(test)]
mod tests {
    use super::camera_light_direction;
    use godot::prelude::*;

    #[test]
    fn model_scene_key_light_travels_toward_the_model_from_the_camera() {
        let camera_basis =
            Basis::from_cols(Vector3::new(0.0, 0.0, -1.0), Vector3::UP, Vector3::RIGHT);
        let camera = Transform3D::new(camera_basis, Vector3::new(5.0, 0.0, 0.0));
        let rays = camera_light_direction(camera);
        assert!((rays - Vector3::new(-1.0, 0.0, 0.0)).length() < 0.00001);
    }
}

/// Visual slots of a player appearance, for automation.
pub(super) fn appearance_slots(appearance: Option<&UnitAppearance>) -> VarArray {
    let mut slots = VarArray::new();
    if let Some(UnitAppearance::Player(_, equipment, _)) = appearance {
        for entry in &equipment.entries {
            slots.push(&format!("{:?}", entry.slot).to_variant());
        }
    }
    slots
}

impl ModelPreview {
    /// The shown model, its appearance's visual slots and whether a re-dress is loading.
    pub(super) fn snapshot(&self, state: &mut VarDictionary) {
        let model = self.scene.as_ref().and_then(|scene| scene.model.as_ref());
        state.set("model_shown", model.is_some());
        let bounds = model.map(mesh_bounds).unwrap_or_default();
        state.set("model_bounds", &bounds.to_variant());
        state.set("model_pending", self.pending.is_some());
        state.set("model_slots", &appearance_slots(self.shown.as_ref()));
        state.set("model_yaw", self.yaw);
    }
}
