use game_engine_ui_model::CharacterCreateModel;
use game_engine_ui_model::char_create_component::{
    BACK_BUTTON, BACKGROUND_TITLE, CREATE_BUTTON, CREATE_NAME_INPUT, CharCreateAction,
    CharCreateMode, CharCreateUiState, CustomizationCategoryUi, CustomizationChoiceUi,
    CustomizationOptionUi, NEXT_BUTTON, SurvivalBackground, SurvivalCreateUi, background_at,
    background_button_name, background_description, background_index,
};
use ui_toolkit::frame::{Dimension, WidgetData};
use ui_toolkit::layout_values::Val;
use ui_toolkit::widgets::texture::TextureSource;

fn frame<'a>(model: &'a CharacterCreateModel, name: &str) -> &'a ui_toolkit::frame::Frame {
    model
        .registry
        .get(model.registry.get_by_name(name).unwrap())
        .unwrap()
}

fn texture_source<'a>(model: &'a CharacterCreateModel, name: &str) -> &'a TextureSource {
    let Some(WidgetData::Texture(texture)) = &frame(model, name).widget_data else {
        panic!("{name} is not a texture");
    };
    &texture.source
}

fn action(model: &CharacterCreateModel, name: &str) -> Option<CharCreateAction> {
    frame(model, name)
        .onclick
        .as_deref()
        .and_then(CharCreateAction::parse)
}

fn customize() -> CharCreateUiState {
    CharCreateUiState {
        mode: CharCreateMode::Customize,
        selected_category: 23,
        categories: vec![CustomizationCategoryUi {
            id: 23,
            label: "Eyes".into(),
            icon_atlas: Some("charactercreate-icon-customize-head".into()),
            selected_icon_atlas: Some("charactercreate-icon-customize-head-selected".into()),
        }],
        options: vec![CustomizationOptionUi {
            id: 22,
            label: "Eye Color".into(),
            ui_type: 0,
            selected_choice_id: 70001,
            choices: vec![
                CustomizationChoiceUi {
                    id: 70001,
                    label: "Amber".into(),
                    swatch: None,
                    secondary_swatch: None,
                    enabled: true,
                },
                CustomizationChoiceUi {
                    id: 70005,
                    label: "Blue".into(),
                    swatch: None,
                    secondary_swatch: None,
                    enabled: true,
                },
            ],
            enabled: true,
            disabled_reason: None,
        }],
        open_dropdown: Some(22),
        name: "Aeloria".into(),
        random_name_available: true,
        ..Default::default()
    }
}

#[test]
fn authored_race_class_mode_retains_named_actions_and_navigation() {
    let mut model = CharacterCreateModel::new(1920.0, 1080.0);
    model.sync();
    assert_eq!(
        action(&model, "Race_1"),
        Some(CharCreateAction::SelectRace(1))
    );
    assert_eq!(
        action(&model, "Class_2"),
        Some(CharCreateAction::SelectClass(2))
    );
    // Human Shaman uses the disabled version of the shared class-style button.
    assert_eq!(action(&model, "Class_7"), None);
    assert_eq!(
        texture_source(&model, "Class_7_Ring"),
        &TextureSource::Atlas("charactercreate-ring-metaldark-disabled".into())
    );
    assert_eq!(frame(&model, "Class_7_Icon").alpha, 0.25);
    assert_eq!(action(&model, BACK_BUTTON.0), Some(CharCreateAction::Back));
    assert_eq!(
        action(&model, NEXT_BUTTON.0),
        Some(CharCreateAction::NextMode)
    );
    assert!(model.registry.get_by_name(CREATE_NAME_INPUT.0).is_none());
    let back = frame(&model, BACK_BUTTON.0);
    assert_eq!(
        (back.width, back.height),
        (Dimension::Fixed(250.0), Dimension::Fixed(66.0))
    );
    let root = frame(&model, "CharCreateRoot");
    assert_eq!(
        (root.width, root.height),
        (Dimension::Fixed(1920.0), Dimension::Fixed(1080.0))
    );
    // Race_1 (Human) heads the Alliance column on the left half of the screen.
    let Val::Px(race_left) = frame(&model, "Race_1").position.left else {
        panic!("Race_1 has no pixel left")
    };
    assert!((0.0..960.0).contains(&race_left), "Race_1 at {race_left}");
    model.registry.screen_width = 1280.0;
    model.registry.screen_height = 900.0;
    model.sync();
    let root = frame(&model, "CharCreateRoot");
    assert_eq!(
        (root.width, root.height),
        (Dimension::Fixed(1280.0), Dimension::Fixed(900.0))
    );
}

#[test]
fn authored_customize_mode_keeps_dropdown_choices_name_and_postsetup() {
    // Closed dropdown labels are measured with the client's FrizQuadrata.
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let mut model = CharacterCreateModel::new(1920.0, 1080.0);
    model.shared.insert(customize());
    model.sync();
    assert_eq!(
        action(&model, "Category_23"),
        Some(CharCreateAction::SelectCategory(23))
    );
    assert_eq!(
        action(&model, "OptionToggle_22"),
        Some(CharCreateAction::ToggleOption(22))
    );
    assert_eq!(
        action(&model, "OptionChoice_22_70005"),
        Some(CharCreateAction::SelectOptionChoice(22, 70005))
    );
    assert_eq!(
        action(&model, CREATE_BUTTON.0),
        Some(CharCreateAction::CreateConfirm)
    );
    assert_eq!(
        action(&model, "CharCreateRandomName"),
        Some(CharCreateAction::RandomizeName)
    );
    assert_eq!(
        action(&model, "Camera_zoom_in"),
        Some(CharCreateAction::Camera(
            game_engine_ui_model::char_create_component::CameraControl::ZoomIn
        ))
    );
    assert!(
        matches!(&frame(&model, CREATE_NAME_INPUT.0).widget_data, Some(WidgetData::EditBox(edit)) if edit.text == "Aeloria")
    );
    // The open dropdown lies on screen.
    let popup = frame(&model, "Dropdown_22");
    let (Val::Px(x), Val::Px(y), Dimension::Fixed(w), Dimension::Fixed(h)) = (
        popup.position.left,
        popup.position.top,
        popup.width,
        popup.height,
    ) else {
        panic!("Dropdown_22 is not placed in px")
    };
    assert!(
        x >= 0.0 && y >= 0.0 && x + w <= 1920.0 && y + h <= 1080.0 && w > 0.0 && h > 0.0,
        "Dropdown_22 at {x},{y} {w}x{h}"
    );
    let backdrop = frame(&model, "Dropdown_22_Background");
    assert!(
        matches!(&backdrop.widget_data, Some(WidgetData::Texture(texture)) if matches!(&texture.source, TextureSource::Atlas(n) if !n.is_empty()))
    );
    assert_eq!(
        backdrop.nine_slice.as_ref().unwrap().edge_sizes,
        Some([23.0, 18.0, 23.0, 28.0])
    );
    assert!(model.registry.get_by_name(NEXT_BUTTON.0).is_none());
}

/// At 1280x720 both race columns, with six Horde allied races (Dracthyr 70
/// included), end above the 66 px navigation buttons 28 px from the bottom.
#[test]
fn race_columns_end_above_the_navigation_buttons_at_720p() {
    let mut model = CharacterCreateModel::new(1280.0, 720.0);
    model.sync();
    let nav_top = 720.0 - 28.0 - 66.0;
    for race in game_engine_ui_model::char_create_data::RACES {
        let Val::Px(top) = frame(&model, &format!("Race_{}", race.id)).position.top else {
            panic!("Race_{} has no pixel top", race.id);
        };
        assert!(
            top + 79.0 <= nav_top,
            "{} ends at {}",
            race.name,
            top + 79.0
        );
    }
}

fn survival_model(background: Option<SurvivalBackground>) -> CharacterCreateModel {
    ui_toolkit::atlas::set_thread_skin(ui_toolkit::atlas::ActiveSkin::Forever);
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let mut model = CharacterCreateModel::new(1920.0, 1080.0);
    model.shared.insert(CharCreateUiState {
        survival: Some(SurvivalCreateUi { background }),
        ..Default::default()
    });
    model.sync();
    model
}

fn label_text(model: &CharacterCreateModel, name: &str) -> String {
    let Some(WidgetData::FontString(label)) = &frame(model, name).widget_data else {
        panic!("{name} is not a label")
    };
    label.text.clone()
}

#[test]
fn survival_creation_replaces_the_class_grid_with_retail_icon_buttons() {
    use SurvivalBackground::{Builder, Farmer, Hunter, Mechanic, Medic, Militia};

    let model = survival_model(None);
    assert!(model.registry.get_by_name("ClassGrid").is_none());
    assert_eq!(
        label_text(&model, "SurvivalBackgroundTitle"),
        BACKGROUND_TITLE
    );
    for (background, fdid) in [
        (Medic, 133673),
        (Mechanic, 134520),
        (Hunter, 135495),
        (Builder, 1060564),
        (Farmer, 134058),
        (Militia, 1373908),
    ] {
        let name = background_button_name(background);
        let icon = format!("{name}_Icon");
        assert_eq!(
            texture_source(&model, &icon),
            &TextureSource::FileDataId(fdid)
        );
        assert!(!frame(&model, &icon).hidden, "{icon}");
        assert_eq!(
            texture_source(&model, &format!("{name}_Ring")),
            &TextureSource::Atlas("charactercreate-ring-metaldark".into())
        );
        assert_eq!(
            label_text(&model, &format!("{name}_Label")),
            background.name()
        );
        assert_eq!(
            action(&model, &name),
            Some(CharCreateAction::SelectBackground(background_index(
                background
            )))
        );
        assert!(frame(&model, &format!("{name}_Selected")).hidden);
        let button = frame(&model, &name);
        let tooltip = button.tooltip.as_ref().unwrap();
        assert_eq!(tooltip.title.as_deref(), Some(background.name()));
        assert_eq!(
            tooltip.text.as_deref(),
            Some(background_description(background))
        );
        assert_eq!(tooltip.anchor, ui_toolkit::tooltip::TooltipAnchor::Right);
        assert_eq!(tooltip.offset, [0.0, 10.0]);
    }
    // No background yet: Customize is disabled and inert.
    let next = frame(&model, NEXT_BUTTON.0);
    assert!(matches!(
        &next.widget_data,
        Some(WidgetData::Button(button)) if button.state == ui_toolkit::widgets::button::ButtonState::Disabled
    ));
    assert_eq!(action(&model, NEXT_BUTTON.0), None);
}

#[test]
fn selected_and_unselected_background_hover_use_their_retail_ring() {
    let model = survival_model(Some(SurvivalBackground::Hunter));
    for (background, expected_atlas, expected_size) in [
        (
            SurvivalBackground::Medic,
            "charactercreate-ring-metaldark",
            [116.0, 117.0],
        ),
        (
            SurvivalBackground::Hunter,
            "charactercreate-ring-select",
            [99.0, 99.0],
        ),
    ] {
        let name = background_button_name(background);
        let Some(WidgetData::Button(button)) = &frame(&model, &name).widget_data else {
            panic!("{name} is not a button");
        };
        let hover = button.highlight_texture.as_ref().unwrap();
        assert_eq!(hover.source, TextureSource::Atlas(expected_atlas.into()));
        assert_eq!(hover.size, Some(expected_size));
        assert!(!button.use_default_skin);
    }
}

#[test]
fn background_actions_round_trip_and_reject_unknown_indices() {
    for background in SurvivalBackground::ALL {
        let index = background_index(background);
        let action = CharCreateAction::SelectBackground(index);
        assert_eq!(CharCreateAction::parse(&action.to_string()), Some(action));
        assert_eq!(background_at(index), Some(background));
    }
    assert_eq!(CharCreateAction::parse("select_background:6"), None);
}

/// Race buttons the model drew, by ChrRaces ID.
fn race_buttons(model: &CharacterCreateModel) -> Vec<u8> {
    let mut races: Vec<u8> = game_engine_ui_model::char_create_data::RACES
        .iter()
        .map(|race| race.id)
        .filter(|id| model.registry.get_by_name(&format!("Race_{id}")).is_some())
        .collect();
    races.sort_unstable();
    races
}

/// User decision 2026-11-15: the survival picker offers exactly Human, Blood Elf, Void Elf,
/// Kul Tiran and both Haranir, with no greyed extras (Retail draws a button only per
/// `GetAvailableRaces` entry); standard creation keeps every race.
#[test]
fn the_survival_race_picker_offers_exactly_the_survivor_races() {
    let survival = survival_model(None);
    assert_eq!(race_buttons(&survival), [1, 10, 29, 32, 86, 91]);
    let mut standard = CharacterCreateModel::new(1920.0, 1080.0);
    standard.sync();
    assert_eq!(
        race_buttons(&standard).len(),
        game_engine_ui_model::char_create_data::RACES.len()
    );
}

/// Survival race names (user decision 2026-11-15): the survival race picker names Blood
/// Elves "Sunborn" and Void Elves "Shadowborn"; standard creation keeps the ChrRaces names.
#[test]
fn survival_race_picker_names_blood_and_void_elves_sunborn_and_shadowborn() {
    let survival = survival_model(None);
    assert_eq!(label_text(&survival, "Race_10_Label"), "Sunborn");
    assert_eq!(label_text(&survival, "Race_29_Label"), "Shadowborn");
    assert_eq!(label_text(&survival, "Race_1_Label"), "Human");

    let mut standard = CharacterCreateModel::new(1920.0, 1080.0);
    standard.shared.insert(CharCreateUiState::default());
    standard.sync();
    assert_eq!(label_text(&standard, "Race_10_Label"), "Blood Elf");
    assert_eq!(label_text(&standard, "Race_29_Label"), "Void Elf");
}

/// Retail's RaceName frame (Blizzard_CharacterCreate.xml:90-104) is a child Frame of the
/// race button, so the selected race's name draws above the next race's icon below it.
#[test]
fn the_selected_race_name_draws_above_the_next_race_icon() {
    for (state, label, next_icon) in [
        (CharCreateUiState::default(), "Race_1_Label", "Race_3_Icon"),
        (
            CharCreateUiState {
                selected_race: 10,
                ..Default::default()
            },
            "Race_10_Label",
            "Race_9_Icon",
        ),
    ] {
        let mut model = CharacterCreateModel::new(1920.0, 1080.0);
        model.shared.insert(state);
        model.sync();
        let label = frame(&model, label);
        let icon = frame(&model, next_icon);
        assert!(
            !label.hidden,
            "{label_name} hidden",
            label_name = label.name.as_deref().unwrap_or_default()
        );
        assert_eq!(label.strata, icon.strata);
        assert!(
            label.frame_level > icon.frame_level,
            "{} level {} under {} level {}",
            label.name.as_deref().unwrap_or_default(),
            label.frame_level,
            next_icon,
            icon.frame_level
        );
    }
}
