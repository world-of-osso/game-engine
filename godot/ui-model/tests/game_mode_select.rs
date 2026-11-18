//! Character-select game modes against Blizzard_GameModeSelect and CharacterSelectNavBar.
use game_engine_ui_model::CharacterSelectModel;
use game_engine_ui_model::char_select_component::CharSelectAction;
use game_engine_ui_model::char_select_top_nav_component::mode_tab_center_offset;
use game_engine_ui_model::game_mode_select::{
    GAME_MODE_STANDARD, GAME_MODE_SURVIVAL, GameModeEntry, GameModeLogo, GameModeSelectState,
    pulse_alpha,
};
use game_engine_ui_model::game_mode_select_component::{
    DRAWER_TOP, EXPANSION_LOGO, GAME_MODE_DRAWER, GAME_MODE_DRAWER_BACKGROUND, GAME_MODE_ERROR,
    NO_GAME_MODES_TEXT, button_name, logo_rect,
};
use ui_toolkit::frame::{Dimension, Frame, WidgetData};
use ui_toolkit::layout_values::Val;
use ui_toolkit::widgets::texture::{BlendMode, TextureSource};

const SURVIVAL_LOGO: &str = "ui/game_modes/survival_logo.png";

fn model() -> CharacterSelectModel {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    CharacterSelectModel::new(1920.0, 1080.0)
}

fn survival(enabled: bool) -> GameModeEntry {
    GameModeEntry {
        id: GAME_MODE_SURVIVAL,
        name: "Survival".into(),
        logo: GameModeLogo::from_record(None, Some(SURVIVAL_LOGO.into())),
        promo: Some("NEW".into()),
        enabled,
    }
}

/// The frozen protocol's two hosted modes: standard first, survival with the NEW promo.
fn hosted(survival_enabled: bool) -> GameModeSelectState {
    let mut state = GameModeSelectState::default();
    state.set_available(
        vec![GameModeEntry::standard(), survival(survival_enabled)],
        GAME_MODE_STANDARD,
    );
    state
}

fn frame<'a>(model: &'a CharacterSelectModel, name: &str) -> &'a Frame {
    let id = model
        .registry
        .get_by_name(name)
        .unwrap_or_else(|| panic!("{name} missing"));
    model.registry.get(id).unwrap()
}

fn px(value: Val) -> f32 {
    let Val::Px(value) = value else {
        panic!("{value:?} is not pixels")
    };
    value
}

fn fixed(value: Dimension) -> f32 {
    let Dimension::Fixed(value) = value else {
        panic!("{value:?} is not fixed")
    };
    value
}

fn texture(model: &CharacterSelectModel, name: &str) -> (TextureSource, BlendMode, bool) {
    let Some(WidgetData::Texture(texture)) = &frame(model, name).widget_data else {
        panic!("{name} is not a texture")
    };
    (
        texture.source.clone(),
        texture.blend_mode,
        texture.desaturated,
    )
}

fn label(model: &CharacterSelectModel, name: &str) -> String {
    let Some(WidgetData::FontString(label)) = &frame(model, name).widget_data else {
        panic!("{name} is not a label")
    };
    label.text.clone()
}

fn set_hovered(model: &mut CharacterSelectModel, name: &str, hovered: bool) {
    let id = model.registry.get_by_name(name).unwrap();
    let Some(WidgetData::Button(button)) = &mut model.registry.get_mut(id).unwrap().widget_data
    else {
        panic!("{name} is not a button")
    };
    button.hovered = hovered;
}

fn shown(model: &CharacterSelectModel, name: &str) -> bool {
    !frame(model, name).hidden
}

fn sync_state(model: &mut CharacterSelectModel, state: &GameModeSelectState) {
    model.shared.insert(state.clone());
    model.sync();
}

#[test]
fn actions_round_trip_through_their_strings() {
    for action in [
        CharSelectAction::GameModeToggle,
        CharSelectAction::SelectGameMode(GAME_MODE_SURVIVAL),
    ] {
        assert_eq!(CharSelectAction::parse(&action.to_string()), Some(action));
    }
    assert_eq!(
        CharSelectAction::SelectGameMode(GAME_MODE_SURVIVAL).to_string(),
        "select_game_mode:100001"
    );
}

#[test]
fn record_logo_fields_pick_file_data_id_then_asset_then_expansion() {
    assert_eq!(
        GameModeLogo::from_record(Some(5_661_115), Some(SURVIVAL_LOGO.into())),
        GameModeLogo::FileDataId(5_661_115)
    );
    assert_eq!(
        GameModeLogo::from_record(None, Some(SURVIVAL_LOGO.into())),
        GameModeLogo::Asset(SURVIVAL_LOGO.into())
    );
    assert_eq!(
        GameModeLogo::from_record(None, None),
        GameModeLogo::Expansion
    );
}

#[test]
fn one_mode_shows_no_game_modes_text_instead_of_buttons() {
    let mut model = model();
    let mut state = GameModeSelectState::default();
    assert!(!state.shows_buttons());
    state.toggle_drawer();
    sync_state(&mut model, &state);
    assert!(shown(&model, GAME_MODE_DRAWER.0));
    // TryShowGameModeButtons: 250-wide text plus ResizeLayout widthPadding 20.
    assert_eq!(fixed(frame(&model, GAME_MODE_DRAWER.0).width), 270.0);
    assert_eq!(
        label(&model, NO_GAME_MODES_TEXT.0),
        "New Game Modes Coming Soon!"
    );
    assert!(
        model
            .registry
            .get_by_name(&button_name(GAME_MODE_STANDARD))
            .is_none()
    );
}

#[test]
fn nav_button_toggles_the_drawer_and_drops_its_arrow_while_open() {
    let mut model = model();
    let mut state = hosted(true);
    state.tutorial_shown = true;
    state.drawer_open = false;
    sync_state(&mut model, &state);
    let tab = frame(&model, "CharSelectModeTab");
    assert_eq!(
        tab.onclick.as_deref().and_then(CharSelectAction::parse),
        Some(CharSelectAction::GameModeToggle)
    );
    assert!(!shown(&model, GAME_MODE_DRAWER.0));
    assert!(shown(&model, "CharSelectModeTabArrow"));
    assert!(!shown(&model, "CharSelectModeTabArrowHover"));
    assert!(!shown(&model, "CharSelectModeTabBox"));

    set_hovered(&mut model, "CharSelectModeTab", true);
    model.sync();
    assert!(!shown(&model, "CharSelectModeTabArrow"));
    assert!(shown(&model, "CharSelectModeTabArrowHover"));
    set_hovered(&mut model, "CharSelectModeTab", false);

    state.toggle_drawer();
    sync_state(&mut model, &state);
    assert!(shown(&model, GAME_MODE_DRAWER.0));
    for arrow in ["Arrow", "ArrowHover", "ArrowDisabled"] {
        assert!(
            !shown(&model, &format!("CharSelectModeTab{arrow}")),
            "{arrow}"
        );
    }
    // ToggleGameModeDrawer SetLockHighlight(true): boxed while open.
    assert!(shown(&model, "CharSelectModeTabBox"));
}

#[test]
fn drawer_centres_under_the_mode_button_with_retail_geometry() {
    let mut model = model();
    let mut state = hosted(true);
    state.drawer_open = true;
    sync_state(&mut model, &state);
    let tabs = [
        "CharSelectModeTab",
        "CharSelectShopTab",
        "CharSelectMenuTab",
        "CharSelectRealmsTab",
        "CharSelectCampsitesTab",
    ]
    .map(|tab| fixed(frame(&model, tab).width));
    let expected_centre = (tabs[0] - tabs.iter().sum::<f32>()) / 2.0;
    assert_eq!(mode_tab_center_offset(), expected_centre);
    let drawer = frame(&model, GAME_MODE_DRAWER.0);
    assert_eq!(drawer.position.left, Val::Percent(50.0));
    assert_eq!(px(drawer.margin.left), expected_centre);
    assert_eq!(px(drawer.position.top), DRAWER_TOP);
    // Two 244x122 buttons overlapping by GameModeSelectButtonSpacing -24.
    assert_eq!(fixed(drawer.width), 464.0);
    assert_eq!(fixed(drawer.height), 122.0);
    for (id, left) in [(GAME_MODE_STANDARD, 0.0), (GAME_MODE_SURVIVAL, 220.0)] {
        let button = frame(&model, &button_name(id));
        assert_eq!((fixed(button.width), fixed(button.height)), (244.0, 122.0));
        assert_eq!(px(button.position.left), left);
        assert_eq!(
            button.onclick.as_deref().and_then(CharSelectAction::parse),
            Some(CharSelectAction::SelectGameMode(id))
        );
    }
    let background = frame(&model, GAME_MODE_DRAWER_BACKGROUND.0);
    assert_eq!(
        (px(background.position.left), px(background.position.right)),
        (10.0, 10.0)
    );
    let slice = background.nine_slice.as_ref().unwrap();
    assert_eq!(
        slice.texture,
        Some(TextureSource::Atlas("glues-gamemode-bg".into()))
    );
    assert_eq!(slice.edge_sizes, Some([11.0, 9.0, 11.0, 13.0]));
}

#[test]
fn selected_button_is_lit_scaled_and_marked() {
    let mut model = model();
    let mut state = hosted(true);
    state.drawer_open = true;
    sync_state(&mut model, &state);
    let standard = button_name(GAME_MODE_STANDARD);
    let survival = button_name(GAME_MODE_SURVIVAL);
    assert_eq!(frame(&model, &standard).alpha, 1.0);
    assert_eq!(frame(&model, &survival).alpha, 0.5);
    for part in ["Arrow", "GlowTop", "GlowBottom"] {
        assert!(shown(&model, &format!("{standard}{part}")), "{part}");
        assert!(!shown(&model, &format!("{survival}{part}")), "{part}");
    }
    // SelectionArrow CENTER 6 above TOP; glows TOP and BOTTOM at atlas size.
    let arrow = frame(&model, &format!("{standard}Arrow"));
    assert_eq!((fixed(arrow.width), px(arrow.position.top)), (50.0, -31.0));
    let glow = frame(&model, &format!("{standard}GlowBottom"));
    assert_eq!(
        (fixed(glow.width), fixed(glow.height), px(glow.position.top)),
        (189.0, 96.0, 26.0)
    );
    // Standard: the expansion logo, 3:2 glue logo fit to 0.9 x 122.
    let logo = frame(&model, &format!("{standard}Logo"));
    assert_eq!(
        texture(&model, &format!("{standard}Logo")).0,
        TextureSource::File(EXPANSION_LOGO.into())
    );
    assert!((fixed(logo.height) - 109.8).abs() < 1e-4);
    assert!((fixed(logo.width) - 164.7).abs() < 1e-4);
    // Survival: the client asset at the deselected 0.81 of its 82% promo size.
    let survival_logo = frame(&model, &format!("{survival}Logo"));
    assert_eq!(
        texture(&model, &format!("{survival}Logo")).0,
        TextureSource::File(format!("data/{SURVIVAL_LOGO}"))
    );
    assert!((fixed(survival_logo.width) - 244.0 * 0.82 * 0.81).abs() < 1e-3);
}

#[test]
fn unselected_button_brightens_on_hover_and_dims_on_leave() {
    let mut model = model();
    let mut state = hosted(true);
    state.drawer_open = true;
    sync_state(&mut model, &state);
    let survival = button_name(GAME_MODE_SURVIVAL);
    set_hovered(&mut model, &survival, true);
    model.sync();
    assert_eq!(frame(&model, &survival).alpha, 1.0);
    set_hovered(&mut model, &survival, false);
    model.sync();
    assert_eq!(frame(&model, &survival).alpha, 0.5);
}

#[test]
fn disabled_mode_is_desaturated_unselectable_and_explains_itself() {
    let mut model = model();
    let mut state = hosted(false);
    state.drawer_open = true;
    sync_state(&mut model, &state);
    let survival = button_name(GAME_MODE_SURVIVAL);
    assert!(texture(&model, &format!("{survival}Logo")).2);
    assert!(!texture(&model, &format!("{}Logo", button_name(GAME_MODE_STANDARD))).2);
    let tooltip = frame(&model, &survival).tooltip.as_ref().unwrap();
    assert_eq!(
        tooltip.title.as_deref(),
        Some("This game mode is temporarily unavailable.")
    );
    assert_eq!(tooltip.anchor.as_str(), "ANCHOR_BOTTOM");
    assert!(
        frame(&model, &button_name(GAME_MODE_STANDARD))
            .tooltip
            .is_none()
    );
    // OnEnter leaves a disabled button dim.
    set_hovered(&mut model, &survival, true);
    model.sync();
    assert_eq!(frame(&model, &survival).alpha, 0.5);
    assert_eq!(state.request(GAME_MODE_SURVIVAL), None);
    assert_eq!(state.selected(), GAME_MODE_STANDARD);
    let look = state.button_look(state.mode(GAME_MODE_SURVIVAL).unwrap(), true);
    assert!(look.desaturated && !look.selected);
}

#[test]
fn promo_button_pulses_until_hovered_or_selected_and_keeps_its_label() {
    let mut model = model();
    let mut state = hosted(true);
    state.drawer_open = true;
    sync_state(&mut model, &state);
    let survival = button_name(GAME_MODE_SURVIVAL);
    assert_eq!(label(&model, &format!("{survival}PromoLabel")), "New");
    for pulse in ["Pulse", "PulseTwo"] {
        let name = format!("{survival}{pulse}");
        assert!(shown(&model, &name), "{pulse}");
        let (source, blend, _) = texture(&model, &name);
        assert_eq!(source, TextureSource::File(format!("data/{SURVIVAL_LOGO}")));
        assert_eq!(blend, BlendMode::Additive);
    }
    // Deselected promo text 0.89 of 133x21.
    let promo = frame(&model, &format!("{survival}PromoText"));
    assert!((fixed(promo.width) - 133.0 * 0.89).abs() < 1e-4);

    set_hovered(&mut model, &survival, true);
    model.sync();
    assert!(!shown(&model, &format!("{survival}Pulse")));
    set_hovered(&mut model, &survival, false);
    model.sync();
    assert!(shown(&model, &format!("{survival}Pulse")));

    assert_eq!(state.request(GAME_MODE_SURVIVAL), Some(GAME_MODE_SURVIVAL));
    sync_state(&mut model, &state);
    assert!(!shown(&model, &format!("{survival}Pulse")));
    let promo = frame(&model, &format!("{survival}PromoText"));
    assert_eq!(fixed(promo.width), 133.0);

    // GameModeButtonPromoMixin:OnShow labels every promo button whatever its state:
    // choosing the mode stops the pulse and clears the nav badge, never the label.
    assert!(state.accept_character_list(GAME_MODE_SURVIVAL, None));
    assert!(!state.badge_visible());
    state.drawer_open = true;
    sync_state(&mut model, &state);
    assert!(shown(&model, &format!("{survival}PromoText")));
    assert_eq!(label(&model, &format!("{survival}PromoLabel")), "New");
}

#[test]
fn a_confirmed_promo_mode_keeps_its_label_but_does_not_pulse_again() {
    let mut model = model();
    let mut state = hosted(true);
    let survival = button_name(GAME_MODE_SURVIVAL);
    let pulse = format!("{survival}Pulse");
    sync_state(&mut model, &state);
    assert!(shown(&model, &pulse));

    assert_eq!(state.request(GAME_MODE_SURVIVAL), Some(GAME_MODE_SURVIVAL));
    assert!(!state.accept_character_list(GAME_MODE_STANDARD, Some("Unavailable".into())));
    sync_state(&mut model, &state);
    assert!(
        shown(&model, &pulse),
        "a failed switch does not acknowledge the pulse"
    );

    assert_eq!(state.request(GAME_MODE_SURVIVAL), Some(GAME_MODE_SURVIVAL));
    assert!(state.accept_character_list(GAME_MODE_SURVIVAL, None));
    assert_eq!(state.request(GAME_MODE_STANDARD), Some(GAME_MODE_STANDARD));
    assert!(state.accept_character_list(GAME_MODE_STANDARD, None));
    state.toggle_drawer();
    sync_state(&mut model, &state);
    assert!(!shown(&model, &pulse));
    assert_eq!(label(&model, &format!("{survival}PromoLabel")), "New");
}

#[test]
fn promo_logo_shrinks_and_rises_to_fit_its_label() {
    let mode = survival(true);
    let rect = logo_rect(&mode, 0.9);
    let height = 122.0 * 0.82 * 0.9;
    assert!((rect.size[1] - height).abs() < 1e-4);
    // Centre raised by half the height the 0.82 logo lost, scaled with the logo.
    let centre = rect.top_left[1] + rect.size[1] / 2.0;
    assert!((centre - (61.0 - 0.5 * (122.0 - 122.0 * 0.82) * 0.9)).abs() < 1e-4);
}

#[test]
fn pulse_alpha_rises_and_falls_over_point_eight_seconds() {
    assert_eq!(pulse_alpha(0.0), 0.0);
    assert!((pulse_alpha(0.4) - 0.5).abs() < 1e-6);
    assert!((pulse_alpha(0.8) - 1.0).abs() < 1e-6);
    assert!((pulse_alpha(1.2) - 0.5).abs() < 1e-6);
    assert!(pulse_alpha(1.6).abs() < 1e-6);
    // IN_OUT eases at both ends.
    assert!(pulse_alpha(0.1) < 0.125);
    assert!((pulse_alpha(0.3) - pulse_alpha(1.3)).abs() < 1e-6);
}

#[test]
fn selecting_a_mode_waits_for_its_list_then_closes_the_drawer() {
    let mut state = hosted(true);
    state.drawer_open = true;
    assert_eq!(state.request(GAME_MODE_STANDARD), None, "already current");
    assert_eq!(state.request(42), None, "not hosted");
    assert_eq!(state.request(GAME_MODE_SURVIVAL), Some(GAME_MODE_SURVIVAL));
    assert_eq!(state.selected(), GAME_MODE_SURVIVAL);
    assert_eq!(state.current, GAME_MODE_STANDARD);
    assert_eq!(state.request(GAME_MODE_STANDARD), None, "switch in flight");
    assert!(state.drawer_open);
    assert!(state.accept_character_list(GAME_MODE_SURVIVAL, None));
    assert_eq!(
        (state.current, state.pending, state.drawer_open),
        (GAME_MODE_SURVIVAL, None, false)
    );
}

/// The host's roster: whatever list the server sends for the selected mode.
fn deliver(
    state: &mut GameModeSelectState,
    roster: &mut Vec<&'static str>,
    mode_id: u32,
    characters: &[&'static str],
    error: Option<&str>,
) {
    if state.accept_character_list(mode_id, error.map(str::to_owned)) {
        *roster = characters.to_vec();
    }
}

#[test]
fn roster_shows_the_selected_modes_list_and_ignores_stale_or_failed_ones() {
    let mut state = hosted(true);
    let mut roster = vec!["Alyra", "Borin"];
    // Not asked for: a stale list for another mode changes nothing.
    deliver(&mut state, &mut roster, GAME_MODE_SURVIVAL, &["Wren"], None);
    assert_eq!(roster, ["Alyra", "Borin"]);

    state.request(GAME_MODE_SURVIVAL);
    deliver(&mut state, &mut roster, GAME_MODE_SURVIVAL, &["Wren"], None);
    assert_eq!(roster, ["Wren"]);

    state.request(GAME_MODE_STANDARD);
    deliver(
        &mut state,
        &mut roster,
        GAME_MODE_STANDARD,
        &["Alyra", "Borin"],
        None,
    );
    assert_eq!(roster, ["Alyra", "Borin"]);
    // A refresh of the current mode replaces it.
    deliver(
        &mut state,
        &mut roster,
        GAME_MODE_STANDARD,
        &["Alyra"],
        None,
    );
    assert_eq!(roster, ["Alyra"]);
}

#[test]
fn failed_switch_keeps_the_current_mode_and_shows_the_error() {
    let mut model = model();
    let mut state = hosted(true);
    state.drawer_open = true;
    let mut roster = vec!["Alyra"];
    state.request(GAME_MODE_SURVIVAL);
    deliver(
        &mut state,
        &mut roster,
        GAME_MODE_STANDARD,
        &[],
        Some("Survival worlds are full"),
    );
    assert_eq!(roster, ["Alyra"]);
    assert_eq!(
        (state.current, state.selected(), state.drawer_open),
        (GAME_MODE_STANDARD, GAME_MODE_STANDARD, true)
    );
    sync_state(&mut model, &state);
    assert!(shown(&model, GAME_MODE_ERROR.0));
    assert_eq!(label(&model, GAME_MODE_ERROR.0), "Survival worlds are full");
    assert_eq!(frame(&model, &button_name(GAME_MODE_STANDARD)).alpha, 1.0);
    // The next request clears it.
    state.request(GAME_MODE_SURVIVAL);
    assert_eq!(state.error, None);
}

#[test]
fn unacknowledged_promo_forces_the_drawer_open_once_and_badges_the_button() {
    let mut model = model();
    let mut state = GameModeSelectState::default();
    state.enter();
    assert!(!state.drawer_open && !state.badge_visible());
    // The mode list arrives with a new promo mode: EVENT_REALM_QUEUES_UPDATED.
    state.set_available(
        vec![GameModeEntry::standard(), survival(true)],
        GAME_MODE_STANDARD,
    );
    assert!(state.drawer_open && state.badge_visible());
    sync_state(&mut model, &state);
    assert!(shown(&model, "CharSelectModeTabTutorialBadge"));

    state.close_drawer();
    state.update_tutorial();
    assert!(!state.drawer_open, "forced open once per visit");
    state.enter();
    assert!(state.drawer_open, "a new visit forces it again");

    assert_eq!(state.request(GAME_MODE_SURVIVAL), Some(GAME_MODE_SURVIVAL));
    assert!(state.new_mode_acknowledged && !state.badge_visible());
    sync_state(&mut model, &state);
    assert!(!shown(&model, "CharSelectModeTabTutorialBadge"));
    state.accept_character_list(GAME_MODE_SURVIVAL, None);
    state.enter();
    assert!(!state.drawer_open && !state.badge_visible());
}

#[test]
fn disabled_promo_mode_does_not_force_the_tutorial() {
    let mut state = hosted(false);
    state.enter();
    assert!(!state.tutorial_pending());
    assert!(!state.drawer_open && !state.badge_visible());
}
