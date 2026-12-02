//! Survival bases host (game-server docs/specs/survival-mode.md sections 12, 17, 19;
//! docs/specs/survival-bases-client.md): the build controls, drawer and instructions, the
//! placement preview under the pointer with the server's own placement check, placing,
//! rotating and cancelling, the base panel with its actions and storage, deposits from the
//! bags and the refusals in the UIErrorsFrame. The canvases change only when what they
//! show changes; the preview's tint only when its validity does.

use std::time::Instant;

use game_engine_core::input_bindings_data::InputAction;
use game_engine_core::player_physics_data::GroundState;
use game_engine_session::SessionScreen;
use game_engine_ui_model::survival_bases::{
    Preview, SurvivalBuildView, SurvivalPanelView, build_tooltip,
};
use game_engine_ui_survival::bases_component::{
    BUILD_FRAMES, BUILD_PICK_PREFIX, BUILD_TILE_PREFIX, BUILD_TOGGLE_ACTION, EMPTY_SLOT,
    GRANT_NAME_BOX, PANEL_BARRICADE_ACTION, PANEL_BRACE_ACTION, PANEL_CLOSE_ACTION,
    PANEL_GRANT_ACTION, PANEL_LOCK_ACTION, PANEL_REPAIR_ACTION, PANEL_REVOKE_PREFIX,
    PANEL_TAKE_DOWN_ACTION, STORAGE_TAKE_PREFIX,
};
use godot::classes::base_material_3d::{BlendMode, ShadingMode, Transparency};
use godot::classes::{
    InputEvent, InputEventMouseButton, Material, MeshInstance3D, StandardMaterial3D,
};
use godot::global::MouseButton;
use godot::prelude::*;
use shared::protocol::{
    ItemLocation, SurvivalAbilityId, SurvivalCancelBuild, SurvivalGrantAccess,
    SurvivalRepairStructure, SurvivalSetLock, SurvivalStorageClosed, SurvivalStructureKind,
    SurvivalTakeDownStructure,
};

use crate::rebuild_guard::{self, Rebuild};
use crate::tooltips::{HoveredFrame, HoveredTooltip};
use crate::ui::RegistryUi;

/// Placement tints over the preview (chosen: Retail tints decor it cannot place red).
const VALID_TINT: Color = Color::from_rgba(0.2, 1.0, 0.3, 0.3);
const INVALID_TINT: Color = Color::from_rgba(1.0, 0.15, 0.1, 0.45);
/// GlobalStrings `KEY_MOUSEWHEELUP` / `KEY_MOUSEWHEELDOWN`: the wheel turns the preview
/// while the housing rotate bindings are unbound (Retail ships them without defaults).
const WHEEL_UP: &str = "Mouse Wheel Up";
const WHEEL_DOWN: &str = "Mouse Wheel Down";
/// The ground probe starts this far plus the footprint over the pointer's hit, as the
/// server's `sample_ground` does over the requested height.
const PROBE_LIFT: f32 = 3.0;
/// `Interface/Icons/INV_Misc_QuestionMark`, for an item the catalog does not know.
const UNKNOWN_ICON: u32 = game_engine_ui_model::bank_art::UNKNOWN_ICON;
/// Water must stand this far over the ground to cover it (the server's `sample_ground`).
const WATER_PROBE: f32 = 0.05;

/// The structure being placed, as a model under the client node.
struct PreviewNode {
    kind: SurvivalStructureKind,
    node: Gd<Node3D>,
    tint: Option<bool>,
}

#[derive(Default)]
pub(crate) struct SurvivalBasesHud {
    pub(super) build_ui: Option<Gd<RegistryUi>>,
    panel_ui: Option<Gd<RegistryUi>>,
    shown_build: Option<SurvivalBuildView>,
    shown_panel: Option<SurvivalPanelView>,
    preview: Option<PreviewNode>,
    tints: Option<[Gd<Material>; 2]>,
    /// The own roofs' fades (`survival_roofs`).
    pub(crate) roof_fade: crate::survival_roofs::RoofFade,
}

impl SurvivalBasesHud {
    fn clear(&mut self) {
        if let Some(ui) = self.build_ui.take() {
            ui.free();
        }
        self.close_panel_ui();
        self.clear_preview();
        self.shown_build = None;
        self.roof_fade = Default::default();
    }

    fn close_panel_ui(&mut self) {
        if let Some(ui) = self.panel_ui.take() {
            ui.free();
        }
        self.shown_panel = None;
    }

    fn clear_preview(&mut self) {
        if let Some(preview) = self.preview.take() {
            preview.node.free();
        }
    }

    /// The two tint overlays, made once.
    fn tint(&mut self, valid: bool) -> Gd<Material> {
        let tints = self.tints.get_or_insert_with(|| {
            rebuild_guard::count(Rebuild::MaterialRebind, 2);
            [tint_material(VALID_TINT), tint_material(INVALID_TINT)]
        });
        tints[usize::from(!valid)].clone()
    }
}

fn tint_material(color: Color) -> Gd<Material> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_shading_mode(ShadingMode::UNSHADED);
    material.set_transparency(Transparency::ALPHA);
    material.set_blend_mode(BlendMode::ADD);
    material.set_albedo(color);
    material.upcast()
}

fn set_overlay(node: &Gd<Node3D>, material: Option<&Gd<Material>>) {
    let meshes = node
        .find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done();
    for mesh in meshes.iter_shared() {
        mesh.cast::<MeshInstance3D>().set_material_overlay(material);
    }
}

/// WoW coordinates of a Bevy (client node) position, as the server's `wow`.
fn wow([x, y, z]: [f32; 3]) -> (f32, f32, f32) {
    (x, -z, y)
}

/// Ground height at `(x, y)` under `top` and whether water covers it, as the server's
/// `sample_ground` answers it.
fn sample_ground(
    ground: &crate::ground::TerrainGround,
    x: f32,
    y: f32,
    top: f32,
) -> Option<(f32, bool)> {
    let feet = glam::Vec3::new(x, top, -y);
    let GroundState::Supported(height) = ground.probe(feet) else {
        return None;
    };
    let surface = glam::Vec3::new(x, height + WATER_PROBE, -y);
    let water = ground
        .water_surface(surface)
        .is_some_and(|level| level > height + WATER_PROBE);
    Some((height, water))
}

/// Move, turn and size the preview to `preview` at `scale` (the structure's game-object
/// scale); nodes change only when their values do.
fn pose_preview(node: &mut Gd<Node3D>, preview: &Preview, scale: f32) {
    let position = Vector3::new(preview.x, preview.z, -preview.y);
    if node.get_position() != position {
        node.set_position(position);
    }
    // The same facing as the structure's object (`Rotation.y = facing + π/2`).
    let rotation = Vector3::new(0.0, preview.facing + std::f32::consts::FRAC_PI_2, 0.0);
    if node.get_rotation() != rotation {
        node.set_rotation(rotation);
    }
    let scale = Vector3::ONE * scale;
    if node.get_scale() != scale {
        node.set_scale(scale);
    }
    if !node.is_visible() {
        node.set_visible(true);
    }
}

fn kind_named(name: &str) -> Option<SurvivalStructureKind> {
    SurvivalStructureKind::ALL
        .into_iter()
        .find(|kind| format!("{kind:?}") == name)
}

fn item_icon(item: u32) -> u32 {
    game_engine_ui_model::item_catalog::item_catalog()
        .and_then(|catalog| catalog.icon_fdid(item))
        .unwrap_or(UNKNOWN_ICON)
}

fn item_name(item: u32) -> String {
    game_engine_ui_model::item_catalog::item_catalog()
        .and_then(|catalog| catalog.get(item))
        .map_or_else(|| format!("Item {item}"), |item| item.name.clone())
}

fn viewport_in_ui_units(viewport: [f32; 2], scale: f32) -> [f32; 2] {
    [viewport[0] / scale, viewport[1] / scale]
}

#[cfg(test)]
mod tests {
    use super::viewport_in_ui_units;

    #[test]
    fn survival_canvas_viewport_uses_the_effective_ui_scale() {
        assert_eq!(
            viewport_in_ui_units([1920.0, 1080.0], 1.0),
            [1920.0, 1080.0]
        );
        assert_eq!(
            viewport_in_ui_units([1920.0, 1080.0], 0.75),
            [2560.0, 1440.0]
        );
    }
}

impl crate::GameClient {
    /// The build and panel canvases share the effective UIParent scale with error text.
    fn ui_viewport(&self) -> [f32; 2] {
        let size = self
            .base()
            .get_viewport()
            .map_or(Vector2::ZERO, |viewport| viewport.get_visible_rect().size);
        viewport_in_ui_units([size.x, size.y], self.effective_ui_scale())
    }

    /// The rotate controls' key texts: the housing rotate bindings, else the wheel.
    fn rotate_key_texts(&self) -> (String, String) {
        let bindings = &self.client_options.bindings;
        let text = |action, wheel: &str| {
            bindings
                .binding(action)
                .map_or_else(|| wheel.to_string(), |binding| binding.binding_key_name())
        };
        (
            text(InputAction::HousingRotateLeft, WHEEL_UP),
            text(InputAction::HousingRotateRight, WHEEL_DOWN),
        )
    }

    fn placing_structure(&self) -> bool {
        self.account.survival_bases.mode.placing.is_some()
            && self.account.session.screen == SessionScreen::InWorld
    }

    /// Before the camera reads the wheel: while placing, the wheel and the housing rotate
    /// bindings turn the preview instead of zooming.
    pub(crate) fn update_survival_build_input(&mut self) {
        if self.account.session.screen != SessionScreen::InWorld
            || !self.account.survival_bases.active()
            || self.game_menu_ui.is_some()
        {
            return;
        }
        let keyboard_free = self.keyboard_free();
        let input = self.physical_input.gameplay_state(keyboard_free);
        let bindings = &self.client_options.bindings;
        if keyboard_free
            && self.account.session.gameplay_input_allowed()
            && bindings.is_just_pressed(InputAction::HousingToggleEditor, &input)
        {
            self.account.survival_bases.toggle_mode();
        }
        if !self.placing_structure() {
            return;
        }
        let keys = f32::from(u8::from(
            bindings.is_just_pressed(InputAction::HousingRotateLeft, &input),
        )) - f32::from(u8::from(
            bindings.is_just_pressed(InputAction::HousingRotateRight, &input),
        ));
        let scroll = self.physical_input.take_scroll();
        // The wheel over the drawer scrolls its tiles instead.
        let pointer = Vector2::from_array(self.physical_input.pointer());
        let wheel = if self.survival_build_frames_contain(pointer) {
            0.0
        } else {
            scroll
        };
        self.account.survival_bases.rotate_by_input(wheel, keys);
    }

    /// Per frame in the world: the build canvas, the preview, the base panel, their
    /// actions and the refusals.
    pub(crate) fn update_survival_bases(&mut self) -> Result<(), String> {
        let in_world = self.account.session.screen == SessionScreen::InWorld;
        if !in_world || !self.account.survival_bases.active() {
            self.survival_bases.clear();
            self.game_objects.update_kit_room_faces(Default::default());
            return Ok(());
        }
        if let Some(faces) = self.account.survival_bases.take_room_lighting() {
            self.game_objects.update_kit_room_faces(faces);
        }
        self.update_build_preview()?;
        self.sync_build_ui()?;
        self.sync_base_panel()?;
        self.dispatch_survival_base_actions()?;
        for error in self.account.survival_bases.take_errors() {
            self.add_world_error(error)?;
        }
        Ok(())
    }

    /// The ground under the pointer for the preview, checked as the server will.
    fn update_build_preview(&mut self) -> Result<(), String> {
        if !self.placing_structure() {
            self.survival_bases.clear_preview();
            return Ok(());
        }
        let hit = self.pointer_ground_hit();
        let Some(builder) = self.world.local_player_server_position() else {
            self.account.survival_bases.clear_placement_check();
            return self.place_preview_node();
        };
        let builder = wow([builder.x, builder.y, builder.z]);
        if self.aboard_survival_ship() {
            self.account.survival_bases.preview_ship_fixture(hit);
            return self.check_build_preview(builder);
        }
        let bases = &self.account.survival_bases;
        let footprint = bases
            .mode
            .placing
            .and_then(|kind| bases.option(kind))
            .map_or(0.0, |option| option.footprint);
        // Collision ground without game-object floors, like the server's ground map.
        let ground = crate::ground::TerrainGround {
            terrain: &self.terrain,
            walls: &|_, _, _| None,
            step_wall_blocked: &|_, _, _| false,
            game_object_floor: &|_, _| None,
        };
        let top = hit.map_or(0.0, |(_, _, z)| z) + PROBE_LIFT + footprint;
        self.account
            .survival_bases
            .set_preview(hit, (builder.0, builder.1), |x, y| {
                sample_ground(&ground, x, y, top)
            });
        self.check_build_preview(builder)
    }

    fn check_build_preview(&mut self, builder: (f32, f32, f32)) -> Result<(), String> {
        if let Some(check) = self
            .account
            .survival_bases
            .request_placement_check((builder.0, builder.1), Instant::now())
        {
            self.account
                .send_survival_base(check)
                .map_err(|error| error.0)?;
        }
        self.place_preview_node()
    }

    /// The visible ground under the pointer, in WoW coordinates.
    fn pointer_ground_hit(&self) -> Option<(f32, f32, f32)> {
        let pointer = Vector2::from_array(self.physical_input.pointer());
        let local = self.base().get_global_transform().affine_inverse();
        let point = crate::pet_bar::ground_under(self.world_camera.camera()?, pointer)?;
        Some(wow((local * point).to_array()))
    }

    /// Show the preview's model where it would stand, tinted by its validity.
    fn place_preview_node(&mut self) -> Result<(), String> {
        let Some(preview) = self.account.survival_bases.mode.preview else {
            if let Some(shown) = &mut self.survival_bases.preview
                && shown.node.is_visible()
            {
                shown.node.set_visible(false);
            }
            return Ok(());
        };
        if !self.ensure_preview_node(preview.kind)? {
            return Ok(());
        }
        let valid = self
            .account
            .survival_bases
            .placement_verdict()
            .map(|result| result.is_ok());
        self.sync_preview_tint(valid);
        let shown = self
            .survival_bases
            .preview
            .as_mut()
            .expect("ensure_preview_node placed it");
        let authored_scale = self.account.survival_bases.scale(preview.kind);
        pose_preview(
            &mut shown.node,
            &preview,
            authored_scale * preview.scale_factor,
        );
        Ok(())
    }

    /// Tint only confirmed verdicts; an unchecked pose has no overlay.
    fn sync_preview_tint(&mut self, valid: Option<bool>) {
        let shown_tint = self
            .survival_bases
            .preview
            .as_ref()
            .and_then(|shown| shown.tint);
        if shown_tint == valid {
            return;
        }
        let tint = valid.map(|valid| self.survival_bases.tint(valid));
        let shown = self
            .survival_bases
            .preview
            .as_mut()
            .expect("a preview node is mounted");
        set_overlay(&shown.node, tint.as_ref());
        rebuild_guard::count(Rebuild::MaterialRebind, 1);
        shown.tint = valid;
    }

    /// The preview node of structure `kind`, made once its model loaded; false while it
    /// loads or the structure has no model (the farm plot is the farming package's soil).
    fn ensure_preview_node(&mut self, kind: SurvivalStructureKind) -> Result<bool, String> {
        let stale = self
            .survival_bases
            .preview
            .as_ref()
            .is_some_and(|shown| shown.kind != kind);
        if stale {
            self.survival_bases.clear_preview();
        }
        if self.survival_bases.preview.is_some() {
            return Ok(true);
        }
        let option = self
            .account
            .survival_bases
            .option(kind)
            .ok_or("Placed structure has no build option")?;
        let model = if !option.models.is_empty() {
            self.game_objects.preview_parts(&option.models)?
        } else if option.display_id == 0 {
            return Ok(false);
        } else {
            // Requested until the loader has the model.
            let Some(model) = self.game_objects.preview_visual(option.display_id)? else {
                return Ok(false);
            };
            model
        };
        let mut node = Node3D::new_alloc();
        node.set_name("SurvivalBuildPreview");
        node.add_child(&model);
        self.base_mut().add_child(&node);
        self.survival_bases.preview = Some(PreviewNode {
            kind,
            node,
            tint: None,
        });
        Ok(true)
    }

    fn survival_build_bag_counts(&self) -> std::collections::BTreeMap<u32, u32> {
        let bags = &self.merchant.session.inventory.slots;
        game_engine_ui_model::professions_reagent_counts::crafting_reagent_counts(bags, &[])
    }

    pub(crate) fn survival_build_tile_tooltip(&self, hit: &HoveredFrame) -> Option<HoveredTooltip> {
        let ui = hit.ui.bind();
        let name = ui.registry()?.get(hit.frame)?.name.as_deref()?;
        self.survival_requirements_tooltip(kind_named(name.strip_prefix(BUILD_TILE_PREFIX)?)?)
    }

    pub(crate) fn survival_build_preview_tooltip(&self) -> Option<HoveredTooltip> {
        if self.game_menu_ui.is_some() {
            return None;
        }
        let kind = self.account.survival_bases.mode.preview?.kind;
        self.survival_requirements_tooltip(kind)
    }

    fn survival_requirements_tooltip(&self, kind: SurvivalStructureKind) -> Option<HoveredTooltip> {
        let option = self.account.survival_bases.option(kind)?;
        let owned = self.survival_build_bag_counts();
        Some(HoveredTooltip::text(build_tooltip(
            option, &owned, item_name,
        )))
    }

    fn sync_build_ui(&mut self) -> Result<(), String> {
        let owned = self.survival_build_bag_counts();
        let mut view = self.account.survival_bases.build_view(
            self.ui_viewport(),
            &owned,
            self.rotate_key_texts(),
            self.aboard_survival_ship(),
        );
        view.toggle_key = self
            .client_options
            .bindings
            .binding(InputAction::HousingToggleEditor)
            .map(|key| key.binding_key_name());
        if self.survival_bases.shown_build.as_ref() == Some(&view) {
            return Ok(());
        }
        let icons: Vec<u32> = view.tiles.iter().map(|tile| tile.icon_fdid).collect();
        self.extract_art(&icons);
        let ui = self.survival_bases.build_ui.take();
        let ui = self.mount_canvas(
            ui,
            "SurvivalBuild",
            view.clone(),
            RegistryUi::show_survival_build,
        )?;
        self.survival_bases.build_ui = Some(ui);
        self.survival_bases.shown_build = Some(view);
        Ok(())
    }

    fn sync_base_panel(&mut self) -> Result<(), String> {
        let own_name = self
            .account
            .session
            .selected_character_name
            .clone()
            .unwrap_or_default();
        let abilities: Vec<SurvivalAbilityId> = self
            .account
            .session
            .game_modes
            .skills
            .iter()
            .flat_map(|skills| skills.abilities.iter().map(|info| info.ability))
            .collect();
        let view = self.account.survival_bases.panel_view(
            self.ui_viewport(),
            (&own_name, &abilities),
            item_icon,
            item_name,
        );
        let Some(view) = view else {
            self.survival_bases.close_panel_ui();
            return Ok(());
        };
        if self.survival_bases.shown_panel.as_ref() == Some(&view) {
            return Ok(());
        }
        let stored = view
            .storage
            .iter()
            .flat_map(|storage| storage.slots.iter().flatten());
        let art: Vec<u32> = [view.icon_fdid, EMPTY_SLOT]
            .into_iter()
            .chain(stored.map(|slot| slot.icon_fdid))
            .collect();
        self.extract_art(&art);
        let ui = self.survival_bases.panel_ui.take();
        let ui = self.mount_canvas(
            ui,
            "SurvivalBasePanel",
            view.clone(),
            RegistryUi::show_survival_base_panel,
        )?;
        self.survival_bases.panel_ui = Some(ui);
        self.survival_bases.shown_panel = Some(view);
        Ok(())
    }

    /// Update canvas `ui` to `view`, or make it (named `name`) with `show`.
    fn mount_canvas<T: PartialEq + 'static>(
        &mut self,
        ui: Option<Gd<RegistryUi>>,
        name: &str,
        view: T,
        show: fn(&mut RegistryUi, T) -> Result<(), String>,
    ) -> Result<Gd<RegistryUi>, String> {
        let scale = self.effective_ui_scale();
        if let Some(mut ui) = ui {
            {
                let mut host = ui.bind_mut();
                host.set_ui_scale(scale)?;
                host.set_state(view)?;
            }
            return Ok(ui);
        }
        let mut ui = RegistryUi::new_alloc();
        ui.set_name(name);
        self.base_mut().add_child(&ui);
        let shown = {
            let mut host = ui.bind_mut();
            host.set_ui_scale(scale)
                .and_then(|()| show(&mut host, view))
        };
        if let Err(error) = shown {
            ui.free();
            return Err(error);
        }
        Ok(ui)
    }

    fn dispatch_survival_base_actions(&mut self) -> Result<(), String> {
        let build = self
            .survival_bases
            .build_ui
            .as_mut()
            .map(|ui| ui.bind_mut().pop_action().to_string())
            .unwrap_or_default();
        if build == BUILD_TOGGLE_ACTION {
            self.account.survival_bases.toggle_mode();
        } else if let Some(kind) = build.strip_prefix(BUILD_PICK_PREFIX).and_then(kind_named) {
            self.account.survival_bases.pick(kind);
        }
        let panel = self
            .survival_bases
            .panel_ui
            .as_mut()
            .map(|ui| ui.bind_mut().pop_action().to_string())
            .unwrap_or_default();
        if !panel.is_empty() {
            self.survival_panel_action(&panel)?;
        }
        Ok(())
    }

    fn survival_panel_action(&mut self, action: &str) -> Result<(), String> {
        let Some(structure) = self.account.survival_bases.panel_structure().cloned() else {
            return Ok(());
        };
        let object = structure.object;
        let account = &self.account;
        let sent = if action == PANEL_CLOSE_ACTION {
            self.close_survival_panel()
        } else if action == PANEL_REPAIR_ACTION {
            account.send_survival_base(SurvivalRepairStructure { object })
        } else if action == PANEL_TAKE_DOWN_ACTION {
            account.send_survival_base(SurvivalTakeDownStructure { object })
        } else if action == PANEL_LOCK_ACTION {
            account.send_survival_base(SurvivalSetLock {
                object,
                locked: !structure.locked,
            })
        } else if action == PANEL_BARRICADE_ACTION {
            account.send_survival_ability(SurvivalAbilityId::Barricade, Some(object))
        } else if action == PANEL_BRACE_ACTION {
            account.send_survival_ability(SurvivalAbilityId::QuickBrace, Some(object))
        } else if action == PANEL_GRANT_ACTION {
            self.grant_typed_name(object)
        } else if let Some(name) = action.strip_prefix(PANEL_REVOKE_PREFIX) {
            account.send_survival_base(SurvivalGrantAccess {
                object,
                name: name.into(),
                grant: false,
            })
        } else if let Some(slot) = action.strip_prefix(STORAGE_TAKE_PREFIX) {
            let slot = slot
                .parse()
                .map_err(|error| format!("Storage slot {slot}: {error}"))?;
            match account.survival_bases.withdraw(slot) {
                Some(withdraw) => account.send_survival_base(withdraw),
                None => Ok(()),
            }
        } else {
            Ok(())
        };
        sent.map_err(|error| error.0)
    }

    /// Grant access to the name typed in the panel's box, and empty it.
    fn grant_typed_name(&mut self, object: u64) -> Result<(), crate::frame_error::SessionError> {
        let Some(ui) = self.survival_bases.panel_ui.as_mut() else {
            return Ok(());
        };
        let name = ui.bind_mut().frame_text(GRANT_NAME_BOX.into()).to_string();
        let name = name.trim();
        if name.is_empty() {
            return Ok(());
        }
        let request = SurvivalGrantAccess {
            object,
            name: name.into(),
            grant: true,
        };
        // An emptied box keeps the next grant from repeating this one.
        if let Err(error) = ui.bind_mut().set_editbox_text(GRANT_NAME_BOX, "") {
            godot_error!("Survival grant box: {error}");
        }
        self.account.send_survival_base(request)
    }

    /// Close the base panel and the storage it showed.
    fn close_survival_panel(&mut self) -> Result<(), crate::frame_error::SessionError> {
        match self.account.survival_bases.close_panel() {
            Some(object) => self
                .account
                .send_survival_base(SurvivalStorageClosed { object }),
            None => Ok(()),
        }
    }

    /// Wheel and thumb input on the build drawer's tile list (it scrolls past three rows).
    pub(crate) fn survival_build_scroll_pointer(&mut self, event: &Gd<InputEvent>) -> bool {
        if !self.account.survival_bases.mode.open {
            return false;
        }
        let Some(mut ui) = self.survival_bases.build_ui.clone() else {
            return false;
        };
        let taken = ui.bind_mut().scroll_list_input(event);
        match taken {
            Ok(true) => {
                self.mark_viewport_input_handled();
                true
            }
            Ok(false) => false,
            Err(error) => {
                crate::frame_error::report_once(&format!("Survival build drawer scroll: {error}"));
                false
            }
        }
    }

    /// A world click in build mode: place the preview, or open the clicked structure's
    /// panel; a right-click drops the placement. Clicks on the build frames are theirs.
    pub(crate) fn survival_build_pointer(
        &mut self,
        event: &Gd<InputEvent>,
    ) -> Result<bool, String> {
        if !self.account.survival_bases.mode.open
            || self.account.session.screen != SessionScreen::InWorld
        {
            return Ok(false);
        }
        let Ok(mouse) = event.clone().try_cast::<InputEventMouseButton>() else {
            return Ok(false);
        };
        if !mouse.is_pressed() {
            return Ok(false);
        }
        let point = mouse.get_position();
        if self.survival_build_frames_contain(point) {
            return Ok(false);
        }
        let bases = &mut self.account.survival_bases;
        match mouse.get_button_index() {
            MouseButton::LEFT if bases.mode.placing.is_some() => {
                // The click's own motion arrives in the same frame as the press: place
                // where the click is, not where the last frame's preview stood.
                self.update_build_preview()?;
                if let Some(request) = self.account.survival_bases.place() {
                    self.account
                        .send_survival_base(request)
                        .map_err(|error| error.0)?;
                }
                Ok(true)
            }
            MouseButton::LEFT => {
                // Only structures: the survivor standing in front of one must not hide it.
                let structures = &self.account.survival_bases.structures;
                let picked = self.world_camera.camera().and_then(|camera| {
                    crate::unit_pick::pick_unit_where(camera, point, |id| {
                        structures.contains_key(&id)
                    })
                });
                Ok(picked.is_some_and(|object| self.account.survival_bases.select(object)))
            }
            MouseButton::RIGHT => Ok(bases.cancel_placement()),
            _ => Ok(false),
        }
    }

    fn survival_build_frames_contain(&self, point: Vector2) -> bool {
        let Some(ui) = self.survival_bases.build_ui.as_ref() else {
            return false;
        };
        let ui = ui.bind();
        BUILD_FRAMES.iter().any(|name| {
            ui.frame_viewport_rect(name)
                .is_some_and(|[x, y, width, height]| {
                    Rect2::new(Vector2::new(x, y), Vector2::new(width, height))
                        .contains_point(point)
                })
        })
    }

    /// Escape in build mode, before a running build stops or windows close: drop the
    /// placement, else close the base panel, else leave build mode.
    pub(crate) fn cancel_survival_build(&mut self) -> bool {
        let bases = &mut self.account.survival_bases;
        if bases.cancel_placement() {
            return true;
        }
        if bases.panel.is_some() {
            if let Err(error) = self.close_survival_panel() {
                godot_error!("Survival base panel close: {}", error.0);
            }
            return true;
        }
        if bases.mode.open {
            bases.toggle_mode();
            return true;
        }
        false
    }

    /// Retail `SpellStopCasting` for a running build or repair.
    pub(crate) fn stop_survival_build(&self) -> bool {
        self.account.survival_bases.cast().is_some()
            && self.account.send_survival_base(SurvivalCancelBuild).is_ok()
    }

    /// A right-click on a bag item while a storage is open stores it there.
    pub(crate) fn survival_storage_bag_right_click(
        &mut self,
        action: &str,
    ) -> Result<bool, String> {
        let Some((bag, slot)) =
            game_engine_ui_model::bag_frame_component::parse_bag_slot_action(action)
        else {
            return Ok(false);
        };
        let location = ItemLocation::Bag {
            bag: u8::try_from(bag).map_err(|error| format!("Bag {bag}: {error}"))?,
            slot: u8::try_from(slot).map_err(|error| format!("Bag slot {slot}: {error}"))?,
        };
        let Some(deposit) = self.account.survival_bases.deposit(location) else {
            return Ok(false);
        };
        self.account
            .send_survival_base(deposit)
            .map_err(|error| error.0)?;
        Ok(true)
    }
}
