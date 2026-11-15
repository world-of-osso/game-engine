//! Survival scavenging and crafting on the client (game-server
//! `docs/specs/survival-mode.md` "Scavenging", "Crafting"; game-engine
//! `docs/specs/survival-scavenging-client.md`): the survivor's timed action on the player
//! cast bar, survival recipes in the Retail ProfessionsFrame with their station and tool
//! requirements, and the errors the UIErrorsFrame shows.

use std::collections::BTreeMap;

use shared::casting::CastState;
use shared::protocol::{
    ProfessionSnapshot, SurvivalAction, SurvivalActionProgress, SurvivalActionState, SurvivalCraft,
    SurvivalCraftError, SurvivalCraftResult, SurvivalCraftStation, SurvivalRecipeInfo,
    SurvivalRecipeList, SurvivalStationsNearby,
};

use crate::professions::{ProfessionBook, Recipe};

/// Cast bar spell IDs of survival actions: server-defined, above every Retail spell ID,
/// so no spell art or catalog entry matches them.
pub const SEARCH_CAST_ID: u32 = 0x5355_0000;
const CRAFT_CAST_BASE: u32 = 0x5356_0000;
/// Retail `Opening` (spell 3365, chests and lockboxes): its icon is the search's cast
/// bar art.
pub const SEARCH_ART_SPELL: u32 = 3365;
/// GlobalStrings `SEARCHING` (25020): the search's cast bar text.
pub const SEARCHING: &str = "Searching...";
/// The ProfessionsFrame title for survival recipes.
pub const SURVIVAL_CRAFTING: &str = "Survival Crafting";
/// `NORMAL_FONT_COLOR` and `RED_FONT_COLOR` as FontString colour codes.
const NORMAL_CODE: &str = "|cffffd100";
const RED_CODE: &str = "|cffff2020";

/// The station a recipe needs, as the recipe list groups it and the schematic names it.
pub fn station_name(station: SurvivalCraftStation) -> &'static str {
    match station {
        SurvivalCraftStation::Hand => "By Hand",
        SurvivalCraftStation::Campfire => "Campfire",
        SurvivalCraftStation::Workbench => "Workbench",
    }
}

fn station_order(station: SurvivalCraftStation) -> i32 {
    match station {
        SurvivalCraftStation::Hand => 0,
        SurvivalCraftStation::Campfire => 1,
        SurvivalCraftStation::Workbench => 2,
    }
}

/// What the server told this survivor about its actions, recipes and stations.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalScavengingState {
    pub recipes: Vec<SurvivalRecipeInfo>,
    pub stations: SurvivalStationsNearby,
    /// The running action as a cast for the player cast bar.
    action: Option<CastState>,
    /// Ended actions the cast bar has not shown yet: `(cast ID, interrupted)`.
    ended: Vec<(u32, bool)>,
    /// Refused crafts the UIErrorsFrame has not shown yet.
    refusals: Vec<(u32, SurvivalCraftError)>,
}

impl SurvivalScavengingState {
    /// Whether this character is a survivor with recipes (the crafting window is
    /// survival's).
    pub fn active(&self) -> bool {
        !self.recipes.is_empty()
    }

    pub fn receive_recipes(&mut self, list: SurvivalRecipeList) {
        self.recipes = list.recipes;
    }

    pub fn receive_stations(&mut self, stations: SurvivalStationsNearby) {
        self.stations = stations;
    }

    pub fn recipe(&self, id: u32) -> Option<&SurvivalRecipeInfo> {
        self.recipes.iter().find(|recipe| recipe.id == id)
    }

    fn cast_id(action: SurvivalAction) -> u32 {
        match action {
            SurvivalAction::Search { .. } => SEARCH_CAST_ID,
            SurvivalAction::Craft { recipe, .. } => CRAFT_CAST_BASE.wrapping_add(recipe),
        }
    }

    /// The action's cast bar: searching, or the recipe's name.
    pub fn receive_progress(&mut self, progress: SurvivalActionProgress) {
        let id = Self::cast_id(progress.action);
        match progress.state {
            SurvivalActionState::Started { duration_ms } => {
                let mut cast = CastState::normal(id, 0, duration_ms as f32 / 1000.0, true);
                cast.spell_name = match progress.action {
                    SurvivalAction::Search { .. } => SEARCHING.into(),
                    SurvivalAction::Craft { recipe, .. } => self
                        .recipe(recipe)
                        .map_or_else(String::new, |recipe| recipe.name.clone()),
                };
                self.action = Some(cast);
            }
            SurvivalActionState::Completed | SurvivalActionState::Interrupted => {
                if self.action.as_ref().is_some_and(|cast| cast.spell_id == id) {
                    self.action = None;
                }
                let interrupted = progress.state == SurvivalActionState::Interrupted;
                self.ended.push((id, interrupted));
            }
        }
    }

    /// One frame of the running action's clock.
    pub fn advance(&mut self, seconds: f32) {
        if let Some(cast) = &mut self.action {
            cast.elapsed = (cast.elapsed + seconds).min(cast.duration);
        }
    }

    pub fn cast(&self) -> Option<&CastState> {
        self.action.as_ref()
    }

    /// The item a craft's cast bar shows: the output of the recipe behind `cast_id`.
    pub fn craft_output(&self, cast_id: u32) -> Option<u32> {
        let recipe = cast_id.checked_sub(CRAFT_CAST_BASE)?;
        Some(self.recipe(recipe)?.output.item_id)
    }

    pub fn take_ended(&mut self) -> Vec<(u32, bool)> {
        std::mem::take(&mut self.ended)
    }

    /// A craft ended; a refusal waits for the UIErrorsFrame.
    pub fn receive_craft_result(&mut self, result: SurvivalCraftResult) {
        if let Some(error) = result.error {
            self.refusals.push((result.recipe, error));
        }
    }

    /// The UIErrorsFrame lines of the refusals since the last call, named from the bags.
    pub fn take_errors(
        &mut self,
        owned: &BTreeMap<u32, u32>,
        item_name: impl Fn(u32) -> String,
    ) -> Vec<String> {
        std::mem::take(&mut self.refusals)
            .into_iter()
            .map(|(recipe, error)| self.craft_error_text(recipe, error, owned, &item_name))
            .collect()
    }

    /// GlobalStrings `SPELL_FAILED_REQUIRES_SPELL_FOCUS` / `SPELL_FAILED_TOTEMS`
    /// ("Requires %s") and `SPELL_FAILED_REAGENTS` ("Missing reagent: %s") with the
    /// recipe's names; other refusals keep their own text.
    pub fn craft_error_text(
        &self,
        recipe: u32,
        error: SurvivalCraftError,
        owned: &BTreeMap<u32, u32>,
        item_name: &impl Fn(u32) -> String,
    ) -> String {
        let recipe = self.recipe(recipe);
        let count = |item: &u32| owned.get(item).copied().unwrap_or(0);
        match (error, recipe) {
            (SurvivalCraftError::NeedsStation(station), _) => {
                format!("Requires {}", station_name(station))
            }
            (SurvivalCraftError::MissingTool, Some(recipe)) => {
                let missing = recipe.tools.iter().find(|tool| count(tool) == 0);
                missing.map_or_else(
                    || error.message().into(),
                    |&tool| format!("Requires {}", item_name(tool)),
                )
            }
            (SurvivalCraftError::MissingReagents, Some(recipe)) => {
                let missing = recipe
                    .reagents
                    .iter()
                    .find(|reagent| count(&reagent.item_id) < u32::from(reagent.count));
                missing.map_or_else(
                    || error.message().into(),
                    |reagent| format!("Missing reagent: {}", item_name(reagent.item_id)),
                )
            }
            _ => error.message().into(),
        }
    }

    /// The survival recipes as the ProfessionsFrame's book: one category per station,
    /// known recipes learned, unknown ones in the Retail unlearned groups.
    pub fn book(&self) -> ProfessionBook {
        let recipes = self
            .recipes
            .iter()
            .map(|recipe| Recipe {
                spell_id: recipe.id,
                skill_line: 0,
                profession: 0,
                category: station_name(recipe.station).into(),
                category_order: station_order(recipe.station),
                name: recipe.name.clone(),
                min_rank: u16::from(recipe.skill_level),
                trivial_low: 0,
                trivial_high: 0,
                output: Some((recipe.output.item_id, u32::from(recipe.output.count))),
                reagents: recipe
                    .reagents
                    .iter()
                    .map(|reagent| (reagent.item_id, u32::from(reagent.count)))
                    .collect(),
            })
            .collect();
        ProfessionBook {
            snapshot: ProfessionSnapshot {
                lines: Vec::new(),
                spells: self
                    .recipes
                    .iter()
                    .filter(|recipe| recipe.known)
                    .map(|recipe| recipe.id)
                    .collect(),
                recipe_sources: Vec::new(),
                favorites: Vec::new(),
            },
            recipes,
            ..Default::default()
        }
    }

    /// `C_TradeSkillUI.GetRecipeRequirements`: the station and tools the recipe needs,
    /// each with whether the survivor meets it.
    pub fn requirements(
        &self,
        recipe: u32,
        owned: &BTreeMap<u32, u32>,
        item_name: impl Fn(u32) -> String,
    ) -> Vec<(String, bool)> {
        let Some(recipe) = self.recipe(recipe) else {
            return Vec::new();
        };
        let station = match recipe.station {
            SurvivalCraftStation::Hand => None,
            SurvivalCraftStation::Campfire => {
                Some(("Campfire".to_string(), self.stations.campfire))
            }
            SurvivalCraftStation::Workbench => {
                Some(("Workbench".to_string(), self.stations.workbench))
            }
        };
        station
            .into_iter()
            .chain(
                recipe
                    .tools
                    .iter()
                    .map(|&tool| (item_name(tool), owned.get(&tool).copied().unwrap_or(0) > 0)),
            )
            .collect()
    }

    /// Whether the recipe's station and tools are met.
    pub fn requirements_met(&self, recipe: u32, owned: &BTreeMap<u32, u32>) -> bool {
        self.requirements(recipe, owned, |_| String::new())
            .iter()
            .all(|(_, met)| *met)
    }

    /// The craft request for `count` of `recipe`.
    pub fn craft(&self, recipe: u32, count: u32) -> Option<SurvivalCraft> {
        let recipe = self.recipe(recipe).filter(|recipe| recipe.known)?;
        Some(SurvivalCraft {
            recipe: recipe.id,
            count: u16::try_from(count).ok().filter(|&count| count > 0)?,
        })
    }
}

/// `PROFESSIONS_REQUIRED_TOOLS` ("Requires: %s", the label in `NORMAL_FONT_COLOR`) over
/// the requirements joined by ", ", unmet ones in `RED_FONT_COLOR`
/// (`StringUtil.JoinAlternatingConditionalColor`); empty without requirements.
pub fn required_tools_text(requirements: &[(String, bool)]) -> String {
    if requirements.is_empty() {
        return String::new();
    }
    let list: Vec<String> = requirements
        .iter()
        .map(|(name, met)| {
            if *met {
                name.clone()
            } else {
                format!("{RED_CODE}{name}|r")
            }
        })
        .collect();
    format!("{NORMAL_CODE}Requires:|r {}", list.join(", "))
}

#[cfg(test)]
#[path = "survival_scavenging_tests.rs"]
mod tests;
