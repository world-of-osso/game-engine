use crate::client_options_data::ClientOptionsFile;
use crate::input_bindings_data::{BindingKey, InputAction, InputBinding};
use crate::realm_preset_data::RealmPreset;

#[test]
fn interact_on_left_click_defaults_on_and_an_explicit_off_survives_reload() {
    assert!(ClientOptionsFile::default().hud.interact_on_left_click);
    let legacy = "(hud:(show_minimap:true,show_action_bars:true,show_nameplates:true,show_health_bars:true,show_target_marker:true,show_fps_overlay:false))";
    let mut options: ClientOptionsFile = ron::de::from_str(legacy).unwrap();
    assert!(options.hud.interact_on_left_click);
    options.hud.interact_on_left_click = false;
    let saved = ron::ser::to_string(&options).unwrap();
    assert!(saved.contains("interactOnLeftClick:false"));
    let reloaded: ClientOptionsFile = ron::de::from_str(&saved).unwrap();
    assert!(!reloaded.hud.interact_on_left_click);
}

#[test]
fn full_options_round_trip_keeps_custom_values() {
    let mut file = ClientOptionsFile {
        accepted_eula: true,
        preferred_realm: RealmPreset::Prod,
        ..Default::default()
    };
    file.sound.master_volume = 0.23;
    file.camera.mouse_sensitivity = 0.008;
    file.camera.invert_y = true;
    file.graphics.anti_alias = crate::client_options_data::AntiAliasMode::Taa;
    file.graphics.ssao_enabled = true;
    file.hud.nameplate_style.health_colors.neutral = [0.2, 0.5, 0.8];
    file.hud.auto_loot = true;
    file.hud.combat_text.self_enabled = true;
    file.hud.combat_text.float_mode = 2;
    file.hud.healer_ground_rings.all_roles = true;
    file.hud.healer_ground_rings.raid_lowest = 3;
    file.bindings.assign(
        InputAction::TargetNearest,
        InputBinding::Keyboard(BindingKey::F5),
    );
    file.modal_offset = Some([13.0, -9.0]);
    file.modal_position = Some([44.0, 55.0]);
    let serialized = ron::ser::to_string(&file).unwrap();
    let restored: ClientOptionsFile = ron::de::from_str(&serialized).unwrap();
    assert!(restored.accepted_eula);
    assert_eq!(restored.preferred_realm, RealmPreset::Prod);
    assert_eq!(restored.sound.master_volume, 0.23);
    assert_eq!(restored.camera.mouse_sensitivity, 0.008);
    assert!(restored.camera.invert_y);
    assert_eq!(restored.graphics.anti_alias, file.graphics.anti_alias);
    assert!(restored.graphics.ssao_enabled);
    assert_eq!(
        restored.hud.nameplate_style.health_colors.neutral,
        [0.2, 0.5, 0.8]
    );
    assert!(restored.hud.auto_loot);
    assert!(restored.hud.combat_text.self_enabled);
    assert_eq!(restored.hud.combat_text.float_mode, 2);
    assert!(restored.hud.healer_ground_rings.all_roles);
    assert_eq!(restored.hud.healer_ground_rings.raid_lowest, 3);
    assert_eq!(
        restored.bindings.binding(InputAction::TargetNearest),
        Some(InputBinding::Keyboard(BindingKey::F5))
    );
    assert_eq!(restored.modal_offset, Some([13.0, -9.0]));
    assert_eq!(restored.modal_position, Some([44.0, 55.0]));
}

#[test]
fn display_mode_round_trips_and_legacy_settings_stay_windowed() {
    use crate::client_options_data::DisplayMode;

    let mut options: ClientOptionsFile =
        ron::de::from_str("(graphics:(renderScale:0.75))").unwrap();
    assert_eq!(options.graphics.display_mode, None);
    assert!(
        !ron::ser::to_string(&options)
            .unwrap()
            .contains("displayMode")
    );
    options.graphics.display_mode = Some(DisplayMode::WindowedFullscreen);
    let data = ron::ser::to_string(&options).unwrap();
    let loaded: ClientOptionsFile = ron::de::from_str(&data).unwrap();
    assert_eq!(loaded.graphics.display_mode, options.graphics.display_mode);
    assert_eq!(loaded.graphics.render_scale, 0.75);
}

#[test]
fn water_scene_reflections_default_on_and_round_trip_independently() {
    let old: ClientOptionsFile = ron::de::from_str("(graphics:(ssaoEnabled:false))").unwrap();
    assert!(old.graphics.water_scene_reflections);
    let mut disabled = old;
    disabled.graphics.water_scene_reflections = false;
    let serialized = ron::ser::to_string(&disabled).unwrap();
    let restored: ClientOptionsFile = ron::de::from_str(&serialized).unwrap();
    assert!(!restored.graphics.water_scene_reflections);
    assert!(!restored.graphics.ssao_enabled);
}

#[test]
fn ground_effect_draping_defaults_on_and_round_trips() {
    let mut options: ClientOptionsFile = ron::de::from_str("(graphics:())").unwrap();
    assert!(options.graphics.ground_effect_draping_enabled);
    options.graphics.ground_effect_draping_enabled = false;
    let saved = ron::ser::to_string(&options).unwrap();
    let restored: ClientOptionsFile = ron::de::from_str(&saved).unwrap();
    assert!(!restored.graphics.ground_effect_draping_enabled);
}

#[test]
fn frame_rate_limit_defaults_on_at_120() {
    let fresh = ClientOptionsFile::default();
    assert!(fresh.graphics.frame_rate_limit_enabled);
    assert_eq!(fresh.graphics.frame_rate_limit, 120);
    let old: ClientOptionsFile = ron::de::from_str("(graphics:(ssaoEnabled:false))").unwrap();
    assert!(old.graphics.frame_rate_limit_enabled);
    assert_eq!(old.graphics.frame_rate_limit, 120);
}

#[test]
fn encounter_view_defaults_to_timeline() {
    assert!(!ClientOptionsFile::default().hud.encounter_bars);
    let old: ClientOptionsFile = ron::de::from_str("(graphics:(ssaoEnabled:false))").unwrap();
    assert!(!old.hud.encounter_bars);
}

#[test]
fn removed_depth_of_field_old_file_loads_and_is_not_saved() {
    use crate::client_options_data::{load_options_file_from_path, save_options_file_to_path};
    let path = std::env::temp_dir().join(format!("removed-dof-options-{}.ron", std::process::id()));
    std::fs::write(
        &path,
        "(accepted_eula:true,graphics:(depthOfField:true,depth_of_field:true,ssaoEnabled:true,antiAlias:None,renderScale:0.75,bloomEnabled:false))",
    )
    .unwrap();
    let file = load_options_file_from_path(&path);
    assert!(file.accepted_eula);
    assert!(file.graphics.ssao_enabled);
    assert_eq!(file.graphics.render_scale, 0.75);
    assert_eq!(
        file.graphics.anti_alias,
        crate::client_options_data::AntiAliasMode::None
    );
    save_options_file_to_path(&path, &file).unwrap();
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(!saved.contains("depthOfField"), "{saved}");
    assert!(!saved.contains("depth_of_field"), "{saved}");
    let restored = load_options_file_from_path(&path);
    std::fs::remove_file(path).unwrap();
    assert!(restored.graphics.ssao_enabled);
    assert_eq!(restored.graphics.render_scale, 0.75);
}

#[test]
fn sensitivity_clamps_without_erasing_unrelated_sections() {
    let mut file = ClientOptionsFile::default();
    file.camera.mouse_sensitivity = 0.8;
    file.hud.auto_loot = true;
    let effective = file.clamped();
    assert_eq!(effective.camera.mouse_sensitivity, 0.01);
    assert!(effective.hud.auto_loot);
}

#[test]
fn invalid_graphics_and_invalid_sound_fail() {
    let invalid: ClientOptionsFile =
        ron::de::from_str("(graphics:(antiAlias:Msaa4x,ssaoEnabled:true,))").unwrap();
    assert!(invalid.validate().unwrap_err().contains("SSAO"));
    assert!(ron::de::from_str::<ClientOptionsFile>("(sound:(master_volume:\"loud\",))").is_err());
}

#[test]
fn soft_interact_settings_default_to_retail_and_persist() {
    use crate::soft_target_data::{InteractKeyIcons, SoftTargetArc};
    let file = ClientOptionsFile::default();
    assert!(!file.hud.soft_target_interact);
    let soft = file.hud.soft_target;
    assert_eq!(soft.interact_arc, SoftTargetArc::DirectlyInFront);
    assert_eq!(soft.interact_range, 10.0);
    assert_eq!(soft.interact_key_icons(), InteractKeyIcons::Default);
    // A file saved before these settings existed reads Retail's defaults.
    let old: ClientOptionsFile = ron::de::from_str("(hud:(show_minimap:true,show_action_bars:true,show_nameplates:true,show_health_bars:true,show_target_marker:true,show_fps_overlay:false))").unwrap();
    assert_eq!(old.hud.soft_target, soft);
    // The Kiosk gamepad preset values (Blizzard_Gamepad/Core.lua:20-33) round-trip.
    let mut file = file;
    file.hud.soft_target.interact_arc = SoftTargetArc::InFront;
    file.hud.soft_target.interact_range = 20.0;
    let saved = ron::ser::to_string(&file).unwrap();
    assert!(saved.contains("softTargetInteractArc:1"), "{saved}");
    let restored: ClientOptionsFile = ron::de::from_str(&saved).unwrap();
    assert_eq!(
        restored.hud.soft_target.interact_arc,
        SoftTargetArc::InFront
    );
    assert_eq!(restored.hud.soft_target.interact_range, 20.0);
    let bad = saved.replace("softTargetInteractArc:1", "softTargetInteractArc:3");
    assert!(ron::de::from_str::<ClientOptionsFile>(&bad).is_err());
    let mut negative = restored;
    negative.hud.soft_target.interact_range = -1.0;
    assert!(negative.validate().is_err());
}

#[test]
fn interact_key_icons_dropdown_sets_and_reads_the_icon_cvars() {
    use crate::soft_target_data::{InteractKeyIcons, SoftTargetOptions};
    let mut soft = SoftTargetOptions::default();
    soft.set_interact_key_icons(InteractKeyIcons::ShowAll);
    assert!(
        soft.icon_enemy && soft.icon_interact && soft.icon_game_object && soft.low_priority_icons
    );
    assert_eq!(soft.interact_key_icons(), InteractKeyIcons::ShowAll);
    soft.set_interact_key_icons(InteractKeyIcons::ShowNone);
    assert!(
        !soft.icon_enemy
            && !soft.icon_interact
            && !soft.icon_game_object
            && !soft.low_priority_icons
    );
    assert_eq!(soft.interact_key_icons(), InteractKeyIcons::ShowNone);
    soft.set_interact_key_icons(InteractKeyIcons::Default);
    assert_eq!(soft, SoftTargetOptions::default());
    // Any other mix reads as the default choice (GetValue's else branch).
    soft.icon_game_object = true;
    assert_eq!(soft.interact_key_icons(), InteractKeyIcons::Default);
    assert_eq!(
        InteractKeyIcons::from_value(2),
        Some(InteractKeyIcons::ShowAll)
    );
    assert_eq!(InteractKeyIcons::from_value(4), None);
}

#[test]
fn healer_ground_rings_default_on_for_healers_and_clamp_the_raid_count() {
    use crate::client_options_data::{HealerGroundRingOptions, MAX_RAID_LOWEST};
    let options = HealerGroundRingOptions::default();
    assert!(options.enabled);
    assert!(!options.all_roles);
    assert!(options.colorblind_ramp);
    assert_eq!(options.raid_lowest, 0);

    let mut file = ClientOptionsFile::default();
    file.hud.healer_ground_rings.raid_lowest = 200;
    let effective = file.clamped();
    assert_eq!(
        effective.hud.healer_ground_rings.raid_lowest,
        MAX_RAID_LOWEST
    );
}

#[test]
fn anisotropic_filtering_defaults_to_retail_16x_and_snaps_to_the_ladder() {
    use crate::client_options_data::{DEFAULT_ANISOTROPIC_FILTERING, anisotropic_filtering_level};
    // Retail textureFilteringMode default 5 in the 1/1/2/4/8/16 ladder.
    let file = ClientOptionsFile::default();
    assert_eq!(file.graphics.anisotropic_filtering, 16);
    assert_eq!(DEFAULT_ANISOTROPIC_FILTERING, 16);
    // A file saved before the option existed reads the Retail default.
    let old: ClientOptionsFile = ron::de::from_str("(graphics:(renderScale:0.75,))").unwrap();
    assert_eq!(old.graphics.anisotropic_filtering, 16);
    assert_eq!(old.graphics.render_scale, 0.75);
    // Requests between rungs snap to the supported sampler counts.
    let snapped: Vec<u8> = [0, 1, 2, 3, 4, 5, 7, 8, 12, 16, 32]
        .into_iter()
        .map(anisotropic_filtering_level)
        .collect();
    assert_eq!(snapped, [1, 1, 2, 2, 4, 4, 4, 8, 8, 16, 16]);
    let mut file = ClientOptionsFile::default();
    file.graphics.anisotropic_filtering = 12;
    assert_eq!(file.clone().clamped().graphics.anisotropic_filtering, 8);
    // The stored value survives a save/load round trip.
    file.graphics.anisotropic_filtering = 4;
    let saved = ron::ser::to_string(&file).unwrap();
    let restored: ClientOptionsFile = ron::de::from_str(&saved).unwrap();
    assert_eq!(restored.graphics.anisotropic_filtering, 4);
}

#[test]
fn graphics_quality_defaults_to_high_and_round_trips() {
    use crate::graphics_quality_data::GraphicsQuality;
    // A file saved before presets existed keeps the client's pre-preset settings.
    let old: ClientOptionsFile = ron::de::from_str("(graphics:(renderScale:0.75,))").unwrap();
    assert_eq!(old.graphics.graphics_quality, GraphicsQuality::High);
    let mut file = ClientOptionsFile::default();
    file.graphics.graphics_quality = GraphicsQuality::Low;
    let saved = ron::ser::to_string(&file).unwrap();
    assert!(saved.contains("graphicsQuality:Low"), "{saved}");
    let restored: ClientOptionsFile = ron::de::from_str(&saved).unwrap();
    assert_eq!(restored.graphics.graphics_quality, GraphicsQuality::Low);
}

/// The survival frost/warm screen edge is on unless the saved options turn it off.
#[test]
fn survival_screen_edge_defaults_on_and_round_trips_off() {
    let old: ClientOptionsFile = ron::de::from_str("(hud:(show_minimap:true,show_action_bars:true,show_nameplates:true,show_health_bars:true,show_target_marker:true,show_fps_overlay:false))").unwrap();
    assert!(old.hud.survival_screen_edge);
    let mut file = ClientOptionsFile::default();
    file.hud.survival_screen_edge = false;
    let saved = ron::ser::to_string(&file).unwrap();
    assert!(saved.contains("survivalScreenEdge:false"), "{saved}");
    let restored: ClientOptionsFile = ron::de::from_str(&saved).unwrap();
    assert!(!restored.hud.survival_screen_edge);
}
