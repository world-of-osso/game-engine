//! Blizzard_SettingControls.lua:329–333, 571–576 and Blizzard_SettingsList.lua:43–47.
use crate::quest_art::DynName;
use ui_toolkit::{rsx, widget_def::Element};

pub(crate) const WIDTH: f32 = 635.0;
pub(crate) const HEIGHT: f32 = 26.0;
pub(crate) const GAP: f32 = 9.0;
pub(crate) const CONTROL_LEFT: f32 = WIDTH / 2.0 - 80.0;
const LABEL_LEFT: f32 = 37.0;
const LABEL_RIGHT: f32 = WIDTH / 2.0 - 85.0;
const LABEL_WIDTH: f32 = LABEL_RIGHT - LABEL_LEFT;
const LABEL_FONT: &str = "GameFontNormal";
const LABEL_HEIGHT: f32 = 16.0;
const LABEL_LINE_HEIGHT: f32 = 19.0;

pub(crate) struct Caption<'a> {
    text: &'a str,
    lines: usize,
}

impl<'a> Caption<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        let font = ui_toolkit::font_object::resolve_font_object(LABEL_FONT);
        let width = LABEL_WIDTH - 2.0; // Keep the glyph shadow clear of the column edge.
        let lines =
            crate::quest_art::wrapped_line_count_with_font(text, width, font.font, font.font_size);
        Self {
            text,
            lines: lines.max(1),
        }
    }

    fn height(&self) -> f32 {
        if self.lines == 1 {
            LABEL_HEIGHT
        } else {
            self.lines as f32 * LABEL_LINE_HEIGHT
        }
    }

    pub(crate) fn row_height(&self) -> f32 {
        self.height().max(HEIGHT)
    }

    pub(crate) fn element(&self, name: &str, top_align: bool) -> Element {
        let (top, translate_y) = if top_align {
            ("0%", "0%")
        } else {
            ("50%", "-50%")
        };
        let wrap = self.lines > 1;
        rsx! { fontstring {
            name:{DynName(name.into())},width:LABEL_WIDTH,height:{self.height()},
            text:self.text,font_object:LABEL_FONT,justify_h:"LEFT",word_wrap:wrap,max_lines:self.lines,
            pos_type:"absolute",left:LABEL_LEFT,top,translate_y
        } }
    }
}

pub(crate) fn section_heading(name: String, text: &str) -> Element {
    // SettingsListSearchCategoryTemplate (SettingsList.xml:65–79).
    rsx! { r#frame {
        name:{DynName(format!("{name}Header"))},width:WIDTH,height:45.0,
        fontstring {
            name:{DynName(name)},text,font_object:"GameFontNormalLarge",justify_h:"LEFT",justify_v:"TOP",
            word_wrap:false,max_lines:1,width:{WIDTH-32.0},height:21.0,left:16.0,top:16.0,pos_type:"absolute"
        }
    } }
}
