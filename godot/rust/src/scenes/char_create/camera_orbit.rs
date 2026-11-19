//! Renderer-free creation camera: interpolate between the backdrop and character shots.

use std::f32::consts::{PI, TAU};

use game_engine_core::creation_camera_data::CategoryCamera;
use glam::{Vec2, Vec3};

use super::deps::char_create_component::CameraControl;

const ORBIT_PITCH_LIMIT: f32 = 0.15;
const CAMERA_EASE_RATE: f32 = 12.0;
// Blizzard_CustomizationUI.lua's zoom controls step by 20 on its 0–100 scale.
const ZOOM_STEP: f32 = 0.2;

#[derive(Clone, Copy)]
pub(super) struct Shot {
    pub focus: Vec3,
    pub distance: f32,
    pitch: f32,
}

impl Shot {
    pub fn from_eye(eye: Vec3, focus: Vec3) -> Self {
        let offset = eye - focus;
        let distance = offset.length();
        Self {
            focus,
            distance,
            pitch: (offset.y / distance).asin(),
        }
    }

    pub fn from_head(focus: Vec3, portrait_distance: f32, offset: Vec3) -> Self {
        // In the +Z-aligned creation stage, model forward/side/up become dolly,
        // horizontal framing and eye rise. The portrait provides the head anchor.
        let focus = focus + Vec3::X * offset.y;
        let dolly = portrait_distance + offset.x;
        Self::from_eye(focus + Vec3::new(0.0, offset.z, dolly), focus)
    }

    fn lerp(self, target: Self, t: f32) -> Self {
        Self {
            focus: self.focus.lerp(target.focus, t),
            distance: self.distance + (target.distance - self.distance) * t,
            pitch: self.pitch + (target.pitch - self.pitch) * t,
        }
    }
}

pub(super) struct CreationOrbit {
    pub shot: Shot,
    yaw: f32,
    pitch: f32,
    category: Option<u32>,
    manual_zoom: Option<f32>,
}

impl CreationOrbit {
    pub fn new(shot: Shot) -> Self {
        Self {
            shot,
            yaw: 0.0,
            pitch: 0.0,
            category: None,
            manual_zoom: None,
        }
    }

    pub fn eye(&self) -> Vec3 {
        let pitch = self.shot.pitch + self.pitch;
        self.shot.focus
            + Vec3::new(
                self.yaw.sin() * pitch.cos(),
                pitch.sin(),
                self.yaw.cos() * pitch.cos(),
            ) * self.shot.distance
    }

    pub fn drag(&mut self, delta: Vec2) {
        self.yaw = (self.yaw + delta.x).rem_euclid(TAU);
        self.pitch = (self.pitch + delta.y).clamp(-ORBIT_PITCH_LIMIT, ORBIT_PITCH_LIMIT);
    }

    pub fn select_category(&mut self, category: Option<u32>) {
        if self.category != category {
            self.category = category;
            self.manual_zoom = None;
        }
    }

    pub fn apply_control(&mut self, control: CameraControl, category_zoom: f32) {
        let zoom = self.manual_zoom.unwrap_or(category_zoom);
        match control {
            CameraControl::Reset => {
                self.yaw = 0.0;
                self.pitch = 0.0;
                self.manual_zoom = None;
            }
            CameraControl::ZoomIn => self.manual_zoom = Some((zoom + ZOOM_STEP).min(1.0)),
            CameraControl::ZoomOut => self.manual_zoom = Some((zoom - ZOOM_STEP).max(0.0)),
            CameraControl::RotateLeft => self.yaw = (self.yaw - PI / 12.0).rem_euclid(TAU),
            CameraControl::RotateRight => self.yaw = (self.yaw + PI / 12.0).rem_euclid(TAU),
        }
    }

    pub fn ease_toward(
        &mut self,
        body: Shot,
        head: Shot,
        category: CategoryCamera,
        model_offset: f32,
        near_clip: f32,
        delta_secs: f32,
    ) {
        let zoom = self.manual_zoom.unwrap_or(category.zoom);
        let mut target = body.lerp(head, zoom);
        target.distance =
            (target.distance + model_offset + category.distance_offset).max(near_clip);
        let weight = 1.0 - (-CAMERA_EASE_RATE * delta_secs).exp();
        self.shot = self.shot.lerp(target, weight);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_engine_core::{
        asset_product::AssetProduct, creation_camera_data::CreationCameraCatalog,
    };
    use std::path::Path;

    #[test]
    fn camera_tracks_authored_category_zoom_and_offset_without_snapping() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let cameras = CreationCameraCatalog::load(&root).unwrap();
        let (offset, hair) = cameras.lookup(AssetProduct::Retail, 1, Some(4)).unwrap();
        let (_, body_category) = cameras.lookup(AssetProduct::Retail, 1, Some(1)).unwrap();
        let (_, felguard) = cameras.lookup(AssetProduct::Retail, 1, Some(42)).unwrap();
        assert_eq!(
            (hair.zoom, body_category.zoom, felguard.zoom),
            (1.0, 0.2, 0.3)
        );
        assert!((felguard.distance_offset - 1.4).abs() < 0.001);
        let body = Shot::from_eye(Vec3::new(0.0, 1.0, 8.0), Vec3::Y);
        let head = Shot::from_head(Vec3::Y * 2.0, 1.0, offset);
        let mut orbit = CreationOrbit::new(body);
        orbit.ease_toward(body, head, hair, 0.0, 0.1, 0.02);
        assert!(orbit.shot.focus.y > body.focus.y && orbit.shot.focus.y < head.focus.y);
        assert!(orbit.shot.distance < body.distance && orbit.shot.distance > head.distance);
        for (category, zoom, offset) in [
            (hair, 1.0, 0.0),
            (body_category, 0.2, 0.0),
            (felguard, 0.3, 1.4),
        ] {
            for _ in 0..120 {
                orbit.ease_toward(body, head, category, -0.34, 0.1, 1.0 / 60.0);
            }
            let focus = body.focus.lerp(head.focus, zoom);
            let distance = body.distance * (1.0 - zoom) + head.distance * zoom - 0.34 + offset;
            assert!(orbit.shot.focus.abs_diff_eq(focus, 0.001));
            assert!((orbit.shot.distance - distance).abs() < 0.001);
        }
    }
}
