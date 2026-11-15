//! Character-select game mode drawer (docs/specs/game-mode-select.md): drawer actions,
//! the server request hook and the UI side of the server's mode and character lists.
use game_engine_session::SessionScreen;
use game_engine_ui_model::char_select_top_nav_component::MODE_TAB;
use game_engine_ui_model::game_mode_select_component::GAME_MODE_DRAWER;
use godot::classes::{InputEvent, InputEventMouseButton};
use godot::prelude::*;

use crate::GameClient;

impl GameClient {
    /// The nav bar's game mode button (`ToggleGameModeDrawer`).
    pub(super) fn toggle_game_mode_drawer(&mut self) -> Result<(), String> {
        self.game_modes.toggle_drawer();
        self.sync_game_mode_state()
    }

    /// A drawer button: ask the server for the mode's characters. A request that cannot
    /// be sent fails like a refused switch.
    pub(super) fn select_game_mode(&mut self, id: u32) -> Result<(), String> {
        if let Some(mode_id) = self.game_modes.request(id)
            && let Err(error) = self.request_game_mode(mode_id)
        {
            let current = self.game_modes.current;
            self.game_modes.accept_character_list(current, Some(error));
        }
        self.sync_game_mode_state()
    }

    /// Send shared-protocol `SelectGameMode { mode_id }` (survival/foundation 93089d5).
    /// The survival-foundation lane connects it to the account connection. The server's
    /// `GameModeList` goes to `game_modes.set_available` and its `GameModeCharacterList`
    /// to `game_modes.accept_character_list`, which says whether the roster becomes its
    /// characters; each is followed by [`Self::sync_game_mode_state`].
    fn request_game_mode(&mut self, mode_id: u32) -> Result<(), String> {
        Err(format!(
            "Game mode {mode_id} needs the server's SelectGameMode message"
        ))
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
