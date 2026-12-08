//! Native PvP queue, entry dialog, objective HUD and match score/results.
use crate::{
    GameClient,
    frame_error::FrameError,
    rebuild_guard::{self, Rebuild},
    ui::RegistryUi,
};
use game_engine_core::input_bindings_data::InputAction;
use game_engine_session::SessionScreen;
use game_engine_ui_pvp::battleground::{PvpView, pvp_screen};
use godot::prelude::*;
use ui_toolkit::atlas::{ActiveSkin, thread_skin};

#[derive(Default)]
pub(crate) struct BattlegroundUi {
    pub(crate) view: PvpView,
    pub(crate) ui: Option<Gd<RegistryUi>>,
    art_view: Option<(ActiveSkin, PvpView)>,
}
impl BattlegroundUi {
    fn discover_changed_art(&mut self) -> Option<Vec<u32>> {
        let skin = thread_skin();
        if self
            .art_view
            .as_ref()
            .is_some_and(|(last_skin, last_view)| *last_skin == skin && *last_view == self.view)
        {
            return None;
        }
        rebuild_guard::count_detail(Rebuild::UiTree, 1, || Some("PvP art discovery".into()));
        let fdids = crate::quests::screen_texture_fdids(self.view.clone(), pvp_screen);
        self.art_view = Some((skin, self.view.clone()));
        Some(fdids)
    }

    pub(crate) fn visit_uis(
        &mut self,
        visit: &mut impl FnMut(&mut Gd<RegistryUi>) -> Result<(), String>,
    ) -> Result<(), String> {
        if let Some(ui) = &mut self.ui {
            visit(ui)?;
        }
        Ok(())
    }
}
impl GameClient {
    /// PVPUIFrame and PVPMatch ScrollBoxes use the host-routed wheel/thumb/stepper input.
    pub(super) fn battleground_pointer(&mut self, event: &Gd<godot::classes::InputEvent>) -> bool {
        if self.game_menu_ui.is_some() {
            return false;
        }
        let Some(ui) = self.battleground.ui.as_mut() else {
            return false;
        };
        let taken = ui.bind_mut().scroll_list_input(event);
        match taken {
            Ok(false) => false,
            Ok(true) => {
                self.mark_viewport_input_handled();
                true
            }
            Err(error) => {
                crate::frame_error::report_once(&format!("PvP scroll input: {error}"));
                false
            }
        }
    }
    pub(super) fn toggle_pvp(&mut self) -> Result<(), FrameError> {
        self.battleground.view.visible = !self.battleground.view.visible;
        if self.battleground.view.visible {
            self.account
                .send_pvp(game_engine_ui_pvp::battleground::PvpAction::Query)?;
        }
        Ok(())
    }
    pub(super) fn update_battleground(&mut self) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::InWorld {
            return Ok(());
        }
        self.apply_battleground_bindings()?;
        if let Some(mut ui) = self.battleground.ui.clone() {
            loop {
                let action = ui.bind_mut().pop_action().to_string();
                if action.is_empty() {
                    break;
                }
                match self.battleground.view.action(&action) {
                    Some(game_engine_ui_pvp::battleground::PvpAction::Target(entity)) => {
                        self.set_target(Some(entity));
                    }
                    Some(request) => self.account.send_pvp(request)?,
                    None => {}
                }
            }
        }
        if !self.battleground.view.visible && self.battleground.view.battleground().is_none() {
            if let Some(ui) = self.battleground.ui.take() {
                ui.free();
            }
            return Ok(());
        }
        self.sync_battleground()?;
        Ok(())
    }
    fn apply_battleground_bindings(&mut self) -> Result<(), FrameError> {
        if !self.account.session.gameplay_input_allowed() {
            return Ok(());
        }
        if self.game_menu_ui.is_some() {
            return Ok(());
        }
        if !self.keyboard_free() {
            return Ok(());
        }
        let input = self.physical_input.gameplay_state(true);
        let bindings = &self.client_options.bindings;
        if bindings.is_just_pressed(InputAction::ToggleWorldStateScores, &input) {
            if self.battleground.view.battleground().is_some() {
                if !self.battleground.view.visible {
                    self.toggle_pvp()?;
                }
                let _ = self.battleground.view.action("pvp:scoreboard");
            }
        } else if bindings.is_just_pressed(InputAction::ToggleCharacterPvp, &input) {
            self.toggle_pvp()?;
        }
        Ok(())
    }

    fn sync_battleground(&mut self) -> Result<(), String> {
        let scale = self.effective_ui_scale();
        let size = self
            .base()
            .get_viewport()
            .ok_or("PvP has no viewport")?
            .get_visible_rect()
            .size;
        self.battleground.view.viewport = [size.x / scale, size.y / scale];
        self.battleground.view.honor_faction = self
            .account
            .session
            .characters
            .iter()
            .find(|entry| Some(entry.character_id) == self.account.session.selected_character_id)
            .and_then(|entry| game_engine_ui_model::char_create_data::race_by_id(entry.race))
            .map(|race| race.faction);
        if let Some(fdids) = self.battleground.discover_changed_art() {
            self.extract_art(&fdids);
        }
        let view = self.battleground.view.clone();
        if let Some(ui) = &mut self.battleground.ui {
            ui.bind_mut().set_ui_scale(scale)?;
            return ui.bind_mut().set_state(view);
        }
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("BattlegroundUI");
        ui.bind_mut().set_canvas_layer_base(7);
        self.base_mut().add_child(&ui);
        let result = {
            let mut host = ui.bind_mut();
            host.set_ui_scale(scale).and_then(|()| host.show_pvp(view))
        };
        if let Err(error) = result {
            ui.free();
            return Err(error);
        }
        self.battleground.ui = Some(ui);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{
        battleground::{BgPhase, BgTeam, FlagObjective},
        protocol::{BattlegroundSnapshot, PvpSnapshot},
    };

    fn silvershard_snapshot() -> PvpSnapshot {
        let template = shared::battleground::silvershard_mines();
        PvpSnapshot {
            lifetime_honor_xp: 0,
            account_lifetime_honor_xp: 0,
            honor_level: None,
            honor: 0,
            honor_max: 0,
            conquest: 0,
            conquest_max: None,
            brackets: vec![],
            queue: None,
            war_mode: None,
            talents: None,
            battleground: Some(BattlegroundSnapshot {
                match_id: 1,
                battleground_id: template.id,
                name: template.name,
                map_id: template.map_id,
                team: BgTeam::A,
                phase: BgPhase::InProgress,
                accepted: true,
                invitation_time_left_secs: None,
                score_a: 42,
                score_b: 1,
                flags: FlagObjective::default(),
                world_states: vec![(6881, 0)],
                outcome: None,
                players: vec![],
                honor_reward: None,
                arena: None,
            }),
        }
    }

    #[test]
    fn forever_battleground_idle_frames_do_not_discover_art_again() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        game_engine_ui_model::paths::set_data_root(data).unwrap();
        ui_toolkit::atlas::set_thread_skin(ActiveSkin::Forever);
        let mut bg = BattlegroundUi::default();
        bg.view.snapshot = Some(silvershard_snapshot());
        const OWNERSHIP_ATLAS: u32 = 2829779;
        let first = bg.discover_changed_art().expect("initial HUD discovery");
        assert!(!first.contains(&OWNERSHIP_ATLAS));

        bg.view
            .snapshot
            .as_mut()
            .unwrap()
            .battleground
            .as_mut()
            .unwrap()
            .world_states = vec![(6881, 1)];
        let changed = bg.discover_changed_art().expect("cart ownership changed");
        assert!(changed.contains(&OWNERSHIP_ATLAS));
        for frame in 0..120 {
            assert_eq!(bg.discover_changed_art(), None, "idle frame {frame}");
        }
    }
}
