//! Real replicated usable game-object M2s, including stones and ritual portals,
//! resolved through build-pinned GameObjectDisplayInfo. A new object's node is placed at
//! once; workers extract, parse and decode its model, and the main thread attaches the
//! visual within a per-frame budget (`attach_loaded_visuals`), as world objects stream.
type ObjectVisual = (
    Gd<Node3D>,
    Option<Rc<ModelParticles>>,
    Option<(Arc<CachedModel>, PathBuf)>,
);

use crate::{
    assets::{
        M2_BOUNDS_META, build_model,
        creature::{
            CachedModel, DecodedTextures, authored_model_resolver, cache_model_textures,
            decode_new_textures, load_model_files, model_asset_root, model_texture_dir,
            publish_decoded_texture,
        },
    },
    lighting::TerrainLight,
    particles::{ModelParticles, ParticlePools, PlacedParticles, view_basis},
    terrain::scenery::SceneryDistance,
    wmo::portals::HalfSpace,
    world_models::{bind_visual_light, mesh_bounds},
};
use game_engine_core::{
    asset_loader::{AssetLoader, Priority},
    asset_product::AssetProduct,
    client_options_data::SoundOptionsFile,
    csv_util::parse_csv_line,
};
use game_engine_network::replica::Unit;
use game_engine_ui_model::survival_bases::RoomInteriorFaces;
use game_engine_ui_model::wow_cursor_data::ActiveWowCursor;
use godot::{
    classes::{
        AudioStream, AudioStreamOggVorbis, AudioStreamPlayer3D, CollisionShape3D,
        ConcavePolygonShape3D, Node3D, PhysicsDirectSpaceState3D, PhysicsRayQueryParameters3D,
        PhysicsServer3D, StaticBody3D, physics_server_3d::BodyState,
    },
    prelude::*,
};
use osso_asset_resolver::CascListfileResolver;
use shared::components::{Position, Rotation};
use shared::protocol::{
    GAMEOBJECT_TYPE_BATTLEGROUND_FLAG, GAMEOBJECT_TYPE_BUTTON, GAMEOBJECT_TYPE_CHAIR,
    GAMEOBJECT_TYPE_GENERIC, GAMEOBJECT_TYPE_GUILD_BANK, GAMEOBJECT_TYPE_MAILBOX,
    GAMEOBJECT_TYPE_MEETINGSTONE, GAMEOBJECT_TYPE_RITUAL, GAMEOBJECT_TYPE_SPELL_FOCUS,
    GameObjectAnimation, GameObjectCollision, GameObjectInfo, GameObjectModelPart,
    GameObjectModels, GameObjectVisible, SURVIVAL_FARM_PLOT_ENTRY, SURVIVAL_FIRE_ENTRY,
    UseGameObject,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) mod farm_visuals;
#[path = "game_objects/floor_ray_parity_fixture.rs"]
mod floor_ray_parity_fixture;
pub(crate) mod transport_wmo;

/// Separate from baked scenery: only these live meshes follow GO collision state.
pub(crate) const GAME_OBJECT_LAYER: u32 = 1 << 5;
const COLLISION_BENCH_SAMPLES: usize = 1200;
const COLLISION_BENCH_WARMUP: usize = 120;
const COLLISION_BENCH_PLAYERS: usize = 6;
const COLLISION_BENCH_WALL_LENGTH: f32 = 7.0;
/// GameObjectDisplayInfoXSoundKit: display 200 uses SoundKit 3244, the large fire loop.
const SURVIVAL_FIRE_SOUND_FILE_DATA_ID: u32 = 566129;
/// SoundKit 3244 VolumeFloat and minimum distance.
const SURVIVAL_FIRE_SOUND_VOLUME: f32 = 0.4;
const SURVIVAL_FIRE_SOUND_MIN_DISTANCE: f32 = 8.0;
/// SoundKit 3244 DistanceCutoff.
const SURVIVAL_FIRE_SOUND_MAX_DISTANCE: f32 = 30.0;

fn calculate_survival_fire_sound_gain(settings: &SoundOptionsFile) -> f32 {
    if settings.muted {
        0.0
    } else {
        SURVIVAL_FIRE_SOUND_VOLUME * settings.master_volume * settings.effects_volume
    }
}

fn load_survival_fire_sound(data_root: &Path) -> Result<Gd<AudioStream>, String> {
    let path = data_root.join(format!("sounds/{SURVIVAL_FIRE_SOUND_FILE_DATA_ID}.ogg"));
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Read survival fire sound {}: {error}", path.display()))?;
    if !bytes.starts_with(b"OggS") {
        return Err(format!(
            "Survival fire sound {} is not Ogg data",
            path.display()
        ));
    }
    let buffer = PackedByteArray::from(bytes.as_slice());
    let mut stream = AudioStreamOggVorbis::load_from_buffer(&buffer)
        .ok_or_else(|| format!("Godot rejected survival fire sound {}", path.display()))?;
    stream.set_loop(true);
    stream.set_name("SurvivalFireLoop");
    Ok(stream.upcast())
}

fn attach_survival_fire_sound(
    parent: &mut Gd<Node3D>,
    stream: &Gd<AudioStream>,
    gain: f32,
) -> Gd<AudioStreamPlayer3D> {
    let mut player = AudioStreamPlayer3D::new_alloc();
    player.set_name("SurvivalFireSound");
    player.set_stream(stream);
    player.set_unit_size(SURVIVAL_FIRE_SOUND_MIN_DISTANCE);
    player.set_max_distance(SURVIVAL_FIRE_SOUND_MAX_DISTANCE);
    player.set_volume_linear(gain);
    parent.add_child(&player);
    player
}

fn measure_live_queries(
    space: &Gd<PhysicsDirectSpaceState3D>,
    feet: glam::Vec3,
) -> (Vec<f64>, i64) {
    let mut samples = Vec::with_capacity(COLLISION_BENCH_SAMPLES);
    let mut hits = 0_i64;
    for frame in 0..(COLLISION_BENCH_WARMUP + COLLISION_BENCH_SAMPLES) {
        let started = std::time::Instant::now();
        for player in 0..COLLISION_BENCH_PLAYERS {
            let angle = ((frame + player * 60) as f32).to_radians();
            let direction = glam::Vec3::new(angle.cos(), 0.0, angle.sin());
            let point = feet + direction * (player as f32 * 0.25);
            hits += i64::from(floor_hit(space, point).is_some());
            hits += i64::from(
                crate::wmo::collision::wall_hit(
                    space,
                    point + glam::Vec3::Y,
                    direction,
                    COLLISION_BENCH_WALL_LENGTH,
                )
                .is_some(),
            );
        }
        if frame >= COLLISION_BENCH_WARMUP {
            samples.push(started.elapsed().as_secs_f64() * 1e6);
        }
    }
    samples.sort_by(f64::total_cmp);
    (samples, hits)
}

/// Main-thread time per frame for publishing game-object textures and attaching visuals.
const VISUAL_BUDGET: Duration = Duration::from_millis(8);

/// Worker result: a parsed model and its decoded textures not yet on the GPU.
type LoadedVisual = (Arc<CachedModel>, DecodedTextures);

struct FarmAppearance {
    scale: f32,
    shown_display: Option<u32>,
    revealing_field: bool,
}

impl Default for FarmAppearance {
    fn default() -> Self {
        Self {
            scale: 1.0,
            shown_display: None,
            revealing_field: false,
        }
    }
}

struct VisualRequest {
    object: u64,
    fdid: u32,
    doodad: Option<Box<transport_wmo::TransportDoodad>>,
}

struct ObjectNode {
    /// The display its visual shows (or will show once loaded).
    display_id: u32,
    /// The model parts it draws instead of a display (housing room-kit walls).
    models: Option<Vec<GameObjectModelPart>>,
    /// Template entry, for error context.
    entry: u32,
    /// Whether the object takes a cursor and so a pick area.
    pickable: bool,
    /// Whether its authored collision body answers the game-object layer.
    collision: bool,
    node: Gd<Node3D>,
    animation: Option<GameObjectAnimation>,
    /// The replicated animation that arrived before the visual did.
    pending_animation: Option<GameObjectAnimation>,
    particles: Option<PlacedParticles>,
    ribbons: Option<crate::ribbons::PlacedRibbons>,
    fire_sound: Option<Gd<AudioStreamPlayer3D>>,
    farm: Option<FarmAppearance>,
}

impl ObjectNode {
    fn has_visual(&self) -> bool {
        self.node.has_node("GameObjectModel")
    }
}
pub(crate) struct GameObjects {
    data_root: PathBuf,
    kind_resolver: CascListfileResolver,
    fire_sound_stream: Option<Result<Gd<AudioStream>, String>>,
    fire_sound_gain: Option<f32>,
    displays: Option<Result<HashMap<u32, u32>, String>>,
    animation_fallbacks: Option<Result<HashMap<u16, u16>, String>>,
    objects: HashMap<u64, ObjectNode>,
    farm_visuals: farm_visuals::FarmVisuals,
    field_reveals: Vec<u64>,
    ripening_cues: HashSet<u64>,
    kit_room_faces: BTreeMap<u64, RoomInteriorFaces>,
    /// Objects whose authored collision answers the game-object layer. When none does, a
    /// floor ray on that layer cannot hit and the query is skipped.
    colliding: usize,
    /// Bumped whenever a colliding object's placement changes, so a ground sample taken
    /// before the change is not reused after it.
    collision_epoch: u64,
    /// Model-space bounds of each collision shape's faces, by shape instance.
    shape_bounds: HashMap<InstanceId, (glam::Vec3, glam::Vec3)>,
    transports: HashMap<u64, crate::transport_motion::TransportView>,
    sailing: HashMap<u64, crate::transport_motion::SailingView>,
    fixtures: HashMap<u64, shared::protocol::SurvivalBoatFixture>,
    light: Option<TerrainLight>,
    particles: Option<ParticlePools>,
    loader: AssetLoader<u32, LoadedVisual>,
    /// Models that arrived from the workers, publishing their textures one at a time.
    arrived: VecDeque<(u32, Result<LoadedVisual, String>)>,
    /// Models whose textures are all published, by FileDataID.
    models: HashMap<u32, Result<Arc<CachedModel>, String>>,
    /// Objects and hull doodads waiting for their model, in arrival order.
    waiting: VecDeque<VisualRequest>,
}

/// Worker: extract and parse model `fdid` and decode the textures it draws with.
fn load_visual_files(data_root: &Path, fdid: u32) -> Result<LoadedVisual, String> {
    let resolver = load_game_object_model_resolver(data_root, fdid)?;
    let cached = load_model_files(&resolver, data_root, fdid)?;
    let fdids = cache_model_textures(&resolver, data_root, &[0; 3], &cached.model)?;
    let textures = decode_new_textures(model_asset_root(&cached)?, &fdids)?;
    Ok((cached, textures))
}

fn load_game_object_model_resolver(
    data_root: &Path,
    fdid: u32,
) -> Result<Arc<CascListfileResolver>, String> {
    // GameObjectDisplayInfo comes from the active Retail catalog.
    authored_model_resolver(data_root, AssetProduct::Retail, fdid)
}

fn parse_displays(text: &str) -> Result<HashMap<u32, u32>, String> {
    let mut lines = text.lines();
    let headers = parse_csv_line(lines.next().ok_or("Empty GameObjectDisplayInfo.csv")?);
    let id = headers
        .iter()
        .position(|h| h == "ID")
        .ok_or("GameObjectDisplayInfo lacks ID")?;
    let fdid = headers
        .iter()
        .position(|h| h == "FileDataID")
        .ok_or("GameObjectDisplayInfo lacks FileDataID")?;
    lines
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let row = parse_csv_line(line);
            let number = |index: usize| {
                row.get(index)
                    .ok_or_else(|| format!("Incomplete GameObjectDisplayInfo row: {line}"))?
                    .parse::<u32>()
                    .map_err(|e| format!("GameObjectDisplayInfo row {line}: {e}"))
            };
            Ok((number(id)?, number(fdid)?))
        })
        .collect()
}

pub(crate) const GAMEOBJECT_TYPE_CHEST: u8 = 3;
pub(crate) const GAMEOBJECT_TYPE_GOOBER: u8 = 10;
/// Its use casts the template's spell on the user (TC GameObject::Use).
pub(crate) const GAMEOBJECT_TYPE_SPELLCASTER: u8 = 22;

/// The model's yaw inside its object node.
const MODEL_YAW: f32 = -std::f32::consts::FRAC_PI_2;

/// Only the two authored scripted bombs admit manual trap interaction.
fn is_seaforium_bomb(info: &GameObjectInfo) -> bool {
    info.go_type == 6 && matches!(info.entry, 195235 | 195331)
}

/// A ripe world-field anchor has no model of its own; its MDDF doodad is its visual.
fn is_invisible_world_field_anchor(info: &GameObjectInfo) -> bool {
    info.entry == SURVIVAL_FARM_PLOT_ENTRY && info.display_id == 0
}

/// A survival crafting station (workbench, campfire, forge, anvil, stove, tanning rack,
/// loom, alchemy table, smokehouse): using it opens the survivor's crafting window.
pub(crate) fn is_survival_station(info: &GameObjectInfo) -> bool {
    info.go_type == GAMEOBJECT_TYPE_SPELL_FOCUS
        && matches!(
            info.entry,
            shared::protocol::SURVIVAL_WORKBENCH_ENTRY
                | shared::protocol::SURVIVAL_CAMPFIRE_ENTRY
                | shared::protocol::SURVIVAL_STATION_ENTRY
        )
}

/// The shown object's pointer cursor and soft-target icon. Retail templates can send
/// `IconName`; by default mailboxes use Mail and other usable objects use the gear.
pub(crate) fn game_object_info_cursor(info: &GameObjectInfo) -> Option<ActiveWowCursor> {
    if info.entry == shared::protocol::SURVIVAL_BOAT_ENTRY
        || is_seaforium_bomb(info)
        || is_survival_station(info)
    {
        Some(ActiveWowCursor::Interact)
    } else {
        game_object_cursor(info.go_type)
    }
}

/// Use exactly the game objects that advertise interaction. The server validates
/// reach, locks and whether the object has an implemented action.
pub(crate) fn game_object_use_request(id: u64, info: &GameObjectInfo) -> Option<UseGameObject> {
    game_object_info_cursor(info).map(|_| UseGameObject { object: id })
}

pub(crate) fn game_object_cursor(go_type: u8) -> Option<ActiveWowCursor> {
    match go_type {
        GAMEOBJECT_TYPE_MAILBOX => Some(ActiveWowCursor::Mail),
        shared::protocol::GAMEOBJECT_TYPE_GATHERING_NODE => Some(ActiveWowCursor::Interact),
        GAMEOBJECT_TYPE_GUILD_BANK
        | GAMEOBJECT_TYPE_BUTTON
        | GAMEOBJECT_TYPE_CHAIR
        | GAMEOBJECT_TYPE_MEETINGSTONE
        | GAMEOBJECT_TYPE_RITUAL
        | shared::protocol::GAMEOBJECT_TYPE_KEYSTONE_RECEPTACLE
        | shared::protocol::GAMEOBJECT_TYPE_HOUSING_PLOT
        | GAMEOBJECT_TYPE_CHEST
        | GAMEOBJECT_TYPE_GOOBER
        | GAMEOBJECT_TYPE_SPELLCASTER
        | GAMEOBJECT_TYPE_BATTLEGROUND_FLAG
        | shared::protocol::GAMEOBJECT_TYPE_BATTLEGROUND_FLAG_DROP
        | shared::protocol::GAMEOBJECT_TYPE_FLAGSTAND
        | shared::protocol::GAMEOBJECT_TYPE_CAPTURE_POINT
        // A survivor's fishing bobber: using it on a bite hooks the fish.
        | shared::protocol::GAMEOBJECT_TYPE_FISHINGNODE => Some(ActiveWowCursor::Interact),
        _ => None,
    }
}

fn game_object_is_renderable(go_type: u8) -> bool {
    matches!(
        go_type,
        0 | 6
            | transport_wmo::GAMEOBJECT_TYPE_MAP_OBJ_TRANSPORT
            | GAMEOBJECT_TYPE_GENERIC
            | GAMEOBJECT_TYPE_SPELL_FOCUS
            | shared::protocol::GAMEOBJECT_TYPE_TRAPDOOR
    ) || game_object_cursor(go_type).is_some()
}

/// The top centre of an M2's bounding box placed by `model` (the model node's global
/// transform).
fn bounds_top(model: Transform3D, bounds: Aabb) -> Vector3 {
    let top = bounds.center() + Vector3::new(0.0, bounds.size.y / 2.0, 0.0);
    model * top
}

impl GameObjects {
    pub fn new(data_root: PathBuf) -> Self {
        let loader = {
            let data_root = data_root.clone();
            AssetLoader::new("game-objects", 1, move |&fdid: &u32| {
                load_visual_files(&data_root, fdid)
            })
        };
        Self {
            loader,
            kind_resolver: crate::assets::creature::local_resolver(&data_root),
            fire_sound_stream: None,
            fire_sound_gain: None,
            arrived: VecDeque::new(),
            models: HashMap::new(),
            waiting: VecDeque::new(),
            data_root,
            displays: None,
            animation_fallbacks: None,
            objects: HashMap::new(),
            farm_visuals: farm_visuals::FarmVisuals::default(),
            field_reveals: Vec::new(),
            ripening_cues: HashSet::new(),
            kit_room_faces: BTreeMap::new(),
            colliding: 0,
            shape_bounds: HashMap::new(),
            collision_epoch: 0,
            transports: HashMap::new(),
            sailing: HashMap::new(),
            fixtures: HashMap::new(),
            light: None,
            particles: None,
        }
    }
    pub fn enable_particles(&mut self, density: f32) {
        self.particles = Some(ParticlePools::new(density));
    }
    pub fn set_particle_density(&mut self, density: f32) {
        if let Some(pools) = &mut self.particles {
            pools.set_density(density);
        }
    }

    pub(crate) fn sync_fire_sound_gain(&mut self, settings: &SoundOptionsFile) {
        let gain = calculate_survival_fire_sound_gain(settings);
        if self.fire_sound_gain == Some(gain) {
            return;
        }
        self.fire_sound_gain = Some(gain);
        for object in self.objects.values_mut() {
            let Some(player) = object.fire_sound.as_mut() else {
                continue;
            };
            player.set_volume_linear(gain);
            if gain == 0.0 {
                player.stop();
            } else if !player.is_playing() {
                player.play();
            }
        }
    }

    fn load_or_cache_fire_sound_stream(&mut self) -> Result<Gd<AudioStream>, String> {
        if let Some(stream) = &self.fire_sound_stream {
            return stream.clone();
        }
        let stream = load_survival_fire_sound(&self.data_root);
        self.fire_sound_stream = Some(stream.clone());
        stream
    }
    /// Measure actual Godot GO-floor and WMO/live-GO wall rays in the loaded arena.
    /// Synchronous query microbenchmark: six nearby simulated positions, not full frame time.
    pub(crate) fn benchmark_live_queries(
        &self,
        space: &Gd<PhysicsDirectSpaceState3D>,
        feet: glam::Vec3,
    ) -> VarDictionary {
        let (samples, hits) = measure_live_queries(space, feet);
        let mut result = VarDictionary::new();
        result.set("query_microbenchmark", true);
        result.set("warmup_discarded_samples", COLLISION_BENCH_WARMUP as i64);
        result.set("samples", COLLISION_BENCH_SAMPLES as i64);
        result.set("players_per_sample", COLLISION_BENCH_PLAYERS as i64);
        result.set("floor_queries_per_sample", COLLISION_BENCH_PLAYERS as i64);
        result.set("wall_queries_per_sample", COLLISION_BENCH_PLAYERS as i64);
        result.set("loaded_objects", self.objects.len() as i64);
        let bodies = self
            .objects
            .values()
            .filter_map(|object| object.node.get_node_or_null("GameObjectModel/M2Collision"));
        let active = bodies
            .filter_map(|body| body.try_cast::<StaticBody3D>().ok())
            .filter(|body| body.get_collision_layer() & GAME_OBJECT_LAYER != 0)
            .count();
        result.set("active_hulls", active as i64);
        result.set("observed_hits", hits);
        for (name, index) in [
            ("p50_us", 600),
            ("p95_us", 1140),
            ("p99_us", 1188),
            ("max_us", 1199),
        ] {
            result.set(name, samples[index]);
        }
        result
    }

    /// Whether `id` is a shown usable game object.
    pub fn contains(&self, id: u64) -> bool {
        self.objects.contains_key(&id)
    }
    pub fn position(&self, id: u64) -> Option<Vector3> {
        Some(self.objects.get(&id)?.node.get_global_position())
    }
    pub fn transport_pose(&self, id: u64) -> Option<shared::transport_route::TransportPose> {
        self.transports
            .get(&id)
            .map(|view| view.pose())
            .or_else(|| self.sailing.get(&id).map(|view| view.pose()))
    }
    pub fn advance_transports(&mut self, delta: f32) {
        self.advance_sailing(delta);
        for (id, view) in &mut self.transports {
            view.advance(delta);
            let pose = view.pose();
            let object = self
                .objects
                .get_mut(id)
                .expect("transport view has a rendered object");
            object.node.set_position(Vector3::new(
                pose.position[0],
                pose.position[2],
                -pose.position[1],
            ));
            object.node.set_rotation(Vector3::new(
                0.0,
                pose.orientation + std::f32::consts::FRAC_PI_2,
                0.0,
            ));
            // Node3D transform notifications are deferred. Input queries this deck in
            // this same frame, so publish its actual child-body transform now.
            let mut body = object
                .node
                .get_node_as::<StaticBody3D>("GameObjectModel/M2Collision");
            body.force_update_transform();
        }
    }

    pub(crate) fn is_sailing_hull(&self, id: u64) -> bool {
        self.sailing.contains_key(&id)
    }

    pub(crate) fn carrying_object(&self, id: u64) -> u64 {
        self.fixtures
            .get(&id)
            .map_or(id, |fixture| fixture.transport)
    }

    fn advance_sailing(&mut self, dt: f32) {
        for (id, view) in &mut self.sailing {
            if !view.advance(dt) {
                continue;
            }
            let hull = &mut self.objects.get_mut(id).expect("sailing hull visual").node;
            place_on_transport(hull, view.pose());
        }
        for (&id, fixture) in &self.fixtures {
            let Some(ship) = self.sailing.get(&fixture.transport) else {
                continue;
            };
            let pose = ship
                .pose()
                .local_to_world(shared::transport_route::TransportPose {
                    position: fixture.position,
                    orientation: fixture.orientation,
                });
            let Some(obj) = self.objects.get_mut(&id) else {
                continue;
            };
            place_on_transport(&mut obj.node, pose);
        }
    }

    /// Rebind only the kit room surfaces that changed. A late-attached visual receives
    /// the same settings when its model loads.
    pub(crate) fn update_kit_room_faces(&mut self, faces: BTreeMap<u64, RoomInteriorFaces>) {
        for (&id, &wanted) in &faces {
            if self.kit_room_faces.get(&id) != Some(&wanted)
                && let Some(model) = self.model_node(id)
            {
                crate::wmo::scene::bind_kit_room_ambient(&model, wanted);
            }
        }
        for &id in self.kit_room_faces.keys() {
            if !faces.contains_key(&id)
                && let Some(model) = self.model_node(id)
            {
                crate::wmo::scene::bind_kit_room_ambient(&model, RoomInteriorFaces::default());
            }
        }
        self.kit_room_faces = faces;
    }

    /// The loaded model node of object `id`.
    fn model_node(&self, id: u64) -> Option<Gd<Node3D>> {
        self.objects
            .get(&id)?
            .node
            .get_node_or_null("GameObjectModel")?
            .try_cast::<Node3D>()
            .ok()
    }

    /// Object `id`'s loaded model, to tell when it is rebuilt.
    pub(crate) fn model_instance(&self, id: u64) -> Option<InstanceId> {
        self.model_node(id).map(|model| model.instance_id())
    }

    /// Fade object `id`'s meshes to `transparency` (`GeometryInstance3D`, 0 opaque); the
    /// meshes it set.
    pub(crate) fn set_transparency(&self, id: u64, transparency: f32) -> usize {
        let Some(model) = self.model_node(id) else {
            return 0;
        };
        let meshes = model
            .find_children_ex("*")
            .type_("MeshInstance3D")
            .owned(false)
            .done();
        for mesh in meshes.iter_shared() {
            mesh.cast::<godot::classes::MeshInstance3D>()
                .set_transparency(transparency);
        }
        meshes.len()
    }

    /// Object `id`'s authored collision body.
    pub(crate) fn collision_rid(&self, id: u64) -> Option<Rid> {
        self.model_node(id)?
            .get_node_or_null("M2Collision")?
            .try_cast::<StaticBody3D>()
            .ok()
            .map(|body| body.get_rid())
    }

    /// The top centre of the object's model bounds, where its soft target icon sits.
    pub fn icon_anchor(&self, id: u64) -> Option<Vector3> {
        let model = self
            .objects
            .get(&id)?
            .node
            .get_node_or_null("GameObjectModel")?
            .try_cast::<Node3D>()
            .ok()?;
        let bounds = model.get_meta(M2_BOUNDS_META).try_to::<Aabb>().ok()?;
        Some(bounds_top(model.get_global_transform(), bounds))
    }
    pub fn upsert(
        &mut self,
        parent: &mut Gd<Node3D>,
        unit: Unit,
        info: &GameObjectInfo,
    ) -> Result<(), String> {
        let id = unit.server_id;
        if unit
            .get::<GameObjectVisible>()
            .is_some_and(|visible| !visible.0)
        {
            self.remove(id);
            return Ok(());
        }
        if !game_object_is_renderable(info.go_type) {
            self.remove(id);
            return Ok(());
        }
        let Some(position) = unit.get::<Position>() else {
            return Ok(());
        };
        // Initial component fragments may arrive separately; never infer collision from art.
        let Some(collision) = unit.get::<GameObjectCollision>() else {
            return Ok(());
        };
        if !info.scale.is_finite() || info.scale <= 0.0 {
            return Err(format!(
                "Game object {id} has invalid replicated scale {}",
                info.scale
            ));
        }
        let parts = unit
            .get::<GameObjectModels>()
            .map(|models| models.0.as_slice());
        let previous = self.objects.get(&id);
        let old_display = previous.map(|object| object.display_id);
        let display_changed = old_display != Some(info.display_id);
        let parts_changed = previous.is_some_and(|object| object.models.as_deref() != parts);
        let changed = display_changed || parts_changed;
        let farm = info.entry == SURVIVAL_FARM_PLOT_ENTRY && parts.is_none();
        let rebuild = old_display.is_none() || parts_changed || (!farm && display_changed);
        let mut fire_sound_error = None;
        if rebuild {
            if old_display.is_some() {
                self.remove(id);
            } else {
                self.farm_visuals.clear(id);
            }
            let mut node = Node3D::new_alloc();
            node.set_name(&format!("Mailbox_{id}"));
            let fire_sound = if info.entry == SURVIVAL_FIRE_ENTRY {
                match self.load_or_cache_fire_sound_stream() {
                    Ok(stream) => Some(attach_survival_fire_sound(
                        &mut node,
                        &stream,
                        self.fire_sound_gain.unwrap_or(0.0),
                    )),
                    Err(error) => {
                        fire_sound_error = Some(error);
                        None
                    }
                }
            } else {
                None
            };
            node.set_meta("game_object_server_id", &(id as i64).to_variant());
            node.set_meta("game_object_name", &info.name.to_variant());
            node.set_meta("game_object_entry", &(info.entry as i64).to_variant());
            node.set_meta(
                "game_object_display_id",
                &(info.display_id as i64).to_variant(),
            );
            parent.add_child(&node);
            self.objects.insert(
                id,
                ObjectNode {
                    display_id: info.display_id,
                    models: parts.map(<[_]>::to_vec),
                    entry: info.entry,
                    pickable: game_object_info_cursor(info).is_some(),
                    collision: false,
                    node,
                    animation: None,
                    pending_animation: None,
                    particles: None,
                    ribbons: None,
                    fire_sound,
                    farm: farm.then(FarmAppearance::default),
                },
            );
        }
        if farm {
            self.observe_farm_appearance(id, info, old_display);
        }
        if changed {
            self.request_visual(parent, id, info, parts)?;
        }
        let object = self.objects.get_mut(&id).expect("object node placed above");
        // A renamed object (a survival farm plot's stage) keeps its node.
        if !rebuild
            && object.node.get_meta("game_object_name").to::<GString>() != info.name.as_str()
        {
            object
                .node
                .set_meta("game_object_name", &info.name.to_variant());
        }
        let yaw = unit.get::<Rotation>().map_or(0.0, |rotation| rotation.y);
        let hull = info.entry == shared::protocol::SURVIVAL_BOAT_ENTRY;
        if hull {
            let pose = shared::transport_route::TransportPose {
                position: [position.x, -position.z, position.y],
                orientation: yaw - std::f32::consts::FRAC_PI_2,
            };
            let view = self
                .sailing
                .entry(id)
                .or_insert_with(|| crate::transport_motion::SailingView::new(pose));
            view.observe(pose);
            place_on_transport(&mut object.node, view.pose());
        } else {
            object
                .node
                .set_position(Vector3::new(position.x, position.y, position.z));
            object.node.set_rotation(Vector3::new(0.0, yaw, 0.0));
        }
        if let Some(fixture) = unit.get::<shared::protocol::SurvivalBoatFixture>() {
            self.fixtures.insert(id, *fixture);
        }
        if !farm {
            object.node.set_scale(Vector3::ONE * info.scale);
        }
        if changed
            && self.fire_sound_gain.is_some_and(|gain| gain > 0.0)
            && let Some(player) = object.fire_sound.as_mut()
        {
            player.play();
        }
        self.collision_epoch = self.collision_epoch.wrapping_add(1);
        if object.collision != collision.0 {
            object.collision = collision.0;
            self.colliding = self
                .colliding
                .checked_add_signed(if collision.0 { 1 } else { -1 })
                .expect("game object collision count underflow");
        }
        apply_object_collision(object, collision.0);
        object
            .node
            .set_meta("game_object_collision", &collision.0.to_variant());
        if let Some(animation) = unit.get::<GameObjectAnimation>() {
            object.node.set_meta(
                "game_object_animation",
                &(animation.animation_id as i64).to_variant(),
            );
            if !object.has_visual() {
                object.pending_animation = Some(*animation);
            } else {
                apply_object_animation(
                    object,
                    *animation,
                    &self.data_root,
                    &mut self.animation_fallbacks,
                )?;
            }
        } else if object.node.has_meta("game_object_animation") {
            object.node.remove_meta("game_object_animation");
            object.animation = None;
            object.pending_animation = None;
        }
        if let Some(state) = unit.get::<shared::components::TransportState>() {
            match self.transports.get_mut(&id) {
                Some(view) => view.observe(state)?,
                None => {
                    self.transports
                        .insert(id, crate::transport_motion::TransportView::new(state)?);
                }
            }
        }
        if let Some(error) = fire_sound_error {
            return Err(error);
        }
        Ok(())
    }
    fn observe_farm_appearance(&mut self, id: u64, info: &GameObjectInfo, previous: Option<u32>) {
        let scale_only = {
            let object = self.objects.get_mut(&id).expect("farm object exists");
            let farm = object.farm.as_mut().expect("farm appearance exists");
            let desired_changed = farm.scale != info.scale || previous != Some(info.display_id);
            farm.revealing_field |= previous == Some(0) && info.display_id != 0;
            farm.scale = info.scale;
            object.display_id = info.display_id;
            if previous != Some(info.display_id) {
                object.node.set_meta(
                    "game_object_display_id",
                    &(info.display_id as i64).to_variant(),
                );
            }
            desired_changed && farm.shown_display == Some(info.display_id)
        };
        if scale_only && let Some(model) = self.model_node(id) {
            self.farm_visuals.resize_model(id, model, info.scale);
        }
    }

    fn request_visual(
        &mut self,
        parent: &mut Gd<Node3D>,
        id: u64,
        info: &GameObjectInfo,
        parts: Option<&[GameObjectModelPart]>,
    ) -> Result<(), String> {
        self.waiting.retain(|request| request.object != id);
        if let Some(parts) = parts {
            let visual = self
                .load_model_parts(parts, true)
                .map_err(|error| format!("Game object entry {} models: {error}", info.entry))?;
            return self.attach_visual(parent, id, visual, None, None);
        }
        let already_shown = self.objects[&id]
            .farm
            .as_ref()
            .is_some_and(|farm| farm.shown_display == Some(info.display_id));
        if is_invisible_world_field_anchor(info) || already_shown {
            return Ok(());
        }
        self.load_display_visual(parent, id, info)
    }

    fn attach_farm_appearance(&mut self, id: u64, model: &mut Gd<Node3D>) -> Result<(), String> {
        if self.objects[&id].farm.is_none() {
            return Ok(());
        }
        let authored_birth = farm_visuals::play_authored_spawn(model)?;
        let previous = self.model_node(id);
        let object = self.objects.get_mut(&id).expect("farm object exists");
        let farm = object.farm.as_mut().expect("farm appearance exists");
        let is_crop = farm_visuals::is_crop(object.display_id);
        let was_visible = previous.is_some();
        if let Some(previous) = previous {
            self.farm_visuals.retire_model(id, previous);
        }
        let revealed_field = std::mem::take(&mut farm.revealing_field);
        if revealed_field {
            self.field_reveals.push(id);
        }
        if was_visible || is_crop || revealed_field {
            self.farm_visuals.reveal_model(
                id,
                model.clone(),
                farm.scale,
                is_crop && !authored_birth,
            );
        } else {
            model.set_scale(Vector3::ONE * farm.scale);
        }
        farm.shown_display = Some(object.display_id);
        Ok(())
    }

    pub(crate) fn queue_crop_ripening(&mut self, crop: u64) {
        self.ripening_cues.insert(crop);
    }

    pub(crate) fn advance_farm_visuals(
        &mut self,
        delta: f32,
        effects: &mut crate::spell_effects::SpellEffects,
    ) -> Result<(), String> {
        self.farm_visuals.advance(delta);
        let mut result = Ok(());
        self.ripening_cues.retain(|id| {
            let Some(object) = self.objects.get(id).filter(|object| object.has_visual()) else {
                return true;
            };
            match farm_visuals::play_ripening_dust(effects, &object.node) {
                Ok(played) => !played,
                Err(error) => {
                    result = Err(format!("Crop {id} ripening dust: {error}"));
                    false
                }
            }
        });
        result
    }

    pub(crate) fn take_field_reveals(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.field_reveals)
    }

    pub(crate) fn is_invisible_farm_anchor(&self, id: u64) -> bool {
        self.objects.get(&id).is_some_and(|object| {
            object.farm.is_some() && (object.display_id == 0 || !object.has_visual())
        })
    }

    fn place_particles(
        &mut self,
        parent: &mut Gd<Node3D>,
        model: &Gd<Node3D>,
        id: u64,
        source: Option<Rc<ModelParticles>>,
    ) -> Result<Option<PlacedParticles>, String> {
        let Some((pools, source)) = self.particles.as_mut().zip(source) else {
            return Ok(None);
        };
        pools.attach(parent);
        let (placed, errors) = pools.place(&source, model, id as u32);
        if errors.is_empty() {
            Ok(Some(placed))
        } else {
            Err(format!("Game object {id} particles: {}", errors.join("; ")))
        }
    }
    /// The model FileDataID of `info`'s display (GameObjectDisplayInfo, read once).
    fn display_fdid(&mut self, info: &GameObjectInfo) -> Result<u32, String> {
        self.display_model_fdid(info.display_id)
            .map_err(|error| format!("Game object entry {} has no {error}", info.entry))
    }

    /// The model FileDataID of GameObjectDisplayInfo `display_id` (read once).
    fn display_model_fdid(&mut self, display_id: u32) -> Result<u32, String> {
        let path = self.data_root.join("db2/active/GameObjectDisplayInfo.csv");
        let displays = self
            .displays
            .get_or_insert_with(|| {
                game_engine_core::csv_util::read_csv_text(&path)
                    .map_err(|e| format!("Read {}: {e}", path.display()))
                    .and_then(|text| parse_displays(&text))
            })
            .as_ref()
            .map_err(Clone::clone)?;
        displays
            .get(&display_id)
            .copied()
            .filter(|id| *id != 0)
            .ok_or_else(|| format!("GameObjectDisplayInfo {display_id} model FileDataID"))
    }

    /// A detached copy of display `display_id`'s model for a placement preview, built like
    /// a placed object's but without collision, pick area or emitters; `Ok(None)` while
    /// the model loads (requested here, attached by `attach_loaded_visuals`).
    pub(crate) fn preview_visual(&mut self, display_id: u32) -> Result<Option<Gd<Node3D>>, String> {
        let fdid = self.display_model_fdid(display_id)?;
        let cached = match self.models.get(&fdid) {
            Some(Ok(cached)) => Arc::clone(cached),
            Some(Err(error)) => return Err(format!("Preview model {fdid}: {error}")),
            None => {
                self.loader.request(fdid, Priority::Now);
                return Ok(None);
            }
        };
        let (model, _, _) = self.build_visual(fdid, &cached)?;
        if let Some(collision) = model.get_node_or_null("M2Collision") {
            collision.free();
        }
        Ok(Some(model))
    }

    /// Main thread: the model node of loaded model `fdid`, its emitters and ribbons.
    fn build_visual(&self, fdid: u32, cached: &Arc<CachedModel>) -> Result<ObjectVisual, String> {
        let texture_dir = model_texture_dir(&cached.path)?;
        let path = GString::from(cached.path.to_string_lossy().as_ref());
        let parsed = &cached.model;
        let (mut model, missing) = build_model(parsed, &path, &[0; 3], None)?;
        if !missing.is_empty() {
            model.free();
            return Err(format!("model {fdid} missing texture FDIDs: {missing:?}"));
        }
        if let Some(shape) =
            crate::terrain::doodad_collision::collision_shape(parsed.collision.as_ref())
        {
            crate::terrain::doodad_collision::attach_collision(&mut model, &shape);
        }
        model.set_name("GameObjectModel");
        model.set_meta("model_file_data_id", &(fdid as i64).to_variant());
        model.set_rotation(Vector3::new(0.0, MODEL_YAW, 0.0));
        bind_visual_light(&model, self.light.as_ref());
        let particles = ModelParticles::from_model(fdid, parsed, texture_dir.clone());
        let ribbons =
            (!parsed.ribbon_emitters.is_empty()).then(|| (Arc::clone(cached), texture_dir));
        Ok((model, particles, ribbons))
    }

    /// Put `visual` under object `id`'s node, with its pick area, emitters and ribbons, and
    /// apply the collision state and animation replicated before it loaded.
    fn attach_visual(
        &mut self,
        parent: &mut Gd<Node3D>,
        id: u64,
        mut visual: Gd<Node3D>,
        particle_model: Option<Rc<ModelParticles>>,
        ribbon_model: Option<(Arc<CachedModel>, PathBuf)>,
    ) -> Result<(), String> {
        let object = self.objects.get_mut(&id).expect("attached object exists");
        if object.pickable {
            let result = if object.entry == shared::protocol::SURVIVAL_BOAT_ENTRY {
                crate::targeting::attach_ship_pick(&visual, id)
            } else {
                crate::targeting::attach_pick_area(&visual, id)
            };
            if let Err(error) = result {
                visual.free();
                return Err(error);
            }
        }
        if let Err(error) = self.attach_farm_appearance(id, &mut visual) {
            visual.free();
            return Err(error);
        }
        self.objects
            .get_mut(&id)
            .expect("object exists")
            .node
            .add_child(&visual);
        if let Some(&faces) = self.kit_room_faces.get(&id) {
            crate::wmo::scene::bind_kit_room_ambient(&visual, faces);
        }
        let particles = self.place_particles(parent, &visual, id, particle_model)?;
        let ribbons = if let (Some(_), Some((model, texture_dir))) = (&self.particles, ribbon_model)
        {
            crate::ribbons::PlacedRibbons::place(&model.model, &visual, &texture_dir)
                .map_err(|error| format!("Game object {id} ribbon: {error}"))?
        } else {
            None
        };
        let object = self.objects.get_mut(&id).expect("attached object exists");
        object.particles = particles;
        object.ribbons = ribbons;
        let collision = object.collision;
        apply_object_collision(object, collision);
        if let Some(animation) = object.pending_animation.take() {
            apply_object_animation(
                object,
                animation,
                &self.data_root,
                &mut self.animation_fallbacks,
            )?;
        }
        Ok(())
    }

    /// Publish arrived textures and attach the visuals of waiting objects whose models are
    /// ready, within `VISUAL_BUDGET`. Returns one error per object that could not be shown.
    pub fn attach_loaded_visuals(&mut self, parent: &mut Gd<Node3D>) -> Vec<String> {
        self.arrived.extend(self.loader.poll());
        let deadline = Instant::now() + VISUAL_BUDGET;
        let mut errors = Vec::new();
        while Instant::now() < deadline {
            if let Some((fdid, loaded)) = self.arrived.pop_front() {
                self.publish_arrived(fdid, loaded);
                continue;
            }
            let Some(index) = self
                .waiting
                .iter()
                .position(|request| self.models.contains_key(&request.fdid))
            else {
                break;
            };
            let request = self.waiting.remove(index).expect("found above");
            if let Err(error) = self.attach_request(parent, request) {
                errors.push(error);
            }
        }
        errors
    }

    fn attach_request(
        &mut self,
        parent: &mut Gd<Node3D>,
        request: VisualRequest,
    ) -> Result<(), String> {
        let VisualRequest {
            object: id,
            fdid,
            doodad,
        } = request;
        let Some(object) = self.objects.get(&id) else {
            return Ok(());
        };
        let context = format!(
            "Game object {id} entry {} display {} model {fdid}",
            object.entry, object.display_id
        );
        let _span = crate::profile::span(|| format!("game_objects.attach {fdid}"));
        let cached = self.models[&fdid]
            .as_ref()
            .map_err(|error| format!("{context}: {error}"))?
            .clone();
        if let Some(doodad) = doodad {
            let mut hull = object.node.get_node_as::<Node3D>("GameObjectModel");
            return doodad
                .attach(&mut hull, &cached, self.light.as_ref())
                .map_err(|error| format!("{context} doodad {}: {error}", doodad.index()));
        }
        self.build_visual(fdid, &cached)
            .and_then(|(visual, particles, ribbons)| {
                self.attach_visual(parent, id, visual, particles, ribbons)
            })
            .map_err(|error| format!("{context}: {error}"))
    }

    /// One texture of an arrived model per call; the model is ready once all are published.
    fn publish_arrived(&mut self, fdid: u32, loaded: Result<LoadedVisual, String>) {
        let _span = crate::profile::span(|| format!("game_objects.upload {fdid}"));
        match loaded {
            Ok((cached, mut textures)) => {
                if let Some((address, image)) = textures.pop() {
                    match publish_decoded_texture(address, image) {
                        Ok(()) => self.arrived.push_front((fdid, Ok((cached, textures)))),
                        Err(error) => {
                            self.models.insert(fdid, Err(error));
                        }
                    }
                } else {
                    self.models.insert(fdid, Ok(cached));
                }
            }
            Err(error) => {
                self.models.insert(fdid, Err(error));
            }
        }
    }

    /// Objects placed whose visual has not attached yet.
    pub fn visuals_pending(&self) -> usize {
        self.waiting.len()
    }

    fn load_display_visual(
        &mut self,
        parent: &mut Gd<Node3D>,
        id: u64,
        info: &GameObjectInfo,
    ) -> Result<(), String> {
        let fdid = self.display_fdid(info)?;
        use crate::assets::model_kind::{ModelKind, resolve_model_kind};
        let kind = resolve_model_kind(
            &self.data_root,
            AssetProduct::Retail,
            fdid,
            &self.kind_resolver,
        )?;
        match kind {
            ModelKind::Wmo if info.go_type == transport_wmo::GAMEOBJECT_TYPE_MAP_OBJ_TRANSPORT => {
                // Riders stand on the transport's floor, so build it now.
                let (visual, doodads) = self.load_transport(info, fdid)?;
                self.attach_visual(parent, id, visual, None, None)?;
                for doodad in doodads {
                    self.queue_visual(VisualRequest {
                        object: id,
                        fdid: doodad.fdid,
                        doodad: Some(Box::new(doodad)),
                    });
                }
            }
            ModelKind::Wmo => {
                let visual =
                    transport_wmo::load_display_wmo(&self.data_root, fdid, self.light.as_ref())?;
                self.attach_visual(parent, id, visual, None, None)?;
            }
            ModelKind::M2 => self.queue_visual(VisualRequest {
                object: id,
                fdid,
                doodad: None,
            }),
        }
        Ok(())
    }

    fn queue_visual(&mut self, request: VisualRequest) {
        if !self.models.contains_key(&request.fdid) {
            self.loader.request(request.fdid, Priority::Now);
        }
        self.waiting.push_back(request);
    }

    /// The housing room-kit model parts of an object without a display: WMO roots drawn
    /// under one model node, their authored collision one body when `collision` asks.
    fn load_model_parts(
        &self,
        parts: &[GameObjectModelPart],
        collision: bool,
    ) -> Result<Gd<Node3D>, String> {
        let mut model = Node3D::new_alloc();
        model.set_name("GameObjectModel");
        let mut faces = Vec::new();
        let mut bounds: Option<Aabb> = None;
        for part in parts {
            let object =
                match transport_wmo::load_object_wmo(&self.data_root, *part, self.light.as_ref()) {
                    Ok(object) => object,
                    Err(error) => {
                        model.free();
                        return Err(error);
                    }
                };
            let mut node = object.node;
            model.add_child(&node);
            if part.drop_cm > 0 {
                // A wall's foundation copy reaches down to lower ground; it is neither
                // collision nor the object's bounds.
                node.set_position(Vector3::new(0.0, -f32::from(part.drop_cm) / 100.0, 0.0));
                continue;
            }
            faces.extend(object.faces);
            bounds = Some(bounds.map_or(object.bounds, |all| all.merge(object.bounds)));
        }
        let Some(bounds) = bounds else {
            model.free();
            return Err("no model parts".into());
        };
        if collision && !faces.is_empty() {
            crate::terrain::doodad_collision::attach_collision(
                &mut model,
                &transport_wmo::collision_shape(&faces),
            );
        }
        model.set_meta(M2_BOUNDS_META, &bounds.to_variant());
        model.set_meta(
            "model_file_data_id",
            &(parts[0].file_data_id as i64).to_variant(),
        );
        // WMO and M2 local axes match (ADT MODF and MDDF share `placement_rotation`).
        model.set_rotation(Vector3::new(0.0, MODEL_YAW, 0.0));
        Ok(model)
    }

    /// A placement preview of model parts, built like a placed object's without collision.
    pub(crate) fn preview_parts(
        &self,
        parts: &[GameObjectModelPart],
    ) -> Result<Gd<Node3D>, String> {
        self.load_model_parts(parts, false)
    }

    fn load_transport(
        &self,
        info: &GameObjectInfo,
        fdid: u32,
    ) -> Result<(Gd<Node3D>, Vec<transport_wmo::TransportDoodad>), String> {
        let survival = info.entry == shared::protocol::SURVIVAL_BOAT_ENTRY;
        let (mut model, doodads) =
            transport_wmo::load_transport_wmo(&self.data_root, fdid, self.light.as_ref(), survival)
                .map_err(|e| {
                    format!(
                        "Game object entry {} display {}: {e}",
                        info.entry, info.display_id
                    )
                })?;
        model.set_name("GameObjectModel");
        model.set_meta("model_file_data_id", &(fdid as i64).to_variant());
        // WMO and M2 local axes match (ADT MODF and MDDF share `placement_rotation`).
        model.set_rotation(Vector3::new(0.0, MODEL_YAW, 0.0));
        Ok((model, doodads))
    }
    /// Advance visible game-object emitters and defer their off-screen time.
    pub fn update_particles(&mut self, camera: Transform3D, frustum: &[HalfSpace], delta: f32) {
        let Some(pools) = &mut self.particles else {
            return;
        };
        let view = view_basis(camera);
        pools.begin_frame();
        for object in self.objects.values_mut() {
            if object.particles.is_none() && object.ribbons.is_none() {
                continue;
            }
            let model = object.node.get_node_as::<Node3D>("GameObjectModel");
            if let Some(ribbons) = &mut object.ribbons {
                let bounds = crate::world_models::mesh_bounds(&model);
                let v = |point: Vector3| glam::Vec3::new(point.x, point.y, point.z);
                let visible = object.node.is_visible_in_tree()
                    && crate::terrain::scenery::SceneryDistance::new(
                        v(bounds.position),
                        v(bounds.end()),
                        crate::terrain::objects::affine(model.get_global_transform()),
                    )
                    .box_in_frustum(frustum);
                if visible {
                    if let Err(error) = ribbons.update_world_and_draw(&model, delta, 1.0) {
                        godot_error!("Game object ribbon: {error}");
                    }
                } else {
                    ribbons.hide();
                }
            }
            let Some(placed) = &mut object.particles else {
                continue;
            };
            let bounds = mesh_bounds(&model);
            let to_glam = |v: Vector3| glam::Vec3::new(v.x, v.y, v.z);
            let visible = model.is_visible_in_tree()
                && SceneryDistance::new(
                    to_glam(bounds.position),
                    to_glam(bounds.end()),
                    crate::terrain::objects::affine(model.get_global_transform()),
                )
                .box_in_frustum(frustum);
            if visible {
                placed.update_and_draw(&model, delta, 1.0, &view, pools);
            } else {
                placed.defer(delta);
            }
            object.node.set_meta(
                "game_object_particle_emitters",
                &(placed.emitter_count() as i64).to_variant(),
            );
            object.node.set_meta(
                "game_object_particle_quads",
                &(placed.drawn() as i64).to_variant(),
            );
        }
        pools.end_frame();
    }
    pub fn particle_state(&self) -> Option<VarDictionary> {
        let pools = self.particles.as_ref()?;
        let mut state = VarDictionary::new();
        state.set("drawn", pools.drawn() as i64);
        state.set("pools", pools.pool_count() as i64);
        Some(state)
    }
    /// Models read the scene light (`TerrainLight::bind_scene`), so only its arrival or
    /// removal rebinds them.
    pub fn update_lighting(&mut self, light: Option<TerrainLight>) {
        if self.light.is_some() != light.is_some() {
            for object in self.objects.values() {
                bind_visual_light(&object.node, light.as_ref());
            }
        }
        if let Some((pools, light)) = self.particles.as_mut().zip(light.as_ref()) {
            pools.update_lighting(light);
        }
        self.light = light;
    }

    /// Whether any spawned object's authored collision answers the game-object layer.
    pub(crate) fn has_floor_collision(&self) -> bool {
        self.colliding > 0
    }

    /// Game-object floor rays for one pass of client-side ground queries, bounded by the
    /// game-object-layer bodies as the physics space holds them now.
    pub(crate) fn floor_rays(&mut self, space: Gd<PhysicsDirectSpaceState3D>) -> FloorRays {
        let bodies = self
            .objects
            .values()
            .filter(|object| object.collision)
            .filter_map(|object| {
                object
                    .node
                    .try_get_node_as::<StaticBody3D>("GameObjectModel/M2Collision")
            });
        FloorRays::new(space, bodies, &mut self.shape_bounds)
    }

    /// Changes whenever a colliding object's placement can have moved the floor it draws.
    pub(crate) fn collision_epoch(&self) -> u64 {
        self.collision_epoch
    }

    /// Whether a transport is present: its deck moves without a replicated placement
    /// change, so a floor sample under a foot cannot be reused while one exists.
    pub(crate) fn has_transport(&self) -> bool {
        !self.transports.is_empty() || !self.sailing.is_empty()
    }

    fn take_object(&mut self, id: u64) -> Option<ObjectNode> {
        self.transports.remove(&id);
        self.sailing.remove(&id);
        self.fixtures.remove(&id);
        self.waiting.retain(|request| request.object != id);
        self.field_reveals.retain(|&plot| plot != id);
        self.ripening_cues.remove(&id);
        let object = self.objects.remove(&id)?;
        if object.collision {
            self.colliding -= 1;
            self.collision_epoch = self.collision_epoch.wrapping_add(1);
        }
        Some(object)
    }

    pub fn remove(&mut self, id: u64) {
        self.farm_visuals.clear(id);
        if let Some(object) = self.take_object(id) {
            object.node.free();
        }
    }

    pub fn despawn(&mut self, id: u64) {
        let crop = self
            .objects
            .get(&id)
            .and_then(|object| object.farm.as_ref())
            .and_then(|farm| farm.shown_display)
            .is_some_and(farm_visuals::is_crop);
        if crop && let Some(model) = self.model_node(id) {
            let object = self.take_object(id).expect("shown farm crop");
            self.farm_visuals.fade_despawn(id, object.node, model);
        } else {
            self.remove(id);
        }
    }

    pub fn reset(&mut self) {
        self.farm_visuals.reset();
        self.field_reveals.clear();
        self.ripening_cues.clear();
        for (_, object) in self.objects.drain() {
            object.node.free();
        }
        self.colliding = 0;
        self.collision_epoch = self.collision_epoch.wrapping_add(1);
        self.transports.clear();
        self.sailing.clear();
        self.fixtures.clear();
        self.waiting.clear();
        self.arrived.clear();
        self.models.clear();
        if let Some(pools) = &mut self.particles {
            pools.reset();
        }
        self.light = None;
    }
}

fn place_on_transport(node: &mut Gd<Node3D>, pose: shared::transport_route::TransportPose) {
    let at = Vector3::new(pose.position[0], pose.position[2], -pose.position[1]);
    let rotation = Vector3::new(0.0, pose.orientation + std::f32::consts::FRAC_PI_2, 0.0);
    if node.get_position() == at && node.get_rotation().y == rotation.y {
        return;
    }
    node.set_position(at);
    node.set_rotation(rotation);
    if let Some(mut body) = node
        .get_node_or_null("GameObjectModel/M2Collision")
        .and_then(|body| body.try_cast::<StaticBody3D>().ok())
    {
        body.force_update_transform();
    }
}

/// Dedicated authored GO collision, using the same step/search/normal rules as M2 floors.
pub(crate) fn floor_hit(space: &Gd<PhysicsDirectSpaceState3D>, feet: glam::Vec3) -> Option<f32> {
    floor_hit_with_up_height(space, feet, shared::ground::FLOOR_SEARCH_UP_HEIGHT)
}

pub(crate) fn floor_hit_with_up_height(
    space: &Gd<PhysicsDirectSpaceState3D>,
    feet: glam::Vec3,
    up_height: f32,
) -> Option<f32> {
    Some(
        walkable_floor_hit(space, feet, up_height)?
            .get("position")?
            .to::<Vector3>()
            .y,
    )
}

pub(crate) fn floor_object_contact(
    space: &Gd<PhysicsDirectSpaceState3D>,
    feet: glam::Vec3,
) -> Option<(u64, f32)> {
    let hit = walkable_floor_hit(space, feet, shared::ground::FLOOR_SEARCH_UP_HEIGHT)?;
    let height = hit.get("position")?.to::<Vector3>().y;
    let mut node = hit
        .get("collider")?
        .try_to::<Gd<godot::classes::Node>>()
        .ok()?;
    loop {
        if node.has_meta("game_object_server_id") {
            let id = node.get_meta("game_object_server_id").to::<i64>() as u64;
            return Some((id, height));
        }
        node = node.get_parent()?;
    }
}

fn walkable_floor_hit(
    space: &Gd<PhysicsDirectSpaceState3D>,
    feet: glam::Vec3,
    up_height: f32,
) -> Option<VarDictionary> {
    let (from, to) = floor_ray(feet, up_height);
    let mut query = PhysicsRayQueryParameters3D::create(from, to)
        .expect("Godot could not allocate game-object floor ray parameters");
    query.set_collision_mask(GAME_OBJECT_LAYER);
    walkable(space.clone().intersect_ray(&query))
}

/// The floor ray's ends: from a step above `feet` down to the floor search depth.
fn floor_ray(feet: glam::Vec3, up_height: f32) -> (Vector3, Vector3) {
    (
        Vector3::from_array((feet + glam::Vec3::Y * up_height).to_array()),
        Vector3::from_array((feet - glam::Vec3::Y * shared::ground::FLOOR_SEARCH_DEPTH).to_array()),
    )
}

/// `hit` when it is a walkable floor.
fn walkable(hit: VarDictionary) -> Option<VarDictionary> {
    let normal = hit.get("normal")?.to::<Vector3>();
    if normal.y < shared::ground::min_walkable_normal_y() {
        return None;
    }
    Some(hit)
}

/// Bounds slack over the physics engine's own triangle tests.
const FLOOR_RAY_BOUNDS_SLACK: f32 = 0.01;

/// Game-object floor rays sharing one query object; a ray whose column no game-object-layer
/// body's bounds meet cannot hit and is not cast.
pub(crate) struct FloorRays {
    space: Gd<PhysicsDirectSpaceState3D>,
    query: Gd<PhysicsRayQueryParameters3D>,
    bounds: Vec<(glam::Vec3, glam::Vec3)>,
    /// Rays actually cast.
    casts: usize,
}

impl FloorRays {
    /// Rays over `space`, bounded by those of `bodies` on the game-object layer; `shapes`
    /// keeps each collision shape's model-space bounds across passes.
    pub(crate) fn new(
        space: Gd<PhysicsDirectSpaceState3D>,
        bodies: impl IntoIterator<Item = Gd<StaticBody3D>>,
        shapes: &mut HashMap<InstanceId, (glam::Vec3, glam::Vec3)>,
    ) -> Self {
        let physics = PhysicsServer3D::singleton();
        let mut bounds = Vec::new();
        for body in bodies {
            if body.get_collision_layer() & GAME_OBJECT_LAYER == 0 {
                continue;
            }
            let rid = body.get_rid();
            let placement = physics
                .body_get_state(rid, BodyState::TRANSFORM)
                .to::<Transform3D>();
            for (index, shape) in body
                .get_children()
                .iter_shared()
                .filter_map(|child| child.try_cast::<CollisionShape3D>().ok())
                .filter_map(|node| node.get_shape())
                .filter_map(|shape| shape.try_cast::<ConcavePolygonShape3D>().ok())
                .enumerate()
            {
                let local = *shapes
                    .entry(shape.instance_id())
                    .or_insert_with(|| faces_bounds(&shape.get_faces()));
                let transform = placement * physics.body_get_shape_transform(rid, index as i32);
                bounds.push(world_box(transform, local));
            }
        }
        let mut query = PhysicsRayQueryParameters3D::new_gd();
        query.set_collision_mask(GAME_OBJECT_LAYER);
        Self {
            space,
            query,
            bounds,
            casts: 0,
        }
    }

    /// Whether a floor ray at a column inside the XZ rectangle `[min, max]` can be cast:
    /// some body's bounds, with the ray slack, overlap it.
    pub(crate) fn can_cast_within(&self, min: glam::Vec2, max: glam::Vec2) -> bool {
        self.bounds.iter().any(|(low, high)| {
            low.x - FLOOR_RAY_BOUNDS_SLACK <= max.x
                && high.x + FLOOR_RAY_BOUNDS_SLACK >= min.x
                && low.z - FLOOR_RAY_BOUNDS_SLACK <= max.y
                && high.z + FLOOR_RAY_BOUNDS_SLACK >= min.y
        })
    }

    /// `floor_hit` for `feet`.
    pub(crate) fn floor(&mut self, feet: glam::Vec3) -> Option<f32> {
        self.floor_with_up_height(feet, shared::ground::FLOOR_SEARCH_UP_HEIGHT)
    }

    pub(crate) fn floor_with_up_height(&mut self, feet: glam::Vec3, up_height: f32) -> Option<f32> {
        let (from, to) = floor_ray(feet, up_height);
        let meets = |(min, max): &(glam::Vec3, glam::Vec3)| {
            feet.x >= min.x - FLOOR_RAY_BOUNDS_SLACK
                && feet.x <= max.x + FLOOR_RAY_BOUNDS_SLACK
                && feet.z >= min.z - FLOOR_RAY_BOUNDS_SLACK
                && feet.z <= max.z + FLOOR_RAY_BOUNDS_SLACK
                && to.y <= max.y + FLOOR_RAY_BOUNDS_SLACK
                && from.y >= min.y - FLOOR_RAY_BOUNDS_SLACK
        };
        if !self.bounds.iter().any(meets) {
            return None;
        }
        self.casts += 1;
        self.query.set_from(from);
        self.query.set_to(to);
        Some(
            walkable(self.space.intersect_ray(&self.query))?
                .get("position")?
                .to::<Vector3>()
                .y,
        )
    }
}

/// Bounds of a face list (corners in model space).
fn faces_bounds(faces: &PackedVector3Array) -> (glam::Vec3, glam::Vec3) {
    faces.as_slice().iter().fold(
        (
            glam::Vec3::splat(f32::INFINITY),
            glam::Vec3::splat(f32::NEG_INFINITY),
        ),
        |(min, max), corner| {
            let corner = glam::Vec3::new(corner.x, corner.y, corner.z);
            (min.min(corner), max.max(corner))
        },
    )
}

/// World bounds of a model-space box placed by `transform`.
fn world_box(
    transform: Transform3D,
    (min, max): (glam::Vec3, glam::Vec3),
) -> (glam::Vec3, glam::Vec3) {
    let mut low = glam::Vec3::splat(f32::INFINITY);
    let mut high = glam::Vec3::splat(f32::NEG_INFINITY);
    for corner in 0..8 {
        let local = Vector3::new(
            if corner & 1 == 0 { min.x } else { max.x },
            if corner & 2 == 0 { min.y } else { max.y },
            if corner & 4 == 0 { min.z } else { max.z },
        );
        let world = transform * local;
        let world = glam::Vec3::new(world.x, world.y, world.z);
        low = low.min(world);
        high = high.max(world);
    }
    (low, high)
}

fn apply_object_collision(object: &mut ObjectNode, enabled: bool) {
    if let Some(mut collision) = object
        .node
        .get_node_or_null("GameObjectModel/M2Collision")
        .and_then(|node| node.try_cast::<godot::classes::StaticBody3D>().ok())
    {
        let layer = if enabled {
            crate::terrain::doodad_collision::DOODAD_LAYER | GAME_OBJECT_LAYER
        } else {
            0
        };
        collision.set_collision_layer(layer);
    }
}

fn apply_replicated_animation(
    previous: &mut Option<GameObjectAnimation>,
    animation: GameObjectAnimation,
    apply: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if *previous == Some(animation) {
        return Ok(());
    }
    *previous = Some(animation);
    apply()
}

fn apply_object_animation(
    object: &mut ObjectNode,
    animation: GameObjectAnimation,
    data_root: &std::path::Path,
    cached_fallbacks: &mut Option<Result<HashMap<u16, u16>, String>>,
) -> Result<(), String> {
    apply_replicated_animation(&mut object.animation, animation, || {
        let fallbacks = cached_fallbacks
            .get_or_insert_with(|| {
                game_engine_core::spell_visual::read_animation_fallbacks(
                    &data_root.join("db2/active"),
                )
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let mut player = object
            .node
            .get_node_or_null("GameObjectModel/M2Animation")
            .and_then(|node| node.try_cast::<crate::animation::WowAnimationPlayer>().ok())
            .ok_or_else(|| {
                format!(
                    "Gameobject display {} has no M2 animation player",
                    object.display_id
                )
            })?;

        player
            .bind_mut()
            .play_game_object_clip(animation.animation_id, animation.looping, fallbacks)
            .map_err(|error| format!("Gameobject display {}: {error}", object.display_id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use godot::builtin::EulerOrder;
    use sha2::Digest;

    #[test]
    fn survival_fire_sound_gain_uses_effect_and_master_volume_and_respects_mute() {
        let mut settings = SoundOptionsFile {
            master_volume: 0.5,
            effects_volume: 0.25,
            ..Default::default()
        };
        assert!((calculate_survival_fire_sound_gain(&settings) - 0.05).abs() < 1e-6);
        settings.muted = true;
        assert_eq!(calculate_survival_fire_sound_gain(&settings), 0.0);
    }

    /// The model node's global transform as `upsert` places it: the object node at the
    /// replicated position, yaw (orientation + pi/2, game-server `game_object_bundle`) and
    /// scale, and the model rotated by -pi/2 inside it.
    fn placed_model(position: Vector3, orientation: f32, scale: f32) -> Transform3D {
        let yaw = orientation + std::f32::consts::FRAC_PI_2;
        let node = Transform3D::new(
            Basis::from_euler(EulerOrder::YXZ, Vector3::new(0.0, yaw, 0.0))
                .scaled(Vector3::ONE * scale),
            position,
        );
        node * Transform3D::new(
            Basis::from_euler(EulerOrder::YXZ, Vector3::new(0.0, MODEL_YAW, 0.0)),
            Vector3::ZERO,
        )
    }

    /// An M2 header bounding box (WoW model space, Z up) as `m2_bounds` stores it.
    fn m2_box(min: [f32; 3], max: [f32; 3]) -> Aabb {
        let low = Vector3::new(min[0], min[2], -max[1]);
        let high = Vector3::new(max[0], max[2], -min[1]);
        Aabb::new(low, high - low)
    }

    /// WoW `(x, y, z)` in engine coordinates (game-server `wow_to_bevy`).
    fn engine(x: f32, y: f32, z: f32) -> Vector3 {
        Vector3::new(x, z, -y)
    }

    /// Height where a vertical line meets one authored triangle in native M2 axes.
    fn triangle_roof_height(points: [[f32; 3]; 3], at: [f32; 2]) -> Option<f32> {
        let [a, b, c] = points.map(glam::Vec3::from_array);
        let (edge_b, edge_c) = ((b - a).truncate(), (c - a).truncate());
        let delta = glam::Vec2::from_array(at) - a.truncate();
        let determinant = edge_b.perp_dot(edge_c);
        if determinant.abs() < 1e-6 {
            return None;
        }
        let u = delta.perp_dot(edge_c) / determinant;
        let v = edge_b.perp_dot(delta) / determinant;
        (u >= -1e-5 && v >= -1e-5 && u + v <= 1.0 + 1e-5)
            .then_some(a.z + u * (b.z - a.z) + v * (c.z - a.z))
    }

    #[test]
    fn wooden_awning_canopy_stays_horizontal_over_the_sheltered_survivor() {
        use shared::protocol::{
            SurvivalCoverBox, SurvivalPose, SurvivalRoofSnap, SurvivalStructureKind,
            SurvivalStructureShape, SurvivalWallTop,
        };
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/models");
        let model = std::fs::read(data.join("5169960.m2")).unwrap();
        let skin = std::fs::read(data.join("5344885.skin")).unwrap();
        let model = game_engine_core::m2::parse_model(&model, &skin).unwrap();
        // Display 90529: submesh 6 is the canopy; the rear timber beam is in submesh 0.
        let canopy = &model.submeshes[6];
        let first = canopy.triangle_start as usize;
        let triangles: Vec<[[f32; 3]; 3]> = model.indices
            [first..first + usize::from(canopy.triangle_count)]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|indices| {
                std::array::from_fn(|i| model.vertices[usize::from(indices[i])].position)
            })
            .collect();
        let beam = [-0.3263, -0.2774, 4.0670];
        assert!(
            model.vertices.iter().any(|vertex| {
                (glam::Vec3::from_array(vertex.position) - glam::Vec3::from_array(beam)).length()
                    < 0.001
            }),
            "the support point is an actual M2 vertex"
        );
        let roof = SurvivalStructureShape {
            kind: SurvivalStructureKind::FlatRoof,
            scale: 0.8,
            min: [-0.4431, -2.9772, -0.2526],
            max: [3.4996, 2.4748, 4.5934],
            snap: Some(SurvivalRoofSnap::Out(beam.map(|value| value * 0.8))),
            covers: vec![SurvivalCoverBox {
                min: [0.24, -2.48],
                max: [3.04, 1.92],
                height: 2.96,
            }],
            deck: None,
            ladder: None,
        };
        for facing in [0.0, std::f32::consts::FRAC_PI_2] {
            let wall = SurvivalWallTop {
                object: 7,
                pose: SurvivalPose {
                    x: 100.0,
                    y: 200.0,
                    z: 50.0,
                    facing,
                },
                top: 52.4859,
                centre: [-0.08175, 0.0005],
                half_length: 2.7236,
            };
            let pose = roof.on_wall(&wall, 1.0).unwrap();
            let placed = placed_model(engine(pose.x, pose.y, pose.z), pose.facing, roof.scale);
            let contact = placed * crate::assets::wow_vec3(beam);
            assert!(
                (contact.y - wall.top).abs() < 0.001,
                "beam, not post feet, touches wall"
            );
            let cover = roof.covers_at(pose).next().unwrap();
            // Stay just inside the cover edges: a round trip through world f32 axes
            // may put an exact boundary coordinate a few micrometers outside.
            for x in [0.31, 1.6, 3.79] {
                for y in [-3.09, 0.0, 2.39] {
                    let height = triangles
                        .iter()
                        .filter_map(|points| triangle_roof_height(*points, [x, y]))
                        .min_by(f32::total_cmp)
                        .expect("canopy triangle above each cover sample");
                    let rendered = placed * crate::assets::wow_vec3([x, y, height]);
                    let (wx, wy) = pose.to_world([x * roof.scale, y * roof.scale]);
                    assert!((rendered.x - wx).abs() < 0.001 && (rendered.z + wy).abs() < 0.001);
                    assert!(
                        (2.1..3.3).contains(&(rendered.y - wall.pose.z)),
                        "roof above human head"
                    );
                    assert!(
                        cover.shelters([wx, wy, wall.pose.z], 10.0),
                        "sample ({x}, {y}) at facing {facing}"
                    );
                    assert!(
                        rendered.y >= cover.underside(),
                        "shelter height never exceeds visible roof"
                    );
                }
            }
            let horizontal_area: f32 = triangles
                .iter()
                .map(|points| {
                    let [a, b, c] = points.map(|point| placed * crate::assets::wow_vec3(point));
                    let cross = (b - a).cross(c - a);
                    if cross.length() > 0.6 && cross.normalized().y.abs() > 0.9 {
                        cross.length() * 0.5
                    } else {
                        0.0
                    }
                })
                .sum();
            assert!(
                horizontal_area > 10.0,
                "a horizontal canopy, not a vertical slab"
            );
        }
    }

    /// FDID 1686555 has a product receipt but no flat model file, matching the world-object boundary.
    #[test]
    fn game_object_model_resolver_uses_published_receipt_for_fdid_1686555() {
        const FDID: u32 = 1_686_555;
        const BUILD_KEY: &str = "bc493ecb2898766c0f8947a99b4b3d65";
        let data_root = std::env::temp_dir().join(format!(
            "game-object-model-receipt-{}-{FDID}",
            std::process::id()
        ));
        std::fs::create_dir(&data_root).unwrap();
        let payload = b"MD20 receipt-boundary fixture";
        let product_path = format!("products/wow/{BUILD_KEY}/models/{FDID}.m2");
        let product_file = data_root.join(&product_path);
        std::fs::create_dir_all(data_root.join("cache")).unwrap();
        std::fs::create_dir_all(product_file.parent().unwrap()).unwrap();
        std::fs::write(&product_file, payload).unwrap();
        let receipt = serde_json::json!({
            "product": "wow",
            "build_key": BUILD_KEY,
            "build": "12.1.5.70783",
            "fdid": FDID,
            "kind": "m2",
            "path": product_path,
            "bytes": payload.len(),
            "sha256": format!("{:x}", sha2::Sha256::digest(payload)),
            "content_key": format!("{:x}", md5::Md5::digest(payload)),
        });
        std::fs::write(
            data_root.join("cache/model-asset-index.json"),
            serde_json::json!({"version": 1, "assets": [receipt]}).to_string(),
        )
        .unwrap();

        let flat_path = data_root.join(format!("models/{FDID}.m2"));
        assert!(!flat_path.exists());
        let resolver = load_game_object_model_resolver(&data_root, FDID).unwrap();
        let resolved = resolver.ensure_cached_checked(FDID, &flat_path).unwrap();

        assert_eq!(resolved, product_file);
        assert_eq!(std::fs::read(&resolved).unwrap(), payload);
        assert!(!flat_path.exists());
        std::fs::remove_dir_all(data_root).unwrap();
    }

    #[test]
    fn unresolved_replicated_animation_is_reported_once_per_change() {
        let mut previous = None;
        let mut attempts = 0;
        let open = GameObjectAnimation {
            animation_id: 148,
            looping: false,
        };
        let error = apply_replicated_animation(&mut previous, open, || {
            attempts += 1;
            Err("animation fallback cycle".to_owned())
        });
        assert_eq!(error.unwrap_err(), "animation fallback cycle");
        assert!(
            apply_replicated_animation(&mut previous, open, || {
                attempts += 1;
                Ok(())
            })
            .is_ok()
        );
        assert_eq!(attempts, 1);
        let close = GameObjectAnimation {
            animation_id: 146,
            looping: false,
        };
        assert!(
            apply_replicated_animation(&mut previous, close, || {
                attempts += 1;
                Ok(())
            })
            .is_ok()
        );
        assert_eq!(attempts, 2);
    }

    #[test]
    fn isle_bombs_offer_normal_disarm_requests_but_arena_traps_do_not() {
        for (entry, name) in [(195235, "Seaforium Bomb"), (195331, "Huge Seaforium Bomb")] {
            let bomb = GameObjectInfo {
                entry,
                go_type: 6,
                display_id: 9061,
                name: name.into(),
                scale: 1.0,
            };
            assert_eq!(
                game_object_use_request(77, &bomb),
                Some(shared::protocol::UseGameObject { object: 77 }),
                "normal source bomb interaction must reach the disarm request"
            );
            assert_eq!(
                game_object_info_cursor(&bomb),
                Some(ActiveWowCursor::Interact)
            );
        }
        let shadow_sight = GameObjectInfo {
            entry: 184663,
            go_type: 6,
            display_id: 5932,
            name: "Shadow Sight".into(),
            scale: 1.0,
        };
        assert!(game_object_use_request(77, &shadow_sight).is_none());
        assert!(game_object_info_cursor(&shadow_sight).is_none());
    }

    #[test]
    #[ignore = "writes the local asset-closure contract; run with --ignored on the native host"]
    fn export_asset_closure_contract() -> Result<(), Box<dyn std::error::Error>> {
        use game_engine_core::spell_visual::VOICE_COLUMNS;
        use sha2::{Digest, Sha256};

        let sources = [
            (
                "godot/core/src/spell_visual_voice.rs",
                include_bytes!("../../core/src/spell_visual_voice.rs").as_slice(),
            ),
            (
                "godot/rust/src/game_objects.rs",
                include_bytes!("game_objects.rs").as_slice(),
            ),
            (
                "godot/rust/src/game_objects/transport_wmo.rs",
                include_bytes!("game_objects/transport_wmo.rs").as_slice(),
            ),
            // The workspace patches the protocol crate to this sibling checkout.
            (
                "../shared-protocol/src/protocol/interaction_messages.rs",
                include_bytes!("../../../../shared-protocol/src/protocol/interaction_messages.rs")
                    .as_slice(),
            ),
            (
                "godot/Cargo.toml",
                include_bytes!("../../Cargo.toml").as_slice(),
            ),
        ];
        let source_sha256: BTreeMap<_, _> = sources
            .into_iter()
            .map(|(path, bytes)| (path, format!("{:x}", Sha256::digest(bytes))))
            .collect();
        let renderable_game_object_types: Vec<u8> = (u8::MIN..=u8::MAX)
            .filter(|&kind| game_object_is_renderable(kind))
            .collect();
        let contract = serde_json::json!({
            "source_sha256": source_sha256,
            "voice_columns": VOICE_COLUMNS,
            "renderable_game_object_types": renderable_game_object_types,
        });
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let output = target.join("asset-closure-contract.json");
        std::fs::create_dir_all(target)?;
        std::fs::write(&output, serde_json::to_vec_pretty(&contract)?)
            .map_err(|error| format!("write {}: {error}", output.display()))?;
        Ok(())
    }

    #[test]
    fn arena_doors_and_shadow_sight_render_without_manual_use_cursor() {
        for kind in [0, 6, shared::protocol::GAMEOBJECT_TYPE_TRAPDOOR] {
            assert!(game_object_is_renderable(kind));
            assert!(game_object_cursor(kind).is_none());
        }
    }

    #[test]
    fn world_use_targets_the_objects_that_advertise_use() {
        use shared::protocol::{SURVIVAL_STRUCTURE_ENTRY, SURVIVAL_WORKBENCH_ENTRY};
        for (entry, go_type, display_id, name, cursor) in [
            (
                SURVIVAL_WORKBENCH_ENTRY,
                GAMEOBJECT_TYPE_SPELL_FOCUS,
                15597,
                "Workbench",
                ActiveWowCursor::Interact,
            ),
            (
                SURVIVAL_STRUCTURE_ENTRY,
                GAMEOBJECT_TYPE_GOOBER,
                0, // Survival door is drawn from replicated WMO parts.
                "Door",
                ActiveWowCursor::Interact,
            ),
            (
                2843,
                GAMEOBJECT_TYPE_CHEST,
                259,
                "Battered Chest",
                ActiveWowCursor::Interact,
            ),
            (
                142075,
                GAMEOBJECT_TYPE_MAILBOX,
                1907,
                "Mailbox",
                ActiveWowCursor::Mail,
            ),
        ] {
            let info = GameObjectInfo {
                entry,
                go_type,
                display_id,
                name: name.into(),
                scale: 1.0,
            };
            assert_eq!(game_object_info_cursor(&info), Some(cursor), "{name}");
            assert_eq!(
                game_object_use_request(77, &info),
                Some(UseGameObject { object: 77 }),
                "{name}"
            );
        }
    }

    #[test]
    fn battleground_flags_render_and_offer_object_use() {
        let flag = shared::protocol::GAMEOBJECT_TYPE_BATTLEGROUND_FLAG;
        assert!(game_object_is_renderable(flag));
        assert_eq!(game_object_cursor(flag), Some(ActiveWowCursor::Interact));
    }

    #[test]
    fn alterac_source_buttons_and_neutral_goober_render_and_offer_object_use() {
        for (entry, kind, display, name) in [
            (178946, 1, 5652, "Horde Banner"),
            (180418, 10, 6211, "Snowfall Banner"),
        ] {
            let banner = GameObjectInfo {
                entry,
                go_type: kind,
                display_id: display,
                name: name.into(),
                scale: 1.0,
            };
            assert!(banner.is_usable());
            assert!(game_object_is_renderable(kind));
            assert_eq!(game_object_cursor(kind), Some(ActiveWowCursor::Interact));
        }
    }

    #[test]
    fn deephaul_dropped_crystal_renders_and_offers_object_use() {
        let dropped = shared::protocol::GAMEOBJECT_TYPE_BATTLEGROUND_FLAG_DROP;
        assert!(game_object_is_renderable(dropped));
        assert_eq!(game_object_cursor(dropped), Some(ActiveWowCursor::Interact));
    }

    #[test]
    fn kotmogu_orbs_render_and_offer_object_use() {
        let orb = shared::protocol::GAMEOBJECT_TYPE_FLAGSTAND;
        assert!(game_object_is_renderable(orb));
        assert_eq!(game_object_cursor(orb), Some(ActiveWowCursor::Interact));
    }

    #[test]
    fn node_battleground_capture_points_render_and_offer_object_use() {
        let point = shared::protocol::GAMEOBJECT_TYPE_CAPTURE_POINT;
        assert!(game_object_is_renderable(point));
        assert_eq!(game_object_cursor(point), Some(ActiveWowCursor::Interact));
    }

    #[test]
    fn mailbox_and_chair_cursors() {
        assert_eq!(
            game_object_cursor(GAMEOBJECT_TYPE_MAILBOX),
            Some(ActiveWowCursor::Mail)
        );
        assert_eq!(
            game_object_cursor(GAMEOBJECT_TYPE_CHAIR),
            Some(ActiveWowCursor::Interact)
        );
        assert_eq!(
            game_object_cursor(GAMEOBJECT_TYPE_GUILD_BANK),
            Some(ActiveWowCursor::Interact)
        );
        // GAMEOBJECT_TYPE_GENERIC decoration is not shown as usable.
        assert_eq!(game_object_cursor(5), None);
    }

    #[test]
    fn mythic_font_renders_and_has_interaction_cursor() {
        assert_eq!(game_object_cursor(49), Some(ActiveWowCursor::Interact));
        assert!(game_object_is_renderable(49));
    }

    #[test]
    fn toyfx4_decorations_render_without_becoming_interactive() {
        // Authentic effect50 Stormwind banner45011 / entry194274 / display10483.
        assert!(game_object_is_renderable(GAMEOBJECT_TYPE_GENERIC));
        assert_eq!(game_object_cursor(GAMEOBJECT_TYPE_GENERIC), None);
        // Fishing Chair33223 and MOLL-E40768 retain their existing interaction.
        assert!(game_object_is_renderable(GAMEOBJECT_TYPE_CHAIR));
        assert!(game_object_is_renderable(GAMEOBJECT_TYPE_MAILBOX));
    }

    #[test]
    fn quest_objects_show_interact_cursor_and_render_without_changing_decoration_cursor() {
        // Retail Netherwing Egg (chest) and Nerub'ar Egg Sac (goober).
        for kind in [3, 10] {
            assert_eq!(game_object_cursor(kind), Some(ActiveWowCursor::Interact));
            assert!(game_object_is_renderable(kind));
        }
        let decoration = GameObjectInfo {
            entry: 194274,
            go_type: GAMEOBJECT_TYPE_GENERIC,
            display_id: 10483,
            name: "Stormwind banner".into(),
            scale: 1.0,
        };
        assert_eq!(game_object_cursor(decoration.go_type), None);
    }

    #[test]
    fn toyfx18_spellcaster_objects_render_and_send_use() {
        // Foam Sword Rack 194342/display8614: TC GameObject::Use casts its spell on the user.
        let rack = GameObjectInfo {
            entry: 194342,
            go_type: 22,
            display_id: 8614,
            name: "Foam Sword Rack".into(),
            scale: 1.0,
        };
        assert!(game_object_is_renderable(rack.go_type));
        assert_eq!(
            game_object_cursor(rack.go_type),
            Some(ActiveWowCursor::Interact)
        );
        let request = game_object_use_request(7, &rack);
        assert_eq!(request.map(|use_object| use_object.object), Some(7));
    }

    #[test]
    fn meetingstones_stone_and_portal_have_interaction_cursor() {
        for kind in [
            shared::protocol::GAMEOBJECT_TYPE_MEETINGSTONE,
            shared::protocol::GAMEOBJECT_TYPE_RITUAL,
        ] {
            assert_eq!(game_object_cursor(kind), Some(ActiveWowCursor::Interact));
        }
    }

    #[test]
    fn icon_anchor_is_the_top_of_the_model_box() {
        // Goldshire Mailbox (gameobject guid 26784, display 1907, model 199999.m2 box
        // -0.516,-0.702,-0.005 .. 0.517,0.721,3.080).
        let (x, y, z, o) = (-9455.99, 45.8229, 56.4395, 1.40499_f32);
        let top = bounds_top(
            placed_model(engine(x, y, z), o, 1.0),
            m2_box([-0.516, -0.702, -0.005], [0.517, 0.721, 3.080]),
        );
        // Box centre (0.0005, 0.0095) turned by the orientation.
        let (cx, cy) = (
            0.0005 * o.cos() - 0.0095 * o.sin(),
            0.0005 * o.sin() + 0.0095 * o.cos(),
        );
        let expected = engine(x + cx, y + cy, z + 3.080);
        assert!(top.distance_to(expected) < 0.001, "{top:?} vs {expected:?}");

        // Goldshire Wooden Chair (guid 26246, orientation 3.77864, display 39, model
        // 198115.m2 box -0.999,-0.553,-0.007 .. 0.179,0.553,1.328): the box centre sits
        // 0.41 yd behind the origin along the chair's facing.
        let (x, y, z, o) = (-9458.4, 16.0574, 56.9748, 3.77864_f32);
        let top = bounds_top(
            placed_model(engine(x, y, z), o, 1.0),
            m2_box([-0.999, -0.553, -0.007], [0.179, 0.553, 1.328]),
        );
        let back = -0.41;
        let expected = engine(x + back * o.cos(), y + back * o.sin(), z + 1.328);
        assert!(top.distance_to(expected) < 0.001, "{top:?} vs {expected:?}");
    }
    #[test]
    fn native_mailbox_display_metadata_uses_file_data_id_not_entry_or_display_id() {
        let rows =
            parse_displays("FileDataID,ID,GeoBox_0\n198004,1727,-0.8\n199999,1907,-0.5\n").unwrap();
        assert_eq!(rows.get(&1727), Some(&198004));
        assert_eq!(rows.get(&1907), Some(&199999));
        assert_eq!(rows.get(&140907), None);
        assert!(parse_displays("ID,Model\n1727,198004\n").is_err());
        assert!(parse_displays("ID,FileDataID\n1727,bad\n").is_err());
    }
}
