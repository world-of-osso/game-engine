//! Offline game mode drawer and survival creation states through the production
//! projection, for tests/game_mode_select_capture.gd. No account or server.
use game_engine_ui_model::char_create_component::{
    CharCreateUiState, SurvivalCreateUi, background_at,
};
use game_engine_ui_model::game_mode_select::{
    GAME_MODE_STANDARD, GAME_MODE_SURVIVAL, GameModeEntry, GameModeLogo, GameModeSelectState,
};
use game_engine_ui_model::game_tooltip::{GameTooltip, GameTooltipView, TooltipScreen, place};
use godot::prelude::*;
use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
use ui_toolkit::{frame::WidgetData, widgets::button::ButtonState};

#[cfg(debug_assertions)]
use crate::GameClient;

use super::{RegistryUi, party_preview};

/// The frozen protocol's survival record.
fn survival(enabled: bool) -> GameModeEntry {
    GameModeEntry {
        id: GAME_MODE_SURVIVAL,
        name: "Survival".into(),
        logo: GameModeLogo::Asset("ui/game_modes/survival_logo.png".into()),
        promo: Some("NEW".into()),
        enabled,
    }
}

fn hosted(modes: Vec<GameModeEntry>) -> GameModeSelectState {
    let mut state = GameModeSelectState::default();
    state.set_available(modes, GAME_MODE_STANDARD);
    state
}

/// Drawer states: `closed` (acknowledged), `open` (first visit: tutorial forced it open),
/// `disabled`, `selected` (survival current), `error`, `none` (standard only).
fn drawer_case(case: &str) -> Result<GameModeSelectState, String> {
    let both = || vec![GameModeEntry::standard(), survival(true)];
    let state = match case {
        "closed" => {
            let mut state = hosted(both());
            state.new_mode_acknowledged = true;
            state.enter();
            state
        }
        "open" => hosted(both()),
        "disabled" => {
            let mut state = hosted(vec![GameModeEntry::standard(), survival(false)]);
            state.drawer_open = true;
            state
        }
        "selected" => {
            let mut state = hosted(both());
            state.request(GAME_MODE_SURVIVAL);
            state.accept_character_list(GAME_MODE_SURVIVAL, None);
            state.drawer_open = true;
            state
        }
        "error" => {
            let mut state = hosted(both());
            state.request(GAME_MODE_SURVIVAL);
            state
                .accept_character_list(GAME_MODE_STANDARD, Some("Survival worlds are full".into()));
            state
        }
        "none" => {
            let mut state = GameModeSelectState::default();
            state.drawer_open = true;
            state
        }
        other => return Err(format!("Unknown game mode preview {other}")),
    };
    Ok(state)
}

#[godot_api(secondary)]
impl RegistryUi {
    /// Forever character select with the game mode drawer in `case` ([`drawer_case`]).
    #[func]
    fn show_game_mode_preview(&mut self, case: GString) -> GString {
        let error = self.show_rosterfix_skin(ActiveSkin::Forever);
        if !error.is_empty() {
            return error;
        }
        self.set_game_mode_preview_state(case)
    }

    /// Supply test records to an already installed CharacterSelect screen.
    #[func]
    fn set_game_mode_preview_state(&mut self, case: GString) -> GString {
        let result = drawer_case(&case.to_string()).and_then(|state| self.set_state(state));
        GString::from(result.err().unwrap_or_default().as_str())
    }

    /// Retail content through the same drawer: the current expansion logo and
    /// Plunderstorm (GameMode.db2 row 9, LIMITED_TIME_EVENT), from fixture-local files.
    #[func]
    fn show_game_mode_retail_reference(
        &mut self,
        expansion_logo: GString,
        plunderstorm_logo: GString,
    ) -> GString {
        let error = self.show_rosterfix_skin(ActiveSkin::Forever);
        if !error.is_empty() {
            return error;
        }
        let standard = GameModeEntry {
            logo: GameModeLogo::Asset(expansion_logo.to_string()),
            ..GameModeEntry::standard()
        };
        let plunderstorm = GameModeEntry {
            id: 9,
            name: "Plunderstorm".into(),
            logo: GameModeLogo::Asset(plunderstorm_logo.to_string()),
            promo: Some("LIMITED_TIME_EVENT".into()),
            enabled: true,
        };
        let state = hosted(vec![standard, plunderstorm]);
        GString::from(self.set_state(state).err().unwrap_or_default().as_str())
    }

    /// The GlueTooltip `owner`'s frame `frame_name` declares, as GameClient's glue path
    /// shows it: the nearest binding placed against the owner's laid-out rect.
    #[func]
    fn show_frame_tooltip_preview(
        &mut self,
        owner: Gd<RegistryUi>,
        frame_name: GString,
        screen_size: Vector2,
    ) -> GString {
        let view = frame_tooltip_view(&owner.bind(), &frame_name.to_string(), screen_size);
        let result = view.and_then(|view| {
            self.set_ui_scale(1.0)?;
            self.show_game_tooltip(view)
        });
        GString::from(result.err().unwrap_or_default().as_str())
    }

    /// Hold every promo pulse at `seconds` into `PulseAnim`; negative resumes it.
    #[func]
    fn pin_game_mode_pulse(&mut self, seconds: f64) {
        if let Some(projection) = self.projection.as_mut() {
            projection.pinned_pulse = (seconds >= 0.0).then_some(seconds);
        }
    }

    /// Forever character creation for survival, with ChrRaces `race` and `background`
    /// (index into `SurvivalBackground::ALL`, negative for none) picked.
    #[func]
    fn show_survival_create_preview(&mut self, race: i64, background: i64) -> GString {
        let result = party_preview::load_data_root().and_then(|()| {
            set_thread_skin(ActiveSkin::Forever);
            self.set_ui_scale(1.0)?;
            let error = self.show_character_create();
            if !error.is_empty() {
                return Err(error.to_string());
            }
            let background = u8::try_from(background).ok().and_then(background_at);
            let selected_race = u8::try_from(race).map_err(|_| format!("Race {race}"))?;
            self.set_state(CharCreateUiState {
                selected_race,
                survival: Some(SurvivalCreateUi { background }),
                ..Default::default()
            })
        });
        GString::from(result.err().unwrap_or_default().as_str())
    }
}

/// Enter Survival through the regular creation host without authenticating to a realm.
#[cfg(debug_assertions)]
#[godot_api(secondary)]
impl GameClient {
    #[func]
    fn preview_survival_creation(&mut self) -> GString {
        if self.account.is_connected()
            || self.account.session.screen != game_engine_session::SessionScreen::CharacterCreate
            || self.creation.is_none()
        {
            return "Start standalone character creation before setting the preview mode".into();
        }
        self.game_modes.current = GAME_MODE_SURVIVAL;
        GString::from(self.start_creation().err().unwrap_or_default().as_str())
    }
}

/// `GameClient::frame_tooltip` for one named frame of `owner`, placed on a screen of
/// `screen_size` with the cursor at the owner's centre.
fn frame_tooltip_view(
    owner: &RegistryUi,
    frame_name: &str,
    screen_size: Vector2,
) -> Result<GameTooltipView, String> {
    let registry = owner.registry().ok_or("Tooltip owner has no screen")?;
    let id = registry
        .get_by_name(frame_name)
        .ok_or_else(|| format!("Tooltip owner frame {frame_name} missing"))?;
    let cursor = owner
        .frame_id_rect(id)
        .ok_or("Preview frame is not laid out")?
        .center();
    let hit = owner
        .tooltip_frame_at(cursor)
        .ok_or("No tooltip hit at the preview frame center")?;
    let (frame, binding) = ui_toolkit::tooltip::tooltip_owner(registry, hit)
        .filter(|(frame, _)| frame.id == id)
        .ok_or_else(|| format!("{frame_name} did not receive tooltip hover"))?;
    let rect = owner
        .frame_id_rect(frame.id)
        .ok_or("Tooltip owner is not laid out")?;
    let owner_rect = [rect.position.x, rect.position.y, rect.size.x, rect.size.y];
    let disabled = matches!(&frame.widget_data, Some(WidgetData::Button(button)) if button.state == ButtonState::Disabled);
    let enabled = !disabled;
    let tooltip = GameTooltip::from_binding(binding, enabled, owner_rect)
        .ok_or("Tooltip binding has no content")?;
    let screen = TooltipScreen {
        size: [screen_size.x, screen_size.y],
        cursor: [cursor.x, cursor.y],
    };
    Ok(GameTooltipView {
        main: place(tooltip, screen),
        ..GameTooltipView::default()
    })
}
