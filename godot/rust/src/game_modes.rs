//! Character-select game mode drawer (docs/specs/game-mode-select.md): drawer actions and
//! the drawer side of the session's game modes (docs/specs/game-mode-session.md).
use game_engine_session::SessionScreen;
use game_engine_ui_model::char_select_top_nav_component::MODE_TAB;
use game_engine_ui_model::game_mode_select::{GameModeEntry, GameModeLogo};
use game_engine_ui_model::game_mode_select_component::GAME_MODE_DRAWER;
use godot::classes::{InputEvent, InputEventMouseButton};
use godot::prelude::*;
use shared::protocol::GameModeRecord;

use crate::GameClient;

/// shared-protocol `GameModeRecord` as the drawer shows it.
fn game_mode_entry(record: &GameModeRecord) -> GameModeEntry {
    GameModeEntry {
        id: record.id,
        name: record.name.clone(),
        logo: GameModeLogo::from_record(record.logo_file_data_id, record.logo_asset.clone()),
        promo: record.promo.clone(),
        enabled: record.enabled,
    }
}

/// The session's hosted modes in display order; until the server lists them the client
/// knows only the standard mode.
fn drawer_modes(records: &[GameModeRecord]) -> Vec<GameModeEntry> {
    if records.is_empty() {
        return vec![GameModeEntry::standard()];
    }
    records.iter().map(game_mode_entry).collect()
}

impl GameClient {
    /// The nav bar's game mode button (`ToggleGameModeDrawer`).
    pub(super) fn toggle_game_mode_drawer(&mut self) -> Result<(), String> {
        self.game_modes.toggle_drawer();
        self.sync_game_mode_state()
    }

    /// A drawer button: asks the account connection for the mode's characters
    /// (`AutoConnectToGameModeRealm`). A request the session declines leaves the current
    /// mode selected; one that cannot be sent fails like a refused switch.
    pub(super) fn select_game_mode(&mut self, id: u32) -> Result<(), String> {
        if let Some(mode_id) = self.game_modes.request(id) {
            match self.account.select_game_mode(mode_id) {
                Ok(true) => {}
                Ok(false) => self.game_modes.pending = None,
                Err(error) => {
                    let current = self.game_modes.current;
                    let reason = Some(error.to_string());
                    self.game_modes.accept_character_list(current, reason);
                }
            }
        }
        self.sync_game_mode_state()
    }

    /// `AVAILABLE_GAME_MODES_UPDATED`: the drawer lists the session's hosted modes.
    pub(super) fn mirror_session_game_modes(&mut self) -> Result<(), String> {
        let session = &self.account.session.game_modes;
        let modes = drawer_modes(&session.modes);
        self.game_modes.set_available(modes, session.current);
        self.sync_game_mode_state()
    }

    /// The server answered a switch (`GAME_MODE_DISPLAY_INFO_UPDATED` or a refusal).
    pub(super) fn receive_game_mode_characters(
        &mut self,
        mode_id: u32,
        error: Option<String>,
    ) -> Result<(), String> {
        self.game_modes.accept_character_list(mode_id, error);
        self.sync_game_mode_state()
    }

    pub(super) fn sync_game_mode_state(&mut self) -> Result<(), String> {
        match self.character_ui.as_mut() {
            Some(ui) => ui.bind_mut().set_state(self.game_modes.clone()),
            None => Ok(()),
        }
    }

    /// Escape closes an open drawer (`GameModeFrameMixin:OnKeyDown`).
    pub(super) fn close_game_mode_drawer(&mut self) -> Result<(), String> {
        self.game_modes.close_drawer();
        self.sync_game_mode_state()
    }

    /// `GLOBAL_MOUSE_DOWN`: a press outside the game mode button and drawer closes the
    /// drawer. Never consumes the press, which still reaches its target.
    pub(super) fn game_mode_drawer_pointer(&mut self, event: &Gd<InputEvent>) -> bool {
        if self.account.session.screen != SessionScreen::CharacterSelect
            || !self.game_modes.drawer_open
        {
            return false;
        }
        let Ok(press) = event.clone().try_cast::<InputEventMouseButton>() else {
            return false;
        };
        let Some(ui) = self.character_ui.as_ref() else {
            return false;
        };
        let at = press.get_position();
        let inside = [MODE_TAB.0, GAME_MODE_DRAWER.0].iter().any(|name| {
            ui.bind().frame_rect(name).is_some_and(|([x, y, w, h], _)| {
                (x..x + w).contains(&at.x) && (y..y + h).contains(&at.y)
            })
        });
        if press.is_pressed()
            && !inside
            && let Err(error) = self.close_game_mode_drawer()
        {
            self.handle_frame_error("Game mode drawer", error.into());
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use game_engine_ui_model::game_mode_select::GAME_MODE_STANDARD;
    use shared::protocol::GAME_MODE_SURVIVAL;

    use super::*;

    fn record(id: u32, tag: &str, logo_asset: Option<&str>, promo: Option<&str>) -> GameModeRecord {
        GameModeRecord {
            id,
            tag: tag.into(),
            name: tag.into(),
            logo_file_data_id: None,
            logo_asset: logo_asset.map(str::to_owned),
            promo: promo.map(str::to_owned),
            enabled: true,
        }
    }

    #[test]
    fn hosted_records_become_drawer_modes_in_order() {
        // The survival record survival-foundation's server sends.
        let survival_logo = "ui/game_modes/survival_logo.png";
        let records = [
            record(GAME_MODE_STANDARD, "standard", None, None),
            record(
                GAME_MODE_SURVIVAL,
                "survival",
                Some(survival_logo),
                Some("NEW"),
            ),
        ];
        let modes = drawer_modes(&records);
        let ids: Vec<u32> = modes.iter().map(|mode| mode.id).collect();
        assert_eq!(ids, [GAME_MODE_STANDARD, GAME_MODE_SURVIVAL]);
        assert_eq!(modes[0].logo, GameModeLogo::Expansion);
        assert_eq!(modes[1].logo, GameModeLogo::Asset(survival_logo.into()));
        assert_eq!(modes[1].promo.as_deref(), Some("NEW"));
        assert!(modes[1].enabled);
    }

    #[test]
    fn unlisted_session_shows_only_standard() {
        assert_eq!(drawer_modes(&[]), [GameModeEntry::standard()]);
    }
}
