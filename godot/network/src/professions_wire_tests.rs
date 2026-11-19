//! Profession book refresh and crafting through the real native UDP boundary.
use super::*;
use shared::profession::ProfessionSkillLine;
use shared::protocol::{CraftRecipe, ProfessionChannel, ProfessionSnapshot, RecipeLearned};

#[test]
fn recipe_learned_bridge_delivers_recipe_feedback_and_profession_snapshot() {
    #[derive(Resource, Default)]
    struct Requests(Vec<CraftRecipe>);
    fn capture(
        mut receivers: Query<&mut MessageReceiver<CraftRecipe>>,
        mut requests: ResMut<Requests>,
    ) {
        for mut receiver in &mut receivers {
            requests.0.extend(receiver.receive());
        }
    }
    fn install(app: &mut App) {
        app.init_resource::<Requests>();
        app.add_systems(Update, capture);
    }
    let (mut server, address) = crate::wire_tests::start_fixture_server_with(install);
    let mut bridge = NetworkBridge::connect(address, 8314).expect("profession bridge");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "profession connection timed out");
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
    let snapshot = ProfessionSnapshot {
        lines: vec![ProfessionSkillLine {
            skill_line: 2540,
            step: 1,
            rank: 1,
            max_rank: 300,
        }],
        spells: vec![3908, 264616, 3275],
        favorites: vec![3275],
        recipe_sources: vec![shared::protocol::ProfessionTrainerSource {
            trainer_id: 56,
            spell_id: 2153,
            cost: 50,
            req_skill_line: 2532,
            req_skill_rank: 15,
            req_abilities: vec![],
            req_level: 0,
        }],
    };
    let learned = RecipeLearned::Profession {
        spell_id: 3275,
        name: "Linen Bandage".into(),
        skill_icon_fdid: 4_620_681,
        rank: None,
    };
    {
        let world = server.world_mut();
        world
            .query::<&mut MessageSender<ProfessionSnapshot>>()
            .single_mut(world)
            .unwrap()
            .send::<ProfessionChannel>(snapshot.clone());
        world
            .query::<&mut MessageSender<RecipeLearned>>()
            .single_mut(world)
            .unwrap()
            .send::<ProfessionChannel>(learned.clone());
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut received = Vec::new();
    while received.len() < 2 && Instant::now() < deadline {
        server.update();
        for event in bridge.drain_events().unwrap() {
            if let Event::Message(message) = event
                && (message.is::<ProfessionSnapshot>() || message.is::<RecipeLearned>())
            {
                received.push(message);
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    bridge
        .send::<_, ProfessionChannel>(CraftRecipe {
            spell_id: 3275,
            casts: 2,
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while server.world().resource::<Requests>().0.is_empty() && Instant::now() < deadline {
        server.update();
        thread::sleep(Duration::from_millis(5));
    }
    bridge.stop().unwrap();
    assert_eq!(received.len(), 2);
    // The bridge drains each registered receiver separately; consumers do not
    // depend on the relative event order of different message types.
    let snapshot_index = received
        .iter()
        .position(ProtocolMessage::is::<ProfessionSnapshot>)
        .expect("profession snapshot reached the bridge");
    let delivered_snapshot = received.swap_remove(snapshot_index);
    let delivered_notice = received.pop().unwrap();
    assert_eq!(delivered_snapshot.downcast().ok(), Some(snapshot));
    assert_eq!(delivered_notice.downcast().ok(), Some(learned));
    let requests = &server.world().resource::<Requests>().0;
    assert_eq!(
        requests,
        &[CraftRecipe {
            spell_id: 3275,
            casts: 2
        }]
    );
}
