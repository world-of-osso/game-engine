//! Survival health host (game-server docs/specs/survival-mode.md sections 7, 19): the
//! server's `SurvivalHealth` drives the conditions row over the needs HUD, a Medic's
//! `SurvivalTriage` becomes a system chat line, and `SurvivalCorpseStashes` keeps the
//! group's corpse stashes. The row changes only when what it shows changes. A treatment
//! in progress runs on the player cast bar; a dead survivor's DEATH dialog names where
//! releasing takes it.

use game_engine_session::SessionScreen;
use game_engine_ui_model::death_flow::survival_release_text;
use game_engine_ui_model::item_catalog::item_catalog_entry;
use game_engine_ui_model::popup::PopupResult;
use game_engine_ui_model::survival_conditions::{SurvivalConditions, triage_line};
use game_engine_ui_model::survival_stashes::StashFlow;
use game_engine_ui_model::survival_treatment::TreatmentCast;
use godot::prelude::*;
use shared::protocol::{SurvivalCorpseStashes, SurvivalHealth, SurvivalTriage};

/// Real seconds per game minute until the first `SurvivalHealth` says (spec "Conventions").
const DEFAULT_GAME_MINUTE_SECS: f32 = 5.0;

#[derive(Default)]
pub(crate) struct SurvivalHealthHud {
    pub(crate) ui: Option<Gd<crate::ui::RegistryUi>>,
    health: Option<SurvivalHealth>,
    /// The row as last shown.
    shown: Option<SurvivalConditions>,
    pub(crate) stashes: SurvivalCorpseStashes,
    stash_flow: StashFlow,
    /// The treatment in progress, for the player cast bar.
    pub(crate) treatment: TreatmentCast,
}

impl SurvivalHealthHud {
    fn game_minute_secs(&self) -> f32 {
        self.health
            .as_ref()
            .map_or(DEFAULT_GAME_MINUTE_SECS, |health| health.game_minute_secs)
    }
}

impl crate::GameClient {
    pub(crate) fn receive_survival_health(&mut self, health: SurvivalHealth) {
        let release = health.release_to.as_ref().map(survival_release_text);
        self.death_flow.set_release_text(release);
        self.survival_health
            .treatment
            .receive(health.treating.as_ref(), |item| {
                item_catalog_entry(item).map_or_else(String::new, |entry| entry.name.clone())
            });
        self.survival_health.health = Some(health);
    }

    pub(crate) fn receive_survival_triage(&mut self, triage: SurvivalTriage) {
        let line = triage_line(&triage, self.survival_health.game_minute_secs());
        self.chat.model.receive_system_line(&line);
    }

    pub(crate) fn receive_survival_corpse_stashes(&mut self, stashes: SurvivalCorpseStashes) {
        self.survival_health.stashes = stashes;
        self.survival_health.stash_flow.receive();
    }

    /// Offer the corpse stash the living survivor stands by (spec 7 "Death").
    pub(crate) fn sync_stash_popup(&mut self) {
        let at = self.death_player_position();
        let alive = !self.death_flow.is_dead() && !self.death_flow.is_ghost();
        let own = self.account.session.selected_character_id;
        let hud = &mut self.survival_health;
        hud.stash_flow.sync_popup(
            &mut self.group_frames.popups,
            &hud.stashes,
            at.as_ref(),
            alive,
            own,
        );
    }

    pub(crate) fn dispatch_stash_popup_results(
        &mut self,
        results: &[PopupResult],
    ) -> Result<(), crate::frame_error::SessionError> {
        if let Some(stash) = self.survival_health.stash_flow.popup_results(results) {
            self.account.send_recover_corpse_stash(stash)?;
        }
        Ok(())
    }

    /// Show the latest conditions in the world; leaving the world forgets them.
    pub(crate) fn update_survival_conditions(&mut self) -> Result<(), String> {
        let in_world = self.account.session.screen == SessionScreen::InWorld;
        if !in_world && self.survival_health.health.is_some() {
            self.survival_health.health = None;
            self.survival_health.stashes = SurvivalCorpseStashes::default();
            self.survival_health.treatment = TreatmentCast::default();
            self.death_flow.set_release_text(None);
        }
        let Some(health) = self.survival_health.health.as_ref() else {
            if let Some(ui) = self.survival_health.ui.take() {
                ui.free();
            }
            self.survival_health.shown = None;
            return Ok(());
        };
        let conditions = SurvivalConditions::from_health(health);
        if self.survival_health.shown.as_ref() == Some(&conditions) {
            return Ok(());
        }
        self.extract_art(&conditions.texture_fdids());
        match self.survival_health.ui.as_mut() {
            Some(ui) => ui
                .bind_mut()
                .update_survival_conditions(conditions.clone())?,
            None => {
                let mut ui = crate::ui::RegistryUi::new_alloc();
                ui.set_name("SurvivalConditions");
                self.base_mut().add_child(&ui);
                // Under the needs HUD canvas: its ring tooltips open over this row.
                if let Some(needs) = self.survival_hud.ui.as_ref() {
                    let index = needs.get_index();
                    self.base_mut().move_child(&ui, index);
                }
                let shown = ui.bind_mut().show_survival_conditions(conditions.clone());
                if let Err(error) = shown {
                    ui.free();
                    return Err(error);
                }
                self.survival_health.ui = Some(ui);
            }
        }
        self.survival_health.shown = Some(conditions);
        Ok(())
    }
}
