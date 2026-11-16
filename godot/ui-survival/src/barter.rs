//! Survival barter (game-server `docs/specs/survival-mode.md` sections 15, 19): the
//! server's `SurvivalBarterState` fills the Retail TradeFrame (the survivor's offer left,
//! what it asks the trader for right, the trader's accept highlight while the two values
//! balance) and the trader's stock opens in the LootFrame beside it. The TradeFrame's own
//! requests become barter actions ([`barter_action`]); a stock row asks for its item
//! ([`stock_request`]).

use game_engine_ui_model::item_catalog::item_catalog_entry;
use game_engine_ui_model::trade::TradeRequest;
use game_engine_ui_model::trade_frame_component::BarterValues;
use shared::item_data::ItemDefinitionSource;
use shared::protocol::{
    LootContent, LootResponse, LootSlot, SurvivalBarterAction, SurvivalBarterItem,
    SurvivalBarterState, TradeItemSnapshot, TradePartySnapshot, TradePhase, TradeSnapshot,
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

/// The trader's stock as LootFrame rows, one per item, in stock order.
pub fn stock_loot(state: &SurvivalBarterState) -> LootResponse {
    let slots = state
        .stock
        .iter()
        .enumerate()
        .map(|(slot, stocked)| {
            let (name, quality) = item_name_and_quality(stocked.item_id);
            LootSlot {
                slot: slot as u8,
                content: LootContent::Item {
                    item_id: stocked.item_id,
                    name,
                    quality,
                    count: u32::from(stocked.count),
                },
            }
        })
        .collect();
    LootResponse {
        corpse: state.npc,
        auto: false,
        slots,
    }
}

/// Ask for stock row `slot`: one item, or with `stack` as many as the stock has up to
/// one stack of it.
pub fn stock_request(
    state: &SurvivalBarterState,
    slot: u8,
    stack: bool,
) -> Option<SurvivalBarterAction> {
    let stocked = state.stock.get(usize::from(slot))?;
    let count = if stack {
        let stack_size =
            item_catalog_entry(stocked.item_id).map_or(1, |entry| entry.stackable.max(1));
        stocked
            .count
            .min(u16::try_from(stack_size).unwrap_or(u16::MAX))
    } else {
        1
    };
    Some(SurvivalBarterAction::Request {
        item_id: stocked.item_id,
        count,
    })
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
        let stock = stock_loot(&state());
        assert_eq!(stock.corpse, 31);
        assert!(matches!(
            stock.slots[0].content,
            LootContent::Item {
                item_id: 2516,
                count: 78,
                ..
            }
        ));
        assert_eq!(
            stock_request(&state(), 0, false),
            Some(SurvivalBarterAction::Request {
                item_id: 2516,
                count: 1
            })
        );
        assert_eq!(stock_request(&state(), 1, false), None);
    }
}
