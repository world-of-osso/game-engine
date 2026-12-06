//! Owned ephemeral UDP peer: client requests and ordered achievement reply traffic.
use super::*;
use shared::protocol::*;

#[derive(Resource, Default)]
struct Requests(Vec<QueryAchievementCatalog>);

#[derive(Resource, Default)]
struct LeaveInstanceRequests(Vec<LeaveInstance>);
fn install(app: &mut App) {
    app.init_resource::<Requests>();
    app.add_systems(
        Update,
        |mut receivers: Query<&mut MessageReceiver<QueryAchievementCatalog>>,
         mut requests: ResMut<Requests>| {
            for mut receiver in &mut receivers {
                requests.0.extend(receiver.receive());
            }
        },
    );
}
#[test]
fn scenarios_wire_receives_copy_entry_and_completion_on_instance_channel() {
    let (mut server, address) = crate::wire_tests::start_fixture_server_with(|_| {});
    let mut bridge = NetworkBridge::connect(address, 6491176).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "scenario connection timeout");
        server.update();
        if bridge
            .drain_events()
            .unwrap()
            .iter()
            .any(|event| matches!(event, Event::Connected))
        {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let entry = ScenarioProgress {
        map_id: 90,
        instance_id: 17,
        difficulty_id: 1,
        scenario: Some(ScenarioStage {
            scenario_id: 649,
            name: "Gnomeregan".into(),
            kind: 3,
            flags: 10,
            step_id: 1176,
            stage: 1,
            num_stages: 1,
            title: "Gnomeregan".into(),
            description: "Defeat Mekgineer Thermaplugg.".into(),
            completed: false,
            criteria: vec![AchievementCriterionLine {
                tree_id: 36987,
                order_index: 0,
                criteria_id: 18529,
                description: "Mekgineer Thermaplugg defeated".into(),
                flags: 0,
                current: 0,
                required: 1,
                completed: false,
                progress_supported: true,
            }],
            bonus_objectives: vec![ScenarioBonusObjective {
                step_id: 1178,
                completed: false,
                criteria: vec![AchievementCriterionLine {
                    tree_id: 36991,
                    order_index: 0,
                    criteria_id: 24959,
                    description: "Viscous Fallout defeated".into(),
                    flags: 0,
                    current: 0,
                    required: 1,
                    completed: false,
                    progress_supported: true,
                }],
            }],
        }),
    };
    let mut complete = entry.clone();
    let stage = complete.scenario.as_mut().unwrap();
    stage.stage = 2;
    stage.step_id = 0;
    stage.completed = true;
    stage.criteria.clear();
    stage.bonus_objectives[0].completed = true;
    stage.bonus_objectives[0].criteria[0].current = 1;
    stage.bonus_objectives[0].criteria[0].completed = true;
    {
        let world = server.world_mut();
        let mut sender = world
            .query::<&mut MessageSender<ScenarioProgress>>()
            .single_mut(world)
            .unwrap();
        sender.send::<InstanceChannel>(entry.clone());
        sender.send::<InstanceChannel>(complete.clone());
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut snapshots = Vec::new();
    while snapshots.len() < 2 && Instant::now() < deadline {
        server.update();
        for event in bridge.drain_events().unwrap() {
            if let Event::Message(message) = event
                && message.is::<ScenarioProgress>()
            {
                snapshots.push(message.downcast::<ScenarioProgress>().ok().unwrap());
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(snapshots, vec![entry, complete]);
}

#[test]
fn ready_check_difficulty_wire_preserves_instance_then_continent_updates() {
    let (mut server, address) = crate::wire_tests::start_fixture_server_with(|_| {});
    let mut bridge = NetworkBridge::connect(address, 6313506).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "difficulty connection timeout");
        server.update();
        if bridge
            .drain_events()
            .unwrap()
            .iter()
            .any(|event| matches!(event, Event::Connected))
        {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let updates = vec![
        WorldServerInfo {
            map_id: 631,
            difficulty_id: 3,
            leave_kind: None,
        },
        WorldServerInfo {
            map_id: 0,
            difficulty_id: 0,
            leave_kind: None,
        },
        WorldServerInfo {
            map_id: 631,
            difficulty_id: 5,
            leave_kind: None,
        },
    ];
    {
        let world = server.world_mut();
        let mut sender = world
            .query::<&mut MessageSender<WorldServerInfo>>()
            .single_mut(world)
            .unwrap();
        for update in &updates {
            sender.send::<InstanceChannel>(*update);
        }
    }
    let mut received = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(3);
    while received.len() < updates.len() && Instant::now() < deadline {
        server.update();
        for event in bridge.drain_events().unwrap() {
            if let Event::Message(message) = event
                && message.is::<WorldServerInfo>()
            {
                received.push(message.downcast::<WorldServerInfo>().ok().unwrap());
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(received, updates);
}

#[test]
fn client_leave_instance_request_arrives_on_instance_channel() {
    let (mut server, address) = crate::wire_tests::start_fixture_server_with(|app| {
        app.init_resource::<LeaveInstanceRequests>().add_systems(
            Update,
            |mut receivers: Query<&mut MessageReceiver<LeaveInstance>>,
             mut requests: ResMut<LeaveInstanceRequests>| {
                for mut receiver in &mut receivers {
                    requests.0.extend(receiver.receive());
                }
            },
        );
    });
    let mut bridge = NetworkBridge::connect(address, 6313507).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "leave connection timeout");
        server.update();
        if bridge
            .drain_events()
            .unwrap()
            .iter()
            .any(|event| matches!(event, Event::Connected))
        {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }

    bridge
        .send::<_, InstanceChannel>(LeaveInstance)
        .expect("send instance-leave request");
    let deadline = Instant::now() + Duration::from_secs(3);
    while server
        .world()
        .resource::<LeaveInstanceRequests>()
        .0
        .is_empty()
        && Instant::now() < deadline
    {
        server.update();
        thread::sleep(Duration::from_millis(5));
    }
    let requests = server.world().resource::<LeaveInstanceRequests>().0.clone();
    bridge.stop().expect("stop leave client");
    assert_eq!(requests.as_slice(), &[LeaveInstance]);
}

fn flush_server(server: &mut App) {
    for _ in 0..8 {
        server.update();
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn dungeonclient_wire_requests_catalog_and_preserves_live_update_between_pages() {
    let (mut server, address) = crate::wire_tests::start_fixture_server_with(install);
    let mut bridge = NetworkBridge::connect(address, 6338261).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(
            Instant::now() < deadline,
            "dungeonclient connection timeout"
        );
        server.update();
        if bridge
            .drain_events()
            .unwrap()
            .iter()
            .any(|event| matches!(event, Event::Connected))
        {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let requests = vec![
        QueryAchievementCatalog::Categories { after_id: 0 },
        QueryAchievementCatalog::Categories { after_id: 14808 },
        QueryAchievementCatalog::Category {
            category_id: 14808,
            after_id: 0,
        },
        QueryAchievementCatalog::Category {
            category_id: 14808,
            after_id: 633,
        },
        QueryAchievementCatalog::Criteria {
            achievement_id: 633,
            after_id: 16,
        },
    ];
    for request in &requests {
        bridge
            .send::<_, AchievementChannel>(request.clone())
            .unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while server.world().resource::<Requests>().0.len() < requests.len()
        && Instant::now() < deadline
    {
        server.update();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(server.world().resource::<Requests>().0, requests);
    let first = AchievementCatalogPage::Categories {
        categories: vec![AchievementCategoryEntry {
            category_id: 14808,
            parent_id: -1,
            order_index: 0,
            name: "Classic".into(),
        }],
        next_id: None,
    };
    let update = AchievementStateUpdate {
        snapshot: None,
        completed: Some(shared::protocol::AchievementToastSnapshot {
            achievement_id: 633,
            name: "Stormwind Stockade".into(),
            points: 10,
            icon_fdid: 134163,
        }),
        message: None,
        error: None,
    };
    let second = AchievementCatalogPage::Category {
        category_id: 14808,
        achievements: vec![],
        next_id: None,
    };
    // MessageSender queues per type. Flush each server update to establish actual
    // channel order, while the client worker is paused so all types arrive together.
    let (paused, ready) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    bridge
        .enqueue(move |_| {
            paused.send(()).unwrap();
            wait.recv_timeout(Duration::from_secs(10)).unwrap();
        })
        .unwrap();
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    {
        let world = server.world_mut();
        world
            .query::<&mut MessageSender<AchievementCatalogPage>>()
            .single_mut(world)
            .unwrap()
            .send::<AchievementChannel>(first.clone());
    }
    flush_server(&mut server);
    {
        let world = server.world_mut();
        world
            .query::<&mut MessageSender<AchievementStateUpdate>>()
            .single_mut(world)
            .unwrap()
            .send::<AchievementChannel>(update.clone());
    }
    flush_server(&mut server);
    {
        let world = server.world_mut();
        world
            .query::<&mut MessageSender<AchievementCatalogPage>>()
            .single_mut(world)
            .unwrap()
            .send::<AchievementChannel>(second.clone());
        world
            .query::<&mut MessageSender<DungeonProgress>>()
            .single_mut(world)
            .unwrap()
            .send::<InstanceChannel>(DungeonProgress {
                map_id: 34,
                instance_id: 17,
                difficulty_id: 1,
                encounters: vec![DungeonEncounterProgress {
                    encounter_id: 1,
                    name: "Hogger".into(),
                    defeated: true,
                    optional: None,
                    flags: 0,
                }],
            });
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    flush_server(&mut server);
    resume.send(()).unwrap();
    let mut order = Vec::new();
    let mut pages = Vec::new();
    let mut updates = Vec::new();
    let mut dungeon = None;
    while (order.len() < 3 || dungeon.is_none()) && Instant::now() < deadline {
        server.update();
        for event in bridge.drain_events().unwrap() {
            let Event::Message(message) = event else {
                continue;
            };
            if message.is::<AchievementCatalogPage>() {
                pages.push(message.downcast::<AchievementCatalogPage>().ok().unwrap());
                order.push("page");
            } else if message.is::<AchievementStateUpdate>() {
                updates.push(message.downcast::<AchievementStateUpdate>().ok().unwrap());
                order.push("live");
            } else if message.is::<DungeonProgress>() {
                dungeon = Some(message.downcast::<DungeonProgress>().ok().unwrap());
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    bridge.stop().unwrap();
    assert_eq!(order, ["page", "live", "page"]);
    assert_eq!(pages, [first, second]);
    assert_eq!(updates, [update]);
    assert_eq!(dungeon.unwrap().encounters[0].name, "Hogger");
}
