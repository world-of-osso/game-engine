//! Apply saved offsets to calculated rectangles, never to authored frame fields.
//! Every sync starts from authored bounds: reset, relog and scale changes cannot accumulate drift.
use game_engine_ui_model::hud_edit::{Placements, clamp_position, top_left};
use game_engine_ui_model::hud_edit_elements::EDIT_MODE_ELEMENTS;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use ui_toolkit::{anchor::AnchorTarget, layout::LayoutRect, registry::FrameRegistry};

thread_local! {
    static PLACEMENTS: RefCell<Placements> = const { RefCell::new(Placements::new()) };
    static EDITOR_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static SHOW_SYSTEMS: RefCell<BTreeMap<String, bool>> = const { RefCell::new(BTreeMap::new()) };
}

pub(crate) fn publish_editor_active(active: bool) {
    EDITOR_ACTIVE.with(|value| value.set(active));
}

pub(crate) fn publish_account_settings(settings: BTreeMap<String, bool>) {
    SHOW_SYSTEMS.with(|value| *value.borrow_mut() = settings);
}

pub(super) fn editor_active() -> bool {
    EDITOR_ACTIVE.with(Cell::get)
}

pub(crate) fn publish_placements(placements: Placements) {
    PLACEMENTS.with(|active| *active.borrow_mut() = placements);
}

pub(super) fn apply_active_placements(
    registry: &FrameRegistry,
    bounds: &mut HashMap<u64, LayoutRect>,
) {
    PLACEMENTS.with(|active| apply_placements(registry, bounds, &active.borrow()));
}

pub(crate) fn apply_placements(
    registry: &FrameRegistry,
    bounds: &mut HashMap<u64, LayoutRect>,
    placements: &Placements,
) {
    let deltas: HashMap<_, _> = EDIT_MODE_ELEMENTS
        .iter()
        .filter_map(|element| {
            let saved = placements.get(element.key)?;
            let id = registry.get_by_name(element.frame_name)?;
            let footprint = selection_frame_id(registry, element.key, id)?;
            let rect = bounds.get(&footprint)?;
            let size = [rect.width, rect.height];
            let screen = [registry.screen_width, registry.screen_height];
            let at = clamp_position(top_left(*saved, size, screen), size, screen);
            Some((id, [at[0] - rect.x, at[1] - rect.y]))
        })
        .collect();
    if deltas.is_empty() {
        return;
    }
    for (id, rect) in bounds.iter_mut() {
        if let Some([x, y]) = inherited_delta(registry, *id, &deltas) {
            rect.x += x;
            rect.y += y;
        }
    }
}

fn inherited_delta(
    registry: &FrameRegistry,
    mut id: u64,
    deltas: &HashMap<u64, [f32; 2]>,
) -> Option<[f32; 2]> {
    loop {
        if let Some(delta) = deltas.get(&id) {
            return Some(*delta);
        }
        let frame = registry.get(id)?;
        if frame.anchor == AnchorTarget::Screen {
            return None;
        }
        id = frame.parent_id?;
    }
}

/// Mounted positive-size roots whose entire parent chain is visible.
pub(crate) fn collect_selection_boxes(
    registry: &FrameRegistry,
    selected: Option<&str>,
) -> Vec<game_engine_ui_model::hud_edit_component::EditModeSelectionBox> {
    EDIT_MODE_ELEMENTS
        .iter()
        .filter_map(|element| {
            let shown = SHOW_SYSTEMS.with(|settings| {
                game_engine_ui_model::hud_edit_component::mover_is_shown(
                    &settings.borrow(),
                    element.key,
                )
            });
            if !shown {
                return None;
            }
            let id = registry.get_by_name(element.frame_name)?;
            if !frame_is_visible(registry, id) {
                return None;
            }
            let footprint = selection_frame_id(registry, element.key, id)?;
            let rect = registry.get(footprint)?.layout_rect.as_ref()?;
            if rect.width <= 0.0 || rect.height <= 0.0 {
                return None;
            }
            let height = selection_height(registry, element.key, rect);
            Some(
                game_engine_ui_model::hud_edit_component::EditModeSelectionBox {
                    key: element.key.into(),
                    label: element.label.into(),
                    rect: [rect.x, rect.y, rect.width, height],
                    selected: selected == Some(element.key),
                    hovered: false,
                },
            )
        })
        .collect()
}

/// Forever's chat canvas deliberately extends beyond the screen to keep its inset
/// bronze skin corner-flush. Select and anchor that skin, but translate the canvas
/// and all descendants together so the authored inset and input geometry stay intact.
fn selection_frame_id(registry: &FrameRegistry, key: &str, root: u64) -> Option<u64> {
    if key == "chat_frame"
        && ui_toolkit::atlas::thread_skin() == ui_toolkit::atlas::ActiveSkin::Forever
    {
        registry.get_by_name(game_engine_ui_model::chat_frame_component::CHAT_FLARE_SKIN)
    } else {
        Some(root)
    }
}

/// The tracker frame here is content-height; Retail's container in its default position
/// is as tall as its parent allows, so the selection and its centred label cover that.
fn selection_height(registry: &FrameRegistry, key: &str, rect: &LayoutRect) -> f32 {
    let moved = PLACEMENTS.with(|active| active.borrow().contains_key(key));
    if key != "objective_tracker" || moved {
        return rect.height;
    }
    game_engine_ui_model::objective_tracker_component::default_position_height(
        ui_toolkit::atlas::thread_skin(),
        registry.screen_height,
        rect.y,
    )
}

pub(crate) fn frame_is_visible(registry: &FrameRegistry, mut id: u64) -> bool {
    loop {
        let Some(frame) = registry.get(id) else {
            return false;
        };
        if !frame.visible {
            return false;
        }
        let Some(parent) = frame.parent_id else {
            return true;
        };
        id = parent;
    }
}
