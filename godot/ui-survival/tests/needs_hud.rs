//! The needs HUD frame (spec 19): layout of the rows, labels, tooltips, the waterskin and
//! the comforts row, built from a real `SurvivalStatus` and local interior state.

use game_engine_ui_model::survival_needs_hud::{NeedRing, SurvivalComfort, SurvivalNeedsHud};
use game_engine_ui_survival::needs_hud_component::{
    HEART_FRAME, HEIGHT, SURVIVAL_NEEDS_FRAME, WATERSKIN_ACTION, WATERSKIN_FRAME, WIDTH,
    comfort_frame, overlay_frames, ring_frame, survival_needs_hud_screen,
};
use shared::protocol::{
    SurvivalConditionState, SurvivalContribution, SurvivalContributor, SurvivalRate,
    SurvivalStatus, SurvivalWaterskin,
};
use ui_toolkit::frame::{Dimension, Frame, WidgetData};
use ui_toolkit::layout_values::Val;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};

fn status() -> SurvivalStatus {
    SurvivalStatus {
        hunger: 32.1,
        thirst: 68.1,
        body_temperature_c: 36.6,
        heart_rate_bpm: 92.0,
        states: vec![SurvivalConditionState::Thirsty],
        thirst_rate: SurvivalRate {
            per_game_hour: 6.0,
            contributors: vec![SurvivalContribution {
                contributor: SurvivalContributor::Awake,
                amount: 6.0,
            }],
        },
        waterskin: Some(SurvivalWaterskin {
            item_guid: 9,
            ml: 500,
            capacity_ml: 1000,
            boiled: true,
        }),
        ..Default::default()
    }
}

fn build(hud: &SurvivalNeedsHud) -> FrameRegistry {
    let mut shared = SharedContext::new();
    shared.insert(hud.clone());
    // Every canvas mirrors the active skin; the HUD preset places the frame.
    shared.insert(ui_toolkit::atlas::ActiveSkin::Forever);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    let mut screen = Screen::new(survival_needs_hud_screen);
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

/// `(left, top, width, height)` of a frame placed in fixed pixels in its parent.
fn rect(registry: &FrameRegistry, name: &str) -> (f32, f32, f32, f32) {
    let frame = frame(registry, name);
    let (Val::Px(x), Val::Px(y)) = (frame.position.left, frame.position.top) else {
        panic!("{name} not placed in pixels: {:?}", frame.position)
    };
    let (Dimension::Fixed(w), Dimension::Fixed(h)) = (frame.width, frame.height) else {
        panic!("{name} not fixed: {:?} {:?}", frame.width, frame.height)
    };
    (x, y, w, h)
}

fn text(registry: &FrameRegistry, name: &str) -> String {
    let Some(WidgetData::FontString(text)) = &frame(registry, name).widget_data else {
        panic!("{name} is no font string")
    };
    text.text.clone()
}

fn hud() -> SurvivalNeedsHud {
    SurvivalNeedsHud {
        status: Some(status()),
        ..Default::default()
    }
}

#[test]
fn warmth_tooltip_shows_indoors_only_for_a_closed_room() {
    let mut indoors = hud();
    indoors.indoors = true;
    let indoors_registry = build(&indoors);
    let indoors_tooltip = frame(&indoors_registry, &ring_frame(NeedRing::Warmth))
        .tooltip
        .clone()
        .expect("warmth tooltip");
    assert!(indoors_tooltip.text.unwrap().contains("Indoors"));

    let open_registry = build(&hud());
    let open_tooltip = frame(&open_registry, &ring_frame(NeedRing::Warmth))
        .tooltip
        .clone()
        .expect("warmth tooltip");
    assert!(!open_tooltip.text.unwrap().contains("Indoors"));
}

#[test]
fn no_status_hides_the_hud() {
    let registry = build(&SurvivalNeedsHud::default());
    assert!(frame(&registry, SURVIVAL_NEEDS_FRAME).hidden);
    assert!(!frame(&build(&hud()), SURVIVAL_NEEDS_FRAME).hidden);
}

/// Bottom row heart 48, rings 64, waterskin 48, 10 px apart, the 48 px elements centred on
/// the rings; labels under each.
#[test]
fn the_bottom_row_holds_heart_rings_and_waterskin_with_labels_under_them() {
    let registry = build(&hud());
    let root = frame(&registry, SURVIVAL_NEEDS_FRAME);
    assert_eq!(
        (root.width, root.height),
        (Dimension::Fixed(WIDTH), Dimension::Fixed(HEIGHT))
    );
    assert_eq!(WIDTH, 328.0);
    let row_y = 66.0;
    assert_eq!(rect(&registry, HEART_FRAME), (0.0, row_y + 8.0, 48.0, 48.0));
    assert_eq!(
        rect(&registry, "SurvivalNeedsHunger"),
        (58.0, row_y, 64.0, 64.0)
    );
    assert_eq!(
        rect(&registry, "SurvivalNeedsThirst"),
        (132.0, row_y, 64.0, 64.0)
    );
    assert_eq!(
        rect(&registry, "SurvivalNeedsWarmth"),
        (206.0, row_y, 64.0, 64.0)
    );
    assert_eq!(
        rect(&registry, WATERSKIN_FRAME),
        (280.0, row_y + 8.0, 48.0, 48.0)
    );
    // Icons fill the rings' inner discs; the waterskin's fills its rim.
    assert_eq!(
        rect(&registry, "SurvivalNeedsHungerIcon"),
        (14.0, 14.0, 36.0, 36.0)
    );
    assert_eq!(
        rect(&registry, "SurvivalNeedsWaterskinIcon"),
        (4.0, 4.0, 40.0, 40.0)
    );
    // Retail icons drop their authored border before the round mask.
    let Some(WidgetData::Texture(icon)) = &frame(&registry, "SurvivalNeedsWarmthIcon").widget_data
    else {
        panic!("warmth icon")
    };
    assert_eq!(icon.tex_coords, [0.08, 0.92, 0.08, 0.92]);

    assert_eq!(text(&registry, "SurvivalNeedsHeartLabel"), "92");
    assert_eq!(text(&registry, "SurvivalNeedsHungerLabel"), "68%");
    assert_eq!(text(&registry, "SurvivalNeedsThirstLabel"), "638");
    assert_eq!(text(&registry, "SurvivalNeedsWarmthLabel"), "36.6°");
    let (_, label_y, _, _) = rect(&registry, "SurvivalNeedsThirstLabel");
    assert_eq!(label_y, row_y + 64.0 + 2.0);
}

#[test]
fn ring_tooltips_carry_the_server_breakdown() {
    let hud = hud();
    let registry = build(&hud);
    let tooltip = frame(&registry, &ring_frame(NeedRing::Thirst))
        .tooltip
        .clone()
        .expect("thirst tooltip");
    let view = hud.ring(NeedRing::Thirst).unwrap();
    assert_eq!(tooltip.title.as_deref(), Some("Thirst"));
    assert_eq!(tooltip.text.as_deref(), Some(view.tooltip_text.as_str()));
    assert!(view.tooltip_text.contains("Awake: +6.0"));
}

#[test]
fn the_waterskin_clicks_and_greys_out_when_empty() {
    let mut hud = hud();
    let registry = build(&hud);
    assert_eq!(
        frame(&registry, WATERSKIN_FRAME).onclick.as_deref(),
        Some(WATERSKIN_ACTION)
    );
    let desaturated = |registry: &FrameRegistry| {
        let Some(WidgetData::Texture(icon)) =
            &frame(registry, "SurvivalNeedsWaterskinIcon").widget_data
        else {
            panic!("waterskin icon")
        };
        icon.desaturated
    };
    assert!(!desaturated(&registry));
    hud.status.as_mut().unwrap().waterskin.as_mut().unwrap().ml = 0;
    assert!(desaturated(&build(&hud)));
}

/// The comforts row is hidden without comforts; shown ones centre over the rings with
/// their time left under them.
#[test]
fn comforts_centre_over_the_rings_and_hide_when_none() {
    let registry = build(&hud());
    assert!(frame(&registry, &comfort_frame(0)).hidden);
    assert!(registry.get_by_name("SurvivalNeedsComfort1Label").is_none());

    let mut hud = hud();
    hud.comforts = vec![
        SurvivalComfort {
            name: "Hearty Soup".into(),
            icon_fdid: 237_331,
            effect: "Hunger rises 25% slower".into(),
            remaining_secs: 14.0 * 60.0 + 20.0,
            duration_secs: 30.0 * 60.0,
        },
        SurvivalComfort {
            name: "Condor Soup".into(),
            icon_fdid: 237_329,
            effect: "Cold creeps in 25% slower".into(),
            remaining_secs: 45.0,
            duration_secs: 30.0 * 60.0,
        },
    ];
    let registry = build(&hud);
    // Rings span 58..270: two 44 px comforts 10 apart centre on 164.
    assert_eq!(rect(&registry, &comfort_frame(0)), (115.0, 0.0, 44.0, 44.0));
    assert_eq!(rect(&registry, &comfort_frame(1)), (169.0, 0.0, 44.0, 44.0));
    assert!(frame(&registry, &comfort_frame(2)).hidden);
    assert_eq!(text(&registry, "SurvivalNeedsComfort1Label"), "14m");
    assert_eq!(text(&registry, "SurvivalNeedsComfort2Label"), "45s");
}

#[test]
fn every_overlay_frame_exists() {
    let registry = build(&hud());
    for name in overlay_frames() {
        assert!(registry.get_by_name(&name).is_some(), "{name}");
    }
}
