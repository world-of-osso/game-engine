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

#[cfg(debug_assertions)]
mod preview {
    use super::*;
    use game_engine_ui_model::bag_data::{InventorySlot, InventoryState};
    use game_engine_ui_model::survival_story::{ContributionCardView, ContributionFrameView};
    use godot::prelude::*;
    use shared::protocol::{SurvivalContributionCard, SurvivalContributionState};
    use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};

    const SIMPLE_WOOD: u32 = 4470;

    #[godot_api(secondary)]
    impl RegistryUi {
        #[func]
        fn show_forever_contribution_preview(&mut self, carried: u32) -> GString {
            let result = super::super::party_preview::load_data_root().and_then(|()| {
                set_thread_skin(ActiveSkin::Forever);
                self.set_ui_scale(1.0)?;
                let size = self.hud_parent()?;
                self.show_survival_story(collector_view([size.width, size.height], carried))
            });
            result.err().unwrap_or_default().as_str().into()
        }
    }

    fn collector_view(viewport: [f32; 2], carried: u32) -> SurvivalStoryView {
        let inventory = InventoryState {
            slots: vec![vec![InventorySlot {
                item_id: SIMPLE_WOOD,
                count: carried,
                ..Default::default()
            }]],
            ..Default::default()
        };
        let card = SurvivalContributionCard {
            contribution_id: 102,
            name: "Supplies for the Lion's Pride".into(),
            description: "Dughan takes food, drink, Simple Wood and Handfuls of Copper Bolts. He's keeping count.".into(),
            state: SurvivalContributionState::Building,
            state_amount: 0.2,
            item_id: SIMPLE_WOOD,
            item_count: 1,
            can_contribute: carried > 0,
            current: 30,
            required: 150,
            mine: 2,
            group: 2,
        };
        SurvivalStoryView {
            viewport,
            collector: Some(ContributionFrameView {
                viewport,
                cards: vec![ContributionCardView::new(
                    card,
                    135_435,
                    "Simple Wood",
                    &inventory,
                )],
            }),
            ..Default::default()
        }
    }
}
