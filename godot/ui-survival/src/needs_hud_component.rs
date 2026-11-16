//! Survival needs HUD (game-server `docs/specs/survival-mode.md` section 19 "Needs HUD"):
//! a compact frame bottom-centred above the action bars, where the active HUD preset
//! puts it (`HudLayout::survival_needs`); HUD Edit Mode moves it. Bottom row, left to right: heartbeat,
//! hunger, thirst and warmth rings, waterskin; top row: timed comforts centred over the
//! rings; each element's value label under it. Layout and behaviour follow the Gnomnom
//! addon; the art is Retail icons and this project's own (never the addon's images).
//!
//! Icons are round: each FileDataID icon declares the `TempPortraitAlphaMask` circle
//! ([`IconMask::Circle`]). The rings' bronze frames and radial fills, the
//! waterskin's level and the beating heart are native shader overlays the extension attaches to the named frames
//! ([`overlay_frames`]); they change only when a shown value changes.

use game_engine_ui_model::hud_layout::{ABOVE_BOTTOM_STACK, HudAnchor, hud_layout};
use game_engine_ui_model::icon_mask::IconMask;
use game_engine_ui_model::survival_needs_hud::{
    COMFORT_PX, HEART_PX, NeedRing, RING_PX, SurvivalNeedsHud, WATERSKIN_PX, comfort_label,
};
use ui_toolkit::rsx;
use ui_toolkit::screen::SharedContext;
use ui_toolkit::widget_def::Element;
use ui_toolkit::widgets::font_string::FontColor;

pub const SURVIVAL_NEEDS_FRAME: &str = "SurvivalNeedsFrame";
pub const HEART_FRAME: &str = "SurvivalNeedsHeart";
pub const WATERSKIN_FRAME: &str = "SurvivalNeedsWaterskin";
/// Click action of the waterskin: drink, or fill at open water.
pub const WATERSKIN_ACTION: &str = "survival_waterskin";
pub const MAX_COMFORTS: usize = 4;

/// Space between elements of a row, between the rows, and above a label.
const GAP: f32 = 10.0;
const ROW_GAP: f32 = 6.0;
const LABEL_GAP: f32 = 2.0;
const LABEL_H: f32 = 18.0;
const COMFORT_LABEL_H: f32 = 14.0;
/// Inner disc of a ring, as a fraction of its size: the icon fills it.
pub const ICON_FRACTION: f32 = 0.56;
/// The waterskin is a round icon in a thin bronze rim, as large as the slot allows.
pub const WATERSKIN_ICON_FRACTION: f32 = 0.84;
/// Retail icons' authored border trimmed off before the round mask (`SetTexCoord(0.08,
/// 0.92, 0.08, 0.92)`, as Retail aura buttons do).
const ICON_TRIM: &str = "0.08,0.92,0.08,0.92";

pub const WIDTH: f32 = HEART_PX + 3.0 * RING_PX + WATERSKIN_PX + 4.0 * GAP;
const COMFORT_ROW_H: f32 = COMFORT_PX + LABEL_GAP + COMFORT_LABEL_H;
const RING_ROW_Y: f32 = COMFORT_ROW_H + ROW_GAP;
pub const HEIGHT: f32 = RING_ROW_Y + RING_PX + LABEL_GAP + LABEL_H;

/// Retail icons by listfile name (spec 19 "Art", look UNVERIFIED): `inv_misc_bowl_01`,
/// `spell_fire_fire`, `inv_drink_waterskin_01`. The drop and the heart are own art.
const HUNGER_ICON: u32 = 133_748;
const WARMTH_ICON: u32 = 135_805;
const WATERSKIN_ICON: u32 = 132_820;
pub const DROP_ICON: &str = "res://ui/survival/drop.png";
pub const HEART_ART: &str = "res://ui/survival/heart.png";

struct DynName(String);

pub fn ring_frame(ring: NeedRing) -> String {
    format!("SurvivalNeeds{}", ring.title())
}

pub fn comfort_frame(index: usize) -> String {
    format!("SurvivalNeedsComfort{}", index + 1)
}

/// Frames the extension draws a shader overlay on: the rings, the waterskin, the heart
/// and the comforts.
pub fn overlay_frames() -> Vec<String> {
    let mut frames: Vec<String> = NeedRing::ALL.iter().map(|&ring| ring_frame(ring)).collect();
    frames.push(WATERSKIN_FRAME.into());
    frames.push(HEART_FRAME.into());
    frames.extend((0..MAX_COMFORTS).map(comfort_frame));
    frames
}

/// Left edge of the `index`th element of the bottom row.
fn row_x(index: usize) -> f32 {
    let widths = [HEART_PX, RING_PX, RING_PX, RING_PX, WATERSKIN_PX];
    widths[..index].iter().map(|width| width + GAP).sum()
}

/// Whether the vehicle bar (`OverrideActionBar`) shows: it stands in for the action bars,
/// so the needs HUD and the conditions row over it dock above it as they do above them
/// (Retail moves the frames it manages above `OverrideActionBar` while it shows).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct VehicleBarDock(pub bool);

/// The needs HUD's place: the preset's (`HudLayout::survival_needs`), or the same distance
/// above the vehicle bar while it shows. HUD Edit Mode's saved place overrides either.
pub fn needs_anchor(ctx: &SharedContext) -> HudAnchor {
    let preset = hud_layout(ctx).survival_needs;
    match ctx.get::<VehicleBarDock>() {
        Some(VehicleBarDock(true)) => above_vehicle_bar(&preset),
        _ => preset,
    }
}

/// `needs` moved to stand `ABOVE_BOTTOM_STACK` over the vehicle bar's art.
pub fn above_vehicle_bar(needs: &HudAnchor) -> HudAnchor {
    HudAnchor {
        y: crate::vehicle_bar_component::TOP_UNDER_CENTRE + ABOVE_BOTTOM_STACK,
        ..*needs
    }
}

pub fn survival_needs_hud_screen(ctx: &SharedContext) -> Element {
    let hud = ctx
        .get::<SurvivalNeedsHud>()
        .expect("SurvivalNeedsHud must be in SharedContext");
    survival_needs_hud(&hud, &needs_anchor(ctx))
}

pub fn survival_needs_hud(hud: &SurvivalNeedsHud, anchor: &HudAnchor) -> Element {
    let at = anchor.place((WIDTH, HEIGHT));
    let hidden = !hud.visible();
    let rings: Element = NeedRing::ALL
        .iter()
        .enumerate()
        .flat_map(|(index, &ring)| ring_element(hud, ring, row_x(index + 1)))
        .collect();
    rsx! {
        r#frame {
            name: {DynName(SURVIVAL_NEEDS_FRAME.into())},
            width: WIDTH,
            height: HEIGHT,
            hidden,
            pos_type: "absolute",
            left: {at.left.as_str()},
            right: {at.right.as_str()},
            top: {at.top.as_str()},
            bottom: {at.bottom.as_str()},
            margin_left: {at.margin_left},
            margin_top: {at.margin_top},
            {comforts(hud)}
            {heart(hud)}
            {rings}
            {waterskin(hud)}
        }
    }
}

fn label(
    name: String,
    text: &str,
    color: [f32; 4],
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> Element {
    let [r, g, b, a] = color;
    rsx! {
        fontstring {
            name: {DynName(name)},
            width,
            height,
            text,
            font_object: "GameFontHighlightMed2",
            outline: "OUTLINE",
            font_color: {FontColor::new(r, g, b, a)},
            justify_h: "CENTER",
            pos_type: "absolute",
            pos_x: x,
            pos_y: y,
        }
    }
}

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const LABEL_Y: f32 = RING_ROW_Y + RING_PX + LABEL_GAP;
/// Labels are wider than their element so `67.9kg` and `36.6°` fit.
const LABEL_W: f32 = RING_PX + GAP;

fn heart(hud: &SurvivalNeedsHud) -> Element {
    let bpm = hud
        .heart_bpm()
        .map_or_else(String::new, |bpm| bpm.to_string());
    let x = row_x(0);
    let y = RING_ROW_Y + (RING_PX - HEART_PX) / 2.0;
    let frame = rsx! {
        r#frame {
            name: {DynName(HEART_FRAME.into())},
            width: HEART_PX,
            height: HEART_PX,
            pos_type: "absolute",
            pos_x: x,
            pos_y: y,
        }
    };
    let text = label(
        format!("{HEART_FRAME}Label"),
        &bpm,
        WHITE,
        x + (HEART_PX - LABEL_W) / 2.0,
        LABEL_Y,
        LABEL_W,
        LABEL_H,
    );
    frame.into_iter().chain(text).collect()
}

fn icon_rect(size: f32, fraction: f32) -> (f32, f32) {
    let icon = (size * fraction).round();
    (icon, (size - icon) / 2.0)
}

fn ring_icon(ring: NeedRing, name: String, size: f32) -> Element {
    let (icon, inset) = icon_rect(size, ICON_FRACTION);
    match ring {
        NeedRing::Thirst => rsx! {
            texture {
                name: {DynName(name)},
                width: icon,
                height: icon,
                texture_file: DROP_ICON,
                pos_type: "absolute",
                pos_x: inset,
                pos_y: inset,
            }
        },
        NeedRing::Hunger | NeedRing::Warmth => {
            let fdid = if ring == NeedRing::Hunger {
                HUNGER_ICON
            } else {
                WARMTH_ICON
            };
            rsx! {
                texture {
                    name: {DynName(name)},
                    width: icon,
                    height: icon,
                    texture_fdid: fdid,
                    tex_coords: ICON_TRIM,
                    mask: IconMask::Circle,
                    pos_type: "absolute",
                    pos_x: inset,
                    pos_y: inset,
                }
            }
        }
    }
}

fn ring_element(hud: &SurvivalNeedsHud, ring: NeedRing, x: f32) -> Element {
    let name = ring_frame(ring);
    let view = hud.ring(ring);
    let (text, color, title, tooltip) = view.as_ref().map_or(
        (String::new(), WHITE, String::new(), String::new()),
        |view| {
            (
                view.label.clone(),
                view.label_color,
                view.tooltip_title.clone(),
                view.tooltip_text.clone(),
            )
        },
    );
    let icon = ring_icon(ring, format!("{name}Icon"), RING_PX);
    let frame = rsx! {
        button {
            name: {DynName(name.clone())},
            width: RING_PX,
            height: RING_PX,
            pos_type: "absolute",
            pos_x: x,
            pos_y: RING_ROW_Y,
            button_default_skin: false,
            tooltip_title: {title.as_str()},
            tooltip_text: {tooltip.as_str()},
            tooltip_anchor: "ANCHOR_TOP",
            {icon}
        }
    };
    let text = label(
        format!("{name}Label"),
        &text,
        color,
        x + (RING_PX - LABEL_W) / 2.0,
        LABEL_Y,
        LABEL_W,
        LABEL_H,
    );
    frame.into_iter().chain(text).collect()
}

fn waterskin(hud: &SurvivalNeedsHud) -> Element {
    let (_, empty) = hud.waterskin();
    let (title, tooltip) = hud.waterskin_tooltip();
    let (icon, inset) = icon_rect(WATERSKIN_PX, WATERSKIN_ICON_FRACTION);
    let x = row_x(4);
    let y = RING_ROW_Y + (RING_PX - WATERSKIN_PX) / 2.0;
    rsx! {
        button {
            name: {DynName(WATERSKIN_FRAME.into())},
            width: WATERSKIN_PX,
            height: WATERSKIN_PX,
            pos_type: "absolute",
            pos_x: x,
            pos_y: y,
            button_default_skin: false,
            onclick: WATERSKIN_ACTION,
            tooltip_title: {title.as_str()},
            tooltip_text: {tooltip.as_str()},
            tooltip_anchor: "ANCHOR_TOP",
            texture {
                name: {DynName(format!("{WATERSKIN_FRAME}Icon"))},
                width: icon,
                height: icon,
                texture_fdid: WATERSKIN_ICON,
                tex_coords: ICON_TRIM,
                mask: IconMask::Circle,
                desaturated: empty,
                pos_type: "absolute",
                pos_x: inset,
                pos_y: inset,
            }
        }
    }
}

/// The comforts row, centred over the rings; hidden while none is active.
fn comforts(hud: &SurvivalNeedsHud) -> Element {
    let shown = hud.comforts.len().min(MAX_COMFORTS);
    let row_w = shown as f32 * COMFORT_PX + shown.saturating_sub(1) as f32 * GAP;
    let rings_centre = row_x(1) + (3.0 * RING_PX + 2.0 * GAP) / 2.0;
    let start = rings_centre - row_w / 2.0;
    (0..MAX_COMFORTS)
        .flat_map(|index| {
            let comfort = hud.comforts.get(index);
            let name = comfort_frame(index);
            let x = start + index as f32 * (COMFORT_PX + GAP);
            let (icon, inset) = icon_rect(COMFORT_PX, ICON_FRACTION);
            let fdid = comfort.map_or(0, |comfort| comfort.icon_fdid);
            let hidden = comfort.is_none();
            let title = comfort.map_or("", |comfort| comfort.name.as_str());
            let tooltip = comfort.map_or_else(String::new, |comfort| {
                format!(
                    "{}\n{} left",
                    comfort.effect,
                    comfort_label(comfort.remaining_secs)
                )
            });
            let text =
                comfort.map_or_else(String::new, |comfort| comfort_label(comfort.remaining_secs));
            let frame = rsx! {
                button {
                    name: {DynName(name.clone())},
                    width: COMFORT_PX,
                    height: COMFORT_PX,
                    hidden,
                    pos_type: "absolute",
                    pos_x: x,
                    pos_y: 0.0,
                    button_default_skin: false,
                    tooltip_title: title,
                    tooltip_text: {tooltip.as_str()},
                    tooltip_anchor: "ANCHOR_TOP",
                    texture {
                        name: {DynName(format!("{name}Icon"))},
                        width: icon,
                        height: icon,
                        texture_fdid: fdid,
                        tex_coords: ICON_TRIM,
                        mask: IconMask::Circle,
                        pos_type: "absolute",
                        pos_x: inset,
                        pos_y: inset,
                    }
                }
            };
            let label_x = x + (COMFORT_PX - LABEL_W) / 2.0;
            let mut text = label(
                format!("{name}Label"),
                &text,
                WHITE,
                label_x,
                COMFORT_PX + LABEL_GAP,
                LABEL_W,
                COMFORT_LABEL_H,
            );
            if hidden {
                text.clear();
            }
            frame.into_iter().chain(text).collect::<Vec<_>>()
        })
        .collect()
}
