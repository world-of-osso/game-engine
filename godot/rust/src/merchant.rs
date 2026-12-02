//! NPC interaction and the vendor frame, ported from the Bevy client's
//! `rendering/ui/target.rs` (`right_click_interact`), `rendering/ui/wow_cursor.rs`,
//! `networking/merchant.rs` and `scenes/merchant_frame`: right-clicking a unit targets
//! it and, within interact range, sends `InteractNpc`; the server's vendor list opens the
//! shared MerchantFrame with the backpack; frame and bag clicks become vendor requests;
//! Escape, the close button or the server's `InteractionClosed` close it.

use game_engine_core::input_bindings_data::{BindingMouseButton, InputState};
use game_engine_network::replica::Unit;
use game_engine_session::SessionScreen;
use game_engine_ui_model::cursor_item::CursorTarget;
use game_engine_ui_model::merchant::{
    Click, MerchantEffect, MerchantSession, SplitKey, click_sound,
};
use game_engine_ui_model::merchant_data::MerchantTab;
use game_engine_ui_model::merchant_frame_component::{
    ACTION_CLOSE, ACTION_FRAME, ACTION_ITEM_PREFIX, ACTION_PAGE_NEXT, ACTION_PAGE_PREV, FRAME_NAME,
    LIFECYCLE_SOUNDS, MerchantFrameState,
};
use game_engine_ui_model::wow_cursor_data::{ActiveWowCursor, NpcCursorView, npc_cursor};
use game_engine_ui_survival::barter;
use godot::classes::{ImageTexture, Input};
use godot::global::Key;
use godot::prelude::*;
use shared::components::{Health, Npc};
use shared::protocol::{
    GAMEOBJECT_TYPE_CHAIR, GAMEOBJECT_TYPE_GUILD_BANK, GAMEOBJECT_TYPE_MAILBOX, GameObjectInfo,
    GatherableResource, InteractionKind, NpcFlags, NpcRole, SurvivalFurniture,
};
use ui_toolkit::lifecycle::VisibilityEdge;

use crate::GameClient;
use crate::account::NpcMessage;
use crate::faction_reaction::{Reaction, reaction};
use crate::frame_error::{FrameError, SessionError, report_once};
use crate::game_objects::{game_object_info_cursor, game_object_use_request};
use crate::replicated::{UnitFields, is_unit};
use crate::ui::{MerchantStates, RegistryUi};
use crate::unit_pick::WorldPointerHit;
use crate::world_map::WindowDrag;

/// Bevy `INTERACT_RANGE`: non-banker right-click interaction limit, in yards.
const INTERACT_RANGE: f32 = 5.0;
const MERCHANT_UI: &str = "MerchantUI";

fn is_usable_scenery(unit: Unit<'_>) -> bool {
    unit.has::<GatherableResource>() || unit.has::<SurvivalFurniture>()
}

#[derive(Default)]
pub(crate) struct Merchant {
    pub(crate) session: MerchantSession,
    pub(super) ui: Option<Gd<RegistryUi>>,
    pub(super) position: Option<[f32; 2]>,
    pub(super) position_character: Option<u64>,
    pub(super) drag: Option<WindowDrag>,
    /// Shown last frame: `OnShow` / `OnHide` play their sounds on a change.
    visibility: VisibilityEdge,
    /// Item icon FDIDs already looked up in local CASC.
    cached_icons: std::collections::HashSet<u32>,
    /// The bags took the item catalog's data once it loaded.
    item_data_resolved: bool,
    cursor: Option<ActiveWowCursor>,
    /// Loaded cursor art; `None` caches a kind whose art failed to load.
    cursor_textures: Vec<(ActiveWowCursor, Option<Gd<ImageTexture>>)>,
    /// Test hook: every cursor kind reads this FDID instead of its Retail art.
    cursor_fdid_override: Option<u32>,
}

impl Merchant {
    pub(crate) fn override_cursor_fdid(&mut self, fdid: u32) {
        self.cursor_fdid_override = Some(fdid);
        self.cursor_textures.clear();
        self.cursor = None;
    }

    pub(crate) fn visit_uis(
        &mut self,
        visit: &mut impl FnMut(&mut Gd<RegistryUi>) -> Result<(), String>,
    ) -> Result<(), String> {
        if let Some(ui) = &mut self.ui {
            visit(ui)?;
        }
        Ok(())
    }

    fn free_ui(&mut self) {
        if let Some(ui) = self.ui.take() {
            ui.free();
        }
        self.position = None;
        self.position_character = None;
        self.drag = None;
    }
}

const INTERACTION_FLAGS: u64 = NpcFlags::GOSSIP
    | NpcFlags::QUESTGIVER
    | NpcFlags::TRAINER
    | NpcFlags::TRAINER_CLASS
    | NpcFlags::TRAINER_PROFESSION
    | NpcFlags::VENDOR
    | NpcFlags::VENDOR_AMMO
    | NpcFlags::VENDOR_FOOD
    | NpcFlags::VENDOR_POISON
    | NpcFlags::VENDOR_REAGENT
    | NpcFlags::REPAIR
    | NpcFlags::FLIGHTMASTER
    | NpcFlags::INNKEEPER
    | NpcFlags::BANKER
    | NpcFlags::PETITIONER
    | NpcFlags::TABARD_DESIGNER
    | NpcFlags::BATTLEMASTER
    | NpcFlags::AUCTIONEER
    | NpcFlags::STABLEMASTER
    | NpcFlags::GUILD_BANKER
    | NpcFlags::MAILBOX
    | NpcFlags::TRANSMOGRIFIER
    | NpcFlags::TRADING_POST;

fn interaction_precedes_attack(flags: NpcFlags, reaction: Reaction) -> bool {
    reaction != Reaction::Hostile && flags.contains(INTERACTION_FLAGS)
}

/// What a right-click on a unit does (Bevy `interact_with_clicked_npc` / `npc_right_click`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RightClick {
    /// Target it only: a player, a corpse, or a non-banker NPC out of range.
    Target,
    /// Target it and send `InteractNpc`.
    Interact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorldInteraction {
    Use,
    UseOrAttack,
}

pub(crate) fn right_click(is_npc: bool, dead: bool, distance: f32, flags: NpcFlags) -> RightClick {
    if !is_npc || dead {
        return RightClick::Target;
    }
    // Bankers must reach server validation so an out-of-range attempt shows ERR_USE_TOO_FAR.
    let can_attempt = flags.contains(NpcFlags::BANKER) || distance <= INTERACT_RANGE;
    if can_attempt {
        RightClick::Interact
    } else {
        RightClick::Target
    }
}

impl GameClient {
    pub(crate) fn merchant_is_open(&self) -> bool {
        self.survival_npcs.client.barter.is_some() || self.merchant.session.is_open()
    }

    pub(crate) fn merchant_portrait_npc(&self) -> Option<u64> {
        self.survival_npcs
            .client
            .barter
            .as_ref()
            .map(|state| state.npc)
            .or_else(|| self.merchant.session.portrait_unit())
    }

    pub(super) fn merchant_frame_state(&self) -> MerchantFrameState {
        let client = &self.survival_npcs.client;
        match &client.barter {
            Some(stock) => barter::stock_frame(stock, client.barter_page),
            None => self.merchant.session.frame_state(),
        }
    }

    pub(super) fn merchant_frame_control(
        &self,
        name: &str,
    ) -> Result<Gd<godot::classes::Control>, String> {
        let ui = self
            .merchant
            .ui
            .as_ref()
            .ok_or_else(|| format!("MerchantUI is missing while resolving control '{name}'"))?;
        ui.bind()
            .frame_control(name)
            .ok_or_else(|| format!("MerchantUI control '{name}' is missing"))
    }

    pub(super) fn receive_npc_message(&mut self, message: NpcMessage) -> Result<(), String> {
        if let NpcMessage::Closed(npc) = &message {
            if self
                .trading_post
                .view
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.npc_net_id == Some(*npc))
            {
                self.close_trading_post();
            }
            self.auction_interaction_closed(*npc);
            self.mailbox.close_for(*npc);
        }
        if let NpcMessage::Opened(opened) = &message {
            if opened.kind == InteractionKind::Role(NpcRole::TradingPost) {
                return self.open_trading_post();
            }
            if opened.kind == InteractionKind::Role(NpcRole::Mailbox) {
                self.open_mailbox(opened.npc);
                return Ok(());
            }
            self.mailbox.session.close();
        }
        self.apply_npc_message(message)
    }

    fn apply_npc_message(&mut self, message: NpcMessage) -> Result<(), String> {
        let session = &mut self.merchant.session;
        match message {
            NpcMessage::Opened(opened) => match opened.kind {
                InteractionKind::Role(NpcRole::FlightMaster) => {
                    session.close();
                }
                InteractionKind::Role(NpcRole::Trainer | NpcRole::Transmogrifier) => {
                    session.close();
                }
                // The vendor list follows the vendor role (`VendorInventory`).
                InteractionKind::Role(NpcRole::Vendor) => {
                    self.auction_interaction_closed_any();
                }
                InteractionKind::Role(NpcRole::AuctionHouse) => {
                    session.close();
                    self.auction.session.open(opened.npc);
                }
                InteractionKind::Gossip(menu) => self.show_auction_gossip(opened.npc, menu)?,
                other => {
                    godot_warn!("NPC frame {other:?} is not converted to Godot yet");
                }
            },
            NpcMessage::Closed(npc) => session.receive_interaction_closed(npc),
            NpcMessage::Vendor(inventory) => {
                let name = self
                    .replica
                    .unit(inventory.npc)
                    .and_then(|unit| unit.get::<Npc>())
                    .map(|npc| npc.name.clone())
                    .unwrap_or_default();
                session.receive_inventory(inventory, name);
            }
            NpcMessage::Buyback(list) => session.receive_buyback(list),
            NpcMessage::Inventory(snapshot) => {
                session.receive_inventory_snapshot(&snapshot);
                self.account.survival_bases.clear_placement_check();
            }
            NpcMessage::Equipment(snapshot) => {
                session.inventory.apply_equipment_snapshot(&snapshot)
            }
            NpcMessage::InventoryChanged(delta) => {
                session.receive_inventory_delta(&delta);
                self.account.survival_bases.clear_placement_check();
            }
            NpcMessage::RepairCost(cost) => session.repair_cost = cost,
            NpcMessage::InteractionError(failed) => {
                self.mailbox.close_for(failed.npc);
                self.add_world_error(failed.error.message())?;
            }
            NpcMessage::Error(error) => self.add_world_error(&error)?,
        }
        Ok(())
    }

    /// Per frame, after the shared window input poll (`update_bags`).
    pub(super) fn update_merchant(&mut self) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::InWorld {
            self.merchant.visibility.reset();
            self.merchant.session.merchant.close();
            self.merchant.session.split = None;
            self.merchant.free_ui();
            self.set_world_cursor(None);
            return Ok(());
        }
        let open = self.merchant_is_open();
        let kit = self.merchant.visibility.observe(open, &LIFECYCLE_SOUNDS);
        self.play_ui_lifecycle_sound(kit)?;
        Ok(self.sync_merchant_ui()?)
    }

    /// Both buttons act on the same topmost hit. Right-clicking a nameplate uses
    /// its owning unit; healer rings remain left-click selection surfaces.
    pub(crate) fn apply_world_pointer_click(
        &mut self,
        hit: WorldPointerHit,
        cursor: Option<ActiveWowCursor>,
    ) -> Result<(), FrameError> {
        if self.game_menu_ui.is_some() || !self.account.session.gameplay_input_allowed() {
            return Ok(());
        }
        let left = self
            .physical_input
            .mouse_just_pressed(BindingMouseButton::Left);
        let right = self
            .physical_input
            .mouse_just_pressed(BindingMouseButton::Right);
        if !left && !right {
            return Ok(());
        }
        let model = matches!(hit, WorldPointerHit::Model(_));
        let right_interact = right && (model || matches!(hit, WorldPointerHit::Nameplate(_)));
        let id = hit.id();
        if (left || right_interact) && self.replica.unit(id).is_some_and(is_unit) {
            self.set_target(Some(id));
        }
        if right_interact {
            return self.interact_unit(id);
        }
        if !model {
            return Ok(());
        }
        let advertises_use = cursor.is_some_and(ActiveWowCursor::advertises_world_interaction);
        if advertises_use && self.client_options.hud.interact_on_left_click {
            self.interact_world_entity(id, WorldInteraction::Use)?;
        }
        Ok(())
    }

    /// `InteractUnit`: use a game object, else loot, attack or talk to a unit.
    pub(crate) fn interact_unit(&mut self, unit: u64) -> Result<(), FrameError> {
        self.interact_world_entity(unit, WorldInteraction::UseOrAttack)
    }

    fn interact_world_entity(
        &mut self,
        unit: u64,
        interaction: WorldInteraction,
    ) -> Result<(), FrameError> {
        if self.interact_spirit_healer(unit) {
            return Ok(());
        }
        if self.use_game_object(unit)? || self.send_corpse_loot(unit)? {
            return Ok(());
        }
        if self.start_clicked_wild_pet(unit)? {
            return Ok(());
        }
        // Non-hostile NPC services take priority over yellow-neutral creature combat.
        if self.unit_interaction_has_priority(unit)? {
            self.stop_auto_attack()?;
            if self.unit_right_click(unit) == RightClick::Interact {
                self.account.send_interact(unit)?;
            }
            return Ok(());
        }
        // Interacting with an attackable unit attacks it (`CMSG_ATTACK_SWING`).
        if self.can_auto_attack(unit) {
            if interaction == WorldInteraction::UseOrAttack {
                self.start_auto_attack(unit)?;
            }
        } else if self.unit_right_click(unit) == RightClick::Interact {
            self.account.send_interact(unit)?;
        }
        Ok(())
    }

    fn use_game_object(&mut self, id: u64) -> Result<bool, FrameError> {
        // Scenery and trees use the same request but have their own replicated data.
        if self.survival_wood.is_tree(id) || self.replica.unit(id).is_some_and(is_usable_scenery) {
            self.account.send_use_game_object(id)?;
            return Ok(true);
        }
        let Some(info) = self
            .replica
            .unit(id)
            .and_then(|unit| unit.get::<GameObjectInfo>())
        else {
            return Ok(false);
        };
        let Some(request) =
            game_object_use_request(id, info).filter(|_| self.game_objects.contains(id))
        else {
            return Ok(false);
        };
        let go_type = info.go_type;
        match go_type {
            GAMEOBJECT_TYPE_GUILD_BANK => self.use_guild_vault(id),
            GAMEOBJECT_TYPE_MAILBOX => self.use_mailbox(id),
            GAMEOBJECT_TYPE_CHAIR => self.use_chair(id),
            _ if self.use_survival_station(id) => Ok(true),
            _ => {
                self.account.send_use_game_object(request.object)?;
                Ok(true)
            }
        }
    }

    fn unit_interaction_has_priority(&mut self, id: u64) -> Result<bool, String> {
        let Some(unit) = self.replica.unit(id) else {
            return Ok(false);
        };
        if !unit.has::<Npc>() {
            return Ok(false);
        }
        let flags = NpcFlags(unit.npc_flags().unwrap_or(0));
        let npc_template = unit.faction_template();
        let player_template = self
            .world
            .local_player_id()
            .and_then(|player| self.replica.unit(player)?.faction_template());
        let templates = self.nameplates.templates(&self.data_root)?;
        let npc = npc_template.and_then(|id| templates.get(&id));
        let player = player_template.and_then(|id| templates.get(&id));
        let disposition = reaction(npc, player).min(reaction(player, npc));
        Ok(interaction_precedes_attack(flags, disposition))
    }

    fn unit_right_click(&self, id: u64) -> RightClick {
        let Some(unit) = self.replica.unit(id) else {
            return RightClick::Target;
        };
        let distance = self
            .world
            .local_player_transform()
            .zip(self.world.unit_node(id))
            .map_or(f32::INFINITY, |(player, node)| {
                player.origin.distance_to(node.get_global_position())
            });
        let dead = unit
            .get::<Health>()
            .is_some_and(|health| health.current <= 0.0);
        let flags = NpcFlags(unit.npc_flags().unwrap_or(0));
        right_click(unit.has::<Npc>(), dead, distance, flags)
    }

    /// Update the cursor after world motion and culling, using the shared hover pick.
    pub(crate) fn update_hover_cursor(&mut self) -> Option<ActiveWowCursor> {
        let in_world = self.account.session.screen == SessionScreen::InWorld;
        let interactive =
            self.game_menu_ui.is_none() && self.account.session.gameplay_input_allowed();
        let cursor = if !in_world {
            None
        } else if self.merchant.session.repair_mode {
            Some(ActiveWowCursor::Repair)
        } else if interactive {
            self.hover_cursor()
        } else {
            None
        };
        self.set_world_cursor(cursor);
        cursor
    }

    /// The cursor of the world model under the pointer, or the hovered merchant item.
    fn hover_cursor(&mut self) -> Option<ActiveWowCursor> {
        let viewport = self.base().get_viewport()?;
        if viewport.gui_get_hovered_control().is_some() {
            return Some(
                self.merchant_item_cursor()
                    .unwrap_or(ActiveWowCursor::Default),
            );
        }
        viewport.get_camera_3d()?;
        let Some(WorldPointerHit::Model(id)) = self.world_hover_pick else {
            return Some(ActiveWowCursor::Default);
        };
        if let Some(info) = self.replica.unit(id)?.get::<GameObjectInfo>() {
            return game_object_info_cursor(info);
        }
        self.unit_cursor(id)
    }

    /// The cursor a unit shows under the pointer; the pointer for one that is no NPC.
    pub(crate) fn unit_cursor(&mut self, id: u64) -> Option<ActiveWowCursor> {
        let unit = self.replica.unit(id)?;
        if is_usable_scenery(unit) {
            return Some(ActiveWowCursor::Interact);
        }
        if !unit.has::<Npc>() {
            return Some(ActiveWowCursor::Default);
        }
        let viewer = self
            .world
            .local_player_id()
            .and_then(|player| self.replica.unit(player)?.faction_template());
        let reaction = match self.nameplates.templates(&self.data_root) {
            Ok(templates) => reaction(
                unit.faction_template().and_then(|id| templates.get(&id)),
                viewer.and_then(|id| templates.get(&id)),
            ),
            Err(_) => Reaction::Neutral,
        };
        Some(npc_cursor(NpcCursorView {
            flags: NpcFlags(unit.npc_flags().unwrap_or(0)),
            dead: unit
                .get::<Health>()
                .is_some_and(|health| health.current <= 0.0),
            lootable: self.loot.lootable.contains(&id),
            reaction,
        }))
    }

    /// `MerchantFrame_OnUpdate` (MF.lua:126-134): over a vendor item on the merchant tab
    /// the Buy cursor, or `BUY_ERROR_CURSOR` when the player can't afford it.
    fn merchant_item_cursor(&mut self) -> Option<ActiveWowCursor> {
        let session = &self.merchant.session;
        if !session.is_open() || session.merchant.tab != MerchantTab::Merchant {
            return None;
        }
        let at = Vector2::from_array(self.physical_input.pointer());
        let hit = self.ui_frame_at(at, &[]).ok()??;
        if self.merchant.ui.as_ref() != Some(&hit.ui) {
            return None;
        }
        let ui = hit.ui.bind();
        let (_, index) = crate::tooltips::named_ancestor(ui.registry()?, hit.frame, |frame| {
            let n: usize = frame
                .name
                .as_deref()?
                .strip_prefix("MerchantItem")?
                .parse()
                .ok()?;
            n.checked_sub(1)
        })?;
        let session = &self.merchant.session;
        let item = session.merchant.page_items().get(index)?;
        Some(if session.money < u64::from(item.price) {
            ActiveWowCursor::UnableBuy
        } else {
            ActiveWowCursor::Buy
        })
    }

    /// The Retail cursor art in world; the system cursor elsewhere, or when the art
    /// fails to load (Bevy `load_cursor_image`: logged, the cursor asset stays absent).
    pub(crate) fn set_world_cursor(&mut self, cursor: Option<ActiveWowCursor>) {
        if self.merchant.cursor == cursor {
            return;
        }
        self.merchant.cursor = cursor;
        let texture = cursor.and_then(|cursor| self.cursor_texture(cursor));
        let mut input = Input::singleton();
        match texture {
            Some(texture) => input.set_custom_mouse_cursor(&texture),
            None => input.set_custom_mouse_cursor(Gd::<godot::classes::Resource>::null_arg()),
        }
    }

    /// The cached cursor art; a load failure is reported once and cached as absent.
    pub(crate) fn cursor_texture(&mut self, cursor: ActiveWowCursor) -> Option<Gd<ImageTexture>> {
        if let Some((_, texture)) = self
            .merchant
            .cursor_textures
            .iter()
            .find(|(kind, _)| *kind == cursor)
        {
            return texture.clone();
        }
        let texture = self
            .load_cursor_texture(cursor)
            .inspect_err(|error| report_once(error))
            .ok();
        self.merchant
            .cursor_textures
            .push((cursor, texture.clone()));
        texture
    }

    fn load_cursor_texture(&self, cursor: ActiveWowCursor) -> Result<Gd<ImageTexture>, String> {
        let fdid = self
            .merchant
            .cursor_fdid_override
            .unwrap_or(cursor.texture_fdid());
        let path = self.data_root.join(format!("textures/{fdid}.blp"));
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("Read cursor {}: {error}", path.display()))?;
        let image = game_engine_core::blp::decode_rgba(&bytes)
            .map_err(|error| format!("Decode cursor {}: {error}", path.display()))?;
        let image = godot::classes::Image::create_from_data(
            image.width as i32,
            image.height as i32,
            false,
            godot::classes::image::Format::RGBA8,
            &PackedByteArray::from(image.pixels.as_slice()),
        )
        .ok_or_else(|| format!("Godot rejected cursor image {}", path.display()))?;
        ImageTexture::create_from_image(&image)
            .ok_or_else(|| format!("Godot rejected cursor texture {}", path.display()))
    }

    pub(super) fn merchant_input_owner(&self, owner: i64) -> bool {
        self.merchant
            .ui
            .as_ref()
            .is_some_and(|ui| ui.instance_id().to_i64() == owner)
    }

    pub(super) fn merchant_cursor_click(
        &mut self,
        action: &str,
        click: Click,
    ) -> Result<(), FrameError> {
        if self.survival_npcs.client.barter.is_some() {
            return self.barter_merchant_click(action, click);
        }
        if self.merchant.session.split.is_some() {
            return self.merchant_click(action, click);
        }
        if action.starts_with(game_engine_ui_model::bag_frame_component::ACTION_BAG_SLOT_PREFIX) {
            if click.right {
                return self.merchant_click(action, click);
            }
            return self.bag_cursor_click(action, click);
        }
        let Some(target) = self.merchant_cursor_target(action, click)? else {
            return self.merchant_click(action, click);
        };
        self.send_cursor_click(target)
    }

    fn merchant_cursor_target(
        &self,
        action: &str,
        click: Click,
    ) -> Result<Option<CursorTarget>, String> {
        if click.right || click.shift {
            return Ok(None);
        }
        if self.merchant.session.merchant.tab != MerchantTab::Merchant {
            return Ok(None);
        }
        crate::bag_cursor::cursor_action_target(action)
    }

    pub(super) fn merchant_click(&mut self, action: &str, click: Click) -> Result<(), FrameError> {
        if self.survival_npcs.client.barter.is_some() {
            return self.barter_merchant_click(action, click);
        }
        let session = &mut self.merchant.session;
        let effect = if action.starts_with("bag_slot:") {
            session.click_bag(action, click)
        } else {
            session.click_frame(action, click)
        };
        if let Some(kit) = click_sound(action) {
            self.play_ui_sound_kit(kit)?;
        }
        Ok(self.apply_merchant_effect(effect)?)
    }

    /// The MerchantItemTemplate browses stock; the TradeFrame owns the two offers.
    fn barter_merchant_click(&mut self, action: &str, click: Click) -> Result<(), FrameError> {
        use game_engine_ui_model::bag_frame_component::ACTION_BAG_SLOT_PREFIX;

        if action.starts_with(ACTION_BAG_SLOT_PREFIX) {
            return self.bag_cursor_click(action, click);
        }
        if action == ACTION_CLOSE {
            self.close_barter()?;
            return Ok(());
        }
        if action == ACTION_FRAME {
            return Ok(self.offer_cursor_barter_item()?);
        }
        if matches!(action, ACTION_PAGE_PREV | ACTION_PAGE_NEXT) {
            self.page_barter(action);
        } else if let Some(index) = action
            .strip_prefix(ACTION_ITEM_PREFIX)
            .and_then(|id| id.parse().ok())
        {
            self.request_barter_stock(index, click.shift)?;
        }
        Ok(())
    }

    fn page_barter(&mut self, action: &str) {
        let client = &mut self.survival_npcs.client;
        let Some(state) = &client.barter else {
            return;
        };
        let last = barter::page_count(state) - 1;
        client.barter_page = if action == ACTION_PAGE_PREV {
            client.barter_page.saturating_sub(1)
        } else {
            (client.barter_page + 1).min(last)
        };
    }

    fn request_barter_stock(&mut self, index: usize, shift: bool) -> Result<(), SessionError> {
        let client = &self.survival_npcs.client;
        let Some(state) = &client.barter else {
            return Ok(());
        };
        if let Some(stock) = barter::stock_at(state, client.barter_page, index) {
            self.account
                .send_survival_barter(state.npc, barter::stock_request(stock, shift))?;
        }
        Ok(())
    }

    pub(super) fn apply_merchant_effect(
        &mut self,
        effect: Option<MerchantEffect>,
    ) -> Result<(), SessionError> {
        match effect {
            None => Ok(()),
            Some(MerchantEffect::Request { npc, request }) => {
                self.account.send_merchant_request(npc, &request)
            }
            Some(MerchantEffect::CloseInteraction { npc }) => {
                self.account.send_close_interaction(npc)
            }
        }
    }

    /// Keys the open StackSplitFrame owns: digits, arrows, Backspace, Enter and Escape.
    pub(super) fn merchant_key(&mut self, key: Key) -> Result<bool, SessionError> {
        if let Some(key) = split_key(key)
            && let Some(effect) = self.merchant.session.split_key(key)
        {
            self.apply_merchant_effect(effect)?;
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn close_merchant_window(&mut self) -> Result<bool, SessionError> {
        if self.close_barter()? {
            return Ok(true);
        }
        if !self.merchant.session.is_open() {
            return Ok(false);
        }
        let effect = self.merchant.session.close();
        self.apply_merchant_effect(effect)?;
        Ok(true)
    }

    fn sync_merchant_ui(&mut self) -> Result<(), String> {
        self.load_merchant_position()?;
        let open = self.merchant_is_open();
        if open {
            self.read_bag_search(self.merchant.ui.clone());
        }
        let states = self.merchant_states();
        self.cache_merchant_icons(&states);
        let scale = self.effective_ui_scale();
        if let Some(ui) = self.merchant.ui.as_mut() {
            ui.bind_mut().set_ui_scale(scale)?;
            ui.bind_mut().set_merchant_states(states)?;
            return self.place_merchant();
        }
        if !open {
            return Ok(());
        }
        let mut ui = RegistryUi::new_alloc();
        ui.set_name(MERCHANT_UI);
        self.base_mut().add_child(&ui);
        ui.bind_mut().set_ui_scale(scale)?;
        let shown = ui.bind_mut().show_merchant(states);
        if let Err(error) = shown {
            ui.free();
            return Err(error);
        }
        self.merchant.ui = Some(ui);
        self.place_merchant()
    }

    /// Bag and equipment items that arrived while the item catalog loaded get their
    /// icon, quality and name in the first frame it is loaded and their icon art has
    /// arrived; no frame waits for either. Switching earlier draws the slots without an
    /// icon until the art arrives.
    pub(super) fn receive_item_catalog(&mut self) {
        if self.merchant.item_data_resolved {
            return;
        }
        let Some(catalog) = game_engine_ui_model::item_catalog::item_catalog() else {
            return;
        };
        let inventory = &self.merchant.session.inventory;
        let items: Vec<u32> = inventory
            .slots
            .iter()
            .flatten()
            .chain(inventory.equipment.values())
            .map(|item| item.item_id)
            .filter(|&item_id| item_id != 0)
            .collect();
        // Every icon starts loading in this frame; none waits for another.
        let loading = items
            .iter()
            .filter_map(|&item_id| catalog.icon_fdid(item_id))
            .filter(|&fdid| !crate::ui::assets::file_data_id_arrived(fdid))
            .count();
        if loading > 0 {
            return;
        }
        self.merchant.item_data_resolved = true;
        self.merchant.session.inventory.refresh_item_data();
        let received = items.len();
        godot_print!("Item catalog loaded: {received} received bag and equipment items resolved");
    }

    /// Item icons come from local CASC into `data/textures` before the frame draws them,
    /// as the quest frame does for its rewards.
    fn cache_merchant_icons(&mut self, states: &MerchantStates) {
        let frame = &states.frame;
        let cells = frame.cells.iter().chain(&frame.last_buyback);
        let slots = states.bags.bags.iter().flat_map(|bag| &bag.slots);
        let cell_icons = cells.flat_map(|cell| {
            std::iter::once(cell.icon_fdid)
                .chain(cell.extra_costs.iter().map(|cost| cost.icon_file_data_id))
        });
        let new: Vec<u32> = cell_icons
            .chain(slots.map(|slot| slot.icon_fdid))
            .filter(|&fdid| fdid != 0 && self.merchant.cached_icons.insert(fdid))
            .collect();
        if new.is_empty() {
            return;
        }
        let resolver = crate::assets::creature::local_resolver(&self.data_root);
        for fdid in new {
            let path = self.data_root.join("textures").join(format!("{fdid}.blp"));
            if !path.exists() {
                match resolver.ensure_cached(fdid, &path) {
                    Ok(Some(_)) => {}
                    Ok(None) => {
                        godot_warn!("Merchant item icon FDID {fdid} is not in local CASC");
                    }
                    Err(error) => {
                        godot_warn!("{error}");
                    }
                }
            }
        }
    }

    fn merchant_states(&self) -> MerchantStates {
        let session = &self.merchant.session;
        let split = self
            .merchant
            .ui
            .as_ref()
            .and_then(|ui| {
                ui.bind()
                    .registry()
                    .map(|registry| session.split_state(registry))
            })
            .unwrap_or_default();
        let mut bags = session.bag_state();
        let frame = self.merchant_frame_state();
        if frame.barter {
            bags.barter_only = true;
            bags.load = self.account.survival_items.backpack_load();
        }
        let source = self.bags.cursor.item.source();
        for bag in &mut bags.bags {
            bag.visible = frame.visible && bag.bag_index == 0;
            for (index, slot) in bag.slots.iter_mut().enumerate() {
                slot.locked = source
                    == Some(shared::protocol::ItemLocation::Bag {
                        bag: bag.bag_index as u8,
                        slot: index as u8,
                    });
            }
        }
        let mut frame = frame;
        if !frame.barter && session.merchant.tab == MerchantTab::Merchant {
            for (cell, item) in frame.cells.iter_mut().zip(session.merchant.page_items()) {
                cell.name = self.mount_journal.view.item_label(
                    shared::item_data::ItemDefinitionSource::Retail,
                    item.item_id,
                    &cell.name,
                );
            }
        }
        MerchantStates { frame, bags, split }
    }

    /// Automation view of the vendor session: vendor, cells, buyback, bags, equipment, money.
    pub(super) fn merchant_snapshot(&self) -> VarDictionary {
        let session = &self.merchant.session;
        let merchant = &session.merchant;
        let mut state = VarDictionary::new();
        state.set("open", session.is_open());
        state.set(
            "npc",
            &merchant
                .npc
                .map(|npc| (npc as i64).to_variant())
                .unwrap_or_default(),
        );
        state.set("vendor_name", merchant.vendor_name.as_str());
        state.set(
            "items",
            &string_array(merchant.items.iter().map(|item| &item.name)),
        );
        state.set(
            "buyback",
            &string_array(merchant.buyback.iter().map(|item| &item.name)),
        );
        state.set(
            "item_catalog_loaded",
            game_engine_ui_model::item_catalog::item_catalog().is_some(),
        );
        state.set("bags", &bag_items(&session.inventory));
        state.set("equipment", &equipment_items(&session.inventory));
        state.set("money", session.money as i64);
        state.set("repair_cost", i64::from(session.repair_cost));
        // `GetGuildBankWithdrawMoney` capped by the bank; -1 without `CanGuildBankRepair`.
        state.set(
            "guild_repair_money",
            merchant
                .guild_repair_money
                .map_or(-1, |copper| copper as i64),
        );
        state.set("split_open", session.split.is_some());
        state.set("repair_mode", session.repair_mode);
        let sounds: VarArray = self
            .played_ui_sound_kits()
            .into_iter()
            .map(|kit| i64::from(kit).to_variant())
            .collect();
        state.set("ui_sounds", &sounds);
        state.set(
            "cursor",
            self.merchant
                .cursor
                .map(|cursor| format!("{cursor:?}"))
                .unwrap_or_default()
                .as_str(),
        );
        state.set("frame", FRAME_NAME);
        state
    }
}

fn string_array<'a>(items: impl Iterator<Item = &'a String>) -> VarArray {
    let mut array = VarArray::new();
    for item in items {
        array.push(&item.to_variant());
    }
    array
}

fn crafting_origin_state(origin: Option<shared::protocol::CraftingOrigin>) -> Variant {
    let Some(origin) = origin else {
        return Variant::nil();
    };
    let mut state = VarDictionary::new();
    state.set(
        "skill_line_ability_id",
        i64::from(origin.skill_line_ability_id),
    );
    state.set("recipe_spell_id", i64::from(origin.recipe_spell_id));
    let quality = origin
        .crafting_quality_id
        .map(|id| i64::from(id).to_variant())
        .unwrap_or_else(Variant::nil);
    state.set("crafting_quality_id", &quality);
    state.to_variant()
}

/// Occupied equipment slots from the authoritative inventory state.
fn equipment_items(inventory: &game_engine_ui_model::bag_data::InventoryState) -> VarArray {
    inventory
        .equipment
        .iter()
        .map(|(slot, item)| {
            let mut entry = VarDictionary::new();
            entry.set("slot", format!("{slot:?}").as_str());
            entry.set("item_id", i64::from(item.item_id));
            entry.set("item_guid", item.item_guid as i64);
            entry.set(
                "crafting_origin",
                &crafting_origin_state(item.crafting_origin),
            );
            entry.set("count", i64::from(item.count));
            entry.set("name", item.name.as_str());
            entry.set("icon_fdid", i64::from(item.icon_fdid));
            entry.to_variant()
        })
        .collect()
}

/// Occupied bag slots: bag, slot, item id, catalog name and count.
fn bag_items(inventory: &game_engine_ui_model::bag_data::InventoryState) -> VarArray {
    let mut bags = VarArray::new();
    for (bag, slots) in inventory.slots.iter().enumerate() {
        for (slot, item) in slots
            .iter()
            .enumerate()
            .filter(|(_, item)| !item.is_empty())
        {
            let mut entry = VarDictionary::new();
            entry.set("bag", bag as i64);
            entry.set("slot", slot as i64);
            entry.set("item_guid", item.item_guid as i64);
            entry.set(
                "crafting_origin",
                &crafting_origin_state(item.crafting_origin),
            );
            entry.set("item_id", i64::from(item.item_id));
            entry.set("name", item.name.as_str());
            entry.set("count", i64::from(item.count));
            entry.set("icon_fdid", i64::from(item.icon_fdid));
            entry.set("quality", i64::from(item.quality.id()));
            bags.push(&entry.to_variant());
        }
    }
    bags
}

pub(super) fn split_key(key: Key) -> Option<SplitKey> {
    Some(match key {
        Key::ENTER | Key::KP_ENTER => SplitKey::Enter,
        Key::ESCAPE => SplitKey::Escape,
        Key::BACKSPACE | Key::DELETE => SplitKey::Backspace,
        Key::LEFT | Key::DOWN => SplitKey::Decrement,
        Key::RIGHT | Key::UP => SplitKey::Increment,
        _ => {
            let digit = (key.ord() - Key::KEY_0.ord()) as u32;
            let keypad = (key.ord() - Key::KP_0.ord()) as u32;
            SplitKey::Digit(if digit <= 9 {
                digit
            } else if keypad <= 9 {
                keypad
            } else {
                return None;
            })
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retail_vendor_interaction_precedes_neutral_attack_but_not_hostility() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .map(|dir| dir.join("data/db2/active/FactionTemplate.csv"))
            .find(|path| path.exists())
            .expect("pinned Retail faction CSV");
        let rows = crate::faction_reaction::parse_faction_template_csv(
            &std::fs::read_to_string(path).unwrap(),
        )
        .unwrap();
        let human = rows.get(&1);
        let disposition = |id| reaction(rows.get(&id), human).min(reaction(human, rows.get(&id)));
        assert!(interaction_precedes_attack(
            NpcFlags(NpcFlags::VENDOR),
            disposition(2007)
        ));
        assert_eq!(
            right_click(true, false, 4.0, NpcFlags(NpcFlags::VENDOR)),
            RightClick::Interact
        );
        assert!(!interaction_precedes_attack(NpcFlags(0), disposition(31)));
        assert!(!interaction_precedes_attack(
            NpcFlags(NpcFlags::VENDOR),
            disposition(14)
        ));
        assert!(interaction_precedes_attack(
            NpcFlags(NpcFlags::GOSSIP),
            disposition(11)
        ));
    }

    #[test]
    fn non_banker_right_click_requires_a_living_npc_in_range() {
        let flags = NpcFlags(0);
        assert_eq!(right_click(true, false, 4.9, flags), RightClick::Interact);
        assert_eq!(right_click(true, false, 5.0, flags), RightClick::Interact);
        assert_eq!(right_click(true, false, 5.1, flags), RightClick::Target);
        assert_eq!(right_click(true, true, 1.0, flags), RightClick::Target);
        assert_eq!(right_click(false, false, 1.0, flags), RightClick::Target);
    }

    #[test]
    fn distant_banker_attempt_reaches_authoritative_range_validation() {
        let banker = NpcFlags(NpcFlags::BANKER);
        assert_eq!(right_click(true, false, 8.0, banker), RightClick::Interact);
        assert_eq!(right_click(true, true, 8.0, banker), RightClick::Target);
        assert_eq!(right_click(false, false, 8.0, banker), RightClick::Target);
        let vendor = NpcFlags(NpcFlags::VENDOR);
        assert_eq!(right_click(true, false, 8.0, vendor), RightClick::Target);
    }

    #[test]
    fn split_frame_keys_follow_retail_bindings() {
        assert_eq!(split_key(Key::KEY_7), Some(SplitKey::Digit(7)));
        assert_eq!(split_key(Key::KP_3), Some(SplitKey::Digit(3)));
        assert_eq!(split_key(Key::KP_ENTER), Some(SplitKey::Enter));
        assert_eq!(split_key(Key::UP), Some(SplitKey::Increment));
        assert_eq!(split_key(Key::A), None);
    }
}
