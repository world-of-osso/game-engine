use game_engine_session::SessionScreen;
use game_engine_ui_model::survival_zone_text::ZoneTextFade;
use game_engine_ui_survival::zone_text::ZONE_TEXT_FRAME;
use godot::prelude::*;

use crate::{GameClient, ui::RegistryUi};

#[derive(Default)]
pub(crate) struct SurvivalZoneText {
    pending: Option<String>,
    ui: Option<Gd<RegistryUi>>,
    fade: ZoneTextFade,
}

impl SurvivalZoneText {
    pub(crate) fn queue(&mut self, name: String) {
        self.hide();
        self.pending = Some(name);
    }

    fn hide(&mut self) {
        if let Some(ui) = self.ui.take() {
            ui.free();
        }
        self.fade = ZoneTextFade::default();
    }
}

impl GameClient {
    pub(crate) fn update_survival_zone_text(&mut self, delta: f32) -> Result<(), String> {
        let banner = &mut self.survival_zone_text;
        let screen = self.account.session.screen;
        if screen != SessionScreen::InWorld {
            banner.hide();
            if screen != SessionScreen::Loading {
                banner.pending = None;
            }
            return Ok(());
        }
        if let Some(name) = banner.pending.take() {
            return self.attach_survival_zone_text(name);
        }
        if let Some(ui) = &mut banner.ui {
            match banner.fade.advance(delta) {
                Some(alpha) => ui.bind_mut().set_frame_alpha(ZONE_TEXT_FRAME, alpha)?,
                None => banner.hide(),
            }
        }
        Ok(())
    }

    fn attach_survival_zone_text(&mut self, name: String) -> Result<(), String> {
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("SurvivalZoneText");
        self.base_mut().add_child(&ui);
        let built = {
            let mut registry = ui.bind_mut();
            registry
                .show_zone_text(name)
                .and_then(|()| registry.set_frame_alpha(ZONE_TEXT_FRAME, 0.0))
        };
        if let Err(error) = built {
            ui.free();
            return Err(error);
        }
        self.survival_zone_text.ui = Some(ui);
        Ok(())
    }
}
