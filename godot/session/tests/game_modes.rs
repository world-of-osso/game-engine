//! Character-select game modes: hosted modes, mode-filtered character lists, survival
//! details and reconnecting a survivor (game-server docs/specs/survival-mode.md).
use game_engine_session::{ReconnectPhase, Session, SessionEffect, SessionOptions, SessionScreen};
use shared::components::{CharacterAppearance, EquipmentAppearance};
use shared::protocol::{
    CharacterListEntry, GAME_MODE_STANDARD, GAME_MODE_SURVIVAL, GameModeCharacterList,
    GameModeList, GameModeRecord, LoginResponse, SelectGameMode, SurvivalBackground,
    SurvivalCharacterInfo, SurvivalCreateCharacterResponse, SurvivalRoster, SurvivalSession,
};

fn character(id: u64, name: &str) -> CharacterListEntry {
    CharacterListEntry {
        tabard: None,
        character_id: id,
        name: name.into(),
        level: 1,
        race: 1,
        class: 1,
        appearance: CharacterAppearance::default(),
        equipment_appearance: EquipmentAppearance::default(),
    }
}

fn record(id: u32, tag: &str, enabled: bool) -> GameModeRecord {
    GameModeRecord {
        id,
        tag: tag.into(),
        name: tag.into(),
        logo_file_data_id: None,
        logo_asset: None,
        promo: None,
        enabled,
    }
}

fn modes(survival_enabled: bool) -> GameModeList {
    GameModeList {
        modes: vec![
            record(GAME_MODE_STANDARD, "standard", true),
            record(GAME_MODE_SURVIVAL, "survival", survival_enabled),
        ],
        current: GAME_MODE_STANDARD,
    }
}

fn info(character_id: u64) -> SurvivalCharacterInfo {
    SurvivalCharacterInfo {
        character_id,
        background: SurvivalBackground::Medic,
        world_id: 1,
    }
}

fn login(characters: Vec<CharacterListEntry>) -> LoginResponse {
    LoginResponse {
        success: true,
        token: "new-token".into(),
        characters,
        error: None,
    }
}

fn list(mode_id: u32, characters: Vec<CharacterListEntry>) -> GameModeCharacterList {
    GameModeCharacterList {
        mode_id,
        characters,
        error: None,
    }
}

fn logged_in() -> Session {
    let mut session = Session::default();
    session.receive_login(
        login(vec![character(1, "Stormy")]),
        SessionOptions::default(),
    );
    session.receive_game_mode_list(modes(true));
    session
}

#[test]
fn login_requests_game_modes_and_shows_the_standard_list() {
    let mut session = Session::default();
    let effects = session.receive_login(
        login(vec![character(1, "Stormy")]),
        SessionOptions::default(),
    );
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, SessionEffect::RequestGameModes))
    );
    assert_eq!(session.game_modes.current, GAME_MODE_STANDARD);
    assert!(!session.game_modes.shows_selector(), "no modes listed yet");
    session.receive_game_mode_list(modes(true));
    assert!(session.game_modes.shows_selector());
    assert_eq!(
        session.game_modes.record(GAME_MODE_SURVIVAL).unwrap().tag,
        "survival"
    );
}

#[test]
fn remembered_survival_roster_is_requested_before_character_select_reopens() {
    let standard = character(1, "Stormy");
    let survivor = character(2, "Wren");
    let mut session = logged_in();
    session.select_game_mode(GAME_MODE_SURVIVAL).unwrap();
    session.receive_game_mode_characters(list(GAME_MODE_SURVIVAL, vec![survivor.clone()]));
    session.screen = SessionScreen::Loading; // Token re-authentication after world logout.
    let options = SessionOptions {
        last_game_mode: Some(GAME_MODE_SURVIVAL),
        ..Default::default()
    };
    for mut session in [session, Session::default()] {
        let effects = session.receive_login(login(vec![standard.clone()]), options);
        assert!(effects.iter().any(|effect| matches!(effect,
            SessionEffect::SelectGameMode(request) if request.mode_id == GAME_MODE_SURVIVAL)));
        assert!(!effects.iter().any(|effect| matches!(
            effect,
            SessionEffect::Transition(SessionScreen::CharacterSelect)
        )));
        session.receive_game_mode_list(modes(true));
        let effects =
            session.receive_game_mode_characters(list(GAME_MODE_SURVIVAL, vec![survivor.clone()]));
        assert!(matches!(
            effects.as_slice(),
            [SessionEffect::Transition(SessionScreen::CharacterSelect)]
        ));
        assert_eq!(session.game_modes.current, GAME_MODE_SURVIVAL);
        assert_eq!(session.characters, vec![survivor.clone()]);
        session.select_game_mode(GAME_MODE_STANDARD).unwrap();
        session.receive_game_mode_characters(list(GAME_MODE_STANDARD, vec![standard.clone()]));
        assert_eq!(session.game_modes.current, GAME_MODE_STANDARD);
        let effects = session.receive_login(
            login(vec![standard.clone()]),
            SessionOptions {
                last_game_mode: Some(GAME_MODE_STANDARD),
                ..Default::default()
            },
        );
        assert!(
            !effects
                .iter()
                .any(|effect| matches!(effect, SessionEffect::SelectGameMode(_)))
        );
        assert_eq!(session.screen, SessionScreen::CharacterSelect);
        assert_eq!(session.characters, vec![standard.clone()]);
    }
}

#[test]
fn refused_remembered_mode_reopens_the_authenticated_standard_roster() {
    let mut session = Session::default();
    session.token = Some("saved-token".into());
    assert!(session.begin_saved_token_startup());
    session.receive_login(
        login(vec![character(1, "Stormy")]),
        SessionOptions {
            last_game_mode: Some(GAME_MODE_SURVIVAL),
            ..Default::default()
        },
    );
    let effects = session.receive_game_mode_characters(GameModeCharacterList {
        mode_id: GAME_MODE_STANDARD,
        characters: Vec::new(),
        error: Some("Game mode is not available".into()),
    });
    assert!(matches!(
        effects.as_slice(),
        [
            SessionEffect::Transition(SessionScreen::CharacterSelect),
            SessionEffect::ShowFeedback
        ]
    ));
    assert_eq!(session.game_modes.current, GAME_MODE_STANDARD);
    assert_eq!(session.characters, vec![character(1, "Stormy")]);
}

#[test]
fn only_known_enabled_other_modes_can_be_selected() {
    let mut session = logged_in();
    assert_eq!(
        session.select_game_mode(GAME_MODE_STANDARD),
        None,
        "current"
    );
    assert_eq!(session.select_game_mode(9), None, "not hosted");
    assert_eq!(
        session.select_game_mode(GAME_MODE_SURVIVAL),
        Some(SelectGameMode {
            mode_id: GAME_MODE_SURVIVAL
        })
    );
    assert_eq!(session.game_modes.pending, Some(GAME_MODE_SURVIVAL));
    assert_eq!(
        session.select_game_mode(GAME_MODE_SURVIVAL),
        None,
        "pending"
    );

    let mut disabled = Session::default();
    disabled.receive_login(login(Vec::new()), SessionOptions::default());
    disabled.receive_game_mode_list(modes(false));
    assert_eq!(disabled.select_game_mode(GAME_MODE_SURVIVAL), None);
}

#[test]
fn a_mode_character_list_replaces_the_roster_and_survival_details_follow_it() {
    let mut session = logged_in();
    session.select_game_mode(GAME_MODE_SURVIVAL);
    let effects =
        session.receive_game_mode_characters(list(GAME_MODE_SURVIVAL, vec![character(2, "Wren")]));
    assert!(effects.is_empty());
    assert_eq!(session.game_modes.current, GAME_MODE_SURVIVAL);
    assert_eq!(session.game_modes.pending, None);
    assert_eq!(session.characters, vec![character(2, "Wren")]);
    assert_eq!(session.selected_index, Some(0));
    session.receive_survival_roster(SurvivalRoster {
        characters: vec![info(2)],
    });
    assert_eq!(session.game_modes.survivor(2), Some(&info(2)));
    // A late mode list never moves the current mode back.
    session.receive_game_mode_list(modes(true));
    assert_eq!(session.game_modes.current, GAME_MODE_SURVIVAL);

    session.select_game_mode(GAME_MODE_STANDARD);
    session.receive_game_mode_characters(list(GAME_MODE_STANDARD, vec![character(1, "Stormy")]));
    assert_eq!(session.characters, vec![character(1, "Stormy")]);
    assert_eq!(session.game_modes.survivor(2), None);
}

#[test]
fn a_refused_mode_switch_keeps_the_roster_and_shows_why() {
    let mut session = logged_in();
    session.select_game_mode(GAME_MODE_SURVIVAL);
    let effects = session.receive_game_mode_characters(GameModeCharacterList {
        mode_id: GAME_MODE_STANDARD,
        characters: Vec::new(),
        error: Some("Game mode 100001 is not available".into()),
    });
    assert!(matches!(effects.as_slice(), [SessionEffect::ShowFeedback]));
    assert_eq!(session.characters, vec![character(1, "Stormy")]);
    assert_eq!(session.game_modes.current, GAME_MODE_STANDARD);
    assert_eq!(session.game_modes.pending, None);
    assert_eq!(
        session.feedback.as_deref(),
        Some("Game mode 100001 is not available")
    );
}

#[test]
fn a_created_survivor_joins_only_the_survival_list() {
    let created = SurvivalCreateCharacterResponse {
        success: true,
        character: Some(character(3, "Ash")),
        survival: Some(info(3)),
        error: None,
    };
    let mut standard = logged_in();
    let result = standard.receive_survival_character_created(created.clone());
    assert!(result.success);
    assert_eq!(standard.characters, vec![character(1, "Stormy")]);
    assert_eq!(standard.select_character().unwrap().character_id, 1);

    let mut survival = logged_in();
    survival.select_game_mode(GAME_MODE_SURVIVAL);
    survival.receive_game_mode_characters(list(GAME_MODE_SURVIVAL, Vec::new()));
    assert!(
        survival.select_character().is_none(),
        "empty survival roster"
    );
    let result = survival.receive_survival_character_created(created);
    assert!(result.success);
    assert_eq!(survival.characters, vec![character(3, "Ash")]);
    assert_eq!(survival.game_modes.survivor(3), Some(&info(3)));
    // Retail selects the created character (CharacterSelect.selectGuid).
    assert_eq!(survival.select_character().unwrap().character_id, 3);

    let refused = survival.receive_survival_character_created(SurvivalCreateCharacterResponse {
        success: false,
        character: None,
        survival: None,
        error: Some("Name 'Ash' is already taken".into()),
    });
    assert!(!refused.success);
    assert_eq!(
        refused.error.as_deref(),
        Some("Name 'Ash' is already taken")
    );
    assert_eq!(survival.characters.len(), 1);
}

#[test]
fn a_survivor_reconnects_through_the_survival_list() {
    let mut session = logged_in();
    session.select_game_mode(GAME_MODE_SURVIVAL);
    session.receive_game_mode_characters(list(GAME_MODE_SURVIVAL, vec![character(2, "Wren")]));
    session.selected_character_name = Some("Wren".into());
    session.receive_survival_session(SurvivalSession {
        world_id: 1,
        world_name: "Stormwind Countryside".into(),
        map_id: 0,
        background: SurvivalBackground::Medic,
    });
    session.screen = SessionScreen::InWorld;
    session.receive_disconnected_with_reason(Some("lost"));
    assert_eq!(session.reconnect_phase, ReconnectPhase::PendingConnect);
    session.receive_connected();

    // The login list is standard and holds a different first character: never enter it.
    let effects = session.receive_login(
        login(vec![character(1, "Stormy")]),
        SessionOptions::default(),
    );
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, SessionEffect::SelectCharacter(_)))
    );
    assert!(effects.iter().any(|effect| matches!(
        effect,
        SessionEffect::SelectGameMode(SelectGameMode { mode_id }) if *mode_id == GAME_MODE_SURVIVAL
    )));
    assert_eq!(session.game_modes.session, None, "a new connection");

    let effects = session.receive_game_mode_characters(list(
        GAME_MODE_SURVIVAL,
        vec![character(4, "Ash"), character(2, "Wren")],
    ));
    assert!(effects.iter().any(
        |effect| matches!(effect, SessionEffect::SelectCharacter(request) if request.character_id == 2)
    ));
    assert_eq!(session.screen, SessionScreen::Loading);
    assert_eq!(session.reconnect_phase, ReconnectPhase::AwaitingWorld);
}

#[test]
fn a_standard_character_reconnects_from_the_login_list_as_before() {
    let mut session = logged_in();
    session.selected_character_name = Some("Stormy".into());
    session.screen = SessionScreen::InWorld;
    session.receive_disconnected_with_reason(Some("lost"));
    session.receive_connected();
    let effects = session.receive_login(
        login(vec![character(9, "Borin"), character(1, "Stormy")]),
        SessionOptions::default(),
    );
    assert!(effects.iter().any(
        |effect| matches!(effect, SessionEffect::SelectCharacter(request) if request.character_id == 1)
    ));
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, SessionEffect::SelectGameMode(_)))
    );
}
