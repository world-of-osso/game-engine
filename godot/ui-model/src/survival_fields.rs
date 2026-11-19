//! Survival farming and fishing on the client (game-server `docs/specs/survival-mode.md`
//! 13 "Farming", 14 "Fishing"; game-engine `docs/specs/survival-fields-client.md`): field
//! work and the fishing channel on the player cast bar, the state of nearby farm plots for
//! their tooltips, the reel's tension for the tension bar, and the UIErrorsFrame lines of
//! refusals.

use std::collections::BTreeMap;

use shared::casting::CastState;
use shared::protocol::{
    SurvivalActionState, SurvivalFarmPlot, SurvivalFieldError, SurvivalFieldWork,
    SurvivalFieldWorkFailed, SurvivalFieldWorkProgress, SurvivalFishing, SurvivalFishingEnd,
    SurvivalFishingState, SurvivalPlotStage, SurvivalPlotStall, SurvivalReel, SurvivalReelTension,
    SurvivalWoodcuttingFailed, SurvivalWoodcuttingProgress,
};

use crate::fishing_tension_component::{FishingTensionState, Moved, TugOfWar};

/// Retail Fishing (spell 131476, the channel of a cast with its bobber,
/// `ui_profession_fishing`): the fishing channel's bar.
pub const FISHING_SPELL: u32 = 131_476;
/// Client-only cast bar IDs for field actions without a Retail spell. Keep this range
/// separate from `survival_bases` (build 0x5357_0000, repair 0x5358_0000).
const FIELD_CAST_BASE: u32 = 0x5359_0000;
/// Game minutes per hour and day (spec 10: a game day lasts 1440 game minutes).
const MINUTES_PER_HOUR: u32 = 60;
const MINUTES_PER_DAY: u32 = 1440;
/// Seconds the arrow beside the tension marker shows after a move (`LeftArrowAnim`: 0.1 s
/// in, 0.9 s held).
const ARROW_SECS: f32 = 1.0;

/// The name and icon item of field work without a Retail spell.
fn field_work_text(work: SurvivalFieldWork) -> Option<&'static str> {
    Some(match work {
        SurvivalFieldWork::Till { .. } => "Till Soil",
        SurvivalFieldWork::Plant { .. } => "Planting",
        SurvivalFieldWork::Water { .. } => "Watering",
        SurvivalFieldWork::Spray { .. } => "Spraying",
        SurvivalFieldWork::PickPests { .. } => "Picking Pests",
        SurvivalFieldWork::Cover { .. } => "Covering Crop",
        SurvivalFieldWork::Harvest { .. } => "Harvest",
        SurvivalFieldWork::Clear { .. } => "Clearing Crop",
        SurvivalFieldWork::Forage => "Forage",
        SurvivalFieldWork::CutIce => "Cutting Ice",
        SurvivalFieldWork::SetTrap { .. } => "Setting Trap",
        SurvivalFieldWork::EmptyTrap { .. } => "Emptying Trap",
        SurvivalFieldWork::TendRack { .. } => "Tending Rack",
        SurvivalFieldWork::Climb { up: true, .. } => "Climb Up",
        SurvivalFieldWork::Climb { up: false, .. } => "Climb Down",
        SurvivalFieldWork::Story { .. } | SurvivalFieldWork::Consume { .. } => return None,
        SurvivalFieldWork::BoilWaterskin { .. } => {
            shared::protocol::CampCraftingText::BoilCast.approved()
        }
    })
}

fn work_index(work: SurvivalFieldWork) -> u32 {
    match work {
        SurvivalFieldWork::Till { .. } => 0,
        SurvivalFieldWork::Plant { .. } => 1,
        SurvivalFieldWork::Water { .. } => 2,
        SurvivalFieldWork::Spray { .. } => 3,
        SurvivalFieldWork::PickPests { .. } => 4,
        SurvivalFieldWork::Cover { .. } => 5,
        SurvivalFieldWork::Harvest { .. } => 6,
        SurvivalFieldWork::Clear { .. } => 7,
        SurvivalFieldWork::Forage => 8,
        SurvivalFieldWork::CutIce => 9,
        SurvivalFieldWork::SetTrap { .. } => 10,
        SurvivalFieldWork::EmptyTrap { .. } => 11,
        SurvivalFieldWork::TendRack { .. } => 12,
        SurvivalFieldWork::Climb { .. } => 13,
        SurvivalFieldWork::Story { .. } => 14,
        SurvivalFieldWork::BoilWaterskin { .. } => 15,
        SurvivalFieldWork::Consume { .. } => 16,
    }
}

/// The cast bar ID of `progress`: its Retail spell, or a survival ID per kind of work.
pub fn field_cast_id(progress: &SurvivalFieldWorkProgress) -> u32 {
    progress
        .spell
        .unwrap_or_else(|| FIELD_CAST_BASE + work_index(progress.work))
}

/// The item whose icon a field work without a Retail spell shows.
pub fn field_work_item(work: SurvivalFieldWork) -> Option<u32> {
    match work {
        SurvivalFieldWork::Plant { seed, .. } => Some(seed),
        SurvivalFieldWork::SetTrap { item } | SurvivalFieldWork::Consume { item } => Some(item),
        // Hatchet (853), Bolt of Linen Cloth (2996), Tuskarr Fishing Net (127894), Toasted
        // Fish Jerky (81402): the tools and products of the work.
        SurvivalFieldWork::CutIce => Some(853),
        SurvivalFieldWork::Cover { .. } => Some(2996),
        SurvivalFieldWork::EmptyTrap { .. } => Some(127_894),
        SurvivalFieldWork::TendRack { .. } => Some(81_402),
        SurvivalFieldWork::BoilWaterskin { .. } => Some(shared::protocol::SURVIVAL_WATERSKIN_ITEM),
        _ => None,
    }
}

/// A refusal waiting for the UIErrorsFrame.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldError {
    /// `SPELL_FAILED_TOTEMS` ("Requires %s") with the item's name.
    MissingTool(u32),
    Text(&'static str),
    Story(String),
}

/// Where the survivor's fishing stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FishingPhase {
    Cast,
    Bite,
    Reeling,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Fishing {
    bobber: u64,
    phase: FishingPhase,
}

/// What the server told this survivor about its farming and fishing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalFieldsState {
    /// Nearby plots by their soil object.
    plots: BTreeMap<u64, SurvivalFarmPlot>,
    /// Crop object → its plot's soil object.
    crops: BTreeMap<u64, u64>,
    /// The running field work, or the fishing channel, as a cast for the player bar.
    cast: Option<(CastState, Option<u32>)>,
    /// Ended casts the cast bar has not shown yet: `(cast ID, interrupted)`.
    ended: Vec<(u32, bool)>,
    errors: Vec<FieldError>,
    /// Fish landed since the host last printed them (`LOOT_ITEM_SELF`).
    caught: Vec<u32>,
    fishing: Option<Fishing>,
    tension: Option<SurvivalReelTension>,
    moved: Option<(Moved, f32)>,
    /// The reel state last sent.
    reel_sent: Option<bool>,
    /// The item icon of the last cast without a Retail spell: `(cast ID, item)`, kept
    /// through the bar's finish fade.
    shown_item: Option<(u32, u32)>,
    /// The tree being felled (its object), while the felling runs.
    felling: Option<u64>,
}

impl SurvivalFieldsState {
    pub fn receive_plot(&mut self, plot: SurvivalFarmPlot) {
        self.crops.retain(|_, soil| *soil != plot.object);
        if let Some(crop) = plot.crop_object {
            self.crops.insert(crop, plot.object);
        }
        self.plots.insert(plot.object, plot);
    }

    /// The plot an object (its soil or its crop) belongs to.
    pub fn plot(&self, object: u64) -> Option<&SurvivalFarmPlot> {
        let soil = self.crops.get(&object).copied().unwrap_or(object);
        self.plots.get(&soil)
    }

    /// Field work started, completed or was interrupted.
    pub fn receive_progress(&mut self, progress: SurvivalFieldWorkProgress) {
        let id = field_cast_id(&progress);
        match progress.state {
            SurvivalActionState::Started { duration_ms } => {
                self.start_work_cast(id, duration_ms, progress);
            }
            SurvivalActionState::Completed | SurvivalActionState::Interrupted => {
                if self.cast_id() == Some(id) {
                    self.cast = None;
                }
                self.ended
                    .push((id, progress.state == SurvivalActionState::Interrupted));
            }
        }
    }

    fn start_work_cast(&mut self, id: u32, duration_ms: u32, progress: SurvivalFieldWorkProgress) {
        let duration = duration_ms as f32 / 1000.0;
        let mut cast = CastState::normal(id, 0, duration, true);
        let item = match progress.work {
            SurvivalFieldWork::Consume { item } => {
                cast = CastState::channel(id, 0, duration, 0.0, true);
                Some(item)
            }
            SurvivalFieldWork::Story { .. } => {
                let Some(story) = progress.story else { return };
                cast.spell_name = story.title;
                Some(story.icon_item)
            }
            _ if progress.spell.is_some() => None,
            work => {
                let Some(name) = field_work_text(work) else {
                    return;
                };
                cast.spell_name = name.into();
                field_work_item(work).or_else(|| self.harvested_crop(work))
            }
        };
        self.end_cast(false);
        self.shown_item = item.map(|item| (id, item));
        self.cast = Some((cast, item));
    }

    /// The crop a harvest gathers, whose icon the cast bar shows when the crop has no
    /// Retail harvest spell (a survival server-defined crop such as spinach).
    fn harvested_crop(&self, work: SurvivalFieldWork) -> Option<u32> {
        match work {
            SurvivalFieldWork::Harvest { object } => self.plot(object)?.crop,
            _ => None,
        }
    }

    pub fn receive_failed(&mut self, failed: SurvivalFieldWorkFailed) {
        self.errors.push(match failed.error {
            SurvivalFieldError::MissingTool { item } => FieldError::MissingTool(item),
            SurvivalFieldError::Story(text) => FieldError::Story(text),
            error => FieldError::Text(error.message().expect("ordinary field error has text")),
        });
    }

    /// Felling a tree started, completed or was interrupted: Retail Harvesting Timber
    /// (spell 269331) on the cast bar for the strikes the tree still needs.
    pub fn receive_felling(&mut self, progress: SurvivalWoodcuttingProgress) {
        match progress.state {
            SurvivalActionState::Started { duration_ms } => {
                self.end_cast(false);
                let duration = duration_ms as f32 / 1000.0;
                let cast = CastState::normal(progress.spell, 0, duration, true);
                self.cast = Some((cast, None));
                self.felling = Some(progress.tree);
            }
            SurvivalActionState::Completed | SurvivalActionState::Interrupted => {
                if self.felling.take().is_some() && self.cast_id() == Some(progress.spell) {
                    self.cast = None;
                }
                self.ended.push((
                    progress.spell,
                    progress.state == SurvivalActionState::Interrupted,
                ));
            }
        }
    }

    pub fn receive_felling_failed(&mut self, failed: SurvivalWoodcuttingFailed) {
        self.errors.push(FieldError::Text(failed.error.message()));
    }

    /// Whether the survivor is felling a tree.
    pub fn felling(&self) -> bool {
        self.felling.is_some()
    }

    fn cast_id(&self) -> Option<u32> {
        self.cast.as_ref().map(|(cast, _)| cast.spell_id)
    }

    fn end_cast(&mut self, interrupted: bool) {
        if let Some((cast, _)) = self.cast.take() {
            self.ended.push((cast.spell_id, interrupted));
        }
    }

    /// The fishing cast changed: the channel runs while the bobber waits for and shows a
    /// bite; reeling replaces it with the tension bar; an end other than a catch shows
    /// its text.
    pub fn receive_fishing(&mut self, fishing: SurvivalFishing) {
        match fishing.state {
            SurvivalFishingState::Cast { bobber, wait_ms } => {
                self.end_cast(false);
                let duration = wait_ms as f32 / 1000.0;
                let cast = CastState::channel(FISHING_SPELL, 0, duration, duration, true);
                self.cast = Some((cast, None));
                self.fishing = Some(Fishing {
                    bobber,
                    phase: FishingPhase::Cast,
                });
            }
            SurvivalFishingState::Bite { bobber, .. } => {
                self.fishing = Some(Fishing {
                    bobber,
                    phase: FishingPhase::Bite,
                });
            }
            SurvivalFishingState::Reeling { bobber } => {
                if self.cast_id() == Some(FISHING_SPELL) {
                    self.end_cast(false);
                }
                self.fishing = Some(Fishing {
                    bobber,
                    phase: FishingPhase::Reeling,
                });
            }
            SurvivalFishingState::Ended(end) => {
                if self.cast_id() == Some(FISHING_SPELL) {
                    let interrupted = !matches!(end, SurvivalFishingEnd::Caught { .. });
                    self.end_cast(interrupted);
                }
                self.fishing = None;
                self.tension = None;
                self.moved = None;
                self.reel_sent = None;
                if let Some(text) = end.message() {
                    self.errors.push(FieldError::Text(text));
                }
                if let SurvivalFishingEnd::Caught { item } = end {
                    self.caught.push(item);
                }
            }
            SurvivalFishingState::Refused(refusal) => {
                self.errors.push(FieldError::Text(refusal.message()));
            }
        }
    }

    pub fn receive_tension(&mut self, tension: SurvivalReelTension) {
        if let Some(last) = self.tension {
            let delta = tension.tension - last.tension;
            if delta.abs() > f32::EPSILON {
                let way = if delta < 0.0 {
                    Moved::Left
                } else {
                    Moved::Right
                };
                self.moved = Some((way, ARROW_SECS));
            }
        }
        self.tension = Some(tension);
    }

    /// One frame of the running cast's clock and the arrow's.
    pub fn advance(&mut self, seconds: f32) {
        if let Some((cast, _)) = &mut self.cast {
            cast.elapsed = (cast.elapsed + seconds).min(cast.duration);
        }
        if let Some((_, left)) = &mut self.moved {
            *left -= seconds;
            if *left <= 0.0 {
                self.moved = None;
            }
        }
    }

    /// The running field work or fishing channel as the player's cast, with the item
    /// whose icon it shows when it has no Retail spell.
    pub fn cast(&self) -> Option<(&CastState, Option<u32>)> {
        self.cast.as_ref().map(|(cast, item)| (cast, *item))
    }

    /// Whether field work (not the fishing channel or a felling) runs.
    pub fn working(&self) -> bool {
        self.felling.is_none() && self.cast_id().is_some_and(|id| id != FISHING_SPELL)
    }

    pub fn fishing(&self) -> Option<FishingPhase> {
        self.fishing.map(|fishing| fishing.phase)
    }

    pub fn bobber(&self) -> Option<u64> {
        self.fishing.map(|fishing| fishing.bobber)
    }

    pub fn take_ended(&mut self) -> Vec<(u32, bool)> {
        std::mem::take(&mut self.ended)
    }

    /// The item whose icon the cast bar `cast_id` shows, while it or its fade lasts.
    pub fn cast_item(&self, cast_id: u32) -> Option<u32> {
        self.shown_item
            .filter(|(shown, _)| *shown == cast_id)
            .map(|(_, item)| item)
    }

    /// The UIErrorsFrame lines of the refusals since the last call, items named by
    /// `item_name`.
    pub fn take_errors(&mut self, item_name: impl Fn(u32) -> String) -> Vec<String> {
        std::mem::take(&mut self.errors)
            .into_iter()
            .map(|error| match error {
                FieldError::MissingTool(item) => format!("Requires {}", item_name(item)),
                FieldError::Text(text) => text.to_string(),
                FieldError::Story(text) => text,
            })
            .collect()
    }

    /// The fish landed since the last call, for the chat's `You receive loot:` lines.
    pub fn take_caught(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.caught)
    }

    /// The tension bar while a fish is on the line.
    pub fn tension_bar(&self) -> FishingTensionState {
        let shown = self
            .tension
            .filter(|_| self.fishing() == Some(FishingPhase::Reeling))
            .map(|tension| TugOfWar {
                value: tension.tension,
                neutral_center: (tension.low + tension.high) / 2.0,
                neutral_size: tension.high - tension.low,
                moved: self.moved.map(|(way, _)| way),
            });
        FishingTensionState {
            shown,
            ..FishingTensionState::default()
        }
    }

    /// The reel request when the held state changed while reeling.
    pub fn reel(&mut self, held: bool) -> Option<SurvivalReel> {
        if self.fishing() != Some(FishingPhase::Reeling) || self.reel_sent == Some(held) {
            return None;
        }
        self.reel_sent = Some(held);
        Some(SurvivalReel { held })
    }
}

/// A span of game minutes as Retail's `SecondsToTime` spells it: the two largest units
/// ("1 Day 4 Hr", "3 Hr 20 Min", "45 Min").
pub fn game_time_text(minutes: u32) -> String {
    let days = minutes / MINUTES_PER_DAY;
    let hours = minutes % MINUTES_PER_DAY / MINUTES_PER_HOUR;
    let mins = minutes % MINUTES_PER_HOUR;
    let unit = |count: u32, one: &str, many: &str| {
        format!("{count} {}", if count == 1 { one } else { many })
    };
    let parts: Vec<String> = [
        (days, "Day", "Days"),
        (hours, "Hr", "Hr"),
        (mins, "Min", "Min"),
    ]
    .into_iter()
    .skip_while(|(count, ..)| *count == 0)
    .take(2)
    .filter(|(count, ..)| *count > 0)
    .map(|(count, one, many)| unit(count, one, many))
    .collect();
    if parts.is_empty() {
        "0 Min".into()
    } else {
        parts.join(" ")
    }
}

/// A plot tooltip line and whether it warns (`RED_FONT_COLOR`) or not
/// (`HIGHLIGHT_FONT_COLOR`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlotLine {
    pub text: String,
    pub warning: bool,
}

/// The lines under a plot's name in its tooltip: how far the crop is and what it needs.
pub fn plot_tooltip_lines(plot: &SurvivalFarmPlot) -> Vec<PlotLine> {
    let line = |text: String, warning: bool| PlotLine { text, warning };
    let mut lines = Vec::new();
    match plot.stage {
        SurvivalPlotStage::Untilled => lines.push(line("Till the soil with a hoe.".into(), false)),
        SurvivalPlotStage::Tilled => lines.push(line("Ready to plant.".into(), false)),
        SurvivalPlotStage::Withered => {
            lines.push(line("The crop has withered.".into(), true));
        }
        SurvivalPlotStage::Ripe => {
            lines.push(line("Ready to harvest.".into(), false));
            if let Some(minutes) = plot.withers_in {
                lines.push(line(
                    format!("Withers in {}", game_time_text(minutes)),
                    false,
                ));
            }
        }
        _ => {
            let percent = (plot.growth * 100.0).floor() as u32;
            lines.push(line(format!("Growth: {percent}%"), false));
            if let Some(minutes) = plot.ripens_in {
                lines.push(line(format!("Ripe in {}", game_time_text(minutes)), false));
            }
            lines.push(if plot.watered {
                line("Watered today".into(), false)
            } else {
                line("Needs water".into(), true)
            });
        }
    }
    match plot.stall {
        Some(SurvivalPlotStall::Winter) => {
            lines.push(line("Nothing grows in winter.".into(), true));
        }
        Some(SurvivalPlotStall::OutOfSeason) => {
            lines.push(line("Out of season: not growing".into(), true));
        }
        _ => {}
    }
    if plot.infested {
        lines.push(line("Infested: half the harvest".into(), true));
    }
    if plot.covered {
        lines.push(line("Covered against frost".into(), false));
    }
    lines
}

#[cfg(test)]
#[path = "survival_fields_tests.rs"]
mod tests;
