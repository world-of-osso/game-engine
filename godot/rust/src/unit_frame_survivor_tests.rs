use super::{BarTexts, apply_survivor_stamina, player_frame_state, target_frame_state};
use game_engine_network::replica::Replica;
use game_engine_ui_model::inworld_unit_frames_component::{
    InWorldUnitFramesState, SmallUnitFrameState, UnitFrameMenuState, UnitFrameState,
    inworld_unit_frames_screen,
};
use shared::components::{Health, Player, UnitLevel};
use shared::protocol::{SurvivalBackground, SurvivorBackground};
use ui_toolkit::atlas::ActiveSkin;
use ui_toolkit::frame::WidgetData;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};

const WAVEHOLT: u64 = 9;

fn texts() -> BarTexts {
    BarTexts {
        display: Default::default(),
        hovered: None,
    }
}

/// Waveholt, the Wave 1 live survivor: a Human stored as a Warrior, at survival level 12.
fn waveholt() -> Replica {
    let mut replica = Replica::for_tests();
    replica.insert(
        WAVEHOLT,
        Player {
            name: "Waveholt".into(),
            race: 1,
            class: 1,
            appearance: Default::default(),
        },
    );
    replica.insert(WAVEHOLT, UnitLevel(12));
    replica.insert(
        WAVEHOLT,
        Health {
            current: 100.0,
            max: 100.0,
        },
    );
    replica
}

/// Survivors level 1-60 from survival experience (game-server survival spec section 21,
/// lead 2026-11-16): the player, target and target-of-target frames show a survivor's
/// level like a standard player's, and leave out its class colour (it has no class).
#[test]
fn survivor_unit_frames_show_their_level_without_a_class() {
    let mut replica = waveholt();
    let unit = replica.unit(WAVEHOLT).unwrap();
    assert_eq!(player_frame_state(unit, false, &texts()).level_text, "12");
    assert_eq!(player_frame_state(unit, false, &texts()).class_id, Some(1));

    replica.insert(WAVEHOLT, SurvivorBackground(SurvivalBackground::Builder));
    let unit = replica.unit(WAVEHOLT).unwrap();
    let player = player_frame_state(unit, false, &texts());
    let target = target_frame_state(unit, Some(12), 1.0, &texts());
    assert_eq!(player.level_text, "12");
    assert_eq!(target.level_text, "12");
    assert!(SmallUnitFrameState::from(&target).level.is_some());
    // No Warrior class: the Forever health bar takes the reaction colour (FlareUI
    // `GetHealthColor`, UnitFrames.lua:254-267).
    assert_eq!((player.class_id, target.class_id), (None, None));
}

/// Rendered, the survivor's frames carry its level text under both skins, as a standard
/// player's do.
#[test]
fn survivor_frames_render_their_level_text() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let mut survivor = waveholt();
    survivor.insert(WAVEHOLT, SurvivorBackground(SurvivalBackground::Builder));
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        ui_toolkit::atlas::set_thread_skin(skin);
        let unit = survivor.unit(WAVEHOLT).unwrap();
        let frames = render(
            skin,
            player_frame_state(unit, false, &texts()),
            target_frame_state(unit, Some(12), 1.0, &texts()),
        );
        for prefix in ["Player", "Target"] {
            let level = format!("{prefix}LevelText");
            assert_eq!(text(&frames, &level).as_deref(), Some("12"), "{skin:?}");
        }
    }
    ui_toolkit::atlas::set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn forever_survivor_power_uses_stamina_and_renders_its_condition_readouts() {
    use shared::components::{PowerEntry, PowerType, UnitPowers};
    use shared::protocol::{SurvivalNoise, SurvivalNoiseSource, SurvivalStatus};

    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let mut replica = waveholt();
    replica.insert(
        WAVEHOLT,
        UnitPowers {
            entries: vec![PowerEntry {
                power: PowerType::Rage,
                current: 20,
                max: 100,
                partial: 0,
                regen_per_sec: 0.0,
            }],
            charged_points: vec![],
        },
    );
    let unit = replica.unit(WAVEHOLT).unwrap();
    let standard = player_frame_state(unit, false, &texts());
    assert_eq!(standard.power.as_ref().unwrap().power, PowerType::Rage);
    let mut survivor = standard.clone();
    apply_survivor_stamina(&mut survivor, None, None, &texts());
    assert!(
        survivor.power.is_none(),
        "no carrier-class power while status loads"
    );
    let status = SurvivalStatus {
        stamina: 51.0,
        max_stamina: 80.0,
        wetness: 22.0,
        fatigue: 31.0,
        ..Default::default()
    };
    let noise = SurvivalNoise {
        radius: 8.0,
        source: SurvivalNoiseSource::Shot,
    };
    apply_survivor_stamina(&mut survivor, Some(&status), Some(noise), &texts());
    assert_eq!(survivor.health_fraction, standard.health_fraction);
    ui_toolkit::atlas::set_thread_skin(ActiveSkin::Forever);
    let frames = render(ActiveSkin::Forever, survivor, standard.clone());
    for (name, value) in [
        ("PlayerStaminaLabel", "Stamina"),
        ("PlayerManaBarText", "51 / 80"),
        ("PlayerSurvivalFatigue", "Fatigue 31%"),
        ("PlayerSurvivalWetness", "Wetness 22%"),
        ("PlayerSurvivalNoise", "Noise 8 yd"),
    ] {
        assert_eq!(text(&frames, name).as_deref(), Some(value));
    }
    let standard_frames = render(ActiveSkin::Forever, standard.clone(), standard);
    assert!(standard_frames.get_by_name("PlayerStaminaLabel").is_none());
    assert!(
        standard_frames
            .get_by_name("PlayerSurvivalWetness")
            .is_none()
    );
}

fn render(skin: ActiveSkin, player: UnitFrameState, target: UnitFrameState) -> FrameRegistry {
    let mut shared = SharedContext::new();
    shared.insert(skin);
    shared.insert(InWorldUnitFramesState {
        show_player_frame: true,
        show_target_frame: true,
        player,
        target: Some(target),
        target_cast: None,
        target_of_target: None,
        focus: None,
        pet: None,
        bosses: vec![],
        menu: UnitFrameMenuState::default(),
        personal_resource: None,
    });
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(inworld_unit_frames_screen).sync(&shared, &mut registry);
    registry
}

fn text(registry: &FrameRegistry, name: &str) -> Option<String> {
    let frame = registry.get(registry.get_by_name(name)?)?;
    match frame.widget_data.as_ref() {
        Some(WidgetData::FontString(text)) => Some(text.text.clone()),
        _ => None,
    }
}
