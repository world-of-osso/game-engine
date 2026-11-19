use game_engine_core::ui_layout_data::LayoutSkin;
use game_engine_session::SessionScreen;
use game_engine_ui_model::chat_frame::UNKNOWN_COMMAND_TEXT;
use game_engine_ui_model::ui_map_data::UiMapCatalog;
use game_engine_ui_model::world_map_view_data::engine_to_world;
use shared::components::Position;

use crate::GameClient;

const POSITION_UNAVAILABLE: &str = "Position unavailable.";

impl GameClient {
    pub(super) fn show_chat_location(&mut self) {
        let line = match self.ui_layout.skin {
            LayoutSkin::Forever => self
                .location_line()
                .unwrap_or_else(|| POSITION_UNAVAILABLE.into()),
            LayoutSkin::Modern => UNKNOWN_COMMAND_TEXT.into(),
        };
        self.chat.model.receive_system_line(&line);
    }

    fn location_line(&mut self) -> Option<String> {
        if self.account.session.screen != SessionScreen::InWorld {
            return None;
        }
        let map_id = self.world_map_id?;
        let player = self.replica.unit(self.world.local_player_id()?)?;
        let position = *player.get::<Position>()?;
        let world_xyz = engine_to_world([position.x, position.y, position.z]);
        if let Err(error) = self.load_world_map_data() {
            crate::frame_error::report_once(&error);
        }
        let catalog = self.world_map.data().map(|data| &data.catalog);
        let map = self
            .terrain
            .map_wdt
            .as_ref()
            .filter(|map| map.map_id == map_id);
        // TrinityCore TerrainInfo::GetAreaId uses Map.AreaTableID if the terrain has no area.
        let map_area = map.map(|map| map.area_table_id).filter(|id| *id != 0);
        let area_id = self.terrain.area_id_at(position.x, position.z).or(map_area);
        let (zone, area) = area_id.map_or((None, None), |id| self.minimap.terrain_area_names(id));
        let map_name = map.map(|map| map.name.as_str());
        Some(format_location(
            map_id, map_name, zone, area, world_xyz, catalog,
        ))
    }
}

fn format_location(
    map_id: u32,
    map_name: Option<&str>,
    zone: Option<&str>,
    area: Option<&str>,
    position: [f32; 3],
    catalog: Option<&UiMapCatalog>,
) -> String {
    let map = map_name
        .filter(|name| !name.is_empty())
        .map_or_else(|| format!("Map {map_id}"), str::to_owned);
    let zone = match (zone, area) {
        (Some(zone), Some(area)) if zone != area => format!("{zone} ({area})"),
        (Some(name), _) | (None, Some(name)) => name.to_owned(),
        (None, None) => "Unknown zone".to_owned(),
    };
    let [x, y, z] = position;
    let mut line = format!("{map} / {zone}: {x:.2}, {y:.2}, {z:.2}");
    match best_map_percentages(catalog, map_id, position) {
        Some([u, v]) => line.push_str(&format!(" | {u:.2}%, {v:.2}%")),
        None => line.push_str(" | Map coordinates unavailable"),
    }
    line
}

fn best_map_percentages(
    catalog: Option<&UiMapCatalog>,
    map_id: u32,
    position: [f32; 3],
) -> Option<[f32; 2]> {
    let catalog = catalog?;
    let ui_map = catalog.best_map_for_position(map_id, position)?;
    catalog
        .map_position(ui_map, map_id, position)
        .map(|uv| uv.map(|value| value * 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loc_command_prints_wow_xyz_and_the_world_map_percentages() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/db2/active");
        let catalog = UiMapCatalog::load(&data).unwrap();
        let xyz = engine_to_world([-9464.0, 64.0, 6.0]);
        let line = format_location(
            0,
            Some("Eastern Kingdoms"),
            Some("Elwynn Forest"),
            Some("Goldshire"),
            xyz,
            Some(&catalog),
        );
        assert_eq!(
            line,
            "Eastern Kingdoms / Elwynn Forest (Goldshire): -9464.00, -6.00, 64.00 | 44.41%, 65.86%"
        );
    }

    #[test]
    fn loc_command_reports_missing_labels_and_projection_without_inventing_coordinates() {
        assert_eq!(
            format_location(2991, None, None, None, [1.0, -2.0, 3.0], None),
            "Map 2991 / Unknown zone: 1.00, -2.00, 3.00 | Map coordinates unavailable"
        );
    }
}
