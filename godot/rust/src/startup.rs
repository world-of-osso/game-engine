//! Client startup intent, separate from Godot's window/renderer arguments.

use game_engine_core::{
    client_options_data::{LoginCredentials, load_login_credentials},
    realm_preset_data::RealmPreset,
    screen_arg_data::ScreenArg,
    startup_args_data::{StartupArgs, StartupTarget},
};
use game_engine_session::SessionScreen;
use game_engine_ui_model::char_create_component::CharCreateMode;
use godot::{
    classes::Os,
    obj::{Singleton, WithBaseField},
};

use crate::GameClient;

/// A panel `--screen` opens over its screen: `charcreate-customize`'s Customize mode or
/// `campsitepopup`'s character-select campsite panel.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StartupPanel {
    Customize,
    Campsites,
}

fn launcher_account_token() -> Option<String> {
    std::env::var("GAME_ENGINE_ACCOUNT_TOKEN").ok()
}

fn launcher_account_name() -> Option<String> {
    std::env::var("GAME_ENGINE_ACCOUNT_NAME").ok()
}

fn read_startup_arguments() -> Result<StartupArgs, String> {
    let arguments = Os::singleton()
        .get_cmdline_user_args()
        .to_vec()
        .into_iter()
        .map(|argument| argument.to_string())
        .collect::<Vec<_>>();
    StartupArgs::parse(&arguments)
}

impl GameClient {
    pub(super) fn poll_asset_startup(&mut self) -> bool {
        match self.resume_asset_startup() {
            Ok(ready) => ready,
            Err(error) => {
                godot::prelude::godot_error!("Cannot initialize client: {error}");
                self.base().get_tree().quit_ex().exit_code(1).done();
                false
            }
        }
    }

    fn resume_asset_startup(&mut self) -> Result<bool, String> {
        let Some(startup) = self.asset_startup.as_mut() else {
            return Ok(true);
        };
        let startup = startup.as_mut().map_err(|error| error.clone())?;
        let Some(result) = startup.poll() else {
            return Ok(false);
        };
        result?;
        self.asset_startup = None;
        self.initialize_sound();
        let _span = crate::profile::span(|| "startup.screens".to_owned());
        self.initialize_startup()?;
        self.sync_registry_ui_scale()?;
        Ok(true)
    }

    pub(super) fn initialize_startup(&mut self) -> Result<(), String> {
        let arguments = read_startup_arguments()?;
        let explicit_server = arguments.server.is_some();
        let launcher_token = launcher_account_token();
        if let Some(server) = arguments.server.as_deref() {
            self.server_hostname = RealmPreset::from_alias(server)
                .map(|preset| preset.hostname().to_owned())
                .unwrap_or_else(|| server.to_owned());
        } else if launcher_token.is_some() {
            self.server_hostname = RealmPreset::Prod.hostname().to_owned();
        }
        self.account.startup_options.preselected_name = arguments.character.clone();
        if self.eula_precedes_startup(arguments.target.as_ref()) {
            self.open_eula(arguments.target.is_none())?;
        } else {
            self.open_startup_target(&arguments, explicit_server)?;
        }
        if let Some(path) = arguments.js_script {
            crate::js_automation::attach(&mut self.to_gd(), std::path::Path::new(&path))?;
        }
        Ok(())
    }

    pub(super) fn open_post_eula_screen(&mut self, resume_saved_token: bool) -> Result<(), String> {
        self.client_options.accepted_eula = true;
        if resume_saved_token {
            self.connect_for_startup(None, false, false)
        } else {
            self.attach_login_ui()
        }
    }

    fn open_startup_target(
        &mut self,
        arguments: &StartupArgs,
        explicit_server: bool,
    ) -> Result<(), String> {
        match arguments.target {
            // A client embedded by a native fixture may already have started its own login.
            None if self.account.is_connected() => self.attach_login_ui(),
            None => self.connect_for_startup(None, false, false),
            Some(StartupTarget::Screen(screen)) => {
                self.start_requested_screen(screen, explicit_server, arguments)
            }
            Some(StartupTarget::Connecting) => {
                Err("--state connecting is not yet implemented in Godot".into())
            }
            Some(StartupTarget::Reconnecting) => {
                Err("--state reconnecting is not yet implemented in Godot".into())
            }
        }
    }

    fn start_requested_screen(
        &mut self,
        screen: ScreenArg,
        explicit_server: bool,
        arguments: &StartupArgs,
    ) -> Result<(), String> {
        match screen {
            ScreenArg::Login | ScreenArg::Eula => self.attach_login_ui(),
            ScreenArg::CharSelect => self.connect_for_startup(None, false, true),
            ScreenArg::CampsitePopup => {
                self.startup_panel = Some(StartupPanel::Campsites);
                self.connect_for_startup(None, false, true)
            }
            ScreenArg::InWorld => self.connect_for_startup(None, true, true),
            ScreenArg::CharCreate | ScreenArg::CharCreateCustomize => {
                self.startup_panel =
                    (screen == ScreenArg::CharCreateCustomize).then_some(StartupPanel::Customize);
                if explicit_server {
                    self.connect_for_startup(Some(SessionScreen::CharacterCreate), false, true)
                } else {
                    self.account.session.screen = SessionScreen::CharacterCreate;
                    self.show_account_screen(SessionScreen::CharacterCreate)
                }
            }
            ScreenArg::Loading => {
                use game_engine_ui_model::loading_component::LoadingArtwork;
                self.account.session.screen = SessionScreen::Loading;
                self.show_account_screen(SessionScreen::Loading)?;
                self.attach_loading_ui(LoadingArtwork::Glue)
            }
            ScreenArg::GameMenu | ScreenArg::OptionsMenu => {
                self.account.session.screen = SessionScreen::GameMenu;
                self.show_account_screen(SessionScreen::GameMenu)?;
                self.open_game_menu()?;
                if screen == ScreenArg::OptionsMenu {
                    self.show_game_menu_options()?;
                }
                Ok(())
            }
            ScreenArg::ParticleDebug => self.open_particle_debug(),
            ScreenArg::SkyboxDebug => self.open_skybox_debug(arguments),
            ScreenArg::M2Debug => self.open_m2_debug(),
            ScreenArg::SelectionDebug => self.open_selection_debug(),
            ScreenArg::DebugCharacter => self.open_debug_character(),
            ScreenArg::NameplateDebug => self.open_nameplate_debug(),
            _ => Err(format!(
                "--screen {} is not yet implemented in Godot",
                screen.as_cli_str()
            )),
        }
    }

    fn connect_for_startup(
        &mut self,
        screen: Option<SessionScreen>,
        enter_world: bool,
        use_configured_credentials: bool,
    ) -> Result<(), String> {
        self.account.startup_options.startup_screen = screen;
        self.account.startup_options.auto_enter_world = enter_world;
        let started = self.start_startup_account(use_configured_credentials)?;
        if self.account.session.saved_token_startup().is_some() {
            self.apply_screen_ui_layout(SessionScreen::CharacterSelect)?;
            return self.open_character_select_startup();
        }
        self.attach_login_ui()?;
        if started {
            self.reset_world()?;
            self.update_login_status("Connecting...", true, true)
        } else {
            self.show_session_feedback()
        }
    }

    fn start_startup_account(&mut self, use_configured_credentials: bool) -> Result<bool, String> {
        if let Some(token) = launcher_account_token() {
            self.launcher_login_name = self
                .account
                .connect_launcher(
                    &self.server_hostname,
                    &token,
                    launcher_account_name().as_deref(),
                )
                .map_err(|error| error.to_string())?;
            return Ok(self.launcher_login_name.is_some());
        }
        // Only explicit gameplay shortcuts auto-submit configured credentials.
        let credentials = use_configured_credentials.then(|| {
            load_login_credentials().unwrap_or(LoginCredentials {
                username: "admin".into(),
                password: "admin".into(),
            })
        });
        self.account
            .connect_startup(&self.server_hostname, credentials.as_ref())
            .map_err(|error| error.to_string())
    }

    /// Opens the requested startup panel once its screen is first shown.
    pub(super) fn apply_startup_panel(&mut self, screen: SessionScreen) -> Result<(), String> {
        match (self.startup_panel, screen) {
            (Some(StartupPanel::Customize), SessionScreen::CharacterCreate) => {
                let creation = self
                    .creation
                    .as_mut()
                    .ok_or("Startup customization has no creation state")?;
                creation.mode = CharCreateMode::Customize;
                self.startup_panel = None;
                self.sync_creation_ui()
            }
            (Some(StartupPanel::Campsites), SessionScreen::CharacterSelect) => {
                self.campsite.panel_visible = true;
                self.startup_panel = None;
                self.sync_campsite_state()
            }
            _ => Ok(()),
        }
    }
}
