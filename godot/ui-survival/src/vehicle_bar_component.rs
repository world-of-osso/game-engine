//! A survivor's vehicle bar (game-server `docs/specs/survival-mode.md` sections 16, 19):
//! the Retail `OverrideActionBar` (Blizzard_OverrideActionBar/OverrideActionBar.xml, cited
//! OAB.xml, and its `CalcSize` in OverrideActionBar.lua) while the survivor rides its
//! motorcycle or horse. The skin is the vehicle's `UnitVehicleSkin`: the Mechanical
//! frame for the motorcycle, the Natural (organic) one for the horse. Its health bar is
//! the vehicle's condition (the weakest part, or the horse's food and water), its power
//! bar the fuel or stamina; its buttons are the vehicle's actions and its Leave button
//! dismounts. Without pitch and with an exit it is `CalcSize`'s 930 wide.

use ui_toolkit::rsx;
use ui_toolkit::screen::SharedContext;
use ui_toolkit::widget_def::Element;

pub const VEHICLE_BAR_FRAME: &str = "OverrideActionBar";
/// `OverrideActionBar.LeaveButton` (`VehicleExit`).
pub const ACTION_LEAVE: &str = "survival_vehicle_leave";
/// `survival_vehicle_button:<0-based index>`: one of the bar's buttons.
pub const ACTION_BUTTON_PREFIX: &str = "survival_vehicle_button:";
/// `MAX_ALT_SPELLBUTTONS` (OverrideActionBar.lua).
pub const MAX_BUTTONS: usize = 6;

/// `CalcSize` with an exit and no pitch: width 930, Divider2 at BOTTOM +60, SpellButton1
/// at BOTTOM -277,17 (OverrideActionBar.lua).
pub const WIDTH: f32 = 930.0;
/// OAB.xml:22 `<Size x="1000" y="100"/>`.
pub const HEIGHT: f32 = 100.0;
/// Top of the bar's art under frames centred above it: Divider2 (112 tall, BOTTOM-anchored
/// at `DIVIDER_ANCHOR`, 36-84 right of the centre) rises 12 above the 100-tall frame; the
/// end caps rise higher but only at the ends.
pub const TOP_UNDER_CENTRE: f32 = 112.0;
const DIVIDER_ANCHOR: f32 = 60.0;
const BUTTON_ANCHOR: (f32, f32) = (-277.0, 17.0);
const BUTTON_SIZE: f32 = 45.0;
const BUTTON_GAP: f32 = 6.0;

/// `UnitVehicleSkin` sheets `Interface\PlayerActionBarAlt\Mechanical` and `Natural`,
/// whose rows the OAB.xml TexCoords cut.
pub const MECHANICAL_SKIN: u32 = 534_041;
pub const NATURAL_SKIN: u32 = 534_043;
/// `Interface\TargetingFrame\UI-StatusBar`, the bars' `BarTexture`.
const STATUS_BAR: u32 = 137_012;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VehicleSkin {
    #[default]
    Mechanical,
    Natural,
}

impl VehicleSkin {
    pub fn fdid(self) -> u32 {
        match self {
            Self::Mechanical => MECHANICAL_SKIN,
            Self::Natural => NATURAL_SKIN,
        }
    }
}

/// One vehicle action button.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct VehicleButton {
    pub icon_fdid: u32,
    pub tooltip: String,
}

/// One vertical bar: its value, maximum, colour and tooltip prefix.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct VehicleBarValue {
    pub value: f32,
    pub max: f32,
    pub color: String,
    pub label: String,
    pub decimals: usize,
}

impl VehicleBarValue {
    fn fraction(&self) -> f32 {
        if self.max > 0.0 {
            (self.value / self.max).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// `OverrideActionBar_StatusBars_ShowTooltip`: "%s/%s (%s%%)".
    pub fn tooltip(&self) -> String {
        let percent = (self.fraction() * 100.0).ceil();
        let Self {
            value,
            max,
            label,
            decimals,
            ..
        } = self;
        format!("{label}\n{value:.decimals$}/{max:.decimals$} ({percent}%)")
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct VehicleBarState {
    pub visible: bool,
    pub skin: VehicleSkin,
    pub health: VehicleBarValue,
    pub power: VehicleBarValue,
    pub buttons: Vec<VehicleButton>,
    pub leave_pressed: bool,
}

struct DynName(String);

impl std::fmt::Display for DynName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Registry name of the bar's button `index` (from 0): `OverrideActionBarButton{n}`.
pub fn button_name(index: usize) -> String {
    format!("{VEHICLE_BAR_FRAME}Button{}", index + 1)
}

/// `(left, right, top, bottom)` of the 512×512 skin.
type Coords = (f32, f32, f32, f32);
/// `(x, y, width, height)` from the bar's top-left; art taller than the bar reaches
/// above it.
type Rect = (f32, f32, f32, f32);

/// One skin texture: `tile` repeats it across (`horizTile`, the `_` names).
fn skin(name: &str, fdid: u32, coords: Coords, rect: Rect, (layer, tile): (&str, bool)) -> Element {
    let (left, right, top, bottom) = coords;
    let coords = format!("{left},{right},{top},{bottom}");
    let (x, y, width, height) = rect;
    rsx! {
        texture {
            name: {DynName(format!("{VEHICLE_BAR_FRAME}{name}"))},
            width,
            height,
            texture_fdid: fdid,
            tex_coords: {coords.as_str()},
            horiz_tile: tile,
            draw_layer: layer,
            pos_type: "absolute",
            left: x,
            top: y,
        }
    }
}

/// OAB.xml:27-120: end caps, the tiled background and border, the dividers and the button
/// and micro menu backgrounds, placed by the bottom anchors of `CalcSize`'s layout.
fn chrome(fdid: u32) -> Element {
    let bottom = |height: f32| HEIGHT - height;
    let divider_x = WIDTH / 2.0 + DIVIDER_ANCHOR - 24.0;
    let bg_left = 178.0 - 45.0;
    let bg_width = WIDTH - 2.0 * bg_left;
    let micro_left = divider_x + 48.0 - 20.0;
    let button_bg_right = divider_x + 20.0;
    let parts: [(&str, Coords, Rect, (&str, bool)); 11] = [
        (
            "EndCapL",
            (0.001953125, 0.3496094, 0.6992188, 0.9960938),
            (0.0, bottom(152.0), 178.0, 152.0),
            ("OVERLAY", false),
        ),
        (
            "EndCapR",
            (0.3496094, 0.001953125, 0.6992188, 0.9960938),
            (WIDTH - 178.0, bottom(152.0), 178.0, 152.0),
            ("OVERLAY", false),
        ),
        (
            "Divider2",
            (0.4042969, 0.4980469, 0.3632813, 0.5820313),
            (divider_x, bottom(112.0), 48.0, 112.0),
            ("BORDER", false),
        ),
        (
            "BG",
            (0.0, 1.0, 0.1738281, 0.3574219),
            (bg_left, bottom(94.0), bg_width, 94.0),
            ("BACKGROUND", true),
        ),
        (
            "MicroBGL",
            (0.3046875, 0.34375002, 0.359375, 0.5234375),
            (micro_left, bottom(84.0), 20.0, 84.0),
            ("BACKGROUND", false),
        ),
        (
            "MicroBGMid",
            (0.34375002, 0.36328128, 0.359375, 0.5234375),
            (micro_left + 20.0, bottom(84.0), 135.0, 84.0),
            ("BACKGROUND", true),
        ),
        (
            "MicroBGR",
            (0.36328128, 0.4023438, 0.359375, 0.5234375),
            (micro_left + 155.0, bottom(84.0), 20.0, 84.0),
            ("BACKGROUND", false),
        ),
        (
            "ButtonBGR",
            (0.36328128, 0.4023438, 0.359375, 0.5234375),
            (button_bg_right - 20.0, bottom(84.0), 20.0, 84.0),
            ("BACKGROUND", false),
        ),
        (
            "ButtonBGMid",
            (0.34375002, 0.36328128, 0.359375, 0.5234375),
            (button_bg_right - 355.0, bottom(84.0), 335.0, 84.0),
            ("BACKGROUND", true),
        ),
        (
            "ButtonBGL",
            (0.3046875, 0.34375002, 0.359375, 0.5234375),
            (button_bg_right - 375.0, bottom(84.0), 20.0, 84.0),
            ("BACKGROUND", false),
        ),
        // `_Border` TOPLEFT/TOPRIGHT of `_BG` 18 up.
        (
            "Border",
            (0.0, 1.0, 0.001953125, 0.07226563),
            (bg_left, bottom(94.0) - 18.0, bg_width, 36.0),
            ("BORDER", true),
        ),
    ];
    parts
        .into_iter()
        .flat_map(|(name, coords, rect, layer)| skin(name, fdid, coords, rect, layer))
        .collect()
}

/// OAB.xml:236-296 `LeaveFrame`, BOTTOMLEFT of MicroBGR +5: Divider3, ExitBG and the
/// 42×42 Leave button at the ExitBG's centre 5 down.
fn leave_frame(state: &VehicleBarState, fdid: u32) -> Element {
    let divider_x = WIDTH / 2.0 + DIVIDER_ANCHOR - 24.0;
    let frame_left = divider_x + 48.0 - 20.0 + 175.0 + 5.0;
    let divider3_x = frame_left - 24.0;
    let exit_x = divider3_x + 48.0 - 20.0;
    let mut out = skin(
        "Divider3",
        fdid,
        (0.1933594, 0.2871094, 0.4785156, 0.6972656),
        (divider3_x, HEIGHT - 112.0, 48.0, 112.0),
        ("BORDER", false),
    );
    out.extend(skin(
        "ExitBG",
        fdid,
        (0.3613281, 0.4980469, 0.5839844, 0.7675781),
        (exit_x, HEIGHT - 94.0, 70.0, 94.0),
        ("BACKGROUND", false),
    ));
    let (left, top) = (exit_x + 35.0 - 21.0, HEIGHT - 47.0 + 5.0 - 21.0);
    let face = if state.leave_pressed {
        (0.001953125, 0.08398438, 0.359375, 0.4414063)
    } else {
        (0.0859375, 0.1679688, 0.359375, 0.4414063)
    };
    let (l, r, t, b) = face;
    let face = format!("{l},{r},{t},{b}");
    out.extend(rsx! {
        button {
            name: {DynName(format!("{VEHICLE_BAR_FRAME}LeaveButton"))},
            width: 42.0,
            height: 42.0,
            onclick: ACTION_LEAVE,
            tooltip_text: "Leave Vehicle",
            button_default_skin: false,
            pos_type: "absolute",
            left,
            top,
            texture {
                name: {DynName(format!("{VEHICLE_BAR_FRAME}LeaveButtonNormal"))},
                width: 42.0,
                height: 42.0,
                texture_fdid: fdid,
                tex_coords: {face.as_str()},
                pos_type: "absolute",
                left: 0.0,
                top: 0.0,
            }
        }
    });
    out
}

/// A vertical `TextStatusBar` (38×92) at `left`, a child frame like Retail's so its
/// layers draw above the end caps: its 48×94 background and overlay centred on its bottom
/// and the fill rising from the bottom (OAB.xml:350-440).
fn status_bar(name: &str, value: &VehicleBarValue, left: f32, fdid: u32) -> Element {
    let fill = 92.0 * value.fraction();
    let art = (-5.0, -2.0, 48.0, 94.0);
    let mut children = skin(
        &format!("{name}Background"),
        fdid,
        (0.09765625, 0.1914063, 0.5136719, 0.6972656),
        art,
        ("BACKGROUND", false),
    );
    children.extend(rsx! {
        texture {
            name: {DynName(format!("{VEHICLE_BAR_FRAME}{name}Fill"))},
            width: 38.0,
            height: fill,
            texture_fdid: STATUS_BAR,
            vertex_color: {value.color.as_str()},
            draw_layer: "ARTWORK",
            pos_type: "absolute",
            left: 0.0,
            top: {92.0 - fill},
        }
    });
    children.extend(skin(
        &format!("{name}Overlay"),
        fdid,
        (0.001953125, 0.09570313, 0.5136719, 0.6972656),
        art,
        ("OVERLAY", false),
    ));
    rsx! {
        r#frame {
            name: {DynName(format!("{VEHICLE_BAR_FRAME}{name}"))},
            width: 38.0,
            height: 92.0,
            tooltip_text: {value.tooltip()},
            mouse_enabled: true,
            pos_type: "absolute",
            left,
            top: {HEIGHT - 92.0},
            {children}
        }
    }
}

/// `OverrideActionBarButtonTemplate` (45×45 `ActionBarButtonTemplate`): slot art, the
/// action's icon and the icon frame.
fn action_button(index: usize, button: &VehicleButton) -> Element {
    let center = WIDTH / 2.0 + BUTTON_ANCHOR.0;
    let left = center - BUTTON_SIZE / 2.0 + index as f32 * (BUTTON_SIZE + BUTTON_GAP);
    let top = HEIGHT - BUTTON_ANCHOR.1 - BUTTON_SIZE;
    let name = button_name(index);
    rsx! {
        button {
            name: {DynName(name.clone())},
            width: BUTTON_SIZE,
            height: BUTTON_SIZE,
            onclick: {format!("{ACTION_BUTTON_PREFIX}{index}")},
            tooltip_text: {button.tooltip.as_str()},
            button_default_skin: false,
            pos_type: "absolute",
            left,
            top,
            texture {
                name: {DynName(format!("{name}SlotArt"))},
                width: BUTTON_SIZE,
                height: BUTTON_SIZE,
                texture_atlas: "UI-HUD-ActionBar-IconFrame-Slot",
                draw_layer: "BACKGROUND",
                pos_type: "absolute",
                left: 0.0,
                top: 0.0,
            }
            texture {
                name: {DynName(format!("{name}Icon"))},
                width: BUTTON_SIZE,
                height: BUTTON_SIZE,
                texture_fdid: {button.icon_fdid},
                draw_layer: "BACKGROUND",
                pos_type: "absolute",
                left: 0.0,
                top: 0.0,
            }
            texture {
                name: {DynName(format!("{name}NormalTexture"))},
                width: 46.0,
                height: BUTTON_SIZE,
                texture_atlas: "UI-HUD-ActionBar-IconFrame",
                draw_layer: "ARTWORK",
                pos_type: "absolute",
                left: 0.0,
                top: 0.0,
            }
        }
    }
}

pub fn vehicle_bar_screen(ctx: &SharedContext) -> Element {
    let state = ctx
        .get::<VehicleBarState>()
        .expect("VehicleBarState must be in SharedContext");
    vehicle_bar(&state)
}

pub fn vehicle_bar(state: &VehicleBarState) -> Element {
    let fdid = state.skin.fdid();
    let hide = !state.visible;
    let mut children = chrome(fdid);
    children.extend(leave_frame(state, fdid));
    // HealthBar BOTTOMRIGHT of EndCapL -35; PowerBar BOTTOMLEFT of EndCapR +35.
    children.extend(status_bar(
        "HealthBar",
        &state.health,
        178.0 - 35.0 - 38.0,
        fdid,
    ));
    children.extend(status_bar(
        "PowerBar",
        &state.power,
        WIDTH - 178.0 + 35.0,
        fdid,
    ));
    for (index, button) in state.buttons.iter().take(MAX_BUTTONS).enumerate() {
        children.extend(action_button(index, button));
    }
    rsx! {
        r#frame {
            name: {DynName(VEHICLE_BAR_FRAME.into())},
            width: WIDTH,
            height: HEIGHT,
            hidden: hide,
            mouse_enabled: true,
            pos_type: "absolute",
            left: "50%",
            margin_left: {-WIDTH / 2.0},
            bottom: 0.0,
            {children}
        }
    }
}
