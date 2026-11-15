//! Survival health host (game-server docs/specs/survival-mode.md sections 7, 19): the
//! server's `SurvivalHealth` drives the conditions row over the needs HUD, a Medic's
//! `SurvivalTriage` becomes a system chat line, and `SurvivalCorpseStashes` keeps the
//! group's corpse stashes. The row changes only when what it shows changes.

use game_engine_session::SessionScreen;
use game_engine_ui_model::survival_conditions::{SurvivalConditions, triage_line};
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
        self.survival_health.health = Some(health);
    }

    pub(crate) fn receive_survival_triage(&mut self, triage: SurvivalTriage) {
        let line = triage_line(&triage, self.survival_health.game_minute_secs());
        self.chat.model.receive_system_line(&line);
    }

    pub(crate) fn receive_survival_corpse_stashes(&mut self, stashes: SurvivalCorpseStashes) {
        self.survival_health.stashes = stashes;
    }

    /// Show the latest conditions in the world; leaving the world forgets them.
    pub(crate) fn update_survival_conditions(&mut self) -> Result<(), String> {
        let in_world = self.account.session.screen == SessionScreen::InWorld;
        if !in_world && self.survival_health.health.is_some() {
            self.survival_health.health = None;
            self.survival_health.stashes = SurvivalCorpseStashes::default();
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
