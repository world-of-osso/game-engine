//! A survivor's background tree in the Retail talent frame (game-server
//! `docs/specs/survival-mode.md` "Background talent trees"): the Survivor and background
//! halves with their point headers, definition-named perks with their icons, a choice
//! node's flyout, perk tooltips, and no Specialization tab.

use game_engine_core::spell_catalog::{SpellCatalogPaths, load_spell_catalog};
use game_engine_ui_model::player_spells_data::PlayerSpellsTab;
use game_engine_ui_model::talents::{TalentView, load_survival_talent_view};
use game_engine_ui_player_spells::spellbook_frame_component::{
    SpellbookFrameState, apply_spellbook_postsetup, spellbook_frame_screen,
};
use shared::protocol::TraitConfigSnapshot;
use ui_toolkit::{
    atlas::{ActiveSkin, set_thread_skin},
    frame::WidgetData,
    registry::FrameRegistry,
    screen::{Screen, SharedContext},
    tooltip::{TooltipAnchor, tooltip_owner},
};

const MEDIC_TREE: u32 = 900_001;
const SURVIVOR_POINTS: u32 = 900_001;
const BACKGROUND_POINTS: u32 = 900_002;
const LEVEL: u8 = 20;

fn medic_view() -> TalentView {
    let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    game_engine_ui_model::paths::set_data_root(data.clone()).unwrap();
    let catalog =
        load_spell_catalog(&SpellCatalogPaths::for_data_dir(&data, &data.join("cache"))).unwrap();
    let mut view = load_survival_talent_view(&data, MEDIC_TREE, &catalog).unwrap();
    view.level = LEVEL;
    view.editor.receive_snapshot(TraitConfigSnapshot {
        spec_id: MEDIC_TREE,
        tree_id: MEDIC_TREE,
        entries: Vec::new(),
        unspent: vec![(SURVIVOR_POINTS, 10), (BACKGROUND_POINTS, 10)],
    });
    view
}

fn build(view: &TalentView) -> FrameRegistry {
    let state = SpellbookFrameState {
        viewport: [1920.0, 1080.0],
        tab: PlayerSpellsTab::Talents,
        talents: Some(view.clone()),
        spec_tab_hidden: true,
        ..Default::default()
    };
    let mut shared = SharedContext::new();
    shared.insert(state.clone());
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(spellbook_frame_screen).sync(&shared, &mut registry);
    apply_spellbook_postsetup(&state, &mut registry);
    registry
}

/// The button hovers as its own `spellbook` tooltip owner on its right
/// (`Blizzard_TalentDisplay.lua:128-130`).
fn assert_spellbook_tooltip(registry: &FrameRegistry, button: &str) {
    let id = registry
        .get_by_name(button)
        .unwrap_or_else(|| panic!("{button}"));
    let (owner, binding) = tooltip_owner(registry, id).expect(button);
    assert_eq!(owner.id, id, "{button}");
    assert_eq!(binding.provider.as_deref(), Some("spellbook"), "{button}");
    assert_eq!(binding.anchor, TooltipAnchor::Right, "{button}");
}

fn text(registry: &FrameRegistry, name: &str) -> String {
    let id = registry
        .get_by_name(name)
        .unwrap_or_else(|| panic!("{name}"));
    match &registry.get(id).unwrap().widget_data {
        Some(WidgetData::FontString(caption)) => caption.text.clone(),
        other => panic!("{name}: {other:?}"),
    }
}

#[test]
fn a_survivor_sees_its_background_tree_with_named_perks_and_no_specialization_tab() {
    set_thread_skin(ActiveSkin::Forever);
    let view = medic_view();
    let registry = build(&view);
    assert_eq!(text(&registry, "TalentClassName"), "Survivor");
    assert_eq!(text(&registry, "TalentSpecName"), "Medic");
    assert_eq!(text(&registry, "TalentClassPoints"), "10");
    assert_eq!(text(&registry, "TalentSpecPoints"), "10");
    for node in view.graph.class.nodes.iter().chain(&view.graph.spec.nodes) {
        assert!(
            registry
                .get_by_name(&format!("TalentNode{}", node.id))
                .is_some()
        );
        for entry in &node.entries {
            assert!(!view.names[&entry.id].is_empty());
            assert_ne!(view.icons[&entry.id], 0);
        }
    }
    let first = &view.graph.class.nodes[0];
    let button = format!(
        "TalentNode{}Entry{}Spell0Button",
        first.id, first.entries[0].id
    );
    assert_spellbook_tooltip(&registry, &button);
    assert!(view.missing_icons.is_empty(), "{:?}", view.missing_icons);
    assert!(
        registry.get_by_name("PlayerSpellsTab1").is_none(),
        "no spec tab"
    );
    assert!(registry.get_by_name("PlayerSpellsTab2").is_some());
    assert!(registry.get_by_name("PlayerSpellsTab3").is_some());
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn a_perk_tooltip_shows_its_definition_rank_and_value() {
    let view = medic_view();
    let node = &view.graph.class.nodes[0];
    let entry = &node.entries[0];
    let tooltip = view.definition_tooltip(entry.id).unwrap();
    let tooltip = view.entry_tooltip(node.id, entry.id, tooltip).unwrap();
    assert_eq!(tooltip.content.title, "Long Strides");
    let lines: Vec<String> = tooltip
        .content
        .lines
        .iter()
        .map(|line| line.left_text.clone())
        .collect();
    assert_eq!(lines[0], "Rank 0/2");
    assert!(
        lines
            .iter()
            .any(|line| line.contains("You move 2% faster per rank."))
    );
}

#[test]
fn a_choice_node_opens_its_flyout_and_buys_one_perk() {
    set_thread_skin(ActiveSkin::Forever);
    let mut view = medic_view();
    // Row 3's choice node behind two first-row nodes: fill Long Strides then Conditioning
    // path (A 2/2, E 2/2) so the choice node I is available.
    let at = |view: &TalentView, x: f32, y: f32| {
        view.graph
            .class
            .nodes
            .iter()
            .find(|node| node.position == [x, y])
            .map(|node| node.id)
            .unwrap()
    };
    let [a, e, i] = [
        at(&view, 2400.0, 900.0),
        at(&view, 3000.0, 1500.0),
        at(&view, 3600.0, 2100.0),
    ];
    let mut editor = view.editor.clone();
    for node in [a, a, e, e] {
        editor
            .action(&view, LEVEL, &format!("talent:node:{node}"))
            .unwrap();
    }
    editor
        .action(&view, LEVEL, &format!("talent:node:{i}"))
        .unwrap();
    assert_eq!(editor.choice_node, Some(i));
    view.editor = editor;
    let registry = build(&view);
    let choice = view
        .graph
        .class
        .nodes
        .iter()
        .find(|node| node.id == i)
        .unwrap();
    assert_eq!(choice.entries.len(), 2);
    assert!(registry.get_by_name("TalentChoiceFlyout").is_some());
    for entry in &choice.entries {
        let button = format!("TalentChoiceNode{}Entry{}Spell0Button", i, entry.id);
        assert_spellbook_tooltip(&registry, &button);
    }
    let mut editor = view.editor.clone();
    let pick = choice.entries[1].id;
    editor
        .action(&view, LEVEL, &format!("talent:choice:{i}:{pick}"))
        .unwrap();
    assert_eq!(editor.rank(i, pick), 1);
    assert_eq!(editor.rank(i, choice.entries[0].id), 0);
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn the_needs_breakdown_names_the_talents_contributor() {
    use game_engine_ui_model::survival_needs_hud::contributor_name;
    use shared::protocol::SurvivalContributor;
    assert_eq!(contributor_name(SurvivalContributor::Talents), "Talents");
}
