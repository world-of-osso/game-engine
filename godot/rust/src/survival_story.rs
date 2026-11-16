//! Host the survival story's native UI (WP15): Retail contribution cards, prestige choice
//! and confirmation, the chapter-end InvasionAlert toast, and the approved radio lines in
//! the existing TalkingHead frame.

use std::collections::VecDeque;
use std::time::Instant;

use game_engine_session::SessionScreen;
use game_engine_ui_model::survival_story::{
    ContributionCardView, ContributionFrameView, LegacyChoiceView, ResetConfirmView,
    StoryChapterToastView, SurvivalStoryView,
};
use godot::prelude::*;
use shared::protocol::SurvivalStoryChapterEnded;

use crate::GameClient;
use crate::frame_error::FrameError;
use crate::ui::RegistryUi;
use game_engine_ui_survival::story_component::{
    CHOICE_PREFIX, CLOSE_ACTION, CONTRIBUTE_PREFIX, PAGE_NEXT, PAGE_PREVIOUS, RESET_CANCEL,
    RESET_CONFIRM,
};

#[derive(Default)]
pub(crate) struct SurvivalStoryHud {
    ui: Option<Gd<RegistryUi>>,
    shown: Option<SurvivalStoryView>,
    pending_toasts: VecDeque<SurvivalStoryChapterEnded>,
    toast: Option<StoryChapterToastView>,
    toast_started: Option<Instant>,
}

impl SurvivalStoryHud {
    fn clear(&mut self) {
        if let Some(ui) = self.ui.take() {
            ui.free();
        }
        self.shown = None;
        self.pending_toasts.clear();
        self.toast = None;
        self.toast_started = None;
    }
}

impl GameClient {
    fn story_viewport(&self) -> [f32; 2] {
        let size = self
            .base()
            .get_viewport()
            .map_or(Vector2::ZERO, |viewport| viewport.get_visible_rect().size);
        let parent = crate::ui::ui_parent::UiParent::for_viewport(size.x, size.y);
        [parent.width, parent.height]
    }

    /// Per frame: story and prestige windows, reset actions, and the InvasionAlert toast.
    pub(crate) fn update_survival_story(&mut self) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::InWorld {
            self.survival_story.clear();
            self.account.survival_story.close_collector();
            self.account.survival_story.close_prestige();
            return Ok(());
        }
        self.collect_story_toasts()?;
        if let Some(error) = self.account.survival_story.take_error() {
            self.add_world_error(&error)?;
        }
        let view = self.build_story_view()?;
        self.sync_story_view(view)?;
        self.dispatch_story_action()?;
        Ok(())
    }

    fn collect_story_toasts(&mut self) -> Result<(), FrameError> {
        let chapters = self.account.survival_story.take_chapter_ends();
        for chapter in chapters {
            game_engine_ui_model::chat_frame::add_system_line(
                &mut self.chat.model.log,
                &chapter.chat_line,
            );
            self.survival_story.pending_toasts.push_back(chapter);
        }
        if let Some(started) = self.survival_story.toast_started {
            let elapsed = started.elapsed().as_secs_f32();
            if elapsed >= 5.55 {
                self.survival_story.toast = None;
                self.survival_story.toast_started = None;
            } else if let Some(toast) = &mut self.survival_story.toast {
                let alpha = if elapsed < 0.2 {
                    elapsed / 0.2
                } else if elapsed < 4.05 {
                    1.0
                } else {
                    (5.55 - elapsed) / 1.5
                };
                toast.alpha = (alpha.clamp(0.0, 1.0) * 20.0).round() / 20.0;
            }
        }
        if self.survival_story.toast.is_some() || self.survival_story.pending_toasts.is_empty() {
            return Ok(());
        }
        let Some(catalog) = game_engine_ui_model::item_catalog::item_catalog() else {
            return Ok(());
        };
        let chapter = self
            .survival_story
            .pending_toasts
            .front()
            .expect("nonempty toast queue");
        let item = chapter
            .items
            .first()
            .ok_or("chapter-end toast has no reward icon")?
            .0;
        let icon = catalog
            .icon_fdid(item)
            .ok_or_else(|| format!("chapter-end toast item {item} has no icon"))?;
        let chapter = self.survival_story.pending_toasts.pop_front().unwrap();
        let rewards = chapter
            .items
            .iter()
            .map(|(item, count)| {
                let name = catalog
                    .get(*item)
                    .ok_or_else(|| format!("story reward item {item} is not installed"))?
                    .name
                    .clone();
                Ok(format!("{count} × {name}"))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let reward_line = std::iter::once(format!("{} XP", chapter.experience))
            .chain(rewards)
            .collect::<Vec<_>>()
            .join("  ");
        self.survival_story.toast = Some(StoryChapterToastView {
            story: chapter.story,
            chapter: chapter.chapter,
            place: chapter.place,
            reward_line,
            icon_file_data_id: icon,
            alpha: 1.0,
        });
        self.survival_story.toast_started = Some(Instant::now());
        Ok(())
    }

    fn build_story_view(&self) -> Result<SurvivalStoryView, FrameError> {
        let viewport = self.story_viewport();
        let state = &self.account.survival_story;
        let collector = match &state.collector {
            Some(collector) => {
                let Some(catalog) = game_engine_ui_model::item_catalog::item_catalog() else {
                    return Err(FrameError::Client(
                        "survival item catalog is still loading".into(),
                    ));
                };
                let cards = collector
                    .cards
                    .iter()
                    .map(|card| {
                        let item = catalog.get(card.item_id).ok_or_else(|| {
                            format!("story contribution item {} is not installed", card.item_id)
                        })?;
                        let icon = catalog.icon_fdid(card.item_id).ok_or_else(|| {
                            format!("story contribution item {} has no icon", card.item_id)
                        })?;
                        Ok(ContributionCardView::new(
                            card.clone(),
                            item.name.clone(),
                            icon,
                        ))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                Some(ContributionFrameView {
                    viewport,
                    object: collector.object,
                    name: collector.name.clone(),
                    cards,
                })
            }
            None => None,
        };
        let choice = state.prestige_offer.clone().map(|offer| LegacyChoiceView {
            viewport,
            page: state.choice_page,
            selected: state.selected_legacy.clone(),
            error: state.error.clone(),
            offer,
        });
        let confirm = if state.confirming_reset {
            let offer = state
                .prestige_offer
                .as_ref()
                .ok_or_else(|| FrameError::Client("prestige confirmation has no offer".into()))?;
            let legacy = state.selected_legacy.as_deref().ok_or_else(|| {
                FrameError::Client("prestige confirmation has no selected legacy".into())
            })?;
            let legacy_name = offer
                .choices
                .iter()
                .find(|choice| choice.key == legacy)
                .map(|choice| choice.name.clone())
                .ok_or_else(|| {
                    FrameError::Client("selected legacy is not in the prestige offer".into())
                })?;
            Some(ResetConfirmView {
                viewport,
                title: offer.title.clone(),
                text: offer.confirm.clone(),
                legacy_name,
            })
        } else {
            None
        };
        Ok(SurvivalStoryView {
            viewport,
            collector,
            choice,
            confirm,
            toast: self.survival_story.toast.clone(),
        })
    }

    fn sync_story_view(&mut self, view: SurvivalStoryView) -> Result<(), String> {
        let any_visible = view.collector.is_some()
            || view.choice.is_some()
            || view.confirm.is_some()
            || view.toast.is_some();
        if !any_visible {
            if let Some(ui) = self.survival_story.ui.take() {
                ui.free();
            }
            self.survival_story.shown = None;
            return Ok(());
        }
        if self.survival_story.shown.as_ref() == Some(&view) {
            return Ok(());
        }
        let icons: Vec<u32> = view
            .collector
            .iter()
            .flat_map(|collector| collector.cards.iter().map(|card| card.item_icon_fdid))
            .chain(view.choice.iter().flat_map(|choice| {
                choice
                    .offer
                    .choices
                    .iter()
                    .map(|choice| choice.icon_file_data_id)
            }))
            .chain(view.toast.iter().map(|toast| toast.icon_file_data_id))
            .collect();
        self.extract_art(&icons);
        let ui = if let Some(mut ui) = self.survival_story.ui.take() {
            ui.bind_mut().set_state(view.clone())?;
            ui
        } else {
            let mut ui = RegistryUi::new_alloc();
            ui.set_name("SurvivalStory");
            self.base_mut().add_child(&ui);
            let shown = {
                let mut host = ui.bind_mut();
                host.show_survival_story(view.clone())
            };
            if let Err(error) = shown {
                ui.free();
                return Err(error);
            }
            ui
        };
        self.survival_story.ui = Some(ui);
        self.survival_story.shown = Some(view);
        Ok(())
    }

    fn dispatch_story_action(&mut self) -> Result<(), FrameError> {
        let action = self
            .survival_story
            .ui
            .as_mut()
            .map(|ui| ui.bind_mut().pop_action().to_string())
            .unwrap_or_default();
        if action.is_empty() {
            return Ok(());
        }
        if action == CLOSE_ACTION {
            self.close_story_window()?;
        } else if action == RESET_CANCEL {
            if self.account.survival_story.confirming_reset {
                self.account.survival_story.cancel_confirmation();
            } else {
                self.account.survival_story.close_prestige();
            }
        } else if action == RESET_CONFIRM {
            if let Some(reset) = self.account.survival_story.confirm_reset() {
                self.account.send_survival_story(reset)?;
            }
        } else if action == PAGE_PREVIOUS {
            self.account.survival_story.previous_choice_page();
        } else if action == PAGE_NEXT {
            self.account.survival_story.next_choice_page();
        } else if let Some(key) = action.strip_prefix(CHOICE_PREFIX) {
            self.account.survival_story.choose_legacy(key);
        } else if let Some(id) = action.strip_prefix(CONTRIBUTE_PREFIX) {
            let id: u32 = id
                .parse()
                .map_err(|_| FrameError::Client("invalid story contribution action".into()))?;
            if let Some(request) = self.account.survival_story.contribute(id) {
                self.account.send_survival_story(request)?;
            }
        }
        Ok(())
    }

    fn close_story_window(&mut self) -> Result<(), FrameError> {
        let state = &mut self.account.survival_story;
        if state.confirming_reset {
            state.cancel_confirmation();
        } else if state.prestige_offer.is_some() {
            state.close_prestige();
        } else if let Some(close) = state.close_collector() {
            self.account.send_survival_story(close)?;
        }
        Ok(())
    }

    pub(crate) fn cancel_survival_story(&mut self) -> bool {
        let state = &mut self.account.survival_story;
        if state.confirming_reset {
            state.cancel_confirmation();
        } else if state.prestige_offer.is_some() {
            state.close_prestige();
        } else if let Some(close) = state.close_collector() {
            if let Err(error) = self.account.send_survival_story(close) {
                godot_error!("Close story contribution window: {error}");
            }
        } else {
            return false;
        }
        true
    }
}
