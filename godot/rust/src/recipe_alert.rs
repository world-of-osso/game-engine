//! Project the common recipe acknowledgement onto chat, the alert stack and native audio.

use game_engine_core::ui_sound_kits::{
    RECIPE_LEARN, UI_PROFESSIONS_NEW_RECIPE_LEARNED_TOAST, ui_sound_kit,
};
use game_engine_session::SessionScreen;
use game_engine_ui_professions::recipe_alert::{
    ART, RecipeAlertView, RecipeAlerts, RecipeTarget, RecipeToast, ToastAnimation, frame_name,
};
use godot::prelude::*;
use shared::protocol::RecipeLearned;

use crate::{GameClient, frame_error::FrameError, ui::RegistryUi};

#[derive(Default)]
pub(super) struct RecipeAlertHost {
    model: RecipeAlerts,
    ui: Option<Gd<RegistryUi>>,
    animations: Vec<ToastAnimation>,
    view: RecipeAlertView,
}

impl RecipeAlertHost {
    pub(super) fn reset(&mut self) {
        if let Some(ui) = self.ui.take() {
            ui.free();
        }
        *self = Self::default();
    }

    pub(super) fn visit_uis(
        &mut self,
        visit: &mut impl FnMut(&mut Gd<RegistryUi>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.ui.as_mut().map_or(Ok(()), visit)
    }

    fn poll_input(&mut self) -> Option<RecipeTarget> {
        let mut ui = self.ui.as_mut()?.bind_mut();
        let clicked = ui.pop_action().to_string().parse::<usize>().ok();
        let target = clicked
            .and_then(|index| self.model.playing().get(index))
            .map(|playing| playing.toast.target);
        while let Some((action, right, _)) = ui.pop_alt_click() {
            if right && let Ok(index) = action.parse::<usize>() {
                self.model.dismiss(index);
            }
        }
        target
    }

    fn hovered_index(&self, cursor: Vector2) -> Option<usize> {
        let ui = self.ui.as_ref()?.bind();
        (0..self.model.playing().len()).find(|&index| {
            let Some([x, y, w, h]) = ui.frame_viewport_rect(&frame_name(index)) else {
                return false;
            };
            Rect2::new(Vector2::new(x, y), Vector2::new(w, h)).contains_point(cursor)
        })
    }
}

impl GameClient {
    pub(super) fn receive_recipe_learned(&mut self, event: RecipeLearned) -> Result<(), String> {
        let toast = RecipeToast::from(event);
        self.chat.model.receive_system_line(&toast.chat_line());
        self.recipe_alerts.model.enqueue(toast);
        self.play_recipe_sound(RECIPE_LEARN)
    }

    // Both DB2 Oggs are in the packed raw sound cache, not the UI-click aliases.
    fn play_recipe_sound(&mut self, id: u32) -> Result<(), String> {
        let kit = ui_sound_kit(id).expect("recipe feedback SoundKit");
        self.play_world_sound_kit(kit)
    }

    pub(super) fn update_recipe_alerts(&mut self, delta: f32) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::InWorld {
            return Ok(());
        }
        if let Some(target) = self.recipe_alerts.poll_input() {
            self.open_learned_recipe(target)?;
        }
        let hover = self.base().get_viewport().and_then(|viewport| {
            self.recipe_alerts
                .hovered_index(viewport.get_mouse_position())
        });
        let shown = self.recipe_alerts.model.advance(delta, hover);
        self.sync_recipe_alerts()?;
        for _ in 0..shown {
            self.play_recipe_sound(UI_PROFESSIONS_NEW_RECIPE_LEARNED_TOAST)?;
        }
        Ok(())
    }

    fn sync_recipe_alerts(&mut self) -> Result<(), String> {
        if self.recipe_alerts.model.playing().is_empty() {
            if let Some(ui) = self.recipe_alerts.ui.take() {
                ui.free();
            }
            self.recipe_alerts.animations.clear();
            self.recipe_alerts.view.0.clear();
            return Ok(());
        }
        self.sync_recipe_alert_view()?;
        self.project_recipe_animations()
    }

    fn sync_recipe_alert_view(&mut self) -> Result<(), String> {
        let toasts = self
            .recipe_alerts
            .model
            .playing()
            .iter()
            .map(|playing| &playing.toast);
        if toasts.clone().eq(self.recipe_alerts.view.0.iter()) {
            return Ok(());
        }
        let view = RecipeAlertView(toasts.cloned().collect());
        self.extract_art(ART);
        for toast in &view.0 {
            self.drawable_fdid(toast.icon_fdid);
        }
        if let Some(ui) = &mut self.recipe_alerts.ui {
            ui.bind_mut().set_state(view.clone())?;
        } else {
            self.attach_recipe_alerts(view.clone())?;
        }
        self.recipe_alerts.view = view;
        self.recipe_alerts.animations.clear();
        Ok(())
    }

    fn attach_recipe_alerts(&mut self, view: RecipeAlertView) -> Result<(), String> {
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("RecipeLearnedAlertUI");
        ui.bind_mut().set_canvas_layer_base(10);
        self.base_mut().add_child(&ui);
        let shown = {
            let mut host = ui.bind_mut();
            host.set_ui_scale(self.effective_ui_scale())
                .and_then(|()| host.show_recipe_alerts(view))
        };
        if let Err(error) = shown {
            ui.free();
            return Err(error);
        }
        self.recipe_alerts.ui = Some(ui);
        Ok(())
    }

    fn project_recipe_animations(&mut self) -> Result<(), String> {
        let alerts = &mut self.recipe_alerts;
        let animations: Vec<_> = alerts
            .model
            .playing()
            .iter()
            .map(|toast| toast.animation())
            .collect();
        if animations == alerts.animations {
            return Ok(());
        }
        let ui = alerts.ui.as_mut().expect("recipe alerts attached");
        ui.bind_mut()
            .patch_frames(animations.iter().enumerate().flat_map(animation_patches))?;
        alerts.animations = animations;
        Ok(())
    }
}

fn animation_patches(
    (index, animation): (usize, &ToastAnimation),
) -> [(String, Vec<(&'static str, String)>); 3] {
    let frame = frame_name(index);
    [
        (frame.clone(), vec![("alpha", animation.alpha.to_string())]),
        (
            format!("{frame}Glow"),
            vec![("alpha", animation.glow_alpha.to_string())],
        ),
        (
            format!("{frame}Shine"),
            vec![
                ("alpha", animation.shine_alpha.to_string()),
                ("left", animation.shine_left.to_string()),
            ],
        ),
    ]
}
