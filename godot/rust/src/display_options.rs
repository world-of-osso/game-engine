//! Native display settings shared by startup and live Options edits.

use std::sync::atomic::{AtomicBool, Ordering};

use game_engine_core::client_options_data::{
    AntiAliasMode, DisplayMode, GraphicsOptionsFile, MAX_FRAME_RATE_LIMIT, MIN_FRAME_RATE_LIMIT,
    anisotropic_filtering_level, load_options_file_with_legacy,
};
use godot::classes::{
    CanvasLayer, ColorRect, DisplayServer, Engine, Node, PackedScene, ProjectSettings,
    RenderingServer, ResourceLoader, Shader, Viewport,
    control::{LayoutPreset, MouseFilter},
    display_server::{VSyncMode, WindowFlags, WindowMode},
    viewport::{AnisotropicFiltering, Msaa},
};
use godot::prelude::*;

const WINDOW_MODE_SETTING: &str = "display/window/size/mode";
const DEPTH_PREPASS_SETTING: &str = "rendering/driver/depth_prepass/enable";
const DIRECTIONAL_SHADOW_SIZE: &str = "rendering/lights_and_shadows/directional_shadow/size";
const DIRECTIONAL_SHADOW_16_BITS: &str = "rendering/lights_and_shadows/directional_shadow/16_bits";

/// Core extensions load before `Main` reads the mode for its first native window.
pub(crate) fn initialize_window_mode() {
    if Engine::singleton().is_editor_hint() || has_window_mode_override() {
        return;
    }
    let mut settings = ProjectSettings::singleton();
    let options = load_options_file_with_legacy(&legacy_options_path(&settings));
    if let Some(mode) = options.graphics.display_mode {
        settings.set_setting(WINDOW_MODE_SETTING, &native_window_mode(mode).to_variant());
    }
}

fn has_window_mode_override() -> bool {
    // Godot consumes native flags before exposing OS.get_cmdline_args().
    std::env::args_os()
        .skip(1)
        .take_while(|arg| arg != "--" && arg != "++")
        .any(|arg| {
            matches!(
                arg.to_str(),
                Some("-f" | "--fullscreen" | "-m" | "--maximized" | "-w" | "--windowed" | "--wid")
            )
        })
}

fn legacy_options_path(settings: &ProjectSettings) -> std::path::PathBuf {
    std::path::PathBuf::from(
        settings
            .globalize_path("res://../data/ui/options_settings.ron")
            .to_string(),
    )
}

fn native_window_mode(mode: DisplayMode) -> WindowMode {
    match mode {
        DisplayMode::Windowed => WindowMode::WINDOWED,
        DisplayMode::WindowedFullscreen => WindowMode::FULLSCREEN,
    }
}

pub(crate) fn apply_window_mode(mode: DisplayMode) {
    let mut display = DisplayServer::singleton();
    if display.get_name() == "headless" {
        return;
    }
    let native = native_window_mode(mode);
    if display.window_get_mode() != native {
        display.window_set_mode(native);
    }
    // Fullscreen has native borderless semantics; clear any residual flag on return.
    if mode == DisplayMode::Windowed && display.window_get_flag(WindowFlags::BORDERLESS) {
        display.window_set_flag(WindowFlags::BORDERLESS, false);
    }
}

/// Godot Main::setup2 invokes Servers extensions before constructing RenderingServer.
/// Never call this from Options: opaque depth pipelines cache this startup choice.
pub(crate) fn initialize_ssao_prepass() {
    let mut settings = ProjectSettings::singleton();
    let options = load_options_file_with_legacy(&legacy_options_path(&settings));
    settings.set_setting(
        DEPTH_PREPASS_SETTING,
        &options.graphics.ssao_enabled.to_variant(),
    );
}

pub(crate) fn apply_graphics_display_options(
    graphics: &GraphicsOptionsFile,
    viewport: &mut Gd<Viewport>,
) {
    let scale = graphics.clone().clamped().render_scale;
    viewport.set_scaling_3d_scale(scale);
    update_rcas_layer(viewport, scale);
    update_bloom(viewport, graphics);
    update_anti_alias(viewport, graphics);
    update_anisotropic_filtering(viewport, graphics);
    update_directional_shadow_size(graphics);
    update_world_effects(viewport);
    update_water_scene_reflections(graphics.water_scene_reflections);

    let vsync_mode = if graphics.vsync_enabled {
        VSyncMode::MAILBOX
    } else {
        VSyncMode::DISABLED
    };
    DisplayServer::singleton().window_set_vsync_mode(vsync_mode);

    let max_fps = if graphics.frame_rate_limit_enabled {
        i32::from(
            graphics
                .frame_rate_limit
                .clamp(MIN_FRAME_RATE_LIMIT, MAX_FRAME_RATE_LIMIT),
        )
    } else {
        0
    };
    Engine::singleton().set_max_fps(max_fps);
}

fn update_water_scene_reflections(enabled: bool) {
    // The project shader global starts Off. Keep the render-side setting change-driven,
    // without a synchronous RenderingServer read or a walk of the streamed materials.
    static ENABLED: AtomicBool = AtomicBool::new(false);
    if ENABLED.swap(enabled, Ordering::Relaxed) != enabled {
        crate::rebuild_guard::set_global_shader_parameter(
            &mut RenderingServer::singleton(),
            "water_scene_reflections",
            &enabled.to_variant(),
        );
    }
}

const RCAS_LAYER_NAME: &str = "NativeRcasLayer";
const BLOOM_CONTROLLER_NAME: &str = "NativeBloom";
const TAA_CONTROLLER_NAME: &str = "NativeTaa";
const WORLD_EFFECTS_CONTROLLER_NAME: &str = "NativeWorldEffects";

fn update_world_effects(viewport: &mut Gd<Viewport>) {
    // Renderer startup choice, not the saved value awaiting restart.
    let ssao = ProjectSettings::singleton()
        .get_setting(DEPTH_PREPASS_SETTING)
        .to::<bool>();
    let existing = viewport.try_get_node_as::<Node>(WORLD_EFFECTS_CONTROLLER_NAME);
    if existing.is_none() && !ssao {
        return;
    }
    let mut controller = existing.unwrap_or_else(|| spawn_world_effects_controller(viewport));
    controller.call("configure", &[ssao.to_variant()]);
}

fn spawn_world_effects_controller(viewport: &mut Gd<Viewport>) -> Gd<Node> {
    let scene = ResourceLoader::singleton()
        .load("res://scenes/world_effects.tscn")
        .expect("Cannot load native world effects controller scene")
        .try_cast::<PackedScene>()
        .expect("Native world effects controller is not a PackedScene");
    let mut controller = scene
        .instantiate()
        .expect("Cannot instantiate native world effects controller");
    controller.set_name(WORLD_EFFECTS_CONTROLLER_NAME);
    viewport.add_child(&controller);
    controller
}

/// Resizes the sun's shadow atlas to the quality preset's when it differs. Godot sizes it
/// from the project setting at startup and reallocates it on every resize, so the setting
/// is kept equal to the atlas and an unchanged preset does nothing.
fn update_directional_shadow_size(graphics: &GraphicsOptionsFile) {
    let size = i32::try_from(graphics.graphics_quality.preset().shadow_map_size)
        .expect("shadow map size fits i32");
    let mut settings = ProjectSettings::singleton();
    if settings.get_setting(DIRECTIONAL_SHADOW_SIZE).to::<i32>() == size {
        return;
    }
    let use_16_bits = settings
        .get_setting(DIRECTIONAL_SHADOW_16_BITS)
        .to::<bool>();
    RenderingServer::singleton().directional_shadow_atlas_set_size(size, use_16_bits);
    settings.set_setting(DIRECTIONAL_SHADOW_SIZE, &size.to_variant());
}

fn update_anisotropic_filtering(viewport: &mut Gd<Viewport>, graphics: &GraphicsOptionsFile) {
    // Retail textureFilteringMode default 5 = 16x; the option stores the multiplier.
    let level = match anisotropic_filtering_level(graphics.anisotropic_filtering) {
        1 => AnisotropicFiltering::DISABLED,
        2 => AnisotropicFiltering::ANISOTROPY_2X,
        4 => AnisotropicFiltering::ANISOTROPY_4X,
        8 => AnisotropicFiltering::ANISOTROPY_8X,
        _ => AnisotropicFiltering::ANISOTROPY_16X,
    };
    viewport.set_anisotropic_filtering_level(level);
}

fn update_anti_alias(viewport: &mut Gd<Viewport>, graphics: &GraphicsOptionsFile) {
    let sampling = match graphics.anti_alias {
        AntiAliasMode::Msaa4x => Msaa::MSAA_4X,
        AntiAliasMode::None | AntiAliasMode::Taa => Msaa::DISABLED,
    };
    viewport.set_msaa_3d(sampling);
    viewport.set_msaa_2d(sampling);
    viewport.set_use_taa(false);
    let mut controller = viewport
        .try_get_node_as::<Node>(TAA_CONTROLLER_NAME)
        .unwrap_or_else(|| spawn_taa_controller(viewport));
    controller.call(
        "configure",
        &[
            (graphics.anti_alias == AntiAliasMode::Taa).to_variant(),
            graphics.bloom_enabled.to_variant(),
        ],
    );
}

fn spawn_taa_controller(viewport: &mut Gd<Viewport>) -> Gd<Node> {
    let scene = ResourceLoader::singleton()
        .load("res://scenes/taa.tscn")
        .expect("Cannot load native TAA controller scene")
        .try_cast::<PackedScene>()
        .expect("Native TAA controller is not a PackedScene");
    let mut controller = scene
        .instantiate()
        .expect("Cannot instantiate native TAA controller");
    controller.set_name(TAA_CONTROLLER_NAME);
    viewport.add_child(&controller);
    controller
}

fn update_bloom(viewport: &mut Gd<Viewport>, graphics: &GraphicsOptionsFile) {
    let existing = viewport.try_get_node_as::<Node>(BLOOM_CONTROLLER_NAME);
    if existing.is_none() && !graphics.bloom_enabled {
        return;
    }
    let mut controller = existing.unwrap_or_else(|| spawn_bloom_controller(viewport));
    controller.call(
        "configure",
        &[
            graphics.bloom_enabled.to_variant(),
            graphics.bloom_intensity.clamp(0.0, 1.0).to_variant(),
        ],
    );
}

fn spawn_bloom_controller(viewport: &mut Gd<Viewport>) -> Gd<Node> {
    let scene = ResourceLoader::singleton()
        .load("res://scenes/bloom.tscn")
        .expect("Cannot load native bloom controller scene")
        .try_cast::<PackedScene>()
        .expect("Native bloom controller is not a PackedScene");
    let mut controller = scene
        .instantiate()
        .expect("Cannot instantiate native bloom controller");
    controller.set_name(BLOOM_CONTROLLER_NAME);
    viewport.add_child(&controller);
    controller
}

fn update_rcas_layer(viewport: &mut Gd<Viewport>, scale: f32) {
    let existing = viewport.try_get_node_as::<CanvasLayer>(RCAS_LAYER_NAME);
    if scale >= 0.999 {
        if let Some(mut layer) = existing {
            layer.hide();
        }
        return;
    }
    if let Some(mut layer) = existing {
        layer.show();
        return;
    }

    let shader = ResourceLoader::singleton()
        .load("res://shaders/rcas.gdshader")
        .expect("Cannot load native RCAS shader")
        .try_cast::<Shader>()
        .expect("Native RCAS shader has wrong resource type");
    let mut material = crate::rebuild_guard::new_shader_material();
    material.set_shader(&shader);

    let mut layer = CanvasLayer::new_alloc();
    layer.set_name(RCAS_LAYER_NAME);
    layer.set_layer(-100);
    let mut rect = ColorRect::new_alloc();
    rect.set_anchors_preset(LayoutPreset::FULL_RECT);
    rect.set_mouse_filter(MouseFilter::IGNORE);
    rect.set_material(&material);
    layer.add_child(&rect);
    viewport.add_child(&layer);
}
