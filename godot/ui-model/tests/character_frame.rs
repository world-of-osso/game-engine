//! Native CharacterFrame / paperdoll (docs/specs/character-frame.md) over the real item
//! catalog: Worn Shortsword 25 (one-hand, item level 1), Battleworn Bludgeon 2361
//! (two-hand, 1), Tarnished Chain Vest 2379 (chest, 2), Footpad's Shirt 49 (shirt, 1).

use std::path::PathBuf;

use game_engine_core::spell_catalog::PrimaryStat;
use game_engine_ui_model::bag_data::InventoryState;
use game_engine_ui_model::character_frame::{
    ACTION_FRAME, CharacterFrameView, MIN_LEVEL_FOR_ITEM_LEVEL, PAPERDOLL_BUTTONS, StaminaSource,
    apply_character_frame_postsetup, attribute_lines, average_equipped_item_level,
    break_up_large_numbers, character_frame_screen, enhancement_lines, level_line,
    paperdoll_button, paperdoll_slots, parse_equipment_slot_action,
};
use game_engine_ui_model::item_catalog::item_catalog_entry;
use shared::components::{CombatRatings, DerivedStats, UnitStats};
use shared::protocol::{
    EquipmentSlot, EquipmentSnapshot, EquippedItem, InventoryDelta, InventorySlotChange,
    ItemLocation, ItemStack,
};
use ui_toolkit::frame::WidgetData;
use ui_toolkit::layout_values::Val;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::widgets::texture::TextureSource;

fn data_root() {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    game_engine_ui_model::item_catalog::wait_for_item_catalog();
}

fn stack(guid: u64, item_id: u32) -> ItemStack {
    ItemStack {
        definition_source: shared::item_data::ItemDefinitionSource::Retail,
        item_guid: guid,
        item_id,
        count: 1,
        durability: None,
        soulbound: false,
        crafting_origin: None,
    }
}

fn equipped(items: &[(EquipmentSlot, u32)]) -> InventoryState {
    data_root();
    let mut inventory = InventoryState::default();
    inventory.apply_equipment_snapshot(&EquipmentSnapshot {
        items: items
            .iter()
            .enumerate()
            .map(|(index, &(slot, item_id))| EquippedItem {
                slot,
                item: stack(9_000 + index as u64, item_id),
            })
            .collect(),
    });
    inventory
}

#[test]
fn ui_template_behavior_collection_paperdoll_slots_own_live_equipment_content() {
    use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
    use ui_toolkit::tooltip::{TooltipAnchor, tooltip_owner};
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let registry = build(view(&equipped(&[(EquipmentSlot::MainHand, 25)]), None));
        for button in PAPERDOLL_BUTTONS {
            let hit = registry.get_by_name(button.name).expect(button.name);
            let (owner, binding) = tooltip_owner(&registry, hit).expect(button.name);
            assert_eq!(owner.id, hit);
            assert_eq!(binding.provider.as_deref(), Some("paperdoll"));
            assert_eq!(binding.anchor, TooltipAnchor::Right);
        }
    }
}

fn catalog_level(item: &game_engine_ui_model::bag_data::InventorySlot) -> Option<(u16, u8)> {
    game_engine_ui_model::item_catalog::item_catalog_entry_for(item.definition_source, item.item_id)
        .map(|entry| (entry.item_level, entry.inventory_type))
}

fn build(view: CharacterFrameView) -> FrameRegistry {
    data_root();
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    let mut shared = SharedContext::new();
    let tab = view.tab;
    shared.insert(view);
    Screen::new(character_frame_screen).sync(&shared, &mut registry);
    apply_character_frame_postsetup(&mut registry, tab);
    registry
}

fn view(inventory: &InventoryState, cursor: Option<ItemLocation>) -> CharacterFrameView {
    CharacterFrameView {
        visible: true,
        title: "Theron".into(),
        level: level_line(12, Some("Protection"), "Warrior", [0.78, 0.61, 0.43]),
        slots: paperdoll_slots(inventory, cursor),
        item_level: Some("1".into()),
        attributes: Vec::new(),
        enhancements: Vec::new(),
        race_id: 1,
        class_id: 1,
        ..CharacterFrameView::default()
    }
}

fn texture_fdid(registry: &FrameRegistry, name: &str) -> Option<u32> {
    let frame = registry.get(registry.get_by_name(name)?)?;
    match frame.widget_data.as_ref()? {
        WidgetData::Texture(texture) => match texture.source {
            TextureSource::FileDataId(fdid) => Some(fdid),
            _ => None,
        },
        _ => None,
    }
}

fn text(registry: &FrameRegistry, name: &str) -> String {
    let frame = registry
        .get(registry.get_by_name(name).expect(name))
        .unwrap();
    match frame.widget_data.as_ref() {
        Some(WidgetData::FontString(text)) => text.text.clone(),
        _ => panic!("{name} is not a font string"),
    }
}

fn onclick(registry: &FrameRegistry, name: &str) -> Option<String> {
    registry
        .get(registry.get_by_name(name).expect(name))
        .unwrap()
        .onclick
        .clone()
}

#[test]
fn uifixes_right_click_unequips_chest_and_mainhand_or_reports_full_bags() {
    use game_engine_ui_model::bag_data::InventoryRequest;
    use game_engine_ui_model::character_frame::paperdoll_unequip_request;
    use game_engine_ui_model::merchant::Click;
    use shared::protocol::SwapItem;

    // The unequip request is skin-independent.
    {
        let mut inventory =
            equipped(&[(EquipmentSlot::Chest, 2379), (EquipmentSlot::MainHand, 25)]);
        let occupied = inventory.equipped(EquipmentSlot::Chest).unwrap().clone();
        inventory.slots[0].fill(occupied.clone());
        inventory.clear_slot(0, 5);
        inventory.clear_slot(0, 10);
        let registry = build(view(&inventory, None));
        for name in ["CharacterChestSlot", "CharacterMainHandSlot"] {
            let slot = parse_equipment_slot_action(&onclick(&registry, name).unwrap()).unwrap();
            assert_eq!(
                paperdoll_unequip_request(&inventory, slot, Click::RIGHT),
                Ok(Some(InventoryRequest::Swap(SwapItem {
                    from: ItemLocation::Equipment(slot),
                    to: ItemLocation::Bag { bag: 0, slot: 5 },
                })))
            );
            assert_eq!(
                paperdoll_unequip_request(&inventory, slot, Click::LEFT),
                Ok(None)
            );
            let before = inventory.clone();
            inventory.slots[0].fill(occupied.clone());
            assert_eq!(
                paperdoll_unequip_request(&inventory, slot, Click::RIGHT),
                Err("Inventory is full.")
            );
            assert!(inventory.equipped(slot).is_some());
            inventory = before;
        }
    }
}

#[test]
fn every_retail_paperdoll_button_clicks_with_its_own_equipment_slot() {
    use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};

    assert_eq!(PAPERDOLL_BUTTONS.len(), 18);
    assert!(paperdoll_button(EquipmentSlot::Ranged).is_none());
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let registry = build(view(&InventoryState::default(), None));
        for button in &PAPERDOLL_BUTTONS {
            let action = onclick(&registry, button.name).expect(button.name);
            assert_eq!(parse_equipment_slot_action(&action), Some(button.slot));
        }
        assert!(
            registry.get_by_name("CharacterRangedSlot").is_none(),
            "{skin:?}"
        );
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn empty_slots_show_their_paperdoll_slot_textures_and_equipped_slots_their_item_icon() {
    let inventory = equipped(&[(EquipmentSlot::MainHand, 25), (EquipmentSlot::Chest, 2379)]);
    let registry = build(view(&inventory, None));
    let sword_icon = item_catalog_entry(25).unwrap().icon_fdid;
    assert_eq!(
        texture_fdid(&registry, "CharacterMainHandSlotIconTexture"),
        Some(sword_icon)
    );
    // Each empty slot shows its own UI-PaperDoll-Slot-* picture, not an item icon.
    let empty: Vec<u32> = [
        "CharacterHeadSlotIconTexture",
        "CharacterSecondaryHandSlotIconTexture",
        "CharacterFinger1SlotIconTexture",
    ]
    .iter()
    .map(|name| texture_fdid(&registry, name).unwrap_or_else(|| panic!("{name} has no art")))
    .collect();
    assert!(empty.iter().all(|&fdid| fdid != 0 && fdid != sword_icon));
    assert!(empty[0] != empty[1] && empty[1] != empty[2] && empty[0] != empty[2]);
    // An equipped item has a quality border; empty slots have none.
    assert!(texture_fdid(&registry, "CharacterChestSlotIconBorder").is_some_and(|f| f != 0));
    assert_eq!(texture_fdid(&registry, "CharacterHeadSlotIconBorder"), None);
}

#[test]
fn a_delta_unequipping_the_weapon_restores_the_empty_slot() {
    let mut inventory = equipped(&[(EquipmentSlot::MainHand, 25)]);
    inventory.apply_delta(&InventoryDelta {
        changes: vec![InventorySlotChange {
            location: ItemLocation::Equipment(EquipmentSlot::MainHand),
            item: None,
        }],
    });
    let registry = build(view(&inventory, None));
    let never_equipped = build(view(&InventoryState::default(), None));
    assert_eq!(
        texture_fdid(&registry, "CharacterMainHandSlotIconTexture"),
        texture_fdid(&never_equipped, "CharacterMainHandSlotIconTexture")
    );
    assert_ne!(
        texture_fdid(&registry, "CharacterMainHandSlotIconTexture"),
        Some(item_catalog_entry(25).unwrap().icon_fdid)
    );
}

#[test]
fn nonvisual_equipment_both_skins_show_snapshot_icons_and_route_unequip() {
    use game_engine_ui_model::bag_data::InventoryRequest;
    use game_engine_ui_model::character_frame::paperdoll_unequip_request;
    use game_engine_ui_model::merchant::Click;
    use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
    let items = [
        (EquipmentSlot::Neck, 4112),
        (EquipmentSlot::Finger1, 1116),
        (EquipmentSlot::Finger2, 1319),
        (EquipmentSlot::Trinket1, 1490),
        (EquipmentSlot::Trinket2, 2820),
    ];
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut inventory = equipped(&items);
        let registry = build(view(&inventory, None));
        for (slot, id) in items {
            let button = paperdoll_button(slot).unwrap();
            let action = onclick(&registry, button.name).unwrap();
            assert_eq!(parse_equipment_slot_action(&action), Some(slot));
            assert_eq!(
                texture_fdid(&registry, &format!("{}IconTexture", button.name)),
                Some(item_catalog_entry(id).unwrap().icon_fdid)
            );
            assert_eq!(
                paperdoll_unequip_request(&inventory, slot, Click::RIGHT),
                Ok(Some(InventoryRequest::Swap(shared::protocol::SwapItem {
                    from: ItemLocation::Equipment(slot),
                    to: ItemLocation::Bag { bag: 0, slot: 0 },
                })))
            );
            let cursor = paperdoll_slots(&inventory, Some(ItemLocation::Equipment(slot)));
            let index = PAPERDOLL_BUTTONS
                .iter()
                .position(|button| button.slot == slot)
                .unwrap();
            assert!(cursor[index].locked);
        }
        inventory.apply_delta(&InventoryDelta {
            changes: vec![InventorySlotChange {
                location: ItemLocation::Equipment(EquipmentSlot::Finger1),
                item: None,
            }],
        });
        let empty = build(view(&inventory, None));
        assert_eq!(
            texture_fdid(&empty, "CharacterFinger0SlotIconTexture"),
            Some(136_514)
        );
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn the_slot_on_the_cursor_is_dimmed() {
    let inventory = equipped(&[(EquipmentSlot::MainHand, 25), (EquipmentSlot::Chest, 2379)]);
    let slots = paperdoll_slots(
        &inventory,
        Some(ItemLocation::Equipment(EquipmentSlot::MainHand)),
    );
    let index = |slot| {
        PAPERDOLL_BUTTONS
            .iter()
            .position(|button| button.slot == slot)
            .unwrap()
    };
    assert!(slots[index(EquipmentSlot::MainHand)].locked);
    assert!(!slots[index(EquipmentSlot::Chest)].locked);
}

#[test]
fn buttons_sit_at_the_retail_anchors() {
    let origin = |slot| paperdoll_button(slot).unwrap().origin();
    // Head TOPLEFT Inset(4,-60) +4,-2; each next -4 below a 37-unit button.
    assert_eq!(origin(EquipmentSlot::Head), (8.0, 62.0));
    assert_eq!(origin(EquipmentSlot::Wrist), (8.0, 62.0 + 7.0 * 41.0));
    // Hands TOPRIGHT Inset(332) -4,-2.
    assert_eq!(origin(EquipmentSlot::Hands), (291.0, 62.0));
    assert_eq!(origin(EquipmentSlot::Trinket2), (291.0, 62.0 + 7.0 * 41.0));
    // Main hand BOTTOMLEFT 130,16 of the 424-high frame; off hand +5 to its right.
    assert_eq!(origin(EquipmentSlot::MainHand), (130.0, 371.0));
    assert_eq!(origin(EquipmentSlot::OffHand), (172.0, 371.0));
}

#[test]
fn average_item_level_counts_sixteen_slots_and_a_two_hander_twice() {
    // Vest 2 + one-hand 1 + shirt (not counted) over 16.
    let one_hand = equipped(&[
        (EquipmentSlot::Chest, 2379),
        (EquipmentSlot::MainHand, 25),
        (EquipmentSlot::Shirt, 49),
    ]);
    assert_eq!(
        average_equipped_item_level(&one_hand, catalog_level),
        3.0 / 16.0
    );
    let two_hand = equipped(&[
        (EquipmentSlot::Chest, 2379),
        (EquipmentSlot::MainHand, 2361),
    ]);
    assert_eq!(
        average_equipped_item_level(&two_hand, catalog_level),
        4.0 / 16.0
    );
}

#[test]
fn level_line_uses_player_level_with_and_without_a_spec() {
    let with_spec = level_line(12, Some("Protection"), "Warrior", [0.78, 0.61, 0.43]);
    assert_eq!(with_spec.level, "Level 12 ");
    assert_eq!(with_spec.class_text, "Protection Warrior");
    assert_eq!(with_spec.class_color, "0.78,0.61,0.43,1.0");
    assert_eq!(level_line(1, None, "Mage", [1.0; 3]).class_text, "Mage");
    let registry = build(view(&InventoryState::default(), None));
    assert_eq!(text(&registry, "CharacterLevelText"), "Level 12 ");
    assert_eq!(
        text(&registry, "CharacterLevelTextClass"),
        "Protection Warrior"
    );
}

#[test]
fn survivor_sheet_shows_background_not_carrier_class() {
    use game_engine_ui_model::character_frame::survival_level_line;
    use shared::protocol::SurvivalBackground;

    assert_eq!(survival_level_line(1, None).class_text, "");
    let mut sheet = view(&InventoryState::default(), None);
    sheet.level = survival_level_line(1, Some(SurvivalBackground::Militia));
    let registry = build(sheet);
    assert_eq!(text(&registry, "CharacterLevelText"), "Level 1 ");
    assert_eq!(text(&registry, "CharacterLevelTextClass"), "Militia");
}

#[test]
fn item_level_shows_from_level_ten_and_is_hidden_below() {
    assert_eq!(MIN_LEVEL_FOR_ITEM_LEVEL, 10);
    let registry = build(view(&InventoryState::default(), None));
    assert_eq!(
        text(&registry, "CharacterStatsPaneItemLevelCategoryTitle"),
        "Item Level"
    );
    assert_eq!(
        text(&registry, "CharacterStatsPaneItemLevelFrameValue"),
        "1"
    );
    let mut low = view(&InventoryState::default(), None);
    low.item_level = None;
    let registry = build(low);
    assert!(
        registry
            .get_by_name("CharacterStatsPaneItemLevelFrameValue")
            .is_none()
    );
}

#[test]
fn title_is_white_and_the_race_backdrop_desaturated() {
    let registry = build(view(&InventoryState::default(), None));
    let title = registry
        .get(registry.get_by_name("CharacterFrameTitleText").unwrap())
        .unwrap();
    let Some(WidgetData::FontString(title)) = &title.widget_data else {
        panic!("title is a font string");
    };
    assert_eq!(title.text, "Theron");
    assert_eq!(title.color, [1.0; 4]);
    // The race backdrop is drawn in quarters, each its own DressUpBackground piece.
    let top_left = texture_fdid(&registry, "CharacterModelFrameBackgroundTopLeft");
    let bot_right = texture_fdid(&registry, "CharacterModelFrameBackgroundBotRight");
    assert!(top_left.is_some_and(|f| f != 0) && bot_right.is_some_and(|f| f != 0));
    assert_ne!(top_left, bot_right);
    let quarter = registry
        .get(
            registry
                .get_by_name("CharacterModelFrameBackgroundTopLeft")
                .unwrap(),
        )
        .unwrap();
    let Some(WidgetData::Texture(quarter)) = &quarter.widget_data else {
        panic!("quarter is a texture");
    };
    assert!(quarter.desaturated);
}

#[test]
fn hidden_view_hides_the_frame_and_the_frame_itself_blocks_clicks() {
    let mut hidden = view(&InventoryState::default(), None);
    hidden.visible = false;
    let registry = build(hidden);
    let frame = registry
        .get(registry.get_by_name("CharacterFrame").unwrap())
        .unwrap();
    assert!(!frame.visible);
    assert_eq!(
        onclick(&registry, "CharacterFrame").as_deref(),
        Some(ACTION_FRAME)
    );
}

/// Level 5 human warrior with a Notched Shortsword (+1 Agility, +1 Stamina) and some
/// armor, as the server replicates it.
fn warrior_sheet() -> (UnitStats, CombatRatings) {
    (
        UnitStats {
            stamina: 22.6,
            strength: 25.0,
            agility: 18.0,
            intellect: 10.0,
            spirit: 0.0,
        },
        CombatRatings {
            armor: 1234.0,
            ..CombatRatings::default()
        },
    )
}

#[test]
fn attributes_list_primaries_stamina_and_armor_as_retail_integers() {
    let (stats, ratings) = warrior_sheet();
    let lines = attribute_lines(Some((&stats, &ratings)), None, StaminaSource::ClassStat);
    let shown: Vec<_> = lines
        .iter()
        .map(|line| (line.label, line.value.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Strength:", "25"),
            ("Agility:", "18"),
            ("Intellect:", "10"),
            ("Stamina:", "22"),
            ("Armor:", "1,234"),
        ]
    );
    assert!(attribute_lines(None, None, StaminaSource::ClassStat).is_empty());
    assert_eq!(break_up_large_numbers(1_234_567), "1,234,567");
    assert_eq!(break_up_large_numbers(999), "999");
    assert_eq!(break_up_large_numbers(-1_000), "-1,000");
}

#[test]
fn survivor_stamina_uses_the_resource_maximum_not_the_class_stat() {
    let (stats, ratings) = warrior_sheet();
    let class_sheet = Some((&stats, &ratings));
    let waiting = attribute_lines(class_sheet, None, StaminaSource::Survival(None));
    assert!(!waiting.iter().any(|line| line.label == "Stamina:"));

    let status = StaminaSource::Survival(Some(102.7));
    let mut sheet = view(&InventoryState::default(), None);
    sheet.attributes = attribute_lines(class_sheet, None, status);
    let registry = build(sheet);
    assert_eq!(text(&registry, "CharacterStatsPaneStat4Label"), "Stamina:");
    assert_eq!(text(&registry, "CharacterStatsPaneStat4Value"), "103");

    let no_class_stats = attribute_lines(None, None, status);
    assert_eq!(no_class_stats.len(), 1);
    assert_eq!(no_class_stats[0].value, "103");
}

#[test]
fn attributes_category_sits_under_the_item_level_and_hides_without_stats() {
    let (stats, ratings) = warrior_sheet();
    let mut sheet = view(&InventoryState::default(), None);
    sheet.attributes = attribute_lines(Some((&stats, &ratings)), None, StaminaSource::ClassStat);
    let registry = build(sheet.clone());
    assert_eq!(
        text(&registry, "CharacterStatsPaneAttributesCategoryTitle"),
        "Attributes"
    );
    assert_eq!(text(&registry, "CharacterStatsPaneStat1Label"), "Strength:");
    assert_eq!(text(&registry, "CharacterStatsPaneStat5Value"), "1,234");
    // Every second line has the bounce band (`numStatInCat % 2 == 0`).
    assert!(
        registry
            .get_by_name("CharacterStatsPaneStat1Background")
            .is_none()
    );
    assert!(
        registry
            .get_by_name("CharacterStatsPaneStat2Background")
            .is_some()
    );
    let top = |registry: &FrameRegistry, name: &str| {
        let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
        let Val::Px(top) = frame.position.top else {
            panic!("{name} has no absolute top");
        };
        top
    };
    let category = top(&registry, "CharacterStatsPaneAttributesCategoryBackground");
    let item_level = top(&registry, "CharacterStatsPaneItemLevelCategoryBackground");
    // ItemLevelCategory 40 + ItemLevelFrame 29, then the category's 40 and -2.
    assert_eq!(category - item_level, 69.0);
    let first = top(&registry, "CharacterStatsPaneStat1Label");
    assert_eq!(first - category, 42.0);
    assert_eq!(top(&registry, "CharacterStatsPaneStat2Label") - first, 15.0);

    sheet.item_level = None;
    let low = build(sheet.clone());
    let first = top(&low, "CharacterStatsPaneStat1Label");
    // Below level 10 the stats are 5 further apart (`statYOffset = -5`).
    assert_eq!(top(&low, "CharacterStatsPaneStat2Label") - first, 20.0);

    sheet.attributes.clear();
    let empty = build(sheet);
    assert!(
        empty
            .get_by_name("CharacterStatsPaneAttributesCategoryTitle")
            .is_none()
    );
}

#[test]
fn a_specialization_shows_only_its_primary_stat() {
    let (stats, ratings) = warrior_sheet();
    let labels = |primary| {
        attribute_lines(
            Some((&stats, &ratings)),
            Some(primary),
            StaminaSource::ClassStat,
        )
        .iter()
        .map(|line| line.label)
        .collect::<Vec<_>>()
    };
    assert_eq!(
        labels(PrimaryStat::Strength),
        ["Strength:", "Stamina:", "Armor:"]
    );
    assert_eq!(
        labels(PrimaryStat::Agility),
        ["Agility:", "Stamina:", "Armor:"]
    );
    assert_eq!(
        labels(PrimaryStat::Intellect),
        ["Intellect:", "Stamina:", "Armor:"]
    );
}

/// The server's `DerivedStats` of a level 20 human Arcane mage in three caster cloth
/// pieces (game-server `level_20_arcane_mage_in_caster_cloth_derives_sheet_stats`).
fn arcane_mage_derived() -> DerivedStats {
    DerivedStats {
        spell_power: 66.0,
        attack_power: 0.0,
        crit_pct: 5.0 + 3.0 / 4.431_969_6,
        haste_pct: 8.0 / 4.239_275_5,
        mastery_pct: 10.56,
        versatility_pct: 6.0 / 5.202_747,
        ..DerivedStats::default()
    }
}

#[test]
fn enhancements_round_retail_percentages_and_hide_zero_stats() {
    let lines = enhancement_lines(Some(&arcane_mage_derived()));
    let shown: Vec<_> = lines
        .iter()
        .map(|line| (line.label, line.value.as_str()))
        .collect();
    // format("%d%%", value + 0.5): 5.68 -> 6, 1.89 -> 2, 10.56 -> 11, 1.15 -> 1.
    assert_eq!(
        shown,
        [
            ("Critical Strike:", "6%"),
            ("Haste:", "2%"),
            ("Mastery:", "11%"),
            ("Versatility:", "1%"),
        ]
    );
    // hideAt = 0: a level 1 character without gear has only its 5% base crit.
    let bare = DerivedStats {
        crit_pct: 5.0,
        ..DerivedStats::default()
    };
    let labels: Vec<_> = enhancement_lines(Some(&bare))
        .iter()
        .map(|line| line.label)
        .collect();
    assert_eq!(labels, ["Critical Strike:"]);
    assert!(enhancement_lines(None).is_empty());
}

/// Leech, Avoidance and Speed follow Versatility in `PAPERDOLL_STATCATEGORIES` order once
/// non-zero; the server's level 20 values for 12% raw leech, 5% avoidance and 30% raw
/// speed (game-server `tertiary_ratings_follow_curve_21025`).
#[test]
fn enhancements_show_nonzero_tertiary_stats_after_versatility() {
    let derived = DerivedStats {
        leech_pct: 11.6,
        avoidance_pct: 5.0,
        speed_pct: 21.0,
        ..arcane_mage_derived()
    };
    let shown: Vec<_> = enhancement_lines(Some(&derived))
        .iter()
        .map(|line| (line.label, line.value.clone()))
        .collect();
    assert_eq!(
        shown[3..],
        [
            ("Versatility:", "1%".to_string()),
            ("Leech:", "12%".to_string()),
            ("Avoidance:", "5%".to_string()),
            ("Speed:", "21%".to_string()),
        ]
    );
}

#[test]
fn enhancements_category_follows_the_last_attribute_and_numbers_on() {
    let (stats, ratings) = warrior_sheet();
    let mut sheet = view(&InventoryState::default(), None);
    sheet.attributes = attribute_lines(
        Some((&stats, &ratings)),
        Some(PrimaryStat::Intellect),
        StaminaSource::ClassStat,
    );
    sheet.enhancements = enhancement_lines(Some(&arcane_mage_derived()));
    let registry = build(sheet.clone());
    assert_eq!(
        text(&registry, "CharacterStatsPaneEnhancementsCategoryTitle"),
        "Enhancements"
    );
    // Intellect, Stamina, Armor, then the four enhancements from Stat4.
    assert_eq!(text(&registry, "CharacterStatsPaneStat3Label"), "Armor:");
    assert_eq!(
        text(&registry, "CharacterStatsPaneStat4Label"),
        "Critical Strike:"
    );
    assert_eq!(text(&registry, "CharacterStatsPaneStat4Value"), "6%");
    assert_eq!(
        text(&registry, "CharacterStatsPaneStat7Label"),
        "Versatility:"
    );
    let top = |registry: &FrameRegistry, name: &str| {
        let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
        let Val::Px(top) = frame.position.top else {
            panic!("{name} has no absolute top");
        };
        top
    };
    // The category sits right under the last attribute (categoryYOffset 0), its first
    // stat 2 below its 40-tall title.
    let armor = top(&registry, "CharacterStatsPaneStat3Label");
    let category = top(
        &registry,
        "CharacterStatsPaneEnhancementsCategoryBackground",
    );
    assert_eq!(category - armor, 15.0);
    assert_eq!(
        top(&registry, "CharacterStatsPaneStat4Label") - category,
        42.0
    );

    // Below level 10: categoryYOffset -11 and statYOffset -5.
    sheet.item_level = None;
    let low = build(sheet.clone());
    let armor = top(&low, "CharacterStatsPaneStat3Label");
    let category = top(&low, "CharacterStatsPaneEnhancementsCategoryBackground");
    assert_eq!(category - armor, 15.0 + 11.0);

    sheet.enhancements.clear();
    assert!(
        build(sheet)
            .get_by_name("CharacterStatsPaneEnhancementsCategoryTitle")
            .is_none()
    );
}
