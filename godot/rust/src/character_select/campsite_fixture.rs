//! Native campsite regression without an account or roster model.

use std::path::PathBuf;

use godot::{
    classes::{Node3D, ProjectSettings},
    prelude::*,
};

use super::CharacterPreview;

#[derive(GodotClass)]
#[class(base=Node3D)]
struct CampsitePreviewFixture {
    base: Base<Node3D>,
    data_root: PathBuf,
    preview: CharacterPreview,
}

#[godot_api]
impl INode3D for CampsitePreviewFixture {
    fn init(base: Base<Node3D>) -> Self {
        let data_root = PathBuf::from(
            ProjectSettings::singleton()
                .globalize_path("res://../data")
                .to_string(),
        );
        let preview = CharacterPreview::new(
            data_root.clone(),
            game_engine_core::graphics_quality_data::GraphicsQuality::default()
                .preset()
                .shadow_cascades,
        );
        Self {
            base,
            data_root,
            preview,
        }
    }

    fn exit_tree(&mut self) {
        self.preview.reset();
    }
}

#[godot_api]
impl CampsitePreviewFixture {
    #[func]
    fn offered_scenes(&self) -> VarDictionary {
        let mut result = VarDictionary::new();
        match crate::authored_campsites(&self.data_root) {
            Ok(campsites) => {
                for scene in campsites.scenes {
                    result.set(scene.id, GString::from(scene.name.as_str()));
                }
            }
            Err(error) => result.set("error", GString::from(error.as_str())),
        }
        result
    }

    #[func]
    fn select_scene(&mut self, id: u32) {
        self.preview.select_scene(id);
    }

    #[func]
    fn tick(&mut self) -> GString {
        let mut parent = self.to_gd().upcast::<Node3D>();
        self.preview
            .sync(&mut parent, None, 720.0, glam::Vec2::ZERO)
            .err()
            .unwrap_or_default()
            .as_str()
            .into()
    }

    #[func]
    fn ready(&self) -> bool {
        self.preview.is_ready()
    }
}
