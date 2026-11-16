//! The survival vehicle bar canvas (game-server docs/specs/survival-mode.md sections 16,
//! 19): the `game-engine-ui-survival` OverrideActionBar while the survivor rides.

use game_engine_ui_survival::vehicle_bar_component::{
    VEHICLE_BAR_FRAME, VehicleBarState, vehicle_bar_screen,
};

use super::{RegistryUi, ScreenPostsetup};

impl RegistryUi {
    pub fn show_survival_vehicle_bar(&mut self, state: VehicleBarState) -> Result<(), String> {
        self.show_viewport_screen(state, vehicle_bar_screen, ScreenPostsetup::None)
    }

    /// Show `state`; an unchanged bar does not resync.
    pub fn update_survival_vehicle_bar(&mut self, state: VehicleBarState) -> Result<(), String> {
        let model = self
            .model
            .as_ref()
            .ok_or("Survival vehicle bar UI is not initialized")?;
        if model.registry.get_by_name(VEHICLE_BAR_FRAME).is_none() {
            return Err("RegistryUi is not the survival vehicle bar".into());
        }
        self.set_state(state)
    }
}
