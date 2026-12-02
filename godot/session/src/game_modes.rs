//! Character-select game modes (Retail `C_GameRules`; game-server
//! `docs/specs/survival-mode.md` "Game mode and character select"): the modes the server
//! hosts, the mode the character list shows, and the survival details of survival
//! characters. Every character belongs to one mode; the login list is the standard mode's.

use shared::protocol::{
    GAME_MODE_STANDARD, GAME_MODE_SURVIVAL, GameModeCharacterList, GameModeList, GameModeRecord,
    SelectGameMode, SurvivalCharacterInfo, SurvivalCreateCharacterResponse, SurvivalPrestigeCard,
    SurvivalPrestigeRoster, SurvivalRoster, SurvivalSession, SurvivalSkills,
};

use crate::{
    CharacterCreationResult, ReconnectPhase, Session, SessionEffect, SessionScreen,
    resolve_selected_index,
};

#[derive(Clone, Debug, PartialEq)]
pub struct GameModes {
    /// Hosted modes in display order (`C_GameRules.GetDisplayedGameModeRecordIDAtIndex`).
    pub modes: Vec<GameModeRecord>,
    /// `C_GameRules.GetCurrentGameModeRecordID`: the mode the character list shows.
    pub current: u32,
    /// A requested switch waiting for its character list.
    pub pending: Option<u32>,
    /// Survival details of the listed survival characters.
    pub survivors: Vec<SurvivalCharacterInfo>,
    /// The survival world the player entered (`SurvivalSession`).
    pub session: Option<SurvivalSession>,
    /// The survivor's skills, abilities and recipes in its world (`SurvivalSkills`).
    pub skills: Option<SurvivalSkills>,
    /// Campaign and prestige of every listed survivor (`SurvivalPrestigeRoster`).
    pub prestige: Vec<SurvivalPrestigeCard>,
}

impl Default for GameModes {
    fn default() -> Self {
        Self {
            modes: Vec::new(),
            current: GAME_MODE_STANDARD,
            pending: None,
            survivors: Vec::new(),
            session: None,
            skills: None,
            prestige: Vec::new(),
        }
    }
}

impl GameModes {
    pub fn record(&self, mode_id: u32) -> Option<&GameModeRecord> {
        self.modes.iter().find(|record| record.id == mode_id)
    }

    /// `C_GameRules.GetNumDisplayedGameModes() > 1`: the nav bar shows the Game Mode button.
    pub fn shows_selector(&self) -> bool {
        self.modes.len() > 1
    }

    pub fn survivor(&self, character_id: u64) -> Option<&SurvivalCharacterInfo> {
        self.survivors
            .iter()
            .find(|info| info.character_id == character_id)
    }

    /// The login list is the standard mode's; survival details belong to another list.
    pub(crate) fn reset_to_standard(&mut self) {
        self.current = GAME_MODE_STANDARD;
        self.pending = None;
        self.survivors.clear();
        self.session = None;
        self.skills = None;
        self.prestige.clear();
    }
}

impl Session {
    /// The hosted modes. The current mode stays the one of the last character list: the
    /// bridge may deliver this list after a character list requested in the same frame.
    pub fn receive_game_mode_list(&mut self, list: GameModeList) {
        self.game_modes.modes = list.modes;
    }

    /// `GameModeFrameMixin:OnGameModeSelected`: a known, enabled mode other than the current
    /// one is requested (`AutoConnectToGameModeRealm`); anything else does nothing.
    pub fn select_game_mode(&mut self, mode_id: u32) -> Option<SelectGameMode> {
        let enabled = self
            .game_modes
            .record(mode_id)
            .is_some_and(|record| record.enabled);
        let target = self.game_modes.pending.unwrap_or(self.game_modes.current);
        if !enabled || mode_id == target {
            return None;
        }
        self.game_modes.pending = Some(mode_id);
        Some(SelectGameMode { mode_id })
    }

    /// The selected mode's character list replaces the roster. A reconnect into a
    /// non-standard mode selects its character from this list.
    pub fn receive_game_mode_characters(
        &mut self,
        list: GameModeCharacterList,
    ) -> Vec<SessionEffect> {
        self.game_modes.pending = None;
        let restoring = std::mem::take(&mut self.restoring_mode_roster);
        if let Some(error) = list.error {
            self.feedback = Some(error);
            self.feedback_is_informational = false;
            if restoring || self.reconnect_phase != ReconnectPhase::Inactive {
                self.clear_reconnect();
                self.screen = SessionScreen::CharacterSelect;
                return vec![
                    SessionEffect::Transition(self.screen),
                    SessionEffect::ShowFeedback,
                ];
            }
            return vec![SessionEffect::ShowFeedback];
        }
        self.game_modes.current = list.mode_id;
        if list.mode_id != GAME_MODE_SURVIVAL {
            self.game_modes.survivors.clear();
            self.game_modes.prestige.clear();
        }
        self.characters = list.characters;
        let reconnecting = self.reconnect_phase != ReconnectPhase::Inactive;
        let name = reconnecting
            .then_some(self.reconnect_preselected_name.as_deref())
            .flatten();
        self.selected_index = resolve_selected_index(&self.characters, name);
        if restoring {
            self.clear_reconnect();
            self.screen = SessionScreen::CharacterSelect;
            return vec![SessionEffect::Transition(self.screen)];
        }
        if reconnecting && self.reconnect_auto_enter_world {
            if let Some(selection) = self.select_character() {
                self.screen = SessionScreen::Loading;
                return vec![
                    SessionEffect::SelectCharacter(selection),
                    SessionEffect::Transition(self.screen),
                ];
            }
            self.clear_reconnect();
            self.screen = SessionScreen::CharacterSelect;
            return vec![SessionEffect::Transition(self.screen)];
        }
        Vec::new()
    }

    pub fn receive_survival_roster(&mut self, roster: SurvivalRoster) {
        self.game_modes.survivors = roster.characters;
    }

    pub fn receive_survival_prestige_roster(&mut self, roster: SurvivalPrestigeRoster) {
        self.game_modes.prestige = roster.cards;
    }

    /// A created survivor joins the roster when the survival list is shown.
    pub fn receive_survival_character_created(
        &mut self,
        response: SurvivalCreateCharacterResponse,
    ) -> CharacterCreationResult {
        if response.success && self.game_modes.current == GAME_MODE_SURVIVAL {
            if let Some(character) = response.character {
                self.characters.push(character);
                self.select_created(self.characters.len() - 1);
            }
            self.game_modes.survivors.extend(response.survival);
        }
        CharacterCreationResult {
            success: response.success,
            error: response.error,
        }
    }

    pub fn receive_survival_session(&mut self, session: SurvivalSession) {
        self.game_modes.session = Some(session);
    }

    /// The latest skills snapshot of the survivor in the world.
    pub fn receive_survival_skills(&mut self, skills: SurvivalSkills) {
        self.game_modes.skills = Some(skills);
    }

    /// Entering the world with another character: its skills come with it, a standard
    /// character has none.
    pub fn begin_enter_world(&mut self) {
        self.game_modes.session = None;
        self.game_modes.skills = None;
    }
}
