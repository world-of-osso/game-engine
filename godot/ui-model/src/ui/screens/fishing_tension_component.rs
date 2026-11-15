//! The survival fishing tension bar (game-server `docs/specs/survival-mode.md` 14, 19):
//! Retail's `TugOfWar` UI widget (`Blizzard_UIWidgets/Blizzard_UIWidgetTemplateTugOfWar.lua`
//! and `.xml`) with texture kit `genericwidgetbar` and frame texture kit `plain`, in
//! `UIWidgetPowerBarContainerFrame` (`EncounterBar`, a bottom managed frame docked
//! `BOTTOM_FRAME_CONTAINER_MARGIN` above the shown bottom action bars, and above the
//! survival needs HUD where that is in its place). The marker is the line's tension, the
//! neutral zone the window the survivor must keep it in.
//!
//! Layout (`UIWidgetTemplateTugOfWarMixin:Setup`): `BarBackgroundMiddle` centred, the
//! left and right ends on its sides, all at atlas size; without icons the track has no
//! padding and spans the middle's width. `NeutralFill` is centred on the window's centre
//! (y −0.5), as wide as the window, tinted `DARKYELLOW_FONT_COLOR`; while the marker is
//! inside it `NeutralFillGlow` covers it at alpha 0.75. The `Marker` is centred at the
//! tension; the `LeftArrow`/`RightArrow` beside it show which way it last moved
//! (`arrowXOffset` 9 of the `plain` kit). The widget is the middle's width plus both ends
//! wide and as tall as the middle.

use ui_toolkit::rsx;
use ui_toolkit::screen::SharedContext;
use ui_toolkit::widget_def::Element;

use game_engine_core::client_options_data::ExtraActionBars;

use crate::main_action_bar_component::bottom_action_bars_top;
use crate::talking_head::{BOTTOM_FRAME_CONTAINER_MARGIN, DockedFrame, dock_above};
use crate::ui::anchor::FrameName;
use crate::ui::screens::inworld_unit_frames_component::inworld_unit_frames_art::AtlasArt;

pub const FISHING_TENSION_BAR: FrameName = FrameName("UIWidgetPowerBarContainerFrame");

/// Which way the marker last moved (`LeftArrowAnim` / `RightArrowAnim`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    Left,
    Right,
}

/// A `TugOfWar` widget's values, 0..1 of its range (`minValue` 0, `maxValue` 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TugOfWar {
    /// `currentValue`: the line's tension.
    pub value: f32,
    /// `neutralZoneCenter` and `neutralZoneSize`: the window.
    pub neutral_center: f32,
    pub neutral_size: f32,
    /// The arrow shown beside the marker, if it moved within the last second.
    pub moved: Option<Moved>,
}

impl TugOfWar {
    /// `currentValue` inside the neutral zone (`inNeutralZone`).
    pub fn in_neutral_zone(&self) -> bool {
        let half = self.neutral_size / 2.0;
        (self.neutral_center - half..=self.neutral_center + half).contains(&self.value)
    }
}

/// What the tension bar shows; `shown` `None` hides it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FishingTensionState {
    pub shown: Option<TugOfWar>,
    /// The bottom action bars the bar docks above.
    pub extra_action_bars: ExtraActionBars,
    /// The survival needs HUD, docked above the bars too; the bar stacks above it where
    /// it would cover it.
    pub docked_below: Option<DockedFrame>,
}

/// UiTextureAtlas 2566 (`interface/widgets/genericwidgetbar.blp`, FDID 5334713, 256×128).
const fn kit(rect: (f32, f32, f32, f32)) -> AtlasArt {
    AtlasArt {
        fdid: 5_334_713,
        atlas: (256.0, 128.0),
        rect,
    }
}

pub const FISHING_TENSION_ART_FDIDS: [u32; 1] = [5_334_713];

/// `genericwidgetbar-background-left` (23828), `-middle` (23829), `-right` (23830).
const BACKGROUND_LEFT: AtlasArt = kit((1.0, 12.0, 1.0, 34.0));
const BACKGROUND_MIDDLE: AtlasArt = kit((14.0, 190.0, 1.0, 39.0));
const BACKGROUND_RIGHT: AtlasArt = kit((1.0, 12.0, 45.0, 78.0));
/// `genericwidgetbar-neutralfill` (25888) and `-neutralfill-glow` (25939).
const NEUTRAL_FILL: AtlasArt = kit((14.0, 27.0, 58.0, 71.0));
const NEUTRAL_FILL_GLOW: AtlasArt = kit((14.0, 30.0, 73.0, 89.0));
/// `genericwidgetbar-marker-plain` (25896).
const MARKER: AtlasArt = kit((225.0, 248.0, 1.0, 28.0));
/// `genericwidgetbar-arrow` (25894).
const ARROW: AtlasArt = kit((1.0, 8.0, 36.0, 43.0));

/// `frameTextureKitInfo.plain.arrowXOffset`.
const ARROW_X_OFFSET: f32 = 9.0;
/// `NeutralFill:SetPoint("CENTER", BarBackgroundMiddle, "LEFT", x, -0.5)`.
const NEUTRAL_FILL_Y: f32 = -0.5;
/// GlobalColor `DARKYELLOW_FONT_COLOR` (−12032 = 0xFFFFD100), the `DefaultYellow` fill.
const DARKYELLOW: &str = "1.0,0.8196,0.0,1.0";
/// `NeutralFillGlow alpha="0.75"`, `WHITE_FONT_COLOR`.
const GLOW: &str = "1.0,1.0,1.0,0.75";
const WHITE: &str = "1.0,1.0,1.0,1.0";

struct DynName(String);

/// Width and height of the widget: the middle plus the ends (no icons).
pub fn tension_bar_size() -> (f32, f32) {
    let (middle_w, middle_h) = BACKGROUND_MIDDLE.size();
    let end_w = BACKGROUND_LEFT.size().0.max(BACKGROUND_RIGHT.size().0);
    (middle_w + 2.0 * end_w, middle_h)
}

pub fn fishing_tension_screen(ctx: &SharedContext) -> Element {
    let state = ctx
        .get::<FishingTensionState>()
        .expect("FishingTensionState must be in SharedContext");
    let (width, height) = tension_bar_size();
    let parts: Element = state.shown.map(widget).unwrap_or_default();
    let bottom = dock_above(
        bottom_action_bars_top(ctx, &state.extra_action_bars) + BOTTOM_FRAME_CONTAINER_MARGIN,
        (width, height),
        state.docked_below,
    );
    rsx! {
        r#frame {
            name: FISHING_TENSION_BAR,
            width,
            height,
            hidden: {state.shown.is_none()},
            pos_type: "absolute",
            left: "50%",
            translate_x: "-50%",
            bottom,
            {parts}
        }
    }
}

/// The middle's TOPLEFT in the widget.
fn middle_origin() -> (f32, f32) {
    let (width, height) = tension_bar_size();
    let (middle_w, middle_h) = BACKGROUND_MIDDLE.size();
    ((width - middle_w) / 2.0, (height - middle_h) / 2.0)
}

/// A region of `size` whose CENTER is `offset` from the middle's LEFT (WoW y up).
fn centred_on_middle_left((x, y): (f32, f32), (width, height): (f32, f32)) -> (f32, f32, f32, f32) {
    let (left, top) = middle_origin();
    let centre_y = top + BACKGROUND_MIDDLE.size().1 / 2.0 - y;
    (
        left + x - width / 2.0,
        centre_y - height / 2.0,
        width,
        height,
    )
}

fn widget(tug: TugOfWar) -> Element {
    let (left, top) = middle_origin();
    let (middle_w, middle_h) = BACKGROUND_MIDDLE.size();
    let middle_centre_y = top + middle_h / 2.0;
    let (left_w, left_h) = BACKGROUND_LEFT.size();
    let (right_w, right_h) = BACKGROUND_RIGHT.size();
    let track = middle_w;
    let value = tug.value.clamp(0.0, 1.0);
    let centre = tug.neutral_center.clamp(0.0, 1.0);
    let size = tug.neutral_size.clamp(0.0, 1.0);
    let fill_rect = centred_on_middle_left(
        (track * centre, NEUTRAL_FILL_Y),
        (size * track, NEUTRAL_FILL.size().1),
    );
    let marker_rect = centred_on_middle_left((track * value, 0.0), MARKER.size());
    let (arrow_w, arrow_h) = ARROW.size();
    let arrow_y = marker_rect.1 + marker_rect.3 / 2.0 - arrow_h / 2.0;
    let left_arrow = (
        marker_rect.0 + ARROW_X_OFFSET - arrow_w,
        arrow_y,
        arrow_w,
        arrow_h,
    );
    let right_arrow = (
        marker_rect.0 + marker_rect.2 - ARROW_X_OFFSET,
        arrow_y,
        arrow_w,
        arrow_h,
    );
    let glow = tug.in_neutral_zone() && size > 0.0;
    [
        texture(
            "BarBackgroundLeft",
            &BACKGROUND_LEFT,
            (
                left - left_w,
                middle_centre_y - left_h / 2.0,
                left_w,
                left_h,
            ),
            false,
            WHITE,
        ),
        texture(
            "BarBackgroundMiddle",
            &BACKGROUND_MIDDLE,
            (left, top, middle_w, middle_h),
            false,
            WHITE,
        ),
        texture(
            "BarBackgroundRight",
            &BACKGROUND_RIGHT,
            (
                left + middle_w,
                middle_centre_y - right_h / 2.0,
                right_w,
                right_h,
            ),
            false,
            WHITE,
        ),
        texture("NeutralFill", &NEUTRAL_FILL, fill_rect, false, DARKYELLOW),
        if glow {
            texture(
                "NeutralFillGlow",
                &NEUTRAL_FILL_GLOW,
                fill_rect,
                false,
                GLOW,
            )
        } else {
            Vec::new()
        },
        texture("Marker", &MARKER, marker_rect, false, WHITE),
        if tug.moved == Some(Moved::Left) {
            texture("LeftArrow", &ARROW, left_arrow, false, WHITE)
        } else {
            Vec::new()
        },
        // `<TexCoords left="1" right="0"/>`.
        if tug.moved == Some(Moved::Right) {
            texture("RightArrow", &ARROW, right_arrow, true, WHITE)
        } else {
            Vec::new()
        },
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn tex_coords(art: &AtlasArt, mirrored: bool) -> String {
    let (left, right, top, bottom) = art.rect;
    let (width, height) = art.atlas;
    let (left, right) = if mirrored {
        (right, left)
    } else {
        (left, right)
    };
    format!(
        "{},{},{},{}",
        left / width,
        right / width,
        top / height,
        bottom / height
    )
}

fn texture(
    key: &str,
    art: &AtlasArt,
    (x, y, width, height): (f32, f32, f32, f32),
    mirrored: bool,
    color: &str,
) -> Element {
    let coords = tex_coords(art, mirrored);
    let name = format!("UIWidgetTemplateTugOfWar{key}");
    rsx! {
        texture {
            name: {DynName(name)},
            width,
            height,
            hidden: {width <= 0.0 || height <= 0.0},
            texture_fdid: {art.fdid},
            tex_coords: {coords.as_str()},
            vertex_color: color,
            pos_type: "absolute",
            pos_x: x,
            pos_y: y,
        }
    }
}
