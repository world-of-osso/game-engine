use std::fmt;

use ui_toolkit::rsx;
use ui_toolkit::widget_def::Element;

use super::options_menu_active_sections::toggle_row;
use super::options_menu_component::{HudOptionsView, OptionsPage, rows};

const ACTION_ROW_HEIGHT: f32 = 34.0;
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

pub fn controls_body(hud: &HudOptionsView) -> OptionsPage {
    section_stack(
        [
            toggle_row(
                "interact_on_left_click",
                "Interact On Left Click",
                hud.interact_on_left_click,
            ),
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

pub fn info_row(key: &str, label: &str, description: &str) -> Element {
    described_row("InfoRow", key, label, description, Element::new())
}

pub fn ghost_button_row(key: &str, label: &str, description: &str) -> Element {
    described_row("GhostRow", key, label, description, disabled_button(key))
}

/// Row with an enabled button that dispatches `action`.
pub fn action_button_row(
    key: &str,
    label: &str,
    description: &str,
    text: &str,
    action: &str,
) -> Element {
    let button = rsx! {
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
    };
    described_row("ActionRow", key, label, description, button)
}

fn described_row(
    prefix: &str,
    key: &str,
    label: &str,
    description: &str,
    control: Element,
) -> Element {
    let caption = rows::Caption::new(label);
    let height = if control.is_empty() {
        caption.row_height()
    } else {
        ACTION_ROW_HEIGHT.max(caption.row_height())
    };
    // The row owns the tooltip; child controls inherit it without changing click ownership.
    rsx! {
        r#frame {
            name: {DynName(format!("{prefix}{key}"))},
            width: rows::WIDTH,
            height,
            tooltip_title: label,
            tooltip_text: description,
            tooltip_wrap: true,
            tooltip_anchor: "ANCHOR_RIGHT",
            tooltip_offset_x: -10.0,
            {caption.element(&format!("RowLabel{key}"))}
            {control}
        }
    }
}

fn section_stack(items: Element) -> OptionsPage {
    OptionsPage {
        items,
        gap: rows::GAP,
    }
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
