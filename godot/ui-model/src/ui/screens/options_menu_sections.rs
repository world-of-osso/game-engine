use std::fmt;

use ui_toolkit::rsx;
use ui_toolkit::widget_def::Element;

use super::options_menu_component::{OptionsPage, rows};

const DETAIL_WIDTH: f32 = rows::WIDTH - rows::CONTROL_LEFT - 12.0;
const ACTION_WIDTH: f32 = 84.0;
const ACTION_INSET: f32 = 4.0;
const ACTION_DETAIL_GAP: f32 = 12.0;
// Native FrizQuadrata 13px glyphs occupy 19px per line, not the CPU measure's 16px.
const INFO_LINE_HEIGHT: f32 = 20.0;
const BUTTON_ATLAS_UP: &str = "defaultbutton-nineslice-up";
const BUTTON_ATLAS_PRESSED: &str = "defaultbutton-nineslice-pressed";
const BUTTON_ATLAS_HIGHLIGHT: &str = "defaultbutton-nineslice-highlight";
const BUTTON_ATLAS_DISABLED: &str = "defaultbutton-nineslice-disabled";

struct DynName(String);

impl fmt::Display for DynName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub fn controls_body() -> OptionsPage {
    section_stack(
        [
            info_row(
                "controls_turn",
                "Mouse Turn Style",
                "Classic hold-to-turn behavior",
            ),
            ghost_button_row(
                "controls_bindings",
                "Binding Groups",
                "Full binding editor lives in Keybindings",
            ),
        ]
        .into_iter()
        .flatten()
        .collect(),
    )
}

pub fn macros_body() -> OptionsPage {
    section_stack(
        [
            ghost_button_row(
                "macros_general",
                "General Macros",
                "Macro list editor planned",
            ),
            ghost_button_row(
                "macros_character",
                "Character Macros",
                "Per-character macro storage planned",
            ),
            info_row(
                "macros_exec",
                "Execution",
                "Command parser hooks will live here",
            ),
        ]
        .into_iter()
        .flatten()
        .collect(),
    )
}

pub fn social_addons_body() -> OptionsPage {
    section_stack(
        [
            info_row(
                "social_addons",
                "Addon Directory",
                "Load `.js` addons from `addons/` and hot-reload on save",
            ),
            info_row(
                "social_api",
                "Addon API",
                "`addon.createFrame`, `createFontString`, `setPos`, `setPosType`, `setAnchor`, `setSize`, `setText`, `show`, `hide`, and color helpers are live",
            ),
            info_row(
                "social_compat",
                "Compatibility",
                "Live UI customization uses QuickJS-backed `.js` addons today; unsupported addon files are ignored",
            ),
        ]
        .into_iter()
        .flatten()
        .collect(),
    )
}

pub fn support_body() -> OptionsPage {
    section_stack(
        [
            info_row(
                "support_about",
                "About",
                "Standalone WoW-style client renderer on Bevy 0.18",
            ),
            info_row(
                "support_help",
                "Help",
                "Support flow will point to project docs and issue links",
            ),
            ghost_button_row(
                "support_contact",
                "Open Support",
                "External support links are not wired in-client",
            ),
        ]
        .into_iter()
        .flatten()
        .collect(),
    )
}

pub fn info_row(key: &str, label: &str, detail: &str) -> Element {
    let lines = crate::quest_art::wrapped_line_count(detail, DETAIL_WIDTH - 10.0, 13.0);
    let detail_height = lines as f32 * INFO_LINE_HEIGHT;
    let row_height = detail_height.max(rows::HEIGHT);
    rsx! {
        r#frame {
            name: {DynName(format!("InfoRow{key}"))},
            width: rows::WIDTH,
            height: row_height,
            {row_label(key, label, lines > 1)}
            {info_detail(key, detail, detail_height)}
        }
    }
}

pub fn ghost_button_row(key: &str, label: &str, detail: &str) -> Element {
    rsx! {
        r#frame {
            name: {DynName(format!("GhostRow{key}"))},
            width: rows::WIDTH,
            height: 34.0,
            {row_label(key, label, false)}
            {ghost_detail(key, detail)}
            {disabled_button(key)}
        }
    }
}

/// Row with an enabled button that dispatches `action`.
pub fn action_button_row(
    key: &str,
    label: &str,
    detail: &str,
    text: &str,
    action: &str,
) -> Element {
    rsx! {
        r#frame {
            name: {DynName(format!("ActionRow{key}"))},
            width: rows::WIDTH,
            height: 34.0,
            {row_label(key, label, false)}
            {ghost_detail(key, detail)}
            button {
                name: {DynName(format!("ActionButton{key}"))},
                width: 84.0,
                height: 30.0,
                text,
                font_size: 14.0,
                onclick: action,
                button_atlas_up: BUTTON_ATLAS_UP,
                button_atlas_pressed: BUTTON_ATLAS_PRESSED,
                button_atlas_highlight: BUTTON_ATLAS_HIGHLIGHT,
                button_atlas_disabled: BUTTON_ATLAS_DISABLED,
                pos_type: "absolute",
                left: "100%",
                top: "50%",
                translate_x: "-100%",
                translate_y: "-50%",
                margin_left: {-4},
            }
        }
    }
}

fn section_stack(items: Element) -> OptionsPage {
    OptionsPage {
        items,
        gap: rows::GAP,
    }
}

fn row_label(key: &str, text: &str, multiline: bool) -> Element {
    rows::caption(&format!("RowLabel{key}"), text, multiline)
}

fn info_detail(key: &str, detail: &str, height: f32) -> Element {
    rsx! { fontstring {
        name:{DynName(format!("InfoDetail{key}"))},width:DETAIL_WIDTH,height,text:detail,font_size:13.0,
        font_color:"0.72,0.72,0.72,1.0",justify_h:"LEFT",justify_v:"TOP",
        pos_type:"absolute",left:rows::CONTROL_LEFT,top:"50%",translate_y:"-50%"
    } }
}

fn ghost_detail(key: &str, detail: &str) -> Element {
    let width = rows::WIDTH - rows::CONTROL_LEFT - ACTION_WIDTH - ACTION_INSET - ACTION_DETAIL_GAP;
    rsx! { fontstring {
        name:{DynName(format!("GhostDetail{key}"))},width,height:18.0,text:detail,font_size:13.0,
        font_color:"0.72,0.72,0.72,1.0",justify_h:"LEFT",word_wrap:false,max_lines:1,
        pos_type:"absolute",left:rows::CONTROL_LEFT,top:"50%",translate_y:"-50%"
    } }
}

fn disabled_button(key: &str) -> Element {
    rsx! {
        button {
            name: {DynName(format!("GhostButton{key}"))},
            width: 84.0,
            height: 30.0,
            text: "Open",
            font_size: 14.0,
            disabled: true,
            button_atlas_up: BUTTON_ATLAS_UP,
            button_atlas_pressed: BUTTON_ATLAS_PRESSED,
            button_atlas_highlight: BUTTON_ATLAS_HIGHLIGHT,
            button_atlas_disabled: BUTTON_ATLAS_DISABLED,
            pos_type: "absolute",
            left: "100%",
            top: "50%",
            translate_x: "-100%",
            translate_y: "-50%",
            margin_left: {-4},
        }
    }
}
