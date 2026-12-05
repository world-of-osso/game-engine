//! In-world MinimapCluster (docs/specs/minimap.md) over the shared cluster screen: the
//! round north-up composite of the local-CASC `world/minimaps/<map>/mapXX_YY.blp` tiles
//! under the player, the facing arrow, quest-giver blips from `QuestGiverStatusMultiple`,
//! creature vignettes (`crate::vignettes`),
//! the subzone text in its PvP colour, the local-time clock and calendar day. Hovering the
//! map shows the zoom buttons; the wheel over it zooms, as `MinimapMixin:OnMouseWheel`.
//! A left click pings the spot for the group (`MinimapMixin:OnClick`, `ui_model::minimap::ping`).

use std::collections::HashMap;
use std::io::BufReader;
use std::path::PathBuf;
use std::time::Instant;

use game_engine_core::input_bindings_data::InputAction;
use game_engine_core::minimap_data::{
    AreaCatalog, FACTION_GROUP_ALLIANCE, FACTION_GROUP_HORDE, MinimapView, TileImage, TileKey,
    VignetteRow, ZonePvp, compose, parse_race_faction_groups, parse_vignettes, sample, tile_path,
    tint_quest_areas, zoom_in, zoom_out,
};
use game_engine_core::{
    asset_loader::{AssetLoader, Priority},
    asset_product::{AssetProduct, AssetTexture},
};
use game_engine_session::SessionScreen;
use game_engine_ui_model::calendar_data::ACTION_TOGGLE as ACTION_TOGGLE_CALENDAR;
use game_engine_ui_model::game_tooltip::GameTooltip;
use game_engine_ui_model::game_tooltip::hud::zone_tooltip;
use game_engine_ui_model::minimap::{
    ACTION_TOGGLE_WORLD_MAP, ACTION_ZOOM_IN, ACTION_ZOOM_OUT, BlipKind, MINIMAP_ARROW,
    MINIMAP_BLIP_PREFIX, MINIMAP_DISPLAY, MINIMAP_VIGNETTE_PREFIX, MINIMAP_ZONE_TEXT, MinimapBlip,
    MinimapClusterState, MinimapPingMark, TrackingState, cluster_style, group_minimap_blips,
    minimap_click_position, minimap_ping_request, minimap_ping_view, minimap_texture_fdids,
    target_minimap_blip, tracking_minimap_blips,
};
use game_engine_ui_model::minimap_info_bar::{
    MinimapInfoBarLabels, MinimapInfoBarState, refresh_due as info_bar_refresh_due,
};
use game_engine_ui_model::world_map_view_data::arrow_rotation;
use godot::classes::{Engine, InputEvent, InputEventMouseButton, InputEventMouseMotion, Time};
use godot::global::MouseButton;
use godot::prelude::*;
use osso_asset_resolver::CascListfileResolver;
use shared::components::Position;
use shared::protocol::{MinimapPing, NpcFlags, QuestGiverStatus};
use ui_toolkit::atlas::{ActiveSkin, thread_skin};
use ui_toolkit::frame::WidgetData;

use crate::background_load::BackgroundLoad;
use crate::{GameClient, frame_error::FrameError, ui::RegistryUi};

/// Composite resolution: the 198-unit Modern map at up to 1.3× UI scale and the 244-unit
/// Forever map at up to 1.05× without upsampling.
const COMPOSITE_PX: u32 = 256;
const DB2_DIR: &str = "db2/active";

pub(crate) struct Minimap {
    pub(crate) ui: Option<Gd<RegistryUi>>,
    zoom: u8,
    rotate: bool,
    rotation: f32,
    drawn_selection: Option<u32>,
    hovered: bool,
    tracking: TrackingState,
    /// Skin the cluster is built under: it shapes the map mask.
    skin: ActiveSkin,
    /// `AreaTable` and `ChrRaces`, loaded from client start.
    catalogs: BackgroundLoad<Result<Catalogs, String>>,
    resolver: Option<CascListfileResolver>,
    /// Tiles extracted and decoded on a worker; the composite shows each once it arrives.
    tile_loader: AssetLoader<(String, AssetProduct, TileKey), Option<Tile>>,
    /// Decoded tiles by map directory, product and key; None where the install has no tile.
    tiles: HashMap<(String, AssetProduct, TileKey), Option<Tile>>,
    /// A tile arrived since the composite was drawn.
    tiles_arrived: bool,
    /// Whether each chrome texture FDID is on disk.
    chrome: HashMap<u32, bool>,
    /// Map, product, view and pixels of the current composite.
    drawn: Option<(String, AssetProduct, MinimapView, Vec<u8>)>,
    /// Quest objective areas (engine `(x, z)` polygons) tinted into the composite, and
    /// the pixels they cover.
    quest_areas: (Vec<Vec<[f32; 2]>>, usize),
    /// The latest ping, the local player's or a member's, until it expires.
    ping: Option<MinimapPingMark>,
    /// GlobalStrings labels of the info bar, read when it first draws: the data root is
    /// the host's to set, after the minimap exists.
    info_bar_labels: Option<MinimapInfoBarLabels>,
    info_bar: MinimapInfoBarState,
    info_bar_last_sample: Option<Instant>,
}

struct Catalogs {
    areas: AreaCatalog,
    races: HashMap<u8, u32>,
    vignettes: HashMap<u32, VignetteRow>,
}

struct Tile {
    fdid: u32,
    image: TileImage,
}

impl Minimap {
    pub(crate) fn new(data_root: &std::path::Path) -> Self {
        let catalog_root = data_root.to_owned();
        let tile_root = data_root.to_owned();
        let resolver = crate::assets::creature::local_resolver(data_root);
        Self {
            ui: None,
            zoom: 0,
            rotate: false,
            rotation: 0.0,
            drawn_selection: None,
            hovered: false,
            tracking: TrackingState::default(),
            skin: thread_skin(),
            catalogs: BackgroundLoad::start("minimap-catalogs", move || {
                load_catalogs(&catalog_root)
            }),
            resolver: None,
            tile_loader: AssetLoader::new(
                "minimap-tiles",
                1,
                move |(map, product, key): &(String, AssetProduct, TileKey)| {
                    load_tile(&resolver, &tile_root, map, *product, *key)
                },
            ),
            tiles: HashMap::new(),
            tiles_arrived: false,
            chrome: HashMap::new(),
            drawn: None,
            quest_areas: (Vec::new(), 0),
            ping: None,
            info_bar_labels: None,
            info_bar: MinimapInfoBarState::default(),
            info_bar_last_sample: None,
        }
    }

    /// `Vignette.csv` rows, once the catalogs loaded.
    pub(crate) fn vignette_rows(&self) -> Option<&HashMap<u32, VignetteRow>> {
        Some(&self.catalogs.loaded()?.as_ref().ok()?.vignettes)
    }

    /// `AreaTable` name of `area_id` (the quest log's zone headers share the catalog).
    /// `None` while the catalog loads; then the name, `None` for an area it lacks.
    pub(crate) fn area_name(&mut self, area_id: u32) -> Option<Option<String>> {
        let catalogs = self.catalogs.poll()?.as_ref().ok();
        Some(catalogs.and_then(|catalogs| catalogs.areas.name(area_id).map(str::to_owned)))
    }

    pub(crate) fn terrain_area_names(&mut self, area_id: u32) -> (Option<&str>, Option<&str>) {
        let catalogs = self.catalogs.poll().and_then(|loaded| loaded.as_ref().ok());
        catalogs.map_or((None, None), |catalogs| {
            catalogs.areas.terrain_names(area_id)
        })
    }

    /// The view around `position` at the current zoom, clipped to the skin's map mask.
    fn view(&self, position: [f32; 2]) -> MinimapView {
        MinimapView::new(position, self.zoom)
            .masked(cluster_style(self.skin).mask)
            .rotated(self.rotation)
    }

    fn free_ui(&mut self) {
        if let Some(ui) = self.ui.take() {
            ui.free();
        }
        self.drawn = None;
        self.hovered = false;
        self.tracking.open = false;
    }

    pub(crate) fn visit_uis(
        &mut self,
        visit: &mut impl FnMut(&mut Gd<RegistryUi>) -> Result<(), String>,
    ) -> Result<(), String> {
        match self.ui.as_mut() {
            Some(ui) => visit(ui),
            None => Ok(()),
        }
    }

    fn resolver(&mut self, data_root: &std::path::Path) -> &CascListfileResolver {
        self.resolver
            .get_or_insert_with(|| crate::assets::creature::local_resolver(data_root))
    }

    /// Request the tiles of `keys` on `map`, and keep those that arrived; a tile that
    /// failed to decode is reported and stays empty.
    fn receive_tiles(
        &mut self,
        map: &str,
        product: AssetProduct,
        keys: impl IntoIterator<Item = TileKey>,
    ) {
        for key in keys {
            self.tile_loader
                .request((map.to_owned(), product, key), Priority::Now);
        }
        for (slot, tile) in self.tile_loader.poll() {
            let tile = tile.unwrap_or_else(|error| {
                godot_warn!("{error}");
                None
            });
            self.tiles.insert(slot, tile);
            self.tiles_arrived = true;
        }
    }

    fn tile(&self, map: &str, product: AssetProduct, key: TileKey) -> Option<&Tile> {
        self.tiles.get(&(map.to_owned(), product, key))?.as_ref()
    }

    /// Copy chrome textures out of local CASC; a missing one is reported, not fatal.
    fn cache_chrome(&mut self, data_root: &std::path::Path, fdids: &[u32]) {
        for &fdid in fdids {
            if self.chrome.contains_key(&fdid) {
                continue;
            }
            let path = data_root.join("textures").join(format!("{fdid}.blp"));
            let found = if path.exists() {
                true
            } else {
                match self.resolver(data_root).ensure_cached(fdid, &path) {
                    Ok(Some(_)) => true,
                    Ok(None) => {
                        godot_warn!("Minimap texture FDID {fdid} is not in local CASC");
                        false
                    }
                    Err(error) => {
                        godot_warn!("{error}");
                        false
                    }
                }
            };
            self.chrome.insert(fdid, found);
        }
    }
}

/// Cache and read the minimap BLP from the map's product namespace.
fn read_minimap_tile_texture(
    data_root: &std::path::Path,
    product: AssetProduct,
    fdid: u32,
) -> Result<Vec<u8>, String> {
    let address =
        crate::assets::creature::cache_wmo_texture(data_root, AssetTexture { product, fdid })?;
    let path = address.dir.join(format!("{fdid}.blp"));
    std::fs::read(&path)
        .map_err(|error| format!("Minimap tile FDID {fdid} {}: {error}", path.display()))
}

/// Worker: tile `key` of `map` out of local CASC, decoded; `None` for an ocean or
/// unlisted tile.
fn load_tile(
    resolver: &CascListfileResolver,
    data_root: &std::path::Path,
    map: &str,
    product: AssetProduct,
    key: TileKey,
) -> Result<Option<Tile>, String> {
    let path = tile_path(map, key);
    let fdid = if map == "2991" {
        // Forever Map.csv row2991 names WDT7198644; its minimaps have no listfile names.
        let wdt = data_root.join("terrain/7198644.wdt");
        let bytes = std::fs::read(&wdt)
            .map_err(|error| format!("Zephras minimap WDT {}: {error}", wdt.display()))?;
        let tiles = game_engine_core::asset::wdt::parse_wdt_tiles(&bytes)?;
        tiles
            .file_ids(key.0, key.1)
            .map(|ids| ids.minimap)
            .filter(|&fdid| fdid != 0)
    } else {
        resolver.lookup_path(&path)
    };
    let Some(fdid) = fdid else {
        return Ok(None);
    };
    let bytes = read_minimap_tile_texture(data_root, product, fdid)?;
    let rgba = game_engine_core::blp::decode_rgba(&bytes)
        .map_err(|error| format!("Minimap tile {path} (FDID {fdid}): {error}"))?;
    Ok(Some(Tile {
        fdid,
        image: TileImage {
            pixels: rgba.pixels,
            width: rgba.width,
            height: rgba.height,
        },
    }))
}

fn load_catalogs(data_root: &std::path::Path) -> Result<Catalogs, String> {
    let open = |path: PathBuf| {
        game_engine_core::csv_util::open_csv(&path)
            .map(BufReader::new)
            .map_err(|error| format!("Cannot open {}: {error}", path.display()))
            .map(|reader| (reader, path))
    };
    let areas_path = data_root.join("AreaTable.csv");
    let areas = game_engine_core::csv_util::open_csv(&areas_path)
        .map(BufReader::new)
        .map_err(|error| format!("Cannot open {}: {error}", areas_path.display()))?;
    let (races, races_path) = open(data_root.join(DB2_DIR).join("ChrRaces.csv"))?;
    let (vignettes, vignettes_path) = open(data_root.join(DB2_DIR).join("Vignette.csv"))?;
    Ok(Catalogs {
        areas: AreaCatalog::parse(areas, &areas_path)?,
        races: parse_race_faction_groups(races, &races_path)?,
        vignettes: parse_vignettes(vignettes, &vignettes_path)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use md5::Md5;
    use serde_json::json;
    use sha2::{Digest, Sha256};

    #[test]
    fn forever_minimap_tiles_read_scoped_bytes_while_retail_reads_flat_bytes() {
        let product = AssetProduct::Forever;
        let build_key = "cccccccccccccccccccccccccccccccc";
        let cases = [
            (
                7_199_013,
                b"Retail minimap tile A".as_slice(),
                b"Forever minimap tile A".as_slice(),
            ),
            (
                7_199_015,
                b"Retail minimap tile B".as_slice(),
                b"Forever minimap tile B".as_slice(),
            ),
        ];
        let data_root = std::env::temp_dir().join(format!(
            "minimap-product-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        for (fdid, flat_bytes, scoped_bytes) in cases {
            let flat_path = data_root.join(format!("textures/{fdid}.blp"));
            let scoped_path = data_root.join(format!(
                "products/{}/{build_key}/textures/{fdid}.blp",
                product.as_str(),
            ));
            std::fs::create_dir_all(flat_path.parent().unwrap()).unwrap();
            std::fs::create_dir_all(scoped_path.parent().unwrap()).unwrap();
            std::fs::write(flat_path, flat_bytes).unwrap();
            std::fs::write(scoped_path, scoped_bytes).unwrap();
        }

        let receipts: Vec<_> = cases
            .iter()
            .map(|(fdid, _, scoped_bytes)| {
                json!({
                    "product": product.as_str(),
                    "build": "synthetic",
                    "build_key": build_key,
                    "fdid": fdid,
                    "kind": "blp",
                    "path": format!("products/{}/{build_key}/textures/{fdid}.blp", product.as_str()),
                    "bytes": scoped_bytes.len(),
                    "sha256": format!("{:x}", Sha256::digest(scoped_bytes)),
                    "content_key": format!("{:x}", Md5::digest(scoped_bytes)),
                })
            })
            .collect();
        std::fs::create_dir_all(data_root.join("cache")).unwrap();
        std::fs::write(
            data_root.join("cache/model-asset-index.json"),
            json!({"version": 1, "assets": receipts}).to_string(),
        )
        .unwrap();

        for (fdid, flat_bytes, scoped_bytes) in cases {
            let retail = read_minimap_tile_texture(&data_root, AssetProduct::Retail, fdid).unwrap();
            let forever = read_minimap_tile_texture(&data_root, product, fdid).unwrap();

            assert_eq!(retail.as_slice(), flat_bytes);
            assert_eq!(forever.as_slice(), scoped_bytes);
        }
        std::fs::remove_dir_all(data_root).unwrap();
    }

    #[test]
    fn zephras_authored_minimap_tile_decodes_without_a_listfile_name() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let resolver = crate::assets::creature::local_resolver(&root);
        let tile = load_tile(&resolver, &root, "2991", AssetProduct::Forever, (28, 24))
            .expect("local authored tile must decode")
            .expect("Zephras WDT names the minimap by FDID, not listfile path");
        assert_eq!(tile.fdid, 7199025);
        assert_eq!((tile.image.width, tile.image.height), (512, 512));
        assert!(
            tile.image
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[0] > 20)
        );
        assert!(
            load_tile(&resolver, &root, "2991", AssetProduct::Forever, (0, 0))
                .unwrap()
                .is_none()
        );
    }
}

/// Local wall-clock hour, minute and day of month (`timeMgrUseLocalTime` shows local time;
/// the protocol carries no realm time).
/// Monotonic seconds for ping lifetimes.
fn ping_clock() -> f64 {
    Time::singleton().get_ticks_usec() as f64 / 1_000_000.0
}

pub(crate) fn local_time() -> (u32, u32, u32) {
    let time = Time::singleton().get_datetime_dict_from_system();
    let field = |key: &str| time.get(key).map_or(0, |value| value.to::<i64>() as u32);
    (field("hour"), field("minute"), field("day"))
}

impl GameClient {
    /// Per frame in world: minimap bindings, frame actions, and the cluster view.
    pub(super) fn update_minimap(&mut self) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::InWorld {
            self.minimap.free_ui();
            return Ok(());
        }
        self.apply_minimap_visibility_binding()?;
        if !self.client_options.hud.show_minimap {
            self.minimap.free_ui();
            return Ok(());
        }
        self.apply_minimap_zoom_bindings();
        self.poll_minimap_actions()?;
        Ok(self.sync_minimap()?)
    }

    /// Retail `TOGGLEMINIMAP` controls the same persisted visibility setting as Options.
    fn apply_minimap_visibility_binding(&mut self) -> Result<(), String> {
        if self.game_menu_ui.is_some() {
            return Ok(());
        }
        if !self.account.session.gameplay_input_allowed() {
            return Ok(());
        }
        if !self.keyboard_free() {
            return Ok(());
        }
        let input = self.physical_input.gameplay_state(true);
        if !self
            .client_options
            .bindings
            .is_just_pressed(InputAction::ToggleMinimap, &input)
        {
            return Ok(());
        }
        let mut options = self.client_options.clone();
        options.hud.show_minimap = !options.hud.show_minimap;
        game_engine_core::client_options_data::save_options_file_to_path(
            &game_engine_core::client_options_data::options_path(),
            &options,
        )?;
        self.client_options = options;
        Ok(())
    }

    /// Retail `MINIMAPZOOMIN`/`MINIMAPZOOMOUT` (Bindings_Standard.xml:1378-1383).
    fn apply_minimap_zoom_bindings(&mut self) {
        let input = self.physical_input.gameplay_state(self.keyboard_free());
        let bindings = &self.client_options.bindings;
        if bindings.is_just_pressed(InputAction::MinimapZoomIn, &input) {
            self.minimap.zoom = zoom_in(self.minimap.zoom);
        }
        if bindings.is_just_pressed(InputAction::MinimapZoomOut, &input) {
            self.minimap.zoom = zoom_out(self.minimap.zoom);
        }
    }

    fn poll_minimap_actions(&mut self) -> Result<(), String> {
        let Some(ui) = self.minimap.ui.as_mut() else {
            return Ok(());
        };
        let action = ui.bind_mut().pop_action().to_string();
        match action.as_str() {
            "" => {}
            game_engine_ui_model::launcher::ACTION_OPEN => self.open_launcher()?,
            ACTION_ZOOM_IN => self.minimap.zoom = zoom_in(self.minimap.zoom),
            ACTION_ZOOM_OUT => self.minimap.zoom = zoom_out(self.minimap.zoom),
            ACTION_TOGGLE_CALENDAR => self.toggle_calendar().map_err(|error| error.to_string())?,
            ACTION_TOGGLE_WORLD_MAP => {
                // As the M binding: a map failure is reported and closes the map.
                if let Err(error) = self.toggle_world_map() {
                    godot_error!("World map: {error}");
                    self.close_world_map();
                }
            }
            other => {
                if !self.minimap.tracking.toggle_action(other) {
                    return Err(format!("Unknown minimap action: {other}"));
                }
            }
        }
        Ok(())
    }

    /// Engine `(x, z)` of the local player and its facing yaw.
    fn minimap_player(&self) -> Option<([f32; 2], f32)> {
        let origin = self.world.local_player_transform()?.origin;
        Some(([origin.x, origin.z], self.world.local_player_facing()?))
    }

    pub(crate) fn player_is_horde(&self) -> bool {
        self.minimap
            .catalogs
            .loaded()
            .and_then(|result| result.as_ref().ok())
            .is_some_and(|catalogs| self.player_faction_group(catalogs) == FACTION_GROUP_HORDE)
    }

    fn player_faction_group(&self, catalogs: &Catalogs) -> u32 {
        let session = &self.account.session;
        session
            .characters
            .iter()
            .find(|entry| Some(entry.character_id) == session.selected_character_id)
            .and_then(|entry| catalogs.races.get(&entry.race).copied())
            .unwrap_or(0)
    }

    /// `MinimapZoneTextButtonMixin:OnEnter`: the zone, the subzone in its PvP colour and
    /// the world map button text with its key.
    pub(crate) fn zone_text_tooltip(&mut self) -> Option<GameTooltip> {
        let (position, _) = self.minimap_player()?;
        let catalogs = self.minimap.catalogs.loaded()?.as_ref().ok()?;
        let area = self.terrain.area_id_at(position[0], position[1])?;
        let group = self.player_faction_group(catalogs);
        let pvp = catalogs.areas.pvp(area, group);
        // C_PvP.GetZonePVPInfo's factionName: the side controlling the zone.
        let own = match group {
            FACTION_GROUP_ALLIANCE => Some(("Alliance", "Horde")),
            FACTION_GROUP_HORDE => Some(("Horde", "Alliance")),
            _ => None,
        };
        let faction = match pvp {
            ZonePvp::Friendly => own.map(|(own, _)| own),
            ZonePvp::Hostile => own.map(|(_, other)| other),
            _ => None,
        };
        let key = self
            .client_options
            .bindings
            .binding(InputAction::ToggleWorldMap)
            .map(|binding| binding.display());
        Some(zone_tooltip(
            catalogs.areas.zone(area)?,
            catalogs.areas.name(area)?,
            pvp,
            faction,
            key.as_deref(),
        ))
    }

    fn minimap_cluster_state(
        &mut self,
        position: [f32; 2],
        yaw: f32,
    ) -> Result<MinimapClusterState, String> {
        self.minimap.catalogs.poll();
        let catalogs = match self.minimap.catalogs.loaded() {
            Some(Ok(catalogs)) => Some(catalogs),
            Some(Err(error)) => return Err(format!("Minimap catalogs: {error}")),
            // Loading: no zone text yet.
            None => None,
        };
        let area = self.terrain.area_id_at(position[0], position[1]);
        let zone = catalogs.zip(area);
        let zone_text = zone
            .and_then(|(catalogs, area)| catalogs.areas.name(area))
            .unwrap_or_default()
            .to_owned();
        let pvp = zone.map(|(catalogs, area)| {
            catalogs
                .areas
                .pvp(area, self.player_faction_group(catalogs))
        });
        let (hour, minute, day) = local_time();
        // A survivor's clock shows its world's time (survival spec section 10).
        let (hour, minute) = self.survival_time_of_day().unwrap_or((hour, minute));
        // Retail GameTime.lua:1-2: dawn 05:30, dusk 21:00, in minutes.
        const DAWN: u32 = 5 * 60 + 30;
        const DUSK: u32 = 21 * 60;
        let night = !(DAWN..DUSK).contains(&(hour * 60 + minute));
        let view = self.minimap.view(position);
        // Retail learned spell tracking: Find Herbs2383 / Find Minerals2580.
        let spells = &self.professions.book.snapshot.spells;
        self.minimap.tracking.gathering_available =
            [spells.contains(&2383), spells.contains(&2580)];
        let mut blips = self.tracking_minimap_blips(&view);
        blips.extend(self.quest_blips(&view));
        blips.extend(group_minimap_blips(
            &self.account.group,
            self.account.session.selected_character_name.as_deref(),
            &view,
            cluster_style(self.minimap.skin).map_size,
        ));
        if let Some(map_id) = self.world_map_id {
            blips.extend(game_engine_ui_model::survival_story::story_minimap_blips(
                &view,
                map_id,
                self.survival_story_pois(),
            ));
            blips.extend(game_engine_ui_model::corpse_markers::corpse_minimap_blips(
                &self.death_flow,
                &self.survival_health.stashes,
                &view,
                map_id,
                cluster_style(self.minimap.skin).map_size,
            ));
        }
        if let Some(Ok(catalogs)) = self.minimap.catalogs.loaded() {
            let sightings = crate::vignettes::sightings(&self.replica, &catalogs.vignettes)?;
            blips.extend(crate::vignettes::minimap_blips(&view, &sightings));
        }
        // Target overlay comes last so selecting a member does not hide its indicator.
        blips.extend(self.target_minimap_blip(&view));
        let now = ping_clock();
        if self
            .minimap
            .ping
            .as_ref()
            .is_some_and(|mark| mark.expired(now))
        {
            self.minimap.ping = None;
        }
        let ping = self
            .minimap
            .ping
            .as_ref()
            .and_then(|mark| minimap_ping_view(mark, &view, now));
        Ok(MinimapClusterState {
            zone_text,
            zone_color: pvp.map_or([1.0, 0.82, 0.0, 1.0], |pvp| pvp.text_color()),
            clock_text: game_engine_core::minimap_data::clock_text(hour, minute),
            calendar_day: Some(day),
            night,
            arrow_rotation: arrow_rotation(yaw) + self.minimap.rotation,
            zoom_buttons: self.minimap.hovered,
            zoom: self.minimap.zoom,
            blips,
            has_mail: !self.mailbox.session.pending_senders.is_empty(),
            map_texture: None,
            tracking: self.minimap.tracking.clone(),
            ping,
        })
    }

    /// `MINIMAP_PING`: a member's ping replaces the one shown.
    pub(crate) fn receive_minimap_ping(&mut self, ping: &MinimapPing) {
        self.minimap.ping = Some(MinimapPingMark::received(ping, ping_clock()));
    }

    /// `Minimap:PingLocation` at `offset` (right, down fraction of the map from its
    /// centre): sent to the group and shown locally under the player's name.
    fn ping_minimap(&mut self, offset: [f32; 2]) -> Result<(), String> {
        let Some((position, _)) = self.minimap_player() else {
            return Ok(());
        };
        let spot = minimap_click_position(&self.minimap.view(position), offset);
        self.account
            .send_minimap_ping(minimap_ping_request(spot))
            .map_err(|error| error.to_string())?;
        let name = self.account.session.selected_character_name.clone();
        self.minimap.ping = Some(MinimapPingMark {
            sender_name: name.unwrap_or_default(),
            position: spot,
            started: ping_clock(),
        });
        Ok(())
    }

    fn tracking_minimap_blips(&self, view: &MinimapView) -> Vec<MinimapBlip> {
        let units = self.replica.units().filter_map(|unit| {
            let flags = unit.get::<NpcFlags>()?;
            let position = unit.get::<Position>()?;
            Some((unit.server_id, *flags, [position.x, position.z]))
        });
        let mut blips = tracking_minimap_blips(view, &self.minimap.tracking, units);
        let resources = self.replica.units().filter_map(|unit| {
            let resource = unit.get::<shared::protocol::GatherableResource>()?;
            let position = unit.get::<Position>()?;
            Some((unit.server_id, *resource, [position.x, position.z]))
        });
        blips.extend(
            game_engine_ui_model::minimap::resource_tracking_minimap_blips(
                view,
                &self.minimap.tracking,
                resources,
            ),
        );
        blips
    }

    fn target_minimap_blip(&self, view: &MinimapView) -> Option<MinimapBlip> {
        let target = self.targeting_target()?;
        let position = self.replica.unit(target)?.get::<Position>()?;
        target_minimap_blip(target, [position.x, position.z], view)
    }

    /// `QuestNormal` for givers with an available quest, `QuestTurnin` for a reward;
    /// the other statuses draw no minimap blip.
    fn quest_blips(&self, view: &MinimapView) -> Vec<MinimapBlip> {
        let mut blips: Vec<MinimapBlip> = self
            .account
            .quests
            .giver_status
            .iter()
            .filter_map(|(&unit, status)| {
                let kind = match status {
                    QuestGiverStatus::Available(_) => BlipKind::QuestAvailable,
                    QuestGiverStatus::Reward(_) => BlipKind::QuestTurnIn,
                    _ => return None,
                };
                let position = self.replica.unit(unit)?.get::<Position>()?;
                let offset = view.blip_offset([position.x, position.z])?;
                Some(MinimapBlip { unit, kind, offset })
            })
            .collect();
        blips.sort_by_key(|blip| blip.unit);
        if let Some(map_id) = self.world_map_id {
            blips.extend(game_engine_ui_model::quest_poi::quest_minimap_blips(
                &self.account.quests,
                self.quests.ui.super_tracked,
                map_id,
                view,
                cluster_style(self.minimap.skin).map_size,
            ));
            blips.extend(game_engine_ui_model::world_quest_ui::minimap_blips(
                &self.account.quests,
                self.quests.ui.super_tracked,
                map_id,
                view,
                cluster_style(self.minimap.skin).map_size,
                crate::account::quest_local_unix(),
            ));
        }
        blips
    }

    /// Recomposite when the player moved half a composite pixel, zoomed, or changed map.
    fn minimap_composite(&mut self, position: [f32; 2]) -> Option<(u32, Vec<u8>)> {
        let map = self.terrain.map_name()?.to_owned();
        let product = self.terrain.map_wdt.as_ref()?.source_product;
        let view = self.minimap.view(position);
        self.minimap.receive_tiles(&map, product, view.tiles());
        let pixel_yards = view.diameter / COMPOSITE_PX as f32;
        let areas = self.minimap_quest_areas();
        if let Some((drawn_map, drawn_product, drawn, _)) = &self.minimap.drawn
            && !self.minimap.tiles_arrived
            && *drawn_map == map
            && *drawn_product == product
            && self.minimap.quest_areas.0 == areas
            && self.minimap.drawn_selection == self.quests.ui.super_tracked
            && drawn.rotation == view.rotation
            && drawn.diameter == view.diameter
            && (drawn.center[0] - view.center[0]).hypot(drawn.center[1] - view.center[1])
                < pixel_yards / 2.0
        {
            return None;
        }
        self.minimap.tiles_arrived = false;
        let _span = crate::profile::span(|| "minimap.compose".to_owned());
        let minimap = &self.minimap;
        let mut pixels = compose(&view, COMPOSITE_PX, |key| {
            minimap.tile(&map, product, key).map(|tile| &tile.image)
        });
        let art = self.quests.minimap_blob_art.as_ref()?;
        let selected = self.minimap_selected_areas();
        let normal: Vec<_> = areas
            .iter()
            .filter(|area| !selected.contains(area))
            .cloned()
            .collect();
        let tinted = tint_quest_areas(&view, COMPOSITE_PX, &mut pixels, &normal, art, false)
            + tint_quest_areas(&view, COMPOSITE_PX, &mut pixels, &selected, art, true);
        self.minimap.drawn_selection = self.quests.ui.super_tracked;
        self.minimap.quest_areas = (areas, tinted);
        self.minimap.drawn = Some((map, product, view, pixels.clone()));
        Some((COMPOSITE_PX, pixels))
    }

    /// Objective areas of the watched quests on the player's map, as engine `(x, z)`
    /// polygons (world `(x, y)` is engine `(x, -z)`).
    fn minimap_quest_areas(&self) -> Vec<Vec<[f32; 2]>> {
        let Some(map_id) = self.world_map_id else {
            return Vec::new();
        };
        self.account
            .quests
            .watched_objective_areas()
            .into_iter()
            .filter(|poi| poi.map_id == map_id)
            .map(|poi| {
                poi.points
                    .iter()
                    .map(|point| [point.x as f32, -(point.y as f32)])
                    .collect()
            })
            .collect()
    }

    fn minimap_selected_areas(&self) -> Vec<Vec<[f32; 2]>> {
        self.account
            .quests
            .selected_objective_areas(self.quests.ui.super_tracked)
            .into_iter()
            .filter(|poi| Some(poi.map_id) == self.world_map_id)
            .map(|poi| {
                poi.points
                    .iter()
                    .map(|point| [point.x as f32, -(point.y as f32)])
                    .collect()
            })
            .collect()
    }

    fn sync_minimap(&mut self) -> Result<(), String> {
        let Some((position, yaw)) = self.minimap_player() else {
            return Ok(());
        };
        self.minimap.rotation = if self.minimap.rotate {
            -arrow_rotation(yaw)
        } else {
            0.0
        };
        // Frames of one level draw in creation order, so another skin's cluster and its
        // composite are built afresh instead of patched.
        let skin = thread_skin();
        if self.minimap.skin != skin {
            self.minimap.free_ui();
            self.minimap.skin = skin;
        }
        let span = crate::profile::span(|| "minimap.cluster_state".to_owned());
        let state = self.minimap_cluster_state(position, yaw)?;
        let data_root = self.data_root.clone();
        drop(span);
        let span = crate::profile::span(|| "minimap.chrome".to_owned());
        self.minimap.cache_chrome(
            &data_root,
            &minimap_texture_fdids(&state, self.minimap.skin),
        );
        drop(span);
        let composite = self.minimap_composite(position);
        let tracking_open = state.tracking.open;
        let info_bar_changed = self.refresh_minimap_info_bar();
        if let Some(mut ui) = self.minimap.ui.clone() {
            ui.bind_mut().set_minimap(state, composite)?;
            if info_bar_changed {
                ui.bind_mut().set_minimap_info_bar(&self.minimap.info_bar)?;
            }
            if tracking_open {
                self.raise_above_layer(&ui)?;
            }
            return Ok(());
        }
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("MinimapUI");
        self.base_mut().add_child(&ui);
        ui.bind_mut().set_ui_scale(self.effective_ui_scale())?;
        let shown = ui.bind_mut().show_minimap(state.clone());
        let shown = shown
            .and_then(|()| ui.bind_mut().set_minimap(state, composite))
            .and_then(|()| ui.bind_mut().set_minimap_info_bar(&self.minimap.info_bar));
        if let Err(error) = shown {
            ui.free();
            return Err(error);
        }
        self.minimap.ui = Some(ui);
        Ok(())
    }

    fn refresh_minimap_info_bar(&mut self) -> bool {
        let now = Instant::now();
        if !info_bar_refresh_due(self.minimap.info_bar_last_sample, now) {
            return false;
        }

        let fps = Engine::singleton().get_frames_per_second();
        let round_trip_time = self.account.measured_round_trip_time();
        let inventory = &self.merchant.session.inventory;
        let labels = self
            .minimap
            .info_bar_labels
            .get_or_insert_with(MinimapInfoBarLabels::localized);
        let next = MinimapInfoBarState::from_sources(inventory, fps, round_trip_time, labels);
        self.minimap.info_bar_last_sample = Some(now);
        if self.minimap.info_bar == next {
            return false;
        }
        self.minimap.info_bar = next;
        true
    }

    /// The map in physical pixels: centre and half its side (the radius of a round map).
    fn minimap_extent(&self) -> Option<(Vector2, f32)> {
        let ui = self.minimap.ui.as_ref()?;
        let ui = ui.bind();
        let registry = ui.registry()?;
        let rect = registry
            .get(registry.get_by_name(MINIMAP_DISPLAY)?)?
            .layout_rect
            .clone()?;
        let scale = self.effective_ui_scale();
        let centre = Vector2::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0) * scale;
        Some((centre, rect.width / 2.0 * scale))
    }

    fn minimap_hit(&self, name: &str, point: Vector2) -> bool {
        let Some(ui) = self.minimap.ui.as_ref() else {
            return false;
        };
        let ui = ui.bind();
        let Some(registry) = ui.registry() else {
            return false;
        };
        let rect = registry
            .get_by_name(name)
            .and_then(|id| registry.get(id))
            .and_then(|frame| frame.layout_rect.as_ref());
        let Some(rect) = rect else { return false };
        let point = point / self.effective_ui_scale();
        point.x >= rect.x
            && point.x <= rect.x + rect.width
            && point.y >= rect.y
            && point.y <= rect.y + rect.height
    }

    fn minimap_tracking_pointer(&mut self, event: &Gd<InputEvent>) -> bool {
        let Ok(button) = event.clone().try_cast::<InputEventMouseButton>() else {
            return false;
        };
        if !button.is_pressed() || button.get_button_index() != MouseButton::LEFT {
            return false;
        }
        let point = button.get_position();
        if self.minimap_hit("MinimapClusterTrackingBackground", point) {
            self.minimap.tracking.open = !self.minimap.tracking.open;
            return true;
        }
        if self.minimap.tracking.open && !self.minimap_hit("MinimapTrackingMenu", point) {
            self.minimap.tracking.open = false;
            return true;
        }
        false
    }

    /// Pointer over the map: hover shows the zoom buttons (`MinimapMixin:OnEnter`), and
    /// the wheel zooms instead of the camera. Returns whether `event` was consumed.
    pub(super) fn minimap_pointer(&mut self, event: &Gd<InputEvent>) -> bool {
        if self.minimap_tracking_pointer(event) {
            return true;
        }
        let Some((centre, radius)) = self.minimap_extent() else {
            return false;
        };
        let scale = self.effective_ui_scale();
        let mask = cluster_style(self.minimap.skin).mask;
        let on_map = |point: Vector2| {
            let offset = (point - centre) / (2.0 * radius);
            mask.contains(offset.x, offset.y)
        };
        if let Ok(motion) = event.clone().try_cast::<InputEventMouseMotion>() {
            let point = motion.get_position();
            // ZoomHitArea 40×40 at CENTER (+77, −77) keeps the buttons while over them.
            let hit_area = centre + Vector2::new(77.0, 77.0) * scale;
            let over_buttons = (point.x - hit_area.x).abs() <= 20.0 * scale
                && (point.y - hit_area.y).abs() <= 20.0 * scale;
            self.minimap.hovered = on_map(point) || over_buttons;
            return false;
        }
        let Ok(button) = event.clone().try_cast::<InputEventMouseButton>() else {
            return false;
        };
        let point = button.get_position();
        if !on_map(point) {
            return false;
        }
        // `MinimapMixin:OnClick`: the press is the map's, the release pings.
        if button.get_button_index() == MouseButton::LEFT {
            if !button.is_pressed() {
                let offset = (point - centre) / (2.0 * radius);
                if let Err(error) = self.ping_minimap([offset.x, offset.y]) {
                    godot_error!("Minimap ping: {error}");
                }
            }
            return true;
        }
        if !button.is_pressed() {
            return false;
        }
        match button.get_button_index() {
            MouseButton::WHEEL_UP => self.minimap.zoom = zoom_in(self.minimap.zoom),
            MouseButton::WHEEL_DOWN => self.minimap.zoom = zoom_out(self.minimap.zoom),
            _ => return false,
        }
        true
    }
}

#[godot_api(secondary)]
impl GameClient {
    /// Native equivalent of the rotateMinimap setting; map, blobs and pins share its transform.
    #[func]
    fn set_minimap_rotation(&mut self, enabled: bool) {
        self.minimap.rotate = enabled;
    }

    /// Minimap view, drawn tile, arrow, zone text and blips, for fixtures.
    #[func]
    fn minimap_state(&self) -> VarDictionary {
        let mut result = VarDictionary::new();
        result.set("open", self.minimap.ui.is_some());
        result.set("zoom", i64::from(self.minimap.zoom));
        result.set("hovered", self.minimap.hovered);
        result.set("rotating", self.minimap.rotate);
        result.set("map_rotation", self.minimap.rotation);
        result.set("tracking_open", self.minimap.tracking.open);
        let tracking_enabled: Array<bool> = self.minimap.tracking.enabled.iter().copied().collect();
        result.set("tracking_enabled", &tracking_enabled);
        if let Some((_, yaw)) = self.minimap_player() {
            result.set("facing_yaw", yaw);
        }
        let mut areas = VarArray::new();
        for area in &self.minimap.quest_areas.0 {
            let points: PackedVector2Array =
                area.iter().map(|[x, z]| Vector2::new(*x, *z)).collect();
            areas.push(&points.to_variant());
        }
        result.set("quest_areas", &areas);
        result.set("quest_area_pixels", self.minimap.quest_areas.1 as i64);
        self.describe_minimap_composite(&mut result);
        self.describe_minimap_frames(&mut result);
        result
    }

    /// RGBA of the current composite at map UV `(u, v)` (0..1), for rendered-pixel checks.
    #[func]
    fn minimap_composite_pixel(&self, u: f32, v: f32) -> PackedInt32Array {
        let Some((_, _, _, pixels)) = &self.minimap.drawn else {
            return PackedInt32Array::new();
        };
        let last = COMPOSITE_PX - 1;
        let x = ((u * COMPOSITE_PX as f32) as u32).min(last);
        let y = ((v * COMPOSITE_PX as f32) as u32).min(last);
        let offset = ((y * COMPOSITE_PX + x) * 4) as usize;
        rgba_array(&pixels[offset..offset + 4])
    }
}

impl GameClient {
    /// The composite's map, view and tile under the player, and both their centre colours.
    fn describe_minimap_composite(&self, result: &mut VarDictionary) {
        let Some((map, product, view, pixels)) = &self.minimap.drawn else {
            return;
        };
        result.set("map", map.as_str());
        result.set("diameter", view.diameter);
        result.set("center", Vector2::new(view.center[0], view.center[1]));
        let size = COMPOSITE_PX as usize;
        let centre = (size / 2 * size + size / 2) * 4;
        result.set("center_pixel", &rgba_array(&pixels[centre..centre + 4]));
        let tiles = view.tiles();
        let loaded = tiles
            .iter()
            .filter(|key| self.minimap.tile(map, *product, **key).is_some());
        result.set("tiles_loaded", loaded.count() as i64);
        result.set("tiles", tiles.len() as i64);
        let Some((key, uv)) = view.tile_uv(view.center) else {
            return;
        };
        result.set("tile", Vector2i::new(key.0 as i32, key.1 as i32));
        result.set("tile_path", tile_path(map, key).as_str());
        result.set("tile_uv", Vector2::new(uv[0], uv[1]));
        if let Some(tile) = self.minimap.tile(map, *product, key) {
            result.set("tile_fdid", i64::from(tile.fdid));
        }
        // The tile texel under the centre composite pixel, sampled directly.
        let half = COMPOSITE_PX / 2;
        let texel = view
            .tile_uv(view.pixel_position(half, half, COMPOSITE_PX))
            .and_then(|(key, uv)| Some(sample(&self.minimap.tile(map, *product, key)?.image, uv)));
        if let Some(texel) = texel {
            result.set("tile_texel", &rgba_array(&texel));
        }
    }

    /// What the registry holds: arrow rotation, zone text and blip count.
    fn describe_minimap_frames(&self, result: &mut VarDictionary) {
        let Some(ui) = &self.minimap.ui else {
            return;
        };
        let ui = ui.bind();
        let Some(registry) = ui.registry() else {
            return;
        };
        let frame = |name: &str| registry.get(registry.get_by_name(name)?);
        if let Some(WidgetData::Texture(texture)) =
            frame(MINIMAP_ARROW).and_then(|frame| frame.widget_data.as_ref())
        {
            result.set("arrow_rotation", texture.rotation);
        }
        if let Some(WidgetData::FontString(text)) =
            frame(MINIMAP_ZONE_TEXT).and_then(|frame| frame.widget_data.as_ref())
        {
            result.set("zone_text", text.text.as_str());
        }
        let count = |prefix: &str| {
            registry
                .frames_iter()
                .filter(|frame| {
                    frame
                        .name
                        .as_deref()
                        .is_some_and(|name| name.starts_with(prefix))
                })
                .count() as i64
        };
        result.set("blips", count(MINIMAP_BLIP_PREFIX));
        result.set("vignettes", count(MINIMAP_VIGNETTE_PREFIX));
        result.set(
            "members",
            count(game_engine_ui_model::minimap::MINIMAP_MEMBER_PREFIX),
        );
        result.set(
            "targets",
            count(game_engine_ui_model::minimap::MINIMAP_TARGET_PREFIX),
        );
        result.set("tracked", count("MinimapTrackedUnit"));
    }
}

fn rgba_array(pixel: &[u8]) -> PackedInt32Array {
    pixel.iter().map(|&value| i32::from(value)).collect()
}
