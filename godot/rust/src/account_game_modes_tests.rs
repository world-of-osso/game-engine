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
    dispatch_named(account, message, "protocol message")
}

#[test]
fn stormwind_gate_follows_only_the_selected_survivors_campaign() {
    use shared::protocol::{SurvivalSession, SurvivalStormwindGate};
    let mut account = Account::new(PathBuf::from("/unused-stormwind-gate-data"));
    let session = &mut account.session;
    session.selected_character_id = Some(22);
    session.game_modes.current = GAME_MODE_SURVIVAL;
    session.game_modes.session = Some(SurvivalSession {
        world_id: 1,
        world_name: "Stormwind Countryside".into(),
        map_id: 0,
        background: SurvivalBackground::Medic,
    });
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(true));
    let phase = SurvivalStormwindGate {
        character_id: 22,
        world_id: 1,
        closed: false,
    };
    dispatch(
        &mut account,
        ProtocolMessage::for_tests(SurvivalStormwindGate {
            character_id: 19,
            ..phase
        }),
    );
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(true));
    dispatch(&mut account, ProtocolMessage::for_tests(phase));
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(false));

    // The same survivor can move to a newer campaign after prestige.
    account
        .session
        .game_modes
        .session
        .as_mut()
        .unwrap()
        .world_id = 2;
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(true));
    dispatch(&mut account, ProtocolMessage::for_tests(phase));
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(true));
    let second = SurvivalStormwindGate {
        world_id: 2,
        closed: true,
        ..phase
    };
    dispatch(&mut account, ProtocolMessage::for_tests(second));
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(true));
    dispatch(
        &mut account,
        ProtocolMessage::for_tests(SurvivalStormwindGate {
            closed: false,
            ..second
        }),
    );
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(false));
    dispatch(
        &mut account,
        ProtocolMessage::for_tests(SurvivalStormwindGate {
            closed: true,
            ..phase
        }),
    );
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(false));
    assert_eq!(account.stormwind_gate_pose(Some(34)), None);
    account.session.game_modes.current = GAME_MODE_STANDARD;
    assert_eq!(account.stormwind_gate_pose(Some(0)), None);
}

#[test]
fn stormwind_gate_uses_the_roster_world_before_the_survival_session() {
    use shared::protocol::SurvivalStormwindGate;
    let mut account = Account::new(PathBuf::from("/unused-stormwind-gate-data"));
    account.session.game_modes.current = GAME_MODE_SURVIVAL;
    account.session.characters = vec![character(22, "Wren")];
    account.session.selected_index = Some(0);
    account.session.game_modes.survivors = vec![SurvivalCharacterInfo {
        character_id: 22,
        world_id: 2,
        background: SurvivalBackground::Medic,
    }];
    assert!(account.session.selected_character_id.is_none());
    let phase = SurvivalStormwindGate {
        character_id: 22,
        world_id: 1,
        closed: false,
    };
    dispatch(&mut account, ProtocolMessage::for_tests(phase));
    account.session.selected_character_id = Some(22);
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(true));
    let current = SurvivalStormwindGate {
        world_id: 2,
        ..phase
    };
    dispatch(&mut account, ProtocolMessage::for_tests(current));
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(false));
    dispatch(
        &mut account,
        ProtocolMessage::for_tests(SurvivalStormwindGate {
            closed: true,
            ..phase
        }),
    );
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(false));
}

#[test]
fn stormwind_gate_retains_a_matching_snapshot_before_the_world_entry_reply() {
    use shared::protocol::SurvivalStormwindGate;
    let mut account = Account::new(PathBuf::from("/unused-stormwind-gate-data"));
    account.session.game_modes.current = GAME_MODE_SURVIVAL;
    account.session.characters = vec![character(22, "Wren")];
    account.session.selected_index = Some(0);
    dispatch(
        &mut account,
        ProtocolMessage::for_tests(SurvivalStormwindGate {
            character_id: 22,
            world_id: 2,
            closed: false,
        }),
    );
    account.session.selected_character_id = Some(22);
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(true));
    dispatch(
        &mut account,
        ProtocolMessage::for_tests(SurvivalRoster {
            characters: vec![SurvivalCharacterInfo {
                character_id: 22,
                world_id: 2,
                background: SurvivalBackground::Medic,
            }],
        }),
    );
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(false));
}

#[test]
fn stormwind_gate_requires_a_fresh_snapshot_after_automatic_reconnect() {
    use shared::protocol::{SurvivalSession, SurvivalStormwindGate};
    let mut account = Account::new(PathBuf::from("/unused-stormwind-gate-data"));
    let survivor = character(22, "Wren");
    let info = SurvivalCharacterInfo {
        character_id: 22,
        world_id: 2,
        background: SurvivalBackground::Medic,
    };
    account.session.token = Some("reconnect-gate-token".into());
    account.session.screen = SessionScreen::InWorld;
    account.session.characters = vec![survivor.clone()];
    account.session.selected_index = Some(0);
    account.session.selected_character_id = Some(22);
    account.session.selected_character_name = Some(survivor.name.clone());
    account.session.game_modes.current = GAME_MODE_SURVIVAL;
    account.session.game_modes.survivors = vec![info.clone()];
    dispatch(
        &mut account,
        ProtocolMessage::for_tests(SurvivalSession {
            world_id: 2,
            world_name: "Stormwind Countryside".into(),
            map_id: 0,
            background: SurvivalBackground::Medic,
        }),
    );
    let open = SurvivalStormwindGate {
        character_id: 22,
        world_id: 2,
        closed: false,
    };
    dispatch(&mut account, ProtocolMessage::for_tests(open));
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(false));

    let effects = account.session.receive_disconnected_with_reason(None);
    account.apply_effects(effects, &mut Vec::new()).unwrap();
    assert_eq!(
        account.session.reconnect_phase,
        ReconnectPhase::PendingConnect
    );
    account.session.receive_connected();
    let effects = account.session.receive_login(
        LoginResponse {
            success: true,
            token: "reconnect-gate-token".into(),
            characters: vec![],
            error: None,
        },
        SessionOptions::default(),
    );
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, SessionEffect::SelectGameMode(_)))
    );
    // The worker accepts the auto-entry request; the test supplies decoded login/roster replies.
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    account.bridge = Some(NetworkBridge::connect(socket.local_addr().unwrap(), 49822).unwrap());
    dispatch(
        &mut account,
        ProtocolMessage::for_tests(GameModeCharacterList {
            mode_id: GAME_MODE_SURVIVAL,
            characters: vec![survivor],
            error: None,
        }),
    );
    dispatch(
        &mut account,
        ProtocolMessage::for_tests(SurvivalRoster {
            characters: vec![info],
        }),
    );
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(true));
    dispatch(&mut account, ProtocolMessage::for_tests(open));
    assert_eq!(account.stormwind_gate_pose(Some(0)), Some(false));
    account.stop().unwrap();
}

fn dispatch_named(
    account: &mut Account,
    message: ProtocolMessage,
    label: &str,
) -> Vec<AccountEvent> {
    let mut events = vec![];
    account
        .dispatch_message(message, &mut events)
        .unwrap_or_else(|error| panic!("{label}: {error}"));
    events
}

fn dispatch_world_named(
    account: &mut Account,
    message: ProtocolMessage,
    label: &str,
) -> Vec<AccountEvent> {
    let mut events = vec![];
    account
        .dispatch_world_message(message, &mut events)
        .unwrap_or_else(|error| panic!("{label}: {error}"));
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
    let events = dispatch(&mut account, ProtocolMessage::for_tests(session.clone()));
    assert!(matches!(
        events.as_slice(),
        [AccountEvent::SurvivalSessionEntered(name)] if name == "Stormwind Countryside"
    ));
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

/// The needs HUD's condition, interior state and group ring messages reach the host unchanged.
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
    let interior = shared::protocol::SurvivalInteriorState { indoors: true };
    let events = dispatch(&mut account, ProtocolMessage::for_tests(interior));
    assert!(matches!(
        events.as_slice(),
        [AccountEvent::SurvivalInteriorState(received)] if *received == interior
    ));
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
fn world_event_news_floods_and_douse_refusals_reach_the_host() {
    use shared::protocol::{
        SurvivalDouseError, SurvivalDouseRefused, SurvivalEventNotice, SurvivalFlood,
        SurvivalFloodZone, WorldEventNews,
    };

    let mut account = logged_in_account();
    let news = WorldEventNews {
        world_id: 1,
        kind: 500,
        sent_at: 360.0,
        notice: SurvivalEventNotice::Radio {
            text: "The fire near Goldshire is up to 3 patches burning.".into(),
            speaker_name: "Marshal Dughan".into(),
            speaker_display_id: 1985,
        },
    };
    assert!(matches!(
        dispatch(&mut account, ProtocolMessage::for_tests(news.clone())).as_slice(),
        [AccountEvent::WorldEventNews(received)] if *received == news
    ));
    let flood = SurvivalFlood {
        world_id: 1,
        zones: vec![SurvivalFloodZone {
            name: "Crystal Lake".into(),
            map_id: 0,
            min_x: -9612.0,
            min_y: -548.0,
            max_x: -9340.0,
            max_y: 4.0,
            water_level: 57.63,
            flood_level: 60.13,
        }],
        rises_at: 360.0,
        full_at: 480.0,
        recedes_at: 1020.0,
        dry_at: 1080.0,
        sent_at: 370.0,
        minutes_per_second: 0.2,
    };
    assert!(matches!(
        dispatch(&mut account, ProtocolMessage::for_tests(flood.clone())).as_slice(),
        [AccountEvent::SurvivalFlood(received)] if *received == flood
    ));
    let refused = SurvivalDouseRefused {
        reason: SurvivalDouseError::NoWater,
        text: "You need water to put out the fire.".into(),
    };
    assert!(matches!(
        dispatch(&mut account, ProtocolMessage::for_tests(refused.clone())).as_slice(),
        [AccountEvent::SurvivalDouseRefused(received)] if *received == refused
    ));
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
        food: None,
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

#[test]
fn survival_scavenging_messages_reach_the_loot_window_cast_bar_and_crafting_state() {
    use shared::protocol::{
        LootContent, LootSlot, SurvivalAction, SurvivalActionProgress, SurvivalActionState,
        SurvivalContainerClosed, SurvivalContainerContents, SurvivalCraftError,
        SurvivalCraftResult, SurvivalCraftStation, SurvivalItemCount, SurvivalRecipeInfo,
        SurvivalRecipeList, SurvivalStationsNearby,
    };
    let mut account = logged_in_account();
    let contents = SurvivalContainerContents {
        object: 77,
        slots: vec![LootSlot {
            slot: 0,
            content: LootContent::Item {
                item_id: 1251,
                name: "Linen Bandage".into(),
                quality: 1,
                count: 2,
            },
        }],
    };
    // Container windows travel with corpse loot, in their order.
    let events = dispatch(&mut account, ProtocolMessage::for_tests(contents.clone()));
    assert!(matches!(
        events.as_slice(),
        [AccountEvent::Loot(LootMessage::ContainerOpened(opened))] if *opened == contents
    ));
    let closed = SurvivalContainerClosed { object: 77 };
    let events = dispatch(&mut account, ProtocolMessage::for_tests(closed));
    assert!(matches!(
        events.as_slice(),
        [AccountEvent::Loot(LootMessage::ContainerClosed(
            SurvivalContainerClosed { object: 77 }
        ))]
    ));

    let recipes = SurvivalRecipeList {
        recipes: vec![SurvivalRecipeInfo {
            id: 1,
            name: "Linen Bandage".into(),
            station: SurvivalCraftStation::Hand,
            skill: 8,
            skill_level: 0,
            craft_ms: 2_000,
            output: SurvivalItemCount {
                item_id: 1251,
                count: 1,
            },
            reagents: vec![SurvivalItemCount {
                item_id: 2589,
                count: 1,
            }],
            tools: Vec::new(),
            known: true,
        }],
    };
    let stations = SurvivalStationsNearby {
        campfire: true,
        workbench: false,
        ..Default::default()
    };
    let started = SurvivalActionProgress {
        action: SurvivalAction::Craft {
            recipe: 1,
            count: 1,
        },
        state: SurvivalActionState::Started { duration_ms: 2_000 },
    };
    let refused = SurvivalCraftResult {
        recipe: 1,
        crafted: 0,
        error: Some(SurvivalCraftError::Interrupted),
    };
    for message in [
        ProtocolMessage::for_tests(recipes),
        ProtocolMessage::for_tests(stations),
        ProtocolMessage::for_tests(started),
        ProtocolMessage::for_tests(refused),
    ] {
        assert!(dispatch(&mut account, message).is_empty());
    }
    let state = &mut account.survival_scavenging;
    assert!(state.active());
    assert_eq!(state.stations, stations);
    assert_eq!(
        state.cast().map(|cast| cast.spell_name.as_str()),
        Some("Linen Bandage")
    );
    let errors = state.take_errors(&Default::default(), |_| String::new());
    assert_eq!(errors, vec!["Interrupted".to_string()]);
}

#[test]
fn survival_farming_and_fishing_messages_reach_the_fields_state() {
    use game_engine_ui_model::survival_fields::FishingPhase;
    use shared::protocol::{
        SurvivalActionState, SurvivalFarmPlot, SurvivalFieldError, SurvivalFieldWork,
        SurvivalFieldWorkFailed, SurvivalFieldWorkProgress, SurvivalFishing, SurvivalFishingState,
        SurvivalPlotStage, SurvivalReelTension, SurvivalWorldFieldPlot,
    };
    let mut account = logged_in_account();
    let plot = SurvivalFarmPlot {
        object: 300,
        crop_object: Some(301),
        stage: SurvivalPlotStage::Ripe,
        crop: Some(74840),
        growth: 1.0,
        ripens_in: None,
        withers_in: Some(7_000),
        watered: true,
        infested: false,
        covered: false,
        stall: None,
    };
    let work = SurvivalFieldWork::Harvest { object: 300 };
    for message in [
        ProtocolMessage::for_tests(plot),
        ProtocolMessage::for_tests(SurvivalFieldWorkProgress {
            work,
            state: SurvivalActionState::Started { duration_ms: 2_000 },
            spell: Some(111_123),
            story: None,
        }),
        ProtocolMessage::for_tests(SurvivalFieldWorkFailed {
            work,
            error: SurvivalFieldError::TooFar,
        }),
    ] {
        assert!(dispatch(&mut account, message).is_empty());
    }
    let growing = SurvivalFarmPlot {
        object: 310,
        crop_object: Some(311),
        stage: SurvivalPlotStage::Growing,
        growth: 0.8,
        ..plot
    };
    let ripe = SurvivalFarmPlot {
        object: 310,
        crop_object: Some(311),
        ..plot
    };
    assert!(dispatch(&mut account, ProtocolMessage::for_tests(growing)).is_empty());
    assert!(matches!(
        dispatch(&mut account, ProtocolMessage::for_tests(ripe)).as_slice(),
        [AccountEvent::SurvivalCropRipened(311)]
    ));
    assert!(dispatch(&mut account, ProtocolMessage::for_tests(ripe)).is_empty());

    let fields = &mut account.survival_fields;
    assert_eq!(
        fields.plot(301),
        Some(&plot),
        "the crop object finds its plot"
    );
    assert_eq!(fields.cast().map(|(cast, _)| cast.spell_id), Some(111_123));
    assert_eq!(fields.take_errors(|_| String::new()), ["Out of range"]);

    let visible = SurvivalWorldFieldPlot {
        plot: SurvivalFarmPlot {
            withers_in: None,
            ..plot
        },
        doodad_unique_ids: vec![20_321, 20_322],
        hide_doodads: false,
    };
    let events = dispatch(&mut account, ProtocolMessage::for_tests(visible.clone()));
    assert!(matches!(
        events.as_slice(),
        [AccountEvent::SurvivalWorldFieldPlot(update)] if update == &visible
    ));
    assert_eq!(
        account.survival_fields.plot(300).unwrap().withers_in,
        None,
        "the original field crop does not wither"
    );

    let mut hidden = visible.clone();
    hidden.plot.stage = SurvivalPlotStage::Tilled;
    hidden.plot.crop_object = None;
    hidden.hide_doodads = true;
    let events = dispatch(&mut account, ProtocolMessage::for_tests(hidden.clone()));
    assert!(matches!(
        events.as_slice(),
        [AccountEvent::SurvivalWorldFieldPlot(update)] if update == &hidden
    ));
    assert_eq!(account.survival_fields.plot(300), Some(&hidden.plot));

    for message in [
        ProtocolMessage::for_tests(SurvivalFishing {
            state: SurvivalFishingState::Reeling { bobber: 400 },
        }),
        ProtocolMessage::for_tests(SurvivalReelTension {
            tension: 0.4,
            low: 0.32,
            high: 0.68,
            landed: 0.2,
            pulling: true,
        }),
    ] {
        assert!(dispatch(&mut account, message).is_empty());
    }
    assert_eq!(
        account.survival_fields.fishing(),
        Some(FishingPhase::Reeling)
    );
    assert_eq!(
        account
            .survival_fields
            .tension_bar()
            .shown
            .map(|bar| bar.value),
        Some(0.4)
    );
}

#[test]
fn survival_bases_messages_reach_the_bases_state() {
    use shared::protocol::{
        SurvivalActionState, SurvivalBuildError, SurvivalBuildList, SurvivalBuildProgress,
        SurvivalBuildResult, SurvivalBuildWork, SurvivalClaims, SurvivalPlacementCheckResult,
        SurvivalPlacementRules, SurvivalStorageClosed, SurvivalStorageContents,
        SurvivalStructureKind, SurvivalStructureOpened, SurvivalStructureRefused,
        SurvivalStructures,
    };
    let mut account = logged_in_account();
    let build = SurvivalBuildWork::Build(SurvivalStructureKind::Campfire);
    for message in [
        ProtocolMessage::for_tests(SurvivalBuildList {
            options: Vec::new(),
            rules: SurvivalPlacementRules {
                claim_radius: 30.0,
                reach: 8.0,
                max_slope_degrees: 30.0,
                exclusions: Vec::new(),
            },
        }),
        ProtocolMessage::for_tests(SurvivalClaims::default()),
        ProtocolMessage::for_tests(SurvivalStructures::default()),
        ProtocolMessage::for_tests(SurvivalBuildProgress {
            work: build,
            state: SurvivalActionState::Started { duration_ms: 5_000 },
        }),
        ProtocolMessage::for_tests(SurvivalBuildResult {
            work: build,
            error: Some(SurvivalBuildError::MissingMaterials),
        }),
        ProtocolMessage::for_tests(SurvivalPlacementCheckResult {
            request_id: 4,
            error: Some(SurvivalBuildError::Overlap),
        }),
        ProtocolMessage::for_tests(SurvivalStructureRefused {
            object: 9,
            error: SurvivalBuildError::Locked,
        }),
        ProtocolMessage::for_tests(SurvivalStructureOpened { object: 9 }),
        ProtocolMessage::for_tests(SurvivalStorageContents {
            object: 9,
            slots: Vec::new(),
            capacity_slots: 20,
            capacity_grams: 100_000,
            stored_grams: 0,
        }),
    ] {
        assert!(dispatch(&mut account, message).is_empty());
    }
    let state = &mut account.survival_bases;
    assert!(state.active());
    assert_eq!(
        state.cast().map(|cast| cast.spell_name.as_str()),
        Some("Building Campfire")
    );
    assert_eq!(
        state.take_errors(),
        vec!["Missing materials.", "It's locked."]
    );
    assert_eq!(state.panel, Some(9));
    assert!(state.storage.is_some());
    let closed = SurvivalStorageClosed { object: 9 };
    assert!(dispatch(&mut account, ProtocolMessage::for_tests(closed)).is_empty());
    assert_eq!(account.survival_bases.storage, None);
    assert_eq!(account.survival_bases.panel, None);
}

#[test]
fn survival_story_and_prestige_messages_reach_their_client_state() {
    let mut account = logged_in_account();
    account.session.game_modes.current = GAME_MODE_SURVIVAL;
    let collector = shared::protocol::SurvivalContributionCollector {
        object: 55,
        name: "Lion's Pride Stockpile".into(),
        cards: Vec::new(),
    };
    assert!(
        dispatch_named(
            &mut account,
            ProtocolMessage::for_tests(collector.clone()),
            "contribution collector",
        )
        .is_empty()
    );
    assert_eq!(account.survival_story.collector.as_ref(), Some(&collector));

    let offer = shared::protocol::SurvivalPrestigeOffer {
        object: 56,
        title: "Choose a Legacy".into(),
        confirm: "You start over at level 1.".into(),
        choices: Vec::new(),
    };
    assert!(
        dispatch_named(
            &mut account,
            ProtocolMessage::for_tests(offer.clone()),
            "prestige offer",
        )
        .is_empty()
    );
    assert_eq!(account.survival_story.prestige_offer.as_ref(), Some(&offer));

    let card = shared::protocol::SurvivalPrestigeCard {
        character_id: 7,
        resets: 3,
        rank_label: "Reset 3".into(),
        campaign_label: "Campaign 2".into(),
    };
    let roster = shared::protocol::SurvivalPrestigeRoster {
        cards: vec![card.clone()],
    };
    let events = dispatch_world_named(
        &mut account,
        ProtocolMessage::for_tests(roster),
        "prestige roster",
    );
    assert_eq!(account.session.game_modes.prestige, vec![card]);
    assert!(matches!(events.as_slice(), [AccountEvent::RosterChanged]));

    let radio = shared::protocol::SurvivalRadio {
        world_id: 1,
        sent_at: 12.0,
        speaker_name: "Marshal Dughan".into(),
        speaker_display_id: 1985,
        text: "This is Marshal Dughan in Goldshire.".into(),
    };
    let events = dispatch_named(
        &mut account,
        ProtocolMessage::for_tests(radio.clone()),
        "radio",
    );
    assert!(matches!(events.as_slice(), [AccountEvent::SurvivalRadio(line)] if *line == radio));

    let chapter = shared::protocol::SurvivalStoryChapterEnded {
        world_id: 1,
        story: "After the Harvest".into(),
        act: 1,
        chapter: "Take Back Goldshire".into(),
        place: "Goldshire".into(),
        experience: 200,
        items: vec![(253518, 2)],
        points: 20,
        top_contributors: vec!["Wren".into()],
        chat_line: "Most of the work was done by Wren.".into(),
    };
    assert!(
        dispatch_named(
            &mut account,
            ProtocolMessage::for_tests(chapter.clone()),
            "chapter end",
        )
        .is_empty()
    );
    assert_eq!(account.survival_story.chapter_ends, vec![chapter]);

    let poi = shared::protocol::SurvivalStoryPoi {
        objective_id: 101,
        map_id: 0,
        position: [-9455.43, 73.73, 56.95],
        label: "Goldshire".into(),
    };
    let pois = shared::protocol::SurvivalStoryPois {
        world_id: 1,
        pois: vec![poi.clone()],
    };
    assert!(
        dispatch_named(&mut account, ProtocolMessage::for_tests(pois), "story POIs").is_empty()
    );
    assert_eq!(account.survival_story.pois(Some(1)), &[poi]);
    assert!(account.survival_story.pois(Some(2)).is_empty());
    assert!(account.survival_story.pois(None).is_empty());

    let journal = shared::protocol::SurvivalLegacyJournal {
        character_id: 22,
        world_id: 1,
        rank_label: "Reset 1".into(),
        perks: vec![shared::protocol::SurvivalLegacyChoice {
            key: "quick_study".into(),
            name: "Quick Study".into(),
            description: "Your skills gain 10% more experience.".into(),
            icon_file_data_id: 133741,
        }],
    };
    assert!(
        dispatch_named(
            &mut account,
            ProtocolMessage::for_tests(journal.clone()),
            "earned legacy list"
        )
        .is_empty()
    );
    assert_eq!(account.survival_story.legacy_journal(22, 1), Some(&journal));
    assert!(account.survival_story.legacy_journal(22, 2).is_none());
    assert!(account.survival_story.legacy_journal(23, 1).is_none());
}
