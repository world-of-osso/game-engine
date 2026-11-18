//! Authoritative corpse loot, shared Retail LootFrame, cursor and golden glow.

use std::collections::HashSet;

use game_engine_core::input_bindings_data::InputState;
use game_engine_session::SessionScreen;
use game_engine_ui_model::loot_data::{LootState, auto_loot, loot_plain_text};
use game_engine_ui_model::loot_frame_data::{
    LootFrameAction, anchor_under_cursor, build_state, request_for_action,
};
use game_engine_ui_survival::npc_client::SurvivalLootWindow;
use godot::classes::{MeshInstance3D, SphereMesh, StandardMaterial3D, base_material_3d};
use godot::prelude::*;
use shared::components::Npc;
use shared::protocol::LootError;

use crate::GameClient;
use crate::account::LootMessage;
use crate::frame_error::FrameError;
use crate::replicated::is_unit;
use crate::ui::RegistryUi;

const LOOT_UI: &str = "LootUI";
const SPARKLE: &str = "LootSparkle";
const LOOT_RANGE: f32 = 5.0;
const SPARKLE_RADIUS: f32 = 0.15;
const SPARKLE_HEIGHT: f32 = 0.5;
const SPARKLE_EMISSION: f32 = 3.0;

#[derive(Default)]
pub(crate) struct Loot {
    pub state: LootState,
    pub group: game_engine_ui_model::group_loot::GroupLootState,
    pub lootable: HashSet<u64>,
    ui: Option<Gd<RegistryUi>>,
    group_ui: Option<Gd<RegistryUi>>,
    history_requested: bool,
    anchor_corpse: Option<u64>,
    anchor: [f32; 2],
    /// The open window is a searched survival container's, not a corpse's.
    container: Option<u64>,
    /// Container slots this client asked to take; only those report "You receive loot".
    taking: HashSet<(u64, u8)>,
    /// The open window is a trader's stock or a vehicle's cargo (`survival_npcs`).
    pub(crate) survival_window: Option<game_engine_ui_survival::npc_client::SurvivalLootWindow>,
}

impl Loot {
    /// A trader's stock or a vehicle's cargo in the LootFrame; `anchor` (UI units) places
    /// it, else it opens under the cursor.
    pub(crate) fn open_survival_window(
        &mut self,
        window: game_engine_ui_survival::npc_client::SurvivalLootWindow,
        rows: shared::protocol::LootResponse,
        anchor: Option<[f32; 2]>,
    ) {
        self.state.open(rows);
        self.survival_window = Some(window);
        if let Some(anchor) = anchor {
            self.anchor = anchor;
            self.anchor_corpse = Some(window.id());
        }
    }

    pub(crate) fn visit_uis(
        &mut self,
        visit: &mut impl FnMut(&mut Gd<RegistryUi>) -> Result<(), String>,
    ) -> Result<(), String> {
        for ui in [&mut self.ui, &mut self.group_ui].into_iter().flatten() {
            visit(ui)?;
        }
        Ok(())
    }

    pub(crate) fn reset(&mut self) {
        for ui in [self.ui.take(), self.group_ui.take()].into_iter().flatten() {
            ui.free();
        }
        *self = Self::default();
    }
}

impl GameClient {
    /// A visible cargo LootFrame gets the same pointer priority as its drawing order.
    pub(super) fn vehicle_cargo_owns_point(&mut self, at: Vector2) -> bool {
        let Some(SurvivalLootWindow::Cargo(vehicle)) = self.loot.survival_window else {
            return false;
        };
        if self.loot.state.corpse != Some(vehicle) {
            return false;
        }
        let Some(ui) = self.loot.ui.clone() else {
            return false;
        };
        self.ui_owns_point(&ui, at).unwrap_or_else(|error| {
            crate::frame_error::report_once(&format!("Vehicle cargo pointer ownership: {error}"));
            false
        })
    }

    pub(super) fn receive_loot_message(&mut self, message: LootMessage) -> Result<(), String> {
        match message {
            LootMessage::Lootable(update) => {
                // Match the original replication-map boundary: unknown corpses are ignored.
                if self.replica.unit(update.corpse).is_some_and(is_unit) {
                    if update.lootable {
                        self.loot.lootable.insert(update.corpse);
                    } else {
                        self.loot.lootable.remove(&update.corpse);
                    }
                    self.sync_loot_sparkle(update.corpse);
                }
            }
            LootMessage::Opened(response) => {
                // An item spell opens personal loot without a corpse click.
                if !response.auto && self.world.local_player_id() == Some(response.corpse) {
                    let shift = self.physical_input.gameplay_state(true).shift_held();
                    if auto_loot(self.client_options.hud.auto_loot, shift) {
                        self.account
                            .send_loot_unit(response.corpse, true)
                            .map_err(|error| error.to_string())?;
                    }
                }
                self.loot.state.open(response);
            }
            LootMessage::Removed(removed) => {
                if let Some(content) = self.loot.state.remove(removed.corpse, removed.slot) {
                    game_engine_ui_model::chat_frame::add_loot_line(
                        &mut self.chat.model.log,
                        &content,
                    );
                }
            }
            LootMessage::Closed(closed) => self.loot.state.close(closed.corpse),
            LootMessage::Failed(failed) => self.add_world_error(failed.error.message())?,
            LootMessage::GroupRoll(snapshot) => {
                for line in self.loot.group.apply(snapshot) {
                    game_engine_ui_model::chat_frame::add_system_line(
                        &mut self.chat.model.log,
                        &line,
                    );
                }
            }
            LootMessage::ContainerOpened(contents) => self.open_survival_container(contents)?,
            LootMessage::ContainerRemoved(removed) => {
                self.remove_container_slot(removed.object, removed.slot);
            }
            LootMessage::ContainerClosed(closed) => self.close_survival_container(closed.object),
            LootMessage::ContainerFailed(failed) => {
                self.loot
                    .taking
                    .retain(|(object, _)| *object != failed.object);
                self.add_world_error(failed.error.message())?;
            }
        }
        Ok(())
    }

    /// A completed search opens the container's shared contents in the LootFrame; auto
    /// loot takes them all (`LOOT_OPENED isAutoLoot`).
    fn open_survival_container(
        &mut self,
        contents: shared::protocol::SurvivalContainerContents,
    ) -> Result<(), String> {
        let shift = self.physical_input.gameplay_state(true).shift_held();
        let auto = auto_loot(self.client_options.hud.auto_loot, shift);
        self.loot.container = Some(contents.object);
        if auto {
            for slot in &contents.slots {
                self.take_container_slot(contents.object, slot.slot)
                    .map_err(|error| error.to_string())?;
            }
        }
        self.loot.state.open(shared::protocol::LootResponse {
            corpse: contents.object,
            auto,
            slots: contents.slots,
        });
        Ok(())
    }

    /// A slot anyone took leaves the window; only this client's own takes print
    /// `You receive loot:`.
    fn remove_container_slot(&mut self, object: u64, slot: u8) {
        let content = self.loot.state.remove(object, slot);
        let own = self.loot.taking.remove(&(object, slot));
        if let Some(content) = content.filter(|_| own) {
            game_engine_ui_model::chat_frame::add_loot_line(&mut self.chat.model.log, &content);
        }
    }

    fn close_survival_container(&mut self, object: u64) {
        self.loot.state.close(object);
        if self.loot.container == Some(object) {
            self.loot.container = None;
        }
        self.loot.taking.retain(|(taken, _)| *taken != object);
    }

    fn take_container_slot(
        &mut self,
        object: u64,
        slot: u8,
    ) -> Result<(), crate::frame_error::SessionError> {
        self.loot.taking.insert((object, slot));
        self.account.send_survival_container_take(object, slot)
    }

    /// Take every slot in the open loot window through its owning protocol channel.
    pub(crate) fn take_all_open_loot(&mut self) -> Result<String, String> {
        let corpse = self.loot.state.corpse.ok_or("no loot window open")?;
        let container = self.loot.container;
        let slots = self.loot.state.slots.clone();
        for slot in &slots {
            let result = match container {
                Some(object) => self.take_container_slot(object, slot.slot),
                None => self.account.send_loot_slot(corpse, slot.slot),
            };
            result.map_err(|error| error.to_string())?;
        }
        Ok(slots
            .iter()
            .map(|slot| loot_plain_text(&slot.content))
            .collect::<Vec<_>>()
            .join("\n"))
    }

    /// True means this is a lootable NPC corpse, including an out-of-range one.
    pub(super) fn send_corpse_loot(&mut self, id: u64) -> Result<bool, FrameError> {
        let is_lootable_npc = self.loot.lootable.contains(&id)
            && self.replica.unit(id).is_some_and(|unit| unit.has::<Npc>());
        if !is_lootable_npc {
            return Ok(false);
        }
        let distance = self
            .world
            .local_player_transform()
            .zip(self.world.unit_node(id))
            .map_or(f32::INFINITY, |(player, node)| {
                player.origin.distance_to(node.get_global_position())
            });
        if distance <= LOOT_RANGE {
            let shift = self.physical_input.gameplay_state(true).shift_held();
            let auto = auto_loot(self.client_options.hud.auto_loot, shift);
            self.account.send_loot_unit(id, auto)?;
        } else {
            self.add_world_error(LootError::TooFar.message())?;
        }
        Ok(true)
    }

    pub(super) fn update_loot(&mut self) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::InWorld {
            self.loot.reset();
            return Ok(());
        }
        if self.game_menu_ui.is_none() && self.account.session.gameplay_input_allowed() {
            self.send_loot_frame_actions()?;
        }
        self.sync_loot_anchor();
        self.sync_loot_ui()?;
        self.update_group_loot()?;
        Ok(())
    }

    fn update_group_loot(&mut self) -> Result<(), FrameError> {
        if !self.loot.history_requested {
            self.account.request_group_loot_history()?;
            self.loot.history_requested = true;
        }
        let delta = self.base().get_process_delta_time() as f32;
        self.loot.group.tick(delta);
        if self.game_menu_ui.is_none()
            && self.account.session.gameplay_input_allowed()
            && let Some(mut ui) = self.loot.group_ui.clone()
        {
            loop {
                let action = ui.bind_mut().pop_action().to_string();
                if action.is_empty() {
                    break;
                }
                if action == game_engine_ui_model::group_loot_component::HISTORY_CLOSE {
                    self.loot.group.history_open = false;
                } else if let Some((id, choice)) =
                    game_engine_ui_model::group_loot::parse_choice(&action)
                {
                    let viewer = self
                        .account
                        .session
                        .selected_character_id
                        .ok_or_else(|| "Group loot has no selected character".to_string())?;
                    if let Some(request) = self.loot.group.request(viewer, id, choice) {
                        self.account.send_group_loot_choice(request)?;
                    }
                }
            }
        }
        self.sync_group_loot_ui()?;
        Ok(())
    }

    fn sync_group_loot_ui(&mut self) -> Result<(), String> {
        let viewer = self
            .account
            .session
            .selected_character_id
            .ok_or_else(|| "Group loot has no selected character".to_string())?;
        let state = game_engine_ui_model::group_loot_component::GroupLootUiState::from_state(
            &self.loot.group,
            viewer,
        );
        let scale = self.effective_ui_scale();
        if let Some(ui) = &mut self.loot.group_ui {
            ui.bind_mut().set_ui_scale(scale)?;
            return ui.bind_mut().set_state(state);
        }
        if state.prompts.is_empty() && !state.history_open {
            return Ok(());
        }
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("GroupLootUI");
        self.base_mut().add_child(&ui);
        let scaled = ui.bind_mut().set_ui_scale(scale);
        let shown = scaled.and_then(|()| ui.bind_mut().show_group_loot(state));
        if let Err(error) = shown {
            ui.free();
            return Err(error);
        }
        self.loot.group_ui = Some(ui);
        Ok(())
    }

    fn send_loot_frame_actions(&mut self) -> Result<(), FrameError> {
        let Some(mut ui) = self.loot.ui.clone() else {
            return Ok(());
        };
        loop {
            let action = ui.bind_mut().pop_action().to_string();
            if action.is_empty() {
                break;
            }
            self.send_loot_frame_action(&action, false)?;
        }
        while let Some((action, _, shift)) = ui.bind_mut().pop_alt_click() {
            self.send_loot_frame_action(&action, shift)?;
        }
        Ok(())
    }

    fn send_loot_frame_action(&mut self, action: &str, shift: bool) -> Result<(), FrameError> {
        let Some(corpse) = self.loot.state.corpse else {
            return Ok(());
        };
        if let Some(window) = self
            .loot
            .survival_window
            .filter(|window| window.id() == corpse)
        {
            return Ok(self.survival_loot_action(window, request_for_action(action), shift)?);
        }
        if self.loot.container == Some(corpse) {
            match request_for_action(action) {
                Some(LootFrameAction::Release) => {
                    self.account.send_survival_container_release(corpse)?
                }
                Some(LootFrameAction::Take { slot }) => self.take_container_slot(corpse, slot)?,
                None => {}
            }
            return Ok(());
        }
        match request_for_action(action) {
            Some(LootFrameAction::Release) => self.account.send_loot_release(corpse)?,
            Some(LootFrameAction::Take { slot }) => self.account.send_loot_slot(corpse, slot)?,
            None => {}
        }
        Ok(())
    }

    fn sync_loot_anchor(&mut self) {
        let corpse = self.loot.state.corpse;
        if self.loot.anchor_corpse == corpse {
            return;
        }
        let scale = self.effective_ui_scale();
        let viewport = self.base().get_viewport();
        let size = viewport
            .map(|viewport| viewport.get_visible_rect().size)
            .unwrap_or_default();
        let screen = [size.x / scale, size.y / scale];
        let [x, y] = self.physical_input.pointer();
        self.loot.anchor =
            anchor_under_cursor([x / scale, y / scale], screen, self.loot.state.slots.len());
        self.loot.anchor_corpse = corpse;
    }

    fn sync_loot_ui(&mut self) -> Result<(), String> {
        let state = build_state(&self.loot.state, self.loot.anchor);
        let scale = self.effective_ui_scale();
        if let Some(ui) = &mut self.loot.ui {
            ui.bind_mut().set_ui_scale(scale)?;
            return ui.bind_mut().set_state(state);
        }
        if !self.loot.state.is_open() {
            return Ok(());
        }
        let mut ui = RegistryUi::new_alloc();
        ui.set_name(LOOT_UI);
        self.base_mut().add_child(&ui);
        let scaled = ui.bind_mut().set_ui_scale(scale);
        let shown = scaled.and_then(|()| ui.bind_mut().show_loot_frame(state));
        if let Err(error) = shown {
            ui.free();
            return Err(error);
        }
        self.loot.ui = Some(ui);
        Ok(())
    }

    fn sync_loot_sparkle(&self, corpse: u64) {
        let Some(mut unit) = self.world.unit_node(corpse) else {
            return;
        };
        let sparkle = unit.get_node_or_null(SPARKLE);
        match (self.loot.lootable.contains(&corpse), sparkle) {
            (true, None) => unit.add_child(&spawn_loot_sparkle()),
            (false, Some(sparkle)) => sparkle.free(),
            _ => {}
        }
    }
}

fn spawn_loot_sparkle() -> Gd<MeshInstance3D> {
    let mut sphere = SphereMesh::new_gd();
    sphere.set_radius(SPARKLE_RADIUS);
    sphere.set_height(SPARKLE_RADIUS * 2.0);
    let mut material = StandardMaterial3D::new_gd();
    material.set_albedo(Color::from_rgba(1.0, 0.85, 0.0, 0.6));
    material.set_transparency(base_material_3d::Transparency::ALPHA);
    material.set_shading_mode(base_material_3d::ShadingMode::UNSHADED);
    material.set_feature(base_material_3d::Feature::EMISSION, true);
    material.set_emission(Color::from_rgb(1.0, 0.85, 0.0));
    material.set_emission_energy_multiplier(SPARKLE_EMISSION);
    let mut sparkle = MeshInstance3D::new_alloc();
    sparkle.set_name(SPARKLE);
    sparkle.set_mesh(&sphere);
    sparkle.set_material_override(&material);
    sparkle.set_position(Vector3::new(0.0, SPARKLE_HEIGHT, 0.0));
    sparkle
}
