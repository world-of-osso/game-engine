use super::*;
use shared::components::{CharacterAppearance, EquipmentAppearance};
use shared::protocol::{
    CharacterListEntry, GAME_MODE_STANDARD, GAME_MODE_SURVIVAL, GameModeRecord, SurvivalBackground,
    SurvivalCharacterInfo,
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

fn record(id: u32, tag: &str) -> GameModeRecord {
    GameModeRecord {
        id,
        tag: tag.into(),
        name: tag.into(),
        logo_file_data_id: None,
        logo_asset: None,
        promo: None,
        enabled: true,
    }
}

fn dispatch(account: &mut Account, message: ProtocolMessage) -> Vec<AccountEvent> {
    let mut events = vec![];
    account.dispatch_message(message, &mut events).unwrap();
    events
}

fn logged_in_account() -> Account {
    let mut account = Account::new(PathBuf::from("/unused-game-mode-data"));
    account.session.receive_login(
        LoginResponse {
            success: true,
            token: "token".into(),
            characters: vec![character(1, "Stormy")],
            error: None,
        },
        SessionOptions::default(),
    );
    account
}

#[test]
fn game_mode_wire_messages_reach_the_session_and_the_host() {
    let mut account = logged_in_account();
    let events = dispatch(
        &mut account,
        ProtocolMessage::for_tests(GameModeList {
            modes: vec![
                record(GAME_MODE_STANDARD, "standard"),
                record(GAME_MODE_SURVIVAL, "survival"),
            ],
            current: GAME_MODE_STANDARD,
        }),
    );
    assert!(matches!(
        events.as_slice(),
        [AccountEvent::GameModesChanged]
    ));
    assert!(account.session.game_modes.shows_selector());

    account
        .session
        .select_game_mode(GAME_MODE_SURVIVAL)
        .unwrap();
    let events = dispatch(
        &mut account,
        ProtocolMessage::for_tests(GameModeCharacterList {
            mode_id: GAME_MODE_SURVIVAL,
            characters: vec![character(2, "Wren")],
            error: None,
        }),
    );
    assert!(matches!(
        events.as_slice(),
        [
            AccountEvent::GameModeCharacters {
                mode_id: GAME_MODE_SURVIVAL,
                error: None
            },
            AccountEvent::RosterChanged
        ]
    ));
    assert_eq!(account.session.characters, vec![character(2, "Wren")]);

    let info = SurvivalCharacterInfo {
        character_id: 2,
        background: SurvivalBackground::Builder,
        world_id: 1,
    };
    let events = dispatch(
        &mut account,
        ProtocolMessage::for_tests(SurvivalRoster {
            characters: vec![info.clone()],
        }),
    );
    assert!(matches!(events.as_slice(), [AccountEvent::RosterChanged]));
    assert_eq!(account.session.game_modes.survivor(2), Some(&info));

    let events = dispatch(
        &mut account,
        ProtocolMessage::for_tests(SurvivalCreateCharacterResponse {
            success: true,
            character: Some(character(3, "Ash")),
            survival: Some(SurvivalCharacterInfo {
                character_id: 3,
                ..info.clone()
            }),
            error: None,
        }),
    );
    assert!(matches!(
        events.as_slice(),
        [
            AccountEvent::RosterChanged,
            AccountEvent::CharacterCreated {
                success: true,
                error: None
            }
        ]
    ));
    assert_eq!(account.session.characters.len(), 2);

    let session = SurvivalSession {
        world_id: 1,
        world_name: "Stormwind Countryside".into(),
        map_id: 0,
        background: SurvivalBackground::Builder,
    };
    assert!(dispatch(&mut account, ProtocolMessage::for_tests(session.clone())).is_empty());
    assert_eq!(account.session.game_modes.session, Some(session));
}

#[test]
fn selecting_a_game_mode_without_a_connection_leaves_nothing_pending() {
    let mut account = logged_in_account();
    dispatch(
        &mut account,
        ProtocolMessage::for_tests(GameModeList {
            modes: vec![
                record(GAME_MODE_STANDARD, "standard"),
                record(GAME_MODE_SURVIVAL, "survival"),
            ],
            current: GAME_MODE_STANDARD,
        }),
    );
    assert!(account.select_game_mode(GAME_MODE_SURVIVAL).is_err());
    assert_eq!(account.session.game_modes.pending, None);
}

/// The needs HUD's `SurvivalStatus` and the group's `SurvivalPartyNeeds` reach the host
/// unchanged.
#[test]
fn survival_condition_messages_reach_the_host() {
    let mut account = logged_in_account();
    let status = shared::protocol::SurvivalStatus {
        hunger: 12.5,
        thirst: 40.0,
        heart_rate_bpm: 85.0,
        ..Default::default()
    };
    let events = dispatch(&mut account, ProtocolMessage::for_tests(status.clone()));
    assert!(
        matches!(events.as_slice(), [AccountEvent::SurvivalStatus(received)] if **received == status)
    );
    let needs = shared::protocol::SurvivalPartyNeeds {
        members: vec![shared::protocol::SurvivalPartyMemberNeeds {
            character_id: 2,
            hunger: 10.0,
            thirst: 20.0,
            body_temperature_c: 36.0,
        }],
    };
    let events = dispatch(&mut account, ProtocolMessage::for_tests(needs.clone()));
    assert!(
        matches!(events.as_slice(), [AccountEvent::SurvivalPartyNeeds(received)] if *received == needs)
    );
}

#[test]
fn survival_item_messages_reach_the_survivors_item_state() {
    use shared::protocol::{SurvivalItemInfo, SurvivalItemStats, SurvivalLoad, SurvivalLoadState};
    let mut account = logged_in_account();
    assert!(!account.is_survivor());
    // A standard player asks for nothing, even without a connection.
    assert!(account.request_survival_items([2512]).is_ok());
    account.session.game_modes.current = GAME_MODE_SURVIVAL;
    assert!(account.is_survivor());
    // Without a connection nothing counts as asked: the next frame asks again.
    assert!(account.request_survival_items([2512]).is_err());
    assert_eq!(account.survival_items.requests_for([2512]).len(), 1);

    let arrow = SurvivalItemStats {
        item_id: 2512,
        weight_grams: 20,
        clothing: None,
        backpack_capacity_grams: None,
    };
    let load = SurvivalLoad {
        carried_grams: 4_100,
        capacity_grams: 23_000,
        state: SurvivalLoadState::Light,
    };
    let events = dispatch(
        &mut account,
        ProtocolMessage::for_tests(SurvivalItemInfo { items: vec![arrow] }),
    );
    assert!(events.is_empty());
    assert!(dispatch(&mut account, ProtocolMessage::for_tests(load)).is_empty());
    assert_eq!(account.survival_items.stats(2512), Some(&arrow));
    assert_eq!(account.survival_items.load(), Some(load));
    assert_eq!(
        account.survival_items.backpack_load().map(|load| load.text),
        Some("4.1 kg".into())
    );
}
