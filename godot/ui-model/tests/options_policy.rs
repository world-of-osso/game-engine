use game_engine_core::client_options_data::{
    CameraOptionsFile, GraphicsOptionsFile, HudOptionsFile, SoundOptionsFile,
};
use game_engine_core::input_bindings_data::{
    BindingSection, InputAction, InputBindingsData, actions_for_section,
};
use game_engine_ui_model::game_menu_component::GameMenuView;
use game_engine_ui_model::options_menu_component::OptionsCategory;
use game_engine_ui_model::options_menu_data::*;

#[test]
fn settings_navigation_opens_existing_pages_and_clears_search() {
    use game_engine_ui_model::options_menu_data::apply_settings_navigation;
    let mut state = model();
    for (action, category, addons) in [
        ("menu_addons", OptionsCategory::SocialAddons, true),
        ("menu_macros", OptionsCategory::Macros, false),
        ("menu_support", OptionsCategory::Support, false),
        ("options_tab:addons", OptionsCategory::SocialAddons, true),
        ("options_tab:game", OptionsCategory::Graphics, false),
    ] {
        state.search = "music".into();
        assert!(apply_settings_navigation(&mut state, action));
        assert_eq!(state.category, category);
        assert_eq!(state.addons_tab, addons);
        assert!(state.search.is_empty());
    }
    assert!(apply_settings_navigation(
        &mut state,
        "options_search:mUsIc"
    ));
    assert_eq!(state.search, "mUsIc");
    assert!(apply_settings_navigation(
        &mut state,
        "options_search_clear"
    ));
    assert!(state.search.is_empty());
    assert!(!apply_settings_navigation(&mut state, "menu_shop"));
}

#[test]
fn settings_apply_commits_pending_values_and_hides_again_without_closing_options() {
    use game_engine_ui_model::GameMenuModel;
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let mut state = model();
    let initial = state.committed_sound.master_volume;
    apply_slider_value(SliderField::MasterVolume, 0.25, &mut state);
    assert_eq!(state.committed_sound.master_volume, initial);
    let mut menu = GameMenuModel::from_view(1920.0, 1080.0, build_view_model(&state));
    menu.sync();
    let apply = menu
        .registry
        .get_by_name("OptionsApplyButton")
        .expect("pending ApplyButton");
    assert!(!menu.registry.get(apply).unwrap().hidden);
    assert_eq!(
        menu.registry.click_frame(apply).as_deref(),
        Some("options_apply")
    );
    let snapshot = apply_snapshot(&mut state);
    assert_eq!(snapshot.sound.master_volume, 0.25);
    assert_eq!(state.committed_sound.master_volume, 0.25);
    assert_eq!(state.view, GameMenuView::Options);
    menu.shared.insert(build_view_model(&state));
    menu.sync();
    let apply = menu.registry.get_by_name("OptionsApplyButton").unwrap();
    assert!(menu.registry.get(apply).unwrap().hidden);
    assert!(menu.registry.get_by_name("OptionsRoot").is_some());
}

fn model() -> OptionsModel {
    let graphics = graphics_draft_from_file(&GraphicsOptionsFile::default());
    let sound = sound_draft_from_file(&SoundOptionsFile::default());
    let camera = camera_draft_from_file(&CameraOptionsFile::default());
    let hud = hud_draft_from_file(&HudOptionsFile::default());
    OptionsModel {
        logged_in: true,
        view: GameMenuView::Options,
        category: OptionsCategory::Graphics,
        search: String::new(),
        addons_tab: false,
        modal_position: [42.0, 24.0],
        draft_graphics: graphics.clone(),
        committed_graphics: graphics,
        draft_sound: sound.clone(),
        committed_sound: sound,
        draft_camera: camera.clone(),
        committed_camera: camera,
        draft_hud: hud.clone(),
        committed_hud: hud,
        draft_bindings: InputBindingsData::default(),
        committed_bindings: InputBindingsData::default(),
        binding_section: BindingSection::Movement,
        binding_capture: BindingCapture::None,
        layout: Default::default(),
    }
}

#[test]
fn retail_interface_bindings_project_in_source_order_with_defaults() {
    let mut state = model();
    state.category = OptionsCategory::Keybindings;
    state.binding_section = BindingSection::Interface;

    let view = build_view_model(&state);
    let rows = &view.options.bindings.rows;
    assert_eq!(
        rows.iter()
            .map(|row| row.action)
            .collect::<Vec<_>>()
            .as_slice(),
        actions_for_section(BindingSection::Interface)
    );
    let row = rows
        .iter()
        .find(|row| row.action == InputAction::ToggleGroupFinder)
        .expect("Retail TOGGLEGROUPFINDER is in the Interface catalog");
    assert_eq!(row.action.label(), "Toggle Group Finder");
    assert_eq!(row.label, "Toggle Group Finder");
    assert_eq!(row.binding_text.as_deref(), Some("I"));

    for (action, label, binding) in [
        (
            InputAction::ToggleCharacterReputation,
            "Reputation",
            Some("U"),
        ),
        (InputAction::ToggleCurrency, "Currency", None),
        (
            InputAction::ToggleCooldownViewerSettings,
            "Cooldown Viewer Settings",
            None,
        ),
        (InputAction::ToggleStatistics, "Statistics", Some("Shift-Y")),
        (
            InputAction::ToggleHousingDashboard,
            "Housing Dashboard",
            None,
        ),
        (InputAction::ToggleWorldMapSize, "World Map Size", None),
        (InputAction::ToggleMinimap, "Minimap", None),
        (
            InputAction::ToggleWorldStateScores,
            "World State Scores",
            Some("Shift-Spacebar"),
        ),
        (InputAction::ToggleGuildTab, "Guild", Some("J")),
        (
            InputAction::ToggleDungeonsAndRaids,
            "Dungeons and Raids",
            Some("Ctrl-I"),
        ),
        (InputAction::ToggleCharacterPvp, "PvP", None),
        (InputAction::ToggleMountJournal, "Mount Journal", None),
        (InputAction::TogglePetJournal, "Pet Journal", None),
        (InputAction::ToggleToyBox, "Toy Box", None),
    ] {
        let row = rows
            .iter()
            .find(|row| row.action == action)
            .unwrap_or_else(|| panic!("{action:?} must be in the Interface rows"));
        assert_eq!(row.label, label, "{action:?}");
        assert_eq!(row.binding_text.as_deref(), binding, "{action:?}");
    }
}

#[test]
fn timeline_options_select_retail_view_types_and_commit_warning_controls() {
    let mut model = model();
    assert!(apply_toggle("encounter_view:1", &mut model));
    assert!(!build_view_model(&model).options.hud.encounter_bars);
    assert!(apply_toggle("encounter_view:2", &mut model));
    assert!(apply_toggle("encounter_view:2", &mut model));
    assert!(
        build_view_model(&model).options.hud.encounter_bars,
        "selecting Bars twice never toggles back"
    );
    for key in [
        "encounter_timeline",
        "encounter_warnings",
        "encounter_sounds",
    ] {
        assert!(apply_toggle(key, &mut model));
    }
    let snapshot = apply_snapshot(&mut model);
    let mut output = HudOptionsFile::default();
    apply_hud_file_snapshot(&mut output, &snapshot.hud);
    assert!(output.encounter_bars);
    assert!(!output.encounter_timeline);
    assert!(!output.encounter_warnings);
    assert!(!output.encounter_sounds);
}

#[test]
fn graphics_actions_project_and_commit_clamped_file() {
    let mut m = model();
    apply_slider_value(
        parse_slider_action("options_slider:frame_rate_limit").unwrap(),
        165.3,
        &mut m,
    );
    apply_step("frame_rate_limit", 1, &mut m);
    assert!(apply_toggle("bloom_enabled", &mut m));
    let view = build_view_model(&m);
    assert_eq!(view.options.graphics.frame_rate_limit, 175.0);
    assert!(view.options.graphics.bloom_enabled);
    assert!(!m.committed_graphics.bloom_enabled);
    let snapshot = apply_snapshot(&mut m);
    let mut output = GraphicsOptionsFile::default();
    apply_graphics_file_snapshot(&mut output, &snapshot.graphics);
    assert_eq!(output.frame_rate_limit, 175);
    assert!(output.bloom_enabled);
    assert_eq!(snapshot.modal_position, [42.0, 24.0]);
}

#[test]
fn ssao_selection_projects_commits_and_resets_without_changing_aa() {
    let mut m = model();
    assert!(!build_view_model(&m).options.graphics.ssao_enabled);
    assert!(apply_toggle("ssao_enabled", &mut m));
    assert!(build_view_model(&m).options.graphics.ssao_enabled);
    assert!(!m.committed_graphics.ssao_enabled);
    let snapshot = apply_snapshot(&mut m);
    let mut output = GraphicsOptionsFile {
        anti_alias: game_engine_core::client_options_data::AntiAliasMode::None,
        ..Default::default()
    };
    apply_graphics_file_snapshot(&mut output, &snapshot.graphics);
    assert!(output.ssao_enabled);
    assert_eq!(
        output.anti_alias,
        game_engine_core::client_options_data::AntiAliasMode::None
    );
    assert!(output.validate().is_ok());
    reset_category_defaults(&mut m);
    let reset = apply_snapshot(&mut m);
    apply_graphics_file_snapshot(&mut output, &reset.graphics);
    assert!(!output.ssao_enabled);
}

#[test]
fn water_scene_reflections_only_change_after_graphics_apply() {
    let mut model = model();
    let mut output = GraphicsOptionsFile::default();
    assert!(apply_toggle("water_scene_reflections", &mut model));
    assert!(
        !build_view_model(&model)
            .options
            .graphics
            .water_scene_reflections
    );
    assert!(model.committed_graphics.water_scene_reflections);

    let snapshot = apply_snapshot(&mut model);
    apply_graphics_file_snapshot(&mut output, &snapshot.graphics);
    assert!(!output.water_scene_reflections);
    assert!(!output.ssao_enabled);

    reset_category_defaults(&mut model);
    let snapshot = apply_snapshot(&mut model);
    apply_graphics_file_snapshot(&mut output, &snapshot.graphics);
    assert!(output.water_scene_reflections);
}

#[test]
fn ground_effect_draping_defaults_on_and_changes_on_apply() {
    let mut model = model();
    let mut output = GraphicsOptionsFile::default();
    assert!(output.ground_effect_draping_enabled);
    assert!(apply_toggle("ground_effect_draping_enabled", &mut model));
    assert!(model.committed_graphics.ground_effect_draping_enabled);
    assert!(
        !build_view_model(&model)
            .options
            .graphics
            .ground_effect_draping_enabled
    );
    let snapshot = apply_snapshot(&mut model);
    apply_graphics_file_snapshot(&mut output, &snapshot.graphics);
    assert!(!output.ground_effect_draping_enabled);
    let mut reopened = model;
    reopened.draft_graphics = graphics_draft_from_file(&output);
    assert!(!reopened.draft_graphics.ground_effect_draping_enabled);
    reset_category_defaults(&mut reopened);
    let snapshot = apply_snapshot(&mut reopened);
    apply_graphics_file_snapshot(&mut output, &snapshot.graphics);
    assert!(output.ground_effect_draping_enabled);
}

#[test]
fn camera_and_nameplate_actions_preserve_existing_bounds_and_resets() {
    let mut m = model();
    m.category = OptionsCategory::Camera;
    apply_slider_value(SliderField::MinDistance, 45.0, &mut m);
    assert_eq!(m.draft_camera.max_distance, 46.0);
    reset_category_defaults(&mut m);
    assert_eq!(
        m.draft_camera.min_distance,
        CameraOptionsFile::default().min_distance
    );
    m.category = OptionsCategory::Nameplates;
    let slider = parse_slider_action("options_slider:nameplate_health_width").unwrap();
    apply_slider_value(slider, 150.3, &mut m);
    assert!(apply_toggle("nameplate_show_border", &mut m));
    let view = build_view_model(&m);
    assert_eq!(view.options.hud.nameplate_style.health_width, 150.0);
    let snapshot = apply_snapshot(&mut m);
    let mut hud = HudOptionsFile::default();
    apply_hud_file_snapshot(&mut hud, &snapshot.hud);
    assert_eq!(hud.nameplate_style.health_width, 150.0);
    reset_category_defaults(&mut m);
    assert_eq!(
        m.draft_hud.nameplate_style,
        HudOptionsFile::default().nameplate_style
    );
}

#[test]
fn sound_and_bindings_actions_project_reset_and_commit() {
    let mut m = model();
    m.category = OptionsCategory::Sound;
    assert!(apply_toggle("muted", &mut m));
    apply_step("master_volume", -2, &mut m);
    assert!(build_view_model(&m).options.sound.muted);
    reset_category_defaults(&mut m);
    assert!(!m.draft_sound.muted);
    assert_eq!(
        m.draft_sound.master_volume,
        SoundOptionsFile::default().master_volume
    );
    m.category = OptionsCategory::Keybindings;
    m.binding_section = BindingSection::Movement;
    m.binding_capture = BindingCapture::Listening(InputAction::MoveForward);
    let binding = build_view_model(&m).options.bindings;
    assert_eq!(binding.capture_action, Some(InputAction::MoveForward));
    m.draft_bindings.clear(InputAction::MoveForward);
    assert!(
        build_view_model(&m)
            .options
            .bindings
            .rows
            .iter()
            .any(|row| row.action == InputAction::MoveForward && row.binding_text.is_none())
    );
    reset_category_defaults(&mut m);
    assert_eq!(
        m.draft_bindings.binding(InputAction::MoveForward),
        InputBindingsData::default().binding(InputAction::MoveForward)
    );
    let snapshot = apply_snapshot(&mut m);
    assert_eq!(
        snapshot.bindings.binding(InputAction::MoveForward),
        m.committed_bindings.binding(InputAction::MoveForward)
    );
}

#[test]
fn nameplate_thickness_toggles_are_independent_and_commit_on_apply() {
    use game_engine_core::nameplate_style_data::NameplateBarThickness::{Thick, Thin};
    use game_engine_core::nameplate_style_data::NameplateStyle;
    let presets = |style: &NameplateStyle| (style.health_preset(), style.cast_preset());
    let mut m = model();
    m.category = OptionsCategory::Nameplates;
    assert_eq!(presets(&m.draft_hud.nameplate_style), (Thick, Thick));
    assert!(apply_toggle("nameplate_health_thickness", &mut m));
    assert_eq!(presets(&m.draft_hud.nameplate_style), (Thin, Thick));
    assert_eq!(m.draft_hud.nameplate_style.health_height, 10.0);
    assert_eq!(presets(&m.committed_hud.nameplate_style), (Thick, Thick));
    assert!(apply_toggle("nameplate_spellbar_thickness", &mut m));
    assert_eq!(
        presets(&build_view_model(&m).options.hud.nameplate_style),
        (Thin, Thin)
    );
    let snapshot = apply_snapshot(&mut m);
    let mut hud = HudOptionsFile::default();
    apply_hud_file_snapshot(&mut hud, &snapshot.hud);
    assert_eq!(presets(&hud.nameplate_style), (Thin, Thin));
    assert_eq!(hud.nameplate_style.cast_height, 6.0);
    reset_category_defaults(&mut m);
    assert_eq!(presets(&m.draft_hud.nameplate_style), (Thick, Thick));
}

#[test]
fn frame_pacing_toggles_flip_their_fields_and_commit_to_the_file() {
    let mut m = model();
    assert!(m.draft_graphics.vsync_enabled);
    assert!(m.draft_graphics.frame_rate_limit_enabled);
    assert!(apply_toggle("vsync_enabled", &mut m));
    assert!(apply_toggle("frame_rate_limit_enabled", &mut m));
    let view = build_view_model(&m);
    assert!(!view.options.graphics.vsync_enabled);
    assert!(!view.options.graphics.frame_rate_limit_enabled);
    assert!(m.committed_graphics.vsync_enabled);
    let snapshot = apply_snapshot(&mut m);
    let mut output = GraphicsOptionsFile::default();
    apply_graphics_file_snapshot(&mut output, &snapshot.graphics);
    assert!(!output.vsync_enabled);
    assert!(!output.frame_rate_limit_enabled);
    assert!(!apply_toggle("bogus_toggle", &mut m));
}

#[test]
fn every_slider_action_round_trips_its_key_and_has_a_valid_range() {
    let keys = [
        "mouse_sensitivity",
        "fov_degrees",
        "particle_density",
        "frame_rate_limit",
        "render_scale",
        "ui_scale",
        "nameplate_distance",
        "chat_font_size",
        "bloom_intensity",
        "master_volume",
        "music_volume",
        "ambient_volume",
        "effects_volume",
        "look_sensitivity",
        "zoom_speed",
        "follow_speed",
        "min_distance",
        "max_distance",
        "nameplate_health_width",
        "nameplate_neutral_g",
    ];
    for key in keys {
        let field = parse_slider_action(&format!("options_slider:{key}"))
            .unwrap_or_else(|| panic!("{key} does not parse"));
        assert_eq!(slider_key(field), key);
        let (min, max) = slider_bounds(field);
        assert!(min < max, "{key} has invalid bounds: {min} >= {max}");
    }
    assert_eq!(parse_slider_action("options_slider:bogus"), None);
    assert_eq!(parse_slider_action("master_volume"), None);
}

#[test]
fn minimal_slider_drag_and_step_reach_existing_values_and_clamp_at_both_ends() {
    for (key, start, expected) in [
        ("render_scale", 0.66, 0.67),
        ("bloom_intensity", 0.07, 0.08),
        ("frame_rate_limit", 143.0, 144.0),
    ] {
        let (field, direction) =
            parse_slider_step_action(&format!("options_slider_step:{key}:1")).unwrap();
        let stepped = snap_slider_value(
            field,
            start + f32::from(direction) * slider_increment(field),
        );
        assert!((stepped - expected).abs() < 0.0001, "{key}");
        assert!(
            (snap_slider_value(field, expected) - stepped).abs() < 0.0001,
            "{key}"
        );
        let (min, max) = slider_bounds(field);
        assert_eq!(snap_slider_value(field, min - 1.0), min, "{key}");
        assert_eq!(snap_slider_value(field, max + 1.0), max, "{key}");
    }
}

#[test]
fn category_actions_resolve_every_category_and_reject_unknown() {
    for category in OptionsCategory::ALL {
        let action = format!("options_category:{}", category.key());
        assert_eq!(parse_category_action(&action), Some(category), "{action}");
    }
    assert_eq!(parse_category_action("options_category:bogus"), None);
    assert_eq!(parse_category_action("graphics"), None);
}

#[test]
fn controls_checkbox_commits_interact_on_left_click() {
    use game_engine_ui_model::GameMenuModel;
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let mut state = model();
    state.category = OptionsCategory::Controls;
    let mut menu = GameMenuModel::from_view(1920.0, 1080.0, build_view_model(&state));
    menu.sync();
    let checkbox = menu
        .registry
        .get_by_name("ToggleSwitchinteract_on_left_click")
        .unwrap();
    let checked = menu
        .registry
        .get_by_name("ToggleSwitchinteract_on_left_clickChecked")
        .unwrap();
    assert!(!menu.registry.get(checked).unwrap().hidden);
    let action = menu.registry.click_frame(checkbox).unwrap();
    let action = parse_toggle_action(&action).unwrap();
    assert!(apply_toggle(action, &mut state));
    assert!(state.committed_hud.interact_on_left_click);
    menu.shared.insert(build_view_model(&state));
    menu.sync();
    let checked = menu
        .registry
        .get_by_name("ToggleSwitchinteract_on_left_clickChecked")
        .unwrap();
    assert!(menu.registry.get(checked).unwrap().hidden);
    let mut hud = HudOptionsFile::default();
    apply_hud_file_snapshot(&mut hud, &apply_snapshot(&mut state).hud);
    assert!(!hud.interact_on_left_click);

    state.category = OptionsCategory::Hud;
    reset_category_defaults(&mut state);
    assert!(!build_view_model(&state).options.hud.interact_on_left_click);
    state.category = OptionsCategory::Controls;
    reset_category_defaults(&mut state);
    assert!(build_view_model(&state).options.hud.interact_on_left_click);
}

#[test]
fn interact_key_icons_choice_projects_and_commits_the_icon_cvars() {
    use game_engine_core::soft_target_data::InteractKeyIcons;
    let mut m = model();
    m.category = OptionsCategory::Accessibility;
    assert_eq!(
        build_view_model(&m).options.hud.interact_key_icons,
        InteractKeyIcons::Default
    );
    let action = parse_toggle_action("options_toggle:interact_key_icons:2").unwrap();
    assert!(apply_toggle(action, &mut m));
    assert_eq!(
        build_view_model(&m).options.hud.interact_key_icons,
        InteractKeyIcons::ShowAll
    );
    assert!(!apply_toggle("interact_key_icons:9", &mut m));
    let snapshot = apply_snapshot(&mut m);
    let mut output = HudOptionsFile::default();
    apply_hud_file_snapshot(&mut output, &snapshot.hud);
    assert!(output.soft_target.icon_game_object && output.soft_target.low_priority_icons);
    assert_eq!(
        output.soft_target.interact_key_icons(),
        InteractKeyIcons::ShowAll
    );
}

/// Combat "Personal Resource Display" is `nameplateShowSelf`, off by default (cvars.yaml
/// `nameplateShowSelf: '0'`); toggling it persists through Apply.
#[test]
fn personal_resource_display_toggle_persists() {
    let mut m = model();
    m.category = OptionsCategory::Hud;
    assert!(!build_view_model(&m).options.hud.personal_resource_display);
    assert!(apply_toggle("personal_resource_display", &mut m));
    assert!(build_view_model(&m).options.hud.personal_resource_display);
    let snapshot = apply_snapshot(&mut m);
    let mut hud = HudOptionsFile::default();
    apply_hud_file_snapshot(&mut hud, &snapshot.hud);
    assert!(hud.personal_resource_display);
}

#[test]
fn status_text_choice_projects_and_commits_status_text_display() {
    use game_engine_core::status_text_data::StatusTextDisplay;
    let mut m = model();
    m.category = OptionsCategory::Interface;
    assert_eq!(
        build_view_model(&m).options.hud.status_text_display,
        StatusTextDisplay::None
    );
    let action = parse_toggle_action("options_toggle:status_text_display:2").unwrap();
    assert!(apply_toggle(action, &mut m));
    assert_eq!(
        build_view_model(&m).options.hud.status_text_display,
        StatusTextDisplay::Percent
    );
    assert!(!apply_toggle("status_text_display:5", &mut m));
    let snapshot = apply_snapshot(&mut m);
    let mut output = HudOptionsFile::default();
    apply_hud_file_snapshot(&mut output, &snapshot.hud);
    assert_eq!(output.status_text_display, StatusTextDisplay::Percent);
}

/// Options > Nameplates "Show Health Value" starts off, flips the draft's
/// `show_health_value`, and the committed value survives a save and a fresh load.
#[test]
fn nameplate_health_value_toggle_defaults_off_and_persists() {
    use game_engine_core::client_options_data::{
        ClientOptionsFile, load_options_file_from_path, save_options_file_to_path,
    };
    let mut m = model();
    m.category = OptionsCategory::Nameplates;
    assert!(!m.committed_hud.nameplate_style.show_health_value);
    assert!(apply_toggle("nameplate_show_health_value", &mut m));
    assert!(
        build_view_model(&m)
            .options
            .hud
            .nameplate_style
            .show_health_value
    );
    let snapshot = apply_snapshot(&mut m);
    let mut file = ClientOptionsFile::default();
    apply_hud_file_snapshot(&mut file.hud, &snapshot.hud);
    let path = std::env::temp_dir().join(format!("healthopt-options-{}.ron", std::process::id()));
    save_options_file_to_path(&path, &file).unwrap();
    let loaded = load_options_file_from_path(&path);
    std::fs::remove_file(&path).unwrap();
    assert!(loaded.hud.nameplate_style.show_health_value);
    let mut reloaded = model();
    reloaded.committed_hud = hud_draft_from_file(&loaded.hud);
    reloaded.draft_hud = reloaded.committed_hud.clone();
    assert!(apply_toggle("nameplate_show_health_value", &mut reloaded));
    assert!(!reloaded.draft_hud.nameplate_style.show_health_value);
}

#[test]
fn options_extra_action_bars_accept_retail_visibility_toggles() {
    let mut m = model();
    assert!(!m.draft_hud.extra_action_bars.action_bar_4);
    assert!(!m.draft_hud.extra_action_bars.action_bar_5);
    for key in [
        "action_bar_2",
        "action_bar_3",
        "action_bar_4",
        "action_bar_5",
    ] {
        assert!(
            apply_toggle(key, &mut m),
            "missing extra action bar setting: {key}"
        );
    }
    let snapshot = apply_snapshot(&mut m);
    let mut file = HudOptionsFile::default();
    apply_hud_file_snapshot(&mut file, &snapshot.hud);
    assert_eq!(file.extra_action_bars.action_bar_2, Some(true));
    assert_eq!(file.extra_action_bars.action_bar_3, Some(true));
    assert!(file.extra_action_bars.action_bar_4);
    assert!(file.extra_action_bars.action_bar_5);
    m.category = parse_category_action("options_category:actionbars").unwrap();
    assert_eq!(m.category.title(), "Action Bars");
    reset_category_defaults(&mut m);
    assert_eq!(m.draft_hud.extra_action_bars, Default::default());
}

#[test]
fn thickness_radio_choices_set_presets_without_toggling_the_current_choice() {
    use game_engine_ui_model::nameplate_style_data::NameplateBarThickness;
    let mut options = model();
    for (key, thickness) in [
        ("nameplate_health_thickness:1", NameplateBarThickness::Thick),
        ("nameplate_health_thickness:0", NameplateBarThickness::Thin),
    ] {
        assert!(apply_toggle(key, &mut options));
        assert_eq!(options.draft_hud.nameplate_style.health_preset(), thickness);
        assert!(apply_toggle(key, &mut options));
        assert_eq!(options.draft_hud.nameplate_style.health_preset(), thickness);
    }
    assert!(apply_toggle("nameplate_spellbar_thickness:1", &mut options));
    assert_eq!(
        options.draft_hud.nameplate_style.cast_preset(),
        NameplateBarThickness::Thick
    );
}

#[test]
fn healer_ground_ring_options_have_auto_defaults_and_apply_their_rows() {
    use game_engine_core::client_options_data::HealerGroundRingOptions;
    use game_engine_ui_model::options_menu_component::OptionsCategory;

    let mut state = model();
    state.category = OptionsCategory::Hud;
    let defaults = HealerGroundRingOptions::default();
    assert_eq!(state.draft_hud.healer_ground_rings, defaults);
    assert!(defaults.enabled && defaults.colorblind_ramp && !defaults.all_roles);
    assert_eq!(defaults.raid_lowest, 0);

    assert!(apply_toggle("healer_ground_rings_all", &mut state));
    assert!(state.draft_hud.healer_ground_rings.all_roles);
    assert!(apply_toggle("healer_ground_rings_colorblind", &mut state));
    assert!(!state.draft_hud.healer_ground_rings.colorblind_ramp);
    assert!(apply_toggle("healer_ground_rings", &mut state));
    assert!(!state.draft_hud.healer_ground_rings.enabled);

    let field = parse_slider_action("options_slider:healer_ground_rings_raid").unwrap();
    assert_eq!(field, SliderField::HealerRaidLowest);
    assert_eq!(slider_bounds(field), (0.0, 5.0));
    apply_slider_value(field, 3.4, &mut state);
    assert_eq!(state.draft_hud.healer_ground_rings.raid_lowest, 3);

    let mut file = HudOptionsFile::default();
    apply_hud_file_snapshot(&mut file, &state.draft_hud);
    assert!(file.healer_ground_rings.all_roles);
    assert_eq!(file.healer_ground_rings.raid_lowest, 3);
}
