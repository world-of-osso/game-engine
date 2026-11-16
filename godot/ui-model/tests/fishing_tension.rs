use game_engine_core::client_options_data::ExtraActionBars;
use game_engine_ui_model::fishing_tension_component::{
    FISHING_TENSION_BAR, FishingTensionState, Moved, TugOfWar, fishing_tension_screen,
};
use game_engine_ui_model::main_action_bar_component::{MainActionBarState, main_action_bar_screen};
use game_engine_ui_model::talking_head::DockedFrame;
use ui_toolkit::atlas::ActiveSkin;
use ui_toolkit::frame::{Dimension, WidgetData};
use ui_toolkit::layout_values::Val;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::widgets::texture::TextureSource;

fn build(state: FishingTensionState) -> FrameRegistry {
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    let mut shared = SharedContext::new();
    shared.insert(ActiveSkin::Forever);
    shared.insert(state);
    Screen::new(fishing_tension_screen).sync(&shared, &mut registry);
    registry
}

fn frame<'a>(registry: &'a FrameRegistry, name: &str) -> &'a ui_toolkit::frame::Frame {
    registry
        .get(registry.get_by_name(name).expect(name))
        .unwrap()
}

fn part<'a>(registry: &'a FrameRegistry, key: &str) -> &'a ui_toolkit::frame::Frame {
    frame(registry, &format!("UIWidgetTemplateTugOfWar{key}"))
}

/// `(left, top, width, height)` of a widget part.
fn rect(registry: &FrameRegistry, key: &str) -> (f32, f32, f32, f32) {
    let part = part(registry, key);
    let px = |val: Val| match val {
        Val::Px(px) => px,
        other => panic!("{key}: {other:?}"),
    };
    let fixed = |dimension: Dimension| match dimension {
        Dimension::Fixed(px) => px,
        other => panic!("{key}: {other:?}"),
    };
    (
        px(part.position.left),
        px(part.position.top),
        fixed(part.width),
        fixed(part.height),
    )
}

/// Pixel crop `(left, right, top, bottom)` of a part in the 256×128 genericwidgetbar atlas.
fn crop(registry: &FrameRegistry, key: &str) -> [f32; 4] {
    match part(registry, key).widget_data.as_ref() {
        Some(WidgetData::Texture(texture)) => {
            assert_eq!(
                texture.source,
                TextureSource::FileDataId(5_334_713),
                "{key}"
            );
            let [left, right, top, bottom] = texture.tex_coords;
            [left * 256.0, right * 256.0, top * 128.0, bottom * 128.0].map(f32::round)
        }
        other => panic!("{key} is not a Texture: {other:?}"),
    }
}

/// The top of the main action bar (and bars 2 and 3) as the action bar screen draws them.
fn rendered_bars_top(extra: ExtraActionBars) -> f32 {
    let mut shared = SharedContext::new();
    shared.insert(ActiveSkin::Forever);
    shared.insert(MainActionBarState {
        extra_action_bars: extra,
        ..Default::default()
    });
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(main_action_bar_screen).sync(&shared, &mut registry);
    ["MainActionBar", "MultiBarBottomLeft", "MultiBarBottomRight"]
        .into_iter()
        .filter_map(|name| registry.get_by_name(name).and_then(|id| registry.get(id)))
        .map(|bar| match (bar.position.bottom, bar.height) {
            (Val::Px(bottom), Dimension::Fixed(height)) => bottom + height,
            other => panic!("{other:?}"),
        })
        .fold(0.0, f32::max)
}

const HOOKED: TugOfWar = TugOfWar {
    value: 0.5,
    neutral_center: 0.5,
    neutral_size: 0.36,
    moved: None,
};

/// `EncounterBar` is a bottom managed frame: 15 px above the shown bottom action bars, and
/// above the survival needs HUD where that stands in its place.
#[test]
fn the_tension_bar_docks_above_the_bars_and_the_needs_hud() {
    let bottom = |extra_action_bars, docked_below| {
        let registry = build(FishingTensionState {
            shown: Some(HOOKED),
            extra_action_bars,
            docked_below,
        });
        match frame(&registry, FISHING_TENSION_BAR.0).position.bottom {
            Val::Px(px) => px,
            other => panic!("{other:?}"),
        }
    };
    let none = ExtraActionBars {
        action_bar_2: Some(false),
        action_bar_3: Some(false),
        ..Default::default()
    };
    let both = ExtraActionBars {
        action_bar_2: Some(true),
        action_bar_3: Some(true),
        ..Default::default()
    };
    for extra in [ExtraActionBars::default(), none, both] {
        assert_eq!(
            bottom(extra, None),
            rendered_bars_top(extra) + 15.0,
            "{extra:?}"
        );
    }
    assert!(rendered_bars_top(both) > rendered_bars_top(none));
    // The needs HUD bottom-centred over the bars' dock: the bar stacks 15 px above it.
    let dock = rendered_bars_top(none) + 15.0;
    let needs = DockedFrame {
        left: -150.0,
        right: 150.0,
        bottom: dock - 10.0,
        top: dock + 66.0,
    };
    assert_eq!(bottom(none, Some(needs)), dock + 81.0);
    let aside = DockedFrame {
        left: 300.0,
        right: 600.0,
        ..needs
    };
    assert_eq!(bottom(none, Some(aside)), dock);
}

/// The tension 0.4 inside a window 0.32-0.68, just moved down: the `genericwidgetbar`
/// `plain` TugOfWar laid out as `UIWidgetTemplateTugOfWarMixin:Setup` does.
#[test]
fn the_tension_bar_is_retails_tug_of_war_widget() {
    let registry = build(FishingTensionState {
        shown: Some(TugOfWar {
            value: 0.4,
            neutral_center: 0.5,
            neutral_size: 0.36,
            moved: Some(Moved::Left),
        }),
        ..Default::default()
    });
    let widget = frame(&registry, FISHING_TENSION_BAR.0);
    assert!(!widget.hidden);
    // BarBackgroundMiddle 176 wide plus both 11-wide ends; as tall as the middle (38).
    assert_eq!(
        (widget.width, widget.height),
        (Dimension::Fixed(198.0), Dimension::Fixed(38.0))
    );

    assert_eq!(
        rect(&registry, "BarBackgroundMiddle"),
        (11.0, 0.0, 176.0, 38.0)
    );
    assert_eq!(rect(&registry, "BarBackgroundLeft"), (0.0, 2.5, 11.0, 33.0));
    assert_eq!(
        rect(&registry, "BarBackgroundRight"),
        (187.0, 2.5, 11.0, 33.0)
    );
    assert_eq!(
        crop(&registry, "BarBackgroundMiddle"),
        [14.0, 190.0, 1.0, 39.0]
    );
    assert_eq!(crop(&registry, "BarBackgroundLeft"), [1.0, 12.0, 1.0, 34.0]);
    assert_eq!(
        crop(&registry, "BarBackgroundRight"),
        [1.0, 12.0, 45.0, 78.0]
    );

    // NeutralFill: centred at 0.5 of the 176 track, 0.36 × 176 wide, 13 tall, 0.5 low.
    let (x, y, w, h) = rect(&registry, "NeutralFill");
    assert!((x - (11.0 + 88.0 - 31.68)).abs() < 1e-3, "{x}");
    assert!((w - 63.36).abs() < 1e-3 && h == 13.0);
    assert_eq!(y, 19.0 + 0.5 - 6.5);
    assert_eq!(crop(&registry, "NeutralFill"), [14.0, 27.0, 58.0, 71.0]);
    match part(&registry, "NeutralFill").widget_data.as_ref() {
        Some(WidgetData::Texture(texture)) => {
            let [r, g, b, a] = texture.vertex_color;
            assert!((r - 1.0).abs() < 1e-3 && (g - 0.8196).abs() < 1e-3 && b == 0.0 && a == 1.0);
        }
        _ => unreachable!(),
    }
    // Inside the window: the glow covers the fill.
    assert_eq!(
        rect(&registry, "NeutralFillGlow"),
        rect(&registry, "NeutralFill")
    );
    assert_eq!(crop(&registry, "NeutralFillGlow"), [14.0, 30.0, 73.0, 89.0]);

    // The plain marker (23×27) centred at 0.4 of the track; the left arrow 9 into it.
    let (x, y, w, h) = rect(&registry, "Marker");
    assert!((x - (11.0 + 70.4 - 11.5)).abs() < 1e-3, "{x}");
    assert_eq!((y, w, h), (19.0 - 13.5, 23.0, 27.0));
    assert_eq!(crop(&registry, "Marker"), [225.0, 248.0, 1.0, 28.0]);
    let (ax, ay, aw, ah) = rect(&registry, "LeftArrow");
    assert!((ax - (x + 9.0 - 7.0)).abs() < 1e-3);
    assert_eq!((ay, aw, ah), (19.0 - 3.5, 7.0, 7.0));
    assert!(
        registry
            .get_by_name("UIWidgetTemplateTugOfWarRightArrow")
            .is_none()
    );
}

/// Outside the window the glow goes; the right arrow is the left one mirrored.
#[test]
fn outside_the_window_the_glow_goes_and_arrows_point_the_way() {
    let registry = build(FishingTensionState {
        shown: Some(TugOfWar {
            value: 0.9,
            neutral_center: 0.5,
            neutral_size: 0.36,
            moved: Some(Moved::Right),
        }),
        ..Default::default()
    });
    assert!(
        registry
            .get_by_name("UIWidgetTemplateTugOfWarNeutralFillGlow")
            .is_none()
    );
    assert_eq!(
        crop(&registry, "RightArrow"),
        [8.0, 1.0, 36.0, 43.0],
        "mirrored"
    );
    let (marker_x, ..) = rect(&registry, "Marker");
    let (arrow_x, ..) = rect(&registry, "RightArrow");
    assert!((arrow_x - (marker_x + 23.0 - 9.0)).abs() < 1e-3);
}

#[test]
fn no_fish_on_the_line_hides_the_widget() {
    let registry = build(FishingTensionState::default());
    assert!(frame(&registry, FISHING_TENSION_BAR.0).hidden);
}
