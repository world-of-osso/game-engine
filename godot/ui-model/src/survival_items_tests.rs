use shared::protocol::{
    SurvivalClothingStats, SurvivalFoodStats, SurvivalItemInfo, SurvivalItemStats, SurvivalLoad,
};

use super::*;
use crate::tooltip_presentation::TooltipPresentation;

const ROUGH_ARROW: u32 = 2512;
const WOOLEN_CAPE: u32 = 2584;
const SMALL_BACKPACK: u32 = 4498;

fn info() -> SurvivalItemInfo {
    SurvivalItemInfo {
        items: vec![
            SurvivalItemStats {
                item_id: ROUGH_ARROW,
                weight_grams: 20,
                clothing: None,
                backpack_capacity_grams: None,
                food: None,
            },
            SurvivalItemStats {
                item_id: WOOLEN_CAPE,
                weight_grams: 400,
                clothing: Some(SurvivalClothingStats {
                    warmth_decidegrees: 30,
                    wet_warmth_decidegrees: 15,
                    water_resistance_percent: 30,
                }),
                backpack_capacity_grams: None,
                food: None,
            },
            SurvivalItemStats {
                item_id: SMALL_BACKPACK,
                weight_grams: 500,
                clothing: None,
                backpack_capacity_grams: Some(8_000),
                food: None,
            },
        ],
    }
}

/// An item tooltip as `item_tooltip` builds it: a stat, the flavor text and the sell price.
fn tooltip() -> GameTooltip {
    GameTooltip::new(
        TooltipPresentation {
            title: "Woolen Cape".into(),
            lines: vec![
                TooltipLineState::colored("Item Level 2", TOOLTIP_DESCRIPTION_COLOR),
                TooltipLineState::new("Back"),
                TooltipLineState::new("Durability 40 / 40"),
                TooltipLineState::colored("\"Warm.\"", TOOLTIP_DESCRIPTION_COLOR),
                TooltipLineState::money("Sell Price:", 54),
            ],
            ..TooltipPresentation::hidden()
        },
        None,
    )
}

fn texts(tooltip: &GameTooltip) -> Vec<&str> {
    tooltip
        .content
        .lines
        .iter()
        .map(|line| line.left_text.as_str())
        .collect()
}

#[test]
fn every_item_is_asked_for_once_in_requests_the_server_answers() {
    let mut state = SurvivalItemsState::default();
    let first = state.requests_for([WOOLEN_CAPE, ROUGH_ARROW, 0, ROUGH_ARROW]);
    assert_eq!(
        first,
        vec![SurvivalItemInfoRequest {
            item_ids: vec![ROUGH_ARROW, WOOLEN_CAPE],
        }]
    );
    assert!(state.requests_for([ROUGH_ARROW, WOOLEN_CAPE]).is_empty());
    // An answer without an item (the server does not define it) asks nothing again.
    state.receive_info(SurvivalItemInfo { items: Vec::new() });
    assert!(state.requests_for([WOOLEN_CAPE]).is_empty());
    let many = state.requests_for(10_000..10_300);
    assert_eq!(
        many.iter()
            .map(|request| request.item_ids.len())
            .collect::<Vec<_>>(),
        vec![MAX_ITEMS_PER_REQUEST, 300 - MAX_ITEMS_PER_REQUEST]
    );
}

#[test]
fn item_tooltips_show_survival_stats_before_the_flavor_text_and_no_sell_price() {
    let mut state = SurvivalItemsState::default();
    state.receive_info(info());
    let cape = state.item_tooltip(WOOLEN_CAPE, 1, tooltip());
    assert_eq!(
        texts(&cape),
        [
            "Item Level 2",
            "Back",
            "Durability 40 / 40",
            "Weight: 0.4 kg",
            "Warmth: +3 °C (wet +1.5 °C)",
            "Water Resistance: 30%",
            "\"Warm.\"",
        ]
    );
    assert!(cape.content.lines.iter().all(|line| line.money.is_none()));
    let arrows = state.item_tooltip(ROUGH_ARROW, 20, tooltip());
    assert_eq!(texts(&arrows)[3], "Weight: 0.4 kg (0.02 kg each)");
    let pack = state.item_tooltip(SMALL_BACKPACK, 1, tooltip());
    assert_eq!(
        texts(&pack)[3..5],
        ["Weight: 0.5 kg", "Carry Capacity: +8 kg"]
    );
    // Before the server answered: no survival lines, still no vendor price.
    let unknown = SurvivalItemsState::default().item_tooltip(WOOLEN_CAPE, 1, tooltip());
    assert_eq!(
        texts(&unknown),
        ["Item Level 2", "Back", "Durability 40 / 40", "\"Warm.\""]
    );
    // An item without flavor text gets its survival lines last.
    let mut plain = tooltip();
    plain.content.lines.truncate(3);
    let plain = state.item_tooltip(ROUGH_ARROW, 1, plain);
    assert_eq!(texts(&plain)[3], "Weight: 0.02 kg");
}

#[test]
fn camp_crafting_a_repair_kit_has_a_green_use_line_only_on_its_item() {
    let state = SurvivalItemsState::default();
    let item = shared::protocol::SURVIVAL_CLOTHING_REPAIR_KIT;
    let expected = "Use: Repairs equipped cloth and leather armor.";
    let repair = state.item_tooltip(item, 1, tooltip());
    assert!(
        repair
            .content
            .lines
            .iter()
            .any(|line| { line.left_text == expected && line.left_color == GREEN_FONT_COLOR })
    );
    let other = state.item_tooltip(WOOLEN_CAPE, 1, tooltip());
    assert!(!texts(&other).contains(&expected));
}

#[test]
fn the_backpack_watches_the_carried_weight_in_its_load_state_colour() {
    let mut state = SurvivalItemsState::default();
    assert_eq!(state.backpack_load(), None);
    assert!(state.load_tooltip().is_none());
    for (load_state, color, name) in [
        (SurvivalLoadState::Light, TOOLTIP_WHITE, "Light"),
        (
            SurvivalLoadState::Burdened,
            TOOLTIP_DESCRIPTION_COLOR,
            "Burdened",
        ),
        (
            SurvivalLoadState::Overloaded,
            ORANGE_FONT_COLOR,
            "Overloaded",
        ),
        (SurvivalLoadState::OverLimit, RED_FONT_COLOR, "Overloaded"),
    ] {
        state.receive_load(SurvivalLoad {
            carried_grams: 31_460,
            capacity_grams: 23_000,
            state: load_state,
        });
        assert_eq!(
            state.backpack_load(),
            Some(BackpackLoad {
                text: "31.5 kg".into(),
                color,
                icon_fdid: LOAD_ICON,
            }),
            "{load_state:?}"
        );
        let tooltip = state.load_tooltip().unwrap();
        assert_eq!(tooltip.content.title, "Carried Weight");
        assert_eq!(tooltip.content.lines[0].left_text, "31.46 kg / 23 kg");
        assert_eq!(tooltip.content.lines[1].left_text, name);
        assert_eq!(tooltip.content.lines[1].left_color, color);
    }
    state.clear_load();
    assert_eq!(state.backpack_load(), None);
}

#[test]
fn a_food_tooltip_shows_what_eating_it_eases_as_its_use_line_before_the_flavor_text() {
    let mut items = SurvivalItemsState::default();
    let souffle = SurvivalItemStats {
        item_id: 9_000_003,
        weight_grams: 300,
        clothing: None,
        backpack_capacity_grams: None,
        food: Some(SurvivalFoodStats {
            hunger: 35,
            thirst: 6,
        }),
    };
    let jerky = SurvivalItemStats {
        item_id: 117,
        food: Some(SurvivalFoodStats {
            hunger: 20,
            thirst: 0,
        }),
        ..souffle
    };
    items.receive_info(SurvivalItemInfo {
        items: vec![souffle, jerky],
    });
    let shown = items.item_tooltip(9_000_003, 1, tooltip());
    let lines = &shown.content.lines;
    let at = lines
        .iter()
        .position(|line| line.left_text == "Use: Eases hunger by 35 and thirst by 6.")
        .expect("the Use: line");
    assert_eq!(lines[at].left_color, crate::item_tooltip::GREEN_FONT_COLOR);
    assert_eq!(
        lines[at + 1].left_text,
        "\"Warm.\"",
        "right before the flavor text"
    );
    let jerky = items.item_tooltip(117, 1, tooltip());
    assert!(texts(&jerky).contains(&"Use: Eases hunger by 20."));
    let arrow = items.item_tooltip(9_000_003 + 1, 1, tooltip());
    assert!(!texts(&arrow).iter().any(|text| text.starts_with("Use:")));
}
