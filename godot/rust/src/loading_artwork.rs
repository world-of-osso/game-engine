//! World entry and map transfers share the destination's authored loading art.

use game_engine_core::{
    loading_screen_data::{LoadingScreenArt, LoadingScreens},
    map_catalog::MapCatalog,
};
use game_engine_ui_model::loading_component::LoadingArtwork;

use crate::GameClient;

impl GameClient {
    pub(super) fn world_loading_artwork(&mut self) -> LoadingArtwork {
        self.waiting_for_loading_position = false;
        match self.read_destination_artwork() {
            Ok(artwork) => LoadingArtwork::World(artwork),
            Err(error) => {
                crate::frame_error::report_once(&format!("World loading art: {error}"));
                LoadingArtwork::World(None)
            }
        }
    }

    fn read_destination_artwork(&mut self) -> Result<Option<LoadingScreenArt>, String> {
        let Some(map_id) = self.world_map_id else {
            return Ok(None);
        };
        let maps = MapCatalog::read(&self.data_root)?;
        let map = maps
            .by_id(map_id)
            .ok_or_else(|| format!("Unknown map {map_id}"))?;
        let screens = LoadingScreens::read(&self.data_root)?;
        let position = self.world.local_player_transform().map(|transform| {
            let origin = transform.origin;
            // Undo the terrain X/Z transform to compare with authored WoW X/Y.
            [origin.x, -origin.z]
        });
        if screens.needs_position(map_id) && position.is_none() {
            self.waiting_for_loading_position = true;
            return Ok(None);
        }
        screens.for_destination(map, position)
    }
}
