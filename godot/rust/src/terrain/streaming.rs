//! Async local-CASC parsing for one native map and its requested terrain tiles.

type GroundChunkCache = HashMap<((u32, u32), (u32, u32)), (ChunkHeightGrid, [[bool; 8]; 8])>;

use godot::global::godot_warn;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};

use game_engine_core::adt::ChunkHeightGrid;

use super::assets::{NativeMapWdt, NativeTerrainAssets, NativeTerrainTile};

const MAP_TILE_BOUND: u32 = 64;

pub(crate) trait TerrainReader: Send + 'static {
    fn read_map_wdt(&self, map: &str) -> Result<NativeMapWdt, String>;
    fn read_tile(&self, map: &str, tile: (u32, u32)) -> Result<NativeTerrainTile, String>;
    /// Release per-map caches; the reader lives for the process, not one map.
    fn clear_map_cache(&self) {}
}

impl TerrainReader for NativeTerrainAssets {
    fn read_map_wdt(&self, map: &str) -> Result<NativeMapWdt, String> {
        Self::read_map_wdt(self, map)
    }

    fn read_tile(&self, map: &str, tile: (u32, u32)) -> Result<NativeTerrainTile, String> {
        Self::read_tile(self, map, tile.0, tile.1)
    }

    fn clear_map_cache(&self) {
        Self::clear_map_cache(self);
    }
}

enum WorkerRequest {
    Clear,
    Map {
        generation: u64,
        map: String,
    },
    Tile {
        generation: u64,
        map: String,
        tile: (u32, u32),
    },
}

enum WorkerResult {
    Map {
        generation: u64,
        result: Result<Box<NativeMapWdt>, String>,
    },
    Tile {
        generation: u64,
        tile: (u32, u32),
        result: Result<Box<NativeTerrainTile>, String>,
    },
}

pub(crate) struct ParsedTileState {
    pub tile: (u32, u32),
    pub root_path: PathBuf,
    pub tex_path: Option<PathBuf>,
    pub obj_path: Option<PathBuf>,
    pub root_chunks: usize,
    pub root_height_grids: usize,
    pub tex_chunk_layers: usize,
    pub obj_doodads: usize,
    pub obj_wmos: usize,
}

pub(crate) struct TileFailure {
    pub tile: (u32, u32),
    pub error: String,
}

pub(crate) struct TerrainStreamState {
    pub map: Option<String>,
    pub wdt_path: Option<PathBuf>,
    pub wdt_flags: Option<u32>,
    pub global_wmo_fdid: Option<u32>,
    pub global_wmo_present: bool,
    pub pending_map: bool,
    pub pending_tiles: Vec<(u32, u32)>,
    pub parsed_tiles: Vec<ParsedTileState>,
    pub failures: Vec<TileFailure>,
    pub map_error: Option<String>,
}

pub(crate) struct StreamedTerrain {
    /// Dropped with the stream, which ends the worker after the read in hand; nothing
    /// waits for it.
    requests: Sender<WorkerRequest>,
    results: Receiver<WorkerResult>,
    worker: Option<JoinHandle<()>>,
    terminal_error: Option<String>,
    generation: u64,
    /// Bumped whenever the parsed terrain or its map WDT changes; ground samples taken
    /// before a bump are not valid after it.
    data_epoch: u64,
    map: Option<String>,
    initial_tiles: BTreeSet<(u32, u32)>,
    /// The tile the current map request named, `(tile_y, tile_x)`.
    primary_tile: Option<(u32, u32)>,
    pending_map: bool,
    pub(crate) map_wdt: Option<NativeMapWdt>,
    pub(crate) parsed_tiles: BTreeMap<(u32, u32), NativeTerrainTile>,
    stormwind_gate: Option<shared::ground::WmoCollision>,
    stormwind_gate_closed: bool,
    pending_tiles: BTreeSet<(u32, u32)>,
    requested_tiles: BTreeSet<(u32, u32)>,
    /// One warning per map when a requested tile is not authored; a dedicated flag keeps the
    /// sentinel out of `requested_tiles`, which is unioned and re-queued.
    rejected_reported: bool,
    failures: BTreeMap<(u32, u32), String>,
    map_error: Option<String>,
}

impl Drop for StreamedTerrain {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            game_engine_core::worker_shutdown::track(worker);
        }
    }
}

impl StreamedTerrain {
    /// The tiles the current map request started from: the player's tile first needs them.
    pub fn initial_tiles(&self) -> &BTreeSet<(u32, u32)> {
        &self.initial_tiles
    }

    pub fn new(data_root: PathBuf) -> Self {
        Self::with_reader(NativeTerrainAssets::new(data_root))
    }

    fn with_reader(reader: impl TerrainReader) -> Self {
        let (requests, incoming) = mpsc::channel();
        let (outgoing, results) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("native-terrain-assets".into())
            .spawn(move || run_worker(reader, incoming, outgoing));
        let worker = worker.expect("Cannot spawn native terrain asset worker");
        Self {
            requests,
            results,
            worker: Some(worker),
            terminal_error: None,
            generation: 0,
            data_epoch: 0,
            map: None,
            initial_tiles: BTreeSet::new(),
            primary_tile: None,
            pending_map: false,
            map_wdt: None,
            parsed_tiles: BTreeMap::new(),
            stormwind_gate: None,
            stormwind_gate_closed: false,
            pending_tiles: BTreeSet::new(),
            requested_tiles: BTreeSet::new(),
            rejected_reported: false,
            failures: BTreeMap::new(),
            map_error: None,
        }
    }

    /// Cache a separate pose; assets can be shared by several tiles.
    pub(crate) fn set_stormwind_gate(&mut self, closed: bool) -> Result<(), String> {
        use shared::ground::stormwind_gate::PLACEMENT;
        if closed
            && self.stormwind_gate.is_none()
            && let Some((_, open)) = self
                .parsed_tiles
                .values()
                .flat_map(|tile| &tile.wmo_floors)
                .find(|(id, _)| *id == PLACEMENT)
        {
            self.stormwind_gate = Some(open.with_closed_stormwind_gate()?);
        }
        if self.stormwind_gate_closed != closed {
            self.stormwind_gate_closed = closed;
            self.data_epoch = self.data_epoch.wrapping_add(1);
        }
        Ok(())
    }

    pub(crate) fn closed_gate_wmo(&self, placement: u32) -> Option<&shared::ground::WmoCollision> {
        (self.stormwind_gate_closed && placement == shared::ground::stormwind_gate::PLACEMENT)
            .then_some(self.stormwind_gate.as_ref())
            .flatten()
    }

    pub fn primary_tile(&self) -> Option<(u32, u32)> {
        self.primary_tile
    }

    /// Tiles requested beyond the map request's initial square.
    pub fn requested_tile_count(&self) -> usize {
        self.requested_tiles.len()
    }

    pub fn map_name(&self) -> Option<&str> {
        self.map.as_deref()
    }

    /// The terrain height at Bevy (x, z); `None` off the parsed tiles and in a terrain hole,
    /// which has no terrain (TrinityCore `GridMap::getHeight` returns `INVALID_HEIGHT` there;
    /// `chunk_geometry` draws no quad).
    /// Changes whenever the parsed terrain under a foot can have changed.
    pub fn data_epoch(&self) -> u64 {
        self.data_epoch
    }

    pub fn height_at(&self, x: f32, z: f32) -> Option<f32> {
        let (tile, index) = game_engine_core::terrain_height_data::bevy_to_chunk_coords(x, z);
        let (grid, chunk) = self.chunk_heights(tile, index)?;
        let hole_at = |row, col| chunk.is_some_and(|chunk| chunk.hole_at(row, col));
        located_height(grid, hole_at, x, z)
    }

    /// Chunk `index` of parsed tile `tile`: its height grid and, when authored, its holes.
    fn chunk_heights(
        &self,
        tile: (u32, u32),
        (index_x, index_y): (u32, u32),
    ) -> Option<(&ChunkHeightGrid, Option<&game_engine_core::adt::Chunk>)> {
        let root = &self.parsed_tiles.get(&tile)?.root;
        let grid = root
            .height_grids
            .iter()
            .find(|grid| grid.index_x == index_x && grid.index_y == index_y)?;
        let chunk = root
            .chunks
            .iter()
            .find(|chunk| chunk.index_x == index_x && chunk.index_y == index_y);
        Some((grid, chunk))
    }

    /// The terrain heights under the XZ rectangle `[min, max]`, copied so `height_at` can be
    /// answered off the main thread exactly as here.
    pub fn heights_snapshot(&self, min: glam::Vec2, max: glam::Vec2) -> TerrainHeights {
        use game_engine_core::terrain_height_data::bevy_to_chunk_coords;
        // Global chunk indices grow with z along rows and with -x along columns.
        let global = |x: f32, z: f32| {
            let ((row, col), (index_x, index_y)) = bevy_to_chunk_coords(x, z);
            (row * 16 + index_x, col * 16 + index_y)
        };
        let (row_low, col_high) = global(min.x, min.y);
        let (row_high, col_low) = global(max.x, max.y);
        let mut chunks = HashMap::new();
        for row in row_low..=row_high {
            for col in col_low..=col_high {
                let (tile, index) = ((row / 16, col / 16), (row % 16, col % 16));
                if let Some((grid, chunk)) = self.chunk_heights(tile, index) {
                    let mut holes = [[false; 8]; 8];
                    for (quad_row, line) in holes.iter_mut().enumerate() {
                        for (quad_col, hole) in line.iter_mut().enumerate() {
                            *hole = chunk.is_some_and(|chunk| chunk.hole_at(quad_row, quad_col));
                        }
                    }
                    chunks.insert((tile, index), (grid.clone(), holes));
                }
            }
        }
        TerrainHeights { chunks }
    }

    pub fn area_id_at(&self, x: f32, z: f32) -> Option<u32> {
        let (tile, (index_x, index_y)) =
            game_engine_core::terrain_height_data::bevy_to_chunk_coords(x, z);
        self.parsed_tiles
            .get(&tile)?
            .root
            .chunks
            .iter()
            .find(|chunk| chunk.index_x == index_x && chunk.index_y == index_y)
            .map(|chunk| chunk.area_id)
            .filter(|&area_id| area_id != 0)
    }

    fn surface_at(&self, x: f32, z: f32) -> Option<u8> {
        use game_engine_core::terrain_height_data::{bevy_to_chunk_coords, located_quad};
        if !x.is_finite() || !z.is_finite() {
            return None;
        }
        let (tile, index) = bevy_to_chunk_coords(x, z);
        let layers = self.parsed_tiles.get(&tile)?.chunk_surfaces.get(&index)?;
        let (grid, chunk) = self.chunk_heights(tile, index)?;
        let chunk = chunk?;
        let (row, col) = located_quad(grid, x, z);
        // Retail 70688 0x141c04c60: two authored bits per cell select the MCLY entry.
        let layer = (chunk.texture_selection[row] >> (col * 2)) & 3;
        Some(layers[usize::from(layer)])
    }

    /// TerrainType.ID at the contact, including the existing WMO placement override.
    pub fn surface_at_position(&self, position: [f32; 3]) -> u8 {
        use super::assets::wmo_surface_bounds;
        use game_engine_core::{
            spell_visual::footstep_kits::DEFAULT_TERRAIN_TYPE,
            wmo_surface_data::select_ground_at_position,
        };

        let global = self
            .map_wdt
            .iter()
            .filter_map(|map| map.global_wmo.as_ref())
            .filter_map(|wmo| {
                wmo.surface
                    .map(|surface| (wmo_surface_bounds(&wmo.placement, true), surface))
            });
        let streamed = self
            .parsed_tiles
            .values()
            .flat_map(|tile| tile.wmo_surfaces.iter().copied());
        select_ground_at_position(position, global.chain(streamed))
            .or_else(|| self.surface_at(position[0], position[2]))
            .unwrap_or(DEFAULT_TERRAIN_TYPE)
    }

    pub fn water_surface_at(&self, x: f32, z: f32) -> Option<f32> {
        self.water_surfaces_at(x, z)
            .into_iter()
            .max_by(f32::total_cmp)
    }

    pub fn water_surfaces_at(&self, x: f32, z: f32) -> Vec<f32> {
        use game_engine_core::terrain_height_data::{
            WaterLayerSurface, bevy_to_tile_coords, layer_has_water, sample_water_layer_height,
        };

        let Some(water) = self
            .parsed_tiles
            .get(&bevy_to_tile_coords(x, z))
            .and_then(|tile| tile.root.water.as_ref().map(|water| (tile, water)))
        else {
            return Vec::new();
        };
        let (tile, water) = water;
        water
            .chunks
            .iter()
            .enumerate()
            .filter_map(|(index, chunk)| {
                tile.root
                    .chunk_positions
                    .get(index)
                    .map(|position| (chunk, *position))
            })
            .flat_map(|(chunk, position)| {
                chunk.layers.iter().filter_map(move |layer| {
                    if !layer_has_water(layer) {
                        return None;
                    }
                    let surface = WaterLayerSurface::from_layer(layer, position);
                    sample_water_layer_height(&surface, x, z)
                })
            })
            .collect()
    }

    pub fn request_map(&mut self, map: String, tile: (u32, u32)) -> Result<(), String> {
        validate_tile(tile)?;
        if self.map.as_ref() != Some(&map) {
            return self.begin_map(map, tile, square_tiles(tile).collect());
        }
        self.request_tile(tile)
    }

    pub fn request_map_tiles(
        &mut self,
        map: String,
        primary: (u32, u32),
        tiles: &[(u32, u32)],
    ) -> Result<(), String> {
        validate_tile(primary)?;
        for &tile in tiles {
            validate_tile(tile)?;
        }
        let initial_tiles = tiles.iter().copied().chain([primary]).collect();
        if self.map.as_ref() != Some(&map) {
            return self.begin_map(map, primary, initial_tiles);
        }
        for tile in initial_tiles {
            self.request_tile(tile)?;
        }
        Ok(())
    }

    fn begin_map(
        &mut self,
        map: String,
        primary: (u32, u32),
        initial_tiles: BTreeSet<(u32, u32)>,
    ) -> Result<(), String> {
        self.reset()?;
        self.map = Some(map.clone());
        self.primary_tile = Some(primary);
        self.initial_tiles = initial_tiles;
        self.pending_map = true;
        self.send(WorkerRequest::Map {
            generation: self.generation,
            map,
        })
    }

    fn request_tile(&mut self, tile: (u32, u32)) -> Result<(), String> {
        if self.initial_tiles.contains(&tile) || !self.requested_tiles.insert(tile) {
            return Ok(());
        }
        // A global-WMO map has no ADT tiles.
        if self
            .map_wdt
            .as_ref()
            .is_some_and(|wdt| wdt.global_wmo.is_none())
        {
            self.queue_tile(tile)?;
        }
        Ok(())
    }

    pub fn poll(&mut self) -> Result<(), String> {
        if let Some(error) = &self.terminal_error {
            return Err(error.clone());
        }
        loop {
            match self.results.try_recv() {
                Ok(result) => self.accept_result(result)?,
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => {
                    let worker = self.worker.take().expect("worker exists while polling");
                    let error = match worker.join() {
                        Ok(()) => "Native terrain worker exited unexpectedly".into(),
                        Err(panic) => {
                            format!("Native terrain worker panicked: {}", panic_message(panic))
                        }
                    };
                    self.terminal_error = Some(error.clone());
                    return Err(error);
                }
            }
        }
    }

    pub fn reset(&mut self) -> Result<(), String> {
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or("Terrain generation overflow")?;
        self.data_epoch = self.data_epoch.wrapping_add(1);
        self.map = None;
        self.initial_tiles.clear();
        self.primary_tile = None;
        self.pending_map = false;
        self.map_wdt = None;
        self.parsed_tiles.clear();
        self.stormwind_gate = None;
        self.stormwind_gate_closed = false;
        self.pending_tiles.clear();
        self.requested_tiles.clear();
        self.rejected_reported = false;
        self.failures.clear();
        self.map_error = None;
        // The reader is shared by every map in the process; its per-map caches would
        // otherwise keep every visited map's collision groups and decoded images.
        self.requests.send(WorkerRequest::Clear).ok();
        Ok(())
    }

    /// Tiles whose files failed to read or parse, keyed `(tile_y, tile_x)`.
    pub fn failures(&self) -> impl Iterator<Item = (&(u32, u32), &String)> {
        self.failures.iter()
    }

    pub fn map_error(&self) -> Option<&str> {
        self.map_error.as_deref()
    }

    pub fn state(&self) -> TerrainStreamState {
        TerrainStreamState {
            map: self.map.clone(),
            wdt_path: self.map_wdt.as_ref().map(|wdt| wdt.path.clone()),
            wdt_flags: self.map_wdt.as_ref().map(|wdt| wdt.flags.raw),
            global_wmo_fdid: self
                .map_wdt
                .as_ref()
                .and_then(|wdt| wdt.global_wmo.as_ref())
                .and_then(|wmo| wmo.placement.fdid),
            global_wmo_present: self
                .map_wdt
                .as_ref()
                .is_some_and(|wdt| wdt.global_wmo.is_some()),
            pending_map: self.pending_map,
            pending_tiles: self.pending_tiles.iter().copied().collect(),
            parsed_tiles: self
                .parsed_tiles
                .iter()
                .map(|(&tile, parsed)| parsed_tile_state(tile, parsed))
                .collect(),
            failures: self
                .failures
                .iter()
                .map(|(&tile, error)| TileFailure {
                    tile,
                    error: error.clone(),
                })
                .collect(),
            map_error: self.map_error.clone(),
        }
    }

    fn send(&self, request: WorkerRequest) -> Result<(), String> {
        self.requests
            .send(request)
            .map_err(|_| "Native terrain worker is unavailable".into())
    }

    fn queue_tile(&mut self, tile: (u32, u32)) -> Result<(), String> {
        // Only tiles WDT MAIN marks as having an ADT exist; the rest of the load square has
        // no terrain to read. A rejection is reported once per map: returning silently left a
        // preview with `world_attached` true, no tiles, no failures and no error at all.
        if let Some(wdt) = self.map_wdt.as_ref()
            && !wdt.tiles.active.contains(&tile)
        {
            if !self.rejected_reported {
                self.rejected_reported = true;
                let sample: Vec<_> = wdt.tiles.active.iter().copied().take(6).collect();
                godot_warn!(
                    "terrain rejects tile {:?}: not in WDT MAIN active set ({} active, first {:?}); map {}",
                    tile,
                    wdt.tiles.active.len(),
                    sample,
                    self.map.as_deref().unwrap_or("")
                );
            }
            return Ok(());
        }
        if self.pending_tiles.contains(&tile)
            || self.parsed_tiles.contains_key(&tile)
            || self.failures.contains_key(&tile)
        {
            return Ok(());
        }
        let map = self
            .map
            .as_ref()
            .expect("map established before tile request")
            .clone();
        self.send(WorkerRequest::Tile {
            generation: self.generation,
            map,
            tile,
        })?;
        self.pending_tiles.insert(tile);
        Ok(())
    }

    fn accept_result(&mut self, result: WorkerResult) -> Result<(), String> {
        match result {
            WorkerResult::Map { generation, result } if generation == self.generation => {
                self.pending_map = false;
                match result {
                    Ok(wdt) => {
                        let global_wmo = wdt.global_wmo.is_some();
                        self.map_wdt = Some(*wdt);
                        if !global_wmo {
                            let tiles: Vec<_> = self
                                .initial_tiles
                                .union(&self.requested_tiles)
                                .copied()
                                .collect();
                            for tile in tiles {
                                self.queue_tile(tile)?;
                            }
                        }
                    }
                    Err(error) => self.map_error = Some(error),
                }
            }
            WorkerResult::Tile {
                generation,
                tile,
                result,
            } if generation == self.generation => {
                self.pending_tiles.remove(&tile);
                match result {
                    Ok(mut parsed) => {
                        self.drop_held_m2_tiles(&mut parsed);
                        self.parsed_tiles.insert(tile, *parsed);
                        self.data_epoch = self.data_epoch.wrapping_add(1);
                    }
                    Err(error) => {
                        self.failures.insert(tile, error);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl StreamedTerrain {
    /// Drops the M2 LOS files of `parsed` that a parsed tile already holds. Each tile loads
    /// its whole neighbourhood, so without this every file under a column is held, and
    /// sampled, once per parsed neighbour. Parsed tiles are only dropped together (`reset`),
    /// so the held files keep covering every parsed tile's neighbourhood.
    fn drop_held_m2_tiles(&self, parsed: &mut NativeTerrainTile) {
        let held: BTreeSet<&PathBuf> = self
            .parsed_tiles
            .values()
            .flat_map(|tile| tile.m2_floors.iter().chain(&tile.m2_solids))
            .map(|(path, _)| path)
            .collect();
        parsed.m2_floors.retain(|(path, _)| !held.contains(path));
        parsed.m2_solids.retain(|(path, _)| !held.contains(path));
    }
}

/// Terrain heights of a few chunks, copied from the stream for a query off the main thread.
pub(crate) struct TerrainHeights {
    chunks: GroundChunkCache,
}

impl TerrainHeights {
    /// [`StreamedTerrain::height_at`] for a point inside the snapshot's rectangle.
    pub fn height_at(&self, x: f32, z: f32) -> Option<f32> {
        let key = game_engine_core::terrain_height_data::bevy_to_chunk_coords(x, z);
        let (grid, holes) = self.chunks.get(&key)?;
        located_height(grid, |row, col| holes[row][col], x, z)
    }
}

/// Height of (x, z) in `grid`, `None` in a hole of its located quad.
fn located_height(
    grid: &ChunkHeightGrid,
    hole_at: impl Fn(usize, usize) -> bool,
    x: f32,
    z: f32,
) -> Option<f32> {
    use game_engine_core::terrain_height_data::{located_quad, sample_located_chunk_height};
    let (row, col) = located_quad(grid, x, z);
    (!hole_at(row, col)).then(|| sample_located_chunk_height(grid, x, z))
}

fn panic_message(panic: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = panic.downcast_ref::<String>() {
        return message.clone();
    }
    if let Some(message) = panic.downcast_ref::<&str>() {
        return (*message).into();
    }
    "unknown panic".into()
}

fn run_worker(
    reader: impl TerrainReader,
    requests: Receiver<WorkerRequest>,
    results: Sender<WorkerResult>,
) {
    for request in requests {
        let result = match request {
            WorkerRequest::Clear => {
                reader.clear_map_cache();
                continue;
            }
            WorkerRequest::Map { generation, map } => WorkerResult::Map {
                generation,
                result: reader.read_map_wdt(&map).map(Box::new),
            },
            WorkerRequest::Tile {
                generation,
                map,
                tile,
            } => WorkerResult::Tile {
                generation,
                tile,
                result: reader.read_tile(&map, tile).map(Box::new),
            },
        };
        if results.send(result).is_err() {
            return;
        }
    }
}

fn validate_tile(tile: (u32, u32)) -> Result<(), String> {
    if tile.0 >= MAP_TILE_BOUND || tile.1 >= MAP_TILE_BOUND {
        return Err(format!(
            "Terrain tile ({}, {}) outside 0..64",
            tile.0, tile.1
        ));
    }
    Ok(())
}

/// Tiles requested around a map request's primary tile, in each direction.
pub(crate) const LOAD_RADIUS: u32 = 1;

fn square_tiles(center: (u32, u32)) -> impl Iterator<Item = (u32, u32)> {
    let start_y = center.0.saturating_sub(LOAD_RADIUS);
    let start_x = center.1.saturating_sub(LOAD_RADIUS);
    let end_y = (center.0 + LOAD_RADIUS).min(MAP_TILE_BOUND - 1);
    let end_x = (center.1 + LOAD_RADIUS).min(MAP_TILE_BOUND - 1);
    (start_y..=end_y).flat_map(move |y| (start_x..=end_x).map(move |x| (y, x)))
}

fn parsed_tile_state(tile: (u32, u32), parsed: &NativeTerrainTile) -> ParsedTileState {
    ParsedTileState {
        tile,
        root_path: parsed.root_path.clone(),
        tex_path: parsed.tex_path.clone(),
        obj_path: parsed.obj_path.clone(),
        root_chunks: parsed.root.chunks.len(),
        root_height_grids: parsed.root.height_grids.len(),
        tex_chunk_layers: parsed.tex.as_ref().map_or(0, |tex| tex.chunk_layers.len()),
        obj_doodads: parsed.obj.as_ref().map_or(0, |obj| obj.doodads.len()),
        obj_wmos: parsed.obj.as_ref().map_or(0, |obj| obj.wmos.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, mpsc};
    use std::time::{Duration, Instant};

    fn cached_assets() -> NativeTerrainAssets {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        NativeTerrainAssets::new(data_root)
    }

    struct ControlledReader {
        assets: NativeTerrainAssets,
        started: mpsc::Sender<()>,
        release: Mutex<mpsc::Receiver<()>>,
    }

    impl TerrainReader for ControlledReader {
        fn read_map_wdt(&self, map: &str) -> Result<NativeMapWdt, String> {
            if map == "azeroth" {
                self.started.send(()).expect("start notification");
                self.release.lock().unwrap().recv().expect("release read");
            }
            self.assets.read_map_wdt(map)
        }

        fn read_tile(&self, map: &str, tile: (u32, u32)) -> Result<NativeTerrainTile, String> {
            if tile == (32, 48) {
                self.assets.read_tile(map, tile.0, tile.1)
            } else {
                Err(format!("missing tile ({}, {})", tile.0, tile.1))
            }
        }
    }

    fn wait_for(stream: &mut StreamedTerrain, completed: impl Fn(&TerrainStreamState) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            stream.poll().expect("worker alive");
            if completed(&stream.state()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("stream timed out");
    }

    fn water_tile(
        layers: Vec<game_engine_core::asset::adt_format::adt_tex::WaterLayer>,
    ) -> NativeTerrainTile {
        use game_engine_core::adt::Root;
        use game_engine_core::asset::adt_format::adt_tex::{AdtWaterData, ChunkWater};

        NativeTerrainTile {
            root_path: PathBuf::new(),
            tex_path: None,
            obj_path: None,
            root: Root {
                chunks: Vec::new(),
                height_grids: Vec::new(),
                center_surface: [0.0; 3],
                chunk_positions: vec![[0.0; 3]],
                blend_mesh: None,
                flight_bounds: None,
                water: Some(AdtWaterData {
                    chunks: vec![ChunkWater {
                        layers,
                        attributes: None,
                    }],
                }),
                water_error: None,
            },
            tex: None,
            obj: None,
            textures: BTreeMap::new(),
            chunk_surfaces: BTreeMap::new(),
            wmo_floors: Vec::new(),
            wmo_liquids: Vec::new(),
            m2_floors: Vec::new(),
            m2_solids: Vec::new(),
            wmo_surfaces: Vec::new(),
            liquid_materials: BTreeMap::new(),
        }
    }

    fn flat_water(
        height: f32,
        exists: u8,
    ) -> game_engine_core::asset::adt_format::adt_tex::WaterLayer {
        game_engine_core::asset::adt_format::adt_tex::WaterLayer {
            liquid_type: 0,
            liquid_object: 0,
            min_height: height,
            max_height: height,
            x_offset: 0,
            y_offset: 0,
            width: 1,
            height: 1,
            exists: [exists, 0, 0, 0, 0, 0, 0, 0],
            vertex_heights: Vec::new(),
            vertex_uvs: Vec::new(),
            vertex_depths: Vec::new(),
            object_vertex_bytes: Vec::new(),
        }
    }

    fn area_fixture() -> NativeTerrainTile {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/terrain/azeroth_32_48.adt");
        let bytes = std::fs::read(&path).expect("local ADT fixture");
        let root = game_engine_core::adt::parse_root_for_tile(&bytes, 32, 48, None)
            .expect("parsed ADT fixture");
        let mut tile = water_tile(Vec::new());
        tile.root = root;
        tile
    }

    #[test]
    fn surface_query_matches_adjacent_authored_chunks_and_reset() {
        use game_engine_core::asset::adt_format::adt::CHUNK_SIZE;

        let mut stream = StreamedTerrain::with_reader(cached_assets());
        let mut tile = area_fixture();
        let first = tile
            .root
            .height_grids
            .iter()
            .find(|grid| (grid.index_x, grid.index_y) == (0, 0))
            .unwrap();
        let (x, z) = (first.origin_x, first.origin_z);
        tile.chunk_surfaces.insert((0, 0), [5, 2, 5, 5]);
        tile.chunk_surfaces.insert((0, 1), [2; 4]);
        let chunk = tile
            .root
            .chunks
            .iter_mut()
            .find(|chunk| (chunk.index_x, chunk.index_y) == (0, 0))
            .unwrap();
        // Cell at col 1 uses MCLY 1; col 0 uses the base layer.
        chunk.texture_selection[0] = 1 << 2;
        assert_eq!(stream.surface_at(x - 1.0, z + 1.0), None);
        stream.parsed_tiles.insert((32, 48), tile);
        assert_eq!(stream.surface_at(x - 1.0, z + 1.0), Some(5));
        assert_eq!(stream.surface_at(x - 1.0, z + 5.0), Some(2));
        let adjacent = tile_chunk_origin_x(&stream.parsed_tiles[&(32, 48)], 0, 1) - 1.0;
        assert_eq!(stream.surface_at(adjacent, z + 1.0), Some(2));
        assert_eq!(stream.surface_at(x - 2.0 * CHUNK_SIZE - 1.0, z + 1.0), None);
        assert_eq!(stream.surface_at(x + 1.0, z + 1.0), None);
        assert_eq!(stream.surface_at(f32::NAN, z), None);
        stream.reset().unwrap();
        assert_eq!(stream.surface_at(x - 1.0, z + 1.0), None);
        let mut reloaded = area_fixture();
        reloaded.chunk_surfaces.insert((0, 0), [4; 4]);
        stream.parsed_tiles.insert((32, 48), reloaded);
        assert_eq!(stream.surface_at(x - 1.0, z + 1.0), Some(4));
    }

    fn tile_chunk_origin_x(tile: &NativeTerrainTile, index_x: u32, index_y: u32) -> f32 {
        tile.root
            .height_grids
            .iter()
            .find(|grid| (grid.index_x, grid.index_y) == (index_x, index_y))
            .unwrap()
            .origin_x
    }

    #[test]
    fn surface_query_missing_tex_has_no_classification() {
        let mut stream = StreamedTerrain::with_reader(cached_assets());
        let tile = area_fixture();
        let grid = &tile.root.height_grids[0];
        let (x, z) = (grid.origin_x - 1.0, grid.origin_z + 1.0);
        stream.parsed_tiles.insert((32, 48), tile);
        assert_eq!(stream.surface_at(x, z), None);
    }

    #[test]
    fn positioned_surface_uses_wmo_before_terrain_even_without_physics_nodes() {
        use game_engine_core::wmo_surface_data::WmoSurfaceBounds;
        let mut stream = StreamedTerrain::with_reader(cached_assets());
        let mut tile = area_fixture();
        let grid = &tile.root.height_grids[0];
        let position = [grid.origin_x - 1.0, 5.0, grid.origin_z + 1.0];
        tile.chunk_surfaces
            .insert((grid.index_x, grid.index_y), [5; 4]);
        tile.wmo_surfaces.push((
            WmoSurfaceBounds {
                world_min: [position[0] - 5.0, 0.0, position[2] - 5.0],
                world_max: [position[0] + 5.0, 10.0, position[2] + 5.0],
            },
            4,
        ));
        stream.parsed_tiles.insert((32, 48), tile);
        assert_eq!(stream.surface_at_position(position), 4);
        assert_eq!(
            stream.surface_at_position([position[0], 11.0, position[2]]),
            5
        );
        stream.reset().unwrap();
        assert_eq!(stream.surface_at_position(position), 0);
    }

    #[test]
    fn area_query_uses_loaded_tile_and_chunk_bounds() {
        use game_engine_core::asset::adt_format::adt::CHUNK_SIZE;

        let mut stream = StreamedTerrain::with_reader(cached_assets());
        let mut tile = area_fixture();
        for chunk in &mut tile.root.chunks {
            chunk.area_id = match (chunk.index_x, chunk.index_y) {
                (0, 0) => 1519,
                (0, 1) => 1537,
                (0, 2) => 0,
                _ => 0,
            };
        }
        let first = tile
            .root
            .height_grids
            .iter()
            .find(|g| (g.index_x, g.index_y) == (0, 0))
            .unwrap();
        let (x, z) = (first.origin_x, first.origin_z);
        let next = tile
            .root
            .height_grids
            .iter()
            .find(|g| (g.index_x, g.index_y) == (0, 1))
            .unwrap();
        let adjacent_x = next.origin_x - 1.0;
        stream.parsed_tiles.insert((32, 48), tile);

        assert_eq!(stream.area_id_at(x, z + 1.0), Some(1519));
        assert_eq!(stream.area_id_at(x - 1.0, z + 1.0), Some(1519));
        assert_eq!(stream.area_id_at(adjacent_x, z + 1.0), Some(1537));
        assert_eq!(stream.area_id_at(x - 2.0 * CHUNK_SIZE - 1.0, z + 1.0), None);
        assert_eq!(stream.area_id_at(x + 1.0, z + 1.0), None);
        assert_eq!(stream.area_id_at(x - 1.0, z - 1.0), None);
        assert_eq!(stream.area_id_at(f32::NAN, z), None);
    }

    #[test]
    fn area_query_forgets_cleared_generation_and_reads_reloaded_root() {
        let mut stream = StreamedTerrain::with_reader(cached_assets());
        let mut tile = area_fixture();
        let first = tile
            .root
            .height_grids
            .iter()
            .find(|g| (g.index_x, g.index_y) == (0, 0))
            .unwrap();
        let (x, z) = (first.origin_x - 1.0, first.origin_z + 1.0);
        tile.root
            .chunks
            .iter_mut()
            .find(|c| (c.index_x, c.index_y) == (0, 0))
            .unwrap()
            .area_id = 1519;
        stream.parsed_tiles.insert((32, 48), tile);
        assert_eq!(stream.area_id_at(x, z), Some(1519));
        stream.reset().unwrap();
        assert_eq!(stream.area_id_at(x, z), None);
        let mut reloaded = area_fixture();
        reloaded
            .root
            .chunks
            .iter_mut()
            .find(|c| (c.index_x, c.index_y) == (0, 0))
            .unwrap()
            .area_id = 1537;
        stream.parsed_tiles.insert((32, 48), reloaded);
        assert_eq!(stream.area_id_at(x, z), Some(1537));
    }

    #[test]
    fn water_query_selects_only_coordinate_tile_and_highest_existing_layer() {
        let mut stream = StreamedTerrain::with_reader(cached_assets());
        stream.parsed_tiles.insert(
            (32, 32),
            water_tile(vec![
                flat_water(5.0, 1),
                flat_water(40.0, 0),
                flat_water(12.0, 1),
            ]),
        );
        stream
            .parsed_tiles
            .insert((31, 31), water_tile(vec![flat_water(90.0, 1)]));

        assert_eq!(stream.water_surface_at(-1.0, 1.0), Some(12.0));
        assert_eq!(stream.water_surface_at(-5.0, 1.0), None);
        assert_eq!(stream.water_surface_at(1.0, 1.0), None);
    }

    /// Dropping the stream returns while its worker still reads a file: the owner (the
    /// character select campsite, left on Enter World) never waits for it.
    #[test]
    fn dropping_the_stream_does_not_wait_for_the_read_in_hand() {
        let (started, start) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let mut stream = StreamedTerrain::with_reader(ControlledReader {
            assets: cached_assets(),
            started,
            release: Mutex::new(gate),
        });
        stream.request_map("azeroth".into(), (32, 48)).unwrap();
        start
            .recv_timeout(Duration::from_secs(5))
            .expect("worker reads the WDT");
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            release.send(()).expect("worker waits for release");
        });
        let dropping = Instant::now();
        drop(stream);
        let waited = dropping.elapsed();
        releaser.join().unwrap();
        assert!(
            waited < Duration::from_millis(500),
            "drop waited {waited:?} for the read in hand"
        );
    }

    /// The reader lives for the process. `reset` must tell it to drop the per-map caches,
    /// or every visited map keeps its collision groups and decoded images.
    #[test]
    fn reset_clears_the_reader_per_map_cache() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };

        struct CountingReader(Arc<AtomicUsize>);

        impl TerrainReader for CountingReader {
            fn read_map_wdt(&self, _map: &str) -> Result<NativeMapWdt, String> {
                Err("unused".into())
            }

            fn read_tile(
                &self,
                _map: &str,
                _tile: (u32, u32),
            ) -> Result<NativeTerrainTile, String> {
                Err("unused".into())
            }

            fn clear_map_cache(&self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }

        let clears = Arc::new(AtomicUsize::new(0));
        let mut stream = StreamedTerrain::with_reader(CountingReader(Arc::clone(&clears)));
        stream.reset().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while clears.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            stream.poll().expect("worker alive");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(clears.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn worker_panic_remains_an_error_on_subsequent_polls() {
        struct PanickingReader;

        impl TerrainReader for PanickingReader {
            fn read_map_wdt(&self, _map: &str) -> Result<NativeMapWdt, String> {
                panic!("test map reader panic");
            }

            fn read_tile(
                &self,
                _map: &str,
                _tile: (u32, u32),
            ) -> Result<NativeTerrainTile, String> {
                unreachable!("map reader panics before tile requests");
            }
        }

        let mut stream = StreamedTerrain::with_reader(PanickingReader);
        stream.request_map("test".into(), (0, 0)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let first_error = loop {
            if let Err(error) = stream.poll() {
                break error;
            }
            assert!(Instant::now() < deadline, "worker did not exit");
            std::thread::yield_now();
        };
        assert_eq!(
            first_error,
            "Native terrain worker panicked: test map reader panic"
        );
        assert_eq!(stream.poll(), Err(first_error));
    }

    #[test]
    fn cached_global_wmo_map_is_parsed_without_tile_requests() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut stream = StreamedTerrain::new(data_root);
        stream
            .request_map("stormwindjail".into(), (32, 48))
            .unwrap();
        wait_for(&mut stream, |state| !state.pending_map);
        let state = stream.state();
        assert_eq!(state.global_wmo_fdid, Some(108_631));
        assert_eq!(state.wdt_path.unwrap().file_name().unwrap(), "791060.wdt");
        assert!(state.pending_tiles.is_empty());
        assert!(state.parsed_tiles.is_empty());
        assert!(state.failures.is_empty());
        assert!(stream.map_wdt.is_some());
        // The player's tile, requested once the WDT is parsed, has no ADT on a WMO-only map.
        stream
            .request_map("stormwindjail".into(), (31, 31))
            .unwrap();
        let state = stream.state();
        assert!(state.pending_tiles.is_empty());
        assert!(state.failures.is_empty());
    }

    #[test]
    fn bounded_tiles_are_deduplicated_and_parsed_assets_retained() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let reader = ControlledReader {
            assets: cached_assets(),
            started: started_tx,
            release: Mutex::new(release_rx),
        };
        let mut stream = StreamedTerrain::with_reader(reader);
        stream.request_map("azeroth".into(), (32, 48)).unwrap();
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        stream.request_map("azeroth".into(), (32, 48)).unwrap();
        release_tx.send(()).unwrap();
        wait_for(&mut stream, |state| {
            state.pending_tiles.is_empty()
                && !state.pending_map
                && state.parsed_tiles.len() + state.failures.len() == 9
        });
        let state = stream.state();
        assert_eq!(state.parsed_tiles.len(), 1);
        assert_eq!(state.failures.len(), 8);
        let parsed = &state.parsed_tiles[0];
        assert_eq!(parsed.tile, (32, 48));
        assert_eq!(parsed.root_chunks, 256);
        assert!(parsed.tex_chunk_layers > 0);
        assert!(parsed.obj_doodads > 0);
        assert_eq!(parsed.root_path.file_name().unwrap(), "778027.adt");
        assert_eq!(
            parsed.tex_path.as_ref().unwrap().file_name().unwrap(),
            "778030.adt"
        );
        assert_eq!(
            parsed.obj_path.as_ref().unwrap().file_name().unwrap(),
            "778028.adt"
        );
        assert_eq!(parsed.root_height_grids, 256);
        assert!(parsed.obj_wmos > 0 || parsed.obj_doodads > 0);
        assert!(
            state
                .failures
                .iter()
                .all(|failure| failure.error.contains("missing tile") && failure.tile != (32, 48))
        );
        assert!(state.wdt_flags.is_some());
        assert_eq!(stream.parsed_tiles.len(), 1);
        assert!(stream.parsed_tiles.contains_key(&(32, 48)));
    }

    #[test]
    fn explicit_initial_tiles_load_only_supplied_tiles_then_same_map_adds_one() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let reader = ControlledReader {
            assets: cached_assets(),
            started: started_tx,
            release: Mutex::new(release_rx),
        };
        let mut stream = StreamedTerrain::with_reader(reader);
        stream
            .request_map_tiles("azeroth".into(), (31, 37), &[(31, 36), (31, 37), (31, 36)])
            .unwrap();
        assert_eq!(stream.primary_tile(), Some((31, 37)));
        assert_eq!(stream.initial_tiles().len(), 2);
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        stream.request_map("azeroth".into(), (31, 36)).unwrap();
        // A same-map request adds a tile; the map request's tile stays.
        assert_eq!(stream.primary_tile(), Some((31, 37)));
        release_tx.send(()).unwrap();
        wait_for(&mut stream, |state| {
            !state.pending_map && state.pending_tiles.is_empty() && state.failures.len() == 2
        });
        let failed_tiles: BTreeSet<_> = stream.state().failures.iter().map(|f| f.tile).collect();
        assert_eq!(failed_tiles, BTreeSet::from([(31, 36), (31, 37)]));
        assert!(stream.state().parsed_tiles.is_empty());

        stream.request_map("azeroth".into(), (31, 38)).unwrap();
        wait_for(&mut stream, |state| {
            state.pending_tiles.is_empty() && state.failures.len() == 3
        });
        let failed_tiles: BTreeSet<_> = stream.state().failures.iter().map(|f| f.tile).collect();
        assert_eq!(failed_tiles, BTreeSet::from([(31, 36), (31, 37), (31, 38)]));
        stream.reset().unwrap();
        assert_eq!(stream.primary_tile(), None);
    }

    #[test]
    fn same_map_request_before_wdt_ready_adds_only_requested_tile() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let reader = ControlledReader {
            assets: cached_assets(),
            started: started_tx,
            release: Mutex::new(release_rx),
        };
        let mut stream = StreamedTerrain::with_reader(reader);
        stream
            .request_map_tiles("azeroth".into(), (31, 37), &[(31, 36)])
            .unwrap();
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        stream.request_map("azeroth".into(), (31, 38)).unwrap();
        release_tx.send(()).unwrap();
        wait_for(&mut stream, |state| {
            !state.pending_map && state.pending_tiles.is_empty() && state.failures.len() == 3
        });
        let failed_tiles: BTreeSet<_> = stream.state().failures.iter().map(|f| f.tile).collect();
        assert_eq!(failed_tiles, BTreeSet::from([(31, 36), (31, 37), (31, 38)]));
    }

    #[test]
    fn explicit_initial_tiles_reject_invalid_coordinates_without_changing_map() {
        let mut stream = StreamedTerrain::with_reader(cached_assets());
        assert_eq!(
            stream.request_map_tiles("azeroth".into(), (31, 37), &[(31, 36), (64, 0)]),
            Err("Terrain tile (64, 0) outside 0..64".into())
        );
        assert_eq!(stream.state().map, None);
        assert!(!stream.state().pending_map);
    }

    #[test]
    fn explicit_initial_tiles_skip_global_wmo_map() {
        let mut stream = StreamedTerrain::with_reader(cached_assets());
        stream
            .request_map_tiles("stormwindjail".into(), (32, 48), &[(31, 36), (31, 37)])
            .unwrap();
        wait_for(&mut stream, |state| !state.pending_map);
        let state = stream.state();
        assert!(state.global_wmo_present);
        assert!(state.pending_tiles.is_empty());
        assert!(state.parsed_tiles.is_empty());
        assert!(state.failures.is_empty());
    }

    #[test]
    fn stale_results_do_not_replace_revisited_map_or_reset_state() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let reader = ControlledReader {
            assets: cached_assets(),
            started: started_tx,
            release: Mutex::new(release_rx),
        };
        let mut stream = StreamedTerrain::with_reader(reader);
        stream.request_map("azeroth".into(), (32, 48)).unwrap();
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        stream
            .request_map("stormwindjail".into(), (32, 48))
            .unwrap();
        stream.reset().unwrap();
        assert_eq!(stream.state().map, None);
        stream.request_map("azeroth".into(), (32, 48)).unwrap();
        release_tx.send(()).unwrap();
        release_tx.send(()).unwrap();
        wait_for(&mut stream, |state| {
            state.pending_tiles.is_empty() && !state.pending_map
        });
        assert_eq!(stream.state().map.as_deref(), Some("azeroth"));
        assert!(stream.state().global_wmo_fdid.is_none());
        assert_eq!(stream.state().parsed_tiles.len(), 1);
    }

    #[test]
    fn missing_map_surfaces_read_error_without_scheduling_tiles() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut stream = StreamedTerrain::new(data_root);
        stream
            .request_map("map_that_does_not_exist_999".into(), (0, 0))
            .unwrap();
        wait_for(&mut stream, |state| !state.pending_map);
        let state = stream.state();
        assert!(
            state
                .map_error
                .unwrap()
                .contains("no Directory map_that_does_not_exist_999")
        );
        assert!(state.pending_tiles.is_empty());
        assert!(state.parsed_tiles.is_empty());
    }

    /// Murder Row (2813) has ADTs only on tiles (40..=41, 14..=16). The load square around
    /// its entrance tile (41, 15) reaches row 42, which WDT MAIN marks absent: those tiles
    /// are never read and never reported as failures.
    #[test]
    fn load_square_skips_tiles_absent_from_wdt_main() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut stream = StreamedTerrain::new(data_root);
        stream.request_map("2813".into(), (41, 15)).unwrap();
        wait_for(&mut stream, |state| {
            !state.pending_map && state.pending_tiles.is_empty()
        });
        let state = stream.state();
        assert_eq!(state.map_error, None);
        let read: BTreeSet<_> = state
            .parsed_tiles
            .iter()
            .map(|parsed| parsed.tile)
            .chain(state.failures.iter().map(|failure| failure.tile))
            .collect();
        let active = BTreeSet::from([(40, 14), (40, 15), (40, 16), (41, 14), (41, 15), (41, 16)]);
        assert_eq!(read, active);
        // Walking further onto absent tiles requests nothing either.
        stream.request_map("2813".into(), (43, 15)).unwrap();
        let state = stream.state();
        assert!(state.pending_tiles.is_empty());
        assert!(
            state
                .failures
                .iter()
                .all(|failure| active.contains(&failure.tile))
        );
    }
}
