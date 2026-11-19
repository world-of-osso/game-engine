//! Attach a survival proxy's pick area to its existing streamed scenery. The ordinary
//! world picker tests that scenery's visible triangles, not the area box.

use std::collections::HashMap;

use godot::{classes::Area3D, prelude::*};
use shared::protocol::SurvivalFurniture;

use crate::terrain::objects::TerrainObjects;

struct FurniturePick {
    placement: SurvivalFurniture,
    area: Option<Gd<Area3D>>,
}

impl Drop for FurniturePick {
    fn drop(&mut self) {
        if let Some(area) = self.area.take().filter(Gd::is_instance_valid) {
            area.free();
        }
    }
}

#[derive(Default)]
pub(crate) struct FurniturePicks {
    picks: HashMap<u64, FurniturePick>,
    scenery_epoch: Option<u64>,
}

impl FurniturePicks {
    pub(crate) fn observe(&mut self, id: u64, placement: SurvivalFurniture) {
        if self
            .picks
            .get(&id)
            .is_some_and(|pick| pick.placement == placement)
        {
            return;
        }
        self.picks.insert(
            id,
            FurniturePick {
                placement,
                area: None,
            },
        );
        self.scenery_epoch = None;
    }

    pub(crate) fn forget(&mut self, id: u64) {
        self.picks.remove(&id);
    }

    pub(crate) fn reset(&mut self) {
        self.picks.clear();
        self.scenery_epoch = None;
    }

    pub(crate) fn sync(&mut self, objects: &TerrainObjects) {
        let epoch = objects.surface_epoch();
        if self.picks.is_empty() || self.scenery_epoch == Some(epoch) {
            return;
        }
        self.scenery_epoch = Some(epoch);
        for (&id, pick) in &mut self.picks {
            if pick.area.as_ref().is_some_and(Gd::is_instance_valid) {
                continue;
            }
            // Replication and scenery streaming can arrive in either order.
            let node = match pick.placement {
                SurvivalFurniture::Adt { placement } => objects.doodad_node(placement),
                SurvivalFurniture::Wmo { placement, doodad } => {
                    objects.wmo_doodad_node(placement, doodad)
                }
            };
            let Some(node) = node else { continue };
            match crate::targeting::attach_model_pick_area(&node, id) {
                Ok(area) => pick.area = Some(area),
                Err(error) => crate::frame_error::report_once(&error),
            }
        }
    }
}
