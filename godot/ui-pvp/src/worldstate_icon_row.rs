//! Retail UIWidgetTemplateDoubleStateIconRow (visualization type 14).
use game_engine_ui_model::quest_art::{DynName, named_atlas_texture};
use ui_toolkit::{atlas::get_region, rsx, widget_def::Element};

use super::worldstate_widgets::Widget;

const REQ_SHOWN: u32 = 219;
const FIRST_ICON_INSET: f32 = 7.0;
const BETWEEN_ICONS: f32 = 1.0;

// UiWidgetVisTypeDataReq type 14: (icon state, state 1 tooltip, state 2 tooltip).
const LEFT: [(u32, u32, u32); 5] = [
    (220, 221, 240),
    (222, 223, 241),
    (224, 225, 242),
    (226, 227, 243),
    (228, 229, 244),
];
const RIGHT: [(u32, u32, u32); 5] = [
    (230, 231, 245),
    (232, 233, 246),
    (234, 235, 247),
    (236, 237, 248),
    (238, 239, 249),
];

struct Icon {
    name: String,
    atlas: String,
    tooltip: String,
    width: f32,
    height: f32,
}

impl Widget {
    fn icon(
        &self,
        side: &str,
        index: usize,
        requirements: (u32, u32, u32),
        state: impl Fn(u32) -> Option<i32>,
    ) -> Option<Icon> {
        let (state_req, tooltip_one, tooltip_two) = requirements;
        let value = self.value(state_req, &state)?;
        let tooltip_req = match value {
            1 => tooltip_one,
            2 => tooltip_two,
            _ => return None,
        };
        let atlas = format!("{}-{side}Icon{}-state{value}", self.kit, index + 1);
        let region = get_region(&atlas)?;
        Some(Icon {
            name: format!("WorldStateWidget{}{side}Icon{}", self.id, index + 1),
            atlas,
            tooltip: self.strings.get(&tooltip_req).cloned().unwrap_or_default(),
            width: region.width,
            height: region.height,
        })
    }
}

impl Icon {
    fn render(self, left: f32, top: f32) -> Element {
        let width = self.width;
        let height = self.height;
        let art = named_atlas_texture(
            format!("{}Art", self.name),
            &self.atlas,
            (0.0, 0.0, width, height),
        );
        let mouse_enabled = !self.tooltip.is_empty();
        rsx! { r#frame {
            name: {DynName(self.name)}, width, height, left, top, pos_type: "absolute",
            mouse_enabled, tooltip_text: {self.tooltip.as_str()}, tooltip_wrap: true,
            {art}
        } }
    }
}

fn render_side(
    widget: &Widget,
    left_side: bool,
    center: f32,
    top: f32,
    state: impl Fn(u32) -> Option<i32>,
) -> (Element, f32) {
    let (side, requirements, direction) = if left_side {
        ("left", LEFT, -1.0)
    } else {
        ("right", RIGHT, 1.0)
    };
    let mut edge = center + direction * FIRST_ICON_INSET;
    let mut height = 0.0_f32;
    let mut children = Element::new();
    for (index, reqs) in requirements.into_iter().enumerate() {
        let Some(icon) = widget.icon(side, index, reqs, &state) else {
            continue;
        };
        let left = if left_side { edge - icon.width } else { edge };
        edge += direction * (icon.width + BETWEEN_ICONS);
        height = height.max(icon.height);
        children.extend(icon.render(left, top));
    }
    (children, height)
}

pub(super) fn render(
    widget: &Widget,
    center: f32,
    top: f32,
    state: &impl Fn(u32) -> Option<i32>,
) -> (Element, f32) {
    if !widget.is_visible(state) {
        return (vec![], 0.0);
    }
    if widget.has_source(REQ_SHOWN) && widget.value(REQ_SHOWN, state) != Some(1) {
        return (vec![], 0.0);
    }
    let (mut left, left_height) = render_side(widget, true, center, top, state);
    let (right, right_height) = render_side(widget, false, center, top, state);
    left.extend(right);
    (left, left_height.max(right_height).max(1.0))
}
