//! GameModeSelect.xml `GameModeFrameTemplate`, `GameModeButtonTemplate` and
//! `GameModePromoButtonTemplate`: the drawer under the nav bar's game mode button.
use ui_toolkit::frame::{NineSlice, WidgetData};
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::rsx;
use ui_toolkit::screen::SharedContext;
use ui_toolkit::widget_def::Element;
use ui_toolkit::widgets::texture::TextureSource;

use super::char_select_component::CharSelectAction;
use crate::game_mode_select::{
    BUTTON_SPACING, BUTTON_WIDTH, FIXED_HEIGHT, GameModeEntry, GameModeLogo, GameModeSelectState,
    PROMO_LOGO_SCALE,
};
use crate::global_strings;
use crate::ui::anchor::FrameName;
use crate::ui::strata::FrameStrata;
use crate::ui::widgets::font_string::{FontColor, GameFont, JustifyH};

pub const GAME_MODE_DRAWER: FrameName = FrameName("GameModeDrawer");
pub const GAME_MODE_DRAWER_BACKGROUND: FrameName = FrameName("GameModeDrawerBackground");
pub const NO_GAME_MODES_TEXT: FrameName = FrameName("GameModeNoModesText");
pub const GAME_MODE_ERROR: FrameName = FrameName("GameModeError");
/// SetPoint("TOP", GameModeButton, "BOTTOM", 0, -20) below the 51-high nav button
/// centred in the 55-high nav bar.
pub const DRAWER_TOP: f32 = 2.0 + 51.0 + 20.0;
/// The standard button's expansion logo: this client's glue logo (login and loading).
pub const EXPANSION_LOGO: &str = "data/glues/common/world-of-osso-logo.ktx2";
/// world-of-osso-logo is 1536x1024; Retail expansion logos are 2:1 and fill the button.
const EXPANSION_LOGO_ASPECT: f32 = 1536.0 / 1024.0;
const BACKGROUND_ATLAS: &str = "glues-gamemode-bg";
/// UiTextureAtlasElementSliceData 138 (element 29335): left, top, right, bottom.
const BACKGROUND_SLICE: [f32; 4] = [11.0, 9.0, 11.0, 13.0];
/// Background TOPLEFT x=10, BOTTOMRIGHT x=-10.
const BACKGROUND_INSET: f32 = 10.0;
/// `NoGameModesText` Size x=250, and ResizeLayout `widthPadding` 20 without buttons.
const NO_MODES_TEXT_WIDTH: f32 = 250.0;
const NO_MODES_PADDING: f32 = 20.0;
/// GameFontNormalLarge.
const NO_MODES_FONT_SIZE: f32 = 16.0;
/// GameFontHighlight / GameFontNormal_NoShadow.
const PROMO_FONT_SIZE: f32 = 12.0;
/// PromoText Size 133x21, TOP 8 above the logo's BOTTOM.
const PROMO_TEXT_SIZE: [f32; 2] = [133.0, 21.0];
const PROMO_TEXT_OVERLAP: f32 = 8.0;
/// Glow TOPLEFT (-20, 10) and BOTTOMRIGHT (20, -10) around the label.
const PROMO_GLOW_PADDING: [f32; 2] = [20.0, 10.0];
/// BGLabel CENTER (0.5, -0.5): the shadow copy sits half a unit right and down.
const PROMO_SHADOW_OFFSET: f32 = 0.5;
/// Room for the measured label's antialiased edges in its fixed-width box.
const PROMO_LABEL_SLACK: f32 = 4.0;
/// SelectionArrow centre 6 above the button's TOP.
const ARROW_RISE: f32 = 6.0;
/// Refused-switch message line below the drawer (no Retail counterpart: Retail shows a
/// realm connection dialog).
const ERROR_HEIGHT: f32 = 20.0;
const ERROR_GAP: f32 = 6.0;
const GOLD: FontColor = FontColor::new(1.0, 0.82, 0.0, 1.0);
const WHITE: FontColor = FontColor::new(1.0, 1.0, 1.0, 1.0);
/// GlobalColor 50 NEW_FEATURE_SHADOW_COLOR (0xFF5280FF).
const NEW_FEATURE_SHADOW: &str = "0.3216,0.502,1.0,1.0";
const NEW_FEATURE_SHADOW_COLOR: FontColor = FontColor::new(0.3216, 0.502, 1.0, 1.0);
/// RED_FONT_COLOR.
const ERROR_COLOR: FontColor = FontColor::new(1.0, 0.1, 0.1, 1.0);

struct DynName(String);

pub fn button_name(id: u32) -> String {
    format!("GameModeButton_{id}")
}

fn part(id: u32, part: &str) -> DynName {
    DynName(format!("{}{part}", button_name(id)))
}

/// Drawer width: `n` overlapping buttons, or the no-modes text with its padding.
pub fn drawer_width(state: &GameModeSelectState) -> f32 {
    if state.shows_buttons() {
        let count = state.modes.len() as f32;
        count * BUTTON_WIDTH + (count - 1.0) * BUTTON_SPACING
    } else {
        NO_MODES_TEXT_WIDTH + NO_MODES_PADDING
    }
}

/// The drawer centred under the game mode button, whose centre is `button_center_x`
/// from the screen centre.
pub fn game_mode_drawer(state: &GameModeSelectState, button_center_x: f32) -> Element {
    let hidden = !state.drawer_open;
    let width = drawer_width(state);
    let content = if state.shows_buttons() {
        state
            .modes
            .iter()
            .enumerate()
            .flat_map(|(index, mode)| game_mode_button(state, mode, index))
            .collect()
    } else {
        no_modes_text()
    };
    let error = state.error.as_deref().unwrap_or_default();
    let hide_error = state.error.is_none();
    rsx! {
        r#frame {
            name: GAME_MODE_DRAWER, width, height: FIXED_HEIGHT, hidden,
            strata: FrameStrata::Dialog, mouse_enabled: true,
            pos_type: "absolute", left: "50%", margin_left: button_center_x,
            translate_x: "-50%", top: DRAWER_TOP,
            r#frame {
                name: GAME_MODE_DRAWER_BACKGROUND, width: "auto", height: "auto",
                pos_type: "absolute", left: BACKGROUND_INSET, right: BACKGROUND_INSET,
                top: 0.0, bottom: 0.0,
            }
            {content}
            fontstring {
                name: GAME_MODE_ERROR, width: width, height: ERROR_HEIGHT, text: error,
                hidden: hide_error, font: GameFont::FrizQuadrata, font_size: PROMO_FONT_SIZE,
                font_color: ERROR_COLOR, justify_h: JustifyH::Center,
                pos_type: "absolute", left: 0.0, top: "100%", margin_top: ERROR_GAP,
            }
        }
    }
}

fn no_modes_text() -> Element {
    rsx! {
        fontstring {
            name: NO_GAME_MODES_TEXT, width: NO_MODES_TEXT_WIDTH, height: FIXED_HEIGHT,
            text: global_strings::require("WOWLABS_NO_GAME_MODES_FOUND"),
            font: GameFont::FrizQuadrata, font_size: NO_MODES_FONT_SIZE, font_color: GOLD,
            justify_h: JustifyH::Center,
            pos_type: "absolute", left: "50%", top: 0.0, translate_x: "-50%",
        }
    }
}

/// Where a logo of `mode` draws in its button: size and top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogoRect {
    pub size: [f32; 2],
    pub top_left: [f32; 2],
}

/// `NormalTexture`: 244x122 (promo buttons 82% of it, raised by half the height lost),
/// scaled by the button state around its anchor, which `SetScale` also scales.
pub fn logo_rect(mode: &GameModeEntry, scale: f32) -> LogoRect {
    let (base, rise) = if mode.promo.is_some() {
        let height = FIXED_HEIGHT * PROMO_LOGO_SCALE;
        (
            [BUTTON_WIDTH * PROMO_LOGO_SCALE, height],
            0.5 * (FIXED_HEIGHT - height),
        )
    } else {
        ([BUTTON_WIDTH, FIXED_HEIGHT], 0.0)
    };
    let mut size = base.map(|value| value * scale);
    if mode.logo == GameModeLogo::Expansion {
        size[0] = size[1] * EXPANSION_LOGO_ASPECT;
    }
    let center = [BUTTON_WIDTH / 2.0, FIXED_HEIGHT / 2.0 - rise * scale];
    LogoRect {
        size,
        top_left: [center[0] - size[0] / 2.0, center[1] - size[1] / 2.0],
    }
}

pub fn logo_source(logo: &GameModeLogo) -> TextureSource {
    match logo {
        GameModeLogo::Expansion => TextureSource::File(EXPANSION_LOGO.into()),
        GameModeLogo::FileDataId(id) => TextureSource::FileDataId(*id),
        GameModeLogo::Asset(path) if path.starts_with("res://") => {
            TextureSource::File(path.clone())
        }
        GameModeLogo::Asset(path) => TextureSource::File(format!("data/{path}")),
    }
}

struct LogoLayer<'a> {
    name: DynName,
    source: &'a TextureSource,
    rect: LogoRect,
    additive: bool,
    desaturated: bool,
    hidden: bool,
}

fn logo_layer(layer: LogoLayer) -> Element {
    let LogoLayer {
        name,
        source,
        rect,
        additive,
        desaturated,
        hidden,
    } = layer;
    let [width, height] = rect.size;
    let [left, top] = rect.top_left;
    let blend_mode = if additive { "ADD" } else { "BLEND" };
    match source {
        TextureSource::FileDataId(fdid) => rsx! {
            texture { name, width, height, texture_fdid: {*fdid}, blend_mode, desaturated, hidden,
                pos_type: "absolute", left, top,
            }
        },
        TextureSource::File(path) => rsx! {
            texture { name, width, height, texture_file: {path.as_str()}, blend_mode, desaturated, hidden,
                pos_type: "absolute", left, top,
            }
        },
        _ => unreachable!("game mode logos are files or FileDataIDs"),
    }
}

fn atlas_size(atlas: &str) -> [f32; 2] {
    let region = ui_toolkit::atlas::get_region(atlas)
        .unwrap_or_else(|| panic!("GameModeSelect atlas {atlas}"));
    [region.width, region.height]
}

/// BACKGROUND `BackgroundGlowTop`/`BackgroundGlowBottom`, shown while selected.
fn selection_glows(id: u32, selected: bool) -> Element {
    let hidden = !selected;
    let [top_width, top_height] = atlas_size("glues-gamemode-glw-top");
    let [bottom_width, bottom_height] = atlas_size("glues-gamemode-glw-bottom");
    rsx! {
        texture {
            name: part(id, "GlowTop"), width: top_width, height: top_height,
            texture_atlas: "glues-gamemode-glw-top", hidden,
            pos_type: "absolute", left: {(BUTTON_WIDTH - top_width) / 2.0}, top: 0.0,
        }
        texture {
            name: part(id, "GlowBottom"), width: bottom_width, height: bottom_height,
            texture_atlas: "glues-gamemode-glw-bottom", hidden,
            pos_type: "absolute", left: {(BUTTON_WIDTH - bottom_width) / 2.0},
            top: {FIXED_HEIGHT - bottom_height},
        }
    }
}

/// OVERLAY `SelectionArrow`, shown while selected.
fn selection_arrow(id: u32, selected: bool) -> Element {
    let hidden = !selected;
    let [width, height] = atlas_size("glues-gamemode-selectarrow");
    rsx! {
        texture {
            name: part(id, "Arrow"), width, height,
            texture_atlas: "glues-gamemode-selectarrow", hidden,
            pos_type: "absolute", left: {(BUTTON_WIDTH - width) / 2.0},
            top: {-ARROW_RISE - height / 2.0},
        }
    }
}

/// `PromoText`: the label, its NEW_FEATURE_SHADOW_COLOR copy and the glow behind it,
/// all scaled by the promo text scale.
fn promo_text(id: u32, promo_key: &str, logo: LogoRect, scale: f32) -> Element {
    let text = global_strings::text(promo_key).unwrap_or(promo_key);
    let font_size = PROMO_FONT_SIZE * scale;
    let text_width =
        ui_toolkit::text_measure::measure_text(text, GameFont::FrizQuadrata, PROMO_FONT_SIZE)
            .expect("game mode promo text requires the loaded GameFontHighlight font")
            .0;
    let [frame_width, frame_height] = PROMO_TEXT_SIZE.map(|value| value * scale);
    let left = (BUTTON_WIDTH - frame_width) / 2.0;
    let top = logo.top_left[1] + logo.size[1] - PROMO_TEXT_OVERLAP * scale;
    let glow_width = (text_width + 2.0 * PROMO_GLOW_PADDING[0]) * scale;
    let glow_height = (PROMO_FONT_SIZE + 2.0 * PROMO_GLOW_PADDING[1]) * scale;
    let label_width = text_width * scale + PROMO_LABEL_SLACK;
    let label_left = (frame_width - label_width) / 2.0;
    let shadow_offset = PROMO_SHADOW_OFFSET * scale;
    rsx! {
        r#frame {
            name: part(id, "PromoText"), width: frame_width, height: frame_height,
            pos_type: "absolute", left, top,
            texture {
                name: part(id, "PromoGlow"), width: glow_width, height: glow_height,
                texture_atlas: "glues-gamemode-txtbg",
                pos_type: "absolute", left: {(frame_width - glow_width) / 2.0},
                top: {(frame_height - glow_height) / 2.0},
            }
            fontstring {
                name: part(id, "PromoBGLabel"), width: label_width, height: frame_height, text,
                font: GameFont::FrizQuadrata, font_size, font_color: NEW_FEATURE_SHADOW_COLOR,
                justify_h: JustifyH::Center,
                pos_type: "absolute", left: {label_left + shadow_offset}, top: shadow_offset,
            }
            fontstring {
                name: part(id, "PromoLabel"), width: label_width, height: frame_height, text,
                font: GameFont::FrizQuadrata, font_size, font_color: WHITE,
                shadow_color: NEW_FEATURE_SHADOW, shadow_offset: "1.0,-1.0",
                justify_h: JustifyH::Center,
                pos_type: "absolute", left: label_left, top: 0.0,
            }
        }
    }
}

fn game_mode_button(state: &GameModeSelectState, mode: &GameModeEntry, index: usize) -> Element {
    let id = mode.id;
    let look = state.button_look(mode, false);
    let logo = logo_rect(mode, look.logo_scale);
    let source = logo_source(&mode.logo);
    let left = index as f32 * (BUTTON_WIDTH + BUTTON_SPACING);
    let onclick = CharSelectAction::SelectGameMode(id);
    let layers: Element = [
        logo_layer(LogoLayer {
            name: part(id, "Logo"),
            source: &source,
            rect: logo,
            additive: false,
            desaturated: look.desaturated,
            hidden: false,
        }),
        promo_layers(mode, &source, logo, look.pulse, look.promo_text_scale),
    ]
    .into_iter()
    .flatten()
    .collect();
    let button = rsx! {
        button {
            name: DynName(button_name(id)), width: BUTTON_WIDTH, height: FIXED_HEIGHT,
            onclick, button_default_skin: false, alpha: {look.alpha},
            pos_type: "absolute", left, top: 0.0,
            {selection_glows(id, look.selected)}
            {layers}
            {selection_arrow(id, look.selected)}
        }
    };
    if mode.enabled {
        button
    } else {
        with_disabled_tooltip(button)
    }
}

fn promo_layers(
    mode: &GameModeEntry,
    source: &TextureSource,
    logo: LogoRect,
    pulse: bool,
    text_scale: f32,
) -> Element {
    let Some(promo) = mode.promo.as_deref() else {
        return Element::new();
    };
    let id = mode.id;
    let pulses: Element = ["Pulse", "PulseTwo"]
        .into_iter()
        .flat_map(|suffix| {
            logo_layer(LogoLayer {
                name: part(id, suffix),
                source,
                rect: logo,
                additive: true,
                desaturated: false,
                hidden: !pulse,
            })
        })
        .collect();
    [pulses, promo_text(id, promo, logo, text_scale)]
        .into_iter()
        .flatten()
        .collect()
}

/// `GlueTooltip:SetOwner(self, "ANCHOR_BOTTOM")` with the GAME_MODE_DISABLED_TOOLTIP title.
fn with_disabled_tooltip(mut element: Element) -> Element {
    let title = global_strings::require("GAME_MODE_DISABLED_TOOLTIP").to_owned();
    use ui_toolkit::widget_def::{Attr, WidgetChild};
    let [WidgetChild::Widget(owner)] = element.as_mut_slice() else {
        panic!("a game mode button is one widget")
    };
    owner.attrs.extend([
        Attr::new_dynamic("tooltip_title", title),
        Attr::new_static("tooltip_anchor", "ANCHOR_BOTTOM".to_owned()),
    ]);
    element
}

/// Post-sync: the background nine-slice and each button's hover look, which the build
/// leaves at its unhovered state (alpha 0.5 → 1 on hover, pulse stops while hovered).
pub fn sync_game_mode_drawer(shared: &SharedContext, registry: &mut FrameRegistry) {
    if let Some(id) = registry.get_by_name(GAME_MODE_DRAWER_BACKGROUND.0)
        && let Some(frame) = registry.get_mut(id)
        && frame.nine_slice.is_none()
    {
        frame.nine_slice = Some(background_slice());
    }
    let Some(state) = shared.get::<GameModeSelectState>() else {
        return;
    };
    if !state.shows_buttons() {
        return;
    }
    for mode in &state.modes {
        let Some(button) = registry.get_by_name(&button_name(mode.id)) else {
            continue;
        };
        let hovered = matches!(
            registry.get(button).and_then(|frame| frame.widget_data.as_ref()),
            Some(WidgetData::Button(data)) if data.hovered
        );
        let look = state.button_look(mode, hovered);
        registry.set_alpha(button, look.alpha);
        for suffix in ["Pulse", "PulseTwo"] {
            if let Some(pulse) = registry.get_by_name(&part(mode.id, suffix).0) {
                registry.set_hidden(pulse, !look.pulse);
            }
        }
    }
}

fn background_slice() -> NineSlice {
    NineSlice {
        edge_size: BACKGROUND_SLICE[0],
        edge_size_v: Some(BACKGROUND_SLICE[1]),
        edge_sizes: Some(BACKGROUND_SLICE),
        uv_edge_size: Some(BACKGROUND_SLICE[0]),
        uv_edge_sizes: Some(BACKGROUND_SLICE),
        texture: Some(TextureSource::Atlas(BACKGROUND_ATLAS.into())),
        bg_color: [1.0; 4],
        border_color: [1.0; 4],
        ..Default::default()
    }
}
