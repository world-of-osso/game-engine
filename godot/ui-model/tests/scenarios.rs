use game_engine_ui_model::objective_tracker_component::{
    ObjectiveTrackerState, objective_tracker_screen,
};
use game_engine_ui_model::scenario_progress::ScenarioObjectives;
use shared::protocol::*;
use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
use ui_toolkit::frame::WidgetData;
use ui_toolkit::layout_values::Val;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};

fn progress(completed: bool) -> ScenarioProgress {
    ScenarioProgress {
        map_id: 90,
        instance_id: 17,
        difficulty_id: 1,
        scenario: Some(ScenarioStage {
            scenario_id: 649,
            name: "Gnomeregan".into(),
            kind: 3,
            flags: 10,
            step_id: if completed { 0 } else { 1176 },
            stage: if completed { 2 } else { 1 },
            num_stages: 1,
            title: "Gnomeregan".into(),
            description: "Defeat Mekgineer Thermaplugg.".into(),
            completed,
            criteria: if completed {
                vec![]
            } else {
                vec![AchievementCriterionLine {
                    tree_id: 36987,
                    order_index: 0,
                    criteria_id: 18529,
                    description: "Mekgineer Thermaplugg defeated".into(),
                    flags: 0,
                    current: 0,
                    required: 1,
                    completed: false,
                    progress_supported: true,
                }]
            },
            bonus_objectives: vec![],
        }),
    }
}
fn text(registry: &FrameRegistry, name: &str) -> String {
    match registry
        .get(registry.get_by_name(name).expect(name))
        .unwrap()
        .widget_data
        .as_ref()
        .unwrap()
    {
        WidgetData::FontString(value) => value.text.clone(),
        other => panic!("{name}: {other:?}"),
    }
}
fn render(objectives: &ScenarioObjectives, skin: ActiveSkin) -> FrameRegistry {
    let mut ctx = SharedContext::new();
    ctx.insert(skin);
    ctx.insert(ObjectiveTrackerState {
        scenario: objectives.block.clone(),
        ..Default::default()
    });
    let mut registry = FrameRegistry::new(1920., 1080.);
    Screen::new(objective_tracker_screen).sync(&ctx, &mut registry);
    registry
}

#[test]
fn a_long_survival_criterion_wraps_without_covering_the_next_objective() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Forever);
    let mut packet = progress(false);
    packet.map_id = 0;
    packet.instance_id = 1_000_001;
    let stage = packet.scenario.as_mut().unwrap();
    stage.name = "After the Harvest".into();
    stage.title = "Static on the Line: Take Back Goldshire".into();
    stage.kind = 0;
    stage.flags = 0;
    stage.num_stages = 5;
    let first = &mut stage.criteria[0];
    first.description = "Plagued Flesh Samples for the Argent Medic".into();
    first.required = 8;
    stage.criteria.push(AchievementCriterionLine {
        order_index: 1,
        description: "Zombies killed in Goldshire".into(),
        current: 13,
        required: 30,
        ..stage.criteria[0].clone()
    });
    let mut objectives = ScenarioObjectives::default();
    objectives.begin_map(0);
    assert!(objectives.apply(packet));
    let registry = render(&objectives, ActiveSkin::Forever);
    let criterion = |name| registry.get(registry.get_by_name(name).unwrap()).unwrap();
    let wrapped = criterion("ScenarioCriteria0Text");
    let next = criterion("ScenarioCriteria1Text");
    let (Val::Px(wrapped_top), Val::Px(next_top)) = (wrapped.position.top, next.position.top)
    else {
        panic!("scenario objectives must have pixel positions");
    };
    let Some(WidgetData::FontString(caption)) = &wrapped.widget_data else {
        panic!("scenario objective has no caption");
    };
    assert_eq!(
        caption.text,
        "0/8 Plagued Flesh Samples for the Argent Medic"
    );
    assert!(caption.word_wrap);
    assert_eq!(caption.max_lines, Some(2));
    assert!(wrapped.height.value() >= 2.0 * next.height.value());
    assert!(wrapped_top + wrapped.height.value() < next_top);
}

#[test]
fn forever_story_tracker_keeps_the_count_and_check_in_step() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Forever);

    let mut packet = progress(false);
    packet.map_id = 0;
    packet.instance_id = 0x8000_0001;
    packet.difficulty_id = 0;
    let stage = packet.scenario.as_mut().unwrap();
    stage.scenario_id = 900_001;
    stage.name = "After the Harvest".into();
    stage.title = "Bad Grain: The Westfall Fires".into();
    stage.kind = 0;
    stage.flags = 0;
    stage.stage = 2;
    stage.num_stages = 5;
    stage.criteria = vec![AchievementCriterionLine {
        tree_id: 201,
        order_index: 0,
        criteria_id: 201,
        description: "Plagued Granaries burned".into(),
        flags: 0,
        current: 0,
        required: 6,
        completed: false,
        progress_supported: true,
    }];

    let mut objectives = ScenarioObjectives::default();
    objectives.begin_map(0);
    let mut ctx = SharedContext::new();
    ctx.insert(ActiveSkin::Forever);
    let mut registry = FrameRegistry::new(1920., 1080.);
    let mut screen = Screen::new(objective_tracker_screen);

    for (current, completed, shown) in [
        (0, false, "0/6 Plagued Granaries burned"),
        // A completed Destroy fixture site publishes this same UseObjects criterion.
        (1, false, "1/6 Plagued Granaries burned"),
        (5, false, "5/6 Plagued Granaries burned"),
        (6, true, "6/6 Plagued Granaries burned"),
    ] {
        let criterion = &mut packet.scenario.as_mut().unwrap().criteria[0];
        criterion.current = current;
        criterion.completed = completed;
        assert!(objectives.apply(packet.clone()));
        ctx.insert(ObjectiveTrackerState {
            scenario: objectives.block.clone(),
            ..Default::default()
        });
        screen.sync(&ctx, &mut registry);
        assert_eq!(text(&registry, "ScenarioCriteria0Text"), shown);
        assert_eq!(
            registry.get_by_name("ScenarioCriteria0Check").is_some(),
            completed
        );
        assert_eq!(
            registry.get_by_name("ScenarioCriteria0Nub").is_some(),
            !completed
        );
    }
}

#[test]
fn forever_reclamation_pressure_bar_fills_and_disappears_with_the_snapshot() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Forever);
    let mut packet = progress(false);
    packet.map_id = 0;
    packet.instance_id = 0x8000_0001;
    let stage = packet.scenario.as_mut().unwrap();
    stage.name = "After the Harvest".into();
    stage.kind = 0;
    stage.completed = true;
    stage.criteria.clear();
    stage.criteria.push(AchievementCriterionLine {
        tree_id: u32::MAX,
        order_index: 0,
        criteria_id: u32::MAX,
        description: "Horde Pressure".into(),
        flags: ACHIEVEMENT_CRITERION_FLAG_PROGRESS_BAR,
        current: 0,
        required: 100,
        completed: false,
        progress_supported: true,
    });
    let mut objectives = ScenarioObjectives::default();
    objectives.begin_map(0);
    let mut ctx = SharedContext::new();
    ctx.insert(ActiveSkin::Forever);
    let mut registry = FrameRegistry::new(1920., 1080.);
    let mut screen = Screen::new(objective_tracker_screen);
    for points in [0, 30, 29, 100] {
        packet.scenario.as_mut().unwrap().criteria[0].current = points;
        assert!(objectives.apply(packet.clone()));
        ctx.insert(ObjectiveTrackerState {
            scenario: objectives.block.clone(),
            ..Default::default()
        });
        screen.sync(&ctx, &mut registry);
        assert_eq!(text(&registry, "ScenarioCriteria0Text"), "Horde Pressure");
        assert_eq!(
            text(&registry, "ScenarioCriteria0ProgressLabel"),
            format!("{points}%")
        );
        let frame = |name| registry.get(registry.get_by_name(name).unwrap()).unwrap();
        let fill = frame("ScenarioCriteria0ProgressFill").width.value();
        let full = frame("ScenarioCriteria0ProgressBackground").width.value();
        assert!((fill - full * points as f32 / 100.0).abs() < 0.01);
        assert!(registry.get_by_name("ScenarioCriteria0Check").is_none());
    }
    packet.scenario.as_mut().unwrap().criteria.clear();
    assert!(objectives.apply(packet));
    ctx.insert(ObjectiveTrackerState {
        scenario: objectives.block.clone(),
        ..Default::default()
    });
    screen.sync(&ctx, &mut registry);
    assert!(
        registry
            .get_by_name("ScenarioCriteria0ProgressLabel")
            .is_none()
    );
    assert!(
        registry
            .get_by_name("ScenarioCriteria0ProgressFill")
            .is_none()
    );
}

#[test]
fn scenarios_bonus_forever_tracks_optional_step_independently_and_clears_on_exit() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Forever);
    let mut objectives = ScenarioObjectives::default();
    objectives.begin_map(90);
    let mut packet = progress(false);
    let stage = packet.scenario.as_mut().unwrap();
    stage.bonus_objectives = [
        (1177, 36989, 24958, "Grubbis defeated"),
        (1178, 36991, 24959, "Viscous Fallout defeated"),
    ]
    .into_iter()
    .map(
        |(step_id, tree_id, criteria_id, description)| ScenarioBonusObjective {
            step_id,
            completed: false,
            criteria: vec![AchievementCriterionLine {
                tree_id,
                criteria_id,
                description: description.into(),
                order_index: 0,
                flags: 0,
                current: 0,
                required: 1,
                completed: false,
                progress_supported: true,
            }],
        },
    )
    .collect();
    let mut ctx = SharedContext::new();
    ctx.insert(ActiveSkin::Forever);
    let mut registry = FrameRegistry::new(1920., 1080.);
    let mut screen = Screen::new(objective_tracker_screen);
    for finished in [false, true] {
        let bonus = &mut packet.scenario.as_mut().unwrap().bonus_objectives[1];
        bonus.completed = finished;
        bonus.criteria[0].completed = finished;
        bonus.criteria[0].current = u64::from(finished);
        assert!(objectives.apply(packet.clone()));
        ctx.insert(ObjectiveTrackerState {
            scenario: objectives.block.clone(),
            ..Default::default()
        });
        screen.sync(&ctx, &mut registry);
        assert_eq!(
            text(&registry, "BonusObjectiveTrackerHeaderText"),
            "Bonus Objectives"
        );
        assert_eq!(
            text(&registry, "ScenarioBonus1177Criterion0Text"),
            "0/1 Grubbis defeated"
        );
        assert_eq!(
            text(&registry, "ScenarioBonus1178Criterion0Text"),
            format!("{}/1 Viscous Fallout defeated", u8::from(finished))
        );
        assert_eq!(
            registry
                .get_by_name("ScenarioBonus1178Criterion0Check")
                .is_some(),
            finished
        );
        assert_eq!(
            registry
                .get_by_name("ScenarioBonus1178Criterion0Nub")
                .is_some(),
            !finished
        );
        assert!(
            registry
                .get_by_name("ScenarioBonus1177Criterion0Nub")
                .is_some()
        );
        assert_eq!(
            text(&registry, "ScenarioCriteria0Text"),
            "Mekgineer Thermaplugg defeated"
        );
        let top = |name| {
            registry
                .get(registry.get_by_name(name).unwrap())
                .unwrap()
                .position
                .top
                .clone()
        };
        let (Val::Px(main), Val::Px(header), Val::Px(first), Val::Px(second)) = (
            top("ScenarioCriteria0Text"),
            top("BonusObjectiveTrackerHeaderText"),
            top("ScenarioBonus1177Criterion0Text"),
            top("ScenarioBonus1178Criterion0Text"),
        ) else {
            panic!("expected absolute tracker rows")
        };
        assert!(main < header && header < first && first < second);
    }
    objectives.begin_map(0);
    assert!(!objectives.apply(packet));
    ctx.insert(ObjectiveTrackerState {
        scenario: objectives.block,
        ..Default::default()
    });
    screen.sync(&ctx, &mut registry);
    assert!(
        registry
            .get_by_name("BonusObjectiveTrackerHeaderText")
            .is_none()
    );
    assert!(
        registry
            .get_by_name("ScenarioBonus1178Criterion0Text")
            .is_none()
    );
}

#[test]
fn scenarios_bonus_forever_multi_criterion_block_uses_only_the_step_icon() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Forever);
    // Authored Blackrock Depths optional step1228, three independent criteria.
    let mut packet = progress(false);
    packet.map_id = 230;
    let stage = packet.scenario.as_mut().unwrap();
    stage.scenario_id = 671;
    stage.name = "Blackrock Depths".into();
    stage.title = stage.name.clone();
    stage.step_id = 1218;
    stage.description = "Defeat the bosses of Blackrock Depths".into();
    stage.criteria.clear(); // This registry fixture isolates the optional block.
    stage.bonus_objectives = vec![ScenarioBonusObjective {
        step_id: 1228,
        completed: false,
        criteria: [
            (37258, 25083, "Ribbly Screwspigot defeat"),
            (37259, 25084, "Hurley Blackbreath defeated"),
            (37260, 25085, "Plugger Spazzring defeated"),
        ]
        .into_iter()
        .enumerate()
        .map(
            |(index, (tree_id, criteria_id, description))| AchievementCriterionLine {
                tree_id,
                criteria_id,
                description: description.into(),
                order_index: index as i32,
                flags: 0,
                current: u64::from(index < 2),
                required: 1,
                completed: index < 2,
                progress_supported: true,
            },
        )
        .collect(),
    }];
    let mut objectives = ScenarioObjectives::default();
    assert!(objectives.apply(packet.clone()));
    let registry = render(&objectives, ActiveSkin::Forever);
    assert_eq!(
        text(&registry, "ScenarioBonus1228Criterion0Text"),
        "1/1 Ribbly Screwspigot defeat"
    );
    assert!(
        registry
            .get_by_name("ScenarioBonus1228Criterion0Nub")
            .is_some()
    );
    assert!(
        registry
            .get_by_name("ScenarioBonus1228Criterion0Check")
            .is_none()
    );
    assert!(
        registry
            .get_by_name("ScenarioBonus1228Criterion1Check")
            .is_none()
    );
    assert!(
        registry
            .get_by_name("ScenarioBonus1228Criterion2Nub")
            .is_none()
    );
    let bonus = &mut packet.scenario.as_mut().unwrap().bonus_objectives[0];
    bonus.completed = true;
    bonus.criteria[2].current = 1;
    bonus.criteria[2].completed = true;
    assert!(objectives.apply(packet));
    let registry = render(&objectives, ActiveSkin::Forever);
    assert!(
        registry
            .get_by_name("ScenarioBonus1228Criterion0Check")
            .is_some()
    );
    assert!(
        registry
            .get_by_name("ScenarioBonus1228Criterion1Check")
            .is_none()
    );
    assert!(
        registry
            .get_by_name("ScenarioBonus1228Criterion2Check")
            .is_none()
    );
}

#[test]
fn scenarios_gnomeregan_stage_and_completion_same_elements_both_skins() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut objectives = ScenarioObjectives::default();
        objectives.begin_map(90);
        assert!(objectives.apply(progress(false)));
        let registry = render(&objectives, skin);
        assert_eq!(
            text(&registry, "ScenarioObjectiveTrackerHeaderText"),
            "Dungeon"
        );
        assert_eq!(
            text(&registry, "ScenarioObjectiveTrackerStage"),
            "Gnomeregan"
        );
        assert_eq!(
            text(&registry, "ScenarioCriteria0Text"),
            "Mekgineer Thermaplugg defeated"
        );
        assert!(objectives.apply(progress(true)));
        let registry = render(&objectives, skin);
        assert_eq!(
            text(&registry, "ScenarioObjectiveTrackerCompleteLabel"),
            "Dungeon Complete!"
        );
        assert!(registry.get_by_name("ScenarioCriteria0Text").is_none());
        let mut stale = progress(false);
        stale.instance_id = 18;
        assert!(!objectives.apply(stale));
        objectives.begin_map(0);
        assert!(!objectives.apply(progress(false)));
        assert!(objectives.apply(ScenarioProgress {
            map_id: 0,
            instance_id: 0,
            difficulty_id: 0,
            scenario: None
        }));
        assert!(objectives.block.is_none());
    }
}
