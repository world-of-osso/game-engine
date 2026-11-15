//! Retail `TalkingHeadFrame` (Blizzard_FrameXML/TalkingHeadUI.xml and .lua): a speaker's
//! portrait model, name and line over the text background, faded and glowing in
//! (`FadeinFrames`) and faded out (`Close`, `FadeoutFrames`). The frame is bottom-managed:
//! it docks `BOTTOM_FRAME_CONTAINER_MARGIN` above the shown bottom action bars
//! (`FramePositionDelegate:ManageBottomFrameContainer`, UIParentPanelManager.lua:797-811).
//! A line closes after its duration (`TALKINGHEAD_CLOSE`), and at once on its close button
//! or a right click (`CloseImmediately`, `OnClick` with `RightButtonUp`).
//!
//! The lines come from game systems (a survival world's radio, quest and dungeon talking
//! heads); the host draws the speaker's model into [`MODEL_FRAME`] and plays its talk
//! animation while the line is shown.

use game_engine_core::client_options_data::ExtraActionBars;
use ui_toolkit::rsx;
use ui_toolkit::screen::SharedContext;
use ui_toolkit::widget_def::Element;
use ui_toolkit::widgets::font_string::{FontColor, GameFont};

use crate::main_action_bar_component::bottom_action_bars_top;
use crate::ui::screens::quest_art::wrapped_text_height;
use crate::ui::strata::FrameStrata;

/// `TalkingHeadFrame`, 570×155.
pub const FRAME: &str = "TalkingHeadFrame";
/// `MainFrame.Model`, the `PlayerModel` the host draws the speaker into.
pub const MODEL_FRAME: &str = "TalkingHeadFrameModel";
/// The close button.
pub const CLOSE_ACTION: &str = "talking_head:close";
/// A click on the frame: only a right click closes it (`RegisterForClicks("RightButtonUp")`).
pub const FRAME_CLICK_ACTION: &str = "talking_head:frame";

const WIDTH: f32 = 570.0;
const HEIGHT: f32 = 155.0;
/// `BOTTOM_FRAME_CONTAINER_MARGIN` (Mainline/UIParentPanelManagerOverrides.lua:3).
pub const BOTTOM_FRAME_CONTAINER_MARGIN: f32 = 15.0;
/// `MainFrame.Model`: 115×115 at TOPLEFT (21, -21); `PortraitBg` fills it.
pub const MODEL_RECT: (f32, f32, f32, f32) = (21.0, 21.0, 115.0, 115.0);
/// `PortraitFrame.Portrait` (`TalkingHeads-Alliance-PortraitFrame`, 143×143) at TOPLEFT (5, -6).
const PORTRAIT_RECT: (f32, f32, f32, f32) = (5.0, 6.0, 143.0, 143.0);
/// `NameFrame.Name`: TOPLEFT on the portrait's TOPRIGHT (2, -19) (`OnLoad`), RIGHT at -42.
const NAME_LEFT: f32 = PORTRAIT_RECT.0 + PORTRAIT_RECT.2 + 2.0;
const NAME_TOP: f32 = PORTRAIT_RECT.1 + 19.0;
const TEXT_RIGHT_INSET: f32 = 42.0;
/// `Fancy22Font`: Morpheus 22.
const NAME_SIZE: f32 = 22.0;
/// `TextFrame.Text`: TOPLEFT on the name's BOTTOMLEFT (0, -3), BOTTOMRIGHT (-42, 12).
const TEXT_TOP: f32 = NAME_TOP + NAME_SIZE + 3.0;
const TEXT_BOTTOM_INSET: f32 = 12.0;
const TEXT_WIDTH: f32 = WIDTH - TEXT_RIGHT_INSET - NAME_LEFT;
const TEXT_HEIGHT: f32 = HEIGHT - TEXT_BOTTOM_INSET - TEXT_TOP;
/// `GameFontHighlightLarge` (`SystemFont_Shadow_Large`: Friz Quadrata 16, black shadow 1,-1),
/// shrunk by `AutoScalingFontStringMixin` to fit, to its `minLineHeight` 12 at least.
const TEXT_SIZE: f32 = 16.0;
const TEXT_MIN_SIZE: f32 = 12.0;
/// `UIPanelCloseButtonNoScripts` 24×24 at TOPRIGHT (-12, -12), frameLevel 510.
const CLOSE_SIZE: f32 = 24.0;
const CLOSE_INSET: f32 = 12.0;

/// `talkingHeadDefaultAtlases`: a line without a texture kit. UiTextureAtlas 604
/// (`interface/talkingheads/talkingheads`, FileDataID 1111217) members 4450 (a dark
/// rounded panel), 4451 and 4449.
const TEXT_BACKGROUND: &str = "TalkingHeads-TextBackground";
const PORTRAIT_FRAME: &str = "TalkingHeads-Alliance-PortraitFrame";
const PORTRAIT_BG: &str = "TalkingHeads-PortraitBg";
const SHEEN: &str = "TalkingHeads-Glow-Sheen";
const TEXT_SHEEN: &str = "TalkingHeads-Glow-TextSheen";
const TOP_BAR: &str = "TalkingHeads-Glow-TopBarGlow";
const SIDE_BAR: &str = "TalkingHeads-Glow-SideBarGlow";

/// Alpha `Reset` gives every animated region (TalkingHeadUI.lua:96-109).
const RESET_ALPHA: f32 = 0.01;
/// The fade-in's last animation ends (`TextSheen` 0.75 + 0.5 + 0.5 s); from then on the
/// frame stands still.
const FADE_IN_SECS: f32 = 1.75;
/// Every `Close` animation lasts 1 s.
const CLOSE_SECS: f32 = 1.0;

/// One line a talking head says.
#[derive(Clone, Debug, PartialEq)]
pub struct TalkingHeadLine {
    pub name: String,
    pub text: String,
    /// The speaker's `CreatureDisplayInfo`.
    pub display_id: u32,
    /// Seconds before it closes on its own.
    pub duration: f32,
    pub texture_kit: TextureKit,
}

/// The line's texture kit (`C_TalkingHead.GetCurrentLineInfo` `textureKit`): its frame art
/// and colours (`TalkingHeadFrameMixin:PlayCurrent`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextureKit {
    /// No kit: `talkingHeadDefaultAtlases`, gold name, white shadowed text.
    #[default]
    Normal,
    /// The faction parchments: UiTextureAtlas 604 members 7751/4451 (Alliance), 7752/7750
    /// (Horde), 7802/7801 (Neutral); dark name, black text, no shadow.
    Alliance,
    Horde,
    Neutral,
}

impl TextureKit {
    fn kit(self) -> Option<&'static str> {
        match self {
            Self::Normal => None,
            Self::Alliance => Some("TalkingHeads-Alliance"),
            Self::Horde => Some("TalkingHeads-Horde"),
            Self::Neutral => Some("TalkingHeads-Neutral"),
        }
    }

    /// `%s-TextBackground` (`talkingHeadTextureKitRegionFormatStrings`).
    pub fn text_background(self) -> String {
        self.kit().map_or(TEXT_BACKGROUND.into(), |kit| {
            format!("{kit}-TextBackground")
        })
    }

    /// `%s-PortraitFrame`.
    pub fn portrait_frame(self) -> String {
        self.kit()
            .map_or(PORTRAIT_FRAME.into(), |kit| format!("{kit}-PortraitFrame"))
    }

    /// No faction kit has a `%s-PortraitBg` member, so every one keeps the default.
    pub fn portrait_bg(self) -> &'static str {
        PORTRAIT_BG
    }

    /// `talkingHeadFontColor`: name and text RGB, and the shadow's alpha.
    pub fn colors(self) -> ([f32; 3], [f32; 3], f32) {
        match self {
            Self::Normal => ([1.0, 0.82, 0.02], [1.0, 1.0, 1.0], 1.0),
            Self::Alliance => ([0.02, 0.17, 0.33], [0.0, 0.0, 0.0], 0.0),
            Self::Horde => ([0.28, 0.02, 0.02], [0.0, 0.0, 0.0], 0.0),
            Self::Neutral => ([0.33, 0.16, 0.02], [0.0, 0.0, 0.0], 0.0),
        }
    }
}

/// The playing talking head.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TalkingHead {
    line: Option<TalkingHeadLine>,
    /// Seconds since the line began (`PlayCurrent`).
    age: f32,
    /// Seconds since it began fading out (`FadeoutFrames`).
    closing: Option<f32>,
}

impl TalkingHead {
    /// `PlayCurrent` of a new talking head: reset and fade in.
    pub fn play(&mut self, line: TalkingHeadLine) {
        *self = Self {
            line: Some(line),
            age: 0.0,
            closing: None,
        };
    }

    pub fn line(&self) -> Option<&TalkingHeadLine> {
        self.line.as_ref()
    }

    /// Fading out, or gone.
    pub fn is_closing(&self) -> bool {
        self.closing.is_some()
    }

    /// `Close` without a voice line: fade out over a second.
    pub fn close(&mut self) {
        if self.line.is_some() && self.closing.is_none() {
            self.closing = Some(0.0);
        }
    }

    /// `CloseImmediately`.
    pub fn close_immediately(&mut self) {
        *self = Self::default();
    }

    /// Advance `delta` seconds: the line closes when its duration ends and is gone a
    /// second later.
    pub fn advance(&mut self, delta: f32) {
        let Some(line) = &self.line else {
            return;
        };
        let delta = delta.max(0.0);
        self.age += delta;
        let ended = self.age >= line.duration;
        match self.closing.as_mut() {
            Some(closing) => {
                *closing += delta;
                if *closing >= CLOSE_SECS {
                    self.close_immediately();
                }
            }
            None if ended => self.closing = Some(0.0),
            None => {}
        }
    }

    /// What the frame shows now. It stops changing once the fade-in ended until the line
    /// closes, so an unchanged frame is not rebuilt.
    pub fn view(&self, extra_action_bars: ExtraActionBars) -> TalkingHeadView {
        let Some(line) = &self.line else {
            // Hidden, the text keeps a font size: the projection refuses a 0 one.
            return TalkingHeadView {
                extra_action_bars,
                text_size: TEXT_SIZE,
                ..TalkingHeadView::default()
            };
        };
        let t = self.age.min(FADE_IN_SECS);
        let fade_out = self
            .closing
            .map(|closing| 1.0 - (closing / CLOSE_SECS).min(1.0));
        let closable = |faded_in: f32| fade_out.unwrap_or(faded_in);
        let side_alpha_until =
            |fade_out_at: f32| fades(t, &[(0.35, 0.25, 0.0, 0.7), (fade_out_at, 0.25, 0.7, 0.0)]);
        let side_bar = |fade_out_at: f32| Glow {
            alpha: side_alpha_until(fade_out_at),
            scale_x: 1.0,
            scale_y: tween(t, 0.35, 0.7, 0.5, 1.6),
            down: tween(t, 0.35, 0.8, 0.0, 10.0),
        };
        TalkingHeadView {
            shown: true,
            name: line.name.clone(),
            text: line.text.clone(),
            text_size: fitting_text_size(&line.text),
            extra_action_bars,
            texture_kit: line.texture_kit,
            docked_below: None,
            text_background: closable(fades(t, &[(0.4, 0.75, 0.0, 1.0)])),
            portrait: closable(fades(t, &[(0.0, 0.75, 0.0, 1.0)])),
            model: closable(fades(t, &[(0.0, 0.75, 0.0, 1.0)])),
            name_alpha: closable(fades(t, &[(0.5, 0.25, 0.0, 1.0)])),
            text_alpha: closable(fades(t, &[(0.75, 0.25, 0.0, 1.0)])),
            close_button: closable(fades(t, &[(0.75, 0.75, 0.0, 1.0)])),
            sheen: Glow {
                alpha: fades(t, &[(0.5, 0.5, 0.0, 0.7), (1.0, 0.5, 0.7, 0.0)]),
                scale_x: tween(t, 0.5, 0.25, 0.25, 1.0),
                scale_y: 1.0,
                down: 0.0,
            },
            text_sheen: Glow {
                alpha: fades(t, &[(0.75, 0.5, 0.0, 0.7), (1.25, 0.5, 0.7, 0.0)]),
                scale_x: tween(t, 0.75, 0.25, 0.25, 1.0),
                scale_y: 1.0,
                down: 0.0,
            },
            top_bar: Glow {
                alpha: fades(t, &[(0.15, 0.25, 0.0, 0.7), (0.4, 0.5, 0.7, 0.0)]),
                scale_x: tween(t, 0.15, 0.25, 0.25, 1.5),
                scale_y: 1.0,
                down: 0.0,
            },
            left_bar: side_bar(0.85),
            right_bar: side_bar(0.95),
        }
    }
}

/// The value of `Alpha` animations played in order on one region at `t` seconds: each
/// `(start delay, duration, from, to)` runs linearly and holds its end value until the
/// next starts; before the first the region keeps its reset alpha.
fn fades(t: f32, animations: &[(f32, f32, f32, f32)]) -> f32 {
    let mut alpha = RESET_ALPHA;
    for &(delay, duration, from, to) in animations {
        if t < delay {
            break;
        }
        alpha = tween(t, delay, duration, from, to);
    }
    alpha
}

/// A linear animation from `from` to `to` over `duration` seconds after `delay`, at `t`;
/// its start value before, its end value after.
fn tween(t: f32, delay: f32, duration: f32, from: f32, to: f32) -> f32 {
    let progress = ((t - delay) / duration).clamp(0.0, 1.0);
    from + (to - from) * progress
}

/// `AutoScalingFontStringMixin`: the largest whole size from 16 down to 12 whose wrapped
/// lines fit the text box.
fn fitting_text_size(text: &str) -> f32 {
    let mut size = TEXT_SIZE;
    while size > TEXT_MIN_SIZE && wrapped_text_height(text, TEXT_WIDTH, size) > TEXT_HEIGHT {
        size -= 1.0;
    }
    size
}

/// An additive glow's animated alpha, scale and downward translation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glow {
    pub alpha: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub down: f32,
}

/// Another frame docked above the bottom action bars (the survival needs HUD), in
/// `UIParent` units from the screen's bottom centre.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DockedFrame {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
}

/// The frame as drawn at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TalkingHeadView {
    pub shown: bool,
    pub name: String,
    pub text: String,
    pub text_size: f32,
    /// The bottom action bars the frame docks above.
    pub extra_action_bars: ExtraActionBars,
    pub texture_kit: TextureKit,
    /// A frame docked above the bars too; the talking head stacks above it where it
    /// would cover it.
    pub docked_below: Option<DockedFrame>,
    pub text_background: f32,
    pub portrait: f32,
    /// `MainFrame.Model` and its `PortraitBg`.
    pub model: f32,
    pub name_alpha: f32,
    pub text_alpha: f32,
    pub close_button: f32,
    pub sheen: Glow,
    pub text_sheen: Glow,
    pub top_bar: Glow,
    pub left_bar: Glow,
    pub right_bar: Glow,
}

/// The bottom above `UIParent`'s of a bottom-centred managed frame of `width` × `height`:
/// `bars_dock`, or above `below` when the frame there would cover it, as
/// `UIParentBottomManagedFrameContainer` stacks its frames (the gap is
/// `BOTTOM_FRAME_CONTAINER_MARGIN` again).
pub fn dock_above(bars_dock: f32, (width, height): (f32, f32), below: Option<DockedFrame>) -> f32 {
    below
        .filter(|frame| frame.left < width / 2.0 && frame.right > -width / 2.0)
        .filter(|frame| frame.bottom < bars_dock + height && frame.top > bars_dock)
        .map_or(bars_dock, |frame| {
            bars_dock.max(frame.top + BOTTOM_FRAME_CONTAINER_MARGIN)
        })
}

fn dock_bottom(bars_dock: f32, below: Option<DockedFrame>) -> f32 {
    dock_above(bars_dock, (WIDTH, HEIGHT), below)
}

struct DynName(String);

impl std::fmt::Display for DynName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub fn talking_head_screen(ctx: &SharedContext) -> Element {
    let view = ctx
        .get::<TalkingHeadView>()
        .expect("TalkingHeadView in SharedContext");
    let bottom = dock_bottom(
        bottom_action_bars_top(ctx, &view.extra_action_bars) + BOTTOM_FRAME_CONTAINER_MARGIN,
        view.docked_below,
    );
    let hidden = !view.shown;
    let mut children = Element::new();
    let kit = view.texture_kit;
    children.extend(texture(
        "TalkingHeadFrameTextBackground",
        &kit.text_background(),
        (0.0, 0.0, WIDTH, HEIGHT),
        view.text_background,
        "BLEND",
        "BACKGROUND",
    ));
    let (model_x, model_y, model_w, model_h) = MODEL_RECT;
    children.extend(texture(
        "TalkingHeadFrameModelPortraitBg",
        kit.portrait_bg(),
        MODEL_RECT,
        view.model,
        "BLEND",
        "BACKGROUND",
    ));
    children.extend(rsx! {
        r#frame {
            name: {DynName(MODEL_FRAME.into())},
            width: model_w,
            height: model_h,
            alpha: {view.model},
            mouse_enabled: false,
            frame_level_offset: 1.0,
            pos_type: "absolute",
            left: model_x,
            top: model_y,
        }
    });
    children.extend(portrait_frame(view.portrait, kit));
    children.extend(name_and_text(view));
    children.extend(sheens(view));
    children.extend(glows(view));
    children.extend(close_button(view.close_button));
    rsx! {
        r#frame {
            name: {DynName(FRAME.into())},
            width: WIDTH,
            height: HEIGHT,
            hidden,
            strata: FrameStrata::High,
            onclick: FRAME_CLICK_ACTION,
            pos_type: "absolute",
            left: "50%",
            margin_left: {-WIDTH / 2.0},
            bottom,
            {children}
        }
    }
}

fn texture(
    name: &str,
    atlas: &str,
    (left, top, width, height): (f32, f32, f32, f32),
    alpha: f32,
    blend_mode: &str,
    draw_layer: &str,
) -> Element {
    rsx! {
        texture {
            name: {DynName(name.into())},
            width,
            height,
            texture_atlas: atlas,
            alpha,
            blend_mode,
            draw_layer,
            pos_type: "absolute",
            left,
            top,
        }
    }
}

/// `PortraitFrame` sits above the model's level, so the ring covers the model's edge.
fn portrait_frame(alpha: f32, kit: TextureKit) -> Element {
    let ring = texture(
        "TalkingHeadFramePortrait",
        &kit.portrait_frame(),
        PORTRAIT_RECT,
        alpha,
        "BLEND",
        "OVERLAY",
    );
    rsx! {
        r#frame {
            name: {DynName("TalkingHeadFramePortraitFrame".into())},
            width: WIDTH,
            height: HEIGHT,
            mouse_enabled: false,
            frame_level_offset: 2.0,
            pos_type: "absolute",
            left: 0.0,
            top: 0.0,
            {ring}
        }
    }
}

fn name_and_text(view: &TalkingHeadView) -> Element {
    let ([r, g, b], text_rgb, shadow_alpha) = view.texture_kit.colors();
    let name_color = FontColor::new(r, g, b, view.name_alpha);
    let [r, g, b] = text_rgb;
    let text_color = FontColor::new(r, g, b, view.text_alpha);
    // The text's black shadow (none on the parchments) fades with it.
    let shadow = FontColor::new(0.0, 0.0, 0.0, view.text_alpha * shadow_alpha).to_string();
    let mut elements = rsx! {
        fontstring {
            name: {DynName("TalkingHeadFrameName".into())},
            text: {view.name.as_str()},
            font: GameFont::Morpheus,
            font_size: NAME_SIZE,
            font_color: name_color,
            justify_h: "LEFT",
            width: TEXT_WIDTH,
            height: NAME_SIZE,
            mouse_enabled: false,
            frame_level_offset: 2.0,
            pos_type: "absolute",
            left: NAME_LEFT,
            top: NAME_TOP,
        }
    };
    elements.extend(rsx! {
        fontstring {
            name: {DynName("TalkingHeadFrameText".into())},
            text: {view.text.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: {view.text_size},
            font_color: text_color,
            shadow_color: {shadow.as_str()},
            shadow_offset: "1,-1",
            justify_h: "LEFT",
            justify_v: "TOP",
            word_wrap: true,
            width: TEXT_WIDTH,
            height: TEXT_HEIGHT,
            mouse_enabled: false,
            frame_level_offset: 2.0,
            pos_type: "absolute",
            left: NAME_LEFT,
            top: TEXT_TOP,
        }
    });
    elements
}

/// `MainFrame.Sheen` on the name's LEFT (-48, 0) and `TextSheen` on the text's LEFT
/// (-48, 16), scaled from their LEFT.
fn sheens(view: &TalkingHeadView) -> Element {
    let left = NAME_LEFT - 48.0;
    let name_middle = NAME_TOP + NAME_SIZE / 2.0;
    let text_middle = TEXT_TOP + TEXT_HEIGHT / 2.0 - 16.0;
    let mut elements = glow_texture(
        "TalkingHeadFrameSheen",
        SHEEN,
        (262.0, 34.0),
        (left, name_middle),
        GlowOrigin::Left,
        view.sheen,
    );
    elements.extend(glow_texture(
        "TalkingHeadFrameTextSheen",
        TEXT_SHEEN,
        (251.0, 71.0),
        (left, text_middle),
        GlowOrigin::Left,
        view.text_sheen,
    ));
    elements
}

/// `MainFrame.Overlay` glows: the top bar centred on the portrait's TOP (0, -11), the side
/// bars on its LEFT (11, 25) and RIGHT (-11, 25); side bars scale from their TOP.
fn glows(view: &TalkingHeadView) -> Element {
    let (x, y, width, height) = PORTRAIT_RECT;
    let side_middle = y + height / 2.0 - 25.0;
    let bars = [
        (
            "TalkingHeadFrameGlowTopBar",
            TOP_BAR,
            (81.0, 23.0),
            (x + width / 2.0, y + 11.0),
            GlowOrigin::Center,
            view.top_bar,
        ),
        (
            "TalkingHeadFrameGlowLeftBar",
            SIDE_BAR,
            (23.0, 86.0),
            (x + 11.0, side_middle),
            GlowOrigin::Top,
            view.left_bar,
        ),
        (
            "TalkingHeadFrameGlowRightBar",
            SIDE_BAR,
            (23.0, 86.0),
            (x + width - 11.0, side_middle),
            GlowOrigin::Top,
            view.right_bar,
        ),
    ];
    let children: Element = bars
        .into_iter()
        .flat_map(|(name, atlas, size, anchor, origin, glow)| {
            glow_texture(name, atlas, size, anchor, origin, glow)
        })
        .collect();
    rsx! {
        r#frame {
            name: {DynName("TalkingHeadFrameOverlay".into())},
            width: WIDTH,
            height: HEIGHT,
            mouse_enabled: false,
            frame_level_offset: 3.0,
            pos_type: "absolute",
            left: 0.0,
            top: 0.0,
            {children}
        }
    }
}

/// The point a `Scale` animation keeps fixed.
#[derive(Clone, Copy)]
enum GlowOrigin {
    /// The default: the region's centre.
    Center,
    Left,
    Top,
}

/// An additive glow anchored at `anchor` (its LEFT for `Left`, else its centre), scaled
/// about `origin` and moved down by its translation. Hidden at no alpha.
fn glow_texture(
    name: &str,
    atlas: &str,
    (width, height): (f32, f32),
    (anchor_x, anchor_y): (f32, f32),
    origin: GlowOrigin,
    glow: Glow,
) -> Element {
    let (scaled_w, scaled_h) = (width * glow.scale_x, height * glow.scale_y);
    let (left, top) = match origin {
        GlowOrigin::Center => (anchor_x - scaled_w / 2.0, anchor_y - scaled_h / 2.0),
        GlowOrigin::Left => (anchor_x, anchor_y - scaled_h / 2.0),
        GlowOrigin::Top => (anchor_x - scaled_w / 2.0, anchor_y - height / 2.0),
    };
    let hidden = glow.alpha <= RESET_ALPHA;
    rsx! {
        texture {
            name: {DynName(name.into())},
            width: scaled_w,
            height: scaled_h,
            texture_atlas: atlas,
            alpha: {glow.alpha},
            blend_mode: "ADD",
            draw_layer: "OVERLAY",
            hidden,
            pos_type: "absolute",
            left,
            top: {top + glow.down},
        }
    }
}

fn close_button(alpha: f32) -> Element {
    rsx! {
        button {
            name: {DynName("TalkingHeadFrameCloseButton".into())},
            width: CLOSE_SIZE,
            height: CLOSE_SIZE,
            onclick: CLOSE_ACTION,
            alpha,
            frame_level_offset: 510.0,
            button_template: "UIPanelCloseButton",
            pos_type: "absolute",
            left: {WIDTH - CLOSE_INSET - CLOSE_SIZE},
            top: CLOSE_INSET,
        }
    }
}
