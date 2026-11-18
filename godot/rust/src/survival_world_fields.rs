//! Bind visible ripe world crops to their server plot, then replace their ADT doodads
//! with the farm plot model after harvest. The server's MDDF uniqueIds are authoritative.
use std::collections::BTreeMap;

use godot::classes::{Area3D, Node3D};
use godot::prelude::*;
use shared::protocol::SurvivalWorldFieldPlot;

use crate::game_objects::{GameObjects, farm_visuals::FarmBlendClock};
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
    harvests: BTreeMap<u32, FarmBlendClock>,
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
            let previous = self.doodads.get(&unique_id).copied();
            // A harvested original crop never returns in this campaign. The older
            // field message can still be in flight when the replicated soil appears.
            if previous.is_some_and(|old| {
                old == next || (old.hidden && old.plot_object == next.plot_object)
            }) {
                continue;
            }
            self.doodads.insert(unique_id, next);
            if next.hidden
                && previous.is_some_and(|old| !old.hidden && old.plot_object == next.plot_object)
            {
                self.harvests.entry(unique_id).or_default();
            }
            self.dirty = true;
        }
    }

    /// A previously invisible anchor acquires its tilled model on harvest. This GO
    /// update and the field message travel separately; either can arrive first.
    fn reveal_soil(&mut self, plot: u64) {
        for (&unique_id, state) in &mut self.doodads {
            if state.plot_object == plot && !state.hidden {
                state.hidden = true;
                self.harvests.entry(unique_id).or_default();
                self.dirty = true;
            }
        }
    }

    fn advance_harvests(
        &mut self,
        objects: &mut TerrainObjects,
        game_objects: &GameObjects,
        delta: f32,
    ) {
        self.harvests.retain(|&unique_id, clock| {
            let plot = self.doodads[&unique_id].plot_object;
            if game_objects.is_invisible_farm_anchor(plot) {
                return true;
            }
            clock.advance(delta);
            if clock.finished() {
                objects.set_doodad_suppressed(unique_id, true);
                objects.set_doodad_farm_opacity(unique_id, 1.0);
                return false;
            }
            objects.set_doodad_farm_opacity(unique_id, 1.0 - clock.weight());
            true
        });
    }

    pub fn update(
        &mut self,
        objects: &mut TerrainObjects,
        game_objects: &mut GameObjects,
        delta: f32,
    ) -> Result<(), String> {
        for plot in game_objects.take_field_reveals() {
            self.reveal_soil(plot);
        }
        let result = self.sync_doodad_states(objects);
        self.advance_harvests(objects, game_objects, delta);
        result
    }

    fn sync_doodad_states(&mut self, objects: &mut TerrainObjects) -> Result<(), String> {
        let epoch = objects.surface_epoch();
        if !self.dirty && self.terrain_epoch == Some(epoch) {
            return Ok(());
        }
        let errors: Vec<String> = self
            .doodads
            .iter()
            .filter_map(|(&unique_id, &state)| {
                let fading = self.harvests.contains_key(&unique_id);
                apply_doodad_state(objects, unique_id, state, fading)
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
                objects.set_doodad_farm_opacity(unique_id, 1.0);
                objects.set_doodad_suppressed(unique_id, false);
            }
        }
        self.harvests.clear();
        self.doodads.clear();
        self.dirty = false;
        self.terrain_epoch = None;
    }
}

fn apply_doodad_state(
    objects: &mut TerrainObjects,
    unique_id: u32,
    state: DoodadState,
    fading: bool,
) -> Result<(), String> {
    let Some(node) = objects.doodad_node(unique_id) else {
        return Ok(());
    };
    if state.hidden {
        remove_pick_area(&node);
        if !fading {
            objects.set_doodad_suppressed(unique_id, true);
        }
        return Ok(());
    }
    objects.set_doodad_suppressed(unique_id, false);
    if pick_area_matches(&node, state.plot_object) {
        return Ok(());
    }
    remove_pick_area(&node);
    attach_pick_area(&node, state.plot_object)
}

fn find_pick_area(visual: &Gd<Node3D>) -> Option<Gd<Area3D>> {
    visual
        .find_child_ex(PICK_AREA)
        .owned(false)
        .done()
        .and_then(|node| node.try_cast::<Area3D>().ok())
}

fn pick_area_matches(visual: &Gd<Node3D>, plot_object: u64) -> bool {
    let Some(area) = find_pick_area(visual) else {
        return false;
    };
    area.get_meta(UNIT_ID_META).to::<i64>() == plot_object as i64
}

fn remove_pick_area(visual: &Gd<Node3D>) {
    let Some(area) = find_pick_area(visual) else {
        return;
    };
    area.free();
}

impl crate::GameClient {
    pub(crate) fn update_survival_world_fields(&mut self, delta: f32) -> Result<(), String> {
        self.survival_world_fields
            .update(&mut self.world_objects, &mut self.game_objects, delta)
    }
}
