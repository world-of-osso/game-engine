//! Survival items on the client (game-server `docs/specs/survival-mode.md` "Carry
//! weight"): the server's survival stats of the items a survivor sees, its own load, the
//! survival lines of item tooltips and the load watched in the backpack.

use std::collections::{HashMap, HashSet};

use shared::protocol::{
    SurvivalFoodStats, SurvivalItemInfo, SurvivalItemInfoRequest, SurvivalItemStats, SurvivalLoad,
    SurvivalLoadState,
};

use crate::game_tooltip::GameTooltip;
use crate::item_tooltip::{GREEN_FONT_COLOR, RED_FONT_COLOR};
use crate::tooltip_presentation::{
    TOOLTIP_DESCRIPTION_COLOR, TOOLTIP_WHITE, TooltipLineState, TooltipPresentation,
};

/// Most item IDs one request asks for; the server answers at most this many.
pub const MAX_ITEMS_PER_REQUEST: usize = 256;
/// GlobalStrings `ITEM_SPELL_TRIGGER_ONUSE`.
const ITEM_SPELL_TRIGGER_ONUSE: &str = "Use:";
/// `ORANGE_FONT_COLOR`.
pub const ORANGE_FONT_COLOR: [f32; 4] = [1.0, 0.5, 0.25, 1.0];
/// `Interface/Icons/INV_Crate_01`: the watched load's icon, a laden wooden crate. The
/// weightstone (135255) shrank at the token's 12×12 to a grey square with a dark knob
/// that read as a question mark (Wave 1 polish review, 2026-11-15).
pub const LOAD_ICON: u32 = 132_761;

/// What the server told this survivor about items and its load.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalItemsState {
    stats: HashMap<u32, SurvivalItemStats>,
    requested: HashSet<u32>,
    load: Option<SurvivalLoad>,
}

/// The load watched in the backpack (`BackpackTokenTemplate`): the carried weight in its
/// load state's colour.
#[derive(Clone, Debug, PartialEq)]
pub struct BackpackLoad {
    pub text: String,
    pub color: [f32; 4],
    pub icon_fdid: u32,
}

impl SurvivalItemsState {
    pub fn receive_info(&mut self, info: SurvivalItemInfo) {
        for stats in info.items {
            self.requested.insert(stats.item_id);
            self.stats.insert(stats.item_id, stats);
        }
    }

    pub fn receive_load(&mut self, load: SurvivalLoad) {
        self.load = Some(load);
    }

    /// A new character entered the world: its load comes with it. Item stats are the
    /// server's data and stay known.
    pub fn clear_load(&mut self) {
        self.load = None;
    }

    pub fn stats(&self, item_id: u32) -> Option<&SurvivalItemStats> {
        self.stats.get(&item_id)
    }

    pub fn load(&self) -> Option<SurvivalLoad> {
        self.load
    }

    /// Requests for the items of `item_ids` never asked for, each asked once; an item the
    /// server does not define is not asked again.
    pub fn requests_for(
        &mut self,
        item_ids: impl IntoIterator<Item = u32>,
    ) -> Vec<SurvivalItemInfoRequest> {
        let mut missing: Vec<u32> = item_ids
            .into_iter()
            .filter(|&item_id| item_id != 0 && self.requested.insert(item_id))
            .collect();
        missing.sort_unstable();
        missing
            .chunks(MAX_ITEMS_PER_REQUEST)
            .map(|chunk| SurvivalItemInfoRequest {
                item_ids: chunk.to_vec(),
            })
            .collect()
    }

    /// `tooltip` of `count` of `item_id` as a survivor sees it: its survival lines before
    /// the flavor text, and no sell price, since survivors have no vendors.
    pub fn item_tooltip(&self, item_id: u32, count: u32, mut tooltip: GameTooltip) -> GameTooltip {
        tooltip.content.lines.retain(|line| line.money.is_none());
        let mut lines = self
            .stats(item_id)
            .map_or_else(Vec::new, |stats| survival_lines(stats, count.max(1)));
        if item_id == shared::protocol::SURVIVAL_CLOTHING_REPAIR_KIT {
            lines.push(TooltipLineState::colored(
                shared::protocol::CampCraftingText::RepairHint.approved(),
                GREEN_FONT_COLOR,
            ));
        }
        let at = tooltip
            .content
            .lines
            .iter()
            .position(is_flavor_text)
            .unwrap_or(tooltip.content.lines.len());
        tooltip.content.lines.splice(at..at, lines);
        tooltip
    }

    pub fn backpack_load(&self) -> Option<BackpackLoad> {
        let load = self.load?;
        Some(BackpackLoad {
            text: format!("{} kg", decimal(u64::from(load.carried_grams), 1000, 1)),
            color: state_color(load.state),
            icon_fdid: LOAD_ICON,
        })
    }

    /// The watched load's tooltip: carried weight over capacity and the load state.
    pub fn load_tooltip(&self) -> Option<GameTooltip> {
        let load = self.load?;
        let (name, effect) = state_text(load.state);
        Some(GameTooltip::new(
            TooltipPresentation {
                title: "Carried Weight".into(),
                title_color: TOOLTIP_WHITE,
                lines: vec![
                    TooltipLineState::colored(
                        format!(
                            "{} / {}",
                            kilograms(u64::from(load.carried_grams)),
                            kilograms(u64::from(load.capacity_grams))
                        ),
                        TOOLTIP_WHITE,
                    ),
                    TooltipLineState::colored(name, state_color(load.state)),
                    TooltipLineState::colored(effect, TOOLTIP_DESCRIPTION_COLOR),
                ],
                ..TooltipPresentation::hidden()
            },
            None,
        ))
    }
}

/// The first line of the item's quoted yellow flavor text (`item_tooltip`'s
/// `Description_lang`); "Item Level" is yellow too but unquoted.
fn is_flavor_text(line: &TooltipLineState) -> bool {
    line.left_color == TOOLTIP_DESCRIPTION_COLOR && line.left_text.starts_with('"')
}

fn survival_lines(stats: &SurvivalItemStats, count: u32) -> Vec<TooltipLineState> {
    let weight = u64::from(stats.weight_grams);
    let mut text = format!("Weight: {}", kilograms(weight * u64::from(count)));
    if count > 1 {
        text.push_str(&format!(" ({} each)", kilograms(weight)));
    }
    let mut lines = vec![TooltipLineState::colored(text, TOOLTIP_WHITE)];
    if let Some(clothing) = stats.clothing {
        lines.push(TooltipLineState::colored(
            format!(
                "Warmth: {} (wet {})",
                celsius(clothing.warmth_decidegrees),
                celsius(clothing.wet_warmth_decidegrees)
            ),
            TOOLTIP_WHITE,
        ));
        lines.push(TooltipLineState::colored(
            format!("Water Resistance: {}%", clothing.water_resistance_percent),
            TOOLTIP_WHITE,
        ));
    }
    if let Some(capacity) = stats.backpack_capacity_grams {
        lines.push(TooltipLineState::colored(
            format!("Carry Capacity: +{}", kilograms(u64::from(capacity))),
            TOOLTIP_WHITE,
        ));
    }
    lines.extend(stats.food.and_then(food_use_line));
    lines
}

/// A food's `ITEM_SPELL_TRIGGER_ONUSE` line in `GREEN_FONT_COLOR`, the last line before
/// the flavor text as Retail places item spell effects: `Use: Eases hunger by 35 and
/// thirst by 6.`; a part that eases nothing is left out.
fn food_use_line(food: SurvivalFoodStats) -> Option<TooltipLineState> {
    let parts: Vec<String> = [("hunger", food.hunger), ("thirst", food.thirst)]
        .into_iter()
        .filter(|(_, points)| *points > 0)
        .map(|(need, points)| format!("{need} by {points}"))
        .collect();
    if parts.is_empty() {
        return None;
    }
    let text = format!("{ITEM_SPELL_TRIGGER_ONUSE} Eases {}.", parts.join(" and "));
    Some(TooltipLineState::colored(text, GREEN_FONT_COLOR))
}

fn state_color(state: SurvivalLoadState) -> [f32; 4] {
    match state {
        SurvivalLoadState::Light => TOOLTIP_WHITE,
        SurvivalLoadState::Burdened => TOOLTIP_DESCRIPTION_COLOR,
        SurvivalLoadState::Overloaded => ORANGE_FONT_COLOR,
        SurvivalLoadState::OverLimit => RED_FONT_COLOR,
    }
}

fn state_text(state: SurvivalLoadState) -> (&'static str, &'static str) {
    match state {
        SurvivalLoadState::Light => ("Light", "No penalty."),
        SurvivalLoadState::Burdened => (
            "Burdened",
            "Slower, with louder footsteps and costlier stamina.",
        ),
        SurvivalLoadState::Overloaded => ("Overloaded", "Much slower; cannot sprint or dodge."),
        SurvivalLoadState::OverLimit => (
            "Overloaded",
            "Much slower; cannot sprint, dodge or pick up anything more.",
        ),
    }
}

/// `value / unit` with at most `decimals` decimals and no trailing zeros.
fn decimal(value: u64, unit: u64, decimals: usize) -> String {
    let text = format!("{:.decimals$}", value as f64 / unit as f64);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

fn kilograms(grams: u64) -> String {
    format!("{} kg", decimal(grams, 1000, 2))
}

fn celsius(decidegrees: i16) -> String {
    let sign = if decidegrees < 0 { "-" } else { "+" };
    format!(
        "{sign}{} °C",
        decimal(u64::from(decidegrees.unsigned_abs()), 10, 1)
    )
}

#[cfg(test)]
#[path = "survival_items_tests.rs"]
mod tests;
