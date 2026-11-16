//! Survival conditions row (game-server `docs/specs/survival-mode.md` sections 7, 19):
//! the survivor's injuries, wound infection, illness and zombie infection as Retail
//! DebuffFrame buttons (`AuraButtonTemplate`, 30×40, `IconPadding` 5) centred in a row
//! over the needs HUD, each with its stage as the count, its time left as the duration and
//! a tooltip with its effect, cure and times. A HUD Edit Mode element like the needs HUD.

use game_engine_ui_model::buff_frame_component::{
    AURA_H, AURA_W, ICON_PADDING, aura_button_contents,
};
use game_engine_ui_model::hud_layout::HudAnchor;
use game_engine_ui_model::survival_conditions::{MAX_CONDITIONS, SurvivalConditions};
use ui_toolkit::rsx;
use ui_toolkit::screen::SharedContext;
use ui_toolkit::widget_def::Element;

use crate::needs_hud_component::HEIGHT as NEEDS_HEIGHT;

pub const SURVIVAL_CONDITIONS_FRAME: &str = "SurvivalConditionsFrame";

pub const WIDTH: f32 = MAX_CONDITIONS as f32 * (AURA_W + ICON_PADDING) - ICON_PADDING;
pub const HEIGHT: f32 = AURA_H;
/// Space between the row and the needs HUD under it.
const GAP: f32 = 6.0;

/// Default place: centred just over the needs HUD at its default place (the preset's, or
/// docked above the vehicle bar); HUD Edit Mode moves it.
pub fn default_anchor(needs: &HudAnchor) -> HudAnchor {
    HudAnchor {
        y: needs.y + NEEDS_HEIGHT + GAP,
        ..*needs
    }
}

struct DynName(String);

impl std::fmt::Display for DynName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Registry name of condition button `index` (from 0).
pub fn condition_button(index: usize) -> String {
    format!("SurvivalCondition{}", index + 1)
}

pub fn survival_conditions_screen(ctx: &SharedContext) -> Element {
    let conditions = ctx
        .get::<SurvivalConditions>()
        .expect("SurvivalConditions must be in SharedContext");
    survival_conditions(
        &conditions,
        &default_anchor(&crate::needs_hud_component::needs_anchor(ctx)),
    )
}

pub fn survival_conditions(conditions: &SurvivalConditions, anchor: &HudAnchor) -> Element {
    let at = anchor.place((WIDTH, HEIGHT));
    let shown = conditions.icons.len().min(MAX_CONDITIONS);
    let row_w = shown as f32 * (AURA_W + ICON_PADDING) - ICON_PADDING;
    let start = ((WIDTH - row_w) / 2.0).round();
    let buttons: Element = conditions
        .icons
        .iter()
        .take(MAX_CONDITIONS)
        .enumerate()
        .flat_map(|(index, condition)| {
            let name = condition_button(index);
            let contents = aura_button_contents(&name, &condition.icon);
            let x = start + index as f32 * (AURA_W + ICON_PADDING);
            rsx! {
                button {
                    name: {DynName(name.clone())},
                    width: AURA_W,
                    height: AURA_H,
                    pos_type: "absolute",
                    pos_x: x,
                    pos_y: 0.0,
                    button_default_skin: false,
                    tooltip_title: {condition.tooltip_title.as_str()},
                    tooltip_text: {condition.tooltip_text.as_str()},
                    // Above the row, clear of the needs HUD under it (Retail's
                    // DebuffFrame, at the screen's top right, opens its tooltips down).
                    tooltip_anchor: "ANCHOR_TOP",
                    {contents}
                }
            }
        })
        .collect();
    rsx! {
        r#frame {
            name: {DynName(SURVIVAL_CONDITIONS_FRAME.into())},
            width: WIDTH,
            height: HEIGHT,
            pos_type: "absolute",
            left: {at.left.as_str()},
            right: {at.right.as_str()},
            top: {at.top.as_str()},
            bottom: {at.bottom.as_str()},
            margin_left: {at.margin_left},
            margin_top: {at.margin_top},
            {buttons}
        }
    }
}
