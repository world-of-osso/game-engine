//! Native player trade host (docs/specs/trade-frame.md). The server's
//! `TradeStateUpdate` opens, fills and ends the authored TradeFrame; frame clicks, the
//! money entry, bag right-clicks, `/trade` and the unit menu only send requests.
use game_engine_session::SessionScreen;
use game_engine_ui_model::cursor_item::{CursorItem, CursorTarget};
use game_engine_ui_model::trade::{
    NativeTradeView, TradeRequest, TradeSession, money_texts, parse_money,
};
use game_engine_ui_model::trade_frame_component::{
    ACTION_RECIPIENT_SLOT_PREFIX, FRAME_NAME, MONEY_BOXES,
};
use godot::prelude::*;
use shared::components::Player;
use shared::protocol::{TradePartySnapshot, TradeStateUpdate};
use ui_toolkit::frame::WidgetData;
use ui_toolkit::layout_values::Val;

use crate::GameClient;
use crate::frame_error::{FrameError, SessionError};
use crate::ui::RegistryUi;

/// Enter in a money box (`MoneyInputFrame` `OnEnterPressed`).
pub(crate) const ACTION_MONEY_SUBMIT: &str = "trade_money_submit";
const MONEY_NAMES: [&str; 3] = [MONEY_BOXES.gold, MONEY_BOXES.silver, MONEY_BOXES.copper];

#[derive(Default)]
pub(crate) struct Trade {
    pub session: TradeSession,
    pub ui: Option<Gd<RegistryUi>>,
    /// The money boxes had focus last frame: losing it submits the amount.
    money_focused: bool,
    /// The last update's error and message (IPC `trade status`).
    pub last_error: Option<String>,
    pub last_message: Option<String>,
    /// IPC trade actions waiting for the server's next update, oldest first.
    pub ipc_replies: std::collections::VecDeque<crate::ipc::Reply>,
}

impl Trade {
    fn free_ui(&mut self) {
        if let Some(ui) = self.ui.take() {
            ui.free();
        }
        self.money_focused = false;
    }

    pub fn reset(&mut self) {
        self.session.reset();
        self.last_error = None;
        self.last_message = None;
        self.free_ui();
    }
}

/// Typed money box texts, `[gold, silver, copper]`, and whether one has focus.
fn read_money(ui: &Gd<RegistryUi>) -> Option<([String; 3], bool)> {
    let bound = ui.bind();
    let registry = bound.registry()?;
    let mut focused = false;
    let mut texts: [String; 3] = Default::default();
    for (text, name) in texts.iter_mut().zip(MONEY_NAMES) {
        let id = registry.get_by_name(name)?;
        focused |= registry.focused_frame == Some(id);
        if let Some(WidgetData::EditBox(edit)) = registry.get(id)?.widget_data.as_ref() {
            *text = edit.text.clone();
        }
    }
    Some((texts, focused))
}

fn place_barter_quote(ui: &mut RegistryUi, position: [f32; 2]) -> Result<(), String> {
    let registry = ui.registry().ok_or("Trade UI model missing")?;
    let existing = registry
        .get_by_name(FRAME_NAME)
        .and_then(|id| registry.get(id))
        .ok_or("TradeFrame missing")?
        .position;
    if [existing.left, existing.top] != position.map(Val::Px) {
        ui.set_window_position(FRAME_NAME, position)?;
    }
    Ok(())
}

impl GameClient {
    pub(crate) fn receive_trade(&mut self, update: TradeStateUpdate) -> Result<(), String> {
        self.trade.last_error = update.error.clone();
        self.trade.last_message = update.message.clone();
        let (error, message) = (update.error.clone(), update.message.clone());
        for text in self.trade.session.receive(update) {
            self.add_world_error(&text)?;
        }
        self.answer_trade_ipc(error, message);
        Ok(())
    }

    /// A TradeFrame request: a survival barter's goes to the trader instead.
    pub(crate) fn send_trade(&mut self, request: Option<TradeRequest>) -> Result<(), SessionError> {
        let Some(request) = request else {
            return Ok(());
        };
        if self.send_barter_trade_request(&request)? {
            return Ok(());
        }
        self.account.send_trade(request)
    }

    /// `UnitPopupTradeButtonMixin:OnClick` / `/trade`: `InitiateTrade(unit)`.
    pub(crate) fn initiate_trade(&mut self, name: String) -> Result<(), SessionError> {
        self.account.send_trade(TradeRequest::Initiate(name))
    }

    /// `/trade`: `InitiateTrade("target")` with the targeted player; without one,
    /// `ERR_NO_TARGET_OR_NAME`.
    pub(crate) fn trade_with_target(&mut self) -> Result<(), String> {
        let name = self
            .targeting_target()
            .and_then(|id| self.replica.unit(id))
            .and_then(|unit| unit.get::<Player>())
            .map(|player| player.name.clone());
        match name {
            Some(name) => self.initiate_trade(name).map_err(|error| error.0),
            None => self.add_world_error("No target or name specified."),
        }
    }

    /// A bag right-click while the window is open; `false` leaves it to the bags.
    pub(crate) fn offer_trade_item(&mut self, bag_action: &str) -> Result<bool, SessionError> {
        if !self.trade.session.window_open() {
            return Ok(false);
        }
        let request = self
            .trade
            .session
            .offer(bag_action, &self.merchant.session.inventory);
        self.send_trade(request)?;
        Ok(true)
    }

    pub(super) fn trade_input_owner(&self, owner: i64) -> bool {
        self.trade
            .ui
            .as_ref()
            .is_some_and(|ui| ui.instance_id().to_i64() == owner)
    }

    /// The shared cursor queue owns TradeFrame clicks, including returned barter requests.
    pub(super) fn trade_cursor_click(
        &mut self,
        action: &str,
        target: Option<CursorTarget>,
    ) -> Result<(), FrameError> {
        if let Some(slot) = action
            .strip_prefix(ACTION_RECIPIENT_SLOT_PREFIX)
            .and_then(|slot| slot.parse().ok())
        {
            return Ok(self.return_barter_item(slot)?);
        }
        // `ClickTradeButton` drops a carried item onto a player slot.
        if let Some(CursorTarget::TradeSlot(slot)) = target
            && !self.bags.cursor.item.is_empty()
        {
            return Ok(self.place_trade_item(slot)?);
        }
        let request = self.trade.session.click(action);
        Ok(self.send_trade(request)?)
    }

    /// Dropping onto the MerchantFrame background offers the carried cursor item.
    pub(super) fn offer_cursor_barter_item(&mut self) -> Result<(), SessionError> {
        let slot = self
            .survival_npcs
            .client
            .barter
            .as_ref()
            .and_then(|state| state.offered.iter().position(Option::is_none));
        match slot.and_then(|slot| u8::try_from(slot).ok()) {
            Some(slot) => self.place_trade_item(slot),
            None => Ok(()),
        }
    }

    /// The cursor item dropped on a trade slot; the cursor empties and the server's
    /// snapshot shows the offer.
    pub(super) fn place_trade_item(&mut self, slot: u8) -> Result<(), SessionError> {
        if self.survival_npcs.client.barter.is_some()
            && usize::from(slot) >= shared::protocol::BARTER_SLOTS
        {
            return Ok(());
        }
        let request = self.trade.session.place(
            usize::from(slot),
            &self.bags.cursor.item,
            &self.merchant.session.inventory,
        );
        if request.is_some() {
            self.bags.cursor.item = CursorItem::Empty;
        }
        self.send_trade(request)
    }

    /// Escape's `CloseAllWindows` hides TradeFrame; `TradeFrame_OnHide` cancels.
    pub(super) fn close_trade_window(&mut self) -> Result<bool, SessionError> {
        let request = self.trade.session.close();
        let closed = request.is_some();
        self.send_trade(request)?;
        Ok(closed)
    }

    pub(super) fn update_trade(&mut self) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::InWorld {
            self.trade.reset();
            return Ok(());
        }
        if !self.trade.session.window_open() {
            self.trade.free_ui();
            return Ok(());
        }
        if self.trade.ui.is_some()
            && self.game_menu_ui.is_none()
            && self.account.session.gameplay_input_allowed()
        {
            self.poll_trade_input()?;
        }
        if !self.trade.session.window_open() {
            self.trade.free_ui();
            return Ok(());
        }
        self.show_trade()?;
        Ok(())
    }

    fn show_trade(&mut self) -> Result<(), String> {
        let mut frame = self.trade.session.view();
        frame.barter = self.barter_values();
        let bartering = frame.barter.is_some();
        let view = NativeTradeView { frame };
        let scale = self.effective_ui_scale();
        if self.trade.ui.is_none() {
            let mut ui = RegistryUi::new_alloc();
            ui.set_name("TradeUI");
            self.base_mut().add_child(&ui);
            let shown = ui.bind_mut().show_trade(view.clone());
            if let Err(error) = shown {
                ui.free();
                return Err(error);
            }
            self.trade.ui = Some(ui);
        }
        let mut ui = self.trade.ui.clone().ok_or("Trade UI missing")?;
        let typed = read_money(&ui);
        ui.bind_mut().set_ui_scale(scale)?;
        ui.bind_mut().set_state(view)?;
        if bartering {
            // Retail NPC panel spacing; the quote moves with its stock browser.
            return place_barter_quote(&mut ui.bind_mut(), self.barter_quote_position());
        }
        // `PLAYER_TRADE_MONEY`: the entry shows the offer unless it is being typed.
        let shown = match typed {
            Some((texts, true)) => texts,
            _ => money_texts(self.trade.session.offered_money().unwrap_or(0)),
        };
        let current = read_money(&ui).map(|(texts, _)| texts);
        if current.as_ref() != Some(&shown) {
            for (name, text) in MONEY_NAMES.into_iter().zip(&shown) {
                ui.bind_mut().set_editbox_text(name, text)?;
            }
        }
        Ok(())
    }

    fn poll_trade_input(&mut self) -> Result<(), FrameError> {
        let Some(mut ui) = self.trade.ui.clone() else {
            return Ok(());
        };
        let error = ui.bind_mut().sync_input();
        if !error.is_empty() {
            return Err(error.to_string().into());
        }
        let bartering = self.barter_values().is_some();
        let (texts, focused) = match read_money(&ui) {
            Some(money) => money,
            None if bartering => (Default::default(), false),
            None => return Err("Trade money boxes missing".to_string().into()),
        };
        let blurred = self.trade.money_focused && !focused;
        self.trade.money_focused = focused;
        let mut submit = blurred;
        loop {
            let action = ui.bind_mut().pop_action().to_string();
            if action.is_empty() {
                break;
            }
            if action == ACTION_MONEY_SUBMIT {
                submit = true;
                continue;
            }
            let request = self.trade.session.click(&action);
            self.send_trade(request)?;
        }
        if submit && !bartering {
            self.submit_trade_money(texts)?;
        }
        Ok(())
    }

    /// `TradeFrame_UpdateMoney`: the typed amount becomes the offer when it changed;
    /// an amount that does not parse shows the current offer again.
    fn submit_trade_money(&mut self, texts: [String; 3]) -> Result<(), SessionError> {
        let [gold, silver, copper] = &texts;
        let Some(copper) = parse_money([gold, silver, copper]) else {
            return Ok(());
        };
        let request = self.trade.session.money(copper);
        self.send_trade(request)
    }
}

fn party_snapshot(party: &TradePartySnapshot) -> VarDictionary {
    let mut state = VarDictionary::new();
    state.set("name", party.name.as_str());
    state.set("accepted", party.accepted);
    state.set("gold", party.gold as i64);
    let mut slots = VarArray::new();
    for slot in &party.slots {
        let Some(item) = slot else {
            slots.push(&Variant::nil());
            continue;
        };
        let mut row = VarDictionary::new();
        row.set("guid", item.item_guid as i64);
        row.set("item_id", i64::from(item.item_id));
        row.set("name", item.name.as_str());
        row.set("count", i64::from(item.stack_count));
        slots.push(&row.to_variant());
    }
    state.set("slots", &slots);
    state
}

impl GameClient {
    pub(super) fn trade_snapshot(&self) -> VarDictionary {
        let session = &self.trade.session;
        let mut state = VarDictionary::new();
        state.set("window_open", session.window_open());
        // Other replicated players a trade can be started with, by name.
        let local = self.world.local_player_id();
        let mut players = VarDictionary::new();
        for unit in self.replica.units() {
            if let Some(player) = unit.get::<Player>()
                && Some(unit.server_id) != local
            {
                players.set(player.name.as_str(), unit.server_id as i64);
            }
        }
        state.set("players", &players);
        let Some(snapshot) = &session.snapshot else {
            return state;
        };
        state.set("phase", format!("{:?}", snapshot.phase).as_str());
        state.set("player", &party_snapshot(&snapshot.player));
        state.set("other", &party_snapshot(&snapshot.other));
        state
    }
}
