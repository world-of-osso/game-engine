//! The survival conditions row canvas (game-server docs/specs/survival-mode.md sections 7,
//! 19): the `game-engine-ui-survival` conditions frame on the HUD.

use game_engine_ui_model::survival_conditions::SurvivalConditions;
use game_engine_ui_survival::conditions_component::{
    SURVIVAL_CONDITIONS_FRAME, survival_conditions_screen,
};

use super::{RegistryUi, ScreenPostsetup};

impl RegistryUi {
    pub fn show_survival_conditions(&mut self, state: SurvivalConditions) -> Result<(), String> {
        self.show_viewport_screen(state, survival_conditions_screen, ScreenPostsetup::None)
    }

    /// Show `conditions`; unchanged ones do not resync.
    pub fn update_survival_conditions(
        &mut self,
        conditions: SurvivalConditions,
    ) -> Result<(), String> {
        let model = self
            .model
            .as_ref()
            .ok_or("Survival conditions UI is not initialized")?;
        if model
            .registry
            .get_by_name(SURVIVAL_CONDITIONS_FRAME)
            .is_none()
        {
            return Err("RegistryUi is not the survival conditions row".into());
        }
        self.set_state(conditions)
    }
}
