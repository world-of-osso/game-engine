//! TargetFrame classification art (`TargetFrameMixin:CheckClassification`,
//! Blizzard_UnitFrame/Mainline/TargetFrame.lua:436-462) around the portrait.

use game_engine_ui_model::inworld_unit_frames_component::inworld_unit_frames_art::{
    BOSS_GOLD, BOSS_RARE_SILVER, BOSS_RARE_STAR,
};
use game_engine_ui_model::inworld_unit_frames_component::{
    InWorldUnitFramesState, UnitFrameMenuState, UnitFrameState, inworld_unit_frames_screen,
};
use shared::components::CreatureClassification;
use ui_toolkit::frame::{Dimension, Frame, WidgetData};
use ui_toolkit::layout_values::Val;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::widgets::texture::TextureSource;

fn target_frames(name: &str, classification: CreatureClassification) -> FrameRegistry {
    target_frames_in_skin(name, classification, ui_toolkit::atlas::ActiveSkin::Modern)
}

fn target_frames_in_skin(
    name: &str,
    classification: CreatureClassification,
    skin: ui_toolkit::atlas::ActiveSkin,
) -> FrameRegistry {
    target_frames_in_skin_with_dead(name, classification, false, skin)
}

fn target_frames_in_skin_with_dead(
    name: &str,
    classification: CreatureClassification,
    dead: bool,
    skin: ui_toolkit::atlas::ActiveSkin,
) -> FrameRegistry {
    load_atlas_tables();
    let mut shared = SharedContext::new();
    shared.insert(skin);
    shared.insert(InWorldUnitFramesState {
        show_player_frame: true,
        show_target_frame: true,
        target_cast: None,
        player: UnitFrameState::named("Fbunitrank"),
        target: Some(UnitFrameState {
            level_text: "10".into(),
            forever_level_color: "1.0,0.5,0.25,1.0".into(),
            classification,
            dead,
            health_fraction: if dead { 0.0 } else { 1.0 },
            ..UnitFrameState::named(name)
        }),
        target_of_target: None,
        focus: None,
        pet: None,
        bosses: Vec::new(),
        menu: UnitFrameMenuState::default(),
        personal_resource: None,
    });
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(inworld_unit_frames_screen).sync(&shared, &mut registry);
    registry
}

fn frame<'a>(registry: &'a FrameRegistry, name: &str) -> &'a Frame {
    registry
        .get(registry.get_by_name(name).expect(name))
        .unwrap()
}

fn texture(registry: &FrameRegistry, name: &str) -> (TextureSource, [f32; 4]) {
    match frame(registry, name).widget_data.as_ref() {
        Some(WidgetData::Texture(texture)) => (texture.source.clone(), texture.tex_coords),
        other => panic!("{name} is not a Texture: {other:?}"),
    }
}

fn rect(registry: &FrameRegistry, name: &str) -> (Val, Val, Dimension, Dimension) {
    let frame = frame(registry, name);
    (
        frame.position.left,
        frame.position.top,
        frame.width,
        frame.height,
    )
}

fn atlas(name: &str) -> (TextureSource, [f32; 4]) {
    (TextureSource::Atlas(name.into()), [0.0, 1.0, 0.0, 1.0])
}

/// Timber (world.db creature_template 1132, rank 4): the rare star centred on the
/// portrait's BOTTOM, (177, 77) of the 232×100 frame, and no dragon.
#[test]
fn timber_shows_the_rare_star_without_a_dragon() {
    for dead in [false, true] {
        let registry = target_frames_in_skin_with_dead(
            "Timber",
            CreatureClassification::Rare,
            dead,
            ui_toolkit::atlas::ActiveSkin::Modern,
        );
        assert!(frame(&registry, "TargetBossPortraitFrameTexture").hidden);
        assert!(!frame(&registry, "TargetBossIcon").hidden);
        assert_eq!(texture(&registry, "TargetBossIcon"), atlas(BOSS_RARE_STAR));
        assert_eq!(
            rect(&registry, "TargetBossIcon"),
            (
                Val::Px(167.0),
                Val::Px(67.0),
                Dimension::Fixed(20.0),
                Dimension::Fixed(20.0)
            )
        );
    }
}

/// Hogger (448, rank 1): the gold dragon TOPRIGHT (-11, -8) of the 232×100 frame, so
/// 141..221 × 8..87; no star.
#[test]
fn hogger_shows_the_gold_dragon_at_its_retail_anchor_alive_or_dead() {
    for dead in [false, true] {
        let registry = target_frames_in_skin_with_dead(
            "Hogger",
            CreatureClassification::Elite,
            dead,
            ui_toolkit::atlas::ActiveSkin::Modern,
        );
        assert!(!frame(&registry, "TargetBossPortraitFrameTexture").hidden);
        assert!(frame(&registry, "TargetBossIcon").hidden);
        assert_eq!(
            texture(&registry, "TargetBossPortraitFrameTexture"),
            atlas(BOSS_GOLD)
        );
        assert_eq!(
            rect(&registry, "TargetBossPortraitFrameTexture"),
            (
                Val::Px(141.0),
                Val::Px(8.0),
                Dimension::Fixed(80.0),
                Dimension::Fixed(79.0)
            )
        );
    }
}

#[test]
fn rare_elites_get_the_silver_dragon_and_star_normal_units_neither() {
    // Bruegal Ironknuckle (1720, rank 2).
    for dead in [false, true] {
        let registry = target_frames_in_skin_with_dead(
            "Bruegal Ironknuckle",
            CreatureClassification::RareElite,
            dead,
            ui_toolkit::atlas::ActiveSkin::Modern,
        );
        assert!(!frame(&registry, "TargetBossIcon").hidden);
        assert_eq!(
            texture(&registry, "TargetBossPortraitFrameTexture"),
            atlas(BOSS_RARE_SILVER)
        );
        assert_eq!(
            rect(&registry, "TargetBossPortraitFrameTexture"),
            (
                Val::Px(141.0),
                Val::Px(8.0),
                Dimension::Fixed(80.0),
                Dimension::Fixed(79.0)
            )
        );
    }
    let normal = target_frames("Timber Wolf", CreatureClassification::Normal);
    assert!(frame(&normal, "TargetBossPortraitFrameTexture").hidden);
    assert!(frame(&normal, "TargetBossIcon").hidden);
}

/// FlareUI UnitFrames.lua:354-373 keeps suffixes and draws no target classification art.
#[test]
fn forever_classification_uses_suffixes_without_dragon_or_star_alive_or_dead() {
    use ui_toolkit::atlas::ActiveSkin;
    for (classification, expected) in [
        (CreatureClassification::Normal, "10"),
        (CreatureClassification::Elite, "10+"),
        (CreatureClassification::Rare, "10R"),
        (CreatureClassification::RareElite, "10R+"),
    ] {
        for dead in [false, true] {
            let registry = target_frames_in_skin_with_dead(
                "Ruul Onestone",
                classification,
                dead,
                ActiveSkin::Forever,
            );
            assert!(
                registry
                    .get_by_name("TargetBossPortraitFrameTexture")
                    .is_none(),
                "dragon for {classification:?}, dead={dead}"
            );
            assert!(
                registry.get_by_name("TargetBossIcon").is_none(),
                "star for {classification:?}, dead={dead}"
            );
            let level = frame(&registry, "TargetLevelText");
            let Some(WidgetData::FontString(label)) = level.widget_data.as_ref() else {
                panic!("level is not a font string");
            };
            assert_eq!(label.text, expected);
            assert_eq!(label.color, [1.0, 0.5, 0.25, 1.0]);
            let health_text = frame(&registry, "TargetHealthBarText");
            let Some(WidgetData::FontString(label)) = health_text.widget_data.as_ref() else {
                panic!("health is not a font string");
            };
            assert_eq!(label.text, if dead { "Dead" } else { "100%" });
            let (Val::Px(name_x), _, Dimension::Fixed(name_w), _) = rect(&registry, "TargetName")
            else {
                panic!("name has no fixed rectangle");
            };
            let (Val::Px(level_x), _, _, _) = rect(&registry, "TargetLevelText") else {
                panic!("level has no fixed rectangle");
            };
            assert!(name_x + name_w <= level_x);
        }
    }
}

/// Unit frames size their art from the atlas tables (`atlas_size`).
fn load_atlas_tables() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
}
