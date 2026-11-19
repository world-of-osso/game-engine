//! Projects a saved-token session onto character select, without a LoginUI.

use game_engine_session::{SavedTokenStartup, SessionScreen};
use game_engine_ui_model::char_select_startup_component::{
    CANCEL_STARTUP, CharacterSelectNotice, character_select_startup_screen,
};
use godot::{
    obj::{NewAlloc, WithBaseField},
    prelude::{Gd, Vector2},
};

use crate::{GameClient, frame_error::FrameError, ui::RegistryUi};

pub(super) struct CharacterSelectStartupUi {
    pub ui: Gd<RegistryUi>,
    notice: CharacterSelectNotice,
}

impl GameClient {
    pub(super) fn open_character_select_startup(&mut self) -> Result<(), String> {
        let notice = self.character_select_startup_notice();
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("CharacterSelectStartupUI");
        ui.set_visible(false);
        self.base_mut().add_child(&ui);
        let result = ui
            .bind_mut()
            .show_login_glue(notice.clone(), character_select_startup_screen);
        if let Err(error) = result {
            ui.free();
            return Err(error);
        }
        self.character_select_startup_ui = Some(CharacterSelectStartupUi { ui, notice });
        Ok(())
    }

    /// Publish the first complete glue frame before processing authentication replies.
    pub(super) fn presenting_initial_glue(&mut self) -> bool {
        let Some(startup) = self.character_select_startup_ui.as_mut() else {
            return false;
        };
        if startup.ui.is_visible() {
            return false;
        }
        if !startup.ui.bind().waiting_for_art() {
            startup.ui.set_visible(true);
        }
        true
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
        let retrieval_shown = startup.notice == CharacterSelectNotice::RetrievingCharacterList
            && !startup.ui.bind().waiting_for_art();
        let roster_ready = self.character_ui.is_some() && self.character_preview.is_ready();
        if notice == CharacterSelectNotice::RetrievingCharacterList
            && retrieval_shown
            && roster_ready
        {
            self.account.session.finish_saved_token_startup();
            self.close_character_select_startup();
            self.set_account_ui_visibility(SessionScreen::CharacterSelect);
            return Ok(());
        }
        if notice != startup.notice {
            startup.ui.bind_mut().set_state(notice.clone())?;
            startup.notice = notice;
        }
        if let Some(mut spinner) = startup
            .ui
            .bind()
            .frame_control("CharSelectGlueDialogSpinner")
        {
            // Retail SpinnerTemplate turns once every two seconds. This only animates
            // the existing Control; it does not change the dialog's lifetime.
            spinner.set_pivot_offset(Vector2::splat(15.0));
            let rotation = spinner.get_rotation() + delta * std::f32::consts::PI;
            spinner.set_rotation(rotation.rem_euclid(std::f32::consts::TAU));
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
