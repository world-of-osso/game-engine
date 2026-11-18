//! Survival traders, mission givers, bot survivors and vehicles on the client (game-server
//! docs/specs/survival-mode.md sections 15, 16, 19; docs/specs/survival-npcs-client.md):
//!
//! - a survival NPC's dialog opens the QuestFrame greeting and its missions the QuestFrame
//!   pages; the frame's requests about them go out as survival requests
//!   ([`GameClient::send_npc_interaction`]);
//! - a barter fills the TradeFrame and the trader's stock the LootFrame;
//! - the vehicle the survivor rides shows the OverrideActionBar, its cargo the LootFrame,
//!   and a repair or taming the player cast bar.

use game_engine_session::SessionScreen;
use game_engine_ui_model::quest_runtime::NpcInteractionRequest;
use game_engine_ui_model::trade_frame_component::{FRAME_LEFT, FRAME_TOP, FRAME_W};
use game_engine_ui_survival::needs_hud_component::VehicleBarDock;
use game_engine_ui_survival::npc_client::{NpcLine, SurvivalLootWindow, SurvivalNpcClient};
use game_engine_ui_survival::npc_dialogs::{SurvivalNpcRequest, route};
use game_engine_ui_survival::sailing::{self, Sailing};
use game_engine_ui_survival::vehicle_bar::{bar_state, button_request};
use game_engine_ui_survival::vehicle_bar_component::{
    ACTION_BUTTON_PREFIX, ACTION_LEAVE, VehicleBarState,
};
use godot::prelude::*;
use shared::components::Player;
use shared::protocol::{
    SurvivalBarterAction, SurvivalBoatAction, SurvivalBoatError, SurvivalVehicleAction,
};

use crate::GameClient;
use crate::account::SurvivalNpcMessage;
use crate::frame_error::{FrameError, SessionError};
use crate::ui::RegistryUi;

fn boat_error(error: SurvivalBoatError) -> &'static str {
    match error {
        SurvivalBoatError::TooFar => "Out of reach.",
        SurvivalBoatError::NoAccess => "You don't have access to this ship.",
        SurvivalBoatError::Busy => "Someone is already using that.",
        SurvivalBoatError::MissingTools => "Requires a Blacksmith Hammer.",
        SurvivalBoatError::MissingMaterials => "Missing repair materials.",
        SurvivalBoatError::SkillTooLow => "Your Carpentry skill is too low.",
        SurvivalBoatError::BlockedWater => "The ship needs clear, deeper water.",
    }
}

/// The stock window stands right of the TradeFrame, its top level with the frame's.
const STOCK_ANCHOR: [f32; 2] = [FRAME_LEFT + FRAME_W + 12.0, FRAME_TOP];

#[derive(Default)]
pub(crate) struct SurvivalNpcs {
    pub(crate) client: SurvivalNpcClient,
    pub(crate) sailing: Sailing,
    bar_ui: Option<Gd<RegistryUi>>,
}

impl SurvivalNpcs {
    pub(crate) fn visit_uis(
        &mut self,
        visit: &mut impl FnMut(&mut Gd<RegistryUi>) -> Result<(), String>,
    ) -> Result<(), String> {
        match &mut self.bar_ui {
            Some(ui) => visit(ui),
            None => Ok(()),
        }
    }

    fn reset(&mut self) {
        if let Some(ui) = self.bar_ui.take() {
            ui.free();
        }
        self.client.reset();
        self.sailing = Sailing::default();
    }
}

impl GameClient {
    fn show_npc_line(&mut self, line: NpcLine) -> Result<(), String> {
        match line {
            NpcLine::Chat(text) => {
                game_engine_ui_model::chat_frame::add_system_line(&mut self.chat.model.log, &text);
                Ok(())
            }
            NpcLine::Error(text) => self.add_world_error(&text),
            NpcLine::Info(text) => self.add_world_info(&text),
        }
    }

    fn local_player_name(&self) -> String {
        self.world
            .local_player_id()
            .and_then(|id| self.replica.unit(id))
            .and_then(|unit| unit.get::<Player>())
            .map_or_else(String::new, |player| player.name.clone())
    }

    /// Invalid presentation data is logged, never replaced with an invented name.
    fn show_valid_npc_line(&mut self, line: Result<NpcLine, String>) -> Result<(), String> {
        match line {
            Ok(line) => self.show_npc_line(line),
            Err(error) => {
                godot_error!("{error}");
                Ok(())
            }
        }
    }

    pub(crate) fn receive_survival_npc(
        &mut self,
        message: SurvivalNpcMessage,
    ) -> Result<(), String> {
        use SurvivalNpcMessage as M;
        let client = &mut self.survival_npcs.client;
        let quests = &mut self.account.quests;
        match message {
            M::Dialog(dialog) => client.open_dialog(&dialog, quests),
            M::Result(result) => {
                let name = self.npc_name(result.npc);
                return self.show_valid_npc_line(SurvivalNpcClient::npc_line(&result, &name));
            }
            M::Closed(closed) => client.close_dialog(closed.npc, quests),
            M::Barter(state) => self.open_barter(state),
            M::BarterFailed(failed) => return self.add_world_error(failed.error.message()),
            M::BarterClosed(closed) => {
                client.receive_barter(None);
                self.trade.session.reset();
                if closed.traded {
                    return self.add_world_info(game_engine_ui_survival::barter::TRADE_COMPLETE);
                }
            }
            M::Mission(detail) => {
                let name = self.npc_name(detail.npc);
                let client = &mut self.survival_npcs.client;
                client.show_mission(&detail, name, &mut self.account.quests);
            }
            M::MissionLog(log) => client.receive_log(&log, quests),
            M::MissionResult(result) => {
                client.mission_finished(&result, quests);
                let line = client.mission_line(&result);
                return self.show_npc_line(line);
            }
            M::RescueAlert(alert) => match client.rescue_alert(&alert) {
                Ok(lines) => {
                    for line in lines {
                        self.show_npc_line(line)?;
                    }
                }
                Err(error) => {
                    godot_error!("{error}");
                }
            },
            M::RescueEnded(ended) => {
                let line = client.rescue_ended(&ended);
                return self.show_valid_npc_line(line);
            }
            M::Vehicle(state) => client.receive_vehicle(Some(state)),
            M::VehicleGone(_) => client.receive_vehicle(None),
            M::Cargo(cargo) => {
                if let Some(line) = client.receive_cargo(cargo) {
                    return self.show_npc_line(line);
                }
            }
            M::VehicleFailed(failed) => return self.add_world_error(failed.error.message()),
            M::VehicleWork(progress) => client.receive_work(progress),
            M::Helm(helm) => self.survival_npcs.sailing.receive_helm(helm),
            M::BoatRepair(progress) => self.survival_npcs.sailing.receive_repair(progress),
            M::BoatError(error) => return self.add_world_error(boat_error(error)),
        }
        Ok(())
    }

    /// A barter opened or changed: the TradeFrame shows it (choosing Barter closed the
    /// greeting, as a Retail vendor option closes the GossipFrame).
    fn open_barter(&mut self, state: shared::protocol::SurvivalBarterState) {
        let player = self.local_player_name();
        let snapshot = game_engine_ui_survival::barter::trade_snapshot(&state, &player);
        let client = &mut self.survival_npcs.client;
        if client.dialog_npc == Some(state.npc) {
            client.close_dialog(state.npc, &mut self.account.quests);
        }
        client.receive_barter(Some(state));
        self.trade.session.snapshot = Some(snapshot);
    }

    /// A QuestFrame, quest log or tracker request: a survival dialog's, mission's or
    /// option's goes out as its survival request, any other as the quest request.
    pub(crate) fn send_npc_interaction(
        &mut self,
        request: NpcInteractionRequest,
    ) -> Result<(), SessionError> {
        let page = self
            .account
            .quests
            .dialog
            .as_ref()
            .map(|dialog| &dialog.page);
        let routed = route(&request, self.survival_npcs.client.dialog_npc, page);
        match routed {
            None => self.account.send_quest_request(request),
            Some(SurvivalNpcRequest::Choose(choose)) => {
                self.account.send_survival_npc_choose(choose)
            }
            Some(SurvivalNpcRequest::Mission(mission)) => {
                self.account.send_survival_mission(mission)
            }
            Some(SurvivalNpcRequest::Abandon(abandon)) => {
                self.account.send_survival_mission_abandon(abandon)
            }
            Some(SurvivalNpcRequest::Closed) => {
                self.survival_npcs
                    .client
                    .dialog_closed(&self.account.quests);
                Ok(())
            }
        }
    }

    /// The barter's TradeFrame request, while a barter is open; `false` leaves it to the
    /// player trade.
    pub(crate) fn send_barter_trade_request(
        &mut self,
        request: &game_engine_ui_model::trade::TradeRequest,
    ) -> Result<bool, SessionError> {
        let Some(npc) = self
            .survival_npcs
            .client
            .barter
            .as_ref()
            .map(|state| state.npc)
        else {
            return Ok(false);
        };
        if let Some(action) = game_engine_ui_survival::barter::barter_action(request) {
            self.account.send_survival_barter(npc, action)?;
        }
        Ok(true)
    }

    /// A barter's asked-for item clicked back (`trade_recipient_slot:<n>`).
    pub(crate) fn return_barter_item(&mut self, slot: u8) -> Result<(), SessionError> {
        let Some(npc) = self
            .survival_npcs
            .client
            .barter
            .as_ref()
            .map(|state| state.npc)
        else {
            return Ok(());
        };
        self.account
            .send_survival_barter(npc, SurvivalBarterAction::Return { slot })
    }

    /// The barter's values for the TradeFrame, while one is open.
    pub(crate) fn barter_values(
        &self,
    ) -> Option<game_engine_ui_model::trade_frame_component::BarterValues> {
        let barter = self.survival_npcs.client.barter.as_ref()?;
        Some(game_engine_ui_survival::barter::values(barter))
    }

    /// A LootFrame click on a trader's stock or a vehicle's cargo; `false` for a corpse or
    /// container. A stock row asks for one item (with Shift a stack), a cargo row comes
    /// back whole; closing ends the barter or closes the cargo.
    pub(crate) fn survival_loot_action(
        &mut self,
        window: SurvivalLootWindow,
        action: Option<game_engine_ui_model::loot_frame_data::LootFrameAction>,
        shift: bool,
    ) -> Result<(), SessionError> {
        use game_engine_ui_model::loot_frame_data::LootFrameAction as A;
        match (window, action) {
            (SurvivalLootWindow::Stock(npc), Some(A::Take { slot })) => {
                let barter = self.survival_npcs.client.barter.as_ref();
                let request = barter.and_then(|state| {
                    game_engine_ui_survival::barter::stock_request(state, slot, shift)
                });
                match request {
                    Some(action) => self.account.send_survival_barter(npc, action),
                    None => Ok(()),
                }
            }
            (SurvivalLootWindow::Stock(npc), Some(A::Release)) => self
                .account
                .send_survival_barter(npc, SurvivalBarterAction::Close),
            (SurvivalLootWindow::Cargo(vehicle), Some(A::Take { slot })) => {
                let count = self
                    .survival_npcs
                    .client
                    .cargo
                    .as_ref()
                    .and_then(|cargo| cargo.items.iter().find(|item| item.slot == slot))
                    .map_or(0, |item| item.count);
                let take = SurvivalVehicleAction::TakeCargo { slot, count };
                self.account.send_survival_vehicle(vehicle, take)
            }
            (SurvivalLootWindow::Cargo(vehicle), Some(A::Release)) => {
                self.survival_npcs.client.close_cargo();
                self.account
                    .send_survival_vehicle(vehicle, SurvivalVehicleAction::CloseCargo)
            }
            (_, None) => Ok(()),
        }
    }

    /// A bag right-click while the cargo is open stores the stack; `false` leaves it to
    /// the bags.
    pub(crate) fn store_cargo_item(&mut self, bag_action: &str) -> Result<bool, SessionError> {
        let Some(vehicle) = self
            .survival_npcs
            .client
            .cargo
            .as_ref()
            .map(|cargo| cargo.vehicle)
        else {
            return Ok(false);
        };
        let slot = game_engine_ui_model::bag_frame_component::parse_bag_slot_action(bag_action);
        let item = slot
            .and_then(|(bag, slot)| self.merchant.session.inventory.slot(bag, slot))
            .filter(|item| !item.is_empty());
        let Some(item) = item else {
            return Ok(false);
        };
        let store = SurvivalVehicleAction::StoreCargo {
            item_guid: item.item_guid,
            count: u16::try_from(item.count).unwrap_or(u16::MAX),
        };
        self.account.send_survival_vehicle(vehicle, store)?;
        Ok(true)
    }

    /// The stock or cargo in the LootFrame, reopened only when its rows change.
    fn sync_survival_loot(&mut self) {
        let wanted = self.survival_npcs.client.loot_window();
        let shown = self.loot.survival_window;
        match wanted {
            Some((window, rows)) => {
                let same = shown == Some(window)
                    && self.loot.state.corpse == Some(rows.corpse)
                    && self.loot.state.slots == rows.slots;
                if !same {
                    let anchor =
                        matches!(window, SurvivalLootWindow::Stock(_)).then_some(STOCK_ANCHOR);
                    self.loot.open_survival_window(window, rows, anchor);
                }
            }
            None => {
                if let Some(window) = shown {
                    self.loot.state.close(window.id());
                    self.loot.survival_window = None;
                }
            }
        }
    }

    /// Whether the survivor rides its vehicle: the OverrideActionBar replaces the main
    /// action bar (Retail `LE_ACTIONBAR_STATE_OVERRIDE`).
    pub(crate) fn riding_survival_vehicle(&self) -> bool {
        self.survival_npcs.sailing.helm.is_some()
            || self
                .survival_npcs
                .client
                .vehicle
                .as_ref()
                .is_some_and(|state| state.mounted)
    }

    /// Per frame in world: the vehicle bar, its clicks, and the stock or cargo window.
    pub(crate) fn update_survival_npcs(&mut self) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::InWorld {
            self.survival_npcs.reset();
            return Ok(());
        }
        self.survival_npcs
            .client
            .dialog_closed(&self.account.quests);
        self.sync_survival_loot();
        let bar = self
            .survival_npcs
            .sailing
            .helm
            .map(sailing::vehicle_bar)
            .or_else(|| self.survival_npcs.client.vehicle.as_ref().map(bar_state))
            .unwrap_or_default();
        let docked = VehicleBarDock(bar.visible);
        self.sync_vehicle_bar(bar)?;
        self.dock_survival_hud(docked)?;
        let interactive =
            self.game_menu_ui.is_none() && self.account.session.gameplay_input_allowed();
        if interactive {
            self.poll_vehicle_bar()?;
        }
        Ok(())
    }

    /// The needs HUD and the conditions row over it stand above the vehicle bar while it
    /// shows (unchanged docks do not resync).
    fn dock_survival_hud(&mut self, dock: VehicleBarDock) -> Result<(), String> {
        let uis = [
            self.survival_hud.ui.as_mut(),
            self.survival_health.ui.as_mut(),
        ];
        for ui in uis.into_iter().flatten() {
            ui.bind_mut().set_state(dock)?;
        }
        Ok(())
    }

    fn sync_vehicle_bar(&mut self, bar: VehicleBarState) -> Result<(), String> {
        if !bar.visible && self.survival_npcs.bar_ui.is_none() {
            return Ok(());
        }
        for fdid in game_engine_ui_survival::vehicle_bar::art_fdids(&bar) {
            self.drawable_fdid(fdid);
        }
        if self.survival_npcs.bar_ui.is_none() {
            let scale = self.effective_ui_scale();
            let mut ui = RegistryUi::new_alloc();
            ui.set_name("SurvivalVehicleBar");
            // The main action bar's layer: it stands in for that bar.
            ui.bind_mut().set_canvas_layer_base(2);
            self.base_mut().add_child(&ui);
            let shown = {
                let mut host = ui.bind_mut();
                host.set_ui_scale(scale)
                    .and_then(|()| host.show_survival_vehicle_bar(bar.clone()))
            };
            if let Err(error) = shown {
                ui.free();
                return Err(error);
            }
            self.survival_npcs.bar_ui = Some(ui);
        }
        let ui = self
            .survival_npcs
            .bar_ui
            .as_mut()
            .ok_or("vehicle bar missing")?;
        ui.bind_mut().update_survival_vehicle_bar(bar)
    }

    /// `ACTIONBUTTON{index + 1}` while riding: the vehicle bar's button (`false` when not
    /// riding, so the main bar's binding acts).
    pub(crate) fn press_vehicle_button(&mut self, index: usize) -> Result<bool, SessionError> {
        if let Some(boat) = self.survival_npcs.sailing.helm.and_then(|helm| helm.boat) {
            if let Some(action) = sailing::button(index) {
                self.account.send_survival_boat(boat, action)?;
            }
            return Ok(true);
        }
        let Some(state) = self
            .survival_npcs
            .client
            .vehicle
            .as_ref()
            .filter(|state| state.mounted)
        else {
            return Ok(false);
        };
        if let Some(request) = button_request(state.kind, index) {
            self.account.send_survival_vehicle(state.vehicle, request)?;
        }
        Ok(true)
    }

    fn poll_vehicle_bar(&mut self) -> Result<(), FrameError> {
        let Some(mut ui) = self.survival_npcs.bar_ui.clone() else {
            return Ok(());
        };
        let boat = self.survival_npcs.sailing.helm.and_then(|helm| helm.boat);
        let vehicle = self.survival_npcs.client.vehicle.clone();
        loop {
            let action = ui.bind_mut().pop_action().to_string();
            if action.is_empty() {
                return Ok(());
            }
            let leave = action == ACTION_LEAVE;
            let index = action
                .strip_prefix(ACTION_BUTTON_PREFIX)
                .and_then(|index| index.parse().ok());
            if let Some(boat) = boat {
                if let Some(request) = if leave {
                    Some(SurvivalBoatAction::Leave)
                } else {
                    index.and_then(sailing::button)
                } {
                    self.account.send_survival_boat(boat, request)?;
                }
            } else if let Some(state) = &vehicle {
                if let Some(request) = if leave {
                    Some(SurvivalVehicleAction::Dismount)
                } else {
                    index.and_then(|index| button_request(state.kind, index))
                } {
                    self.account.send_survival_vehicle(state.vehicle, request)?;
                }
            }
        }
    }
}
