//! Survival health messages (game-server survival spec section 7) reach the host.

use super::*;

fn dispatch(account: &mut Account, message: ProtocolMessage) -> Vec<AccountEvent> {
    let mut events = vec![];
    account.dispatch_message(message, &mut events).unwrap();
    events
}

/// `SurvivalHealth`, `SurvivalTriage` and `SurvivalCorpseStashes` reach the host unchanged.
#[test]
fn survival_health_messages_reach_the_host() {
    let mut account = Account::new(PathBuf::from("/unused-survival-health-data"));
    let health = shared::protocol::SurvivalHealth {
        state: shared::protocol::SurvivalHealthState {
            fever_c: 1.5,
            ..Default::default()
        },
        game_minute_secs: 5.0,
        release_to: Some(shared::protocol::SurvivalReleasePlace::Bed),
        ..Default::default()
    };
    let events = dispatch(&mut account, ProtocolMessage::for_tests(health.clone()));
    assert!(
        matches!(events.as_slice(), [AccountEvent::SurvivalHealth(received)] if **received == health)
    );
    let triage = shared::protocol::SurvivalTriage {
        target: 7,
        name: "Moss".into(),
        state: Default::default(),
    };
    let events = dispatch(&mut account, ProtocolMessage::for_tests(triage.clone()));
    assert!(
        matches!(events.as_slice(), [AccountEvent::SurvivalTriage(received)] if **received == triage)
    );
    let stashes = shared::protocol::SurvivalCorpseStashes {
        stashes: vec![shared::protocol::SurvivalCorpseStash {
            stash_id: 3,
            owner_character_id: 42,
            owner_name: "Wren".into(),
            position: shared::protocol::DeathPositionSnapshot {
                map_id: 0,
                x: -9449.0,
                y: 58.0,
                z: -60.0,
            },
            stacks: 2,
            expires_in_secs: 7_000,
        }],
        reach_yd: 5.0,
    };
    let events = dispatch(&mut account, ProtocolMessage::for_tests(stashes.clone()));
    assert!(
        matches!(events.as_slice(), [AccountEvent::SurvivalCorpseStashes(received)] if *received == stashes)
    );
}
