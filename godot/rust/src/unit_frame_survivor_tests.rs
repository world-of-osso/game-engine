use super::{BarTexts, player_frame_state, target_frame_state};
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

/// Waveholt, the Wave 1 live survivor: a Human stored as a level 1 Warrior.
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
    replica.insert(WAVEHOLT, UnitLevel(1));
    replica.insert(
        WAVEHOLT,
        Health {
            current: 100.0,
            max: 100.0,
        },
    );
    replica
}

/// A survivor has no level or class (game-server survival spec, user decisions), so the
/// player, target and target-of-target frames leave its level and class colour out; a
/// standard level 1 Warrior keeps both.
#[test]
fn survivor_unit_frames_show_no_level() {
    let mut replica = waveholt();
    let unit = replica.unit(WAVEHOLT).unwrap();
    assert_eq!(player_frame_state(unit, false, &texts()).level_text, "1");
    assert_eq!(player_frame_state(unit, false, &texts()).class_id, Some(1));
    assert_eq!(
        target_frame_state(unit, Some(1), 1.0, &texts()).level_text,
        "1"
    );

    replica.insert(WAVEHOLT, SurvivorBackground(SurvivalBackground::Builder));
    let unit = replica.unit(WAVEHOLT).unwrap();
    let player = player_frame_state(unit, false, &texts());
    let target = target_frame_state(unit, Some(1), 1.0, &texts());
    assert_eq!(player.level_text, "");
    assert_eq!(target.level_text, "");
    assert_eq!(SmallUnitFrameState::from(&target).level, None);
    // No Warrior class: the Forever health bar takes the reaction colour (FlareUI
    // `GetHealthColor`, UnitFrames.lua:254-267).
    assert_eq!((player.class_id, target.class_id), (None, None));
}

/// Rendered, the survivor's frames carry no level text under either skin. Forever's name
/// keeps FlareUI's 3 after the empty, zero-wide `Level` (UnitFrames.lua:1816-1818,
/// 2102-2103): 3 in from where the level starts, mirrored on the target.
#[test]
fn survivor_frames_render_without_level_text() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let standard = waveholt();
    let mut survivor = waveholt();
    survivor.insert(WAVEHOLT, SurvivorBackground(SurvivalBackground::Builder));
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        ui_toolkit::atlas::set_thread_skin(skin);
        let frames = |replica: &Replica| {
            let unit = replica.unit(WAVEHOLT).unwrap();
            render(
                skin,
                player_frame_state(unit, false, &texts()),
                target_frame_state(unit, Some(1), 1.0, &texts()),
            )
        };
        let (standard, survivor) = (frames(&standard), frames(&survivor));
        for prefix in ["Player", "Target"] {
            let level = format!("{prefix}LevelText");
            assert_eq!(text(&standard, &level).as_deref(), Some("1"), "{skin:?}");
            assert!(
                text(&survivor, &level).is_none_or(|text| text.is_empty()),
                "{skin:?} {level}"
            );
        }
        if skin == ActiveSkin::Forever {
            let (level, name) = (
                span(&standard, "PlayerLevelText"),
                span(&survivor, "PlayerName"),
            );
            assert_eq!(name.0, level.0 + 3.0, "player name 3 after the empty level");
            let (level, name) = (
                span(&standard, "TargetLevelText"),
                span(&survivor, "TargetName"),
            );
            assert_eq!(
                name.1,
                level.1 - 3.0,
                "target name 3 before the empty level"
            );
        }
    }
    ui_toolkit::atlas::set_thread_skin(ActiveSkin::Modern);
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

/// Left and right edge of an absolutely placed, fixed-width frame.
fn span(registry: &FrameRegistry, name: &str) -> (f32, f32) {
    let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
    let ui_toolkit::layout_values::Val::Px(x) = frame.position.left else {
        panic!("{name} is not placed in px");
    };
    let ui_toolkit::frame::Dimension::Fixed(width) = frame.width else {
        panic!("{name} has no fixed width");
    };
    (x, x + width)
}
