//! Character-select game modes: Retail `Blizzard_GameModeSelect` (GameModeSelect.lua,
//! Mainline/GameModeSelectConstants.lua) and the nav bar's game mode button
//! (CharacterSelectNavBar.lua `TrySetUpGameModeButton`, `ToggleGameModeDrawer`,
//! `UpdateGameModeSelectionTutorial`).
//!
//! The server lists the modes it hosts; [`GameModeEntry`] mirrors shared-protocol
//! `GameModeRecord` without its tag. Choosing a mode asks the server for that mode's
//! characters (`AutoConnectToGameModeRealm`); the server filters them, so the roster shows
//! whatever list it answers for the selected mode.

use std::collections::BTreeSet;

/// GameMode.db2 row 8 `standard`.
pub const GAME_MODE_STANDARD: u32 = 8;
/// Server-defined survival mode record; not a GameMode.db2 row.
pub const GAME_MODE_SURVIVAL: u32 = 100_001;

/// `GameModeSelectFixedHeight`: the drawer and button height; buttons are twice as wide.
pub const FIXED_HEIGHT: f32 = 122.0;
pub const BUTTON_WIDTH: f32 = 2.0 * FIXED_HEIGHT;
/// `GameModeSelectButtonSpacing`: neighbouring buttons overlap.
pub const BUTTON_SPACING: f32 = -24.0;
/// `GameModeSelectNormalTextureScale`.
pub const LOGO_SCALE_SELECTED: f32 = 0.9;
pub const LOGO_SCALE_DESELECTED: f32 = 0.81;
/// `GameModeSelectPromoButtonTextureScale`: promo logos shrink to fit the promo text.
pub const PROMO_LOGO_SCALE: f32 = 0.82;
/// `GameModeSelectPromoTextScale`.
pub const PROMO_TEXT_SCALE_SELECTED: f32 = 1.0;
pub const PROMO_TEXT_SCALE_DESELECTED: f32 = 0.89;
/// GameModeButtonMixin alpha of a button neither selected nor hovered.
pub const ALPHA_IDLE: f32 = 0.5;
/// GameModePromoButtonTemplate `PulseAnim`: 0.8 s up and 0.8 s down, looping.
pub const PULSE_HALF_PERIOD_SECS: f64 = 0.8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameModeLogo {
    /// Neither logo field: the expansion logo (`RefreshStandardLogo`).
    Expansion,
    FileDataId(u32),
    /// Client data path relative to `data/`, such as `ui/game_modes/survival_logo.png`.
    Asset(String),
}

impl GameModeLogo {
    /// `GameModeRecord.logo_file_data_id` wins over `logo_asset`.
    pub fn from_record(file_data_id: Option<u32>, asset: Option<String>) -> Self {
        match (file_data_id, asset) {
            (Some(id), _) => Self::FileDataId(id),
            (None, Some(path)) => Self::Asset(path),
            (None, None) => Self::Expansion,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameModeEntry {
    pub id: u32,
    pub name: String,
    pub logo: GameModeLogo,
    /// GlobalStrings key of the promo label (`C_GameRules.GetGameModePromoGlobalString`).
    pub promo: Option<String>,
    /// `C_GameRules.IsGameModeEnabled`.
    pub enabled: bool,
}

impl GameModeEntry {
    /// The standard mode a client knows before the server lists its modes.
    pub fn standard() -> Self {
        Self {
            id: GAME_MODE_STANDARD,
            name: "Standard".into(),
            logo: GameModeLogo::Expansion,
            promo: None,
            enabled: true,
        }
    }
}

/// Look of one game mode button (GameModeButtonMixin, GameModeButtonPromoMixin).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameModeButtonLook {
    pub selected: bool,
    pub alpha: f32,
    pub logo_scale: f32,
    /// Scale of the promo label frame; 1 without promo.
    pub promo_text_scale: f32,
    /// `PulseAnim` plays.
    pub pulse: bool,
    pub desaturated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameModeSelectState {
    /// Display order, standard first.
    pub modes: Vec<GameModeEntry>,
    /// `C_GameRules.GetCurrentGameModeRecordID`.
    pub current: u32,
    /// The mode asked for while its character list has not arrived.
    pub pending: Option<u32>,
    pub drawer_open: bool,
    /// `g_newGameModeAvailableAcknowledged`: a promo mode was chosen.
    pub new_mode_acknowledged: bool,
    /// Promo modes successfully selected during this client session (survival spec §1).
    seen_promos: BTreeSet<u32>,
    /// The nav bar's `tryForceShowModes` was spent this visit.
    pub tutorial_shown: bool,
    /// Why the last switch failed; cleared by the next request.
    pub error: Option<String>,
}

impl Default for GameModeSelectState {
    fn default() -> Self {
        Self {
            modes: vec![GameModeEntry::standard()],
            current: GAME_MODE_STANDARD,
            pending: None,
            drawer_open: false,
            new_mode_acknowledged: false,
            seen_promos: BTreeSet::new(),
            tutorial_shown: false,
            error: None,
        }
    }
}

impl GameModeSelectState {
    pub fn mode(&self, id: u32) -> Option<&GameModeEntry> {
        self.modes.iter().find(|mode| mode.id == id)
    }

    /// The selected radio button: the asked-for mode, else the current one.
    pub fn selected(&self) -> u32 {
        self.pending.unwrap_or(self.current)
    }

    /// `TryShowGameModeButtons`: with one mode the drawer shows `NoGameModesText`.
    pub fn shows_buttons(&self) -> bool {
        self.modes.len() > 1
    }

    /// `tryForceShowModes`: an enabled promo mode was never chosen.
    pub fn tutorial_pending(&self) -> bool {
        !self.new_mode_acknowledged
            && self
                .modes
                .iter()
                .any(|mode| mode.enabled && mode.promo.is_some())
    }

    /// The nav button's `TutorialBadge`: shown once the tutorial forced the drawer open,
    /// until a promo mode is chosen.
    pub fn badge_visible(&self) -> bool {
        self.tutorial_shown && !self.new_mode_acknowledged
    }

    /// Nav bar `OnShow`: entering character select closes the drawer and resets the
    /// tutorial, which then forces the drawer open while a promo mode is unacknowledged.
    pub fn enter(&mut self) {
        self.drawer_open = false;
        self.tutorial_shown = false;
        self.update_tutorial();
    }

    /// `UpdateGameModeSelectionTutorial`.
    pub fn update_tutorial(&mut self) {
        if self.tutorial_pending() && !self.tutorial_shown {
            self.drawer_open = true;
            self.tutorial_shown = true;
        }
    }

    /// `AVAILABLE_GAME_MODES_UPDATED`. A promo that becomes available is a new
    /// `EVENT_REALM_QUEUES_UPDATED`, so its tutorial runs again.
    pub fn set_available(&mut self, modes: Vec<GameModeEntry>, current: u32) {
        let had_tutorial = self.tutorial_pending();
        self.modes = modes;
        self.current = current;
        if self
            .pending
            .is_some_and(|id| self.mode(id).is_none_or(|mode| !mode.enabled))
        {
            self.pending = None;
        }
        if !had_tutorial {
            self.tutorial_shown = false;
        }
        self.update_tutorial();
    }

    /// `ToggleGameModeDrawer`.
    pub fn toggle_drawer(&mut self) {
        self.drawer_open = !self.drawer_open;
    }

    /// `GLOBAL_MOUSE_DOWN` outside the button and drawer, or Escape.
    pub fn close_drawer(&mut self) {
        self.drawer_open = false;
    }

    /// `OnGameModeSelected`: the mode to ask the server for, or `None` when the click
    /// changes nothing (unknown, disabled, current, or a switch already in flight).
    /// Choosing a promo mode acknowledges the new mode.
    pub fn request(&mut self, id: u32) -> Option<u32> {
        let mode = self.mode(id)?;
        if !mode.enabled || self.pending.is_some() || id == self.current {
            return None;
        }
        if mode.promo.is_some() {
            self.new_mode_acknowledged = true;
        }
        self.pending = Some(id);
        self.error = None;
        Some(id)
    }

    /// The server's character list for `mode_id`: whether the roster becomes that list.
    /// A failed switch keeps the current mode and roster and shows the error
    /// (`RealmList.Cancel` reselects the current button). The asked-for mode becomes
    /// current and hides the drawer (`GAME_MODE_DISPLAY_INFO_UPDATED`). A list for the
    /// current mode refreshes it; any other list is stale.
    pub fn accept_character_list(&mut self, mode_id: u32, error: Option<String>) -> bool {
        if let Some(error) = error {
            self.pending = None;
            self.error = Some(error);
            return false;
        }
        if self.pending == Some(mode_id) {
            if self.mode(mode_id).is_some_and(|mode| mode.promo.is_some()) {
                self.seen_promos.insert(mode_id);
            }
            self.current = mode_id;
            self.pending = None;
            self.drawer_open = false;
            self.error = None;
            return true;
        }
        self.pending.is_none() && mode_id == self.current
    }

    /// Button look of `mode`; `hovered` is the pointer over its button.
    pub fn button_look(&self, mode: &GameModeEntry, hovered: bool) -> GameModeButtonLook {
        // SetSelectedState returns early on a disabled button, so it is never selected.
        let selected = mode.enabled && self.selected() == mode.id;
        let lit = selected || (hovered && mode.enabled);
        let promo = mode.promo.is_some();
        let unseen_promo = promo && !self.seen_promos.contains(&mode.id);
        GameModeButtonLook {
            selected,
            alpha: if lit { 1.0 } else { ALPHA_IDLE },
            logo_scale: if selected {
                LOGO_SCALE_SELECTED
            } else {
                LOGO_SCALE_DESELECTED
            },
            promo_text_scale: match (promo, selected) {
                (true, false) => PROMO_TEXT_SCALE_DESELECTED,
                _ => PROMO_TEXT_SCALE_SELECTED,
            },
            // Retail's hover/selection behavior, limited to the first selection (§1).
            pulse: unseen_promo && !selected && !hovered,
            desaturated: !mode.enabled,
        }
    }
}

/// Alpha of the promo pulse copies `elapsed` seconds into `PulseAnim`: 0→1 and 1→0
/// over 0.8 s each with IN_OUT smoothing.
pub fn pulse_alpha(elapsed: f64) -> f32 {
    let phase = elapsed.rem_euclid(2.0 * PULSE_HALF_PERIOD_SECS) / PULSE_HALF_PERIOD_SECS;
    let rising = if phase < 1.0 { phase } else { 2.0 - phase };
    smooth_in_out(rising) as f32
}

/// Animation `smoothing="IN_OUT"`: quadratic ease-in for the first half, ease-out after.
fn smooth_in_out(t: f64) -> f64 {
    if t < 0.5 {
        2.0 * t * t
    } else {
        1.0 - 2.0 * (1.0 - t) * (1.0 - t)
    }
}
