//! Survival story and prestige state (game-server `docs/specs/survival-mode.md` section 23):
//! the world-shared story's contribution collector and its reset offer. Presentation reuses
//! the Retail ContributionCollectionFrame, PlayerChoiceFrame and StaticPopup shapes; this
//! state holds only what the server sent and the choice the survivor made.

use crate::bag_data::InventoryState;
use crate::item_catalog::ItemCatalog;
use crate::minimap::{BlipKind, MinimapBlip};
use crate::survival_horde::RADIO_TEXTURE_KIT;
use crate::talking_head::TalkingHeadLine;
use crate::ui::screens::world_map_frame_component::{MapPin, MapPinType};
use crate::ui_map_data::{UiMapCatalog, map_type};
use game_engine_core::minimap_data::MinimapView;
use shared::protocol::{
    SurvivalContribute, SurvivalContributionCard, SurvivalContributionCollector,
    SurvivalContributionCollectorClosed, SurvivalContributionResult, SurvivalLegacyJournal,
    SurvivalPrestigeOffer, SurvivalPrestigeReset, SurvivalPrestigeResult,
    SurvivalStoryChapterEnded, SurvivalStoryPoi, SurvivalStoryPois,
};

/// One Retail ContributionTemplate card and the supply shown by its contribute button.
#[derive(Clone, Debug, PartialEq)]
pub struct ContributionCardView {
    pub card: SurvivalContributionCard,
    pub item_icon_fdid: u32,
    pub carried_count: u32,
    item_name: String,
    /// Retail ContributionStyle.StateName, e.g. "Under Construction".
    pub state_text: &'static str,
    pub state_color: [f32; 4],
    pub state_icon_atlas: &'static str,
    pub state_border_atlas: &'static str,
    pub state_banner_atlas: &'static str,
    pub state_bar_atlas: &'static str,
}

impl ContributionCardView {
    pub fn new(
        card: SurvivalContributionCard,
        item_icon_fdid: u32,
        item_name: &str,
        inventory: &InventoryState,
    ) -> Self {
        use shared::protocol::SurvivalContributionState as State;
        let (state_icon_atlas, state_border_atlas, state_banner_atlas, state_bar_atlas) =
            match card.state {
                State::None => ("", "Legionfall_GrayFrame", "Legionfall_GrayBanner", ""),
                State::Building => (
                    "Legionfall_CommandCenter_UnderConstruction",
                    "Legionfall_YellowFrame",
                    "Legionfall_Banner",
                    "_Legionfall_BarFill_UnderConstruction",
                ),
                State::Active => (
                    "Legionfall_CommandCenter_Completed",
                    "Legionfall_GreenFrame",
                    "Legionfall_Banner",
                    "_Legionfall_BarFill_Active",
                ),
                State::UnderAttack => (
                    "Legionfall_CommandCenter_UnderAttack",
                    "Legionfall_RedFrame",
                    "Legionfall_Banner",
                    "_Legionfall_BarFill_UnderAttack",
                ),
                State::Destroyed => (
                    "Legionfall_CommandCenter_Destroyed",
                    "Legionfall_GrayFrame",
                    "Legionfall_GrayBanner",
                    "_Legionfall_BarFill_Active",
                ),
            };
        Self {
            state_text: contribution_state_text(card.state),
            state_color: contribution_state_color(card.state),
            carried_count: count_carried_supply(inventory, card.item_id),
            item_name: item_name.to_owned(),
            card,
            item_icon_fdid,
            state_icon_atlas,
            state_border_atlas,
            state_banner_atlas,
            state_bar_atlas,
        }
    }

    pub fn requirement_tooltip(&self) -> String {
        if self.card.state != shared::protocol::SurvivalContributionState::Building {
            return String::new();
        }
        let amount = game_engine_core::status_text_data::break_up_large_numbers;
        crate::global_strings::require("CONTRIBUTION_TOOLTIP_PLAYER_ITEM_AMOUNT")
            .replace("%1$s", &amount(self.carried_count.into()))
            .replace("%2$s", &amount(self.card.item_count.into()))
            .replace("%3$s", &self.item_name)
    }
}

fn count_carried_supply(inventory: &InventoryState, item_id: u32) -> u32 {
    use shared::item_data::ItemDefinitionSource::Retail;
    inventory
        .slots
        .iter()
        .flatten()
        .filter(|slot| slot.item_id == item_id && slot.definition_source == Retail)
        .map(|slot| slot.count)
        .sum()
}

pub fn contribution_state_text(state: shared::protocol::SurvivalContributionState) -> &'static str {
    use shared::protocol::SurvivalContributionState as State;
    match state {
        State::None => "",
        State::Building => "Under Construction",
        State::Active => "Active",
        State::UnderAttack => "Under Attack",
        State::Destroyed => "Destroyed",
    }
}

/// ContributionStyle rows 1–4, StateColor (packed RGB); Blizzard_Contribution.lua uses
/// this colour for the state label, not the black parchment description colour.
fn contribution_state_color(state: shared::protocol::SurvivalContributionState) -> [f32; 4] {
    use shared::protocol::SurvivalContributionState as State;
    let rgb = match state {
        State::None => 0x00ff_ffff_u32,
        State::Building => 0x00ff_d100,
        State::Active => 0x001a_ff1a,
        State::UnderAttack => 0x00ff_1a1a,
        State::Destroyed => 0x007f_7f7f,
    };
    let byte_max = f32::from(u8::MAX);
    [
        ((rgb >> 16) & 0xff) as f32 / byte_max,
        ((rgb >> 8) & 0xff) as f32 / byte_max,
        (rgb & 0xff) as f32 / byte_max,
        1.0,
    ]
}

/// Retail ContributionCollectionFrame: 869 × 579, with one ContributionTemplate per card.
#[derive(Clone, Debug, PartialEq)]
pub struct ContributionFrameView {
    pub viewport: [f32; 2],
    pub cards: Vec<ContributionCardView>,
}

/// Retail PlayerChoiceFrame (600 × 544) with the selected legacy's text and option cards.
#[derive(Clone, Debug, PartialEq)]
pub struct LegacyChoiceView {
    pub viewport: [f32; 2],
    pub offer: SurvivalPrestigeOffer,
    pub page: usize,
    pub selected: Option<String>,
    pub error: Option<String>,
}

/// Retail StaticPopup confirmation of a prestige reset.
#[derive(Clone, Debug, PartialEq)]
pub struct ResetConfirmView {
    pub viewport: [f32; 2],
    pub title: String,
    pub text: String,
    pub legacy_name: String,
}

/// The InvasionAlertSystem chapter-completion toast.
#[derive(Clone, Debug, PartialEq)]
pub struct StoryChapterToastView {
    pub story: String,
    pub chapter: String,
    pub place: String,
    pub reward_line: String,
    pub icon_file_data_id: u32,
    pub alpha: f32,
}

pub use game_engine_core::ui_sound_kits::UI_SCENARIO_STAGE_END as CHAPTER_END_SOUND;
/// Retail AlertFrameSystems.lua: DungeonCompletionAlertFrameReward_SetRewardXP.
pub const EXPERIENCE_ICON: u32 = 894_556;

/// XP-only chapters do not depend on the item catalog. If a chapter awards items, wait
/// for their catalog and report unknown items rather than leaving the alert queue stuck.
pub fn chapter_toast(
    chapter: &SurvivalStoryChapterEnded,
    catalog: Option<&ItemCatalog>,
) -> Result<Option<StoryChapterToastView>, String> {
    let mut rewards = vec![format!("{} XP", chapter.experience)];
    if !chapter.items.is_empty() {
        let Some(catalog) = catalog else {
            return Ok(None);
        };
        for &(item, count) in &chapter.items {
            let name = &catalog
                .get(item)
                .ok_or_else(|| format!("story reward item {item} is not installed"))?
                .name;
            rewards.push(format!("{count} × {name}"));
        }
    }
    let icon = match chapter.items.first() {
        Some(&(item, _)) => catalog
            .and_then(|catalog| catalog.icon_fdid(item))
            .ok_or_else(|| format!("story reward item {item} has no icon"))?,
        None => EXPERIENCE_ICON,
    };
    Ok(Some(StoryChapterToastView {
        story: chapter.story.clone(),
        chapter: chapter.chapter.clone(),
        place: chapter.place.clone(),
        reward_line: rewards.join("  "),
        icon_file_data_id: icon,
        alpha: 0.0,
    }))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalStoryView {
    pub viewport: [f32; 2],
    pub collector: Option<ContributionFrameView>,
    pub choice: Option<LegacyChoiceView>,
    pub confirm: Option<ResetConfirmView>,
    pub toast: Option<StoryChapterToastView>,
}

/// An approved story radio line in Retail's TalkingHead frame. The text and speaker arrive
/// from the server's approved strings table; timing follows the existing horde radio.
pub fn radio_line(radio: &shared::protocol::SurvivalRadio) -> TalkingHeadLine {
    const BASE_SECS: f32 = 3.0;
    const WORDS_PER_SEC: f32 = 3.5;
    const MIN_SECS: f32 = 8.0;
    const MAX_SECS: f32 = 20.0;
    let words = radio.text.split_whitespace().count() as f32;
    TalkingHeadLine {
        name: radio.speaker_name.clone(),
        text: radio.text.clone(),
        display_id: radio.speaker_display_id,
        duration: (BASE_SECS + words / WORDS_PER_SEC).clamp(MIN_SECS, MAX_SECS),
        texture_kit: RADIO_TEXTURE_KIT,
    }
}

/// Retail AreaPOIDataProvider acquires pins only for the selected map. Do not show town
/// pins on the world map; use the same map assignment as the player's other map pins.
pub fn story_map_pins(catalog: &UiMapCatalog, map: u32, pois: &[SurvivalStoryPoi]) -> Vec<MapPin> {
    if catalog
        .map(map)
        .is_none_or(|info| info.kind == map_type::WORLD)
    {
        return Vec::new();
    }
    pois.iter()
        .filter_map(|poi| {
            let [x, y] = catalog.map_position(map, poi.map_id, poi.position)?;
            Some(MapPin {
                pin_type: MapPinType::StoryAreaPoi,
                quest_id: None,
                label: poi.label.clone(),
                badge: String::new(),
                x,
                y,
            })
        })
        .collect()
}

pub fn story_minimap_blips(
    view: &MinimapView,
    map: u32,
    pois: &[SurvivalStoryPoi],
) -> Vec<MinimapBlip> {
    pois.iter()
        // A criterion can have several places. Use each pin's index in the received
        // snapshot, before clipping, so they keep separate native frame identities.
        .enumerate()
        .filter(|(_, poi)| poi.map_id == map)
        .filter_map(|(index, poi)| {
            let [x, y, _] = poi.position;
            let offset = view.blip_offset([x, -y])?;
            Some(MinimapBlip {
                unit: index as u64,
                kind: BlipKind::StoryAreaPoi,
                offset,
            })
        })
        .collect()
}

/// `AreaPOIPinMixin` displays the name on hover, at the normal map pin size.
pub fn story_area_poi_name_at(pins: &[MapPin], uv: [f32; 2], [w, h]: [f32; 2]) -> Option<&str> {
    let radius = MapPinType::StoryAreaPoi.size() / 2.0;
    pins.iter()
        .rev()
        .find(|pin| {
            let dx = (uv[0] - pin.x) * w;
            let dy = (uv[1] - pin.y) * h;
            pin.pin_type == MapPinType::StoryAreaPoi && dx.abs() <= radius && dy.abs() <= radius
        })
        .map(|pin| pin.label.as_str())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalStoryState {
    pub collector: Option<SurvivalContributionCollector>,
    pub contribution_results: Vec<SurvivalContributionResult>,
    pub chapter_ends: Vec<SurvivalStoryChapterEnded>,
    pois: Option<SurvivalStoryPois>,
    legacy_journal: Option<SurvivalLegacyJournal>,
    pub prestige_offer: Option<SurvivalPrestigeOffer>,
    pub selected_legacy: Option<String>,
    /// The survivor picked a legacy and is reading the confirm popup.
    pub confirming_reset: bool,
    pub prestige_result: Option<SurvivalPrestigeResult>,
    pub error: Option<String>,
    pub choice_page: usize,
}

impl SurvivalStoryState {
    pub fn receive_collector(&mut self, collector: SurvivalContributionCollector) {
        self.collector = Some(collector);
    }

    pub fn receive_collector_closed(&mut self, closed: SurvivalContributionCollectorClosed) {
        if self
            .collector
            .as_ref()
            .is_some_and(|collector| collector.object == closed.object)
        {
            self.collector = None;
        }
    }

    pub fn receive_contribution_result(&mut self, result: SurvivalContributionResult) {
        self.contribution_results.push(result);
    }

    pub fn take_contribution_results(&mut self) -> Vec<SurvivalContributionResult> {
        std::mem::take(&mut self.contribution_results)
    }

    pub fn receive_pois(&mut self, snapshot: SurvivalStoryPois) {
        self.pois = Some(snapshot);
    }

    pub fn pois(&self, world_id: Option<u16>) -> &[SurvivalStoryPoi] {
        self.pois
            .as_ref()
            .filter(|snapshot| Some(snapshot.world_id) == world_id)
            .map_or(&[], |snapshot| snapshot.pois.as_slice())
    }

    pub fn receive_legacy_journal(&mut self, journal: SurvivalLegacyJournal) {
        self.legacy_journal = Some(journal);
    }

    /// The list belongs to both the selected character and its current campaign.
    pub fn legacy_journal(
        &self,
        character_id: u64,
        world_id: u16,
    ) -> Option<&SurvivalLegacyJournal> {
        self.legacy_journal
            .as_ref()
            .filter(|entry| entry.character_id == character_id && entry.world_id == world_id)
    }

    pub fn receive_chapter_end(&mut self, chapter: SurvivalStoryChapterEnded) {
        self.chapter_ends.push(chapter);
    }

    pub fn take_chapter_ends(&mut self) -> Vec<SurvivalStoryChapterEnded> {
        std::mem::take(&mut self.chapter_ends)
    }

    pub fn contribute(&self, contribution_id: u32) -> Option<SurvivalContribute> {
        self.collector
            .as_ref()?
            .cards
            .iter()
            .any(|card| card.contribution_id == contribution_id && card.can_contribute)
            .then_some(SurvivalContribute { contribution_id })
    }

    pub fn close_collector(
        &mut self,
    ) -> Option<shared::protocol::SurvivalCloseContributionCollector> {
        self.collector
            .take()
            .map(|_| shared::protocol::SurvivalCloseContributionCollector)
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    pub fn receive_prestige_offer(&mut self, offer: SurvivalPrestigeOffer) {
        self.prestige_offer = Some(offer);
        self.choice_page = 0;
        self.selected_legacy = None;
        self.confirming_reset = false;
        self.prestige_result = None;
        self.error = None;
    }

    pub fn receive_prestige_refusal(&mut self, reason: String) {
        self.error = Some(reason);
    }

    /// Select one of the offered legacy perks. Other keys are refused.
    pub fn choice_page_count(&self) -> usize {
        self.prestige_offer
            .as_ref()
            .map_or(0, |offer| offer.choices.len().div_ceil(6))
    }

    pub fn set_choice_page(&mut self, page: usize) {
        let pages = self.choice_page_count();
        if pages > 0 {
            self.choice_page = page.min(pages - 1);
        }
    }

    pub fn previous_choice_page(&mut self) {
        self.choice_page = self.choice_page.saturating_sub(1);
    }

    pub fn next_choice_page(&mut self) {
        let pages = self.choice_page_count();
        if pages > 0 {
            self.choice_page = (self.choice_page + 1).min(pages - 1);
        }
    }

    pub fn choose_legacy(&mut self, key: &str) -> bool {
        let offered = self
            .prestige_offer
            .as_ref()
            .is_some_and(|offer| offer.choices.iter().any(|choice| choice.key == key));
        if offered {
            self.selected_legacy = Some(key.to_string());
            self.confirming_reset = true;
        }
        offered
    }

    pub fn cancel_confirmation(&mut self) {
        self.confirming_reset = false;
        self.selected_legacy = None;
    }

    /// Confirm only the legacy perk shown in the open offer.
    pub fn confirm_reset(&mut self) -> Option<SurvivalPrestigeReset> {
        if !self.confirming_reset {
            return None;
        }
        let legacy = self.selected_legacy.as_deref()?;
        let was_offered = self
            .prestige_offer
            .as_ref()?
            .choices
            .iter()
            .any(|choice| choice.key == legacy);
        was_offered.then(|| SurvivalPrestigeReset {
            legacy: legacy.to_string(),
        })
    }

    pub fn receive_prestige_result(&mut self, result: SurvivalPrestigeResult) {
        if result.ok {
            self.prestige_offer = None;
            self.selected_legacy = None;
            self.confirming_reset = false;
        } else if !result.error.is_empty() {
            self.error = Some(result.error.clone());
            self.confirming_reset = false;
        }
        self.prestige_result = Some(result);
    }

    pub fn close_prestige(&mut self) {
        self.prestige_offer = None;
        self.selected_legacy = None;
        self.confirming_reset = false;
        self.error = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::{
        SurvivalContributionCard, SurvivalContributionResultCode, SurvivalContributionState,
        SurvivalLegacyChoice, SurvivalRadio,
    };

    fn card(can_contribute: bool) -> SurvivalContributionCard {
        SurvivalContributionCard {
            contribution_id: 4,
            name: "Stock the inn".into(),
            description: "Food and timber.".into(),
            state: SurvivalContributionState::Building,
            state_amount: 0.25,
            item_id: 4470,
            item_count: 1,
            can_contribute,
            current: 25,
            required: 100,
            mine: 10,
            group: 25,
        }
    }

    fn offer() -> SurvivalPrestigeOffer {
        SurvivalPrestigeOffer {
            object: 15,
            title: "Choose a Legacy".into(),
            confirm: "You start over at level 1 in Campaign 2.".into(),
            choices: vec![SurvivalLegacyChoice {
                key: "quick_study".into(),
                name: "Quick Study".into(),
                description: "Your skills gain 10% more experience.".into(),
                icon_file_data_id: 133741,
            }],
        }
    }

    #[test]
    fn story_radio_uses_the_server_approved_line_and_speaker() {
        let radio = SurvivalRadio {
            world_id: 1,
            sent_at: 2_880.0,
            speaker_name: "Marshal Dughan".into(),
            speaker_display_id: 1985,
            text: "This is Marshal Dughan in Goldshire.".into(),
        };
        let line = radio_line(&radio);
        assert_eq!(line.name, radio.speaker_name);
        assert_eq!(line.text, radio.text);
        assert_eq!(line.display_id, radio.speaker_display_id);
        assert_eq!(line.texture_kit, RADIO_TEXTURE_KIT);
        assert!((8.0..=20.0).contains(&line.duration));
    }

    #[test]
    fn collector_closes_only_when_its_object_closes_and_contributions_follow_the_cards() {
        let mut state = SurvivalStoryState::default();
        state.receive_collector(SurvivalContributionCollector {
            object: 15,
            name: "Lion's Pride Stockpile".into(),
            cards: vec![card(true), card(false)],
        });
        assert_eq!(
            state.contribute(4),
            Some(SurvivalContribute { contribution_id: 4 })
        );
        state.collector.as_mut().unwrap().cards[0].can_contribute = false;
        assert_eq!(state.contribute(4), None);
        state.receive_contribution_result(SurvivalContributionResult {
            contribution_id: 4,
            result: SurvivalContributionResultCode::Success,
            points: 10,
        });
        assert_eq!(state.take_contribution_results().len(), 1);
        state.receive_collector_closed(SurvivalContributionCollectorClosed { object: 16 });
        assert!(state.collector.is_some());
        state.receive_collector_closed(SurvivalContributionCollectorClosed { object: 15 });
        assert!(state.collector.is_none());
    }

    #[test]
    fn prestige_confirmation_can_only_send_the_selected_offered_legacy() {
        let mut state = SurvivalStoryState::default();
        state.receive_prestige_offer(offer());
        assert!(!state.choose_legacy("flying"));
        assert!(state.confirm_reset().is_none());
        assert!(state.choose_legacy("quick_study"));
        assert_eq!(
            state.confirm_reset(),
            Some(SurvivalPrestigeReset {
                legacy: "quick_study".into()
            })
        );
        state.cancel_confirmation();
        assert!(state.confirm_reset().is_none());
        assert!(state.choose_legacy("quick_study"));
        state.receive_prestige_result(SurvivalPrestigeResult {
            ok: true,
            error: String::new(),
        });
        assert!(state.prestige_offer.is_none());
    }
}
