//! Retail GlueDialog over the login backdrop, before the roster can be shown.

use ui_toolkit::{rsx, screen::SharedContext, widget_def::Element};

use super::login::login_background;
use crate::ui::{
    strata::FrameStrata,
    widgets::font_string::{FontColor, GameFont},
};

pub const CONNECTING: &str = "Connecting"; // LOGIN_STATE_CONNECTING
pub const RETRIEVING_CHARACTER_LIST: &str = "Retrieving character list"; // CHAR_LIST_RETRIEVING
pub const CANCEL_STARTUP: &str = "cancel_saved_token_startup";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CharacterSelectNotice {
    Connecting,
    RetrievingCharacterList,
    Error(String),
}

impl CharacterSelectNotice {
    fn text(&self) -> &str {
        match self {
            Self::Connecting => CONNECTING,
            Self::RetrievingCharacterList => RETRIEVING_CHARACTER_LIST,
            Self::Error(error) => error,
        }
    }
}

pub fn character_select_startup_screen(ctx: &SharedContext) -> Element {
    let notice = ctx.get::<CharacterSelectNotice>().expect("startup notice");
    rsx! {
        r#frame { name: "CharSelectStartupBackground", stretch: true, mouse_enabled: true,
            strata: FrameStrata::Background,
            {login_background()}
        }
        {glue_dialog(notice)}
    }
}

const WIDTH: f32 = 512.0;
const TEXT_HEIGHT: f32 = 22.0;
const GOLD: FontColor = FontColor::new(1.0, 0.82, 0.0, 1.0);

fn glue_dialog(notice: &CharacterSelectNotice) -> Element {
    let retrieving = *notice == CharacterSelectNotice::RetrievingCharacterList;
    // GlueDialog.xml and GlueDialogMixin:Resize: +16 above the text, then
    // 25+30 for the spinner or 13+30+25 for a single button.
    let height = if retrieving { 93.0 } else { 106.0 };
    let text = notice.text();
    rsx! {
        r#frame { name: "CharSelectGlueDialog", width: WIDTH, height, strata: FrameStrata::Dialog,
            mouse_enabled: true, pos_type: "absolute", left: "50%", top: "50%",
            translate_x: "-50%", translate_y: "-50%",
            texture { name: "CharSelectGlueDialogBackground", width: "auto", height: "auto",
                texture_atlas: "UI-Frame-DialogBox-BackgroundTile", pos_type: "absolute",
                left: 8.0, right: 8.0, top: 9.0, bottom: 9.0, horiz_tile: true, vert_tile: true, }
            {crate::game_menu_main::sliced_atlas("CharSelectGlueDialogBorder", "UI-DiamondDialogBox-Border", [WIDTH,height], [32.0;4])}
            fontstring { name: "CharSelectGlueDialogText", width: 450.0, height: TEXT_HEIGHT,
                text, font: GameFont::FrizQuadrata, font_size: 18.0, font_color: GOLD,
                pos_type: "absolute", left: "50%", translate_x: "-50%", top: 23.0, }
            {if retrieving { retrieval_spinner() } else { cancel_button() }}
        }
    }
}

fn cancel_button() -> Element {
    rsx! {
        button { name: "CharSelectGlueDialogCancel", width: 200.0, height: 30.0,
            text: "Cancel", font_size: 14.0, onclick: CANCEL_STARTUP,
            pos_type: "absolute", left: "50%", translate_x: "-50%", bottom: 18.0, }
    }
}

fn retrieval_spinner() -> Element {
    use crate::quest_art::{named_atlas_texture, named_atlas_texture_blend};
    use ui_toolkit::widgets::texture::BlendMode;
    let bounds = (0.0, 0.0, 30.0, 30.0);
    rsx! {
        r#frame { name: "CharSelectGlueDialogSpinner", width: 30.0, height: 30.0,
            pos_type: "absolute", left: "50%", translate_x: "-50%", bottom: 16.0,
            {named_atlas_texture("CharSelectSpinnerRing".into(), "Spinner_Ring", bounds)}
            {named_atlas_texture_blend("CharSelectSpinnerSparks".into(), "Spinner_Sparks", bounds, BlendMode::Additive)}
        }
    }
}
