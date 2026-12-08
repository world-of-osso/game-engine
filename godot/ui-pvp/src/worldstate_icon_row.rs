//! Retail UIWidgetTemplateDoubleStateIconRow (visualization type 14).
use std::collections::HashMap;
use std::sync::OnceLock;

use game_engine_core::csv_util::{Db2Row, read_db2_rows};
use game_engine_ui_model::paths::resolve_data_path;
use game_engine_ui_model::quest_art::{DynName, named_atlas_texture};
use ui_toolkit::{atlas::get_region, rsx, widget_def::Element};

const VIS_TYPE_DOUBLE_STATE_ICON_ROW: u32 = 14;
const REQ_SHOWN: u32 = 219;
const WORLD_STATE_SOURCE: u32 = 0;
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

#[derive(Default)]
struct IconRow {
    kit: String,
    states: HashMap<u32, u32>,
    tooltips: HashMap<u32, String>,
}

struct Catalog {
    by_map: HashMap<u32, Vec<u32>>,
    rows: HashMap<u32, IconRow>,
}

fn read_rows(
    table: &str,
    consume: impl FnMut(&Db2Row<'_>) -> Result<(), String>,
) -> Result<(), String> {
    read_db2_rows(
        &resolve_data_path(format!("db2/active/{table}.csv")),
        consume,
    )
}

fn load_rows() -> Result<HashMap<u32, IconRow>, String> {
    let mut kits = HashMap::<u32, String>::new();
    read_rows("UiTextureKit", |row| {
        kits.insert(row.parse("ID")?, row.field("KitPrefix")?.to_owned());
        Ok(())
    })?;
    let mut vis_kits = HashMap::new();
    read_rows("UiWidgetVisualization", |row| {
        if row.parse::<u32>("VisType")? == VIS_TYPE_DOUBLE_STATE_ICON_ROW {
            vis_kits.insert(row.parse::<u32>("ID")?, row.parse::<u32>("TextureKit")?);
        }
        Ok(())
    })?;
    let mut rows = HashMap::new();
    read_rows("UiWidget", |row| {
        let Some(kit_id) = vis_kits.get(&row.parse("VisID")?) else {
            return Ok(());
        };
        let id = row.parse("ID")?;
        let kit = kits
            .get(kit_id)
            .ok_or_else(|| format!("UiWidget {id}: missing texture kit {kit_id}"))?;
        rows.insert(
            id,
            IconRow {
                kit: kit.clone(),
                ..Default::default()
            },
        );
        Ok(())
    })?;
    Ok(rows)
}

fn load_catalog() -> Result<Catalog, String> {
    let mut rows = load_rows()?;
    read_rows("UiWidgetDataSource", |row| {
        let widget = row.parse("ParentWidgetID")?;
        if let Some(icon_row) = rows.get_mut(&widget)
            && row.parse::<u32>("SourceType")? == WORLD_STATE_SOURCE
        {
            icon_row
                .states
                .insert(row.parse("ReqID")?, row.parse("SourceID")?);
        }
        Ok(())
    })?;
    read_rows("UiWidgetStringSource", |row| {
        if let Some(icon_row) = rows.get_mut(&row.parse("ParentWidgetID")?) {
            icon_row
                .tooltips
                .insert(row.parse("ReqID")?, row.field("Value_lang")?.to_owned());
        }
        Ok(())
    })?;
    let mut by_map = HashMap::<u32, Vec<u32>>::new();
    read_rows("UiWidgetMap", |row| {
        let widget = row.parse("ParentWidgetID")?;
        if rows.contains_key(&widget) {
            by_map.entry(row.parse("MapID")?).or_default().push(widget);
        }
        Ok(())
    })?;
    Ok(Catalog { by_map, rows })
}

struct Icon {
    name: String,
    atlas: String,
    tooltip: String,
    width: f32,
    height: f32,
}

impl IconRow {
    fn icon(
        &self,
        widget: u32,
        side: &str,
        index: usize,
        requirements: (u32, u32, u32),
        state: impl Fn(u32) -> Option<i32>,
    ) -> Option<Icon> {
        let (state_req, tooltip_one, tooltip_two) = requirements;
        let value = state(*self.states.get(&state_req)?)?;
        let tooltip_req = match value {
            1 => tooltip_one,
            2 => tooltip_two,
            _ => return None,
        };
        let atlas = format!("{}-{side}Icon{}-state{value}", self.kit, index + 1);
        let region = get_region(&atlas)?;
        Some(Icon {
            name: format!("WorldStateWidget{widget}{side}Icon{}", index + 1),
            atlas,
            tooltip: self.tooltips.get(&tooltip_req).cloned().unwrap_or_default(),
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
    row: &IconRow,
    widget: u32,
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
        let Some(icon) = row.icon(widget, side, index, reqs, &state) else {
            continue;
        };
        let left = if left_side { edge - icon.width } else { edge };
        edge += direction * (icon.width + BETWEEN_ICONS);
        height = height.max(icon.height);
        children.extend(icon.render(left, top));
    }
    (children, height)
}

pub(super) fn render_for_map(
    map: u32,
    center: f32,
    top: f32,
    state: impl Fn(u32) -> Option<i32>,
) -> (Element, f32) {
    static CATALOG: OnceLock<Result<Catalog, String>> = OnceLock::new();
    let catalog = CATALOG
        .get_or_init(load_catalog)
        .as_ref()
        .expect("load Retail double-state icon rows");
    let widgets = catalog
        .by_map
        .get(&map)
        .expect("battleground needs an authored double-state icon row");
    let mut children = Element::new();
    let mut height = 0.0_f32;
    for &widget in widgets {
        let row = &catalog.rows[&widget];
        if let Some(source) = row.states.get(&REQ_SHOWN)
            && state(*source) != Some(1)
        {
            continue;
        }
        let (left, left_height) = render_side(row, widget, true, center, top + height, &state);
        let (right, right_height) = render_side(row, widget, false, center, top + height, &state);
        children.extend(left);
        children.extend(right);
        height += left_height.max(right_height).max(1.0);
    }
    (children, height)
}
