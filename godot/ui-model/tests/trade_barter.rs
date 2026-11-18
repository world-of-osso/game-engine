//! A survival barter in the Retail TradeFrame (game-server `docs/specs/survival-mode.md`
//! section 15): its values replace the money rows and the asked-for items click back; a
//! player trade keeps the money rows and its partner's slots never click.
use game_engine_ui_model::trade_frame_component::{
    ACTION_RECIPIENT_SLOT_PREFIX, BarterValues, MONEY_BOXES, TradeFrameState, TradeItemView,
    trade_frame_screen,
};
use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
use ui_toolkit::frame::{Dimension, WidgetData};
use ui_toolkit::layout_values::Val;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::text_measure::measure_text;

fn mount(state: TradeFrameState) -> FrameRegistry {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Forever);
    let mut context = SharedContext::new();
    context.insert(state);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(trade_frame_screen).sync(&context, &mut registry);
    registry
}

fn state(barter: Option<BarterValues>) -> TradeFrameState {
    let item = TradeItemView {
        name: "Light Shot".into(),
        ..Default::default()
    };
    TradeFrameState {
        visible: true,
        player_name: "Wrena".into(),
        recipient_name: "Quartermaster Lewis".into(),
        recipient_items: vec![Some(item)],
        barter,
        ..Default::default()
    }
}

fn text(registry: &FrameRegistry, name: &str) -> Option<String> {
    let frame = registry.get(registry.get_by_name(name)?)?;
    match frame.widget_data.as_ref()? {
        WidgetData::FontString(font) => Some(font.text.clone()),
        _ => None,
    }
}

fn onclick(registry: &FrameRegistry, name: &str) -> Option<String> {
    let frame = registry.get(registry.get_by_name(name)?)?;
    frame.onclick.clone().filter(|action| !action.is_empty())
}

#[test]
fn both_trade_names_draw_over_the_windows_chrome_and_fit_their_title_slots() {
    let balance = BarterValues {
        offered: 6,
        requested: 6,
    };
    for barter in [None, Some(balance)] {
        let registry = mount(state(barter));
        let find = |name| registry.get(registry.get_by_name(name).unwrap()).unwrap();
        let border = find("TradeFrameNineSlice");
        let ring = find("TradeFramePortraitRing");
        for (name, expected, left, width) in [
            ("TradeFramePlayerNameText", "Wrena", 65.0, 100.0),
            (
                "TradeFrameRecipientNameText",
                "Quartermaster Lewis",
                230.0,
                80.0,
            ),
        ] {
            let frame = find(name);
            assert_eq!(frame.strata, border.strata);
            assert!(frame.frame_level > border.frame_level && frame.frame_level > ring.frame_level);
            assert_eq!(frame.position.left, Val::Px(left));
            assert_eq!(frame.position.top, Val::Px(5.0));
            assert_eq!(frame.width, Dimension::Fixed(width));
            assert_eq!(frame.height, Dimension::Fixed(12.0));
            let Some(WidgetData::FontString(text)) = &frame.widget_data else {
                panic!("trade party name must be text")
            };
            assert_eq!(text.text, expected);
            let (rendered_width, _) = measure_text(expected, text.font, text.font_size).unwrap();
            assert!(
                rendered_width <= width,
                "{expected}: {rendered_width} px > {width} px"
            );
        }
    }
}

#[test]
fn a_player_trade_keeps_its_money_rows_and_partner_slots_that_do_not_click() {
    let registry = mount(state(None));
    assert!(registry.get_by_name(MONEY_BOXES.gold).is_some());
    assert!(registry.get_by_name("TradePlayerBarterValue").is_none());
    assert_eq!(onclick(&registry, "TradeRecipientItem1ItemButton"), None);
}

#[test]
fn a_barter_shows_both_values_and_its_asked_for_items_click_back() {
    let values = BarterValues {
        offered: 24,
        requested: 22,
    };
    let registry = mount(state(Some(values)));
    assert!(
        registry.get_by_name(MONEY_BOXES.gold).is_none(),
        "no money in a barter"
    );
    assert_eq!(
        text(&registry, "TradePlayerBarterValue").as_deref(),
        Some("Value: 24")
    );
    assert_eq!(
        text(&registry, "TradeRecipientBarterValue").as_deref(),
        Some("Value: 22")
    );
    assert_eq!(
        onclick(&registry, "TradeRecipientItem1ItemButton"),
        Some(format!("{ACTION_RECIPIENT_SLOT_PREFIX}0"))
    );
}
