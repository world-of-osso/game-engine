//! Bind visible ripe world crops to their server plot, then replace their ADT doodads
//! with the farm plot model after harvest. The server's MDDF uniqueIds are authoritative.
use std::collections::BTreeMap;

use godot::classes::{Area3D, Node3D};
use godot::prelude::*;
use shared::protocol::SurvivalWorldFieldPlot;

use crate::targeting::attach_pick_area;
use crate::terrain::objects::TerrainObjects;
use crate::unit_pick::UNIT_ID_META;

const PICK_AREA: &str = "UnitPick";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DoodadState {
    plot_object: u64,
    hidden: bool,
}

/// The world-field doodads the client has heard about.
#[derive(Default)]
pub(crate) struct SurvivalWorldFields {
    doodads: BTreeMap<u32, DoodadState>,
    dirty: bool,
    terrain_epoch: Option<u64>,
}

impl SurvivalWorldFields {
    pub fn receive(&mut self, field: SurvivalWorldFieldPlot) {
        let next = DoodadState {
            plot_object: field.plot.object,
            hidden: field.hide_doodads,
        };
        for unique_id in field.doodad_unique_ids {
            if self.doodads.get(&unique_id) == Some(&next) {
                continue;
            }
            self.doodads.insert(unique_id, next);
            self.dirty = true;
        }
    }

    pub fn update(&mut self, objects: &mut TerrainObjects) -> Result<(), String> {
        let epoch = objects.surface_epoch();
        if !self.dirty && self.terrain_epoch == Some(epoch) {
            return Ok(());
        }
        let errors: Vec<String> = self
            .doodads
            .iter()
            .filter_map(|(&unique_id, &state)| {
                apply_doodad_state(objects, unique_id, state)
                    .err()
                    .map(|error| format!("MDDF {}: {error}", unique_id))
            })
            .collect();
        self.terrain_epoch = Some(objects.surface_epoch());
        self.dirty = false;
        if errors.is_empty() {
            Ok(())
        } else {
            Err(format!("Survival world fields: {}", errors.join("; ")))
        }
    }

    /// A world or mode switch removes the old doodad overrides and pick areas.
    pub fn reset(&mut self, objects: &mut TerrainObjects) {
        for (&unique_id, state) in &self.doodads {
            if let Some(node) = objects.doodad_node(unique_id) {
                remove_pick_area(&node);
            }
            if state.hidden {
                objects.set_doodad_suppressed(unique_id, false);
            }
        }
        self.doodads.clear();
        self.dirty = false;
        self.terrain_epoch = None;
    }
}

fn apply_doodad_state(
    objects: &mut TerrainObjects,
    unique_id: u32,
    state: DoodadState,
) -> Result<(), String> {
    let Some(node) = objects.doodad_node(unique_id) else {
        return Ok(());
    };
    if state.hidden {
        remove_pick_area(&node);
        objects.set_doodad_suppressed(unique_id, true);
        return Ok(());
    }
    objects.set_doodad_suppressed(unique_id, false);
    if pick_area_matches(&node, state.plot_object) {
        return Ok(());
    }
    remove_pick_area(&node);
    attach_pick_area(&node, state.plot_object)
}

fn pick_area_matches(visual: &Gd<Node3D>, plot_object: u64) -> bool {
    let Some(mut area) = visual
        .find_child_ex(PICK_AREA)
        .owned(false)
        .done()
        .and_then(|node| node.try_cast::<Area3D>().ok())
    else {
        return false;
    };
    area.get_meta(UNIT_ID_META).to::<i64>() == plot_object as i64
}

fn remove_pick_area(visual: &Gd<Node3D>) {
    let Some(mut area) = visual
        .find_child_ex(PICK_AREA)
        .owned(false)
        .done()
        .and_then(|node| node.try_cast::<Area3D>().ok())
    else {
        return;
    };
    area.free();
}

impl crate::GameClient {
    pub(crate) fn update_survival_world_fields(&mut self) -> Result<(), String> {
        self.survival_world_fields.update(&mut self.world_objects)
    }
}
