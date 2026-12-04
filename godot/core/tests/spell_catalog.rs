//! Shared spell catalog and spellbook tabs against the active 12.1.5.70448 CSVs.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use game_engine_core::spell_catalog::{
    CatalogSpell, SpellCatalogData, SpellCatalogPaths, SpellTextContext, load_spell_catalog,
};
use game_engine_core::spellbook_data::{SpellbookPlayer, build_spellbook_tabs};

const SLAM: u32 = 1464;
const ATTACK: u32 = 88163;
const BATTLE_SHOUT: u32 = 6673;
const CHARGE: u32 = 100;
const PARRY: u32 = 3127;
const WARRIOR_INITIAL: u32 = 1446;
const ARMS: u32 = 71;

#[test]
fn assisted_caster_whirlwind_does_not_range_check_the_selected_enemy() {
    let whirlwind = catalog().get(190411).expect("native Fury Whirlwind");
    assert!(game_engine_core::assisted_combat::is_assisted_spell_in_range(whirlwind, 3.0));
    assert!(game_engine_core::assisted_combat::is_assisted_spell_in_range(whirlwind, 100.0));
    let shout = catalog().get(BATTLE_SHOUT).unwrap();
    assert!(game_engine_core::assisted_combat::is_assisted_spell_in_range(shout, 3.0));
}

#[test]
fn assisted_targeted_spell_range_bounds_remain_unchanged() {
    use game_engine_core::assisted_combat::is_assisted_spell_in_range;

    let slam = catalog().get(SLAM).unwrap();
    assert!(is_assisted_spell_in_range(slam, 3.0));
    assert!(!is_assisted_spell_in_range(slam, 6.0));
    let charge = catalog().get(CHARGE).unwrap();
    assert!(!is_assisted_spell_in_range(charge, 7.0));
    assert!(is_assisted_spell_in_range(charge, 10.0));
    assert!(!is_assisted_spell_in_range(charge, 26.0));
}

#[test]
fn journal_text_uses_explicit_spell_references_without_a_section_spell() {
    let text = catalog()
        .render_external_text(
            "The plates reflect spells for $78939d.",
            0,
            &SpellTextContext::default(),
        )
        .unwrap();
    assert_eq!(text, "The plates reflect spells for 10 sec.");
}

#[test]
fn ground_targeting_uses_explicit_destination_restrictions() {
    let data = catalog();
    for id in [
        2120, 2484, 6197, 114158, 145205, 190356, 43265, 50915, 52212, 6544, 189110,
    ] {
        assert!(data.get(id).unwrap().ground_targeted, "spell {id}");
    }
    for id in [
        26573, 32773, 33559, 36946, 37553, 38385, 41541, 43429, 57798, 59998, 69930, 194246, 1953,
        186260, 196884,
    ] {
        assert!(!data.get(id).unwrap().ground_targeted, "spell {id}");
    }
}

#[test]
fn ground_target_texture_selector_uses_documented_school_art() {
    let data = catalog();
    for (spell_id, texture_fdid) in [
        (2120, 1_001_600),   // Fire: Flamestrike
        (2484, 1_001_695),   // Nature: Earthbind Totem
        (6197, 1_001_690),   // Arcane: Eagle Eye
        (114158, 1_001_694), // Holy: Light's Hammer
        (50915, 1_001_694),  // Holy: Raging Consecration
        (145205, 1_001_695), // Nature: Efflorescence
        (190356, 1_001_693), // Frost: Blizzard
        (43265, 1_001_697),  // Shadow: Death and Decay
        (6544, 1_001_601),   // Physical: documented every-base art
    ] {
        assert!(
            data.get(spell_id).unwrap().ground_targeted,
            "spell {spell_id}"
        );
        assert_eq!(
            data.get(spell_id).unwrap().ground_target_texture_fdid(),
            Some(texture_fdid),
            "spell {spell_id}"
        );
    }
    let composite = CatalogSpell {
        ground_targeted: true,
        school_mask: 0x44,
        ..Default::default()
    };
    assert_eq!(composite.ground_target_texture_fdid(), Some(1_001_601));
    assert_eq!(data.get(26573).unwrap().ground_target_texture_fdid(), None);
}

#[test]
fn ground_target_radius_uses_destination_area_effects_only() {
    let data = catalog();
    for (spell_id, radius_yd) in [
        (2120, Some(8.0)),    // Flamestrike's destination-area damage.
        (2484, Some(8.0)),    // Earthbind Totem's destination area.
        (114158, Some(10.0)), // Light's Hammer's destination area.
        (145205, Some(10.0)), // Efflorescence's destination area.
        (190356, Some(12.0)), // Blizzard's destination area.
        (207778, Some(12.0)), // Downpour's destination-area heal.
        (43265, Some(8.0)),   // Death and Decay's destination area.
        (50915, Some(6.0)),   // Raging Consecration's destination area.
        (61882, Some(8.0)),   // Earthquake's destination area trigger.
        (6544, Some(3.0)),    // Heroic Leap's destination effect.
        (189110, Some(3.0)),  // Infernal Strike's destination effect.
        (6197, None),         // Eagle Eye has a 100 yd effect radius, but no area target.
        (26573, None),        // Consecration has no explicit destination.
    ] {
        assert_eq!(
            data.get(spell_id).unwrap().ground_target_radius_yd(),
            radius_yd,
            "spell {spell_id}"
        );
    }
    assert!(
        data.get(2120)
            .unwrap()
            .range
            .contains_hostile_distance_yd(8.0)
    );
    assert!(
        !data
            .get(2120)
            .unwrap()
            .range
            .contains_hostile_distance_yd(41.0)
    );
}

#[test]
fn ground_target_radius_has_no_invented_default() {
    let spell = CatalogSpell {
        ground_targeted: true,
        ..Default::default()
    };
    assert_eq!(spell.ground_target_radius_yd(), None);
}

fn human_warrior(level: u32) -> Option<SpellbookPlayer> {
    Some(SpellbookPlayer {
        class_id: 1,
        race_id: 1,
        level,
    })
}

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("data")
}

fn catalog() -> &'static SpellCatalogData {
    static CATALOG: OnceLock<SpellCatalogData> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let cache =
            std::env::temp_dir().join(format!("godot_spell_catalog_test_{}", std::process::id()));
        std::fs::create_dir(&cache).expect("create external cache directory");
        let paths = SpellCatalogPaths::for_data_dir(&data_dir(), &cache);
        let catalog = load_spell_catalog(&paths).expect("spell catalog loads");
        assert!(paths.cache_path.is_file());
        assert_eq!(paths.cache_path.parent(), Some(cache.as_path()));
        std::fs::remove_dir_all(&cache).expect("remove test cache directory");
        catalog
    })
}

#[test]
fn warrior_spells_carry_retail_names_icons_and_rendered_descriptions() {
    let data = catalog();
    let slam = data.get(SLAM).expect("Slam");
    assert_eq!(&*slam.name, "Slam");
    assert_eq!(slam.icon_fdid, 132340);
    assert!(!slam.passive);
    assert_eq!(data.get(BATTLE_SHOUT).unwrap().icon_fdid, 132333);

    let ctx = SpellTextContext::default();
    let shout = data.render_description(BATTLE_SHOUT, &ctx).unwrap();
    assert!(
        shout.starts_with("Increases the attack power of all raid and party members within "),
        "{shout}"
    );
    assert!(shout.ends_with(" for 1 hour."), "{shout}");
    assert!(!shout.contains('$') && !shout.contains("{?"), "{shout}");
    // Slam's $s1 scales with attack power, which the client does not know: the shared
    // renderer omits it instead of showing base points.
    let slam_text = data.render_description(SLAM, &ctx).unwrap();
    assert_eq!(slam_text, "Slams an opponent, causing Physical damage.");
}

#[test]
fn level_one_warrior_spellbook_lists_known_spells_then_later_levels() {
    // Server KnownSpellsSnapshot of a new level 1 warrior (Initial spec 1446).
    let known = [137047, SLAM, PARRY, ATTACK, 123829, 325446];
    let tabs = build_spellbook_tabs(
        &known,
        Some(WARRIOR_INITIAL),
        Some(catalog()),
        human_warrior(1),
    );
    let names: Vec<_> = tabs.iter().map(|tab| tab.name.as_str()).collect();
    // Retail shows no empty category; the server grants no General spells yet.
    assert_eq!(names, ["Warrior"]);
    // SPELL_ATTR0_DO_NOT_DISPLAY hides Warrior 137047, Block 123829 and Initial Warrior 325446;
    // SPELL_ATTR4_NOT_IN_SPELLBOOK hides Attack 88163 and Parry 3127.
    let entries: Vec<_> = tabs[0]
        .spells
        .iter()
        .map(|spell| (spell.id, spell.available_at))
        .collect();
    assert_eq!(
        entries,
        [
            (SLAM, None),
            (CHARGE, Some(2)),
            (23922, Some(3)),
            (1715, Some(4)),
            (34428, Some(5)),
            (2565, Some(6)),
            (6552, Some(7)),
            (355, Some(8)),
            (1680, Some(9)),
            (BATTLE_SHOUT, Some(10)),
            (57755, Some(10)),
            (163201, Some(10)),
            (319158, Some(11)),
            (18499, Some(12)),
        ]
    );
}

#[test]
fn level_ten_arms_warrior_knows_battle_shout_and_waits_for_level_eleven() {
    // Server KnownSpellsSnapshot of a level 10 warrior with the Arms spec (game-server
    // `compute_known_spells`: class line to level 10, Arms spells to level 10).
    let known = [
        137047,
        SLAM,
        PARRY,
        ATTACK,
        123829,
        CHARGE,
        23922,
        1715,
        34428,
        2565,
        6552,
        355,
        1680,
        BATTLE_SHOUT,
        57755,
        163201,
        137049,
        162698,
        462115,
        462116,
        1256919,
        260708,
        1229376,
        1258398,
    ];
    let tabs = build_spellbook_tabs(&known, Some(ARMS), Some(catalog()), human_warrior(10));
    let names: Vec<_> = tabs.iter().map(|tab| tab.name.as_str()).collect();
    assert_eq!(names, ["Warrior", "Arms"]);
    let class = &tabs[0].spells;
    assert!(
        class
            .iter()
            .any(|spell| spell.id == BATTLE_SHOUT && spell.available_at.is_none())
    );
    let future: Vec<_> = class
        .iter()
        .filter_map(|spell| Some((spell.id, spell.available_at?)))
        .collect();
    assert_eq!(future, [(319158, 11), (18499, 12)]);
    let arms_future: Vec<_> = tabs[1]
        .spells
        .iter()
        .filter_map(|spell| Some((spell.id, spell.available_at?)))
        .collect();
    // Plate Specialization 86101 (27) is SPELL_ATTR0_DO_NOT_DISPLAY.
    assert_eq!(arms_future, [(279423, 11)]);
}

/// `SpellShapeshiftForm.BonusActionBar` of the form a spell's MOD_SHAPESHIFT (36)
/// effect applies: Cat Form 1, Bear Form 3, Moonkin Form 4. Retail's Battle Stance
/// (386164) and Defensive Stance (386208) apply no form, so they never page the bar;
/// the legacy Battle Stance 7165 (form 17) still does.
#[test]
fn shapeshift_forms_carry_their_bonus_action_bar() {
    let data = catalog();
    let bonus_bar = |id: u32| data.get(id).expect("spell").bonus_bar;
    assert_eq!(bonus_bar(768), 1, "Cat Form");
    assert_eq!(bonus_bar(5487), 3, "Bear Form");
    assert_eq!(bonus_bar(24858), 4, "Moonkin Form");
    assert_eq!(bonus_bar(7165), 1, "legacy Battle Stance");
    assert_eq!(bonus_bar(386164), 0, "Battle Stance");
    assert_eq!(bonus_bar(386208), 0, "Defensive Stance");
    assert_eq!(bonus_bar(SLAM), 0);
}

/// Known-spell IDs from a human paladin's server snapshot (windows capture 2026-10-04).
/// Retail lists a spell only by its spellbook attributes (TrinityCore a352b1fa
/// SharedDefines.h:443 DO_NOT_DISPLAY, :599 SPELL_ATTR4_NOT_IN_SPELLBOOK, :711
/// SPELL_ATTR7_ONLY_IN_SPELLBOOK_UNTIL_LEARNED).
#[test]
fn spellbook_omits_known_spells_flagged_not_in_spellbook() {
    let known = [
        6603,    // Auto Attack
        81,      // Dodge: ATTR4_NOT_IN_SPELLBOOK
        107,     // Block: ATTR4_NOT_IN_SPELLBOOK
        45927,   // Summon Friend: ATTR4_NOT_IN_SPELLBOOK
        1215078, // Boost: ATTR4_NOT_IN_SPELLBOOK
        1270311, // Return from Home: ATTR4_NOT_IN_SPELLBOOK
        1231411, // Recuperate
        20598,   // The Human Spirit (passive)
        20271,   // Judgment
        327977,  // Judgment "Rank 2": ATTR7_ONLY_IN_SPELLBOOK_UNTIL_LEARNED
    ];
    let tabs = build_spellbook_tabs(&known, None, Some(catalog()), None);
    let listed: Vec<(&str, Vec<u32>)> = tabs
        .iter()
        .map(|tab| {
            let ids = tab.spells.iter().map(|spell| spell.id).collect();
            (tab.name.as_str(), ids)
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("General", vec![6603, 1231411, 20598]),
            ("Paladin", vec![20271]),
        ]
    );
}

/// SPELL_ATTR8_NOT_IN_SPELLBOOK_UNTIL_LEARNED (SharedDefines.h:745) hides an
/// auto-learned spell until it is known: Teleport: Stormwind 3561 (mage level 21).
#[test]
fn not_in_spellbook_until_learned_spell_appears_once_known() {
    const TELEPORT_STORMWIND: u32 = 3561;
    let human_mage = |level| {
        Some(SpellbookPlayer {
            class_id: 8,
            race_id: 1,
            level,
        })
    };
    let ids = |known: &[u32], level| -> Vec<u32> {
        build_spellbook_tabs(known, None, Some(catalog()), human_mage(level))
            .iter()
            .flat_map(|tab| tab.spells.iter().map(|spell| spell.id))
            .collect()
    };
    let level_20 = ids(&[], 20);
    assert!(!level_20.is_empty());
    assert!(!level_20.contains(&TELEPORT_STORMWIND));
    assert!(ids(&[TELEPORT_STORMWIND], 21).contains(&TELEPORT_STORMWIND));
}
