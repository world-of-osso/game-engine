//! A survivor's Skills tab (game-server docs/specs/survival-mode.md section 4; Classic
//! SkillFrame skinned by Forever's Camelot SkillsFrame), over the skills a Militia survivor
//! starts with (Firearms 2, Blunt 1, Athletics 1) after some First Aid practice.

use std::collections::BTreeSet;
use std::path::PathBuf;

use game_engine_ui_model::character_frame::{
    ABILITIES_HEADER, ACTION_TAB_SKILLS, CharacterFrameView, CharacterTab, LEGACIES_HEADER,
    PAPERDOLL_BUTTONS, PaperDollSlotView, SkillsEntry, ability_action, ability_detail,
    apply_character_frame_postsetup, character_frame_screen, parse_ability_action,
    parse_header_action, parse_skill_action, refusal_text, skill_action, skills_view,
};
use shared::protocol::{
    SurvivalAbilityId, SurvivalAbilityInfo, SurvivalAbilityRefusal, SurvivalLegacyChoice,
    SurvivalLegacyJournal, SurvivalSkillId, SurvivalSkillProgress, SurvivalSkills,
};
use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
use ui_toolkit::frame::WidgetData;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};

fn ability(
    ability: SurvivalAbilityId,
    stamina: f32,
    cast_ms: u32,
    cooldown_ms: u32,
) -> SurvivalAbilityInfo {
    SurvivalAbilityInfo {
        ability,
        stamina_cost: stamina,
        cast_ms,
        cooldown_ms,
        cooldown_left_ms: 0,
        active: false,
    }
}

fn militia() -> SurvivalSkills {
    let level = |skill| match skill {
        SurvivalSkillId::Firearms => 2,
        SurvivalSkillId::Blunt | SurvivalSkillId::Athletics => 1,
        _ => 0,
    };
    SurvivalSkills {
        skills: SurvivalSkillId::ALL
            .into_iter()
            .map(|skill| SurvivalSkillProgress {
                skill,
                level: level(skill),
                experience: if skill == SurvivalSkillId::FirstAid {
                    60
                } else {
                    0
                },
                next_level: [100, 283, 520][usize::from(level(skill))],
            })
            .collect(),
        abilities: vec![
            ability(SurvivalAbilityId::Shove, 12.0, 0, 4000),
            ability(SurvivalAbilityId::AimedShot, 15.0, 1500, 0),
            ability(SurvivalAbilityId::Bandage, 0.0, 2500, 0),
            SurvivalAbilityInfo {
                active: true,
                ..ability(SurvivalAbilityId::Sprint, 8.0, 0, 0)
            },
            ability(SurvivalAbilityId::Barricade, 0.0, 6000, 0),
            ability(SurvivalAbilityId::Dodge, 15.0, 0, 2000),
            ability(SurvivalAbilityId::SteadyAim, 15.0, 750, 0),
        ],
        known_recipes: Vec::new(),
    }
}

fn view(tab: CharacterTab, collapsed: &BTreeSet<u8>) -> CharacterFrameView {
    CharacterFrameView {
        visible: true,
        tab,
        skills: Some(skills_view(&militia(), collapsed, None, None)),
        title: "Wren".into(),
        slots: vec![PaperDollSlotView::default(); PAPERDOLL_BUTTONS.len()],
        race_id: 1,
        class_id: 1,
        ..CharacterFrameView::default()
    }
}

fn build(view: CharacterFrameView) -> FrameRegistry {
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    let mut shared = SharedContext::new();
    let tab = view.tab;
    shared.insert(view);
    Screen::new(character_frame_screen).sync(&shared, &mut registry);
    apply_character_frame_postsetup(&mut registry, tab);
    registry
}

fn text(registry: &FrameRegistry, name: &str) -> String {
    let frame = registry
        .get(
            registry
                .get_by_name(name)
                .unwrap_or_else(|| panic!("no {name}")),
        )
        .unwrap();
    match frame.widget_data.as_ref() {
        Some(WidgetData::FontString(text)) => text.text.clone(),
        other => panic!("{name} is {other:?}"),
    }
}

fn onclick(registry: &FrameRegistry, name: &str) -> String {
    registry
        .get(
            registry
                .get_by_name(name)
                .unwrap_or_else(|| panic!("no {name}")),
        )
        .unwrap()
        .onclick
        .clone()
        .unwrap_or_default()
}

fn set_data_root() {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
}

#[test]
fn skills_are_grouped_like_classic_skill_categories_and_abilities_follow() {
    let view = skills_view(&militia(), &BTreeSet::new(), None, None);
    let headers: Vec<_> = view
        .entries
        .iter()
        .filter_map(|entry| match entry {
            SkillsEntry::Header { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        headers,
        [
            "Survival Skills",
            "Weapon Skills",
            "Professions",
            "Secondary Skills",
            "Abilities"
        ]
    );
    let skills: Vec<_> = view
        .entries
        .iter()
        .filter_map(|entry| match entry {
            SkillsEntry::Skill(row) => Some(row.skill),
            _ => None,
        })
        .collect();
    assert_eq!(skills.len(), 15);
    assert_eq!(skills[0], SurvivalSkillId::Athletics);
    let abilities = view
        .entries
        .iter()
        .filter(|entry| matches!(entry, SkillsEntry::Ability(_)))
        .count();
    assert_eq!(abilities, 7);
    // SelectFirstSkillIfNoneSelected: the first skill row, Athletics 1.
    let selected = view.selected.unwrap();
    assert_eq!(
        (selected.skill, selected.level),
        (SurvivalSkillId::Athletics, 1)
    );

    // Collapsing Weapon Skills and Abilities drops their rows only.
    let collapsed = BTreeSet::from([1, ABILITIES_HEADER]);
    let view = skills_view(
        &militia(),
        &collapsed,
        Some(SurvivalSkillId::FirstAid),
        None,
    );
    assert_eq!(view.entries.len(), 5 + 15 - 5);
    assert!(
        view.entries
            .iter()
            .all(|entry| !matches!(entry, SkillsEntry::Ability(_)))
    );
    let selected = view.selected.unwrap();
    assert_eq!((selected.experience, selected.next_level), (60, 100));
}

#[test]
fn ability_lines_read_like_spell_tooltips() {
    let abilities = militia().abilities;
    let lines: Vec<_> = abilities.iter().map(ability_detail).collect();
    assert_eq!(
        lines,
        [
            "12 Stamina, Instant, 4 sec cooldown",
            "15 Stamina, 1.5 sec cast",
            "2.5 sec cast",
            "8 Stamina per sec, Instant",
            "6 sec cast",
            "15 Stamina, Instant, 2 sec cooldown",
            "15 Stamina, 0.75 sec cast",
        ]
    );
    assert_eq!(
        refusal_text(&SurvivalAbilityRefusal::Cooldown),
        "Ability is not ready yet."
    );
    assert_eq!(
        refusal_text(&SurvivalAbilityRefusal::Other(
            "Too exhausted to sprint".into()
        )),
        "Too exhausted to sprint"
    );
}

#[test]
fn actions_round_trip_and_reject_unknown_indices() {
    for skill in SurvivalSkillId::ALL {
        assert_eq!(parse_skill_action(&skill_action(skill)), Some(skill));
    }
    for id in SurvivalAbilityId::ALL {
        assert_eq!(parse_ability_action(&ability_action(id)), Some(id));
    }
    assert_eq!(parse_skill_action("survival_skill:15"), None);
    assert_eq!(parse_ability_action("survival_ability:12"), None);
    assert_eq!(parse_header_action("survival_skills_header:4"), Some(4));
    assert_eq!(
        parse_header_action("survival_skills_header:5"),
        Some(LEGACIES_HEADER)
    );
    assert_eq!(parse_header_action("survival_skills_header:6"), None);
}

#[test]
fn the_skills_list_shows_earned_legacy_tooltips_only_in_the_matching_campaign() {
    use game_engine_ui_model::game_tooltip::GameTooltip;
    use game_engine_ui_model::survival_story::SurvivalStoryState;
    use ui_toolkit::tooltip::tooltip_owner;

    set_data_root();
    set_thread_skin(ActiveSkin::Forever);
    let mut story = SurvivalStoryState::default();
    story.receive_legacy_journal(SurvivalLegacyJournal {
        character_id: 37,
        world_id: 2,
        rank_label: "Reset 9".into(),
        perks: vec![SurvivalLegacyChoice {
            key: "quick_study".into(),
            name: "Quick Study".into(),
            description: "Your skills gain 20% more experience.".into(),
            icon_file_data_id: 133741,
        }],
    });
    let mut closed: BTreeSet<_> = (0..LEGACIES_HEADER).collect();
    let make = |character, world, collapsed: &BTreeSet<u8>| {
        let journal = story.legacy_journal(character, world);
        let mut pane = view(CharacterTab::Skills, collapsed);
        pane.skills = Some(skills_view(&militia(), collapsed, None, journal));
        build(pane)
    };
    let registry = make(37, 2, &closed);
    assert_eq!(text(&registry, "SkillsHeader5Name"), "Reset 9");
    assert_eq!(
        text(&registry, "SkillsLegacy_quick_studyName"),
        "Quick Study"
    );
    let icon = registry
        .get_by_name("SkillsLegacy_quick_studyIcon")
        .unwrap();
    let (owner, binding) = tooltip_owner(&registry, icon).unwrap();
    assert!(
        owner.onclick.is_none(),
        "a legacy is not an ability to activate"
    );
    let tooltip = GameTooltip::from_binding(binding, true, [10.0, 10.0, 100.0, 20.0]).unwrap();
    assert_eq!(tooltip.content.title, "Quick Study");
    assert_eq!(
        tooltip.content.lines[0].left_text,
        "Your skills gain 20% more experience."
    );

    for other in [make(42, 2, &closed), make(37, 1, &closed)] {
        assert!(other.get_by_name("SkillsHeader5").is_none());
    }
    closed.insert(LEGACIES_HEADER);
    let collapsed = make(37, 2, &closed);
    assert_eq!(text(&collapsed, "SkillsHeader5Name"), "Reset 9");
    assert!(collapsed.get_by_name("SkillsLegacy_quick_study").is_none());
}

#[test]
fn a_survivor_has_character_and_skills_tabs_and_the_skills_list_in_both_presets() {
    set_data_root();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        // Forever ModeTab3 is Skills (Camelot CHARACTER_FRAME_TAB.Skills); Modern's second
        // tab is Skills. No Reputation or Currency. A selected Modern tab takes no click.
        let skills_tab = match skin {
            ActiveSkin::Forever => "CharacterFrameTab3",
            ActiveSkin::Modern => "CharacterFrameTab2",
        };
        let paperdoll = build(view(CharacterTab::PaperDoll, &BTreeSet::new()));
        assert_eq!(
            onclick(&paperdoll, skills_tab),
            ACTION_TAB_SKILLS,
            "{skin:?}"
        );
        let registry = build(view(CharacterTab::Skills, &BTreeSet::new()));
        let present = |name: &str| registry.get_by_name(name).is_some();
        assert!(present(skills_tab), "{skin:?}");
        assert!(present("CharacterFrameTab1"), "{skin:?}");
        if skin == ActiveSkin::Forever {
            assert!(!present("CharacterFrameTab2"), "no Reputation");
        }
        assert!(!present("CharacterFrameTab5"), "no Currency");
        assert_eq!(text(&registry, "CharacterFrameTitleText"), "Skills");
        assert_eq!(text(&registry, "SkillsHeader0Name"), "Survival Skills");
        assert_eq!(text(&registry, "SkillsSkill5Name"), "Athletics");
        assert_eq!(text(&registry, "SkillsSkill5SkillsBarBarText"), "1 / 10");
        assert_eq!(
            onclick(&registry, "SkillsSkill5"),
            skill_action(SurvivalSkillId::Athletics)
        );
        // Selected Athletics in the detail pane, with its experience.
        assert_eq!(text(&registry, "SkillDetailFrameTitle"), "Athletics");
        assert_eq!(text(&registry, "SkillDetailFrameRankBarBarText"), "1 / 10");
        assert_eq!(
            text(&registry, "SkillDetailFrameExperience"),
            "Experience: 0 / 283"
        );
        assert!(!present("ReputationScrollBox"), "{skin:?}");
    }
}

#[test]
fn scrolling_down_reaches_the_abilities_and_clicking_one_uses_it() {
    set_data_root();
    set_thread_skin(ActiveSkin::Forever);
    // Collapse the four skill groups so the abilities are on screen.
    let collapsed = BTreeSet::from([0, 1, 2, 3]);
    let registry = build(view(CharacterTab::Skills, &collapsed));
    assert_eq!(text(&registry, "SkillsHeader4Name"), "Abilities");
    assert_eq!(text(&registry, "SkillsAbility0Name"), "Shove");
    assert_eq!(
        text(&registry, "SkillsAbility0Detail"),
        "12 Stamina, Instant, 4 sec cooldown"
    );
    assert_eq!(
        onclick(&registry, "SkillsAbility0"),
        ability_action(SurvivalAbilityId::Shove)
    );
    // Sprint is on: highlighted like a selected row.
    assert!(
        registry
            .get_by_name("SkillsAbility3HighlightMiddle")
            .is_some()
    );
    assert!(
        registry
            .get_by_name("SkillsAbility0HighlightMiddle")
            .is_none()
    );
}

/// Collapsing renumbers the rows. Each row keeps its own frames (ScrollBox pools frames per
/// template), so a header never draws over its text with art left from a skill row, and
/// its plate fills the header behind the name (live capture 2026-11-15 showed both).
#[test]
fn collapsing_rebuilds_headers_on_their_own_frames_with_the_plate_behind_the_name() {
    use ui_toolkit::frame::Dimension;
    use ui_toolkit::strata::DrawLayer;
    set_data_root();
    set_thread_skin(ActiveSkin::Forever);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    let mut screen = Screen::new(character_frame_screen);
    let mut shared = SharedContext::new();
    shared.insert(view(CharacterTab::Skills, &BTreeSet::new()));
    screen.sync(&shared, &mut registry);
    shared.insert(view(CharacterTab::Skills, &BTreeSet::from([0, 1, 2, 3])));
    screen.sync(&shared, &mut registry);
    let frame = |name: &str| {
        registry
            .get(
                registry
                    .get_by_name(name)
                    .unwrap_or_else(|| panic!("no {name}")),
            )
            .unwrap()
    };
    let visible = |name: &str| {
        registry
            .get_by_name(name)
            .and_then(|id| registry.get(id))
            .is_some_and(|frame| !frame.hidden)
    };
    for (index, title) in [
        "Survival Skills",
        "Weapon Skills",
        "Professions",
        "Secondary Skills",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(text(&registry, &format!("SkillsHeader{index}Name")), title);
        let plate = frame(&format!("SkillsHeader{index}BackgroundMiddle"));
        assert_eq!(plate.draw_layer, DrawLayer::Background);
        let header_w = match frame(&format!("SkillsHeader{index}")).width {
            Dimension::Fixed(width) => width,
            other => panic!("header width {other:?}"),
        };
        assert_eq!(plate.width, Dimension::Fixed(header_w - 36.0));
    }
    // The collapsed skills' rows are gone; the abilities show.
    assert!(!visible("SkillsSkill5"), "Athletics row");
    assert!(visible("SkillsAbility0"), "Shove row");
}
