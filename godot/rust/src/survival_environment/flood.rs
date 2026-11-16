//! The water of a survival flood: terrain's Slow Water material over its low-ground zones.
//! The server sends the water's rise and fall with the running clock it was sent at; the
//! client moves only each zone's surface transform as its level changes. It does not rebuild
//! a mesh or material per frame.

use std::time::Instant;

use game_engine_core::{adt::WaterGeometry, survival_flood::flood_geometry};
use godot::{
    classes::{MeshInstance3D, Node3D},
    prelude::*,
};
use shared::protocol::{SurvivalFlood, SurvivalFloodZone};

use crate::terrain::objects::TerrainObjects;

struct Surface {
    node: Option<Gd<MeshInstance3D>>,
    level_bits: Option<u32>,
    visible: bool,
}

struct ActiveFlood {
    state: SurvivalFlood,
    received_at: Instant,
    surfaces: Vec<Surface>,
}

#[derive(Default)]
pub(crate) struct FloodWater {
    active: Option<ActiveFlood>,
}

impl FloodWater {
    /// Store the new flood. An empty zone list ends it and removes its surfaces.
    pub fn receive(&mut self, flood: SurvivalFlood) {
        if flood.zones.is_empty() {
            self.reset();
            return;
        }
        if let Some(active) = self.active.as_mut()
            && same_course(&active.state, &flood)
        {
            active.state.sent_at = flood.sent_at;
            active.state.minutes_per_second = flood.minutes_per_second;
            active.received_at = Instant::now();
            return;
        }
        self.reset();
        let surfaces = (0..flood.zones.len())
            .map(|_| Surface {
                node: None,
                level_bits: None,
                visible: false,
            })
            .collect();
        self.active = Some(ActiveFlood {
            surfaces,
            state: flood,
            received_at: Instant::now(),
        });
    }

    /// Free the meshes before their map's liquid-material cache is reset.
    pub fn release_surfaces(&mut self) {
        let Some(active) = &mut self.active else {
            return;
        };
        for surface in &mut active.surfaces {
            if let Some(node) = surface.node.take() {
                node.free();
            }
            surface.level_bits = None;
            surface.visible = false;
        }
    }

    /// Remove the flood and its water meshes.
    pub fn reset(&mut self) {
        self.release_surfaces();
        self.active = None;
    }

    /// Attach the surfaces after the map's water material is available, and move each one
    /// only when the server-clock interpolation changes its water level.
    pub fn sync(
        &mut self,
        parent: &mut Gd<Node3D>,
        objects: &mut TerrainObjects,
        map_id: u32,
    ) -> Result<(), String> {
        let Some(active) = &mut self.active else {
            return Ok(());
        };
        let minutes = running_minutes(active);
        for (index, zone) in active.state.zones.iter().enumerate() {
            sync_surface(
                &mut active.surfaces[index],
                &active.state,
                zone,
                minutes,
                parent,
                objects,
                map_id,
            )?;
        }
        Ok(())
    }
}

fn same_course(current: &SurvivalFlood, incoming: &SurvivalFlood) -> bool {
    (
        current.world_id,
        &current.zones,
        current.rises_at,
        current.full_at,
        current.recedes_at,
        current.dry_at,
    ) == (
        incoming.world_id,
        &incoming.zones,
        incoming.rises_at,
        incoming.full_at,
        incoming.recedes_at,
        incoming.dry_at,
    )
}

fn running_minutes(active: &ActiveFlood) -> f64 {
    active.state.sent_at
        + active.received_at.elapsed().as_secs_f64() * f64::from(active.state.minutes_per_second)
}

fn sync_surface(
    surface: &mut Surface,
    flood: &SurvivalFlood,
    zone: &SurvivalFloodZone,
    minutes: f64,
    parent: &mut Gd<Node3D>,
    objects: &mut TerrainObjects,
    map_id: u32,
) -> Result<(), String> {
    if zone.map_id != map_id {
        if let Some(node) = surface.node.take() {
            node.free();
        }
        surface.level_bits = None;
        surface.visible = false;
        return Ok(());
    }
    if surface.node.is_none() {
        let mut node = objects.flood_surface(zone.map_id, zone_geometry(zone))?;
        node.set_name(&format!("SurvivalFlood{}", zone.name));
        parent.add_child(&node);
        surface.node = Some(node);
        surface.visible = true;
    }
    let level = flood.level_at(zone, minutes);
    let node = surface.node.as_mut().expect("created flood surface");
    if !surface.visible {
        node.set_visible(true);
        surface.visible = true;
    }
    if surface.level_bits != Some(level.to_bits()) {
        node.set_position(Vector3::new(0.0, level, 0.0));
        surface.level_bits = Some(level.to_bits());
    }
    Ok(())
}

fn zone_geometry(zone: &SurvivalFloodZone) -> WaterGeometry {
    flood_geometry([zone.min_x, zone.min_y], [zone.max_x, zone.max_y])
}
