//! Authored race backdrop and selected character behind the creation screen
//! (original `src/scenes/char_create/scene.rs`).

use std::{
    f32::consts::FRAC_PI_2,
    fs,
    path::{Path, PathBuf},
};

use game_engine_core::{
    asset::m2_format::{
        m2_camera::{parse_camera_snapshot, parse_portrait_camera},
        m2_light,
    },
    creation_camera_data::CreationCameraCatalog,
    creation_scene_data::{CreationSceneCatalog, Framing, normalize_scene, vertical_fov},
    customization_data::CustomizationDb,
    player_model_data::player_asset_product,
};
use game_engine_ui_model::char_create_component::CharCreateMode;
use glam::Vec3;
use godot::{
    classes::{Camera3D, DirectionalLight3D, MeshInstance3D, Node3D, ShaderMaterial},
    prelude::*,
};
use shared::components::{CharacterAppearance, CharacterVisual, EquipmentAppearance, Player};

use super::{
    CharCreateState,
    camera_orbit::{CreationOrbit, Shot},
};
use crate::assets::{
    build_model,
    creature::{CachedModel, cache_model_files, cache_model_textures, local_resolver},
    player::{build_player_model, prepare_player_parts},
    read_model, wow_vec3,
};

struct Backdrop {
    fdid: u32,
    node: Gd<Node3D>,
    framing: Framing,
    ambient: Vector3,
}

#[derive(PartialEq)]
struct CharacterKey {
    race: u8,
    class: u8,
    appearance: CharacterAppearance,
}

#[derive(Clone, Copy)]
struct HeadAnchor {
    focus: Vec3,
    portrait_distance: f32,
}

struct PreviewCharacter {
    key: CharacterKey,
    node: Gd<Node3D>,
    head: HeadAnchor,
}

struct Scene {
    root: Gd<Node3D>,
    camera: Gd<Camera3D>,
    orbit: CreationOrbit,
    backdrop: Backdrop,
    character: Option<PreviewCharacter>,
}

pub(crate) struct CreationScene {
    data_root: PathBuf,
    catalog: Option<CreationSceneCatalog>,
    camera_catalog: Option<CreationCameraCatalog>,
    scene: Option<Scene>,
}

impl CreationScene {
    pub fn new(data_root: PathBuf) -> Self {
        Self {
            data_root,
            catalog: None,
            camera_catalog: None,
            scene: None,
        }
    }

    pub fn reset(&mut self) {
        if let Some(scene) = self.scene.take() {
            scene.root.free();
        }
    }

    /// `drag` is the scaled left-drag orbit delta for this frame.
    pub fn sync(
        &mut self,
        parent: &mut Gd<Node3D>,
        state: &mut CharCreateState,
        db: &CustomizationDb,
        aspect: f32,
        drag: glam::Vec2,
        delta_secs: f32,
    ) -> Result<(), String> {
        let fdid = self.catalog()?.lookup(state.selected_race)?;
        if self
            .scene
            .as_ref()
            .is_none_or(|scene| scene.backdrop.fdid != fdid)
        {
            let backdrop = load_backdrop(&self.data_root, fdid)?;
            self.replace_backdrop(parent, backdrop);
        }
        if self.camera_catalog.is_none() {
            self.camera_catalog = Some(CreationCameraCatalog::load(&self.data_root)?);
        }
        let cameras = self.camera_catalog.as_ref().expect("camera catalog loaded");
        let scene = self.scene.as_mut().expect("backdrop loaded above");
        scene.sync_character(&self.data_root, state, db)?;
        scene.ease_orbit(state, db, cameras, drag, delta_secs)?;
        scene.place_camera(aspect);
        Ok(())
    }

    fn catalog(&mut self) -> Result<&CreationSceneCatalog, String> {
        if self.catalog.is_none() {
            self.catalog = Some(CreationSceneCatalog::load(&self.data_root)?);
        }
        Ok(self.catalog.as_ref().expect("catalog loaded above"))
    }

    fn replace_backdrop(&mut self, parent: &mut Gd<Node3D>, backdrop: Backdrop) {
        let Some(scene) = self.scene.as_mut() else {
            let mut root = Node3D::new_alloc();
            root.set_name("CharacterCreateScene");
            root.add_child(&backdrop.node);
            let mut camera = Camera3D::new_alloc();
            camera.set_name("Camera");
            root.add_child(&camera);
            // m2.gdshader lights opaque batches only inside a directional light pass;
            // with `direct` zero this contributes the authored ambient alone.
            let mut light = DirectionalLight3D::new_alloc();
            light.set_name("SceneLight");
            root.add_child(&light);
            parent.add_child(&root);
            camera.make_current();
            self.scene = Some(Scene {
                root,
                camera,
                orbit: CreationOrbit::new(backdrop.body_shot()),
                backdrop,
                character: None,
            });
            return;
        };
        scene.root.add_child(&backdrop.node);
        scene.orbit = CreationOrbit::new(backdrop.body_shot());
        let previous = std::mem::replace(&mut scene.backdrop, backdrop);
        previous.node.free();
        if let Some(character) = &scene.character {
            bind_scene_ambient(&character.node, scene.backdrop.ambient);
        }
    }
}

impl Backdrop {
    fn body_shot(&self) -> Shot {
        Shot::from_eye(self.framing.eye, self.framing.focus)
    }
}

impl Scene {
    fn ease_orbit(
        &mut self,
        state: &mut CharCreateState,
        db: &CustomizationDb,
        cameras: &CreationCameraCatalog,
        drag: glam::Vec2,
        delta_secs: f32,
    ) -> Result<(), String> {
        let race = state.customization_race();
        let sex = state.selected_sex;
        let model = db
            .chr_model_id(race, sex)
            .ok_or_else(|| format!("no customization camera model for race {race} body {sex}"))?;
        let category = (state.mode == CharCreateMode::Customize && state.selected_category != 0)
            .then_some(state.selected_category);
        let (face_offset, camera) = cameras.lookup(player_asset_product(race), model, category)?;
        let anchor = self
            .character
            .as_ref()
            .expect("preview character loaded")
            .head;
        let head = Shot::from_head(anchor.focus, anchor.portrait_distance, face_offset);
        self.orbit.select_category(category);
        if let Some(control) = state.camera_action.take() {
            self.orbit.apply_control(control, camera.zoom);
        }
        if drag != glam::Vec2::ZERO {
            self.orbit.drag(drag);
        }
        self.orbit.ease_toward(
            self.backdrop.body_shot(),
            head,
            camera,
            db.presentation_for(race, sex).camera_distance_offset,
            self.backdrop.framing.near,
            delta_secs,
        );
        Ok(())
    }

    fn sync_character(
        &mut self,
        data_root: &Path,
        state: &CharCreateState,
        db: &CustomizationDb,
    ) -> Result<(), String> {
        let key = CharacterKey {
            race: state.customization_race(),
            class: state.selected_class,
            appearance: state.appearance.clone(),
        };
        if self
            .character
            .as_ref()
            .is_some_and(|character| character.key == key)
        {
            return Ok(());
        }
        let next = self.build_character(data_root, key, db)?;
        if let Some(previous) = self.character.replace(next) {
            previous.node.free();
        }
        self.root.add_child(
            &self
                .character
                .as_ref()
                .expect("preview character replaced")
                .node,
        );
        Ok(())
    }

    fn build_character(
        &self,
        data_root: &Path,
        key: CharacterKey,
        db: &CustomizationDb,
    ) -> Result<PreviewCharacter, String> {
        let player = Player {
            name: String::new(),
            race: key.race,
            class: key.class,
            appearance: key.appearance.clone(),
        };
        // Original creation previews the unequipped body.
        let visual = CharacterVisual::from(&player);
        let parts =
            prepare_player_parts(data_root, &visual, &EquipmentAppearance::default(), None)?;
        let scale = db
            .presentation_for(key.race, key.appearance.sex)
            .customize_scale;
        let head = self
            .character
            .as_ref()
            .filter(|character| {
                character.key.race == key.race && character.key.appearance.sex == key.appearance.sex
            })
            .map(|character| character.head)
            .map_or_else(|| load_head_anchor(&parts.model(), scale), Ok)?;
        let mut node = build_player_model(data_root, parts)?;
        node.set_name("CreationCharacter");
        node.set_rotation(Vector3::new(0.0, -FRAC_PI_2, 0.0));
        node.set_scale(Vector3::ONE * scale);
        bind_scene_ambient(&node, self.backdrop.ambient);
        Ok(PreviewCharacter { key, node, head })
    }

    fn place_camera(&mut self, aspect: f32) {
        let framing = self.backdrop.framing;
        self.camera
            .set_fov(vertical_fov(framing.fov, aspect).to_degrees());
        self.camera.set_near(framing.near);
        self.camera.set_far(framing.far);
        self.camera.look_at_from_position(
            Vector3::from_array(self.orbit.eye().to_array()),
            Vector3::from_array(self.orbit.shot.focus.to_array()),
        );
    }
}

fn load_head_anchor(body: &CachedModel, scale: f32) -> Result<HeadAnchor, String> {
    let path = &body.path;
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let portrait =
        parse_portrait_camera(&bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    let portrait_focus = wow_vec3(portrait.target);
    let portrait_distance = portrait_focus.distance_to(wow_vec3(portrait.position)) * scale;
    let model_rotation = glam::Quat::from_rotation_y(-FRAC_PI_2);
    let mut focus = model_rotation * (Vec3::from_array(portrait_focus.to_array()) * scale);
    // Include the crown in the shot, not just the portrait's face point. The body
    // vertex pool includes the alternate hairstyles, so changing Hair does not move the camera.
    let crown = body
        .model
        .vertices
        .iter()
        .map(|vertex| vertex.position[2])
        .reduce(f32::max)
        .ok_or_else(|| format!("{}: body has no vertices", path.display()))?;
    focus.y = f32::midpoint(focus.y, (crown * scale).max(focus.y));
    Ok(HeadAnchor {
        focus,
        portrait_distance,
    })
}

fn load_backdrop(data_root: &Path, fdid: u32) -> Result<Backdrop, String> {
    let resolver = local_resolver(data_root);
    let path = cache_model_files(&resolver, data_root, fdid)?;
    let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let camera = parse_camera_snapshot(&bytes)?;
    let lights = m2_light::parse_file_lights(&bytes)?;
    let gpath = GString::from(path.to_string_lossy().as_ref());
    let model = read_model(&gpath)?;
    cache_model_textures(&resolver, data_root, &[0; 3], &model)?;
    let anchor = model
        .attachments
        .iter()
        .find(|point| point.id == 0)
        .ok_or_else(|| format!("creation scene {fdid}: attachment 0 missing"))?;
    let normalized = normalize_scene(&camera, anchor.position);
    let ambient = Vector3::from_array(m2_light::scene_ambient(&lights, &model.global_sequences));
    let (mut node, missing) = build_model(&model, &gpath, &[0; 3], None)?;
    if !missing.is_empty() {
        godot_warn!("Creation scene {fdid} missing authored texture FDIDs: {missing:?}");
    }
    node.set_name(&format!("CharCreateBackdrop_{fdid}"));
    place_backdrop(&mut node, normalized.rotation, normalized.translation);
    // Retail lights a standalone model scene with the model's own ambient.
    bind_scene_ambient(&node, ambient);
    Ok(Backdrop {
        fdid,
        node,
        framing: normalized.framing,
        ambient,
    })
}

fn place_backdrop(node: &mut Gd<Node3D>, rotation: glam::Quat, translation: glam::Vec3) {
    let rotation = rotation.to_array();
    node.set_transform(Transform3D::new(
        Basis::from_quaternion(Quaternion::new(
            rotation[0],
            rotation[1],
            rotation[2],
            rotation[3],
        )),
        Vector3::from_array(translation.to_array()),
    ));
}

/// `RetailSceneLight::m2_scene`: uniform ambient, no direct light or fog.
fn bind_scene_ambient(visual: &Gd<Node3D>, ambient: Vector3) {
    let meshes = visual
        .find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done();
    for node in meshes.iter_shared() {
        let mesh = node.cast::<MeshInstance3D>();
        // M2 batches and WMO groups each have one surface and one ShaderMaterial.
        let mut material = mesh
            .get_active_material(0)
            .expect("M2 or WMO batch has an authored material")
            .cast::<ShaderMaterial>();
        for name in ["ambient", "horizon_ambient", "ground_ambient"] {
            material.set_shader_parameter(name, &ambient.to_variant());
        }
        material.set_shader_parameter("direct", &Vector3::ZERO.to_variant());
    }
}
