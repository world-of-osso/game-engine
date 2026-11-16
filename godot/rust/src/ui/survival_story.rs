use game_engine_ui_model::survival_story::SurvivalStoryView;

use super::{RegistryUi, ScreenPostsetup};

impl RegistryUi {
    /// The survival story's Retail-shaped contribution collector, prestige choice, reset
    /// confirmation and InvasionAlert toast.
    pub fn show_survival_story(&mut self, view: SurvivalStoryView) -> Result<(), String> {
        self.show_viewport_screen(
            view,
            game_engine_ui_survival::story_component::survival_story_screen,
            ScreenPostsetup::None,
        )
    }
}
