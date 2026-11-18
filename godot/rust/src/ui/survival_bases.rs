//! The survival build mode and base panel canvases (game-server
//! docs/specs/survival-mode.md sections 12, 17, 19): `game-engine-ui-survival`'s build
//! controls, drawer and instructions, and its base panel.

use game_engine_ui_model::survival_bases::{SurvivalBuildView, SurvivalPanelView};
use game_engine_ui_survival::bases_component::{survival_base_panel_screen, survival_build_screen};

use super::{RegistryUi, ScreenPostsetup};

impl RegistryUi {
    pub fn show_survival_build(&mut self, view: SurvivalBuildView) -> Result<(), String> {
        self.show_viewport_screen(view, survival_build_screen, ScreenPostsetup::SurvivalBuild)
    }

    /// A `ButtonFrameTemplate` window: the portrait `metal_frame` border is registered like
    /// the quest windows'.
    pub fn show_survival_base_panel(&mut self, view: SurvivalPanelView) -> Result<(), String> {
        self.show_quest_window(view, survival_base_panel_screen)
    }
}
