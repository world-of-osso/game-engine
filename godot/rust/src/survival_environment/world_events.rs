//! A survival world's events on the client (game-server `docs/specs/survival-mode.md`
//! section 10 "World events", section 19): when the events under way change, each new
//! one's arrival shows (a raid warning with its sound and a chat line, or a radio report in
//! the TalkingHead frame) and each ended one's end line is a system line; news that comes
//! while the world loads waits for it. A blizzard whites out the sky (`event_look`), piles
//! the snow and fills the footprints; lightning that strikes nearby flashes the sky, and a
//! strike on the survivor is a raid warning. The radio forecast plays in the TalkingHead
//! frame (`talking_head.rs`); the shelter status reaches the needs HUD (`survival_hud.rs`).

use std::time::Instant;

use game_engine_core::ui_sound_kits::RAID_WARNING;
use game_engine_session::SessionScreen;
use game_engine_ui_model::chat_frame::add_system_line;
use game_engine_ui_model::raid_warning::WarningKind;
use game_engine_ui_model::survival_world_events::{
    EventShow, STRUCK_BY_LIGHTNING_TEXT, changes, report,
};
use godot::global::godot_error;
use shared::protocol::{SurvivalFlood, SurvivalLightningStrike, WorldEventNews, WorldEventState};

impl crate::GameClient {
    /// The events under way changed.
    pub(crate) fn receive_world_event_state(&mut self, state: WorldEventState) {
        let before = self.survival.receive_events(state.active);
        let news = changes(&before, self.survival.events());
        self.survival.pending_shows.extend(news);
        if let Some(minutes) = state.footprint_minutes {
            let minutes_per_second = self
                .survival
                .clock()
                .map_or(0.0, |clock| clock.minutes_per_second);
            self.survival
                .footprints
                .fill_within(minutes, minutes_per_second, Instant::now());
        }
    }

    /// A report from an event under way; it uses the server's radio or warning line.
    pub(crate) fn receive_world_event_news(&mut self, news: WorldEventNews) {
        self.survival.pending_shows.push(report(&news));
    }

    /// The flood zones and the world's running clock for their water surfaces.
    pub(crate) fn receive_survival_flood(&mut self, flood: SurvivalFlood) {
        self.survival.flood.receive(flood);
    }

    /// Lightning struck nearby: the sky flashes; a strike on the survivor is a warning.
    pub(crate) fn receive_lightning_strike(&mut self, strike: SurvivalLightningStrike) {
        self.survival.strike_lightning();
        let own = self.account.session.selected_character_id;
        if strike.struck_character_id.is_some() && strike.struck_character_id == own {
            let warning = EventShow::RaidWarning(STRUCK_BY_LIGHTNING_TEXT.into());
            self.survival.pending_shows.push(warning);
        }
    }

    /// News that came while the world loaded shows once it does.
    pub(super) fn show_world_event_news(&mut self) {
        let in_world = self.account.session.screen == SessionScreen::InWorld;
        if !in_world || self.survival.pending_shows.is_empty() {
            return;
        }
        for show in std::mem::take(&mut self.survival.pending_shows) {
            match show {
                EventShow::RaidWarning(text) => self.raid_warning(text),
                EventShow::Radio(line) => self.play_radio(line),
                EventShow::SystemLine(text) => add_system_line(&mut self.chat.model.log, &text),
            }
        }
    }

    /// `text` in the RaidWarningFrame and the chat, with the frame's sound (Retail
    /// `RaidWarningFrameMixin:OnEvent` CHAT_MSG_RAID_WARNING).
    fn raid_warning(&mut self, text: String) {
        add_system_line(&mut self.chat.model.log, &text);
        self.encounter.warnings.add(text, WarningKind::RaidWarning);
        if let Err(error) = self.play_ui_sound_kit(RAID_WARNING) {
            godot_error!("Raid warning sound: {error}");
        }
    }
}
