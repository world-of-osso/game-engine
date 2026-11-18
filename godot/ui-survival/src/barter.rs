//! Survival barter (game-server `docs/specs/survival-mode.md` sections 15, 19): the
//! server's `SurvivalBarterState` fills the Retail MerchantFrame (stock, paging and
//! alternate-cost anchor, MerchantFrame.xml:72-81,127-185). The adjacent TradeFrame
//! confirms the two-sided exchange. No vendor request or copper price is involved.

use game_engine_ui_model::bag_data::{InventorySlot, stack_slot};
use game_engine_ui_model::item_catalog::item_catalog_entry;
use game_engine_ui_model::merchant_data::{MERCHANT_ITEMS_PER_PAGE, quality_color};
use game_engine_ui_model::merchant_frame_component::{
    ACTION_ITEM_PREFIX, MerchantCell, MerchantFrameState,
};
use game_engine_ui_model::trade::TradeRequest;
use game_engine_ui_model::trade_frame_component::BarterValues;
use shared::item_data::ItemDefinitionSource;
use shared::protocol::{
    ItemStack, SurvivalBarterAction, SurvivalBarterItem, SurvivalBarterState, SurvivalStockItem,
    TradeItemSnapshot, TradePartySnapshot, TradePhase, TradeSnapshot,
};

/// `ERR_TRADE_COMPLETE`.
pub const TRADE_COMPLETE: &str = "Trade complete.";

fn item_name_and_quality(item_id: u32) -> (String, u8) {
    item_catalog_entry(item_id).map_or_else(
        || (String::new(), 1),
        |entry| (entry.name.clone(), entry.quality),
    )
}

fn trade_item(item: &SurvivalBarterItem) -> TradeItemSnapshot {
    let (name, quality) = item_name_and_quality(item.item_id);
    TradeItemSnapshot {
        item_guid: item.item_guid,
        item_id: item.item_id,
        definition_source: ItemDefinitionSource::Retail,
        name,
        quality,
        stack_count: u32::from(item.count),
    }
}

fn party(name: &str, slots: &[Option<SurvivalBarterItem>], accepted: bool) -> TradePartySnapshot {
    TradePartySnapshot {
        name: name.to_string(),
        accepted,
        gold: 0,
        slots: slots
            .iter()
            .map(|slot| slot.as_ref().map(trade_item))
            .collect(),
    }
}

/// The barter as an open trade: the survivor's offer and the trader's side, whose
/// highlight is the trader accepting the balance.
pub fn trade_snapshot(state: &SurvivalBarterState, player_name: &str) -> TradeSnapshot {
    TradeSnapshot {
        phase: TradePhase::Open,
        player: party(player_name, &state.offered, false),
        other: party(&state.trader_name, &state.requested, state.trader_accepts),
    }
}

pub fn values(state: &SurvivalBarterState) -> BarterValues {
    BarterValues {
        offered: state.offered_value,
        requested: state.requested_value,
    }
}

/// The barter action of a TradeFrame request; money and accept-undo have none.
pub fn barter_action(request: &TradeRequest) -> Option<SurvivalBarterAction> {
    match request {
        TradeRequest::SetItem(item) => Some(SurvivalBarterAction::Offer {
            slot: item.slot,
            item_guid: item.item_guid,
            count: item.stack_count,
        }),
        TradeRequest::ClearItem(slot) => Some(SurvivalBarterAction::Withdraw { slot: *slot }),
        TradeRequest::Confirm => Some(SurvivalBarterAction::Confirm),
        TradeRequest::Cancel | TradeRequest::Decline => Some(SurvivalBarterAction::Close),
        TradeRequest::Initiate(_)
        | TradeRequest::Accept
        | TradeRequest::SetMoney(_)
        | TradeRequest::CancelAccept => None,
    }
}

pub fn page_count(state: &SurvivalBarterState) -> usize {
    state.stock.len().div_ceil(MERCHANT_ITEMS_PER_PAGE).max(1)
}

fn page_stock(state: &SurvivalBarterState, page: usize) -> &[SurvivalStockItem] {
    let start = (page * MERCHANT_ITEMS_PER_PAGE).min(state.stock.len());
    let end = (start + MERCHANT_ITEMS_PER_PAGE).min(state.stock.len());
    &state.stock[start..end]
}

pub fn stock_at(
    state: &SurvivalBarterState,
    page: usize,
    cell: usize,
) -> Option<&SurvivalStockItem> {
    page_stock(state, page).get(cell)
}

/// Retail `SetMerchantItem`: a catalog item, not a carried instance or a coin price.
pub fn tooltip_item(stock: &SurvivalStockItem) -> InventorySlot {
    stack_slot(&ItemStack {
        item_id: stock.item_id,
        item_guid: 0,
        definition_source: ItemDefinitionSource::Retail,
        count: 1,
        durability: None,
        soulbound: false,
        crafting_origin: None,
    })
}

pub fn stock_frame(state: &SurvivalBarterState, page: usize) -> MerchantFrameState {
    let pages = page_count(state);
    MerchantFrameState {
        visible: true,
        title: state.trader_name.clone(),
        barter: true,
        cells: page_stock(state, page)
            .iter()
            .enumerate()
            .map(stock_cell)
            .collect(),
        page_text: (pages > 1).then(|| format!("Page {} of {pages}", page + 1)),
        prev_enabled: page > 0,
        next_enabled: page + 1 < pages,
        ..MerchantFrameState::default()
    }
}

fn stock_cell((index, stock): (usize, &SurvivalStockItem)) -> MerchantCell {
    let item = tooltip_item(stock);
    let (_, quality) = item_name_and_quality(stock.item_id);
    MerchantCell {
        name: item.name,
        icon_fdid: item.icon_fdid,
        name_color: quality_color(quality),
        stock: Some(u32::from(stock.count)),
        barter_value: Some(stock.value),
        action: format!("{ACTION_ITEM_PREFIX}{index}"),
        ..MerchantCell::default()
    }
}

/// Ask for one item, or with Shift up to one stack as in the WP12 barter.
pub fn stock_request(stock: &SurvivalStockItem, stack: bool) -> SurvivalBarterAction {
    let count = if stack {
        let stack_size =
            item_catalog_entry(stock.item_id).map_or(1, |entry| entry.stackable.max(1));
        stock
            .count
            .min(u16::try_from(stack_size).unwrap_or(u16::MAX))
    } else {
        1
    };
    SurvivalBarterAction::Request {
        item_id: stock.item_id,
        count,
    }
}

#[cfg(test)]
mod tests {
    use shared::protocol::{SetTradeItem, SurvivalStockItem, SurvivalTrust, SurvivalTrustTier};

    use super::*;

    fn state() -> SurvivalBarterState {
        let bandages = SurvivalBarterItem {
            item_id: 1251,
            item_guid: 900,
            count: 4,
            value: 24,
        };
        let shot = SurvivalBarterItem {
            item_id: 2516,
            item_guid: 0,
            count: 22,
            value: 22,
        };
        SurvivalBarterState {
            npc: 31,
            trader_name: "Quartermaster Lewis".into(),
            trust: SurvivalTrust {
                settlement: "Sentinel Hill".into(),
                tier: SurvivalTrustTier::Neutral,
                points: 1,
                next_tier_at: Some(100),
            },
            tolerance_percent: 10,
            stock: vec![SurvivalStockItem {
                item_id: 2516,
                count: 78,
                value: 1,
            }],
            offered: vec![Some(bandages), None],
            requested: vec![Some(shot), None],
            offered_value: 24,
            requested_value: 22,
            trader_accepts: true,
            bag_values: Vec::new(),
        }
    }

    #[test]
    fn a_barter_is_an_open_trade_whose_trader_side_accepts_when_balanced() {
        crate::test_data();
        let snapshot = trade_snapshot(&state(), "Wrena");
        assert_eq!(snapshot.phase, TradePhase::Open);
        assert_eq!(snapshot.player.name, "Wrena");
        assert!(!snapshot.player.accepted);
        assert_eq!(snapshot.player.slots[0].as_ref().unwrap().item_guid, 900);
        assert_eq!(snapshot.other.name, "Quartermaster Lewis");
        assert!(snapshot.other.accepted, "the trader's highlight");
        assert_eq!(snapshot.other.slots[0].as_ref().unwrap().stack_count, 22);
        assert_eq!((snapshot.player.gold, snapshot.other.gold), (0, 0));
        assert_eq!(
            values(&state()),
            BarterValues {
                offered: 24,
                requested: 22
            }
        );
    }

    #[test]
    fn trade_frame_requests_and_stock_rows_become_barter_actions() {
        crate::test_data();
        let offer = TradeRequest::SetItem(SetTradeItem {
            slot: 1,
            item_guid: 901,
            stack_count: 3,
        });
        assert_eq!(
            barter_action(&offer),
            Some(SurvivalBarterAction::Offer {
                slot: 1,
                item_guid: 901,
                count: 3
            })
        );
        assert_eq!(
            barter_action(&TradeRequest::ClearItem(0)),
            Some(SurvivalBarterAction::Withdraw { slot: 0 })
        );
        assert_eq!(
            barter_action(&TradeRequest::Confirm),
            Some(SurvivalBarterAction::Confirm)
        );
        assert_eq!(
            barter_action(&TradeRequest::Cancel),
            Some(SurvivalBarterAction::Close)
        );
        assert_eq!(barter_action(&TradeRequest::SetMoney(5)), None, "no money");
    }

    #[test]
    fn the_second_merchant_page_selects_its_real_stock_row_and_shows_its_value() {
        crate::test_data();
        let mut state = state();
        state.stock.resize(10, state.stock[0]);
        state.stock.push(SurvivalStockItem {
            item_id: 1251,
            count: 4,
            value: 6,
        });
        let first = stock_frame(&state, 0);
        assert_eq!(first.cells.len(), 10);
        assert!(first.next_enabled);
        let second = stock_frame(&state, 1);
        assert_eq!(second.title, "Quartermaster Lewis");
        assert_eq!(second.page_text.as_deref(), Some("Page 2 of 2"));
        assert!(second.prev_enabled && !second.next_enabled);
        assert_eq!(second.cells.len(), 1);
        let cell = &second.cells[0];
        assert_eq!(cell.name, "Linen Bandage");
        assert_eq!(
            (cell.stock, cell.barter_value, cell.price),
            (Some(4), Some(6), 0)
        );
        let item = stock_at(&state, 1, 0).unwrap();
        assert_eq!(
            stock_request(item, false),
            SurvivalBarterAction::Request {
                item_id: 1251,
                count: 1
            }
        );
        assert_eq!(
            stock_request(item, true),
            SurvivalBarterAction::Request {
                item_id: 1251,
                count: 4
            }
        );
        assert!(stock_at(&state, 1, 1).is_none());
    }
}
