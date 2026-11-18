//! Retail `Blizzard_FrameXML/Mainline/ZoneText.xml:4-15` (ZoneTextFrame, ZoneTextString).

use game_engine_ui_model::ui::{
    strata::FrameStrata,
    widgets::font_string::{FontColor, GameFont},
};
use ui_toolkit::{rsx, screen::SharedContext, widget_def::Element};

pub const ZONE_TEXT_FRAME: &str = "ZoneTextFrame";
const ZONE_FRAME_SIZE: f32 = 128.0;
const ZONE_FRAME_TOP: f32 = 128.0;
const ZONE_TEXT_WIDTH: f32 = 512.0;
// ZoneTextFont in GameFontStyles.xml → SystemFont_OutlineThick_WTF in GameFonts.xml.
const ZONE_FONT_SIZE: f32 = 32.0;
const ZONE_FONT_COLOR: FontColor = FontColor::new(1.0, 0.9294, 0.7607, 1.0);

pub fn zone_text_screen(ctx: &SharedContext) -> Element {
    let name = ctx.get::<String>().expect("survival world name in context");
    rsx! {
        r#frame {
            name: "ZoneTextFrame",
            width: ZONE_FRAME_SIZE, height: ZONE_FRAME_SIZE,
            pos_type: "absolute", top: ZONE_FRAME_TOP, left: "50%", translate_x: "-50%",
            strata: FrameStrata::Low, mouse_enabled: false,
            fontstring {
                name: "ZoneTextString", text: {name.as_str()},
                pos_type: "absolute", left: "50%", top: "50%",
                translate_x: "-50%", translate_y: "-50%",
                width: ZONE_TEXT_WIDTH, height: ZONE_FONT_SIZE,
                justify_h: "CENTER", justify_v: "MIDDLE",
                font: GameFont::FrizQuadrata, font_size: ZONE_FONT_SIZE,
                font_color: ZONE_FONT_COLOR, outline: "THICKOUTLINE", mouse_enabled: false,
            }
        }
    }
}
