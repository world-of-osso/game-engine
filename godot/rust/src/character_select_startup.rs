//! Projects a saved-token session onto character select, without a LoginUI.

use game_engine_session::{SavedTokenStartup, SessionScreen};
use game_engine_ui_model::{
    char_select_component::CampsitePreview,
    char_select_startup_component::{
        CANCEL_STARTUP, CharacterSelectNotice, CharacterSelectStartupView,
        character_select_startup_screen,
    },
};
use godot::{
    obj::{NewAlloc, WithBaseField},
    prelude::{Gd, Vector2},
};

use crate::{GameClient, frame_error::FrameError, ui::RegistryUi};

pub(super) struct CharacterSelectStartupUi {
    pub ui: Gd<RegistryUi>,
    view: CharacterSelectStartupView,
    campsite_art: Option<CampsitePreview>,
}

impl GameClient {
    pub(super) fn open_character_select_startup(&mut self) -> Result<(), String> {
        let campsites = self.campsites.wait().as_ref().map_err(Clone::clone)?;
        let campsite_art = campsites
            .scenes
            .first()
            .and_then(|scene| scene.preview_image);
        let view = CharacterSelectStartupView {
            notice: self.character_select_startup_notice(),
            backdrop: campsite_art,
            cover_incomplete_scene: true,
        };
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("CharacterSelectStartupUI");
        self.base_mut().add_child(&ui);
        let result = ui
            .bind_mut()
            .show_standalone_screen(view.clone(), character_select_startup_screen);
        if let Err(error) = result {
            ui.free();
            return Err(error);
        }
        self.character_select_startup_ui = Some(CharacterSelectStartupUi {
            ui,
            view,
            campsite_art,
        });
        Ok(())
    }

    pub(super) fn close_character_select_startup(&mut self) {
        if let Some(startup) = self.character_select_startup_ui.take() {
            startup.ui.free();
        }
    }

    fn character_select_startup_notice(&self) -> CharacterSelectNotice {
        match self
            .account
            .session
            .saved_token_startup()
            .expect("saved-token startup")
        {
            SavedTokenStartup::Connecting => CharacterSelectNotice::Connecting,
            SavedTokenStartup::RetrievingCharacterList => {
                CharacterSelectNotice::RetrievingCharacterList
            }
            SavedTokenStartup::Failed => CharacterSelectNotice::Error(
                self.account
                    .session
                    .feedback
                    .clone()
                    .expect("startup failure message"),
            ),
        }
    }

    pub(super) fn sync_character_select_startup(&mut self, delta: f32) -> Result<(), String> {
        let notice = self.character_select_startup_notice();
        let startup = self
            .character_select_startup_ui
            .as_mut()
            .ok_or("Missing character select startup UI")?;
        // A fast combined auth/roster reply can arrive after the camp is ready. Publish
        // the retrieval view before allowing a later frame to reveal the roster.
        let retrieval_shown = startup.view.notice == CharacterSelectNotice::RetrievingCharacterList;
        if notice == CharacterSelectNotice::RetrievingCharacterList
            && retrieval_shown
            && self.character_preview.is_ready()
            && self.character_ui.is_some()
        {
            self.account.session.finish_saved_token_startup();
            self.close_character_select_startup();
            self.set_account_ui_visibility(SessionScreen::CharacterSelect);
            return Ok(());
        }
        let cover_incomplete_scene = !self.character_preview.background_ready();
        let view = CharacterSelectStartupView {
            notice,
            backdrop: startup.campsite_art.filter(|_| cover_incomplete_scene),
            cover_incomplete_scene,
        };
        if view != startup.view {
            startup.ui.bind_mut().set_state(view.clone())?;
            startup.view = view;
        }
        if let Some(mut spinner) = startup
            .ui
            .bind()
            .frame_control("CharSelectGlueDialogSpinner")
        {
            // Retail SpinnerTemplate turns once every two seconds. This only animates
            // the existing Control; it does not change the dialog's lifetime.
            spinner.set_pivot_offset(Vector2::splat(15.0));
            spinner.set_rotation(
                (spinner.get_rotation() + delta * std::f32::consts::PI)
                    .rem_euclid(std::f32::consts::TAU),
            );
        }
        Ok(())
    }

    pub(super) fn poll_character_select_startup_actions(&mut self) -> Result<(), FrameError> {
        let Some(startup) = self.character_select_startup_ui.as_mut() else {
            return Ok(());
        };
        if startup.ui.bind_mut().pop_action().to_string() == CANCEL_STARTUP
            && self.can_cancel_character_select_startup()
        {
            self.logout_account()?;
        }
        Ok(())
    }

    pub(super) fn can_cancel_character_select_startup(&self) -> bool {
        matches!(
            self.account.session.saved_token_startup(),
            Some(SavedTokenStartup::Connecting | SavedTokenStartup::Failed)
        )
    }

    pub(super) fn logout_account(&mut self) -> Result<(), FrameError> {
        self.launcher_login_name = None;
        for event in self.account.logout_account()? {
            self.apply_account_event(event)?;
        }
        Ok(())
    }
}
