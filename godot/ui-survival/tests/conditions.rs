//! The conditions row (spec 7, 19): Retail aura buttons centred over the needs HUD, built
//! from a real `SurvivalHealth`.

use game_engine_ui_model::survival_conditions::{
    BITTEN_ICON, BLEEDING_ICON, MAX_CONDITIONS, SurvivalConditions,
};
use game_engine_ui_survival::conditions_component::{
    HEIGHT, SURVIVAL_CONDITIONS_FRAME, WIDTH, condition_button, default_anchor,
    survival_conditions_screen,
};
use game_engine_ui_survival::needs_hud_component;
use shared::protocol::{
    SurvivalHealth, SurvivalHealthState, SurvivalInjury, SurvivalInjuryKind,
    SurvivalZombieInfection,
};
use ui_toolkit::frame::{Dimension, Frame, WidgetData};
use ui_toolkit::layout_values::Val;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};

fn health() -> SurvivalHealth {
    SurvivalHealth {
        state: SurvivalHealthState {
            injuries: vec![SurvivalInjury {
                kind: SurvivalInjuryKind::Bleeding,
                stacks: 2,
                treated: false,
                dirty: false,
                infection_risk: false,
                heals_in_game_minutes: None,
            }],
            zombie_infection: Some(SurvivalZombieInfection {
                stage: 1,
                game_minutes: 0,
                stage_ends_in_game_minutes: 24 * 60,
                death_in_game_minutes: 72 * 60,
                antidote_rest: None,
            }),
            ..Default::default()
        },
        treating: None,
        game_minute_secs: 5.0,
        release_to: None,
    }
}

fn build(conditions: &SurvivalConditions) -> FrameRegistry {
    let mut shared = SharedContext::new();
    shared.insert(conditions.clone());
    // Every canvas mirrors the active skin; the HUD preset places the needs HUD under it.
    shared.insert(ui_toolkit::atlas::ActiveSkin::Forever);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    let mut screen = Screen::new(survival_conditions_screen);
    screen.sync(&shared, &mut registry);
    registry
}

fn frame<'a>(registry: &'a FrameRegistry, name: &str) -> &'a Frame {
    registry
        .get(
            registry
                .get_by_name(name)
                .unwrap_or_else(|| panic!("missing {name}")),
        )
        .unwrap()
}

fn text(registry: &FrameRegistry, name: &str) -> String {
    let Some(WidgetData::FontString(text)) = &frame(registry, name).widget_data else {
        panic!("{name} is no font string")
    };
    text.text.clone()
}

/// The row holds nine 30×40 cells 5 px apart and sits 6 px over the needs HUD's preset
/// place; the shown buttons are centred in it.
#[test]
fn buttons_centre_in_a_row_over_the_needs_hud() {
    assert_eq!(WIDTH, 9.0 * 35.0 - 5.0);
    assert_eq!(HEIGHT, 40.0);
    let needs = game_engine_ui_model::hud_layout::FOREVER.survival_needs;
    let anchor = default_anchor(&needs);
    assert_eq!(
        (anchor.point, anchor.relative, anchor.x),
        (needs.point, needs.relative, 0.0)
    );
    assert_eq!(anchor.y, needs.y + needs_hud_component::HEIGHT + 6.0);
    let conditions = SurvivalConditions::from_health(&health());
    let registry = build(&conditions);
    let row = frame(&registry, SURVIVAL_CONDITIONS_FRAME);
    assert_eq!(row.width, Dimension::Fixed(WIDTH));
    // Bottom-centred: its bottom edge 6 px over the needs HUD's top.
    assert_eq!(
        row.position.bottom,
        Val::Px(needs.y + needs_hud_component::HEIGHT + 6.0)
    );
    // Two buttons: 65 px wide, starting (310 − 65) / 2 = 122.5 → 123 px into the row.
    for (index, x) in [(0, 123.0), (1, 158.0)] {
        let button = frame(&registry, &condition_button(index));
        assert_eq!(button.position.left, Val::Px(x));
        assert_eq!(button.position.top, Val::Px(0.0));
        assert_eq!(
            (button.width, button.height),
            (Dimension::Fixed(30.0), Dimension::Fixed(40.0))
        );
    }
    assert!(registry.get_by_name(&condition_button(2)).is_none());
}

/// Each button is a Retail aura button: icon, debuff border, count and duration; the
/// tooltip carries the condition's effect, cure and times.
#[test]
fn buttons_show_icon_border_count_duration_and_tooltip() {
    let conditions = SurvivalConditions::from_health(&health());
    let registry = build(&conditions);
    let bite = condition_button(0);
    let Some(WidgetData::Texture(icon)) = &frame(&registry, &format!("{bite}Icon")).widget_data
    else {
        panic!("bite icon")
    };
    assert_eq!(
        icon.source,
        ui_toolkit::widgets::texture::TextureSource::FileDataId(BITTEN_ICON)
    );
    assert!(registry.get_by_name(&format!("{bite}Border")).is_some());
    assert_eq!(text(&registry, &format!("{bite}Duration")), "2 h");
    assert_eq!(text(&registry, &format!("{bite}Count")), "");
    let tooltip = frame(&registry, &bite).tooltip.clone().expect("tooltip");
    assert_eq!(tooltip.title.as_deref(), Some("Bitten"));
    assert!(tooltip.text.as_deref().unwrap().ends_with("Death in 6 h"));

    let bleed = condition_button(1);
    let Some(WidgetData::Texture(icon)) = &frame(&registry, &format!("{bleed}Icon")).widget_data
    else {
        panic!("bleeding icon")
    };
    assert_eq!(
        icon.source,
        ui_toolkit::widgets::texture::TextureSource::FileDataId(BLEEDING_ICON)
    );
    assert_eq!(text(&registry, &format!("{bleed}Count")), "2");
    assert_eq!(text(&registry, &format!("{bleed}Duration")), "");
}

/// No conditions: an empty row; never more than nine buttons.
#[test]
fn the_row_is_empty_without_conditions() {
    let registry = build(&SurvivalConditions::default());
    assert!(registry.get_by_name(SURVIVAL_CONDITIONS_FRAME).is_some());
    assert!(registry.get_by_name(&condition_button(0)).is_none());
    assert_eq!(MAX_CONDITIONS, 9);
}
