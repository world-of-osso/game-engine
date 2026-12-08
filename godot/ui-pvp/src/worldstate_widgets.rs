//! Retail widget membership, order and input bindings for the battleground HUD.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Once, OnceLock};

use game_engine_core::csv_util::{Db2Row, parse_csv_records, read_csv_text, read_db2_rows};
use game_engine_ui_model::paths::resolve_data_path;

use super::worldstate_expression::Expression;

const CAPTURE_BAR: u32 = 1;
const DOUBLE_STATE_ICON_ROW: u32 = 14;
const WORLD_STATE: u32 = 0;
const WORLD_STATE_EXPRESSION: u32 = 1;
const CLIENT_EXECUTABLE: &str = "1";

struct Catalog {
    maps: HashMap<u32, Vec<u32>>,
    widgets: HashMap<u32, Widget>,
}

pub(super) struct Widget {
    pub(super) id: u32,
    pub(super) kit: String,
    pub(super) strings: HashMap<u32, String>,
    order: i32,
    vis_type: u32,
    condition_id: u32,
    condition: Option<Arc<Expression>>,
    sources: HashMap<u32, Source>,
    unsupported: Option<String>,
    reported: Once,
}

enum Source {
    WorldState(u32),
    Expression(Arc<Expression>),
}

type Expressions = HashMap<u32, Result<Arc<Expression>, String>>;

impl Widget {
    pub(super) fn is_icon_row(&self) -> bool {
        self.vis_type == DOUBLE_STATE_ICON_ROW
    }

    pub(super) fn is_capture_bar(&self) -> bool {
        self.vis_type == CAPTURE_BAR
    }

    pub(super) fn is_visible(&self, state: &impl Fn(u32) -> Option<i32>) -> bool {
        if let Some(reason) = &self.unsupported {
            self.reported
                .call_once(|| eprintln!("UiWidget {} hidden: {reason}", self.id));
            return false;
        }
        self.condition
            .as_ref()
            .is_none_or(|condition| condition.evaluate(state) == Some(1))
    }

    pub(super) fn has_source(&self, requirement: u32) -> bool {
        self.sources.contains_key(&requirement)
    }

    pub(super) fn value(
        &self,
        requirement: u32,
        state: &impl Fn(u32) -> Option<i32>,
    ) -> Option<i32> {
        match self.sources.get(&requirement)? {
            Source::WorldState(id) => state(*id),
            Source::Expression(expression) => expression.evaluate(state),
        }
    }
}

pub(super) fn for_map(map_id: u32) -> impl Iterator<Item = &'static Widget> + Clone {
    static CATALOG: OnceLock<Result<Catalog, String>> = OnceLock::new();
    let catalog = CATALOG
        .get_or_init(load_catalog)
        .as_ref()
        .expect("load Retail battleground widgets");
    catalog
        .maps
        .get(&map_id)
        .into_iter()
        .flatten()
        .map(|id| &catalog.widgets[id])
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

fn load_catalog() -> Result<Catalog, String> {
    let mut maps = HashMap::<u32, Vec<u32>>::new();
    let mut ids = HashSet::<u32>::new();
    read_rows("UiWidgetMap", |row| {
        let id = row.parse("ParentWidgetID")?;
        maps.entry(row.parse("MapID")?).or_default().push(id);
        ids.insert(id);
        Ok(())
    })?;
    let mut widgets = load_widgets(&ids)?;
    let conditions = read_conditions(&widgets)?;
    let expressions = load_expressions()?;
    bind_sources(&mut widgets, &expressions)?;
    bind_conditions(&mut widgets, &conditions, &expressions);
    read_rows("UiWidgetStringSource", |row| {
        if let Some(widget) = widgets.get_mut(&row.parse("ParentWidgetID")?) {
            widget
                .strings
                .insert(row.parse("ReqID")?, row.field("Value_lang")?.to_owned());
        }
        Ok(())
    })?;
    for ids in maps.values_mut() {
        ids.retain(|id| widgets.contains_key(id));
        ids.sort_unstable_by_key(|id| (widgets[id].order, *id));
        ids.dedup();
    }
    Ok(Catalog { maps, widgets })
}

fn load_widgets(ids: &HashSet<u32>) -> Result<HashMap<u32, Widget>, String> {
    let mut kits = HashMap::<u32, String>::new();
    read_rows("UiTextureKit", |row| {
        kits.insert(row.parse("ID")?, row.field("KitPrefix")?.to_owned());
        Ok(())
    })?;
    let mut visualizations = HashMap::<u32, (u32, u32)>::new();
    read_rows("UiWidgetVisualization", |row| {
        let kind = row.parse("VisType")?;
        if matches!(kind, CAPTURE_BAR | DOUBLE_STATE_ICON_ROW) {
            visualizations.insert(row.parse("ID")?, (kind, row.parse("TextureKit")?));
        }
        Ok(())
    })?;
    let mut widgets = HashMap::new();
    read_rows("UiWidget", |row| {
        let id = row.parse("ID")?;
        if !ids.contains(&id) {
            return Ok(());
        }
        let Some(&(vis_type, kit_id)) = visualizations.get(&row.parse("VisID")?) else {
            return Ok(());
        };
        let kit = kits.get(&kit_id).cloned();
        let unsupported = kit
            .is_none()
            .then(|| format!("missing texture kit {kit_id}"));
        widgets.insert(
            id,
            Widget {
                id,
                kit: kit.unwrap_or_default(),
                strings: HashMap::new(),
                order: row.parse("OrderIndex")?,
                vis_type,
                condition_id: row.parse("PlayerConditionID")?,
                condition: None,
                sources: HashMap::new(),
                unsupported,
                reported: Once::new(),
            },
        );
        Ok(())
    })?;
    Ok(widgets)
}

fn bind_sources(
    widgets: &mut HashMap<u32, Widget>,
    expressions: &Expressions,
) -> Result<(), String> {
    read_rows("UiWidgetDataSource", |row| {
        let Some(widget) = widgets.get_mut(&row.parse("ParentWidgetID")?) else {
            return Ok(());
        };
        let requirement = row.parse("ReqID")?;
        let id = row.parse("SourceID")?;
        let source = match row.parse::<u32>("SourceType")? {
            WORLD_STATE => Ok(Source::WorldState(id)),
            WORLD_STATE_EXPRESSION => lookup_expression(expressions, id).map(Source::Expression),
            source => Err(format!("unsupported source type {source}")),
        };
        match source {
            Ok(source) => {
                widget.sources.insert(requirement, source);
            }
            Err(error) => {
                widget.unsupported.get_or_insert(error);
            }
        }
        Ok(())
    })
}

fn load_expressions() -> Result<Expressions, String> {
    let mut expressions = HashMap::new();
    read_rows("WorldStateExpression", |row| {
        let decoded = Expression::decode(row.field("Expression")?).map(Arc::new);
        expressions.insert(row.parse("ID")?, decoded);
        Ok(())
    })?;
    Ok(expressions)
}

fn lookup_expression(expressions: &Expressions, id: u32) -> Result<Arc<Expression>, String> {
    expressions
        .get(&id)
        .cloned()
        .ok_or_else(|| format!("missing WorldStateExpression {id}"))?
        .map_err(|error| format!("WorldStateExpression {id}: {error}"))
}

fn read_conditions(
    widgets: &HashMap<u32, Widget>,
) -> Result<HashMap<u32, Result<u32, String>>, String> {
    let needed: HashSet<_> = widgets
        .values()
        .map(|widget| widget.condition_id)
        .filter(|id| *id != 0)
        .collect();
    let path = resolve_data_path("db2/active/PlayerCondition.csv");
    let text = read_csv_text(&path).map_err(|error| format!("read {}: {error}", path.display()))?;
    let mut rows = parse_csv_records(&text).into_iter();
    let header = rows.next().ok_or("PlayerCondition has no header")?;
    let id_column = header
        .iter()
        .position(|key| key == "ID")
        .ok_or("PlayerCondition has no ID column")?;
    let mut conditions = HashMap::new();
    for row in rows {
        let id = row
            .get(id_column)
            .ok_or("PlayerCondition row has no ID")?
            .parse::<u32>()
            .map_err(|error| format!("PlayerCondition ID: {error}"))?;
        if needed.contains(&id) {
            conditions.insert(id, expression_only_condition(&header, &row));
        }
    }
    Ok(conditions)
}

fn expression_only_condition(header: &[String], row: &[String]) -> Result<u32, String> {
    if header.len() != row.len() {
        return Err("incomplete PlayerCondition row".into());
    }
    let mut expression = None;
    for (key, value) in header
        .iter()
        .map(String::as_str)
        .zip(row.iter().map(String::as_str))
    {
        match (key, value) {
            ("WorldStateExpressionID", _) => {
                expression = value.parse::<u32>().ok().filter(|id| *id != 0)
            }
            ("ID" | "Failure_description_lang", _) | ("Flags", CLIENT_EXECUTABLE | "0") => (),
            (
                "Gender"
                | "NativeGender"
                | "ChrSpecializationIndex"
                | "ChrSpecializationRole"
                | "PowerType"
                | "MinExpansionLevel"
                | "MaxExpansionLevel"
                | "MinExpansionTier"
                | "MaxExpansionTier",
                "-1",
            ) => (),
            (_, "0") => (),
            _ => return Err(format!("unsupported PlayerCondition field {key}={value}")),
        }
    }
    expression.ok_or_else(|| "missing PlayerCondition WorldStateExpressionID".into())
}

fn bind_conditions(
    widgets: &mut HashMap<u32, Widget>,
    conditions: &HashMap<u32, Result<u32, String>>,
    expressions: &Expressions,
) {
    for widget in widgets
        .values_mut()
        .filter(|widget| widget.condition_id != 0)
    {
        let id = widget.condition_id;
        let condition = conditions
            .get(&id)
            .cloned()
            .unwrap_or_else(|| Err("missing row".into()));
        match condition.and_then(|expression| lookup_expression(expressions, expression)) {
            Ok(condition) => widget.condition = Some(condition),
            Err(error) => {
                widget
                    .unsupported
                    .get_or_insert_with(|| format!("PlayerCondition {id}: {error}"));
            }
        }
    }
}
