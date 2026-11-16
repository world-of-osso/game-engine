//! Survival fishing and field work on the HUD (game-server `docs/specs/survival-mode.md`
//! 13, 14; game-engine `docs/specs/survival-fields-client.md`): the tension bar while a
//! fish is on the line, the reel held while the right mouse button or the
//! `INTERACTTARGET` key is down (the button and key that use the bobber), and refusals in
//! the UIErrorsFrame.

use game_engine_core::input_bindings_data::{BindingMouseButton, InputAction, InputState};
use game_engine_ui_model::fishing_tension_component::FISHING_TENSION_ART_FDIDS;
use game_engine_ui_model::survival_fields::FishingPhase;
use godot::prelude::*;

use crate::ui::RegistryUi;

impl crate::GameClient {
    pub(super) fn sync_fishing_tension(&mut self) -> Result<(), String> {
        self.send_reel()?;
        self.show_field_errors()?;
        let mut state = self.account.survival_fields.tension_bar();
        state.extra_action_bars = self.client_options.hud.extra_action_bars;
        state.docked_below = self.survival_needs_dock();
        if let Some(ui) = self.spells.fishing_ui.as_mut() {
            return ui.bind_mut().set_state(state);
        }
        if state.shown.is_none() {
            return Ok(());
        }
        self.extract_art(&FISHING_TENSION_ART_FDIDS);
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("FishingTensionUI");
        ui.bind_mut().set_canvas_layer_base(2);
        self.base_mut().add_child(&ui);
        let shown = ui.bind_mut().show_fishing_tension(state);
        if let Err(error) = shown {
            ui.free();
            return Err(error);
        }
        self.spells.fishing_ui = Some(ui);
        Ok(())
    }

    /// While reeling, the reel is held as long as the right mouse button or the
    /// `INTERACTTARGET` key is; the server hears each change.
    fn send_reel(&mut self) -> Result<(), String> {
        if self.account.survival_fields.fishing() != Some(FishingPhase::Reeling) {
            return Ok(());
        }
        let input = self.physical_input.gameplay_state(self.keyboard_free());
        let held = input.mouse_pressed(BindingMouseButton::Right)
            || self
                .client_options
                .bindings
                .is_pressed(InputAction::InteractTarget, &input);
        if let Some(reel) = self.account.survival_fields.reel(held) {
            self.account
                .send_survival_reel(reel)
                .map_err(|error| error.0)?;
        }
        Ok(())
    }

    /// Refused field work and fishing in the UIErrorsFrame (`SPELL_FAILED_TOTEMS` names
    /// the missing item).
    fn show_field_errors(&mut self) -> Result<(), String> {
        let errors = self
            .account
            .survival_fields
            .take_errors(crate::professions::survival_item_name);
        for error in errors {
            self.add_world_error(&error)?;
        }
        self.show_caught_fish();
        Ok(())
    }

    /// A landed fish prints Retail's `LOOT_ITEM_SELF` line like a looted item: it went
    /// straight to the bags without a loot window.
    fn show_caught_fish(&mut self) {
        for item_id in self.account.survival_fields.take_caught() {
            let entry = game_engine_ui_model::item_catalog::item_catalog()
                .and_then(|catalog| catalog.get(item_id));
            let content = shared::protocol::LootContent::Item {
                item_id,
                name: crate::professions::survival_item_name(item_id),
                quality: entry.map_or(1, |entry| entry.quality),
                count: 1,
            };
            game_engine_ui_model::chat_frame::add_system_line(
                &mut self.chat.model.log,
                &game_engine_ui_model::loot_data::loot_chat_text(&content),
            );
        }
    }
}
