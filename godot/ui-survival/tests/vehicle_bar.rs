//! The vehicle bar (spec 16, 19): Retail OverrideActionBar layout with an exit and no
//! pitch (`CalcSize` 930 wide), the vehicle's skin, its bars and its action buttons.

use game_engine_ui_survival::vehicle_bar_component::{
    ACTION_BUTTON_PREFIX, ACTION_LEAVE, HEIGHT, MECHANICAL_SKIN, NATURAL_SKIN, VEHICLE_BAR_FRAME,
    VehicleBarState, VehicleBarValue, VehicleButton, VehicleSkin, WIDTH, button_name,
    vehicle_bar_screen,
};
use ui_toolkit::frame::{Dimension, Frame, WidgetData};
use ui_toolkit::layout_values::Val;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::widgets::texture::TextureSource;

fn build(state: &VehicleBarState) -> FrameRegistry {
    let mut shared = SharedContext::new();
    shared.insert(state.clone());
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(vehicle_bar_screen).sync(&shared, &mut registry);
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

fn texture_fdid(registry: &FrameRegistry, name: &str) -> Option<u32> {
    match frame(registry, name).widget_data.as_ref()? {
        WidgetData::Texture(texture) => match texture.source {
            TextureSource::FileDataId(fdid) => Some(fdid),
            _ => None,
        },
        _ => None,
    }
}

fn state(skin: VehicleSkin) -> VehicleBarState {
    VehicleBarState {
        visible: true,
        skin,
        health: VehicleBarValue {
            value: 50.0,
            max: 100.0,
            color: "0.0,1.0,0.0,1.0".into(),
            label: "Condition".into(),
            decimals: 0,
        },
        power: VehicleBarValue {
            value: 2.0,
            max: 8.0,
            color: "0.0,0.55,0.5,1.0".into(),
            label: "Fuel".into(),
            decimals: 1,
        },
        buttons: vec![
            VehicleButton {
                icon_fdid: 133_633,
                tooltip: "Cargo".into(),
            };
            2
        ],
        leave_pressed: false,
    }
}

#[test]
fn the_bar_is_the_override_action_bar_with_exit_and_no_pitch() {
    let registry = build(&state(VehicleSkin::Mechanical));
    let root = frame(&registry, VEHICLE_BAR_FRAME);
    assert!(!root.hidden);
    assert_eq!(
        (root.width, root.height),
        (Dimension::Fixed(930.0), Dimension::Fixed(100.0))
    );
    assert_eq!((WIDTH, HEIGHT), (930.0, 100.0));
    // End caps 178×152 at the bottom corners, reaching above the bar.
    assert_eq!(
        rect(&registry, "OverrideActionBarEndCapL"),
        (0.0, -52.0, 178.0, 152.0)
    );
    assert_eq!(
        rect(&registry, "OverrideActionBarEndCapR"),
        (752.0, -52.0, 178.0, 152.0)
    );
    assert_eq!(
        texture_fdid(&registry, "OverrideActionBarEndCapL"),
        Some(MECHANICAL_SKIN)
    );
    // SpellButton1 at BOTTOM -277,17, the next 6 right of it.
    assert_eq!(
        rect(&registry, &button_name(0)),
        (465.0 - 277.0 - 22.5, 100.0 - 17.0 - 45.0, 45.0, 45.0)
    );
    assert_eq!(
        rect(&registry, &button_name(1)).0,
        465.0 - 277.0 - 22.5 + 51.0
    );
    assert_eq!(
        frame(&registry, &button_name(1)).onclick.as_deref(),
        Some(format!("{ACTION_BUTTON_PREFIX}1").as_str())
    );
    assert_eq!(
        frame(&registry, "OverrideActionBarLeaveButton")
            .onclick
            .as_deref(),
        Some(ACTION_LEAVE)
    );
    // The bars stand inside the end caps; 2 of 8 litres fills a quarter of the 92 px bar
    // from its bottom.
    assert_eq!(
        rect(&registry, "OverrideActionBarHealthBar"),
        (105.0, 8.0, 38.0, 92.0)
    );
    assert_eq!(
        rect(&registry, "OverrideActionBarPowerBar"),
        (787.0, 8.0, 38.0, 92.0)
    );
    let (_, fill_top, _, fill_h) = rect(&registry, "OverrideActionBarPowerBarFill");
    assert_eq!((fill_top, fill_h), (69.0, 23.0));
}

#[test]
fn a_horse_wears_the_natural_skin_and_a_hidden_bar_stays_hidden() {
    let registry = build(&state(VehicleSkin::Natural));
    assert_eq!(
        texture_fdid(&registry, "OverrideActionBarBG"),
        Some(NATURAL_SKIN)
    );
    let hidden = VehicleBarState {
        visible: false,
        ..state(VehicleSkin::Natural)
    };
    assert!(frame(&build(&hidden), VEHICLE_BAR_FRAME).hidden);
}

/// While the vehicle bar shows, the needs HUD and the conditions row over it dock above it
/// as they dock above the action bars: `ABOVE_BOTTOM_STACK` over the bar's art under the
/// centre (Divider2's top, the frame's 100 plus 12), clear of every centred part of it;
/// hidden, they return to the preset's place.
#[test]
fn the_needs_hud_and_conditions_dock_above_the_vehicle_bar_while_it_shows() {
    use game_engine_ui_model::hud_layout::{ABOVE_BOTTOM_STACK, FOREVER};
    use game_engine_ui_model::survival_needs_hud::SurvivalNeedsHud;
    use game_engine_ui_survival::conditions_component::survival_conditions_screen;
    use game_engine_ui_survival::needs_hud_component::{
        self, SURVIVAL_NEEDS_FRAME, VehicleBarDock, survival_needs_hud_screen,
    };
    use game_engine_ui_survival::vehicle_bar_component::TOP_UNDER_CENTRE;
    use ui_toolkit::screen::Screen;

    let bar = build(&state(VehicleSkin::Mechanical));
    // Every chrome part over the needs HUD's span tops out at or under TOP_UNDER_CENTRE.
    let half = needs_hud_component::WIDTH / 2.0;
    let centre = WIDTH / 2.0;
    let parts = [
        "EndCapL",
        "EndCapR",
        "Divider2",
        "Divider3",
        "BG",
        "MicroBGL",
        "MicroBGMid",
        "MicroBGR",
        "ButtonBGR",
        "ButtonBGMid",
        "ButtonBGL",
        "Border",
    ];
    for part in parts {
        let name = format!("{VEHICLE_BAR_FRAME}{part}");
        let (x, y, w, _) = rect(&bar, &name);
        if x < centre + half && x + w > centre - half {
            assert!(
                HEIGHT - y <= TOP_UNDER_CENTRE,
                "{name} tops out {}",
                HEIGHT - y
            );
        }
    }
    let place = |screen: fn(&SharedContext) -> ui_toolkit::widget_def::Element,
                 name: &str,
                 docked: bool| {
        let mut shared = SharedContext::new();
        shared.insert(SurvivalNeedsHud::default());
        shared.insert(game_engine_ui_model::survival_conditions::SurvivalConditions::default());
        shared.insert(ui_toolkit::atlas::ActiveSkin::Forever);
        shared.insert(VehicleBarDock(docked));
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(screen).sync(&shared, &mut registry);
        frame(&registry, name).position.bottom
    };
    let docked = TOP_UNDER_CENTRE + ABOVE_BOTTOM_STACK;
    assert_eq!(
        place(survival_needs_hud_screen, SURVIVAL_NEEDS_FRAME, true),
        Val::Px(docked)
    );
    assert_eq!(
        place(survival_needs_hud_screen, SURVIVAL_NEEDS_FRAME, false),
        Val::Px(FOREVER.survival_needs.y)
    );
    let row = game_engine_ui_survival::conditions_component::SURVIVAL_CONDITIONS_FRAME;
    assert_eq!(
        place(survival_conditions_screen, row, true),
        Val::Px(docked + needs_hud_component::HEIGHT + 6.0)
    );
}
