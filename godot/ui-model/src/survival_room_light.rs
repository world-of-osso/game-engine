//! Identify the interior faces of a closed, ceiled Folk room from replicated kit pieces.

use std::collections::BTreeMap;

use shared::protocol::{
    ROOM_CEILING_HEIGHT, SurvivalStructureInfo, SurvivalStructureKind as Kind,
    SurvivalStructureShapes, survival_closed_room,
};

/// Face directions, in WMO axes, which use the existing WMO interior ambient.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomInteriorFaces {
    pub positive_x: bool,
    pub negative_x: bool,
    pub top: bool,
    pub underside: bool,
}

pub(super) fn room_interior_faces(
    structures: &BTreeMap<u64, SurvivalStructureInfo>,
    shapes: Option<&SurvivalStructureShapes>,
) -> BTreeMap<u64, RoomInteriorFaces> {
    let Some(shapes) = shapes else {
        return BTreeMap::new();
    };
    let pieces: Vec<_> = structures.values().collect();
    let poses: Vec<_> = pieces
        .iter()
        .map(|info| (info.kind, super::pose(info)))
        .collect();
    let mut faces: BTreeMap<u64, RoomInteriorFaces> = BTreeMap::new();
    for ceiling in pieces.iter().filter(|piece| piece.kind == Kind::Ceiling) {
        let Some(room) = survival_closed_room((ceiling.x, ceiling.y), &shapes.shapes, &poses)
        else {
            continue;
        };
        let level = room.pose.z;
        if (ceiling.z - level - ROOM_CEILING_HEIGHT).abs() > 0.05 {
            continue;
        }
        faces.entry(ceiling.object).or_default().underside = true;
        for index in room.walls {
            let wall = pieces[index];
            let [x, _] = poses[index].1.to_local(room.pose.x, room.pose.y);
            let inner = faces.entry(wall.object).or_default();
            if x > 0.0 {
                inner.positive_x = true;
            } else {
                inner.negative_x = true;
            }
        }
        for floor in pieces.iter().filter(|piece| piece.kind == Kind::Floor) {
            let distance = (floor.x - room.pose.x).hypot(floor.y - room.pose.y);
            if distance < 0.05 && (floor.z - level).abs() < 0.05 {
                faces.entry(floor.object).or_default().top = true;
            }
        }
    }
    faces
}
