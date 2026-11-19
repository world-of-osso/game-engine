//! Blizzard_SharedXML/Shared/Slider/MinimalSlider.xml:3–90 and MinimalSlider.lua:94–142.
use super::{DynName, slider_action};
use crate::options_menu_data::{parse_slider_action, slider_increment};
use ui_toolkit::{atlas, rsx, widget_def::Element};

pub(super) const WIDTH: f32 = 250.0;
const HEIGHT: f32 = 40.0;
const STEPPER_GUTTER: f32 = 19.0;
const STEPPER_GAP: f32 = 4.0;
const VALUE_GAP: f32 = 25.0;
// Projected absolute FontStrings need an explicit extent. This also fits the compact cells.
const VALUE_WIDTH: f32 = 42.0;
const VALUE_HEIGHT: f32 = 18.0;
const TRACK_HEIGHT: f32 = 19.0;
const CAP_WIDTH: f32 = 11.0;
const THUMB_WIDTH: f32 = 20.0;

pub(super) struct OptionsSlider<'a> {
    pub key: &'a str,
    pub value: f32,
    pub bounds: (f32, f32),
    pub left: f32,
    pub width: f32,
    /// Settings sliders have steppers and a RIGHT formatter. Compact RGB channels
    /// are the bare MinimalSliderTemplate with no value/steppers in their cell.
    pub value_text: Option<&'a str>,
}

impl OptionsSlider<'_> {
    pub(super) fn element(&self) -> Element {
        let name = DynName(format!("MinimalSlider{}", self.key));
        let has_steppers = self.value_text.is_some();
        let inset = if has_steppers { STEPPER_GUTTER } else { 0.0 };
        let track_width = self.width - 2.0 * inset;
        let mut contents = self.track(inset, track_width);
        if let Some(value_text) = self.value_text {
            contents.extend(self.steppers(inset, track_width));
            contents.extend(self.caption(value_text, inset + track_width + VALUE_GAP));
        }
        // SettingsSliderControlMixin:OnLoad, Blizzard_SettingControls.lua:655–657.
        rsx! { r#frame {
            name:{name},width:self.width,height:HEIGHT,pos_type:"absolute",
            left:self.left,top:"50%",translate_y:"-50%",margin_top:-3.0,{contents}
        } }
    }

    fn track(&self, left: f32, width: f32) -> Element {
        let (min, max) = self.bounds;
        let percent = ((self.value - min) / (max - min)).clamp(0.0, 1.0);
        let name = format!("Slider{}", self.key);
        let action = slider_action(self.key);
        let mut contents = track_art(&name, width);
        contents.extend(art(
            &name,
            "Thumb",
            "Minimal_SliderBar_Button",
            percent * (width - THUMB_WIDTH),
        ));
        rsx! { slider {
            name:{DynName(name)},width,height:HEIGHT,value:self.value,min,max,mouse_enabled:true,
            onclick:{action.as_str()},pos_type:"absolute",left,top:0.0,{contents}
        } }
    }

    fn steppers(&self, track_left: f32, width: f32) -> Element {
        let field =
            parse_slider_action(&slider_action(self.key)).expect("registered Options slider");
        let half_step = slider_increment(field) / 2.0;
        let (min, max) = self.bounds;
        let back = stepper(
            self.key,
            false,
            track_left - STEPPER_GAP - 11.0,
            self.value <= min + half_step,
        );
        let next = stepper(
            self.key,
            true,
            track_left + width + STEPPER_GAP,
            self.value >= max - half_step,
        );
        back.into_iter().chain(next).collect()
    }

    fn caption(&self, text: &str, left: f32) -> Element {
        rsx! { fontstring {
            name:{DynName(format!("SliderValue{}",self.key))},text,font_object:"GameFontNormal",width:VALUE_WIDTH,height:VALUE_HEIGHT,
            justify_h:"LEFT",justify_v:"MIDDLE",left,top:{(HEIGHT-VALUE_HEIGHT)/2.0},pos_type:"absolute",word_wrap:false,max_lines:1
        } }
    }
}

fn track_art(name: &str, width: f32) -> Element {
    let mut contents = art(name, "TrackL", "Minimal_SliderBar_Left", 0.0);
    let middle = "_Minimal_SliderBar_Middle";
    let height = atlas::get_region(middle)
        .expect("MinimalSlider middle atlas")
        .height;
    contents.extend(rsx! { texture {
        name:{DynName(format!("{name}TrackC"))},width:{width-2.0*CAP_WIDTH},height,
        left:CAP_WIDTH,top:{(HEIGHT-height)/2.0},pos_type:"absolute",texture_atlas:middle,horiz_tile:true
    } });
    contents.extend(art(
        name,
        "TrackR",
        "Minimal_SliderBar_Right",
        width - CAP_WIDTH,
    ));
    contents
}

fn art(name: &str, suffix: &str, atlas_name: &str, left: f32) -> Element {
    let atlas = atlas::get_region(atlas_name).expect("MinimalSlider atlas member");
    rsx! { texture {
        name:{DynName(format!("{name}{suffix}"))},width:atlas.width,height:atlas.height,
        texture_atlas:atlas_name,left,top:{(HEIGHT-atlas.height)/2.0},pos_type:"absolute"
    } }
}

fn stepper(key: &str, forward: bool, left: f32, disabled: bool) -> Element {
    let (suffix, atlas, width, height, delta) = if forward {
        ("Forward", "Minimal_SliderBar_Button_Right", 9.0, 18.0, 1)
    } else {
        (
            "Back",
            "Minimal_SliderBar_Button_Left",
            11.0,
            TRACK_HEIGHT,
            -1,
        )
    };
    let name = format!("Slider{key}{suffix}");
    let action = format!("options_slider_step:{key}:{delta}");
    let alpha = if disabled { 0.5 } else { 1.0 };
    let mouse_enabled = !disabled;
    rsx! { button {
        name:{DynName(name.clone())},width,height,left,top:{(HEIGHT-height)/2.0},pos_type:"absolute",
        button_default_skin:false,disabled,mouse_enabled,onclick:{action.as_str()},
        texture { name:{DynName(format!("{name}Art"))},width,height,texture_atlas:atlas,alpha,desaturated:disabled }
    } }
}
