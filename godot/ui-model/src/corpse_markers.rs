//! The owner’s released corpse and survival stashes share one marker source for both maps.

use game_engine_core::minimap_data::MinimapView;
use shared::protocol::{DeathPositionSnapshot, SurvivalCorpseStashes};

use crate::death_flow::DeathFlow;
use crate::minimap::{BlipKind, CORPSE_MARKER_SIZE, MinimapBlip, edge_offset_for_icon};
use crate::ui::screens::world_map_frame_component::{MapPin, MapPinType};
use crate::ui_map_data::UiMapCatalog;
use crate::world_map_view_data::engine_to_world;

struct CorpseMarker<'a> {
    id: u64,
    position: &'a DeathPositionSnapshot,
    owner: Option<&'a str>,
}

fn corpse_markers<'a>(
    flow: &'a DeathFlow,
    stashes: &'a SurvivalCorpseStashes,
) -> impl Iterator<Item = CorpseMarker<'a>> {
    let own = flow.corpse().map(|position| CorpseMarker {
        id: 0,
        position,
        owner: None,
    });
    own.into_iter()
        .chain(stashes.stashes.iter().map(|stash| CorpseMarker {
            id: stash.stash_id,
            position: &stash.position,
            owner: Some(stash.owner_name.as_str()),
        }))
}

pub fn corpse_map_pins(
    flow: &DeathFlow,
    stashes: &SurvivalCorpseStashes,
    catalog: &UiMapCatalog,
    map_id: u32,
) -> Vec<MapPin> {
    corpse_markers(flow, stashes)
        .filter_map(|marker| {
            let at = marker.position;
            let [x, y] = catalog.map_position(
                map_id,
                u32::from(at.map_id),
                engine_to_world([at.x, at.y, at.z]),
            )?;
            let label = marker
                .owner
                .map_or_else(|| "Corpse".into(), |owner| format!("{owner}'s belongings"));
            Some(MapPin {
                pin_type: MapPinType::Corpse,
                quest_id: None,
                label,
                badge: String::new(),
                x,
                y,
            })
        })
        .collect()
}

pub fn corpse_minimap_blips(
    flow: &DeathFlow,
    stashes: &SurvivalCorpseStashes,
    view: &MinimapView,
    map_id: u32,
    map_size: f32,
) -> Vec<MinimapBlip> {
    corpse_markers(flow, stashes)
        .filter(|marker| u32::from(marker.position.map_id) == map_id)
        .map(|marker| minimap_blip(marker, view, map_size))
        .collect()
}

fn minimap_blip(marker: CorpseMarker<'_>, view: &MinimapView, map_size: f32) -> MinimapBlip {
    let point = [marker.position.x, marker.position.z];
    let raw = view.screen_offset(point);
    let (offset, _) = edge_offset_for_icon(view, point, map_size, CORPSE_MARKER_SIZE);
    let edge = offset != raw;
    MinimapBlip {
        unit: marker.id,
        kind: BlipKind::Corpse { edge },
        offset,
    }
}
