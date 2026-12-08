#[path = "battleground_requeue.rs"]
mod requeue;

use game_engine_ui_pvp::battleground::{PvpAction, PvpView, pvp_screen};
use shared::battleground::{BgOutcome, BgPhase, BgTeam, FlagObjective};
use shared::protocol::*;
use ui_toolkit::{
    atlas::{ActiveSkin, set_thread_skin},
    frame::WidgetData,
    registry::FrameRegistry,
    screen::{Screen, SharedContext},
};
fn snapshot(phase: BgPhase, accepted: bool) -> PvpSnapshot {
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
            match_id: 71,
            battleground_id: 1014,
            name: "Warsong Gulch".into(),
            map_id: 2106,
            team: BgTeam::A,
            phase,
            accepted,
            invitation_time_left_secs: None,
            score_a: 2,
            score_b: 1,
            flags: FlagObjective::default(),
            world_states: Vec::new(),
            outcome: (phase == BgPhase::Ended).then_some(BgOutcome::Winner(BgTeam::A)),
            players: vec![BattlegroundPlayerScoreSnapshot {
                character_id: 81,
                name: "Flagrunner".into(),
                class: 1,
                level: 90,
                team: BgTeam::A,
                killing_blows: 0,
                deaths: 0,
                damage_done: 0,
                healing_done: 0,
                objective_scores: vec![(929, 1), (928, 2)],
                honorable_kills: None,
                honor_level: None,
            }],
            honor_reward: None,
            arena: None,
        }),
    }
}
fn assert_random32_bonus_render(skin: ActiveSkin) {
    use ui_toolkit::layout_values::Val;

    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(skin);
    let mut view = PvpView {
        visible: true,
        ..Default::default()
    };
    let mut owner = snapshot(BgPhase::Waiting, false);
    owner.battleground = None;
    receive(&mut view, owner);
    let mut context = SharedContext::new();
    context.insert(skin);
    context.insert(view.clone());
    let mut registry = FrameRegistry::new(1280.0, 720.0);
    let mut screen = Screen::new(pvp_screen);
    screen.sync(&context, &mut registry);
    assert_size(&registry, "HonorFrameTypeDropdown", 180.0, 25.0);
    assert!(
        registry
            .get_by_name("HonorFrameSpecificScrollBox")
            .is_some()
    );
    view.action("pvp:type:toggle");
    context.insert(view.clone());
    screen.sync(&context, &mut registry);
    assert!(registry.get_by_name("HonorFrameTypeMenuBonus").is_some());
    assert!(registry.get_by_name("HonorFrameTypeMenuSpecific").is_some());
    view.action("pvp:type:bonus");
    context.insert(view.clone());
    screen.sync(&context, &mut registry);
    assert!(
        registry
            .get_by_name("HonorFrameSpecificScrollBox")
            .is_none()
    );
    assert_size(&registry, "HonorFrameBonusFrame", 393.0, 296.0);
    assert_size(&registry, "HonorFrameBonusFrameRandomBGButton", 365.0, 54.0);
    let random = registry
        .get(
            registry
                .get_by_name("HonorFrameBonusFrameRandomBGButton")
                .unwrap(),
        )
        .unwrap();
    assert_eq!(
        (random.position.left, random.position.top),
        (Val::Px(14.0), Val::Px(9.0))
    );
    for absent in [
        "HonorFrameBonusFrameRandomEpicBGButton",
        "HonorFrameBonusFrameBrawlButton",
        "HonorFrameBonusFrameRandomBGButtonReward",
    ] {
        assert!(
            registry.get_by_name(absent).is_none(),
            "unsupported activity/reward must not be fabricated"
        );
    }
    view.action("pvp:type:specific");
    context.insert(view);
    screen.sync(&context, &mut registry);
    assert!(
        registry
            .get_by_name("HonorFrameSpecificScrollBox")
            .is_some()
    );
    assert!(registry.get_by_name("HonorFrameBonusFrame").is_none());
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn random32_bonus_modern_renders_source_modes_and_row_without_fake_rewards() {
    assert_random32_bonus_render(ActiveSkin::Modern);
}

#[test]
fn random32_bonus_forever_renders_source_modes_and_row_without_fake_rewards() {
    assert_random32_bonus_render(ActiveSkin::Forever);
}

#[test]
fn random32_bonus_routes_existing_queue_and_preserves_specific_and_arena_choices() {
    let mut view = PvpView::default();
    assert_eq!(view.action("pvp:select:1018"), None);
    assert_eq!(view.action("pvp:activity:2v2"), None);
    view.action("pvp:type:bonus");
    view.action("pvp:bonus:random");
    assert_eq!(view.selected_battleground, 1018);
    assert_eq!(view.selected_arena, Some(ArenaQueueMode::Skirmish2v2));
    assert_eq!(view.action("pvp:queue"), Some(PvpAction::Queue(32)));
    assert_eq!(view.action("pvp:queue"), None, "one pending request only");
    view.receive(PvpStateUpdate {
        snapshot: None,
        message: None,
        error: Some("Party member outside bracket".into()),
    });
    assert_eq!(view.error, "Party member outside bracket");
    assert_eq!(view.action("pvp:queue"), Some(PvpAction::Queue(32)));
    let mut owner = snapshot(BgPhase::Waiting, false);
    owner.battleground = None;
    owner.queue = Some(PvpQueueSnapshot {
        kind: PvpQueueKindSnapshot::Battleground {
            battleground_id: 32,
            name: "Random Battleground".into(),
        },
    });
    receive(&mut view, owner);
    assert_eq!(
        view.action("pvp:queue"),
        None,
        "received queue blocks another join"
    );
    assert_eq!(view.action("pvp:dequeue"), Some(PvpAction::Dequeue));
    let mut clear = snapshot(BgPhase::Waiting, false);
    clear.battleground = None;
    receive(&mut view, clear);
    view.action("pvp:type:specific");
    assert_eq!(
        view.action("pvp:queue"),
        Some(PvpAction::Arena(ArenaQueueMode::Skirmish2v2))
    );
    let mut clear = snapshot(BgPhase::Waiting, false);
    clear.battleground = None;
    receive(&mut view, clear);
    view.action("pvp:select:1018");
    assert_eq!(view.action("pvp:queue"), Some(PvpAction::Queue(1018)));
}

#[test]
fn node_battleground_forever_hud_columns_and_results() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    {
        let skin = ActiveSkin::Forever;
        set_thread_skin(skin);
        use shared::battleground::{arathi_basin, battle_for_gilneas};
        for (template, map, widget, state_id, pixels) in [
            (arathi_basin(), 529, 1645, 17325, [39, 75, 1, 37]),
            (arathi_basin(), 2107, 1645, 17325, [39, 75, 1, 37]),
            (battle_for_gilneas(), 761, 1670, 17359, [1, 37, 343, 379]),
        ] {
            let rules = shared::battleground::node_rules(template.map_id).unwrap();
            let mut state = snapshot(BgPhase::InProgress, true);
            let bg = state.battleground.as_mut().unwrap();
            bg.battleground_id = template.id;
            bg.map_id = map;
            bg.name = template.name;
            bg.score_a = 1200;
            bg.world_states = vec![(state_id, 2), (6875, 1), (6876, 50), (6877, 2)];
            bg.players[0].objective_scores = vec![(rules.assault_stat, 5), (rules.defense_stat, 1)];
            let mut view = PvpView {
                scoreboard: true,
                ..Default::default()
            };
            receive(&mut view, state.clone());
            view.scoreboard = true;
            let mut context = SharedContext::new();
            context.insert(skin);
            context.insert(view.clone());
            let mut registry = FrameRegistry::new(1280.0, 720.0);
            let mut screen = Screen::new(pvp_screen);
            screen.sync(&context, &mut registry);
            assert_text(
                &registry,
                "WorldStateScore",
                "Alliance 1200 / 1500    Horde 1 / 1500",
            );
            assert_objective_icon(
                &registry,
                &format!("WorldStateWidget{widget}leftIcon1"),
                (190.0, 18.0),
                pixels,
            );
            assert!(
                registry
                    .get_by_name("WorldStateCaptureBar723Frame")
                    .is_none()
            );
            // The legacy map alias has widget membership, but no project scoreboard layout.
            if map != template.map_id {
                continue;
            }
            assert_text(&registry, "PVPMatchCategory7", "Bases Assaulted");
            assert_text(&registry, "PVPMatchCategory8", "Bases Defended");
            assert_text(
                &registry,
                &format!("PVPMatchPlayer81Stat{}", rules.assault_stat),
                "5",
            );
            assert_text(
                &registry,
                &format!("PVPMatchPlayer81Stat{}", rules.defense_stat),
                "1",
            );
            view.action("pvp:score-close");
            let bg = state.battleground.as_mut().unwrap();
            bg.phase = BgPhase::Ended;
            bg.outcome = Some(BgOutcome::Winner(BgTeam::A));
            receive(&mut view, state);
            context.insert(view);
            screen.sync(&context, &mut registry);
            assert_text(&registry, "PVPMatchOutcome", "Victory");
        }
    }
    set_thread_skin(ActiveSkin::Modern);
}

/// Window #6 AV victory: battleground rows showed dashes for measured combat counters.
#[test]
fn battleground_results_show_measured_combat_counters_and_honor_change() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut state = snapshot(BgPhase::Ended, true);
        let bg = state.battleground.as_mut().unwrap();
        bg.outcome = Some(BgOutcome::Winner(BgTeam::A));
        bg.honor_reward = Some(2108);
        let row = &mut bg.players[0];
        (
            row.killing_blows,
            row.deaths,
            row.damage_done,
            row.healing_done,
        ) = (3, 1, 1200, 450);
        row.honorable_kills = Some(4);
        let mut view = PvpView::default();
        receive(&mut view, state);
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view);
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        Screen::new(pvp_screen).sync(&context, &mut registry);
        assert_text(&registry, "PVPMatchOutcome", "Victory");
        assert_text(&registry, "PVPMatchHonorReward", "Honor: 2108");
        for (name, value) in [
            ("PVPMatchPlayer81KB", "3"),
            ("PVPMatchPlayer81HK", "4"),
            ("PVPMatchPlayer81Deaths", "1"),
            ("PVPMatchPlayer81Damage", "1200"),
            ("PVPMatchPlayer81Healing", "450"),
        ] {
            assert_text(&registry, name, value);
        }
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn eye_of_the_storm_forever_tower_flag_hud_and_results() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let template = shared::battleground::eye_of_the_storm();
    {
        let skin = ActiveSkin::Forever;
        set_thread_skin(skin);
        let mut state = snapshot(BgPhase::InProgress, true);
        let bg = state.battleground.as_mut().unwrap();
        bg.battleground_id = template.id;
        bg.map_id = template.map_id;
        bg.name = template.name.clone();
        bg.score_a = 75;
        // Fel Reaver Alliance 2726, Blood Elf Horde 2724, Draenei uncontrolled 2731,
        // Netherstorm flag carried (8863 = FlagState::Taken).
        bg.world_states = vec![
            (2726, 1),
            (2724, 1),
            (2731, 1),
            (8863, 2),
            (9808, 2),
            (9809, 1),
        ];
        bg.players[0].objective_scores = vec![(183, 1)];
        let mut view = PvpView::default();
        receive(&mut view, state.clone());
        view.scoreboard = true;
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view.clone());
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        let mut screen = Screen::new(pvp_screen);
        screen.sync(&context, &mut registry);
        assert_text(
            &registry,
            "WorldStateScore",
            "Alliance 75 / 1500    Horde 1 / 1500",
        );
        assert_text(
            &registry,
            "WorldStateNode184081",
            "Fel Reaver Ruins\nAlliance",
        );
        assert_text(&registry, "WorldStateNode184080", "Blood Elf Tower\nHorde");
        assert_text(
            &registry,
            "WorldStateNode184083",
            "Draenei Ruins\nUncontrolled",
        );
        assert_text(&registry, "WorldStateNode184082", "Mage Tower\n—");
        assert_objective_icon(
            &registry,
            "WorldStateWidget1672leftIcon1",
            (190.0, 18.0),
            [115, 151, 305, 341],
        );
        assert!(registry.get_by_name("WorldStateEyeFlag").is_none());
        assert_text(&registry, "PVPMatchCategory7", "Flag Captures");
        assert!(registry.get_by_name("PVPMatchCategory8").is_none());
        assert_text(&registry, "PVPMatchPlayer81Stat183", "1");
        view.action("pvp:score-close");
        let bg = state.battleground.as_mut().unwrap();
        bg.phase = BgPhase::Ended;
        bg.outcome = Some(BgOutcome::Winner(BgTeam::A));
        receive(&mut view, state);
        context.insert(view);
        screen.sync(&context, &mut registry);
        assert_text(&registry, "PVPMatchOutcome", "Victory");
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn kotmogu_forever_orb_hud_source_columns_queue_and_results() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    {
        let skin = ActiveSkin::Forever;
        set_thread_skin(skin);
        let template = shared::battleground::temple_of_kotmogu();
        let mut state = snapshot(BgPhase::InProgress, true);
        let bg = state.battleground.as_mut().unwrap();
        bg.battleground_id = template.id;
        bg.map_id = template.map_id;
        bg.name = template.name.clone();
        bg.score_a = 42;
        bg.world_states = vec![(6964, 1), (6969, 1), (6716, 1), (6715, 1)];
        bg.players[0].objective_scores = vec![(418, 1), (419, 42)];
        let mut view = PvpView::default();
        view.action("pvp:select:699");
        assert_eq!(view.action("pvp:queue"), Some(PvpAction::Queue(699)));
        receive(&mut view, state.clone());
        view.scoreboard = true;
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view.clone());
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        let mut screen = Screen::new(pvp_screen);
        screen.sync(&context, &mut registry);
        assert_text(
            &registry,
            "WorldStateScore",
            "Alliance 42 / 1500    Horde 1 / 1500",
        );
        assert_objective_icon(
            &registry,
            "WorldStateWidget1683leftIcon4",
            (182.0, 26.0),
            [305, 341, 191, 227],
        );
        assert_objective_icon(
            &registry,
            "WorldStateWidget1683rightIcon2",
            (222.0, 26.0),
            [381, 417, 191, 227],
        );
        assert!(
            registry
                .get_by_name("WorldStateWidget1683leftIcon1")
                .is_none()
        );
        assert!(
            registry
                .get_by_name("WorldStateWidget1683leftIcon2")
                .is_none()
        );
        assert_text(&registry, "PVPMatchCategory7", "Orb Possessions");
        assert_text(&registry, "PVPMatchCategory8", "Victory Points");
        assert_text(&registry, "PVPMatchPlayer81Stat418", "1");
        assert_text(&registry, "PVPMatchPlayer81Stat419", "42");
        view.action("pvp:score-close");
        let bg = state.battleground.as_mut().unwrap();
        bg.phase = BgPhase::Ended;
        bg.outcome = Some(BgOutcome::Winner(BgTeam::A));
        bg.world_states = vec![(6966, 1), (6969, 0), (6964, 1)];
        receive(&mut view, state);
        context.insert(view);
        screen.sync(&context, &mut registry);
        assert_objective_icon(
            &registry,
            "WorldStateWidget1683leftIcon1",
            (182.0, 26.0),
            [191, 227, 191, 227],
        );
        assert_objective_icon(
            &registry,
            "WorldStateWidget1683leftIcon4",
            (155.0, 26.0),
            [305, 341, 191, 227],
        );
        assert!(
            registry
                .get_by_name("WorldStateWidget1683rightIcon2")
                .is_none()
        );
        assert_text(&registry, "PVPMatchOutcome", "Victory");
        assert!(registry.get_by_name("PVPMatchHonorReward").is_none());
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn silvershard_forever_visible_queue_retains_cart_hud_and_results() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    {
        let skin = ActiveSkin::Forever;
        set_thread_skin(skin);
        let template = shared::battleground::silvershard_mines();
        let mut state = snapshot(BgPhase::InProgress, true);
        let bg = state.battleground.as_mut().unwrap();
        bg.battleground_id = template.id;
        bg.map_id = template.map_id;
        bg.name = template.name;
        bg.score_a = 42;
        bg.world_states = vec![(6881, 1), (6879, 1), (6439, 0), (6440, 0)];
        bg.players[0].objective_scores = vec![(428, 3)];
        let mut view = PvpView {
            visible: true,
            ..Default::default()
        };
        view.action("pvp:select:708");
        assert_eq!(view.selected_battleground, 708);
        assert_eq!(view.action("pvp:queue"), Some(PvpAction::Queue(708)));
        receive(&mut view, state.clone());
        view.scoreboard = true;
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view.clone());
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        let mut screen = Screen::new(pvp_screen);
        screen.sync(&context, &mut registry);
        assert!(
            registry
                .get_by_name("HonorFrameSpecificBattlegroundButton708")
                .is_some()
        );
        assert_text(
            &registry,
            "WorldStateScore",
            "Alliance 42 / 1500    Horde 1 / 1500",
        );
        assert_objective_icon(
            &registry,
            "WorldStateWidget1700leftIcon2",
            (190.0, 18.0),
            [191, 227, 267, 303],
        );
        assert_objective_icon(
            &registry,
            "WorldStateWidget1700rightIcon3",
            (222.0, 18.0),
            [191, 227, 419, 455],
        );
        assert!(
            registry
                .get_by_name("WorldStateWidget1700leftIcon3")
                .is_none()
        );
        assert!(
            registry
                .get_by_name("WorldStateWidget1700rightIcon1")
                .is_none()
        );
        assert_text(&registry, "PVPMatchCategory7", "Carts Controlled");
        assert_text(&registry, "PVPMatchPlayer81Stat428", "3");
        assert!(registry.get_by_name("WorldStateFlags").is_none());
        view.action("pvp:score-close");
        let bg = state.battleground.as_mut().unwrap();
        bg.phase = BgPhase::Ended;
        bg.outcome = Some(BgOutcome::Winner(BgTeam::A));
        receive(&mut view, state);
        context.insert(view);
        screen.sync(&context, &mut registry);
        assert_text(&registry, "PVPMatchOutcome", "Victory");
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn silvershard_forever_capture_bars_use_recipient_states_and_move_the_faction_spark() {
    use ui_toolkit::layout_values::Val;
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    {
        let skin = ActiveSkin::Forever;
        set_thread_skin(skin);
        let mut state = snapshot(BgPhase::InProgress, true);
        let bg = state.battleground.as_mut().unwrap();
        bg.battleground_id = 708;
        bg.map_id = 727;
        bg.world_states = vec![(6875, 1), (6876, 50), (6877, 2), (9601, 0), (9602, 0)];
        let mut view = PvpView::default();
        receive(&mut view, state.clone());
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view.clone());
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        let mut screen = Screen::new(pvp_screen);
        screen.sync(&context, &mut registry);
        let spark_left = |r: &FrameRegistry| {
            let frame = r
                .get(r.get_by_name("WorldStateCaptureBar723Spark").unwrap())
                .unwrap();
            let Val::Px(left) = frame.position.left else {
                panic!("absolute capture spark")
            };
            left
        };
        let before = spark_left(&registry);
        assert_size(&registry, "WorldStateCaptureBar723Frame", 173.0, 26.0);
        assert!(
            registry
                .get_by_name("WorldStateCaptureBar794Spark")
                .is_none()
        );
        state.battleground.as_mut().unwrap().world_states =
            vec![(6875, 1), (6876, 80), (6877, 2), (9601, 0), (9602, 0)];
        receive(&mut view, state.clone());
        context.insert(view.clone());
        screen.sync(&context, &mut registry);
        assert!((spark_left(&registry) - before - 37.2).abs() < 0.01);
        state.battleground.as_mut().unwrap().world_states = vec![(6875, 0), (9601, 0), (9602, 0)];
        receive(&mut view, state);
        context.insert(view);
        screen.sync(&context, &mut registry);
        assert!(
            registry
                .get_by_name("WorldStateCaptureBar723Spark")
                .is_none()
        );
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn epic_both_skin_source_queue_reinforcement_hud_columns_and_results() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    for template in [
        shared::battleground::alterac_valley(),
        shared::battleground::isle_of_conquest(),
    ] {
        let is_alterac = template.id == 1;
        let starting_score = template.starting_reinforcements;
        let remaining_score = starting_score - 75;
        let columns = shared::battleground::pvp_stat_columns(template.map_id);
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            set_thread_skin(skin);
            let mut state = snapshot(BgPhase::InProgress, true);
            let bg = state.battleground.as_mut().unwrap();
            bg.battleground_id = template.id;
            bg.map_id = template.map_id;
            bg.name = template.name.clone();
            bg.score_a = starting_score;
            bg.score_b = remaining_score;
            bg.world_states = if is_alterac {
                vec![(3127, 700), (3128, 625), (3136, 700), (1368, 1)]
            } else {
                vec![(4226, 400), (4227, 325), (17377, 400), (4309, 1)]
            };
            bg.players[0].objective_scores =
                columns.iter().map(|column| (column.stat, 2)).collect();
            let mut view = PvpView {
                visible: true,
                ..Default::default()
            };
            view.action(&format!("pvp:select:{}", template.id));
            assert_eq!(
                view.action("pvp:queue"),
                Some(PvpAction::Queue(template.id))
            );
            receive(&mut view, state.clone());
            view.scoreboard = true;
            let mut context = SharedContext::new();
            context.insert(skin);
            context.insert(view.clone());
            let mut registry = FrameRegistry::new(1280.0, 720.0);
            let mut screen = Screen::new(pvp_screen);
            screen.sync(&context, &mut registry);
            assert!(
                registry
                    .get_by_name(&format!(
                        "HonorFrameSpecificBattlegroundButton{}",
                        template.id
                    ))
                    .is_some()
            );
            assert_text(
                &registry,
                "WorldStateScore",
                &format!(
                    "Alliance {starting_score} / {starting_score}    Horde {remaining_score} / {starting_score}"
                ),
            );
            assert!(registry.get_by_name("WorldStateFlags").is_none());
            let titles: &[&str] = if is_alterac {
                &[
                    "Graveyards Assaulted",
                    "Graveyards Defended",
                    "Towers Assaulted",
                    "Towers Defended",
                    "Secondary Objectives",
                ]
            } else {
                &["Bases Assaulted", "Bases Defended"]
            };
            for (index, title) in titles.iter().enumerate() {
                assert_text(&registry, &format!("PVPMatchCategory{}", index + 7), title);
            }
            for column in columns {
                assert_text(
                    &registry,
                    &format!("PVPMatchPlayer81Stat{}", column.stat),
                    "2",
                );
            }
            view.action("pvp:score-close");
            let bg = state.battleground.as_mut().unwrap();
            bg.phase = BgPhase::Ended;
            bg.outcome = Some(BgOutcome::Winner(BgTeam::A));
            receive(&mut view, state);
            context.insert(view);
            screen.sync(&context, &mut registry);
            assert_text(&registry, "PVPMatchOutcome", "Victory");
        }
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn deephaul_forever_conditioned_cart_crystal_hud_and_automatic_results() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let template = shared::battleground::deephaul_ravine();
    {
        let skin = ActiveSkin::Forever;
        set_thread_skin(skin);
        let mut state = snapshot(BgPhase::InProgress, true);
        let bg = state.battleground.as_mut().unwrap();
        bg.battleground_id = template.id;
        bg.map_id = template.map_id;
        bg.name = template.name.clone();
        bg.score_a = 1400;
        bg.world_states = vec![
            (7852, 1),
            (25415, 1),
            (25414, 0),
            (25421, 0),
            (25420, 1),
            (25412, 3),
            (1545, 2),
            (1546, 1),
            (25416, 1),
            (25417, 60),
            (25418, 2),
        ];
        bg.players[0].objective_scores = vec![(1020, 2), (1021, 3)];
        let mut view = PvpView {
            visible: true,
            ..Default::default()
        };
        view.action("pvp:select:1110");
        assert_eq!(view.action("pvp:queue"), Some(PvpAction::Queue(1110)));
        receive(&mut view, state.clone());
        view.scoreboard = true;
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view.clone());
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        let mut screen = Screen::new(pvp_screen);
        screen.sync(&context, &mut registry);
        assert_text(
            &registry,
            "WorldStateScore",
            "Alliance 1400 / 1500    Horde 1 / 1500",
        );
        assert_objective_icon(
            &registry,
            "WorldStateWidget5385leftIcon2",
            (190.0, 18.0),
            [191, 227, 267, 303],
        );
        assert_objective_icon(
            &registry,
            "WorldStateWidget5385rightIcon1",
            (222.0, 18.0),
            [191, 227, 343, 379],
        );
        assert_objective_icon(
            &registry,
            "WorldStateWidget6154leftIcon1",
            (190.0, 18.0),
            [115, 151, 305, 341],
        );
        assert!(
            registry
                .get_by_name("WorldStateCaptureBar5383Frame")
                .is_some()
        );
        assert!(registry.get_by_name("WorldStateCart0").is_none());
        assert_text(&registry, "PVPMatchCategory7", "Flag Captures");
        assert_text(&registry, "PVPMatchCategory8", "Carts Controlled");
        assert_text(&registry, "PVPMatchPlayer81Stat1020", "2");
        assert_text(&registry, "PVPMatchPlayer81Stat1021", "3");
        for phase_gate in [Some(0), None] {
            let bg = state.battleground.as_mut().unwrap();
            bg.world_states.retain(|(id, _)| *id != 7852);
            bg.world_states
                .extend(phase_gate.map(|value| (7852, value)));
            receive(&mut view, state.clone());
            context.insert(view.clone());
            screen.sync(&context, &mut registry);
            assert!(
                registry
                    .get_by_name("WorldStateWidget5385leftIcon2")
                    .is_none()
            );
            assert!(
                registry
                    .get_by_name("WorldStateWidget6154leftIcon1")
                    .is_some()
            );
        }
        view.action("pvp:score-close");
        let bg = state.battleground.as_mut().unwrap();
        bg.phase = BgPhase::Ended;
        bg.outcome = Some(BgOutcome::Winner(BgTeam::A));
        receive(&mut view, state);
        context.insert(view);
        screen.sync(&context, &mut registry);
        assert_text(&registry, "PVPMatchOutcome", "Victory");
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn seething_both_skin_resource_score_source_column_and_automatic_results() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let template = shared::battleground::seething_shore();
        let mut state = snapshot(BgPhase::InProgress, true);
        let bg = state.battleground.as_mut().unwrap();
        bg.battleground_id = template.id;
        bg.map_id = template.map_id;
        bg.name = template.name;
        bg.score_a = 1400;
        bg.world_states = vec![(13845, 1400), (13844, 1), (13846, 1500)];
        bg.players[0].objective_scores = vec![(744, 14)];
        let mut view = PvpView {
            visible: true,
            ..Default::default()
        };
        view.action("pvp:select:894");
        assert_eq!(view.selected_battleground, 894);
        assert_eq!(view.action("pvp:queue"), Some(PvpAction::Queue(894)));
        receive(&mut view, state.clone());
        view.scoreboard = true;
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view.clone());
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        let mut screen = Screen::new(pvp_screen);
        screen.sync(&context, &mut registry);
        assert_text(
            &registry,
            "WorldStateScore",
            "Alliance 1400 / 1500    Horde 1 / 1500",
        );
        assert_text(&registry, "PVPMatchCategory7", "Azerite Collected");
        assert_text(&registry, "PVPMatchPlayer81Stat744", "14");
        assert!(
            registry.get_by_name("WorldStateFlags").is_none(),
            "resource race has no team flags"
        );
        view.action("pvp:score-close");
        let bg = state.battleground.as_mut().unwrap();
        bg.phase = BgPhase::Ended;
        bg.score_a = 1500;
        bg.players[0].objective_scores = vec![(744, 15)];
        bg.outcome = Some(BgOutcome::Winner(BgTeam::A));
        receive(&mut view, state);
        context.insert(view);
        screen.sync(&context, &mut registry);
        assert_text(&registry, "PVPMatchOutcome", "Victory");
        assert_text(&registry, "PVPMatchPlayer81Stat744", "15");
    }
    set_thread_skin(ActiveSkin::Modern);
}

fn assert_objective_icon(
    registry: &FrameRegistry,
    name: &str,
    (left, size): (f32, f32),
    pixels: [u16; 4],
) {
    use ui_toolkit::{layout_values::Val, widgets::texture::TextureSource};
    let frame = registry
        .get(registry.get_by_name(name).expect(name))
        .unwrap();
    assert!(frame.visible);
    assert_eq!(frame.position.left, Val::Px(left));
    assert_eq!((frame.width.value(), frame.height.value()), (size, size));
    let art = registry
        .get(registry.get_by_name(&format!("{name}Art")).unwrap())
        .unwrap();
    let Some(WidgetData::Texture(texture)) = &art.widget_data else {
        panic!("{name} must draw a texture");
    };
    assert_eq!(texture.source, TextureSource::FileDataId(2829779));
    assert_eq!(
        texture.tex_coords,
        pixels.map(|pixel| f32::from(pixel) / 512.0)
    );
}

fn assert_text(registry: &FrameRegistry, name: &str, expected: &str) {
    let handle = registry
        .get_by_name(name)
        .unwrap_or_else(|| panic!("{name}: missing font string"));
    let frame = registry.get(handle).unwrap();
    let WidgetData::FontString(label) = frame.widget_data.as_ref().unwrap() else {
        panic!("{name}: expected a native font string")
    };
    assert_eq!(label.text, expected);
}

#[test]
fn retail_pvp_activity_rows_use_authored_templates_and_keep_bracket_actions() {
    use game_engine_ui_pvp::battleground::PvpCategory;
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut shared = SharedContext::new();
        shared.insert(skin);
        shared.insert(PvpView {
            visible: true,
            category: PvpCategory::Rated,
            ..Default::default()
        });
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(pvp_screen).sync(&shared, &mut registry);
        let rated = registry
            .get(registry.get_by_name("ConquestFrameArena2v2").unwrap())
            .unwrap();
        assert_eq!((rated.width.value(), rated.height.value()), (365.0, 56.0));
        assert_eq!(
            (rated.position.left, rated.position.top),
            (
                ui_toolkit::layout_values::Val::Px(238.0),
                ui_toolkit::layout_values::Val::Px(227.0)
            )
        );
        assert_eq!(rated.onclick.as_deref(), Some("pvp:rated:2v2"));
        shared.insert(PvpView {
            visible: true,
            ..Default::default()
        });
        Screen::new(pvp_screen).sync(&shared, &mut registry);
        let casual = registry
            .get(registry.get_by_name("HonorFrameArena2v2Button").unwrap())
            .unwrap();
        assert_eq!((casual.width.value(), casual.height.value()), (365.0, 54.0));
        assert_eq!(casual.onclick.as_deref(), Some("pvp:activity:2v2"));
    }
}

#[test]
fn retail_scoreboard_tabs_use_source_anchor_spacing_and_filter_actions() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut view = PvpView {
            scoreboard: true,
            ..Default::default()
        };
        receive(&mut view, snapshot(BgPhase::InProgress, true));
        view.scoreboard = true;
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view.clone());
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(pvp_screen).sync(&context, &mut registry);
        let first = registry
            .get(registry.get_by_name("PVPScoreboardTab1").unwrap())
            .unwrap();
        assert_eq!(first.height.value(), 32.0);
        assert_eq!(
            first.position.left,
            ui_toolkit::layout_values::Val::Px(40.0)
        );
        assert_eq!(
            first.position.top,
            ui_toolkit::layout_values::Val::Px(348.0)
        );
        let second = registry
            .get(registry.get_by_name("PVPScoreboardTab2").unwrap())
            .unwrap();
        assert_eq!(
            second.position.left,
            ui_toolkit::layout_values::Val::Px(40.0 + first.width.value() + 3.0)
        );
        assert_eq!(second.onclick.as_deref(), Some("pvp:alliance"));
        view.action("pvp:alliance");
        assert_eq!(view.filter, Some(BgTeam::A));
        view.action("pvp:all");
        assert_eq!(view.filter, None);
    }
}

fn assert_size(registry: &FrameRegistry, name: &str, width: f32, height: f32) {
    let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
    assert_eq!(frame.width, ui_toolkit::frame::Dimension::Fixed(width));
    assert_eq!(frame.height, ui_toolkit::frame::Dimension::Fixed(height));
}
fn receive(view: &mut PvpView, state: PvpSnapshot) {
    view.receive(PvpStateUpdate {
        snapshot: Some(state),
        message: None,
        error: None,
    });
}
#[test]
fn arena_queue_actions_and_enemy_frames_use_authoritative_units_in_both_skins() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let mut view = PvpView::default();
    assert_eq!(view.action("pvp:activity:2v2"), None);
    assert_eq!(
        view.action("pvp:queue"),
        Some(PvpAction::Arena(ArenaQueueMode::Skirmish2v2))
    );
    assert_eq!(view.action("pvp:queue"), None);
    view.receive(PvpStateUpdate {
        snapshot: None,
        message: None,
        error: Some("refused".into()),
    });
    assert_eq!(view.action("pvp:activity:3v3"), None);
    assert_eq!(
        view.action("pvp:queue"),
        Some(PvpAction::Arena(ArenaQueueMode::Skirmish3v3))
    );
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut state = snapshot(BgPhase::Waiting, true);
        let bg = state.battleground.as_mut().unwrap();
        bg.name = "Ruins of Lordaeron".into();
        bg.map_id = 572;
        bg.arena = Some(ArenaMatchSnapshot {
            mode: ArenaQueueMode::Skirmish2v2,
            preparation_remaining_secs: Some(59),
            shadow_sight_available: false,
            rating_changes: Vec::new(),
            shuffle: None,
            units: vec![
                ArenaUnitSnapshot {
                    character_id: 81,
                    entity: 81,
                    name: "Friend".into(),
                    class: 1,
                    team: BgTeam::A,
                    health: 100,
                    max_health: 100,
                },
                ArenaUnitSnapshot {
                    character_id: 82,
                    entity: 82,
                    name: "Enemy".into(),
                    class: 8,
                    team: BgTeam::B,
                    health: 40,
                    max_health: 100,
                },
            ],
        });
        let mut view = PvpView::default();
        receive(&mut view, state);
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view);
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        let mut screen = Screen::new(pvp_screen);
        screen.sync(&context, &mut registry);
        assert!(registry.get_by_name("WorldStateFlags").is_none());
        assert!(registry.get_by_name("CompactArenaFrameMember1").is_some());
        assert!(registry.get_by_name("CompactArenaFrameMember2").is_none());
        let timer = registry
            .get(registry.get_by_name("ArenaPreparationTimer").unwrap())
            .unwrap();
        let WidgetData::FontString(timer) = timer.widget_data.as_ref().unwrap() else {
            panic!("preparation label");
        };
        assert!(timer.text.contains("59"));
    }
}

#[test]
fn solo_shuffle_both_skins_queue_unrated_and_show_character_round_wins() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let mut view = PvpView::default();
    assert_eq!(view.action("pvp:rated:shuffle"), None);
    assert_eq!(
        view.action("pvp:rated:queue"),
        Some(PvpAction::Arena(ArenaQueueMode::SoloShuffle))
    );
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut state = snapshot(BgPhase::Ended, true);
        let bg = state.battleground.as_mut().unwrap();
        bg.map_id = 2547;
        bg.outcome = Some(BgOutcome::Draw);
        bg.arena = Some(ArenaMatchSnapshot {
            mode: ArenaQueueMode::SoloShuffle,
            preparation_remaining_secs: None,
            shadow_sight_available: false,
            units: Vec::new(),
            rating_changes: Vec::new(),
            shuffle: Some(SoloShuffleSnapshot {
                round: 6,
                total_rounds: 6,
                rounds_won: vec![(81, 4)],
            }),
        });
        let mut view = PvpView::default();
        receive(&mut view, state);
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view);
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        let mut screen = Screen::new(pvp_screen);
        screen.sync(&context, &mut registry);
        let label = |name| {
            let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
            let WidgetData::FontString(data) = frame.widget_data.as_ref().unwrap() else {
                panic!("label")
            };
            data.text.clone()
        };
        assert_eq!(label("PVPMatchPlayer81RoundsWon"), "4");
        assert_eq!(label("PVPMatchCategory7"), "Rounds Won");
        assert_eq!(label("PVPMatchOutcome"), "Solo Shuffle complete");
        assert!(registry.get_by_name("PVPMatchPlayer81Rating").is_none());
    }
}

#[test]
fn rated_arena_ui_sends_selected_bracket_and_shows_only_played_match_rating_changes() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut view = PvpView {
            visible: true,
            ..Default::default()
        };
        view.action("pvp:category:rated");
        view.action("pvp:rated:3v3");
        assert_eq!(
            view.action("pvp:rated:queue"),
            Some(PvpAction::Rated(PvpBracketSnapshot::Arena3v3))
        );
        assert_eq!(view.action("pvp:rated:queue"), None);
        let mut state = snapshot(BgPhase::Ended, true);
        let bg = state.battleground.as_mut().unwrap();
        bg.players[0].killing_blows = 2;
        bg.players[0].damage_done = 120;
        bg.players[0].healing_done = 45;
        bg.arena = Some(ArenaMatchSnapshot {
            mode: ArenaQueueMode::Rated2v2,
            preparation_remaining_secs: Some(0),
            shadow_sight_available: true,
            units: Vec::new(),
            shuffle: None,
            rating_changes: vec![ArenaRatingChange {
                character_id: 81,
                rating_before: 0,
                rating_after: 48,
                mmr_before: 1500,
                mmr_after: 1512,
            }],
        });
        receive(&mut view, state);
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view);
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        let mut screen = Screen::new(pvp_screen);
        screen.sync(&context, &mut registry);
        assert!(registry.get_by_name("ConquestFrameArena2v2").is_some());
        assert!(registry.get_by_name("ConquestFrameArena3v3").is_some());
        let rating = registry
            .get(registry.get_by_name("PVPMatchPlayer81Rating").unwrap())
            .unwrap();
        let WidgetData::FontString(rating) = rating.widget_data.as_ref().unwrap() else {
            panic!("rating result");
        };
        assert!(rating.text.contains("+48"));
        for (name, value) in [
            ("PVPMatchPlayer81KB", "2"),
            ("PVPMatchPlayer81Damage", "120"),
            ("PVPMatchPlayer81Healing", "45"),
        ] {
            let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
            let WidgetData::FontString(label) = frame.widget_data.as_ref().unwrap() else {
                panic!("score label");
            };
            assert_eq!(label.text, value);
        }
        assert!(registry.get_by_name("PVPMatchPlayer81Captures").is_none());
    }
}

#[test]
fn node_battleground_selection_preserves_queue_identity() {
    for id in [1018, 120, 108, 7] {
        let mut view = PvpView::default();
        assert_eq!(view.action(&format!("pvp:select:{id}")), None);
        assert_eq!(view.action("pvp:queue"), Some(PvpAction::Queue(id)));
        assert_eq!(view.action("pvp:queue"), None);
    }
}

#[test]
fn battleground_running_copy_invite_both_skins_renders_and_sends_owned_accept_or_decline() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        for (action, accepted) in [("pvp:accept", true), ("pvp:decline", false)] {
            let mut view = PvpView::default();
            receive(&mut view, snapshot(BgPhase::InProgress, false));
            let mut context = SharedContext::new();
            context.insert(skin);
            context.insert(view.clone());
            let mut registry = FrameRegistry::new(1280.0, 720.0);
            let mut screen = Screen::new(pvp_screen);
            screen.sync(&context, &mut registry);
            assert!(
                registry.get_by_name("PVPReadyDialog").is_some(),
                "unaccepted running-copy invite must show the existing ready dialog in {skin:?}"
            );
            assert_size(&registry, "PVPReadyDialog", 306.0, 210.0);
            assert!(
                registry
                    .get_by_name("PVPReadyDialogEnterBattleButton")
                    .is_some()
            );
            assert!(
                registry
                    .get_by_name("PVPReadyDialogLeaveQueueButton")
                    .is_some()
            );
            assert_eq!(
                view.action(action),
                Some(PvpAction::Respond {
                    match_id: 71,
                    accepted
                })
            );
            assert_eq!(
                view.action("pvp:accept"),
                None,
                "one pending request until authority responds"
            );
            assert_eq!(view.action("pvp:decline"), None);
            let mut acknowledged = snapshot(BgPhase::InProgress, true);
            if !accepted {
                acknowledged.battleground = None;
            }
            receive(&mut view, acknowledged);
            context.insert(view);
            screen.sync(&context, &mut registry);
            assert!(registry.get_by_name("PVPReadyDialog").is_none());
        }
    }
    set_thread_skin(ActiveSkin::Modern);
}

fn assert_ready_dialog_top_anchor(skin: ActiveSkin, viewport: [f32; 2]) {
    use ui_toolkit::layout_values::Val;

    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(skin);
    for phase in [BgPhase::Waiting, BgPhase::InProgress] {
        let mut view = PvpView {
            visible: true,
            viewport,
            ..Default::default()
        };
        receive(&mut view, snapshot(phase, false));
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view.clone());
        let mut registry = FrameRegistry::new(viewport[0], viewport[1]);
        let mut screen = Screen::new(pvp_screen);
        screen.sync(&context, &mut registry);
        let dialog = registry
            .get(registry.get_by_name("PVPReadyDialog").unwrap())
            .unwrap();
        assert_eq!(
            (dialog.position.left, dialog.position.top),
            (Val::Px((viewport[0] - 306.0) / 2.0), Val::Px(135.0)),
            "Retail first popup anchors TOP-center/down135, {skin:?}/{viewport:?}/{phase:?}"
        );
        assert_size(&registry, "PVPUIFrame", 788.0, 428.0);
        view.visible = false;
        context.insert(view);
        screen.sync(&context, &mut registry);
        assert!(registry.get_by_name("PVPUIFrame").is_none());
        let dialog = registry
            .get(registry.get_by_name("PVPReadyDialog").unwrap())
            .unwrap();
        assert_eq!(dialog.position.top, Val::Px(135.0));
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn battleground_ready_placement_modern_1280() {
    assert_ready_dialog_top_anchor(ActiveSkin::Modern, [1280.0, 720.0]);
}

#[test]
fn battleground_ready_placement_modern_1920() {
    assert_ready_dialog_top_anchor(ActiveSkin::Modern, [1920.0, 1080.0]);
}

#[test]
fn battleground_ready_placement_forever_1280() {
    assert_ready_dialog_top_anchor(ActiveSkin::Forever, [1280.0, 720.0]);
}

#[test]
fn battleground_ready_placement_forever_1920() {
    assert_ready_dialog_top_anchor(ActiveSkin::Forever, [1920.0, 1080.0]);
}

#[test]
fn battleground_invitation_phase_guards_keep_accepted_ended_and_running_arena_unactionable() {
    for (phase, accepted, arena, responds) in [
        (BgPhase::Waiting, false, true, true),
        (BgPhase::InProgress, false, true, false),
        (BgPhase::InProgress, true, false, false),
        (BgPhase::Ended, false, false, false),
        (BgPhase::Ended, false, true, false),
    ] {
        for action in ["pvp:accept", "pvp:decline"] {
            let mut state = snapshot(phase, accepted);
            if arena {
                state.battleground.as_mut().unwrap().arena = Some(ArenaMatchSnapshot {
                    mode: ArenaQueueMode::Skirmish2v2,
                    preparation_remaining_secs: None,
                    shadow_sight_available: false,
                    units: Vec::new(),
                    rating_changes: Vec::new(),
                    shuffle: None,
                });
            }
            let mut view = PvpView::default();
            receive(&mut view, state);
            let expected = responds.then_some(PvpAction::Respond {
                match_id: 71,
                accepted: action == "pvp:accept",
            });
            assert_eq!(
                view.action(action),
                expected,
                "{phase:?} accepted={accepted} arena={arena}"
            );
        }
    }
}

#[test]
fn battleground_requests_wait_for_authority_and_echo_match_identity() {
    let mut view = PvpView::default();
    assert_eq!(view.action("pvp:queue"), Some(PvpAction::Queue(1014)));
    assert_eq!(view.action("pvp:queue"), None);
    receive(&mut view, snapshot(BgPhase::Waiting, false));
    assert_eq!(
        view.action("pvp:accept"),
        Some(PvpAction::Respond {
            match_id: 71,
            accepted: true
        })
    );
    assert_eq!(view.action("pvp:decline"), None);
    receive(&mut view, snapshot(BgPhase::Waiting, true));
    assert_eq!(view.action("pvp:accept"), None);
    assert_eq!(view.action("pvp:leave"), Some(PvpAction::Leave(71)));
    receive(&mut view, snapshot(BgPhase::InProgress, true));
    assert_eq!(view.action("pvp:leave"), Some(PvpAction::Leave(71)));
    view.receive(PvpStateUpdate {
        snapshot: None,
        message: None,
        error: Some("Denied".into()),
    });
    assert_eq!(view.error, "Denied");
    assert_eq!(view.action("pvp:leave"), Some(PvpAction::Leave(71)));
}
#[test]
fn battleground_both_skins_render_invite_hud_score_rows_and_end_without_fake_honor() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut view = PvpView::default();
        let mut context = SharedContext::new();
        context.insert(skin);
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        let mut screen = Screen::new(pvp_screen);
        receive(&mut view, snapshot(BgPhase::Waiting, false));
        context.insert(view.clone());
        screen.sync(&context, &mut registry);
        assert!(
            registry
                .get_by_name("PVPReadyDialogEnterBattleButton")
                .is_some()
        );
        assert!(
            registry
                .get_by_name("PVPReadyDialogLeaveQueueButton")
                .is_some()
        );
        assert!(registry.get_by_name("PVPUIFrame").is_none());
        assert_size(&registry, "PVPReadyDialog", 306.0, 210.0);
        receive(&mut view, snapshot(BgPhase::InProgress, true));
        view.scoreboard = true;
        context.insert(view.clone());
        screen.sync(&context, &mut registry);
        assert!(registry.get_by_name("PVPReadyDialog").is_none());
        assert!(registry.get_by_name("WorldStateAlwaysUpFrame").is_some());
        assert_size(&registry, "PVPMatchScoreboard", 1024.0, 420.0);
        let row = registry.get_by_name("PVPMatchPlayer81").unwrap();
        let WidgetData::FontString(label) =
            registry.get(row).unwrap().widget_data.as_ref().unwrap()
        else {
            panic!("score text missing")
        };
        assert!(label.text.contains("Flagrunner"));
        // PvpScoreboardLayout orders WSG Flag Returns (0) before Flag Captures (1).
        assert_text(&registry, "PVPMatchCategory7", "Flag Returns");
        assert_text(&registry, "PVPMatchCategory8", "Flag Captures");
        assert_text(&registry, "PVPMatchPlayer81Stat928", "2");
        assert_text(&registry, "PVPMatchPlayer81Stat929", "1");
        view.action("pvp:horde");
        context.insert(view.clone());
        screen.sync(&context, &mut registry);
        assert!(registry.get_by_name("PVPMatchPlayer81").is_none());
        view.action("pvp:all");
        view.action("pvp:score-close");
        receive(&mut view, snapshot(BgPhase::Ended, true));
        context.insert(view);
        screen.sync(&context, &mut registry);
        assert!(registry.get_by_name("PVPMatchResults").is_some());
        assert_size(&registry, "PVPMatchResults", 1024.0, 620.0);
        assert!(registry.get_by_name("PVPMatchLeaveButton").is_some());
        assert!(registry.get_by_name("PVPMatchHonorReward").is_none());
        let mut losing_view = context.get::<PvpView>().unwrap().clone();
        let mut losing_snapshot = snapshot(BgPhase::Ended, true);
        losing_snapshot.battleground.as_mut().unwrap().team = BgTeam::B;
        receive(&mut losing_view, losing_snapshot);
        context.insert(losing_view);
        screen.sync(&context, &mut registry);
        let outcome = registry
            .get(registry.get_by_name("PVPMatchOutcome").unwrap())
            .unwrap();
        let WidgetData::FontString(label) = outcome.widget_data.as_ref().unwrap() else {
            panic!("outcome text missing")
        };
        assert_eq!(label.text, "Defeat");
        context.insert(PvpView {
            visible: true,
            ..Default::default()
        });
        screen.sync(&context, &mut registry);
        assert_size(&registry, "PVPUIFrame", 788.0, 428.0);
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn capture_the_flag_forever_hud_uses_map_widget_membership() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    {
        let skin = ActiveSkin::Forever;
        set_thread_skin(skin);
        let template = shared::battleground::twin_peaks();
        let mut state = snapshot(BgPhase::InProgress, true);
        let bg = state.battleground.as_mut().unwrap();
        bg.battleground_id = template.id;
        bg.map_id = template.map_id;
        bg.name = template.name;
        bg.flags.flag_b = shared::battleground::FlagState::Carried { carrier: 81 };
        bg.world_states = vec![(1545, 1), (1546, 2)];
        bg.players[0].objective_scores = vec![(290, 2), (291, 1)];
        let mut view = PvpView::default();
        receive(&mut view, state.clone());
        view.scoreboard = true;
        let mut context = SharedContext::new();
        context.insert(skin);
        context.insert(view.clone());
        let mut registry = FrameRegistry::new(1280.0, 720.0);
        let mut screen = Screen::new(pvp_screen);
        screen.sync(&context, &mut registry);
        assert_text(
            &registry,
            "WorldStateScore",
            "Alliance 2 / 3    Horde 1 / 3",
        );
        assert_objective_icon(
            &registry,
            "WorldStateWidget1640leftIcon1",
            (176.0, 32.0),
            [305, 341, 77, 113],
        );
        assert!(registry.get_by_name("WorldStateFlags").is_none());
        for map in [2106, 489] {
            let match_data = state.battleground.as_mut().unwrap();
            match_data.map_id = map;
            match_data.battleground_id = 1014;
            receive(&mut view, state.clone());
            context.insert(view.clone());
            screen.sync(&context, &mut registry);
            if map == 2106 {
                assert_objective_icon(
                    &registry,
                    "WorldStateWidget1640leftIcon1",
                    (176.0, 32.0),
                    [305, 341, 77, 113],
                );
                assert!(registry.get_by_name("WorldStateFlags").is_none());
            } else {
                assert!(
                    registry
                        .get_by_name("WorldStateWidget1640leftIcon1")
                        .is_none()
                );
                assert_text(
                    &registry,
                    "WorldStateFlags",
                    "Alliance flag: At base    Horde flag: Carried",
                );
            }
        }
        let bg = state.battleground.as_mut().unwrap();
        bg.map_id = template.map_id;
        bg.battleground_id = template.id;
        receive(&mut view, state.clone());
        context.insert(view.clone());
        screen.sync(&context, &mut registry);
        assert_text(&registry, "PVPMatchCategory7", "Flag Captures");
        assert_text(&registry, "PVPMatchCategory8", "Flag Returns");
        assert_text(&registry, "PVPMatchPlayer81Stat290", "2");
        assert_text(&registry, "PVPMatchPlayer81Stat291", "1");
        view.action("pvp:score-close");
        let bg = state.battleground.as_mut().unwrap();
        bg.phase = BgPhase::Ended;
        bg.score_a = 3;
        bg.outcome = Some(BgOutcome::Winner(BgTeam::A));
        receive(&mut view, state);
        context.insert(view);
        screen.sync(&context, &mut registry);
        assert_text(&registry, "PVPMatchOutcome", "Victory");
        assert!(registry.get_by_name("PVPMatchHonorReward").is_none());
    }
    set_thread_skin(ActiveSkin::Modern);
}
