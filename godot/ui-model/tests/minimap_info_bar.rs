use std::time::{Duration, Instant};

use game_engine_ui_model::bag_data::{BagInfo, InventorySlot, InventoryState};
use game_engine_ui_model::global_strings;
use game_engine_ui_model::minimap::{
    MINIMAP_CLUSTER, MINIMAP_INFO_BAR, MINIMAP_INFO_BAR_TEXT, MinimapClusterState,
    minimap_cluster_screen,
};
use game_engine_ui_model::minimap_info_bar::{
    MinimapInfoBarLabels, MinimapInfoBarState, refresh_due,
};
use shared::protocol::{EquipmentSlot, ItemDurability};
use ui_toolkit::atlas::ActiveSkin;
use ui_toolkit::frame::{Dimension, WidgetData};
use ui_toolkit::layout_values::Val;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::text_markup::{display_text, parse_text_markup};

fn item(durability: Option<ItemDurability>) -> InventorySlot {
    InventorySlot {
        icon_fdid: 100,
        count: 1,
        durability,
        ..Default::default()
    }
}

fn inventory() -> InventoryState {
    let mut inventory = InventoryState::default();
    inventory.equipment.insert(
        EquipmentSlot::Head,
        item(Some(ItemDurability {
            current: 9,
            max: 10,
        })),
    );
    inventory.equipment.insert(
        EquipmentSlot::Chest,
        item(Some(ItemDurability {
            current: 7,
            max: 10,
        })),
    );
    inventory
        .equipment
        .insert(EquipmentSlot::MainHand, item(None));
    inventory.set_item(0, 0, item(None));
    inventory.add_bag(BagInfo {
        index: 1,
        name: "Bag 1".into(),
        size: 8,
        icon_fdid: 0,
    });
    inventory.set_item(1, 0, item(None));
    inventory
}

fn set_data_root() {
    let data_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    game_engine_ui_model::paths::set_data_root(data_root).unwrap();
}

fn labels() -> MinimapInfoBarLabels {
    set_data_root();
    MinimapInfoBarLabels::localized()
}

fn sample(
    durability: u32,
    durability_max: u32,
    free_slots: usize,
    fps: f64,
    latency_ms: u64,
) -> MinimapInfoBarState {
    let mut inventory = InventoryState::default();
    inventory.equipment.insert(
        EquipmentSlot::Head,
        item(Some(ItemDurability {
            current: durability,
            max: durability_max,
        })),
    );
    for slot in 0..(16 - free_slots) {
        inventory.set_item(0, slot, item(None));
    }
    MinimapInfoBarState::from_sources(
        &inventory,
        fps,
        Some(Duration::from_millis(latency_ms)),
        &labels(),
    )
}

fn color_for(state: &MinimapInfoBarState, value: &str) -> [u8; 4] {
    parse_text_markup(&state.text)
        .into_iter()
        .find(|run| run.text == value)
        .and_then(|run| run.color)
        .unwrap_or_else(|| panic!("no colored run for {value:?} in {:?}", state.text))
}

#[test]
fn data_sources_show_the_lowest_equipped_durability_and_all_bag_free_slots() {
    let labels = labels();
    let state = MinimapInfoBarState::from_sources(
        &inventory(),
        65.6,
        Some(Duration::from_millis(23)),
        &labels,
    );

    assert_eq!(state.equipment_percent, Some(70));
    assert_eq!(state.free_bag_slots, 22);
    assert_eq!(state.fps, Some(66));
    assert_eq!(state.latency_ms, Some(23));

    let fps = global_strings::text("SETTINGS_FMT_FPS")
        .unwrap()
        .replace("%d", "66");
    assert_eq!(
        display_text(&parse_text_markup(&state.text)),
        format!(
            "{} 70% | {} 22 | {fps} | RTT 23 {}",
            labels.equipment, labels.bags, labels.milliseconds
        )
    );
    assert_eq!(color_for(&state, "70%"), [0xff, 0xc8, 0x55, 0xff]);
}

#[test]
fn labels_come_from_the_active_global_strings_table() {
    let labels = labels();
    assert_eq!(
        labels.equipment,
        global_strings::text("HUD_EDIT_MODE_DURABILITY_FRAME_LABEL").unwrap()
    );
    assert_eq!(
        labels.bags,
        global_strings::text("HUD_EDIT_MODE_BAGS_LABEL").unwrap()
    );
    assert_eq!(
        labels.milliseconds,
        global_strings::text("MILLISECONDS_ABBR").unwrap()
    );
    assert!(
        global_strings::text("SETTINGS_FMT_FPS")
            .unwrap()
            .contains("%d")
    );
}

#[test]
fn value_colors_follow_documented_durability_bag_fps_and_rtt_thresholds() {
    let healthy = sample(80, 100, 1, 60.0, 100);
    assert_eq!(color_for(&healthy, "80%"), [0x56, 0xa8, 0xff, 0xff]);
    assert_eq!(color_for(&healthy, "1"), [0xf0, 0x66, 0x9b, 0xff]);
    assert_eq!(color_for(&healthy, "60"), [0x73, 0xd6, 0x8b, 0xff]);
    assert_eq!(color_for(&healthy, "100"), [0x73, 0xd6, 0x8b, 0xff]);

    let warning = sample(30, 100, 0, 30.0, 200);
    assert_eq!(color_for(&warning, "30%"), [0xff, 0xc8, 0x55, 0xff]);
    assert_eq!(color_for(&warning, "0"), [0xf0, 0x5d, 0x61, 0xff]);
    assert_eq!(color_for(&warning, "30"), [0xff, 0xc8, 0x55, 0xff]);
    assert_eq!(color_for(&warning, "200"), [0xff, 0xc8, 0x55, 0xff]);

    let critical = sample(29, 100, 0, 29.0, 201);
    assert_eq!(color_for(&critical, "29%"), [0xf0, 0x5d, 0x61, 0xff]);
    assert_eq!(color_for(&critical, "29"), [0xf0, 0x5d, 0x61, 0xff]);
    assert_eq!(color_for(&critical, "201"), [0xf0, 0x5d, 0x61, 0xff]);
}

#[test]
fn unavailable_fps_and_unmeasured_rtt_are_not_reported_as_values() {
    let state =
        MinimapInfoBarState::from_sources(&InventoryState::default(), f64::NAN, None, &labels());
    assert_eq!(state.fps, None);
    assert_eq!(state.latency_ms, None);
    let display = display_text(&parse_text_markup(&state.text));
    assert!(display.contains("-- FPS"));
    assert!(display.ends_with("-- ms"));
}

#[test]
fn info_bar_refreshes_immediately_then_no_more_than_once_per_second() {
    let start = Instant::now();
    assert!(refresh_due(None, start));
    assert!(!refresh_due(
        Some(start),
        start + Duration::from_millis(999)
    ));
    assert!(refresh_due(Some(start), start + Duration::from_secs(1)));
}

fn registry(skin: ActiveSkin) -> FrameRegistry {
    set_data_root();
    ui_toolkit::atlas::set_thread_skin(skin);

    let mut shared = SharedContext::new();
    shared.insert(skin);
    shared.insert(MinimapClusterState::default());
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(minimap_cluster_screen).sync(&shared, &mut registry);
    registry
}

fn pixel(value: Val) -> f32 {
    match value {
        Val::Px(value) => value,
        other => panic!("expected pixel value, got {other:?}"),
    }
}

#[test]
fn same_performance_sample_survives_minimap_state_changes_without_hover() {
    use ui_toolkit::widgets::font_string::FontStringData;
    let _ = registry(ActiveSkin::Forever);
    let expected = sample(70, 100, 10, 61.0, 100);
    let mut context = SharedContext::new();
    context.insert(ActiveSkin::Forever);
    context.insert(expected.clone());
    let mut reg = FrameRegistry::new(1920.0, 1080.0);
    let mut screen = Screen::new(minimap_cluster_screen);
    for (clock_text, zoom_buttons) in [
        ("12:00", false),
        ("12:01", false),
        ("12:01", true),
        ("12:02", false),
    ] {
        context.insert(MinimapClusterState {
            clock_text: clock_text.into(),
            zoom_buttons,
            ..Default::default()
        });
        screen.sync(&context, &mut reg);
        let frame = reg
            .get(reg.get_by_name(MINIMAP_INFO_BAR_TEXT).unwrap())
            .unwrap();
        assert!(frame.visible);
        let Some(WidgetData::FontString(FontStringData { text, .. })) = &frame.widget_data else {
            panic!("footer is not text")
        };
        assert_eq!(text, &expected.text);
    }
}

#[test]
fn info_bar_is_below_and_moves_as_a_child_of_both_minimap_clusters() {
    for (skin, root_height, left, top, width) in [
        (ActiveSkin::Modern, 261.0, 20.5, 243.0, 215.0),
        (ActiveSkin::Forever, 280.0, 8.0, 262.0, 244.0),
    ] {
        let registry = registry(skin);
        let cluster_id = registry.get_by_name(MINIMAP_CLUSTER).unwrap();
        let cluster = registry.get(cluster_id).unwrap();
        let info_bar_id = registry.get_by_name(MINIMAP_INFO_BAR).unwrap();
        let info_bar = registry.get(info_bar_id).unwrap();
        let background_id = registry.get_by_name("MinimapInfoBarBackground").unwrap();
        let background = registry.get(background_id).unwrap();
        let text_id = registry.get_by_name(MINIMAP_INFO_BAR_TEXT).unwrap();
        let text = registry.get(text_id).unwrap();

        assert_eq!(cluster.height, Dimension::Fixed(root_height));
        assert_eq!(info_bar.parent_id, Some(cluster_id));
        assert_eq!(info_bar.width, Dimension::Fixed(width));
        assert_eq!(info_bar.height, Dimension::Fixed(18.0));
        assert_eq!(pixel(info_bar.position.left), left);
        assert_eq!(pixel(info_bar.position.top), top);
        assert_eq!(background.parent_id, Some(info_bar_id));
        assert_eq!(text.parent_id, Some(background_id));
        assert!(matches!(&text.widget_data, Some(WidgetData::FontString(_))));
    }
}
