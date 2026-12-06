mod account;
mod animation;
#[path = "rendering/character/appearance_options.rs"]
pub mod appearance_options;
mod area_trigger_visuals;
pub use game_engine_core::{customization_data, outfit_data};
mod achievements;
mod adventure_guide;
mod asset_startup;
mod assets;
mod auction;
mod auras;
mod auto_attack;
mod background_load;
mod bag_cursor;
mod bag_destroy;
mod bags;
mod bank;
mod battleground;
mod calendar;
mod camera;
mod challenge;
mod char_create;
mod character_frame;
mod character_select;
mod character_select_startup;
mod chat;
mod combat_text;
mod combat_visuals;
mod damage_meter;
mod death_flow;
mod debug_character;
mod display_options;
mod drape_batch;
mod drape_worker;
mod encounter;
mod entrance_bar;
#[path = "game/equipment/equipment_appearance_data.rs"]
pub mod equipment_appearance_data;
mod eula;
#[path = "game/faction_reaction.rs"]
mod faction_reaction;
mod flight_map;
mod follower_dungeons;
mod foot_ik;
mod frame_error;
mod friends_frame;
mod game_menu;
mod game_modes;
mod game_objects;
mod gameplay;
mod ground;
mod guild_charters;
mod guild_ranks;
mod guild_tabards;
mod healer_ground_ring;
mod housing;
mod housing_decor;
mod housing_editor;
mod housing_mouse;
mod housing_placed_list;
mod housing_preview;
mod housing_storage;
mod housing_storage_menu;
mod hud_edit;
mod input;
mod input_keys;
mod ipc;
mod js_automation;
mod launcher;
mod lighting;
mod line_of_sight;
mod loading;
mod loading_artwork;
mod logout;
mod loot;
mod m2_debug;
mod mail;
mod meeting_stones;
mod merchant;
mod merchant_window;
mod minimap;
mod mirror_timers;
mod mount_journal;
mod mount_journal_snapshot;
mod movement_trace;
mod mythic_mentor;
mod nameplate_auras;
mod nameplate_cast_bar;
mod nameplate_casts;
mod nameplates;
#[path = "game/creatures/npc_gear_data.rs"]
pub mod npc_gear_data;
mod objective_tracker;
mod particle_composite;
mod particle_debug;
mod particle_models;
mod particles;
mod party_frames;
mod pet_bar;
mod pet_journal;
mod pet_stable;
mod player_spells;
mod power_throttling;
mod preview_world;
#[path = "process_memory_status.rs"]
mod process_memory_status;
mod professions;
mod profile;
mod quests;
mod raid_info;
mod raid_targets;
mod rainfire;
mod rebuild_guard;
mod recipe_alert;
mod render_surface;
mod replicated;
mod reputation_status_bar;
mod ribbons;
#[cfg(test)]
#[path = "../../core/tests/support/routed_db2_fixture.rs"]
mod routed_db2_fixture;
mod scene;
mod scene_export;
mod selection_debug;
mod shader_warmup;
mod sky_model;
mod skybox_debug;
mod slow_pipeline;
mod soft_interact;
mod sound;
mod sound_client;
mod sound_footsteps;
mod sound_ui_kits;
mod spell_assets;
#[cfg(debug_assertions)]
mod spell_census_fixture;
mod spell_effects;
mod spell_sounds;
mod spells;
mod startup;
mod survival_bases;
mod survival_environment;
mod survival_fishing;
mod survival_furniture;
mod survival_health_hud;
mod survival_hud;
mod survival_npcs;
mod survival_roofs;
mod survival_story;
mod survival_wood;
mod survival_world_fields;
mod survival_zone_text;
mod swim;
mod talking_head;
mod targeting;
mod terrain;
mod thread_clock;
mod tooltip_sources;
mod tooltip_units;
mod tooltips;
mod toybox;
mod toybox_snapshot;
mod trade;
mod trading_post;
mod trainer;
mod trainer_preview;
mod transmog;
mod transport_gameplay;
mod transport_motion;
mod ui;
mod ui_layout;
mod ui_scale;
mod unit_menu;
mod unit_pick;
mod unit_portraits;
mod user_data;
mod vignettes;
mod vigor;
mod waypoint_path;
mod wild_pet_battle;
mod window_stack;
mod wmo;
mod world;
mod world_map;
mod world_models;
mod xp_bar;

use std::{collections::HashMap, path::PathBuf, time::Instant};

use account::{Account, AccountEvent};
use frame_error::FrameError;
use game_engine_core::client_options_data::{ClientOptionsFile, load_options_file_with_legacy};
use game_engine_core::input_bindings_data::InputAction;
use game_engine_network::replica::{Replica, ReplicationBatch, Schema, UnitChange};
use game_engine_session::SessionScreen;
use game_engine_ui_model::{
    RosterMode,
    char_create_component::{CREATE_NAME_INPUT, CharCreateAction, CharCreateMode},
    char_select_component::{
        CampsiteEntry, CampsitePreview, CampsiteState, CharSelectAction, DELETE_CONFIRM_INPUT,
        DeleteCharacterTarget, DeleteConfirmation, step_selection,
    },
    char_select_state_for_mode,
};
use godot::classes::{Engine as GodotEngine, INode3D, Node3D, ProjectSettings, Time};
use godot::prelude::*;

/// `DrawBatchProj` grows the model region's box by two yards on the vertical axis.
const PROJECTED_BLOB_RISE: f32 = 2.0;

/// `ShadowAddCallback`'s ramp, as a 64x8 white texture whose alpha follows the 64-texel axis.
fn projected_blob_texture() -> Result<Gd<godot::classes::ImageTexture>, String> {
    const WIDTH: u32 = 64;
    const HEIGHT: u32 = 8;
    let mut pixels = vec![0u8; (WIDTH * HEIGHT * 4) as usize];
    for x in 0..WIDTH {
        let t = x as f32 / (WIDTH - 1) as f32 * 12.0;
        let alpha = if t < 2.0 {
            t * 0.5
        } else if t < 10.0 {
            1.0
        } else {
            ((12.0 - t) * 0.5).max(0.0)
        };
        let alpha = (alpha * 255.0) as u8;
        for y in 0..HEIGHT {
            let index = ((y * WIDTH + x) * 4) as usize;
            pixels[index] = 255;
            pixels[index + 1] = 255;
            pixels[index + 2] = 255;
            pixels[index + 3] = alpha;
        }
    }
    crate::assets::material::texture_from_rgba(&pixels, WIDTH, HEIGHT)
}

/// Observe projection removal; despawn has no surviving replica snapshot.
fn log_replication_removal(server_id: u64, snapshot: Option<game_engine_network::replica::Unit>) {
    godot_print!(
        "REPLICATION_REMOVAL server_id={} reason={} snapshot_present={} model_display={:?} npc_present={:?} player_present={:?} observed_process_frame={} observed_ticks_usec={}",
        server_id,
        if snapshot.is_some() {
            "nonunit"
        } else {
            "despawned"
        },
        snapshot.is_some(),
        snapshot.and_then(|unit| unit
            .get::<shared::components::ModelDisplay>()
            .map(|model| model.display_id)),
        snapshot.map(|unit| unit.has::<shared::components::Npc>()),
        snapshot.map(|unit| unit.has::<shared::components::Player>()),
        GodotEngine::singleton().get_process_frames(),
        Time::singleton().get_ticks_usec(),
    );
}

struct GameEngineExtension;

/// Main-thread time per frame for in-world ADT object loading.
const WORLD_OBJECT_BUDGET: std::time::Duration = std::time::Duration::from_millis(8);
/// Threads draping spell ground batches; a kit's batches drape in parallel.
const DRAPE_WORKERS: usize = 2;

// SAFETY: Godot owns extension initialization and all exposed objects use gdext's bindings.
#[gdextension]
unsafe impl ExtensionLibrary for GameEngineExtension {
    fn min_level() -> godot::init::InitLevel {
        // Load Core bindings before our Servers callback uses ProjectSettings.
        godot::init::InitLevel::Core
    }

    fn on_stage_init(stage: godot::init::InitStage) {
        if stage == godot::init::InitStage::Core {
            power_throttling::opt_out();
            display_options::initialize_window_mode();
        }
        if stage == godot::init::InitStage::Servers {
            display_options::initialize_ssao_prepass();
        }
        if stage == godot::init::InitStage::Scene {
            let dir = ProjectSettings::singleton().globalize_path("user://model-asset-receipts");
            assets::client_receipts::set_client_dir(std::path::PathBuf::from(dir.to_string()));
        }
    }

    fn on_stage_deinit(stage: godot::init::InitStage) {
        // Client owners and their request queues are gone before Core deinitializes.
        if stage == godot::init::InitStage::Core {
            game_engine_core::worker_shutdown::join_all();
        }
        // Release cached resources before Godot tears down its rendering storage.
        if stage == godot::init::InitStage::MainLoop {
            ui::assets::clear_shared_resources();
            assets::material::clear_shared_shaders();
            shader_warmup::clear();
            assets::clear_shared_meshes();
            wmo::scene::clear_shaders();
            particle_composite::clear();
        }
    }
}

/// Native root for the Godot client scene.
#[derive(GodotClass)]
#[class(base = Node3D)]
pub struct GameClient {
    base: Base<Node3D>,
    model_scene: Option<Gd<Node3D>>,
    login_ui: Option<Gd<ui::RegistryUi>>,
    launcher_login_name: Option<String>,
    character_select_startup_ui: Option<character_select_startup::CharacterSelectStartupUi>,
    character_ui: Option<Gd<ui::RegistryUi>>,
    create_ui: Option<Gd<ui::RegistryUi>>,
    character_preview: character_select::CharacterPreview,
    campsite: CampsiteState,
    /// Hosted game modes and the character-select game mode drawer.
    game_modes: game_engine_ui_model::game_mode_select::GameModeSelectState,
    /// The authored campsites, read off the main thread from the client's start.
    campsites: background_load::BackgroundLoad<Result<CampsiteState, String>>,
    creation_scene: char_create::CreationScene,
    delete_confirmation: DeleteConfirmation,
    creation: Option<char_create::CharCreateState>,
    creation_catalog: Option<game_engine_core::customization_data::CustomizationDb>,
    name_catalog: Option<Result<char_create::NameCatalog, String>>,
    roster_names: Option<Result<game_engine_ui_model::char_select_data::CharSelectNames, String>>,
    data_root: PathBuf,
    /// Pending CASC startup worker, or its spawn error; None after startup completes.
    asset_startup: Option<Result<asset_startup::AssetStartup, String>>,
    /// Account events received while CASC initializes, applied once it has.
    startup_events: Vec<AccountEvent>,
    loading_ui: Option<Gd<ui::RegistryUi>>,
    errors_ui: Option<Gd<ui::RegistryUi>>,
    mirror_timer_ui: Option<Gd<ui::RegistryUi>>,
    /// Survival needs HUD and screen edge (`SurvivalStatus`, `SurvivalInteriorState`).
    survival_hud: survival_hud::SurvivalHud,
    /// Survival conditions row, triage and corpse stashes (`SurvivalHealth`).
    survival_health: survival_health_hud::SurvivalHealthHud,
    /// Survival build mode, placement preview, base panel and storage.
    survival_bases: survival_bases::SurvivalBasesHud,
    /// Survival story collector, prestige choice/reset and chapter toast.
    survival_story: survival_story::SurvivalStoryHud,
    survival_zone_text: survival_zone_text::SurvivalZoneText,
    chat: chat::Chat,
    encounter: encounter::EncounterHud,
    /// The TalkingHead frame and its speaker (survival horde radio reports).
    talking_head: talking_head::TalkingHeadHud,
    game_menu_ui: Option<Gd<ui::RegistryUi>>,
    world_map: world_map::WorldMap,
    flight_map: flight_map::FlightMap,
    toybox: toybox::ToyJournal,
    housing: housing::HousingHud,
    mount_journal: mount_journal::MountJournal,
    minimap: minimap::Minimap,
    objective_tracker: objective_tracker::ObjectiveTracker,
    challenge_ui: challenge::ChallengeUi,
    quests: quests::QuestHud,
    entrance_bar: entrance_bar::EntranceBar,
    damage_meter: damage_meter::DamageMeterHud,
    xp_bar: xp_bar::XpBarHud,
    reputation_bar: Option<Gd<ui::RegistryUi>>,
    group_frames: party_frames::GroupFramesHud,
    healer_rings: healer_ground_ring::HealerGroundRings,
    game_menu_options: Option<game_engine_ui_model::options_menu_data::OptionsModel>,
    /// The drawn Edit Mode layout; its skin is the one atlases resolve under.
    ui_layout: game_engine_core::ui_layout_data::ActiveLayout,
    hud_editor: hud_edit::HudEditor,
    game_menu_drag: Option<game_menu::drag::OptionsDrag>,
    logout: game_engine_session::logout::LogoutState,
    in_rest_area: bool,
    /// The server's last rest state (IPC `status character-stats`).
    rest: Option<shared::protocol::RestSnapshot>,
    /// The server's last faction standings, for the Reputation pane.
    reputation: Option<shared::protocol_snapshots::ReputationSnapshot>,
    account: Account,
    sound: Option<Gd<sound::NativeSound>>,
    /// Zone parents for the zone music; `None` until the sound data has loaded.
    area_parents: Option<HashMap<u32, u32>>,
    sound_data: Option<background_load::BackgroundLoad<sound_client::SoundData>>,
    /// Every replicated entity of the connection, the client's only copy.
    replica: Replica,
    world: world::WorldUnits,
    spell_effects: spell_effects::SpellEffects,
    terrain: terrain::streaming::StreamedTerrain,
    terrain_materials: terrain::material::TerrainMaterials,
    world_objects: terrain::objects::TerrainObjects,
    ground_detail: terrain::ground_detail::GroundDetail,
    horizon: terrain::horizon::WorldHorizon,
    global_wmo: wmo::global::GlobalWmoScene,
    wmo_collision: wmo::collision::WmoCollisionBodies,
    world_lighting: lighting::WorldLighting,
    /// A survival world's clock, weather and lights (`SurvivalClock`).
    survival: survival_environment::SurvivalEnvironment,
    /// Survival traders, missions, bot survivors and the survivor's vehicle.
    survival_npcs: survival_npcs::SurvivalNpcs,
    /// The fellable trees of the survival world: their doodads, stumps and falls.
    survival_wood: survival_wood::SurvivalWood,
    furniture_picks: survival_furniture::FurniturePicks,
    /// World crop doodads until their fields are harvested.
    survival_world_fields: survival_world_fields::SurvivalWorldFields,
    /// Anchors of tree strike and landing effects, freed when they played out.
    survival_wood_anchors: Vec<(Gd<Node3D>, f32)>,
    /// `Map.db2` ID of the map whose terrain is loaded; lighting selects its Light rows.
    world_map_id: Option<u32>,
    waiting_for_loading_position: bool,
    /// Witness rays for casts over the LOS bake.
    line_of_sight: line_of_sight::LineOfSight,
    world_camera: camera::WorldCamera,
    /// Pulse bookkeeping for replicated spell area triggers.
    area_trigger_visuals: area_trigger_visuals::AreaTriggerVisuals,
    /// Draped spell ground batches by their inputs, while the ground is unchanged.
    drape_cache: combat_visuals::DrapeCache,
    /// Vertex streams of spell batch meshes, read once per source mesh.
    batch_arrays: drape_batch::BatchArraysCache,
    /// Kits hidden while their ground batches drape off the main thread.
    drape_flights: combat_visuals::DrapeFlights,
    drape_workers: drape_worker::DrapeWorkers,
    physical_input: input::PhysicalInput,
    client_options: ClientOptionsFile,
    /// Ctrl+R (`TOGGLEFPS`) flips the saved FPS overlay preference for this session.
    framerate_toggled: bool,
    player_movement: gameplay::PlayerMovement,
    teleport_ground: gameplay::TeleportGroundWait,
    movement_trace: movement_trace::MovementTrace,
    local_transport: Option<transport_motion::LocalTransport>,
    /// IPC `ScriptedMovementForward`: forward steps for a bounded time.
    scripted_movement: game_engine_network::movement_control::ScriptedMovement,
    /// IPC `MapWaypointAdd`: the map waypoint (world x, z).
    map_waypoint: Option<(f32, f32)>,
    waypoint_path: waypoint_path::WaypointPath,
    /// The last area (and its zone) found under the local player; kept where no tile
    /// answers, as the original's `CurrentZone`.
    current_zone: Option<(u32, u32)>,
    world_minutes: f32,
    /// The server's game time: `(second of day, speed, received)`; drives `world_minutes`
    /// unless automation fixed the time of day.
    world_clock: Option<(u32, f32, Instant)>,
    world_minutes_fixed: bool,
    server_hostname: String,
    startup_panel: Option<startup::StartupPanel>,
    targeting: targeting::Targeting,
    world_hover_pick: Option<unit_pick::WorldPointerHit>,
    nameplates: nameplates::Nameplates,
    /// The local player's and the target's cast bars, on their own clocks: neither
    /// needs a nameplate.
    cast_bars: nameplate_casts::PlateCasts,
    soft_interact: soft_interact::SoftInteract,
    spells: spells::SpellsHud,
    professions: professions::Professions,
    pet_journal: pet_journal::CompanionJournal,
    adventure_guide: adventure_guide::AdventureGuide,
    trading_post: trading_post::TradingPost,
    battleground: battleground::BattlegroundUi,
    follower_dungeons: follower_dungeons::FollowerDungeonUi,
    wild_pet_battle: wild_pet_battle::WildBattleHud,
    trainer: trainer::Trainer,
    transmog: transmog::Transmog,
    pet_bar: pet_bar::PetBarHud,
    merchant: merchant::Merchant,
    bags: bags::Bags,
    character_frame: character_frame::CharacterFrame,
    friends_frame: friends_frame::FriendsFrame,
    calendar: calendar::Calendar,
    launcher: launcher::Launcher,
    tooltips: tooltips::Tooltips,
    mailbox: mail::Mailbox,
    trade: trade::Trade,
    death_flow: game_engine_ui_model::death_flow::DeathFlow,
    summon: game_engine_ui_model::summon::SummonPopup,
    pending_summon: Option<(shared::protocol::SummonRequest, std::time::Duration)>,
    unit_menu: unit_menu::UnitMenu,
    banks: bank::Banks,
    combat_stable: pet_stable::CombatPetStable,
    guild_ranks: guild_ranks::GuildRanks,
    guild_charters: guild_charters::GuildCharters,
    guild_tabards: guild_tabards::GuildTabards,
    achievements: achievements::Achievements,
    recipe_alerts: recipe_alert::RecipeAlertHost,
    raid_info: raid_info::RaidInfo,
    game_objects: game_objects::GameObjects,
    loot: loot::Loot,
    auction: auction::Auction,
    auto_attack: auto_attack::AutoAttack,
    auras: auras::Auras,
    ipc: Option<ipc::NativeIpc>,
    last_process_ms: f64,
    /// Frame intervals that compiled pipelines (`slow_pipeline`).
    slow_pipelines: slow_pipeline::SlowPipelines,
    /// Monotonic frame id for per-frame caches (visible surface, foot IK, draping).
    frame_id: u64,
    /// Offline capture fixtures: player models and spell kits on a previewed map.
    preview_characters: Vec<preview_world::PreviewCharacter>,
    preview_kits: Vec<preview_world::PreviewKit>,
    preview_foot_ik: bool,
    /// Loading focus for offline previews (no local player exists to supply one).
    preview_focus: Option<glam::Vec3>,
    /// Area triggers the preview already started, so a fixture pulse does not re-cast them.
    preview_area_triggers: std::collections::HashSet<u64>,
    frame_system_ms: Vec<(&'static str, f64)>,
    frame_node_ms: Vec<(&'static str, f64)>,
    attachment_gate_ms: f64,
}

#[godot_api]
impl INode3D for GameClient {
    fn init(base: Base<Node3D>) -> Self {
        ui_toolkit::atlas::set_thread_skin(ui_toolkit::atlas::ActiveSkin::Modern);
        let settings = ProjectSettings::singleton();
        let data_root = PathBuf::from(settings.globalize_path("res://../data").to_string());
        let asset_startup = Some(asset_startup::AssetStartup::start(data_root.clone()));
        let client_options =
            load_options_file_with_legacy(&data_root.join("ui/options_settings.ron")).clamped();
        // Bag items resolve names, quality and icons from the shared item tables; the
        // ~175k-row ItemSparse parse runs off the main thread.
        if let Err(error) = game_engine_ui_model::paths::set_data_root(data_root.clone()) {
            godot_error!("{error}");
        }
        game_engine_ui_model::item_catalog::warm_item_catalog();
        let mut world_objects = terrain::objects::TerrainObjects::new(
            "WorldObjects",
            WORLD_OBJECT_BUDGET,
            data_root.clone(),
        );
        let graphics = &client_options.graphics;
        let quality = graphics.graphics_quality.preset();
        let mut world = world::WorldUnits::new(data_root.clone());
        let mut game_objects = game_objects::GameObjects::new(data_root.clone());
        if graphics.particle_effects_enabled {
            let density = f32::from(graphics.particle_density) / 100.0;
            world_objects.enable_particles(density);
            world.enable_particles(density);
            game_objects.enable_particles(density);
        }
        Self {
            base,
            model_scene: None,
            login_ui: None,
            launcher_login_name: None,
            character_select_startup_ui: None,
            character_ui: None,
            create_ui: None,
            delete_confirmation: DeleteConfirmation::default(),
            creation: None,
            creation_catalog: None,
            name_catalog: None,
            roster_names: None,
            data_root: data_root.clone(),
            asset_startup,
            startup_events: Vec::new(),
            character_preview: character_select::CharacterPreview::new(
                data_root.clone(),
                quality.shadow_cascades,
            ),
            campsite: CampsiteState::default(),
            game_modes: Default::default(),
            campsites: {
                let data_root = data_root.clone();
                background_load::BackgroundLoad::start("campsites", move || {
                    authored_campsites(&data_root)
                })
            },
            creation_scene: char_create::CreationScene::new(data_root.clone()),
            loading_ui: None,
            errors_ui: None,
            mirror_timer_ui: None,
            survival_hud: Default::default(),
            survival_health: Default::default(),
            survival_bases: Default::default(),
            survival_story: Default::default(),
            survival_zone_text: Default::default(),
            chat: Default::default(),
            encounter: Default::default(),
            talking_head: Default::default(),
            game_menu_ui: None,
            world_map: world_map::WorldMap::default(),
            flight_map: flight_map::FlightMap::default(),
            toybox: toybox::ToyJournal::default(),
            housing: housing::HousingHud::default(),
            mount_journal: mount_journal::MountJournal::default(),
            minimap: minimap::Minimap::new(&data_root),
            objective_tracker: objective_tracker::ObjectiveTracker::default(),
            challenge_ui: challenge::ChallengeUi::default(),
            quests: quests::QuestHud::default(),
            entrance_bar: entrance_bar::EntranceBar::new(&data_root),
            damage_meter: damage_meter::DamageMeterHud::default(),
            xp_bar: xp_bar::XpBarHud::default(),
            reputation_bar: None,
            group_frames: party_frames::GroupFramesHud::default(),
            healer_rings: healer_ground_ring::HealerGroundRings::default(),
            game_menu_options: None,
            ui_layout: Default::default(),
            hud_editor: Default::default(),
            game_menu_drag: None,
            logout: Default::default(),
            in_rest_area: false,
            rest: None,
            reputation: None,
            account: Account::new_with_token_root(data_root.clone(), user_data::directory()),
            sound: None,
            area_parents: None,
            sound_data: Some(sound_client::start_sound_data(&data_root)),
            terrain: terrain::streaming::StreamedTerrain::new(data_root.clone()),
            terrain_materials: terrain::material::TerrainMaterials::default(),
            world_objects,
            ground_detail: terrain::ground_detail::GroundDetail::new(data_root.clone()),
            horizon: terrain::horizon::WorldHorizon::new(data_root.clone(), quality.horizon_range),
            global_wmo: wmo::global::GlobalWmoScene::new(data_root.clone()),
            wmo_collision: wmo::collision::WmoCollisionBodies::default(),
            world_lighting: lighting::WorldLighting::new(quality.shadow_cascades),
            survival: Default::default(),
            survival_npcs: Default::default(),
            survival_wood: Default::default(),
            furniture_picks: Default::default(),
            survival_world_fields: Default::default(),
            survival_wood_anchors: Vec::new(),
            world_map_id: None,
            waiting_for_loading_position: false,
            line_of_sight: line_of_sight::LineOfSight::new(&data_root),
            world_camera: camera::WorldCamera::new(quality.far_clip),
            area_trigger_visuals: area_trigger_visuals::AreaTriggerVisuals::default(),
            drape_cache: combat_visuals::DrapeCache::default(),
            batch_arrays: drape_batch::BatchArraysCache::default(),
            drape_flights: combat_visuals::DrapeFlights::default(),
            drape_workers: drape_worker::DrapeWorkers::new(DRAPE_WORKERS),
            physical_input: input::PhysicalInput::default(),
            client_options,
            framerate_toggled: false,
            player_movement: gameplay::PlayerMovement::default(),
            teleport_ground: gameplay::TeleportGroundWait::default(),
            movement_trace: Default::default(),
            local_transport: None,
            scripted_movement: Default::default(),
            map_waypoint: None,
            waypoint_path: Default::default(),
            current_zone: None,
            // Preserve the original GameTime default: noon, with time advancement stopped.
            world_minutes: 1440.0,
            world_clock: None,
            world_minutes_fixed: false,
            startup_panel: None,
            targeting: targeting::Targeting::new(data_root.clone()),
            nameplates: nameplates::Nameplates::new(),
            cast_bars: nameplate_casts::PlateCasts::default(),
            soft_interact: soft_interact::SoftInteract::default(),
            spells: spells::SpellsHud::default(),
            professions: professions::Professions::default(),
            pet_journal: pet_journal::CompanionJournal::default(),
            adventure_guide: adventure_guide::AdventureGuide::default(),
            trading_post: trading_post::TradingPost::default(),
            battleground: battleground::BattlegroundUi::default(),
            follower_dungeons: follower_dungeons::FollowerDungeonUi::default(),
            wild_pet_battle: wild_pet_battle::WildBattleHud::default(),
            trainer: trainer::Trainer::default(),
            transmog: transmog::Transmog::default(),
            pet_bar: pet_bar::PetBarHud::default(),
            merchant: merchant::Merchant::default(),
            world_hover_pick: None,
            bags: bags::Bags::default(),
            character_frame: character_frame::CharacterFrame::default(),
            friends_frame: friends_frame::FriendsFrame::default(),
            calendar: calendar::Calendar::default(),
            launcher: launcher::Launcher::default(),
            tooltips: tooltips::Tooltips::default(),
            mailbox: mail::Mailbox::default(),
            trade: trade::Trade::default(),
            death_flow: Default::default(),
            summon: Default::default(),
            pending_summon: None,
            unit_menu: unit_menu::UnitMenu::default(),
            banks: bank::Banks::default(),
            combat_stable: pet_stable::CombatPetStable::default(),
            guild_ranks: guild_ranks::GuildRanks::default(),
            guild_charters: guild_charters::GuildCharters::default(),
            guild_tabards: guild_tabards::GuildTabards::default(),
            achievements: achievements::Achievements::default(),
            recipe_alerts: recipe_alert::RecipeAlertHost::default(),
            raid_info: raid_info::RaidInfo::new(&data_root),
            game_objects,
            loot: loot::Loot::default(),
            auction: auction::Auction::default(),
            auto_attack: auto_attack::AutoAttack::default(),
            auras: auras::Auras::default(),
            ipc: None,
            last_process_ms: 0.0,
            slow_pipelines: slow_pipeline::SlowPipelines::default(),
            frame_id: 0,
            preview_characters: Vec::new(),
            preview_kits: Vec::new(),
            preview_foot_ik: true,
            preview_focus: None,
            preview_area_triggers: std::collections::HashSet::new(),
            frame_system_ms: Vec::new(),
            frame_node_ms: Vec::new(),
            attachment_gate_ms: 0.0,
            replica: Replica::default(),
            spell_effects: spell_effects::SpellEffects::new(data_root.clone()),
            world,
            server_hostname: if cfg!(debug_assertions) {
                "127.0.0.1:5000"
            } else {
                "game.worldofosso.com:5000"
            }
            .into(),
        }
    }

    fn input(&mut self, event: Gd<godot::classes::InputEvent>) {
        self.physical_input.capture_pointer(&event);
        if self.dispatch_priority_input(&event) {
            return;
        }
        match self.hud_edit_pointer(&event) {
            Ok(true) => {
                self.mark_viewport_input_handled();
                return;
            }
            Ok(false) => {}
            Err(error) => {
                self.handle_frame_error("HUD edit pointer", error.into());
                return;
            }
        }
        match self.handle_game_menu_pointer(&event) {
            Ok(true) => {
                if let Some(mut viewport) = self.base().get_viewport() {
                    viewport.set_input_as_handled();
                }
                return;
            }
            Ok(false) => {}
            Err(error) => {
                godot_error!("Game menu drag failed: {error}");
                return;
            }
        }
        if self.housing_pointer(&event)
            || self.mount_journal_pointer(&event)
            || self.toybox_pointer(&event)
            || self.flight_map_pointer(&event)
            || self.world_map_pointer(&event)
            || self.minimap_pointer(&event)
            || self.spellbook_pointer(&event)
            || self.mentor_pointer(&event)
            || self.merchant_pointer(&event)
            || self.guild_bank_pointer(&event)
            || self.guild_ranks_pointer(&event)
            || self.quest_frame_pointer(&event)
            || self.profession_pointer(&event)
            || self.achievement_pointer(&event)
            || self.battleground_pointer(&event)
            || self.raid_info_pointer(&event)
            || self.survival_build_scroll_pointer(&event)
            || self.cooldown_settings_pointer(&event)
            || self.follower_dungeon_pointer(&event)
            || self.adventure_guide_pointer(&event)
            || self.trading_post_pointer(&event)
            || self.friends_frame_pointer(&event)
            || self.character_lists_pointer(&event)
            || self.mailbox_pointer(&event)
            || self.pet_bar_pointer(&event)
            || self.boss_frame_pointer(&event)
            || self.unit_menu_pointer(&event)
            || self.game_mode_drawer_pointer(&event)
        {
            return;
        }
        let split_key_event = self.bag_cursor_text_input()
            && event
                .clone()
                .try_cast::<godot::classes::InputEventKey>()
                .is_ok();
        if self.game_menu_ui.is_none()
            && !split_key_event
            && !self.launcher.view.open
            && !self.hud_editor.draft.active
        {
            self.physical_input.capture(&event);
        }
    }

    fn unhandled_input(&mut self, event: Gd<godot::classes::InputEvent>) {
        if self.hud_editor.draft.active {
            return;
        }
        match self.ground_spell_pointer(&event) {
            Ok(true) => {
                self.mark_viewport_input_handled();
                return;
            }
            Ok(false) => {}
            Err(error) => {
                self.handle_frame_error("Ground spell placement", error);
                return;
            }
        }
        match self.survival_build_pointer(&event) {
            Ok(true) => {
                self.mark_viewport_input_handled();
                return;
            }
            Ok(false) => {}
            Err(error) => {
                self.handle_frame_error("Survival build placement", error.into());
                return;
            }
        }
        match self.bag_cursor_world_pointer(&event) {
            Ok(true) => {
                if let Some(mut viewport) = self.base().get_viewport() {
                    viewport.set_input_as_handled();
                }
                return;
            }
            Ok(false) => {}
            Err(error) => {
                self.handle_frame_error("Cursor world drop", error);
                return;
            }
        }
        // Only a press no native frame consumed starts camera drags, targeting or
        // interaction; `input` already recorded everything else.
        if self.game_menu_ui.is_none() {
            self.physical_input.capture_unconsumed_press(&event);
        }
    }

    /// Screen keys left unhandled by focused edit boxes.
    fn unhandled_key_input(&mut self, event: Gd<godot::classes::InputEvent>) {
        if self.hud_editor.draft.active {
            return;
        }
        let Ok(key) = event.try_cast::<godot::classes::InputEventKey>() else {
            return;
        };
        if !key.is_pressed() {
            return;
        }
        if key.is_echo() && key.get_keycode() == godot::global::Key::ESCAPE {
            return;
        }
        if self.account.session.saved_token_startup().is_some() {
            if key.get_keycode() == godot::global::Key::ESCAPE
                && self.can_cancel_character_select_startup()
                && let Err(error) = self.logout_account()
            {
                self.handle_frame_error("Account logout", error);
            }
            self.mark_viewport_input_handled();
            return;
        }
        if key.get_keycode() == godot::global::Key::ESCAPE && self.cancel_ground_target() {
            self.mark_viewport_input_handled();
            return;
        }
        if key.get_keycode() == godot::global::Key::ESCAPE && self.cancel_survival_story() {
            self.mark_viewport_input_handled();
            return;
        }
        // Retail CancelInstruction: Escape drops the structure being placed first.
        if key.get_keycode() == godot::global::Key::ESCAPE && self.cancel_survival_build() {
            self.mark_viewport_input_handled();
            return;
        }
        if self.bag_cursor_key(key.get_keycode()) {
            if let Some(mut viewport) = self.base().get_viewport() {
                viewport.set_input_as_handled();
            }
            return;
        }
        // Split pickers own their keys, Escape included, before any window closes.
        match self.merchant_key(key.get_keycode()) {
            Ok(true) => {
                if let Some(mut viewport) = self.base().get_viewport() {
                    viewport.set_input_as_handled();
                }
                return;
            }
            Err(error) => {
                self.handle_frame_error("Merchant key", error.into());
                return;
            }
            Ok(false) => {}
        }
        // Escape ends pet Move To ground targeting first (`SpellStopTargeting`).
        if key.get_keycode() == godot::global::Key::ESCAPE && self.cancel_pet_move_to() {
            if let Some(mut viewport) = self.base().get_viewport() {
                viewport.set_input_as_handled();
            }
            return;
        }
        if key.get_keycode() == godot::global::Key::ESCAPE
            && self.account.talents.cancel_loadout_dialog()
        {
            self.mark_viewport_input_handled();
            return;
        }
        if key.get_keycode() == godot::global::Key::ESCAPE {
            match self.dismiss_guild_invitation() {
                Ok(true) => {
                    self.mark_viewport_input_handled();
                    return;
                }
                Ok(false) => {}
                Err(error) => {
                    self.handle_frame_error("Guild invitation dismissal", error);
                    return;
                }
            }
            // Dismiss a Mount Journal context menu before Retail CloseAllWindows.
            if self.mount_journal.view.visible && self.mount_journal.view.context.take().is_some() {
                self.mark_viewport_input_handled();
                return;
            }
            // The slow-purchase popup owns Escape without closing vendor or hidden panels.
            if self.dismiss_trading_slow_purchase() {
                self.mark_viewport_input_handled();
                return;
            }
            if self.stop_survival_action() {
                self.mark_viewport_input_handled();
                return;
            }
            match self.close_all_windows() {
                Ok(true) => {
                    if let Some(mut viewport) = self.base().get_viewport() {
                        viewport.set_input_as_handled();
                    }
                    return;
                }
                Err(error) => {
                    self.handle_frame_error("Close all windows", error);
                    return;
                }
                Ok(false) => {}
            }
        }
        match self.open_chat_from_key(&key) {
            Ok(true) => {
                if let Some(mut viewport) = self.base().get_viewport() {
                    viewport.set_input_as_handled();
                }
                return;
            }
            Err(error) => {
                self.handle_frame_error("Chat open", error.into());
                return;
            }
            Ok(false) => {}
        }
        if key.get_keycode() == godot::global::Key::ESCAPE && self.clear_target_on_escape() {
            if let Some(mut viewport) = self.base().get_viewport() {
                viewport.set_input_as_handled();
            }
            return;
        }
        match self.handle_game_menu_key(key.get_keycode()) {
            Ok(true) => {
                if let Some(mut viewport) = self.base().get_viewport() {
                    viewport.set_input_as_handled();
                }
                return;
            }
            Err(error) => {
                godot_error!("Game menu key failed: {error}");
                return;
            }
            Ok(false) => {}
        }
        if self.account.session.screen != SessionScreen::CharacterSelect {
            return;
        }
        if let Err(error) = self.handle_character_select_key(key.get_keycode()) {
            self.handle_frame_error("Character select key", error);
        }
    }

    fn process(&mut self, delta: f64) {
        let _timing = profile::node_span("GameClient.process");
        let started = std::time::Instant::now();
        self.frame_node_ms = profile::take_node_times();
        self.frame_system_ms.clear();
        self.attachment_gate_ms = animation::take_gate_time_ms();
        self.observe_pipeline_compilations(delta);
        let _span = profile::span(|| "client.frame".to_owned());
        self.poll_native_ipc();
        self.run_frame(delta);
        if let Err(error) = self.tick_hud_edit() {
            self.handle_frame_error("HUD editor", error.into());
        }
        self.last_process_ms = started.elapsed().as_secs_f64() * 1000.0;
    }

    fn exit_tree(&mut self) {
        drop(self.ipc.take());
        // The display server keeps the custom cursor texture until it is replaced; left
        // set, it outlives RenderingServer and its RID leaks at exit.
        self.set_world_cursor(None);
        self.stop_sound();
        if let Err(error) = self.account.stop() {
            godot_error!("Account shutdown failed: {error}");
        }
    }

    fn ready(&mut self) {
        // Model animation nodes tick at priority 0 before this observer reads their selected clock.
        self.base_mut().set_process_priority(1);
        match ipc::NativeIpc::start() {
            Ok(service) => self.ipc = Some(service),
            Err(error) => {
                godot_error!("Cannot initialize client IPC: {error}");
                self.base().get_tree().quit_ex().exit_code(1).done();
                return;
            }
        }
        // The root viewport is still attaching children during ready.
        self.base_mut().call_deferred("apply_display_options", &[]);
        // Asset-backed initialization resumes from process after the worker completes.
        if let Err(error) = self.connect_focus_reset() {
            godot_error!("Cannot initialize client: {error}");
            self.base().get_tree().quit_ex().exit_code(1).done();
        }
    }
}

#[godot_api]
impl GameClient {
    #[func]
    fn resume_startup_after_eula(&mut self, resume_saved_token: bool) {
        if let Err(error) = self.open_post_eula_screen(resume_saved_token) {
            godot_error!("Cannot resume startup after EULA: {error}");
            self.base().get_tree().quit_ex().exit_code(1).done();
        }
    }

    /// Charges the last frame interval when the render compiled pipelines during it, and
    /// logs it once at retail's slow-create threshold.
    fn observe_pipeline_compilations(&mut self, delta: f64) {
        let frame_ms = delta * 1000.0;
        let Some(frame) = self
            .slow_pipelines
            .observe(slow_pipeline::Compilations::read(), frame_ms)
        else {
            return;
        };
        if frame.frame_ms >= slow_pipeline::SLOW_FRAME_MS {
            godot_warn!(
                "Slow pipeline frame: {:.0} ms, {} draw / {} specialization compilations (total {:.0} ms in {} compiling frames)",
                frame.frame_ms,
                frame.draw,
                frame.specialization,
                self.slow_pipelines.compiling_ms,
                self.slow_pipelines.compiling_frames,
            );
        }
    }

    #[signal]
    fn screen_requested(screen: GString);

    /// Read-only active creation catalog for native diagnostics and automation.
    #[func]
    fn character_creation_catalog(&self) -> VarDictionary {
        let mut result = VarDictionary::new();
        let (Some(state), Some(db)) = (self.creation.as_ref(), self.creation_catalog.as_ref())
        else {
            result.set("error", "Character creation is not active");
            return result;
        };
        let Some(options) = db.options_for(state.customization_race(), state.selected_sex) else {
            result.set(
                "error",
                "No catalog options for the active creation race/body type",
            );
            return result;
        };
        result.set("race", i64::from(state.selected_race));
        result.set("sex", i64::from(state.selected_sex));
        result.set("class", i64::from(state.selected_class));
        result.set(
            "raw_option_ids",
            &Array::<i64>::from_iter(options.iter().map(|option| i64::from(option.id))),
        );
        result.set(
            "offered_option_ids",
            &Array::<i64>::from_iter(
                char_create::customization_view::offered_options(state, db)
                    .iter()
                    .map(|option| i64::from(option.id)),
            ),
        );
        result
    }

    /// Applies the graphics options to the root viewport.
    #[func]
    fn apply_display_options(&mut self) {
        let mut viewport = self
            .base()
            .get_viewport()
            .expect("GameClient has no viewport");
        display_options::apply_graphics_display_options(
            &self.client_options.graphics,
            &mut viewport,
        );
    }

    /// Offline integration fixture: stream an authored map at an engine-space position.
    /// Uses the production map identity, terrain and object paths; does not authenticate.
    #[func]
    fn preview_world_map(&mut self, directory: GString, position: Vector3) -> GString {
        let directory = directory.to_string();
        let result = (|| {
            let map_id = account::read_map_id(&self.data_root, &directory)?;
            self.reset_world()?;
            self.preview_ensure_units_root();
            self.world_map_id = Some(map_id);
            let tile =
                game_engine_core::terrain_height_data::bevy_to_tile_coords(position.x, position.z);
            self.terrain.request_map(directory, tile)
        })();
        match result {
            Ok(()) => GString::new(),
            Err(error) => GString::from(error.as_str()),
        }
    }

    /// Offline fixture: a bare player model on the previewed map.
    #[func]
    fn preview_character(
        &mut self,
        race: i64,
        class: i64,
        sex: i64,
        position: Vector3,
        yaw: f64,
    ) -> GString {
        let race = u8::try_from(race).unwrap_or(1);
        let class = u8::try_from(class).unwrap_or(1);
        let sex = u8::try_from(sex).unwrap_or(0);
        match self.preview_add_character(race, class, sex, position, yaw) {
            Ok(_) => GString::new(),
            Err(error) => GString::from(error.as_str()),
        }
    }

    /// Offline fixture: the clip a preview character holds, at a given time.
    #[func]
    fn preview_character_clip(&mut self, index: i64, clip: i64, time_ms: f64) -> GString {
        let index = usize::try_from(index).unwrap_or(0);
        let clip = u16::try_from(clip).unwrap_or(0);
        match self.preview_play_clip(index, clip, time_ms) {
            Ok(()) => GString::new(),
            Err(error) => GString::from(error.as_str()),
        }
    }

    /// Offline fixture: foot IK on or off for before/after captures.
    #[func]
    fn preview_foot_ik_enabled(&mut self, enabled: bool) {
        self.preview_set_foot_ik(enabled);
    }

    /// Offline fixture: preview foot IK state.
    #[func]
    fn preview_foot_ik_state(&self) -> VarDictionary {
        self.preview_foot_state()
    }

    /// Offline fixture: place a preview character where movement would put it.
    #[func]
    fn preview_move_character(&mut self, index: i64, position: Vector3, yaw: f64) -> GString {
        let index = usize::try_from(index).unwrap_or(0);
        match self.move_preview_character(index, position, yaw) {
            Ok(()) => GString::new(),
            Err(error) => GString::from(error.as_str()),
        }
    }

    /// Offline fixture: ground-effect draping on or off for kits spawned afterwards.
    #[func]
    fn preview_set_drape(&mut self, enabled: bool) {
        self.set_preview_drape(enabled);
    }

    /// Offline fixture: free the previewed spell kits.
    #[func]
    fn preview_clear_kits(&mut self) {
        self.clear_preview_kits();
    }

    /// Diagnostic only: replace each area-trigger batch mesh with the client's projected blob, a
    /// decal over the batch's box using the procedural ramp `ShadowAddCallback` builds (alpha rises
    /// over t 0..2, flat to 10, falls to 0 by 12, sampled along the texture's 64-texel axis).
    #[func]
    fn preview_area_trigger_blob(&mut self, enable: bool) {
        for anchor in self.spell_effects.area_trigger_nodes() {
            for mesh in anchor
                .find_children_ex("*")
                .type_("MeshInstance3D")
                .owned(false)
                .recursive(true)
                .done()
                .iter_shared()
            {
                let Ok(mut mesh) = mesh.try_cast::<godot::classes::MeshInstance3D>() else {
                    continue;
                };
                if !enable {
                    mesh.set_visible(true);
                    continue;
                }
                let Ok(blob) = projected_blob_texture() else {
                    return;
                };
                let mut decal = godot::classes::Decal::new_alloc();
                let local = mesh.get_aabb();
                let aabb = godot::builtin::Aabb::new(
                    local.position - Vector3::new(0.0, PROJECTED_BLOB_RISE, 0.0),
                    local.size + Vector3::new(0.0, PROJECTED_BLOB_RISE * 2.0, 0.0),
                );
                let centre = mesh.get_global_transform() * aabb.center();
                let scale = mesh.get_global_transform().basis.get_scale();
                decal.set_name(&format!("{}Blob", mesh.get_name()));
                decal.set_size(aabb.size * scale);
                decal.set_global_position(centre);
                decal.set_texture(godot::classes::decal::DecalTexture::EMISSION, &blob);
                decal.set_emission_energy(1.0);
                decal.set_upper_fade(0.0);
                decal.set_lower_fade(0.0);
                mesh.set_visible(false);
                if let Some(mut parent) = mesh.get_parent() {
                    parent.add_child(&decal);
                }
            }
        }
    }

    /// Offline fixture: hide or show the mesh batches of the previewed spell kits whose name
    /// starts with `prefix` (`Batch0`, `Batch1`, ...), to A/B which batch draws what.
    #[func]
    fn preview_hide_batches(&mut self, prefix: GString, hidden: bool) {
        let prefix = prefix.to_string();
        for anchor in self.preview_kit_anchors() {
            for mesh in anchor
                .find_children_ex("*")
                .type_("MeshInstance3D")
                .owned(false)
                .recursive(true)
                .done()
                .iter_shared()
            {
                let Ok(mut mesh) = mesh.try_cast::<godot::classes::MeshInstance3D>() else {
                    continue;
                };
                if mesh.get_name().to_string().starts_with(&prefix) {
                    mesh.set_visible(!hidden);
                }
            }
        }
        // The area-trigger previews draw under their own anchors.
        for anchor in self.spell_effects.area_trigger_nodes() {
            for mesh in anchor
                .find_children_ex("*")
                .type_("MeshInstance3D")
                .owned(false)
                .recursive(true)
                .done()
                .iter_shared()
            {
                let Ok(mut mesh) = mesh.try_cast::<godot::classes::MeshInstance3D>() else {
                    continue;
                };
                if mesh.get_name().to_string().starts_with(&prefix) {
                    mesh.set_visible(!hidden);
                }
            }
        }
    }

    /// Offline fixture: the material values applied to each previewed kit batch.
    #[func]
    fn preview_kit_materials(&mut self) -> VarArray {
        let mut out = VarArray::new();
        let mut anchors = self.preview_kit_anchors();
        anchors.extend(self.spell_effects.area_trigger_nodes());
        for anchor in anchors {
            let meshes = anchor
                .find_children_ex("*")
                .type_("MeshInstance3D")
                .owned(false)
                .done();
            for node in meshes.iter_shared() {
                let Some(instance) = node.try_cast::<godot::classes::MeshInstance3D>().ok() else {
                    continue;
                };
                let Some(material) = instance.get_material_override().and_then(|material| {
                    material.try_cast::<godot::classes::ShaderMaterial>().ok()
                }) else {
                    continue;
                };
                let number = |name: &str| {
                    material
                        .get_shader_parameter(name)
                        .try_to::<f32>()
                        .unwrap_or(-1.0)
                };
                let basis = |name: &str| {
                    material
                        .get_shader_parameter(name)
                        .try_to::<godot::builtin::Basis>()
                        .map(|basis| {
                            PackedFloat32Array::from(
                                basis
                                    .rows
                                    .iter()
                                    .flat_map(|row| [row.x, row.y, row.z])
                                    .collect::<Vec<f32>>()
                                    .as_slice(),
                            )
                        })
                        .unwrap_or_default()
                };
                // The uploaded texture of a slot: its GPU size proves what the shader samples.
                let size = |name: &str| {
                    material
                        .get_shader_parameter(name)
                        .try_to::<Gd<godot::classes::Texture2D>>()
                        .map(|texture| [texture.get_width(), texture.get_height()])
                        .unwrap_or_default()
                };
                let mut entry = VarDictionary::new();
                entry.set("node", instance.get_name().to_string());
                entry.set(
                    "pixel_shader",
                    material
                        .get_shader_parameter("pixel_shader")
                        .try_to::<i64>()
                        .unwrap_or(-1),
                );
                entry.set(
                    "vertex_shader",
                    material
                        .get_shader_parameter("vertex_shader")
                        .try_to::<i64>()
                        .unwrap_or(-1),
                );
                entry.set(
                    "texture_address",
                    material
                        .get_shader_parameter("texture_address")
                        .try_to::<i64>()
                        .unwrap_or(-1),
                );
                entry.set("base_size", size("base_texture").as_slice());
                entry.set("second_size", size("second_texture").as_slice());
                entry.set("third_size", size("third_texture").as_slice());
                // The file each slot actually binds, so the slot -> FDID chain is proven.
                let asset = |name: &str| {
                    material
                        .get_shader_parameter(name)
                        .try_to::<Gd<godot::classes::Texture2D>>()
                        .ok()
                        .and_then(|texture| texture.get_meta("asset_path").try_to::<GString>().ok())
                        .map(|path| path.to_string())
                        .unwrap_or_default()
                };
                entry.set("base_asset", asset("base_texture"));
                entry.set("second_asset", asset("second_texture"));
                entry.set("third_asset", asset("third_texture"));
                entry.set("transparency", number("transparency"));
                let weights = material
                    .get_shader_parameter("texture_weights")
                    .try_to::<godot::builtin::Vector3>()
                    .unwrap_or_default();
                entry.set(
                    "texture_weights",
                    [weights.x, weights.y, weights.z].as_slice(),
                );
                let color = material
                    .get_shader_parameter("mesh_color")
                    .try_to::<godot::builtin::Vector3>()
                    .unwrap_or_default();
                entry.set("mesh_color", [color.x, color.y, color.z].as_slice());
                entry.set("matrix_1", &basis("texture_matrix_1"));
                entry.set("matrix_2", &basis("texture_matrix_2"));
                out.push(&entry.to_variant());
            }
        }
        out
    }

    /// Offline fixture: object queue and loader counters.
    #[func]
    fn preview_objects_debug(&self) -> GString {
        self.preview_debug_objects()
    }

    /// Offline fixture: priority point for object spawning (no local player exists).
    #[func]
    fn preview_set_focus(&mut self, position: Vector3) {
        self.preview_focus = Some(glam::Vec3::new(position.x, position.y, position.z));
    }

    /// Offline fixture: probe the collision floor and visible render surface at a column.
    #[func]
    fn preview_probe_surface(&mut self, x: f64, z: f64, near: f64) -> VarDictionary {
        self.preview_surface_probe(x as f32, z as f32, near as f32)
    }

    /// Offline fixture: remove the preview characters only.
    #[func]
    fn preview_remove_characters(&mut self) {
        self.preview_clear_characters();
    }

    /// Offline fixture: install a party, specialization and known spells for the healer
    /// ground rings. Each member is `{name, health, position, debuff, dead, offline}`;
    /// `debuff` is a `SpellDispelType` id or 0.
    #[func]
    fn preview_healer_ring_party(
        &mut self,
        spec: i64,
        known: PackedInt64Array,
        members: VarArray,
    ) -> GString {
        let mut preview = Vec::new();
        for index in 0..members.len() {
            let Some(member) = members
                .get(index)
                .and_then(|value| value.try_to::<VarDictionary>().ok())
            else {
                return GString::from(
                    format!("healer ring member {index} is not a dictionary").as_str(),
                );
            };
            let text = |key: &str| {
                member
                    .get(key)
                    .and_then(|value| value.try_to::<GString>().ok())
                    .map(|value| value.to_string())
                    .unwrap_or_default()
            };
            let name = text("name");
            if name.is_empty() {
                return GString::from(format!("healer ring member {index} has no name").as_str());
            }
            let health_fraction = member
                .get("health")
                .and_then(|value| value.try_to::<f32>().ok())
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            let position = member
                .get("position")
                .and_then(|value| value.try_to::<Vector3>().ok())
                .unwrap_or(Vector3::ZERO);
            let debuff = member
                .get("debuff")
                .and_then(|value| value.try_to::<i64>().ok())
                .unwrap_or(0);
            let debuff = u8::try_from(debuff.max(0)).unwrap_or(0);
            let entity = member
                .get("entity")
                .and_then(|value| value.try_to::<i64>().ok())
                .and_then(|entity| u64::try_from(entity).ok());
            preview.push(healer_ground_ring::PreviewRingMember {
                name,
                health_fraction,
                position,
                debuff_types: (debuff != 0).then_some(debuff).into_iter().collect(),
                dead: member
                    .get("dead")
                    .and_then(|value| value.try_to::<bool>().ok())
                    .unwrap_or(false),
                offline: member
                    .get("offline")
                    .and_then(|value| value.try_to::<bool>().ok())
                    .unwrap_or(false),
                entity,
            });
        }
        let known: Vec<u32> = known
            .as_slice()
            .iter()
            .filter_map(|id| u32::try_from(*id).ok())
            .collect();
        self.install_preview_ring_party(u32::try_from(spec.max(0)).unwrap_or(0), known, preview);
        GString::new()
    }

    /// Offline fixture: turn the healer rings off for the no-ring frame.
    #[func]
    fn preview_healer_ring_enabled(&mut self, enabled: bool) {
        self.set_preview_ring_enabled(enabled);
    }

    /// Offline fixture: pause and resume the rings without freeing their nodes.
    #[func]
    fn preview_healer_ring_suspend(&mut self, suspended: bool) {
        self.suspend_preview_rings(suspended);
    }

    /// Offline fixture: the ring target under a viewport point.
    #[func]
    fn preview_healer_ring_pick_at(&self, at: Vector2) -> i64 {
        self.preview_ring_pick_at(at)
            .map_or(-1, |target| target as i64)
    }

    /// Offline fixture: the rings, dispel rings and chevrons currently drawn.
    #[func]
    fn preview_healer_ring_state(&self) -> VarDictionary {
        self.preview_ring_state()
    }

    /// Offline fixture: the unit shadow radius from `camera` applied to the preview
    /// characters.
    #[func]
    fn preview_unit_shadow_radius(&mut self, camera: Vector3, radius: f64) {
        self.preview_apply_unit_shadow_radius(camera, radius as f32);
    }

    /// Offline fixture: hold or resume a preview character's animation.
    #[func]
    fn preview_pause_character(&mut self, index: i64, paused: bool) -> GString {
        let index = usize::try_from(index).unwrap_or(0);
        match self.preview_hold_character(index, paused) {
            Ok(()) => GString::new(),
            Err(error) => GString::from(error.as_str()),
        }
    }

    /// Anchors of the previewed kits, for fixture probes.
    fn preview_kit_anchors(&self) -> Vec<godot::obj::Gd<godot::classes::Node3D>> {
        let mut anchors = Vec::new();
        for child in self.base().get_children().iter_shared() {
            if str::starts_with(&child.get_name().to_string(), "PreviewKit")
                && let Ok(node) = child.try_cast::<godot::classes::Node3D>()
            {
                anchors.push(node);
            }
        }
        anchors
    }

    /// Offline fixture: replay a spell area trigger's held kits at a point, as a trigger
    /// update does. The replica path is covered by unit tests; the preview has no wire.
    #[func]
    fn preview_area_trigger(&mut self, spell: i64, position: Vector3, duration: f64, pulse: i64) {
        // A trigger starts its effect once and then holds it, so a fixture pulse is not a
        // re-cast: only the first sight of this id replays. The set is the preview's own, so
        // it never interferes with the replica's bookkeeping.
        let _ = (duration, pulse);
        let spell = u32::try_from(spell).unwrap_or(0);
        let id = 900_000 + u64::from(spell);
        if !self.preview_area_triggers.insert(id) {
            return;
        }
        if let Err(error) = self.spell_effects.replay_area_trigger(
            id,
            spell,
            [position.x, position.y, position.z],
            &mut self.world,
        ) {
            godot_error!("Area trigger {id} visual: {error}");
        }
    }

    /// Offline fixture: show a kit through the production spell-effect path.
    #[func]
    fn preview_spell_kit(
        &mut self,
        visual: i64,
        kit: i64,
        spell: i64,
        position: Vector3,
    ) -> GString {
        let visual = u32::try_from(visual).unwrap_or(0);
        let kit = u32::try_from(kit).unwrap_or(0);
        let spell = u32::try_from(spell).unwrap_or(0);
        match self.preview_show_kit(visual, kit, spell, position) {
            Ok(true) => GString::new(),
            Ok(false) => GString::from("preparing"),
            Err(error) => GString::from(error.as_str()),
        }
    }

    /// Offline fixture: select the same art skin as the saved in-world layout.
    #[func]
    fn preview_world_skin(&mut self, forever: bool) -> GString {
        use game_engine_core::ui_layout_data::{ActiveLayout, LayoutSkin};
        let skin = if forever {
            LayoutSkin::Forever
        } else {
            LayoutSkin::Modern
        };
        let layout = ActiveLayout {
            name: if forever { "Forever" } else { "Modern" }.into(),
            skin,
            ..Default::default()
        };
        GString::from(
            self.apply_ui_layout(layout)
                .err()
                .unwrap_or_default()
                .as_str(),
        )
    }

    /// Offline fixture: run production lighting without an authenticated local player.
    #[func]
    fn preview_world_lighting(&mut self, position: Vector3, camera: Vector3) -> GString {
        // Offline previews do not enter Loading, which normally attaches global WMOs.
        let mut parent = self.to_gd().upcast::<Node3D>();
        self.global_wmo.sync(&mut parent, &self.terrain);
        if let Some(wmo) = self.global_wmo.take_spawned() {
            self.world_objects
                .adopt_wmo(wmo.unique_id, &wmo.node, wmo.doodads, wmo.culled);
        }
        let result = self.sync_preview_world_lighting(position, camera);
        match result {
            Ok(()) => GString::new(),
            Err(error) => GString::from(error.as_str()),
        }
    }

    /// Explicit arena proof measurement; never runs during normal gameplay.
    #[func]
    fn benchmark_arena_collision(&self) -> VarDictionary {
        let mut error = VarDictionary::new();
        let Some(transform) = self.world.local_player_transform() else {
            error.set("error", "No local player for arena collision measurement");
            return error;
        };
        let Some(space) = self
            .base()
            .get_world_3d()
            .and_then(|world| world.get_direct_space_state())
        else {
            error.set("error", "No physics space for arena collision measurement");
            return error;
        };
        let feet = glam::Vec3::from_array(transform.origin.to_array());
        self.game_objects.benchmark_live_queries(&space, feet)
    }

    /// The calling thread's CPU time in milliseconds, or -1 where it cannot be read.
    #[func]
    fn thread_cpu_ms() -> f64 {
        thread_clock::thread_cpu_ms().unwrap_or(-1.0)
    }

    /// CPU time in milliseconds of the one thread of this process named `name` (set
    /// with `OS.set_thread_name` on that thread), or -1 when no single thread has that
    /// name. Read from the main thread: the render thread may not call into the extension.
    #[func]
    fn named_thread_cpu_ms(name: GString) -> f64 {
        thread_clock::named_thread_cpu_ms(&name.to_string()).unwrap_or(-1.0)
    }

    /// Main-thread time of the last `process`, in milliseconds.
    #[func]
    fn process_ms(&self) -> f64 {
        self.last_process_ms
    }

    /// Last GameClient step wall times; attachment gates cover the prior frame interval.
    #[func]
    fn frame_stats(&self) -> VarDictionary {
        let mut systems = VarDictionary::new();
        for (name, milliseconds) in &self.frame_system_ms {
            systems.set(*name, *milliseconds);
        }
        let mut nodes = VarDictionary::new();
        for (name, milliseconds) in &self.frame_node_ms {
            nodes.set(*name, *milliseconds);
        }
        let mut state = VarDictionary::new();
        state.set("client_process_ms", self.last_process_ms);
        state.set("systems_ms", &systems);
        state.set("nodes_ms", &nodes);
        state.set("attachment_gates_ms", self.attachment_gate_ms);
        let mut pipelines = VarDictionary::new();
        pipelines.set(
            "compiling_frames",
            self.slow_pipelines.compiling_frames as i64,
        );
        pipelines.set("compiling_ms", self.slow_pipelines.compiling_ms);
        pipelines.set("slow_frames", self.slow_pipelines.slow_frames as i64);
        state.set("pipeline_compilation_frames", &pipelines);
        state
    }

    #[func]
    fn fps_overlay_enabled(&self) -> bool {
        self.client_options.hud.show_fps_overlay != self.framerate_toggled
    }

    /// Offline fixture: float one scripted world text over `at` for pseudo-unit `unit`;
    /// `index` selects the event. Returns the live world-text count.
    #[func]
    fn preview_combat_text(&mut self, index: i64, unit: i64, at: Vector3) -> i64 {
        self.preview_float_text(
            index.clamp(0, i64::from(u32::MAX)) as u32,
            unit.max(0) as u64,
            at,
        )
    }

    /// Offline fixture: add one Retail self combat-text message by style index.
    #[func]
    fn preview_incoming_combat_text(&mut self, index: i64) -> i64 {
        self.preview_incoming_float_text(index.clamp(0, i64::from(u32::MAX)) as u32)
    }

    /// Offline fixture: hold every live world and self text at its current age.
    #[func]
    fn preview_combat_text_hold(&mut self, hold: bool) {
        self.preview_float_text_hold(hold);
    }

    /// Offline fixture: advance every live world text by `seconds`, as a frame would.
    #[func]
    fn preview_combat_text_advance(&mut self, seconds: f64) -> i64 {
        self.preview_float_text_advance(seconds.clamp(0.0, 10.0) as f32)
    }

    /// Offline fixture: microseconds one frame spends advancing all live world texts.
    #[func]
    fn preview_combat_text_cost(&mut self, iterations: i64) -> f64 {
        self.preview_float_text_cost(iterations.clamp(1, 100_000) as u32)
    }

    #[func]
    fn clear_physical_input(&mut self) {
        self.physical_input.clear();
    }

    /// Test hook for missing-asset handling: point `asset` ("cursor" or "target_ring")
    /// at texture `fdid`. The next frame loads it again.
    #[func]
    fn override_texture_fdid(&mut self, asset: GString, fdid: i64) -> GString {
        let Ok(fdid) = u32::try_from(fdid) else {
            return GString::from(format!("Texture FDID {fdid} out of range").as_str());
        };
        match asset.to_string().as_str() {
            "cursor" => self.merchant.override_cursor_fdid(fdid),
            "target_ring" => self.targeting.override_ring_fdid(fdid),
            other => return GString::from(format!("No texture override for {other}").as_str()),
        }
        GString::new()
    }

    #[func]
    fn set_server(&mut self, server: GString) {
        self.server_hostname = server.to_string();
    }

    #[func]
    fn connect_account(
        &mut self,
        server: GString,
        username: GString,
        password: GString,
        register: bool,
    ) -> GString {
        let connection = self
            .account
            .connect(
                &server.to_string(),
                &username.to_string(),
                &password.to_string(),
                register,
            )
            .map_err(FrameError::from)
            .and_then(|()| Ok(self.reset_world()?));
        match connection {
            Ok(()) => GString::new(),
            Err(error) => GString::from(error.to_string().as_str()),
        }
    }

    #[func]
    fn account_state(&self) -> VarDictionary {
        let local_transform = self.world.local_player_transform();
        let session = &self.account.session;
        let mut state = VarDictionary::new();
        state.set("screen", format!("{:?}", session.screen).as_str());
        state.set("ui_layout", self.ui_layout.name.as_str());
        state.set("ui_skin", format!("{:?}", self.ui_layout.skin).as_str());
        state.set(
            "talent_export_clipboard",
            self.spells.talent_export_clipboard.as_deref().unwrap_or(""),
        );
        state.set(
            "reconnect_phase",
            format!("{:?}", session.reconnect_phase).as_str(),
        );
        state.set("gameplay_input_allowed", session.gameplay_input_allowed());
        state.set("status", session.feedback.as_deref().unwrap_or(""));
        state.set("character_count", session.characters.len() as i64);
        state.set(
            "unit_count",
            self.replica
                .units()
                .filter(|unit| replicated::is_unit(*unit))
                .count() as i64,
        );
        state.set("world_attached", self.world.root().is_some());
        state.set("world_map_id", self.world_map_id.map_or(-1, i64::from));
        state.set(
            "pending_world_port",
            format!("{:?}", session.pending_world_port()).as_str(),
        );
        state.set(
            "zone_id",
            &self
                .current_zone_id()
                .map(|id| id.to_variant())
                .unwrap_or_default(),
        );
        state.set("terrain", &terrain::state::terrain_state(&self.terrain));
        state.set(
            "scene_light",
            &self
                .world
                .light()
                .map_or_else(Variant::nil, |light| light.scene_state().to_variant()),
        );
        let area_id = local_transform.and_then(|transform| {
            self.terrain
                .area_id_at(transform.origin.x, transform.origin.z)
        });
        state.set(
            "area_id",
            &area_id.map(|id| id.to_variant()).unwrap_or_default(),
        );
        let mut objects = VarDictionary::new();
        objects.set("spawned", self.world_objects.spawned_count() as i64);
        objects.set("pending", self.world_objects.pending_count() as i64);
        objects.set("failures", self.world_objects.failure_count() as i64);
        if let Some(transform) = local_transform {
            let tile = game_engine_core::terrain_height_data::bevy_to_tile_coords(
                transform.origin.x,
                transform.origin.z,
            );
            if let Some((done, total)) = self.world_objects.tile_progress(tile) {
                objects.set("tile_done", done as i64);
                objects.set("tile_total", total as i64);
            }
            if let Some(pending) = self.wmo_collision.tile_pending(tile) {
                objects.set("collision_pending", pending as i64);
            }
            let player =
                glam::Vec3::new(transform.origin.x, transform.origin.y, transform.origin.z);
            if let Some((done, total)) = self.world_objects.nearby_progress(player) {
                objects.set("nearby_done", done as i64);
                objects.set("nearby_total", total as i64);
            }
            if let Some(pending) = self.wmo_collision.nearby_pending(player) {
                objects.set("nearby_collision_pending", pending as i64);
            }
        }
        if let Some(particles) = self.world_objects.particle_state() {
            objects.set("particles", &particles);
        }
        state.set("world_objects", &objects);
        state.set("ground_detail", &self.ground_detail.state());
        state.set("horizon_tiles", self.horizon.shown_count() as i64);
        if let Some(particles) = self.world.particle_state() {
            state.set("unit_particles", &particles);
        }
        if let Some(particles) = self.game_objects.particle_state() {
            state.set("game_object_particles", &particles);
        }
        state.set(
            "unit_visuals_pending",
            &(self.world.visuals_pending() as i64).to_variant(),
        );
        state.set(
            "game_object_visuals_pending",
            &(self.game_objects.visuals_pending() as i64).to_variant(),
        );
        state.set(
            "local_player_position",
            &local_transform
                .map(|transform| transform.origin.to_variant())
                .unwrap_or_default(),
        );
        match serde_json::to_string(&self.battleground.view.snapshot) {
            Ok(snapshot) => state.set("pvp_snapshot_json", &snapshot.to_variant()),
            Err(error) => {
                godot_error!("Cannot serialize native PvP diagnostic snapshot: {error}");
            }
        }
        state.set("teleport_ground_waiting", self.teleport_ground.waiting());
        state.set(
            "local_player_epoch",
            &self
                .world
                .local_player_epoch()
                .map(|epoch| i64::from(epoch).to_variant())
                .unwrap_or_default(),
        );
        state.set(
            "local_server_epoch",
            &self
                .world
                .local_player_server_epoch()
                .map(|epoch| i64::from(epoch).to_variant())
                .unwrap_or_default(),
        );
        state.set(
            "local_server_position",
            &self
                .world
                .local_player_server_position()
                .map(|position| position.to_variant())
                .unwrap_or_default(),
        );
        state.set(
            "local_player_id",
            &self
                .world
                .local_player_id()
                .map(|id| (id as i64).to_variant())
                .unwrap_or_default(),
        );
        state.set(
            "local_player_facing",
            &self
                .world
                .local_player_facing()
                .map(|yaw| yaw.to_variant())
                .unwrap_or_default(),
        );
        state.set("camera_yaw", self.world_camera.yaw());
        state.set("camera_pitch", self.world_camera.pitch());
        state.set("camera_distance", self.world_camera.distance());
        state.set("local_player_swimming", self.player_movement.swimming);
        state.set(
            "local_server_speed",
            &self
                .world
                .local_player_id()
                .and_then(|id| {
                    self.replica
                        .unit(id)?
                        .get::<shared::components::MovementSpeed>()
                })
                .map(|speed| speed.0.to_variant())
                .unwrap_or_default(),
        );
        state.set(
            "local_player_health",
            &self
                .world
                .local_player_id()
                .and_then(|id| self.replica.unit(id)?.get::<shared::components::Health>())
                .map(|health| health.current.to_variant())
                .unwrap_or_default(),
        );
        state.set("reply_received", self.account.reply_received);
        state.set("assets_starting", self.asset_startup.is_some());
        state.set("connected", self.account.is_connected());
        state.set(
            "selected_character_id",
            &session
                .selected_character_id
                .map(|id| (id as i64).to_variant())
                .unwrap_or_default(),
        );
        state.set(
            "selected_character_name",
            session.selected_character_name.as_deref().unwrap_or(""),
        );
        state
    }

    /// The selected unit, its name, what the server echoes back, and the ring's owner.
    /// Plates on screen by unit id: name, alpha, occluded, anchor, fill fraction/colour.
    #[func]
    fn nameplate_state(&self) -> VarDictionary {
        self.nameplates_snapshot()
    }

    /// The nameplate rule inputs for unit `id` (enemy, distance, shown, ...).
    #[func]
    fn nameplate_rules(&mut self, id: i64) -> VarDictionary {
        self.nameplate_rule_state(id as u64)
            .unwrap_or_else(|error| {
                godot_error!("Nameplate rules: {error}");
                VarDictionary::new()
            })
    }

    #[func]
    fn target_state(&self) -> VarDictionary {
        self.targeting_snapshot()
    }

    /// BuffFrame/DebuffFrame buttons and TargetFrame aura icons: spell, texture, rect.
    #[func]
    fn aura_state(&self) -> VarDictionary {
        self.auras_snapshot()
    }

    /// The soft interact target, its icon and the icon's screen rect.
    #[func]
    fn soft_interact_state(&self) -> VarDictionary {
        self.soft_interact_snapshot()
    }

    /// The vendor session: open vendor, its items, buyback, bag items, money, cursor.
    #[func]
    fn merchant_state(&self) -> VarDictionary {
        self.merchant_snapshot()
    }

    /// The CharacterFrame: open, model preview slots and the paperdoll tooltip.
    #[func]
    fn character_frame_state(&self) -> VarDictionary {
        self.character_frame_snapshot()
    }

    /// Read-only Trading Post state; purchase/freeze requests come from native frame input.
    #[func]
    fn trading_post_state(&self) -> VarDictionary {
        self.trading_post_snapshot()
    }

    #[func]
    fn transmog_state(&self) -> VarDictionary {
        self.transmog_snapshot()
    }

    #[func]
    fn auction_state(&self) -> VarDictionary {
        self.auction_snapshot()
    }

    /// Read-only bank and guild bank state; requests only come from real frame input.
    #[func]
    fn bank_state(&self) -> VarDictionary {
        self.bank_snapshot()
    }

    /// Read-only mail state; requests only come from real mailbox/frame input.
    #[func]
    fn mail_state(&self) -> VarDictionary {
        self.mailbox_snapshot()
    }

    /// Read-only trade state; requests only come from real frame/bag/menu input.
    #[func]
    fn trade_state(&self) -> VarDictionary {
        self.trade_snapshot()
    }

    /// Spell visual kits started, kit models and missiles shown.
    #[func]
    fn spell_visuals_state(&self) -> VarDictionary {
        self.spell_visuals_snapshot()
    }

    /// Unit `id`'s node transform (world space), or nil.
    #[func]
    fn unit_transform(&self, id: i64) -> Variant {
        self.world
            .unit_node(id as u64)
            .map(|node| node.get_global_transform().to_variant())
            .unwrap_or_default()
    }

    /// The combat/spell clip layered over unit `id`'s locomotion, or -1.
    #[func]
    fn unit_action_id(&self, id: i64) -> i64 {
        self.world.unit_action_id(id as u64).map_or(-1, i64::from)
    }

    /// Unit `id`'s creature `display_id` (-1 without one), whether its `visual` is loaded,
    /// and its locomotion `animation` (-1 before one); empty for an unknown unit.
    #[func]
    fn unit_display(&self, id: i64) -> VarDictionary {
        let mut state = VarDictionary::new();
        if let Some((display_id, visual, animation)) = self.world.unit_display(id as u64) {
            state.set("display_id", display_id.map_or(-1, i64::from));
            state.set("visual", visual);
            state.set("animation", animation.map_or(-1, i64::from));
        }
        if let Some(rate) = self.world.unit_animation_rate(id as u64) {
            state.set("animation_rate", rate);
        }
        state
    }

    /// The shown `GameTooltip`: visibility, title, `left|right` lines, UI-unit rect and the
    /// comparison tooltips.
    #[func]
    fn tooltip_state(&self) -> VarDictionary {
        self.tooltip_snapshot()
    }

    /// Known spells, bar, cooldowns, sent casts, errors and spellbook entries.
    #[func]
    fn spells_state(&self) -> VarDictionary {
        self.spells_snapshot()
    }

    /// Actual received persistent-area geometry; no target or server-state mutation.
    #[func]
    fn ground_areas_state(&mut self) -> VarDictionary {
        self.ground_areas_snapshot()
    }

    /// Sample the same native LOS ray a cast uses; server visibility remains final.
    #[func]
    fn target_visibility_state(&mut self, target: i64) -> VarDictionary {
        let mut state = VarDictionary::new();
        state.set("target", target);
        if target <= 0 {
            state.set("error", "Visibility requires a positive target entity");
            return state;
        }
        match self.cast_witness(Some(target as u64)) {
            Ok(ray) => state.set("visible", ray.is_some()),
            Err(error) => state.set("error", error),
        }
        state
    }

    /// Read native usability and cast metadata without selecting or casting at the unit.
    #[func]
    fn spell_priority_state(&self, target: i64, spells: PackedInt32Array) -> VarDictionary {
        self.spell_priority_snapshot(target, spells.as_slice())
    }

    #[func]
    fn cooldown_viewer_state(&self) -> VarDictionary {
        self.cooldown_viewer_snapshot()
    }

    #[func]
    fn assisted_combat_state(&self) -> VarDictionary {
        self.assisted_snapshot()
    }

    /// Read-only Toy Box and persisted toy-slot state for live process fixtures.
    #[func]
    fn toybox_state(&self) -> VarDictionary {
        self.toybox_snapshot()
    }

    #[func]
    fn combat_stable_state(&self) -> VarDictionary {
        self.combat_stable_snapshot()
    }

    #[func]
    fn stable_gui_input(&mut self, event: Gd<godot::classes::InputEvent>, slot: i64) {
        self.stable_gui_event(event, slot);
    }

    /// The pet bar: pet, command/react states, buttons, checked states, Move To targeting
    /// and the `PetAction`s sent.
    #[func]
    fn pet_bar_state(&self) -> VarDictionary {
        self.pet_bar_snapshot()
    }

    /// `SetSpecialization(spec_id)` as the talent frame's spec choice sends it, for
    /// fixtures that need a spec (a level-10 character without one gets the server's
    /// default). An empty string once sent, else the error.
    #[func]
    fn set_specialization(&mut self, spec_id: i64) -> GString {
        let sent = u32::try_from(spec_id)
            .map_err(|_| format!("Bad spec {spec_id}"))
            .and_then(|id| {
                self.account
                    .send_set_specialization(id)
                    .map_err(|error| error.to_string())
            });
        GString::from(sent.err().unwrap_or_default().as_str())
    }

    /// Use spell `spell_id` as its action button does (`UseAction` → `CastSpellByID`, or a
    /// dismount for the mount being ridden), for fixtures casting a spell not on the bar.
    /// An empty string once sent, else the error.
    #[func]
    fn use_spell(&mut self, spell_id: i64) -> GString {
        let sent = u32::try_from(spell_id)
            .map_err(|_| format!("Bad spell {spell_id}"))
            .and_then(|id| self.cast_spell(id).map_err(|error| error.to_string()));
        GString::from(sent.err().unwrap_or_default().as_str())
    }

    /// The shown fill of mirror timer `timer`'s bar, or nil while it is not running.
    #[func]
    fn mirror_timer_fraction(&self, timer: i64) -> Variant {
        mirror_timers::mirror_timer_kind(timer)
            .ok()
            .and_then(|kind| self.mirror_fraction(kind))
            .map(|fraction| fraction.to_variant())
            .unwrap_or_default()
    }

    /// Terrain water surface at world X/Z, or nil where none is loaded.
    #[func]
    fn water_surface_at(&self, x: f32, z: f32) -> Variant {
        self.terrain
            .water_surface_at(x, z)
            .map(|height| height.to_variant())
            .unwrap_or_default()
    }

    /// Authored terrain surface at world X/Z, or nil when no loaded grid covers the point.
    #[func]
    fn terrain_height_at(&self, x: f32, z: f32) -> Variant {
        self.terrain
            .height_at(x, z)
            .map(|height| height.to_variant())
            .unwrap_or_default()
    }

    /// Automation: orbit the world camera at `yaw`/`pitch` (radians) and `distance` yards.
    #[func]
    fn set_camera_orbit(&mut self, yaw: f32, pitch: f32, distance: f32) {
        self.world_camera.set_orbit(yaw, pitch, distance);
    }

    /// Automation: the time of day (0..2880 half-minutes) the world light samples, from now
    /// on instead of the server's game time.
    #[func]
    fn set_world_minutes(&mut self, minutes: f32) {
        self.world_minutes = minutes.rem_euclid(2880.0);
        self.world_minutes_fixed = true;
    }

    /// The time of day (0..2880 half-minutes) the world light samples.
    #[func]
    fn world_minutes(&self) -> f32 {
        self.world_minutes
    }

    #[func]
    fn load_model_scene(&mut self, path: GString) -> VarDictionary {
        let mut result = VarDictionary::new();
        match self.import_model_scene(&path) {
            Ok((bounds, missing_textures)) => {
                result.set("bounds", bounds);
                result.set("missing_texture_fdids", &missing_textures);
            }
            Err(error) => result.set("error", error.as_str()),
        }
        result
    }
}

impl GameClient {
    /// `TOGGLEFPS` (`Bindings_Standard.xml`): `FramerateFrame:Toggle()` shows or hides
    /// the framerate in the world; it is hidden until toggled (`FramerateFrame.xml`
    /// `hidden="true"`) unless the HUD option shows it.
    fn update_framerate_toggle(&mut self) {
        if self.account.session.screen != SessionScreen::InWorld
            || self.game_menu_ui.is_some()
            || !self.account.session.gameplay_input_allowed()
        {
            return;
        }
        let input = self.physical_input.gameplay_state(self.keyboard_free());
        if self
            .client_options
            .bindings
            .is_just_pressed(InputAction::ToggleFramerate, &input)
        {
            self.framerate_toggled = !self.framerate_toggled;
        }
    }

    /// Startup, then popup keys, chat and binding capture preserve input precedence.
    fn dispatch_priority_input(&mut self, event: &Gd<godot::classes::InputEvent>) -> bool {
        // Asset-using actions must not race the startup worker's CASC locks.
        if self.asset_startup.is_some() {
            return true;
        }
        if self.static_popup_key(event) {
            self.mark_viewport_input_handled();
            return true;
        }
        let trading_key_used = self.trading_post_key(event).unwrap_or_else(|error| {
            self.handle_frame_error("Trading Post keyboard", error.into());
            true
        });
        if trading_key_used {
            self.mark_viewport_input_handled();
            return true;
        }
        if self.housing_storage_menu_input(event) {
            self.mark_viewport_input_handled();
            return true;
        }
        let housing_key_used = self.housing_key_input(event).unwrap_or_else(|error| {
            self.handle_frame_error("House editor key", error.into());
            true
        });
        if housing_key_used {
            self.mark_viewport_input_handled();
            return true;
        }
        let edit_used = self.hud_edit_key(event).unwrap_or_else(|error| {
            self.handle_frame_error("HUD edit key", error.into());
            true
        });
        if edit_used {
            self.mark_viewport_input_handled();
            return true;
        }
        let chat_used = self.chat_edit_key(event).unwrap_or_else(|error| {
            self.handle_frame_error("Chat key", error.into());
            true
        }) || self.chat_wheel(event);
        if chat_used {
            self.mark_viewport_input_handled();
            return true;
        }
        let launcher_used = self.launcher_input(event).unwrap_or_else(|error| {
            self.handle_frame_error("Launcher input", error);
            true
        });
        if launcher_used {
            self.mark_viewport_input_handled();
            return true;
        }
        if self.capture_game_menu_binding(event) || self.queue_creation_escape(event) {
            self.mark_viewport_input_handled();
            return true;
        }
        false
    }

    fn mark_viewport_input_handled(&mut self) {
        if let Some(mut viewport) = self.base().get_viewport() {
            viewport.set_input_as_handled();
        }
    }

    /// Report a failed frame step. A session failure stops the account and returns true;
    /// a client failure is reported once and the session continues.
    fn handle_frame_error(&mut self, step: &str, error: FrameError) -> bool {
        let error = match error {
            FrameError::Client(error) => {
                frame_error::report_once(&format!("{step}: {error}"));
                return false;
            }
            FrameError::Session(error) => error.0,
        };
        self.account.session.feedback_is_informational = false;
        self.account.session.feedback = Some(error.clone());
        godot_error!("Account session failed in {step}: {error}");
        let feedback = if self.account.session.saved_token_startup().is_some() {
            self.account.session.fail_saved_token_startup(error);
            self.sync_character_select_startup(0.0)
        } else {
            self.update_login_status(&error, false, false)
        };
        if let Err(ui_error) = feedback {
            godot_error!("Login feedback failed: {ui_error}");
        }
        if let Err(stop_error) = self.account.stop() {
            godot_error!("Account shutdown failed: {stop_error}");
        }
        true
    }

    fn effective_ui_scale(&self) -> f32 {
        self.effective_ui_scale_for_screen(self.account.session.screen == SessionScreen::InWorld)
    }

    pub(crate) fn effective_world_ui_scale(&self) -> f32 {
        self.effective_ui_scale_for_screen(true)
    }

    fn effective_ui_scale_for_screen(&self, in_world: bool) -> f32 {
        let viewport = self
            .base()
            .get_viewport()
            .map(|viewport| viewport.get_visible_rect().size)
            .unwrap_or_default();
        ui_scale::effective_ui_scale(
            [viewport.x, viewport.y],
            self.client_options.graphics.ui_scale,
            in_world,
        )
    }

    fn for_each_registry_ui(
        &mut self,
        mut visit: impl FnMut(&mut Gd<ui::RegistryUi>) -> Result<(), String>,
    ) -> Result<(), String> {
        if let Some(startup) = &mut self.character_select_startup_ui {
            visit(&mut startup.ui)?;
        }
        for ui in [
            &mut self.login_ui,
            &mut self.character_ui,
            &mut self.create_ui,
            &mut self.loading_ui,
            &mut self.errors_ui,
            &mut self.mirror_timer_ui,
            &mut self.survival_hud.ui,
            &mut self.survival_health.ui,
            &mut self.survival_bases.build_ui,
            &mut self.talking_head.ui,
            &mut self.chat.ui,
            &mut self.game_menu_ui,
            &mut self.launcher.ui,
            &mut self.world_map.ui,
            &mut self.toybox.ui,
            &mut self.housing.ui,
        ]
        .into_iter()
        .flatten()
        {
            visit(ui)?;
        }
        if let Some(ui) = &mut self.bags.ui {
            visit(ui)?;
        }
        if let Some(ui) = &mut self.bags.cursor.ui {
            visit(ui)?;
        }
        self.tooltips.visit_uis(&mut visit)?;
        self.merchant.visit_uis(&mut visit)?;
        self.character_frame.visit_uis(&mut visit)?;
        self.friends_frame.visit_uis(&mut visit)?;
        self.calendar.visit_uis(&mut visit)?;
        if let Some(ui) = &mut self.mailbox.ui {
            visit(ui)?;
        }
        if let Some(ui) = &mut self.trade.ui {
            visit(ui)?;
        }
        self.banks.visit_uis(&mut visit)?;
        self.combat_stable.visit_uis(&mut visit)?;
        self.guild_ranks.visit_uis(&mut visit)?;
        self.guild_charters.visit_uis(&mut visit)?;
        self.guild_tabards.visit_uis(&mut visit)?;
        self.professions.visit_uis(&mut visit)?;
        self.pet_journal.visit_uis(&mut visit)?;
        self.mount_journal.visit_uis(&mut visit)?;
        self.adventure_guide.visit_uis(&mut visit)?;
        self.trading_post.visit_uis(&mut visit)?;
        self.battleground.visit_uis(&mut visit)?;
        self.follower_dungeons.visit_uis(&mut visit)?;
        self.wild_pet_battle.visit_uis(&mut visit)?;
        self.trainer.visit_uis(&mut visit)?;
        self.transmog.visit_uis(&mut visit)?;
        self.achievements.visit_uis(&mut visit)?;
        self.recipe_alerts.visit_uis(&mut visit)?;
        self.raid_info.visit_uis(&mut visit)?;
        self.loot.visit_uis(&mut visit)?;
        if let Some(ui) = &mut self.auction.ui {
            visit(ui)?;
        }
        self.spells.visit_uis(&mut visit)?;
        self.pet_bar.visit_uis(&mut visit)?;
        self.targeting.visit_uis(&mut visit)?;
        if let Some(ui) = &mut self.encounter.timeline_ui {
            visit(ui)?;
        }
        if let Some(ui) = &mut self.encounter.ui {
            visit(ui)?;
        }
        self.minimap.visit_uis(&mut visit)?;
        self.objective_tracker.visit_uis(&mut visit)?;
        self.challenge_ui.visit_uis(&mut visit)?;
        self.quests.visit_uis(&mut visit)?;
        self.auras.visit_uis(&mut visit)?;
        self.damage_meter.visit_uis(&mut visit)?;
        self.xp_bar.visit_uis(&mut visit)?;
        if let Some(ui) = self.reputation_bar.as_mut() {
            visit(ui)?;
        }
        self.group_frames.visit_uis(&mut visit)?;
        self.survival_npcs.visit_uis(&mut visit)?;
        self.entrance_bar.visit_uis(&mut visit)
    }

    fn sync_registry_ui_scale(&mut self) -> Result<(), String> {
        // Keep the hidden talent page at world scale during Loading; changing it to
        // the glue-screen scale and back would rebuild the full tree twice.
        let scale = self.effective_ui_scale();
        let prewarm_scale = self.effective_world_ui_scale();
        self.for_each_registry_ui(|ui| {
            let scale = if ui.get_name() == "SpellBookPrewarmUI" {
                prewarm_scale
            } else {
                scale
            };
            ui.bind_mut().set_ui_scale(scale)
        })
    }

    fn connect_focus_reset(&mut self) -> Result<(), String> {
        let mut window = self.base().get_window().ok_or("Client has no window")?;
        let callback = self.to_gd().callable("clear_physical_input");
        // Deliver outside the active gdext borrow; unrelated scene notifications
        // must not re-enter GameClient while it attaches or updates child nodes.
        let error = window.connect_flags(
            "focus_exited",
            &callback,
            godot::classes::object::ConnectFlags::DEFERRED,
        );
        if error != godot::global::Error::OK {
            return Err(format!("Connect window focus reset: {error:?}"));
        }
        Ok(())
    }

    fn poll_ui_actions(&mut self) -> Result<(), FrameError> {
        if self.account.session.saved_token_startup().is_some() {
            return self.poll_character_select_startup_actions();
        }
        if self.game_menu_ui.is_some() {
            return Ok(self.poll_game_menu_actions()?);
        }
        match self.account.session.screen {
            SessionScreen::Login => self.poll_login_actions(),
            SessionScreen::CharacterSelect => self.poll_character_actions(),
            SessionScreen::CharacterCreate => self.poll_create_actions(),
            _ => Ok(()),
        }
    }

    fn poll_character_actions(&mut self) -> Result<(), FrameError> {
        let Some(ui) = self.character_ui.as_mut() else {
            return Ok(());
        };
        let error = ui.bind_mut().sync_input();
        if !error.is_empty() {
            return Err(error.to_string().into());
        }
        let typed = ui.bind_mut().frame_text(DELETE_CONFIRM_INPUT.0.into());
        let action = ui.bind_mut().pop_action().to_string();
        self.update_delete_typed_text(&typed.to_string())?;
        let Some(parsed) = CharSelectAction::parse(&action) else {
            if action.is_empty() {
                return Ok(());
            }
            return Err(format!("Character action not yet converted: {action}").into());
        };
        match parsed {
            CharSelectAction::SelectChar(index) => Ok(self.select_character(Some(index))?),
            CharSelectAction::EnterWorld => Ok(self.account.send_enter_world()?),
            CharSelectAction::CreateToggle => {
                self.account.session.screen = SessionScreen::CharacterCreate;
                Ok(self.show_account_screen(SessionScreen::CharacterCreate)?)
            }
            CharSelectAction::DeleteChar => Ok(self.open_delete_confirmation()?),
            CharSelectAction::ConfirmDeleteChar => self.confirm_delete_character(),
            CharSelectAction::CancelDeleteChar => {
                self.delete_confirmation.clear();
                Ok(self.sync_delete_confirmation()?)
            }
            CharSelectAction::Back => self.logout_account(),
            CharSelectAction::Menu => Ok(self.open_game_menu()?),
            CharSelectAction::OpenRealms | CharSelectAction::CloseRealms => {
                Err("Realm list actions must remain local to the character UI".into())
            }
            CharSelectAction::CampsiteToggle => {
                self.campsite.panel_visible = !self.campsite.panel_visible;
                Ok(self.sync_campsite_state()?)
            }
            CharSelectAction::CampsitePage(page) => {
                self.campsite.page = page;
                Ok(self.sync_campsite_state()?)
            }
            CharSelectAction::SelectCampsite(id) => {
                self.character_preview.select_scene(id);
                self.campsite.selected_id = Some(id);
                self.campsite.panel_visible = false;
                Ok(self.sync_campsite_state()?)
            }
            CharSelectAction::GameModeToggle => Ok(self.toggle_game_mode_drawer()?),
            CharSelectAction::SelectGameMode(id) => Ok(self.select_game_mode(id)?),
        }
    }

    /// Original character-select keys: Up/Down navigate, Enter enters or confirms deletion,
    /// Escape closes the game mode drawer or cancels a pending deletion.
    fn handle_character_select_key(&mut self, key: godot::global::Key) -> Result<(), FrameError> {
        use godot::global::Key;
        if let Some(ui) = self.character_ui.as_mut() {
            let mut ui = ui.bind_mut();
            if ui.realm_list_open() {
                if matches!(key, Key::ESCAPE | Key::ENTER | Key::KP_ENTER) {
                    ui.close_realm_list()?;
                }
                return Ok(());
            }
        }
        let deleting = self.delete_confirmation.target.is_some();
        match key {
            Key::ESCAPE if self.game_modes.drawer_open => Ok(self.close_game_mode_drawer()?),
            Key::ESCAPE if deleting => {
                self.delete_confirmation.clear();
                Ok(self.sync_delete_confirmation()?)
            }
            Key::ENTER | Key::KP_ENTER if deleting => self.confirm_delete_character(),
            _ if deleting => Ok(()),
            Key::UP | Key::DOWN => {
                let session = &self.account.session;
                let next = step_selection(
                    session.selected_index,
                    session.characters.len(),
                    key == Key::DOWN,
                );
                Ok(self.select_character(next)?)
            }
            Key::ENTER | Key::KP_ENTER if self.account.session.selected_index.is_some() => {
                Ok(self.account.send_enter_world()?)
            }
            _ => Ok(()),
        }
    }

    fn select_character(&mut self, index: Option<usize>) -> Result<(), String> {
        self.account.session.selected_index = index;
        self.sync_character_select_state()
    }

    fn load_character_select_state(
        &mut self,
    ) -> Result<game_engine_ui_model::char_select_component::CharSelectState, String> {
        let names = self
            .roster_names
            .get_or_insert_with(|| {
                game_engine_ui_model::char_select_data::CharSelectNames::load(&self.data_root)
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let session = &self.account.session;
        let mode = if session.game_modes.current
            == game_engine_ui_model::game_mode_select::GAME_MODE_SURVIVAL
        {
            RosterMode::Survival {
                survivors: &session.game_modes.survivors,
                prestige: &session.game_modes.prestige,
            }
        } else {
            RosterMode::Standard
        };
        char_select_state_for_mode(&session.characters, session.selected_index, names, mode)
    }

    fn sync_character_select_state(&mut self) -> Result<(), String> {
        let state = self.load_character_select_state()?;
        match self.character_ui.as_mut() {
            Some(ui) => ui.bind_mut().set_state(state),
            None => Ok(()),
        }
    }

    fn sync_campsite_state(&mut self) -> Result<(), String> {
        match self.character_ui.as_mut() {
            Some(ui) => ui.bind_mut().set_state(self.campsite.clone()),
            None => Ok(()),
        }
    }

    fn open_delete_confirmation(&mut self) -> Result<(), String> {
        let session = &self.account.session;
        let Some(character) = session
            .selected_index
            .and_then(|index| session.characters.get(index))
        else {
            return Ok(());
        };
        self.delete_confirmation.open(DeleteCharacterTarget {
            character_id: character.character_id,
            name: character.name.clone(),
        });
        self.sync_delete_confirmation()?;
        match self.character_ui.as_mut() {
            Some(ui) => ui.bind_mut().focus_frame_named(DELETE_CONFIRM_INPUT.0),
            None => Ok(()),
        }
    }

    fn confirm_delete_character(&mut self) -> Result<(), FrameError> {
        if !self.delete_confirmation.ready() {
            return Ok(());
        }
        let Some(target) = self.delete_confirmation.target.take() else {
            return Ok(());
        };
        self.account.send_delete_character(target.character_id)?;
        self.delete_confirmation.clear();
        Ok(self.sync_delete_confirmation()?)
    }

    /// Original confirmation input is upper-cased as it is typed.
    fn update_delete_typed_text(&mut self, typed: &str) -> Result<(), String> {
        let typed = typed.to_ascii_uppercase();
        if self.delete_confirmation.target.is_none() || self.delete_confirmation.typed_text == typed
        {
            return Ok(());
        }
        self.delete_confirmation.typed_text = typed;
        self.sync_delete_confirmation()
    }

    fn tick_delete_confirmation(&mut self, delta: f32) -> Result<(), String> {
        if self.delete_confirmation.target.is_none() {
            return Ok(());
        }
        self.delete_confirmation.tick(delta);
        self.sync_delete_confirmation()
    }

    fn sync_delete_confirmation(&mut self) -> Result<(), String> {
        let state = self.delete_confirmation.ui_state();
        match self.character_ui.as_mut() {
            Some(ui) => ui.bind_mut().set_state(state),
            None => Ok(()),
        }
    }

    /// Retail's CharacterCreate frame and focused name edit box both call NavBack.
    /// Route before GUI input so the native LineEdit cannot consume Escape first.
    fn queue_creation_escape(&mut self, event: &Gd<godot::classes::InputEvent>) -> bool {
        if self.account.session.screen != SessionScreen::CharacterCreate {
            return false;
        }
        let Ok(key) = event.clone().try_cast::<godot::classes::InputEventKey>() else {
            return false;
        };
        if key.get_keycode() != godot::global::Key::ESCAPE {
            return false;
        }
        if key.is_pressed()
            && !key.is_echo()
            && let Some(ui) = self.create_ui.as_mut()
        {
            ui.bind_mut()
                .queue_button_action(game_engine_ui_model::char_create_component::BACK_BUTTON.0);
        }
        true
    }

    fn poll_create_actions(&mut self) -> Result<(), FrameError> {
        let Some(ui) = self.create_ui.as_mut() else {
            return Ok(());
        };
        let error = ui.bind_mut().sync_input();
        if !error.is_empty() {
            return Err(error.to_string().into());
        }
        let name = ui
            .bind_mut()
            .frame_text(CREATE_NAME_INPUT.0.into())
            .to_string();
        let action = ui.bind_mut().pop_action().to_string();
        let (Some(state), Some(db)) = (self.creation.as_mut(), self.creation_catalog.as_ref())
        else {
            return Ok(());
        };
        // Original: the name draft follows the edit box while it exists (Customize mode).
        if state.mode == CharCreateMode::Customize {
            state.name = name;
        }
        let Some(action) = CharCreateAction::parse(&action) else {
            return Ok(self.sync_creation_ui()?);
        };
        let names = self
            .name_catalog
            .as_ref()
            .map_or(Err("Authored random names are unavailable"), |names| {
                names.as_ref().map_err(String::as_str)
            });
        let draft = state.name.clone();
        let effects = char_create::reduce(
            state,
            action,
            db,
            names,
            &draft,
            char_create::fresh_random_seed(),
        );
        for effect in effects {
            self.apply_creation_effect(effect)?;
        }
        Ok(self.sync_creation_ui()?)
    }

    fn apply_creation_effect(
        &mut self,
        effect: char_create::CharCreateEffect,
    ) -> Result<(), FrameError> {
        use char_create::CharCreateEffect;
        match effect {
            CharCreateEffect::ExitToCharSelect => {
                self.creation = None;
                self.account.session.screen = SessionScreen::CharacterSelect;
                Ok(self.show_account_screen(SessionScreen::CharacterSelect)?)
            }
            // The edit box shows `CharCreateState::name` through the next UI state.
            CharCreateEffect::SetNameText(name) => {
                if let Some(state) = self.creation.as_mut() {
                    state.name = name;
                }
                Ok(())
            }
            CharCreateEffect::SendCreate(request) => {
                Ok(self.account.send_create_character(request)?)
            }
            CharCreateEffect::SendSurvivalCreate(request) => {
                Ok(self.account.send_survival_create_character(request)?)
            }
            CharCreateEffect::FocusNameInput => match self.create_ui.as_mut() {
                Some(ui) if ui.bind().has_frame(CREATE_NAME_INPUT.0) => {
                    Ok(ui.bind_mut().focus_frame_named(CREATE_NAME_INPUT.0)?)
                }
                _ => Ok(()),
            },
        }
    }

    /// Enter creation with the original default Human Warrior and a random appearance.
    fn start_creation(&mut self) -> Result<(), String> {
        if self.creation_catalog.is_none() {
            self.creation_catalog = Some(
                game_engine_core::npc_appearance_assets::load_customization_db(&self.data_root)?,
            );
        }
        if self.name_catalog.is_none() {
            let names = char_create::NameCatalog::load(&self.data_root);
            if let Err(error) = &names {
                godot_error!("Random name control unavailable: {error}");
            }
            self.name_catalog = Some(names);
        }
        let db = self
            .creation_catalog
            .as_ref()
            .expect("loaded customization catalog");
        let mut creation = char_create::initial_state(None, db);
        // The selected game mode decides what the character is created for.
        if self.game_modes.current == game_engine_ui_model::game_mode_select::GAME_MODE_SURVIVAL {
            char_create::begin_survival(&mut creation, db);
        }
        self.creation = Some(creation);
        self.sync_creation_ui()
    }

    fn sync_creation_ui(&mut self) -> Result<(), String> {
        let (Some(state), Some(db), Some(ui)) = (
            self.creation.as_mut(),
            self.creation_catalog.as_ref(),
            self.create_ui.as_mut(),
        ) else {
            return Ok(());
        };
        let names = self
            .name_catalog
            .as_ref()
            .map_or(Err("Authored random names are unavailable"), |names| {
                names.as_ref().map_err(String::as_str)
            });
        let focused = state.mode == CharCreateMode::Customize
            && ui.bind().is_frame_focused(CREATE_NAME_INPUT.0);
        let size = ui
            .get_viewport()
            .ok_or("Character creation UI has no viewport")?
            .get_visible_rect()
            .size;
        let ui_state =
            char_create::ui_state(state, db, names, focused, (size.x as u32, size.y as u32));
        if state.mode == CharCreateMode::Customize {
            // The preview follows the tab the UI actually selects, including its first valid tab.
            state.selected_category = ui_state.selected_category;
        }
        ui.bind_mut().set_state(ui_state)
    }

    fn receive_creation_result(
        &mut self,
        success: bool,
        error: Option<String>,
    ) -> Result<(), FrameError> {
        let Some(state) = self.creation.as_mut() else {
            return Ok(());
        };
        match char_create::receive_create_result(state, success, error) {
            Some(effect) => self.apply_creation_effect(effect),
            None => Ok(self.sync_creation_ui()?),
        }
    }

    fn poll_login_actions(&mut self) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::Login {
            return Ok(());
        }
        let Some(login) = self.login_ui.as_mut() else {
            return Ok(());
        };
        let error = login.bind_mut().sync_input();
        if !error.is_empty() {
            return Err(error.to_string().into());
        }
        let action = login.bind_mut().pop_action().to_string();
        match action.as_str() {
            "" => Ok(()),
            "create_account" => {
                if !login.bind().login_submission_pending() {
                    login
                        .bind_mut()
                        .toggle_registration(&self.server_hostname)?;
                }
                Ok(())
            }
            "connect" => self.submit_login_form(),
            "reconnect" => {
                self.account.connect(&self.server_hostname, "", "", false)?;
                self.reset_world()?;
                Ok(self.update_login_status("Connecting...", true, true)?)
            }
            "exit" => {
                self.base().get_tree().quit();
                Ok(())
            }
            other => Err(format!("Login action not yet converted: {other}").into()),
        }
    }

    fn submit_login_form(&mut self) -> Result<(), FrameError> {
        let login = self
            .login_ui
            .as_ref()
            .ok_or("Login UI is not initialized")?;
        if login.bind().login_submission_pending() {
            return Ok(());
        }
        let credentials = login.bind().credentials();
        let register = login.bind().registration_mode();
        let username = credential_field(&credentials, "username")?;
        let password = credential_field(&credentials, "password")?;
        if let Err(error) = game_engine_session::validate_registration(&username, &password) {
            return Ok(self.update_login_status(error, false, false)?);
        }
        if let Err(error) =
            self.account
                .connect(&self.server_hostname, &username, &password, register)
        {
            return Ok(self.update_login_status(&error.to_string(), false, false)?);
        }
        self.reset_world()?;
        let status = if register {
            "Submitting registration..."
        } else {
            "Connecting..."
        };
        Ok(self.update_login_status(status, true, true)?)
    }

    fn advance_login_fade(&mut self, delta: f32) -> Result<(), String> {
        match self.login_ui.as_mut() {
            Some(login) => login.bind_mut().advance_login_fade(delta),
            None => Ok(()),
        }
    }

    fn show_session_feedback(&mut self) -> Result<(), String> {
        let status = self.account.session.feedback.clone().unwrap_or_default();
        let reconnecting_in_world = self.account.session.screen == SessionScreen::InWorld
            && self.account.session.reconnect_phase
                != game_engine_session::ReconnectPhase::Inactive;
        if reconnecting_in_world && !status.is_empty() {
            self.show_disconnected_popup(&status);
            return Ok(());
        }
        self.hide_disconnected_popup();
        self.update_login_status(
            &status,
            false,
            self.account.session.feedback_is_informational,
        )
    }

    fn update_login_status(
        &mut self,
        status: &str,
        connecting: bool,
        informational: bool,
    ) -> Result<(), String> {
        let Some(login) = self.login_ui.as_mut() else {
            return Ok(());
        };
        let mut login = login.bind_mut();
        let error = login.set_connecting(connecting);
        if !error.is_empty() {
            return Err(error.to_string());
        }
        login.set_login_feedback(status, informational)
    }

    pub(crate) fn automation_game_state(&self) -> game_engine_network::game_state_enum::GameState {
        use game_engine_network::game_state_enum::GameState;
        if self.account.login_reply_pending()
            || self.account.session.saved_token_startup()
                == Some(game_engine_session::SavedTokenStartup::Connecting)
        {
            return GameState::Connecting;
        }
        if self.account.session.saved_token_startup().is_some() {
            return GameState::Loading;
        }
        match self.account.session.screen {
            SessionScreen::Login => GameState::Login,
            SessionScreen::CharacterSelect if self.character_scene_waiting() => GameState::Loading,
            SessionScreen::CharacterSelect => GameState::CharSelect,
            SessionScreen::CharacterCreate => GameState::CharCreate,
            SessionScreen::Loading => GameState::Loading,
            SessionScreen::InWorld => GameState::InWorld,
            SessionScreen::GameMenu => GameState::GameMenu,
        }
    }

    fn poll_native_ipc(&mut self) {
        let Some(mut service) = self.ipc.take() else {
            return;
        };
        let client = self.to_gd().upcast();
        match service.poll(&client, &mut |request, reply| {
            self.client_request(request, reply)
        }) {
            Ok(()) => self.ipc = Some(service),
            Err(error) => {
                godot_error!("Client IPC stopped: {error}");
            }
        }
    }

    /// Transform of the viewport's current camera: the offline preview's own Camera3D when
    /// no world camera exists.
    fn viewport_camera_transform(&self) -> Option<Transform3D> {
        self.base()
            .get_viewport()?
            .get_camera_3d()
            .map(|camera| camera.get_global_transform())
    }

    /// A failure handling one event is reported and the next event still applies;
    /// only a transport or protocol failure ends the poll.
    /// One frame of client steps (`process`, which times it).
    fn run_frame(&mut self, delta: f64) {
        self.frame_id = self.frame_id.wrapping_add(1);
        if !self.poll_asset_startup() {
            if let Err(error) = shader_warmup::compile_next() {
                self.handle_frame_error("Shader compilation", error.into());
            }
            self.receive_account_during_startup();
            self.physical_input.finish_frame();
            return;
        }
        if self.presenting_initial_glue() {
            self.physical_input.finish_frame();
            return;
        }
        type Step = fn(&mut GameClient, f32) -> Result<(), FrameError>;
        // Each step runs even when an earlier one failed; only a session failure ends
        // the frame (docs/specs/godot-conversion.md, "Frame failure policy").
        let steps: &[(&str, Step)] = &[
            ("UI scale", |c, _| Ok(c.sync_registry_ui_scale()?)),
            ("UI click sounds", |c, _| Ok(c.play_ui_clicks()?)),
            ("UI actions", |c, _| c.poll_ui_actions()),
            ("Skybox debug options", |c, _| {
                Ok(c.update_skybox_debug_options()?)
            }),
            ("Account", |c, _| c.poll_account()),
            ("Control", |c, _| {
                c.world.set_controlled_unit(c.account.controlled_unit);
                Ok(())
            }),
            ("Shader compilation", |c, _| Ok(c.compile_used_shaders()?)),
            ("Item data", |c, _| {
                c.receive_item_catalog();
                Ok(())
            }),
            ("Sound data", |c, _| Ok(c.apply_loaded_sound()?)),
            ("Unit visuals", |c, _| {
                c.world.attach_loaded_visuals(&c.replica);
                Ok(())
            }),
            ("Game object visuals", |c, _| {
                let mut parent = c.to_gd().upcast::<Node3D>();
                let errors = c.game_objects.attach_loaded_visuals(&mut parent);
                if errors.is_empty() {
                    Ok(())
                } else {
                    Err(errors.join("; ").into())
                }
            }),
            ("Logout", |c, d| Ok(c.update_logout(f64::from(d))?)),
            ("Character preview", |c, d| {
                Ok(c.update_character_preview(d)?)
            }),
            ("Creation scene", |c, d| Ok(c.update_creation_scene(d)?)),
            ("Transport motion", |c, d| Ok(c.update_transport_motion(d)?)),
            // Before the camera reads the wheel: it turns a structure being placed.
            ("Survival build input", |c, _| {
                c.update_survival_build_input();
                Ok(())
            }),
            ("Player input", |c, d| Ok(c.update_player_input(d)?)),
            ("Pet bar", |c, d| c.update_pet_bar(d)),
            ("Ground spell reticle", |c, _| {
                c.update_ground_spell_reticle()
            }),
            ("Cast bars", |c, d| c.update_cast_bars(d)),
            ("Targeting", |c, _| c.update_targeting()),
            ("Spells", |c, d| c.update_spells(d)),
            ("Professions", |c, _| c.update_professions()),
            ("Pet Journal", |c, _| c.update_pet_journal()),
            ("Mount Journal", |c, _| c.update_mount_journal()),
            ("Adventure Guide", |c, _| c.update_adventure_guide()),
            ("Trading Post", |c, _| c.update_trading_post()),
            ("Battleground", |c, _| c.update_battleground()),
            ("Follower Dungeons", |c, _| c.update_follower_dungeons()),
            ("Wild Pet Battle", |c, d| c.update_wild_pet_battle(d)),
            ("Trainer", |c, _| c.update_trainer()),
            ("Transmog", |c, _| c.update_transmog()),
            ("Auras", |c, _| c.update_auras()),
            ("Launcher", |c, _| c.update_launcher()),
            ("Character frame", |c, _| c.update_character_frame()),
            ("Friends frame", |c, _| c.update_friends_frame()),
            ("Framerate toggle", |c, _| {
                c.update_framerate_toggle();
                Ok(())
            }),
            ("Bags", |c, _| c.update_bags()),
            ("Merchant", |c, _| c.update_merchant()),
            ("Soft interact", |c, _| c.update_soft_interact()),
            ("Raid target keys", |c, _| c.update_raid_target_keys()),
            ("Mailbox", |c, _| c.update_mailbox()),
            // Before the TradeFrame and LootFrame show its barter, stock and cargo.
            ("Survival NPCs", |c, _| c.update_survival_npcs()),
            ("Trade", |c, _| c.update_trade()),
            ("Banks", |c, _| c.update_banks()),
            ("CombatPetStable", |c, _| c.update_combat_stable()),
            ("Guild ranks", |c, delta| {
                c.update_guild_ranks(f64::from(delta))
            }),
            ("Guild charters", |c, _| c.update_guild_charters()),
            ("Guild tabards", |c, delta| c.update_guild_tabards(delta)),
            ("Achievements", |c, d| c.update_achievements(d)),
            ("Recipe alerts", |c, d| c.update_recipe_alerts(d)),
            ("RaidInfo", |c, d| c.update_raid_info(d)),
            ("Loot", |c, _| c.update_loot()),
            ("Auction", |c, _| c.update_auction()),
            ("Chat", |c, d| c.update_chat(d)),
            ("Flight map", |c, _| c.update_flight_map()),
            ("Toy Box", |c, d| c.update_toybox(d)),
            ("Housing", |c, _| c.update_housing()),
            ("Encounter", |c, d| c.update_encounter(d)),
            ("Talking head", |c, d| c.update_talking_head(d)),
            ("World map", |c, _| c.update_world_map()),
            ("Minimap", |c, _| c.update_minimap()),
            ("Calendar", |c, _| c.update_calendar()),
            ("Quests", |c, _| c.update_quests()),
            ("Objective tracker", |c, _| c.update_objective_tracker()),
            ("Mythic Keystone", |c, _| c.update_challenge()),
            ("Entrance bar", |c, d| c.update_entrance_bar(d)),
            ("Damage meter", |c, _| c.update_damage_meter()),
            ("XP bar", |c, _| c.update_xp_bar()),
            ("Reputation bar", |c, _| c.update_reputation_bar()),
            ("Group frames", |c, d| c.update_group_frames(d)),
            ("Healer ground rings", |c, d| {
                c.update_healer_ground_rings(d);
                Ok(())
            }),
            ("World units", |c, d| {
                let previous_epoch = c.world.local_player_epoch();
                c.world.advance(d);
                c.update_teleport_ground(previous_epoch)?;
                c.world.check_local_visual(&c.replica, d);
                c.update_transport_motion(0.0)?;
                Ok(())
            }),
            ("Player animation", |c, d| Ok(c.update_player_animation(d)?)),
            ("Footsteps", |c, _| Ok(c.update_footsteps()?)),
            ("Remote player animation", |c, d| {
                Ok(c.world.update_remote_locomotion(d)?)
            }),
            ("Foot IK", |c, d| Ok(c.update_foot_ik(d)?)),
            ("Preview characters", |c, d| {
                c.update_preview_characters(d);
                Ok(())
            }),
            ("Spell visuals", |c, d| Ok(c.update_spell_visuals(d)?)),
            ("Player movement", |c, _| c.send_player_input()),
            ("Terrain", |c, _| Ok(c.poll_terrain()?)),
            ("World time", |c, _| {
                c.advance_world_time();
                Ok(())
            }),
            ("Survival weather", |c, d| {
                c.update_survival_weather(d);
                Ok(())
            }),
            ("World lighting", |c, _| Ok(c.update_world_lighting()?)),
            (
                "Terrain materials",
                |c, _| Ok(c.attach_terrain_materials()?),
            ),
            ("World objects", |c, _| {
                c.attach_world_objects();
                c.furniture_picks.sync(&c.world_objects);
                Ok(())
            }),
            ("Survival wood", |c, d| {
                c.expire_survival_wood_anchors(d);
                Ok(c.update_survival_wood(d)?)
            }),
            ("Survival farm visuals", |c, d| {
                c.game_objects
                    .advance_farm_visuals(d, &mut c.spell_effects)?;
                Ok(c.update_survival_world_fields(d)?)
            }),
            ("Loading", |c, d| c.update_loading_readiness(d)),
            ("World errors", |c, d| Ok(c.update_world_errors(d)?)),
            ("Mirror timers", |c, d| Ok(c.update_mirror_timers(d)?)),
            ("Survival zone text", |c, d| {
                Ok(c.update_survival_zone_text(d)?)
            }),
            ("Survival HUD", |c, _| Ok(c.update_survival_hud()?)),
            ("Survival conditions", |c, _| {
                Ok(c.update_survival_conditions()?)
            }),
            ("Survival bases", |c, _| Ok(c.update_survival_bases()?)),
            ("Survival story", |c, _| c.update_survival_story()),
            ("Delete confirmation", |c, d| {
                Ok(c.tick_delete_confirmation(d)?)
            }),
            ("Login fade", |c, d| Ok(c.advance_login_fade(d)?)),
            ("World camera", |c, d| Ok(c.update_world_camera(d)?)),
            ("Survival roofs", |c, _| Ok(c.update_survival_roofs()?)),
            ("Sky", |c, _| Ok(c.place_sky()?)),
            ("Precipitation", |c, _| Ok(c.place_precipitation()?)),
            ("Ground detail", |c, _| {
                c.update_ground_detail();
                Ok(())
            }),
            ("Nameplates", |c, d| Ok(c.update_nameplates(d)?)),
            ("Soft interact icon", |c, _| c.sync_soft_interact_icon()),
            ("Culling", |c, _| {
                c.cull_world_objects();
                Ok(())
            }),
            ("UI scale after updates", |c, _| {
                Ok(c.sync_registry_ui_scale()?)
            }),
            // Cursor, click and tooltip share the post-camera, post-culling pick.
            ("World hover", |c, _| c.update_world_hover()),
            // Tooltip ownership must use the final projected owner bounds.
            ("Tooltips", |c, _| c.update_tooltips()),
            ("Pet battle HUD isolation", |c, _| {
                c.sync_wild_battle_ui_visibility();
                Ok(())
            }),
        ];
        for (step, run) in steps {
            let _span = profile::span(|| format!("step={step}"));
            let started = std::time::Instant::now();
            let result = run(self, delta as f32);
            self.frame_system_ms
                .push((step, started.elapsed().as_secs_f64() * 1000.0));
            if let Err(error) = result
                && self.handle_frame_error(step, error)
            {
                break;
            }
        }
        self.physical_input.finish_frame();
        self.track_zone();
        if let Err(error) = self.update_sound() {
            frame_error::report_once(&format!("Sound update failed: {error}"));
        }
    }

    /// While CASC initializes, the session still receives its traffic (a login reply
    /// updates the session at once); events that show screens or units wait for it.
    fn receive_account_during_startup(&mut self) {
        match self.account.poll() {
            Ok(events) => self.startup_events.extend(events),
            Err(error) => {
                self.handle_frame_error("Account", error.into());
            }
        }
    }

    fn poll_account(&mut self) -> Result<(), FrameError> {
        let events = {
            let _span = profile::span(|| "account.poll".to_owned());
            let mut events = std::mem::take(&mut self.startup_events);
            events.extend(self.account.poll()?);
            events
        };
        for event in events {
            let kind = account_event_kind(&event);
            let _span = profile::span(|| format!("account.event {kind}"));
            match self.apply_account_event(event) {
                Err(FrameError::Client(error)) => {
                    frame_error::report_once(&format!("Account event: {error}"))
                }
                result => result?,
            }
        }
        self.world
            .select_local_player(self.account.session.selected_character_name.as_deref());
        self.world
            .update_visibility(&self.replica, self.world_minutes);
        if self
            .account
            .session
            .finish_reconnect(self.world.local_player_node().is_some())
        {
            self.hide_disconnected_popup();
        }
        Ok(())
    }

    fn apply_account_event(&mut self, event: AccountEvent) -> Result<(), FrameError> {
        match event {
            AccountEvent::Screen(screen) => {
                self.show_account_screen(screen)?;
                self.show_session_feedback()?;
            }
            AccountEvent::Feedback => self.show_session_feedback()?,
            AccountEvent::WorldReset => {
                self.close_professions();
                self.close_trainer();
                self.close_pet_journal();
                self.close_mount_journal();
                self.mount_journal = Default::default();
                self.reset_wild_pet_battle();
                self.pet_journal = Default::default();
                self.close_adventure_guide();
                self.adventure_guide = Default::default();
                self.close_trading_post();
                self.trading_post = Default::default();
                if let Some(ui) = self.battleground.ui.take() {
                    ui.free();
                }
                self.battleground = Default::default();
                if let Some(ui) = self.follower_dungeons.ui.take() {
                    ui.free();
                }
                self.follower_dungeons = Default::default();
                self.professions.book = Default::default();
                self.professions.error.clear();
                self.reset_world()?;
            }
            AccountEvent::RestState(update) => {
                self.in_rest_area = update
                    .snapshot
                    .as_ref()
                    .is_some_and(|rest| rest.in_rest_area);
                self.rest = update.snapshot;
            }
            AccountEvent::Reputation(update) => {
                if let Some(snapshot) = update.snapshot {
                    self.reputation = Some(snapshot);
                }
                // `CHAT_MSG_COMBAT_FACTION_CHANGE`: the standing change as a chat line.
                if let Some(message) = update.message {
                    game_engine_ui_model::chat_frame::add_system_line(
                        &mut self.chat.model.log,
                        &message,
                    );
                }
                if let Some(error) = update.error {
                    self.add_world_error(&error)?;
                }
            }
            AccountEvent::Currency(update) => {
                if let Some(message) = update.message {
                    game_engine_ui_model::chat_frame::add_system_line(
                        &mut self.chat.model.log,
                        &message,
                    );
                }
                if let Some(error) = update.error {
                    self.add_world_error(&error)?;
                }
            }
            AccountEvent::GameTime(time) => {
                // A standard character lives by the realm's game time.
                self.survival.reset();
                self.survival_wood.reset();
                self.survival_world_fields.reset(&mut self.world_objects);
                self.world_clock = Some((time.second_of_day(), time.new_speed, Instant::now()));
            }
            AccountEvent::SurvivalClock(clock) => self.receive_survival_clock(clock),
            AccountEvent::SurvivalTrees(trees) => self.survival_wood.receive_list(trees),
            AccountEvent::SurvivalWorldFieldPlot(field) => {
                self.survival_world_fields.receive(field)
            }
            AccountEvent::SurvivalCropRipened(crop) => self.game_objects.queue_crop_ripening(crop),
            AccountEvent::SurvivalFootprints(footprints) => {
                self.receive_survival_footprints(footprints)
            }
            AccountEvent::WorldEventForecast(forecast) => {
                self.receive_world_event_forecast(&forecast)
            }
            AccountEvent::WorldEventState(state) => self.receive_world_event_state(state),
            AccountEvent::WorldEventNews(news) => self.receive_world_event_news(news),
            AccountEvent::SurvivalFlood(flood) => self.receive_survival_flood(flood),
            AccountEvent::SurvivalDouseRefused(refused) => {
                self.add_world_error(&refused.text)?;
            }
            AccountEvent::SurvivalShelter(shelter) => self.receive_survival_shelter(shelter),
            AccountEvent::SurvivalLightningStrike(strike) => self.receive_lightning_strike(strike),
            AccountEvent::SurvivalLights(status) => {
                if let Some(error) = status.error.as_deref() {
                    self.add_world_error(error)?;
                }
                self.survival.lights = Some(status);
            }
            AccountEvent::Calendar(update) => self.receive_calendar_update(update)?,
            AccountEvent::LoadTerrain(request) => self.request_terrain(request)?,
            AccountEvent::NewWorld(destination) => self.transfer_world(destination)?,
            AccountEvent::TransferError(error) => self.add_world_error(&error)?,
            AccountEvent::CastFailed(failed) => self.show_cast_failed(failed)?,
            AccountEvent::TalentError(reason) => self.add_world_error(&reason)?,
            // The character frame reads the snapshot from the session every frame.
            AccountEvent::SurvivalSkillsChanged => {}
            AccountEvent::SurvivalAbility(result) => self.receive_survival_ability(result)?,
            AccountEvent::SurvivalNpc(message) => self.receive_survival_npc(*message)?,
            AccountEvent::SurvivalCombatError(reason) => self.add_world_error(
                game_engine_ui_model::survival_combat::combat_error_text(reason),
            )?,
            AccountEvent::Combat(message) => self.receive_combat_message(message)?,
            AccountEvent::Mail(message) => self.receive_mail(message)?,
            AccountEvent::Trade(update) => self.receive_trade(update)?,
            AccountEvent::Death(update) => self.receive_death(update)?,
            AccountEvent::Resurrection(offer) => self.death_flow.receive_offer(offer),
            AccountEvent::Summon(request) => self.receive_summon(request),
            AccountEvent::Professions(snapshot) => self.receive_professions(snapshot),
            AccountEvent::RecipeLearned(notice) => self.receive_recipe_learned(notice)?,
            AccountEvent::ProfessionConcentration(update) => {
                self.receive_profession_concentration(update);
            }
            AccountEvent::CraftingOperation(update) => {
                self.professions.reagent_selection.receive(update);
            }
            AccountEvent::ProfessionSpecializations(update) => {
                self.professions.specializations.receive(update)
            }
            AccountEvent::CraftingOrders(update) => self.professions.orders.receive(update),
            AccountEvent::Collections(update) => self.pet_journal.view.receive(update),
            AccountEvent::MountJournal(update) => self.receive_mount_journal(update),
            AccountEvent::WildPetBattle(update) => self.receive_wild_pet_battle(update),
            AccountEvent::PetBattleQueue(update) => self.pet_journal.view.receive_queue(update),
            AccountEvent::PetJournalDetails(update) => {
                self.pet_journal.view.receive_details(update)
            }
            AccountEvent::FollowerDungeons(catalog) => {
                self.follower_dungeons.view.receive_catalog(catalog)
            }
            AccountEvent::Lfg(update) => self.follower_dungeons.view.receive(update),
            AccountEvent::Pvp(update) => {
                if std::env::var_os("BG_DIRECTORY").is_some()
                    && let Some(bg) = update
                        .snapshot
                        .as_ref()
                        .and_then(|state| state.battleground.as_ref())
                {
                    godot_print!(
                        "BG_NATIVE_PVP_RECEIVED unix_ms={:.3} match={} bg={} phase={:?} score_a={} score_b={}",
                        godot::classes::Time::singleton().get_unix_time_from_system() * 1000.0,
                        bg.match_id,
                        bg.battleground_id,
                        bg.phase,
                        bg.score_a,
                        bg.score_b
                    );
                }
                self.battleground.view.receive(update);
                self.sync_spellbook()?;
            }
            AccountEvent::TrainerList(list) => self.receive_trainer_list(list),
            AccountEvent::TrainerFailed(failed) => self.receive_trainer_failure(failed),
            AccountEvent::TransmogState(state) => self.receive_transmog_state(state)?,
            AccountEvent::TransmogFailed(failed) => self.receive_transmog_failure(failed)?,
            AccountEvent::TransmogOutfitFailed(failed) => {
                self.transmog.book.receive_outfit_failure(failed)
            }
            AccountEvent::Bank(message) => self.receive_bank(message)?,
            AccountEvent::Stable(message) => self.receive_stable(message)?,
            AccountEvent::GuildRanks(state) => self.receive_guild_ranks(state)?,
            AccountEvent::GuildEventLog(log) => self.receive_guild_event_log(log)?,
            AccountEvent::GuildNews(news) => self.receive_guild_news(news)?,
            AccountEvent::GuildInvitation(invite) => self.receive_guild_invitation(invite),
            AccountEvent::GuildInviteResult(result) => self.receive_guild_invite_result(result)?,
            AccountEvent::GuildAccepted(result) => self.receive_guild_accepted(result)?,
            AccountEvent::GuildProfile(update) => self.receive_guild_profile(update)?,
            AccountEvent::GuildCharter(reply) => self.receive_guild_charter(reply)?,
            AccountEvent::GuildTabard(reply) => self.receive_guild_tabard(reply)?,
            AccountEvent::Achievement(update) => self.receive_achievement_update(update)?,
            AccountEvent::ReplicationStarted(schema) => self.start_replication(schema)?,
            AccountEvent::Replication(batch) => self.apply_replication(batch)?,
            AccountEvent::ReplicationEnded => {
                self.encounter.clear();
                self.replica.clear();
                self.project_replication()?;
            }
            AccountEvent::RosterChanged => self.sync_character_select_state()?,
            // RosterChanged follows each mode's character list with the replaced roster.
            AccountEvent::GameModesChanged => self.mirror_session_game_modes()?,
            AccountEvent::GameModeCharacters { mode_id, error } => {
                self.receive_game_mode_characters(mode_id, error)?
            }
            AccountEvent::PrestigeResetCompleted(result) => {
                if result.ok {
                    self.finish_logout()?;
                } else if !result.error.is_empty() {
                    self.add_world_error(&result.error)?;
                }
            }
            AccountEvent::CharacterCreated { success, error } => {
                self.receive_creation_result(success, error)?
            }
            AccountEvent::MirrorTimer(message) => self.receive_mirror_timer(message)?,
            AccountEvent::SurvivalSessionEntered(name) => self.survival_zone_text.queue(name),
            AccountEvent::SurvivalStatus(status) => self.receive_survival_status(*status)?,
            AccountEvent::SurvivalInteriorState(state) => {
                self.receive_survival_interior_state(state)
            }
            AccountEvent::SurvivalPartyNeeds(needs) => self.receive_survival_party_needs(needs),
            AccountEvent::SurvivalHealth(health) => self.receive_survival_health(*health),
            AccountEvent::SurvivalTriage(triage) => self.receive_survival_triage(*triage),
            AccountEvent::SurvivalCorpseStashes(stashes) => {
                self.receive_survival_corpse_stashes(stashes)
            }
            AccountEvent::TaxiMap(map) => self.open_flight_map(map)?,
            AccountEvent::Npc(message) => {
                if let account::NpcMessage::Closed(npc) = &message {
                    self.flight_map.session.close_for(*npc);
                    self.trainer_closed_for(*npc);
                    self.transmog_closed_for(*npc);
                }
                let orders_opened = self.receive_crafting_order_interaction(&message)?;
                let stable_opened = self.stable_npc_message(&message);
                if !self.tabard_npc_message(&message)?
                    && !self.charter_npc_message(&message)?
                    && !self.receive_quest_npc_message(&message)?
                    && !self.bank_npc_message(&message)
                    && !stable_opened
                    && !orders_opened
                {
                    self.receive_npc_message(message)?;
                }
            }
            AccountEvent::Loot(message) => self.receive_loot_message(message)?,
            AccountEvent::Auction(reply) => self.auction.session.receive(reply),
            AccountEvent::Chat(message) => self.receive_chat(&message),
            AccountEvent::ChatHistory(reply) => self.receive_guild_chat_history(reply),
            AccountEvent::CreatureTextSound(sound) => {
                self.play_creature_text_sound(sound.sound_kit)?
            }
            AccountEvent::HordeWarning(warning) => self.receive_horde_warning(&warning),
            AccountEvent::SurvivalRadio(radio) => self.receive_survival_radio(&radio),
            AccountEvent::HordeNearby(nearby) => self.receive_horde_nearby(&nearby)?,
            AccountEvent::HordeEnded(ended) => self.receive_horde_ended(ended),
            AccountEvent::Encounter(message) => self.receive_encounter(message),
            AccountEvent::XpGain(gain) => self.chat.model.receive_xp_gain(
                &gain,
                &self.replica,
                game_engine_ui_model::chat_data::now_timestamp(),
            ),
            AccountEvent::Emote(event) => {
                let result = self
                    .world
                    .receive_emote(event.player_entity, event.emote)
                    .and_then(|kit| match kit {
                        Some(kit) => self.spell_effects.mount_special(
                            kit,
                            event.player_entity,
                            &mut self.world,
                        ),
                        None => Ok(()),
                    });
                if let Err(error) = result {
                    godot_error!("Emote of {}: {error}", event.sender);
                }
            }
            AccountEvent::UnitEmote(event) => {
                if let Err(error) = self.world.receive_unit_emote(event) {
                    godot_error!(
                        "Unit {} emote {}: {error}",
                        event.actor_entity,
                        event.emote_id
                    );
                }
            }
            AccountEvent::GroupNotice(text) => self.receive_group_notice(&text),
            AccountEvent::MinimapPing(ping) => self.receive_minimap_ping(&ping),
            AccountEvent::Quest(message) => self.receive_quest_message(message)?,
            AccountEvent::QuestNotice(notice) => match notice {
                game_engine_ui_model::quest_runtime::QuestNotice::System(text) => {
                    self.add_quest_notice(&text)
                }
                game_engine_ui_model::quest_runtime::QuestNotice::Progress(text) => {
                    self.add_world_info(&text)?
                }
            },
            AccountEvent::CreatureTooltip(tooltip) => self.tooltips.receive_creature(tooltip),
            AccountEvent::Appearances(update) => {
                self.tooltips.receive_appearances(update);
                self.refresh_transmog()?;
            }
            AccountEvent::Housing(reply) => self.receive_housing_reply(reply)?,
            AccountEvent::Toys(update) => self.toybox.model.receive(update.toys),
            AccountEvent::ToyResult(result) => self.receive_toy_result(result)?,
            AccountEvent::ToyCooldown(update) => self.toybox.model.cooldowns.apply(&update),
        }
        Ok(())
    }

    /// A new connection: the previous connection's entities leave the world first.
    fn start_replication(&mut self, schema: std::sync::Arc<Schema>) -> Result<(), String> {
        self.replica.clear();
        self.project_replication()?;
        self.replica = Replica::new(schema);
        Ok(())
    }

    fn apply_replication(&mut self, batch: ReplicationBatch) -> Result<(), String> {
        self.replica
            .apply(batch)
            .map_err(|error| format!("Replication: {error}"))?;
        self.project_replication()
    }

    /// Update the world node of each changed player or creature, and the node of each
    /// changed game object, from their replicated components; an entity that stops being
    /// either, or despawns, loses its node. Every change is applied; failures are joined.
    fn project_replication(&mut self) -> Result<(), String> {
        let mut parent = self.to_gd().upcast::<Node3D>();
        let mut errors = Vec::new();
        for change in self.replica.drain_changes() {
            let (server_id, components) = match change {
                UnitChange::Changed {
                    server_id,
                    components,
                } => (server_id, components),
                UnitChange::Despawned(server_id) => {
                    log_replication_removal(server_id, None);
                    self.game_objects.despawn(server_id);
                    self.forget_replicated(server_id);
                    continue;
                }
            };
            let unit = self.replica.unit(server_id).expect("changed entity exists");
            if replicated::is_unit(unit) {
                self.world.upsert(&mut parent, unit);
                if self
                    .replica
                    .changed::<shared::components::UnitAuras>(components)
                {
                    self.auras.aura_set_changed(server_id, true);
                }
            } else if let Some(placement) = unit.get::<shared::protocol::SurvivalFurniture>() {
                self.furniture_picks.observe(server_id, *placement);
            } else if replicated::is_player_corpse(unit) {
                self.world.upsert(&mut parent, unit);
            } else if let Some(tree) = unit.get::<shared::protocol::SurvivalTree>() {
                // A fellable tree draws the map's doodad it stands for, not a model.
                self.survival_wood.observe_object(server_id, *tree);
            } else if let Some(info) = unit.get::<shared::protocol::GameObjectInfo>() {
                if info.entry != shared::protocol::SURVIVAL_TREE_ENTRY {
                    errors.extend(self.game_objects.upsert(&mut parent, unit, info).err());
                }
            } else {
                log_replication_removal(server_id, Some(unit));
                self.game_objects.remove(server_id);
                self.forget_replicated(server_id);
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }

    fn forget_replicated(&mut self, server_id: u64) {
        self.survival_wood.forget_object(server_id);
        self.furniture_picks.forget(server_id);
        self.mailbox.close_for(server_id);
        self.loot.lootable.remove(&server_id);
        self.world.remove(server_id);
        self.auras.aura_set_changed(server_id, false);
    }

    fn request_terrain(&mut self, request: shared::protocol::LoadTerrain) -> Result<(), String> {
        account::validate_terrain_refresh(self.terrain.state().map.as_deref(), &request.map_name)?;
        let map_changed = self.terrain.state().map.as_deref() != Some(&request.map_name);
        if map_changed {
            let _span = profile::span(|| "terrain.map_id".to_owned());
            self.world_map_id = Some(account::read_map_id(&self.data_root, &request.map_name)?);
        }
        {
            let _span = profile::span(|| "terrain.request_map".to_owned());
            self.terrain.request_map(
                request.map_name,
                (request.initial_tile_y, request.initial_tile_x),
            )?;
        }
        if map_changed {
            self.teleport_ground = gameplay::TeleportGroundWait::default();
            let _span = profile::span(|| "terrain.enter_loading".to_owned());
            let span = profile::span(|| "terrain.enter_loading.reset".to_owned());
            self.world_camera.reset();
            self.world_lighting.reset();
            self.world.update_lighting(None);
            // Replication may precede LoadTerrain; entity despawns own object lifetime.
            self.game_objects.update_lighting(None);
            self.mailbox.close();
            drop(span);
            let span = profile::span(|| "terrain.enter_loading.reset_terrain".to_owned());
            self.survival.flood.release_surfaces();
            self.terrain_materials.reset();
            self.world_objects.reset();
            self.ground_detail.reset();
            self.horizon.reset();
            self.global_wmo.reset();
            self.wmo_collision.reset();
            self.release_map_resource_caches();
            drop(span);
            self.account.session.screen = SessionScreen::Loading;
            let _screen = profile::span(|| "terrain.enter_loading.show_screen".to_owned());
            self.show_account_screen(SessionScreen::Loading)?;
        }
        Ok(())
    }

    fn transfer_world(&mut self, destination: shared::protocol::NewWorld) -> Result<(), String> {
        self.teleport_ground = gameplay::TeleportGroundWait::default();
        self.terrain.reset()?;
        self.world_camera.reset();
        self.survival.flood.release_surfaces();
        self.terrain_materials.reset();
        self.world_objects.reset();
        self.ground_detail.reset();
        self.horizon.reset();
        self.global_wmo.reset();
        self.wmo_collision.reset();
        self.world_lighting.reset();
        self.world.update_lighting(None);
        self.game_objects.reset();
        self.mailbox.close();
        self.release_map_resource_caches();
        let [x, y, z] = destination.position;
        let tile = game_engine_core::terrain_height_data::bevy_to_tile_coords(x, z);
        self.terrain.request_map(destination.map_directory, tile)?;
        self.world_map_id = Some(destination.map_id);
        if let Some(mut player) = self.world.local_player_node() {
            player.set_position(Vector3::new(x, y, z));
            player.set_rotation(Vector3::new(0.0, destination.facing, 0.0));
            self.world
                .set_local_player_facing(destination.facing + std::f32::consts::FRAC_PI_2);
        }
        Ok(())
    }

    /// Stream terrain results. A tile or map that fails to load is reported once and
    /// stays absent; the rest of the map still loads.
    fn poll_terrain(&mut self) -> Result<(), String> {
        self.terrain.poll()?;
        if let Some(error) = self.terrain.map_error() {
            frame_error::report_once(&format!("Terrain map: {error}"));
        }
        for ((y, x), error) in self.terrain.failures() {
            frame_error::report_once(&format!("Terrain tile ({y}, {x}): {error}"));
        }
        Ok(())
    }

    /// The server's game time advanced to now, unless automation fixed the time of day.
    fn advance_world_time(&mut self) {
        if let (Some((second, speed, received)), false) =
            (self.world_clock, self.world_minutes_fixed)
        {
            let elapsed = received.elapsed().as_secs_f64();
            self.world_minutes = game_engine_core::world_time::half_minutes(second, speed, elapsed);
        }
    }

    fn update_world_lighting(&mut self) -> Result<(), String> {
        let mut parent = self.to_gd().upcast::<Node3D>();
        let Some(wdt) = self.terrain.map_wdt.as_ref() else {
            return Ok(());
        };
        let Some(player) = self.world.local_player_transform() else {
            return Ok(());
        };
        let map_id = self.world_map_id.ok_or("Loaded terrain has no map ID")?;
        // WebWowViewerCpp applies the MFOG fog of the WMO interior the camera is in.
        let wmo_fog = self
            .world_camera
            .position()
            .and_then(|camera| self.world_objects.camera_fog(camera));
        if let Some(light) = self.world_lighting.sync(
            &mut parent,
            &wdt.lighting,
            map_id,
            player.origin,
            self.world_minutes,
            wmo_fog.as_ref(),
            self.survival.sky(),
        )? {
            self.apply_world_lighting(light);
        }
        Ok(())
    }

    fn sync_preview_world_lighting(
        &mut self,
        position: Vector3,
        camera: Vector3,
    ) -> Result<(), String> {
        let catalog = self
            .terrain
            .map_wdt
            .as_ref()
            .ok_or("Preview lighting requires a loaded WDT")?
            .lighting
            .clone();
        let map_id = self
            .world_map_id
            .ok_or("Preview lighting requires a map ID")?;
        let mut parent = self.to_gd().upcast::<Node3D>();
        let wmo_fog = self.world_objects.camera_fog(camera);
        if let Some(light) = self.world_lighting.sync(
            &mut parent,
            &catalog,
            map_id,
            position,
            self.world_minutes,
            wmo_fog.as_ref(),
            None,
        )? {
            self.apply_world_lighting(light);
        }
        self.world_lighting.place_sky(camera, 0);
        Ok(())
    }

    fn apply_world_lighting(&mut self, light: lighting::TerrainLight) {
        self.world.update_lighting(Some(light.clone()));
        self.game_objects.update_lighting(Some(light.clone()));
        self.world_objects.update_lighting(&light);
        self.ground_detail.update_lighting(&light);
        self.horizon.update_lighting(&light);
        self.global_wmo.update_lighting(&light);
        self.terrain_materials.update_lighting(light);
    }

    /// Sky models follow the camera after it moved this frame.
    fn place_sky(&mut self) -> Result<(), String> {
        let Some(camera) = self.world_camera.position() else {
            return Ok(());
        };
        let clock = self
            .base()
            .try_get_node_as::<assets::uv_animation::WowMaterialClock>("/root/M2MaterialClock")
            .ok_or("Sky models require /root/M2MaterialClock")?;
        let time_ms = clock.bind().elapsed_time_ms() as u32;
        self.world_lighting.place_sky(camera, time_ms);
        Ok(())
    }

    /// Ground clutter around the camera, once it moved this frame.
    fn update_ground_detail(&mut self) {
        let Some(camera) = self.world_camera.position() else {
            return;
        };
        let mut parent = self.to_gd().upcast::<Node3D>();
        self.ground_detail
            .update(&mut parent, &self.terrain, camera);
        self.horizon.update(&mut parent, &self.terrain, camera);
    }

    fn attach_world_objects(&mut self) {
        let pose = self.account.stormwind_gate_pose(self.world_map_id);
        if let Err(error) = self.terrain.set_stormwind_gate(pose == Some(true)) {
            frame_error::report_once(&error);
        }
        self.world_objects.set_stormwind_gate(pose);
        let mut parent = self.to_gd().upcast::<Node3D>();
        let player = self.world.local_player_transform().map(|transform| {
            let origin = transform.origin;
            glam::Vec3::new(origin.x, origin.y, origin.z)
        });
        let focus = loading::object_loading_focus(
            self.account.session.screen == SessionScreen::Loading,
            player,
            self.preview_focus,
        );
        self.world_objects.set_loading_focus(focus);
        if let Some(center) = self.preview_focus.filter(|_| focus.is_some()) {
            self.world_objects.sync(
                &mut parent,
                &self.terrain,
                &terrain::objects::PreviewObjects {
                    center,
                    radius: 90.0,
                },
            );
        } else {
            self.world_objects
                .sync(&mut parent, &self.terrain, &terrain::objects::AllObjects);
        }
        if let Some(map_id) = self.world_map_id
            && let Err(error) = self.survival.flood.sync(
                &mut parent,
                &self.terrain,
                &mut self.world_objects,
                map_id,
            )
        {
            frame_error::report_once(&error);
        }
        if let Some(player) = self.world.local_player_transform() {
            let origin = player.origin;
            self.wmo_collision.sync(
                &mut parent,
                &self.terrain,
                glam::Vec3::new(origin.x, origin.y, origin.z),
            );
        }
    }

    fn cull_world_objects(&mut self) {
        if let Some(camera) = self.world_camera.position() {
            let frustum = self.world_camera.frustum();
            let frame = godot::classes::Engine::singleton().get_process_frames();
            let delta_ms = self.base().get_process_delta_time() * 1000.0;
            // Portal culling first: it decides which WMO doodads are drawn this frame.
            let span = profile::span(|| "cull.wmos".to_owned());
            self.world_objects.cull_wmos(camera, &frustum);
            drop(span);
            let (windows, interiors) = self.world_objects.outdoor_visibility();
            let span = profile::span(|| "cull.terrain_outdoor".to_owned());
            self.terrain_materials.cull_outdoor(windows, interiors);
            drop(span);
            let span = profile::span(|| "cull.units_outdoor".to_owned());
            let preset = self.client_options.graphics.graphics_quality.preset();
            self.world.cull_outdoor(
                windows,
                interiors,
                glam::Vec3::new(camera.x, camera.y, camera.z),
                preset.unit_shadow_radius,
            );
            drop(span);
            let span = profile::span(|| "cull.doodads".to_owned());
            self.world_objects.cull_doodads(
                camera,
                &frustum,
                delta_ms,
                frame,
                preset.scenery_shadow_radius,
            );
            drop(span);
            if let Some(transform) = self.world_camera.transform() {
                let _span = profile::span(|| "cull.particles".to_owned());
                let delta = (delta_ms / 1000.0) as f32;
                self.world_objects
                    .update_particles(transform, &frustum, delta);
                self.world.update_particles(transform, &frustum, delta);
                self.game_objects
                    .update_particles(transform, &frustum, delta);
            }
            let _span = profile::span(|| "cull.unit_animation_lod".to_owned());
            self.world.apply_animation_lod(camera, &frustum, frame);
        }
    }

    fn attach_terrain_materials(&mut self) -> Result<(), String> {
        let mut priority = Vec::new();
        if self.account.session.screen == SessionScreen::Loading
            && let Some(transform) = self.world.local_player_transform()
        {
            let origin = transform.origin;
            let player = glam::Vec3::new(origin.x, origin.y, origin.z);
            let center =
                game_engine_core::terrain_height_data::bevy_to_tile_coords(origin.x, origin.z);
            priority = loading::nearby_tiles(player).into_iter().collect();
            priority.sort_by_key(|tile| (*tile != center, *tile));
        }
        self.terrain_materials.prioritize_tiles(priority);
        let mut parent = self.to_gd().upcast::<Node3D>();
        self.terrain_materials.sync(&mut parent, &self.terrain)
    }

    /// One used shader per login and loading screen frame, so character select and the
    /// world take their shaders compiled.
    fn compile_used_shaders(&self) -> Result<(), String> {
        if matches!(
            self.account.session.screen,
            SessionScreen::Login | SessionScreen::Loading
        ) {
            shader_warmup::compile_next()?;
        }
        Ok(())
    }

    fn update_loading_readiness(&mut self, delta: f32) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::Loading {
            return Ok(());
        }
        let position = self.world.local_player_transform().map(|transform| {
            let origin = transform.origin;
            (origin.x, origin.z)
        });
        if self.waiting_for_loading_position && position.is_some() {
            let artwork = self.world_loading_artwork();
            if let Some(ui) = self.loading_ui.as_mut() {
                ui.bind_mut().set_state(artwork)?;
            }
        }
        if let (Some((x, z)), Some(map)) = (position, self.terrain.map_name().map(str::to_owned)) {
            let tile = game_engine_core::terrain_height_data::bevy_to_tile_coords(x, z);
            self.terrain.request_map(map, tile)?;
        }
        let mut parent = self.to_gd().upcast::<Node3D>();
        let global_wmo = self.global_wmo.sync(&mut parent, &self.terrain);
        if let Some(wmo) = self.global_wmo.take_spawned() {
            self.world_objects
                .adopt_wmo(wmo.unique_id, &wmo.node, wmo.doodads, wmo.culled);
        }
        let state = self.terrain.state();
        let objects = self.world.local_player_transform().and_then(|transform| {
            let origin = transform.origin;
            let player = glam::Vec3::new(origin.x, origin.y, origin.z);
            let tiles = loading::nearby_tiles(player);
            if !tiles
                .iter()
                .all(|tile| self.terrain_materials.attached_tiles().contains(tile))
            {
                return None;
            }
            let (done, total) = self.world_objects.nearby_progress(player)?;
            Some(loading::TileObjects {
                done,
                total,
                collision_pending: self.wmo_collision.nearby_pending(player)?,
            })
        });
        let readiness = loading::evaluate_native_loading(
            position,
            self.world.local_visual_settled(),
            &state,
            self.terrain_materials.attached_tiles(),
            self.terrain_materials.failures(),
            global_wmo,
            objects,
        );
        if readiness.complete
            && let Err(error) = self.prewarm_spellbook_talents()
        {
            frame_error::report_once(&format!("Talent UI prewarm: {error}"));
        }
        let delay_world_entry =
            readiness.complete && self.should_delay_world_entry_for_talent_ui(self.frame_id);
        let progress_percent = if delay_world_entry {
            readiness.progress_percent.min(99)
        } else {
            readiness.progress_percent
        };
        let status_text = if delay_world_entry {
            "Preparing talents..."
        } else {
            readiness.status_text.as_str()
        };
        if let Some(ui) = self.loading_ui.as_mut() {
            ui.bind_mut()
                .advance_loading(progress_percent, status_text, delta)?;
        }
        if delay_world_entry {
            return Ok(());
        }
        if readiness.complete {
            self.account.session.screen = SessionScreen::InWorld;
            self.show_account_screen(SessionScreen::InWorld)?;
            self.account.finish_world_port()?;
        }
        Ok(())
    }

    fn update_world_camera(&mut self, delta: f32) -> Result<(), String> {
        // A WMO-only map (a dungeon) has no ADT tiles; its world is the global WMO.
        if self.terrain.parsed_tiles.is_empty() && !self.terrain.state().global_wmo_present {
            return Ok(());
        }
        let Some(player) = self.world.controlled_unit_node() else {
            return Ok(());
        };
        let mut parent = self.to_gd().upcast::<Node3D>();
        self.world_camera.configure(&self.client_options.camera)?;
        let passes = self.camera_passes();
        self.world_camera.sync(
            &mut parent,
            &player,
            delta,
            self.world.local_player_epoch(),
            &passes,
        )
    }

    /// Release the process-wide resources a map built. The stream and object caches are
    /// per-map, but meshes, textures, scenery materials and parsed models are shared for the
    /// whole session, so a map change must clear them or the session keeps every map alive.
    fn release_map_resource_caches(&mut self) {
        assets::release_map_resource_caches(Some(self.world.models_mut()));
    }

    fn reset_world(&mut self) -> Result<(), String> {
        self.calendar.reset();
        self.close_toybox();
        self.toybox.model = Default::default();
        self.close_housing();
        self.housing.model = None;
        self.cancel_ground_target();
        self.encounter.clear();
        self.stop_sound();
        self.logout.clear();
        self.loot.reset();
        self.achievements.reset();
        self.recipe_alerts.reset();
        self.raid_info.reset();
        self.friends_frame.reset();
        self.game_objects.reset();
        self.mailbox.reset();
        self.trade.reset();
        self.death_flow = Default::default();
        self.summon = Default::default();
        self.pending_summon = None;
        self.in_rest_area = false;
        self.rest = None;
        self.reputation = None;
        self.character_preview.reset();
        self.clear_previews();
        self.creation_scene.reset();
        self.physical_input.clear();
        self.player_movement = gameplay::PlayerMovement::default();
        self.teleport_ground = gameplay::TeleportGroundWait::default();
        self.map_waypoint = None;
        self.waypoint_path.clear();
        self.current_zone = None;
        if let Some(ui) = self.errors_ui.as_mut() {
            ui.bind_mut().clear_errors()?;
            ui.set_visible(false);
        }
        self.world_camera.reset();
        self.world_lighting.reset();
        self.survival.reset();
        self.survival_wood.reset();
        self.furniture_picks.reset();
        self.survival_world_fields.reset(&mut self.world_objects);
        self.expire_survival_wood_anchors(f32::INFINITY);
        self.world_map_id = None;
        self.waiting_for_loading_position = false;
        self.entrance_bar.close();
        self.terrain_materials.reset();
        self.world_objects.reset();
        self.ground_detail.reset();
        self.horizon.reset();
        self.global_wmo.reset();
        self.wmo_collision.reset();
        self.spell_effects.reset();
        self.world.reset();
        self.replica.clear();
        self.replica.drain_changes();
        self.auras.reset();
        self.tooltips.reset();
        let terrain = self.terrain.reset();
        self.release_map_resource_caches();
        terrain
    }

    fn update_character_preview(&mut self, delta: f32) -> Result<(), String> {
        if self.account.session.screen != SessionScreen::CharacterSelect {
            self.character_preview.reset();
            return Ok(());
        }
        let startup = self.account.session.saved_token_startup();
        if startup == Some(game_engine_session::SavedTokenStartup::Failed) {
            return self.sync_character_select_startup(delta);
        }
        let selected = self
            .account
            .session
            .selected_index
            .and_then(|index| self.account.session.characters.get(index))
            .cloned();
        let drag = self.account_orbit_drag();
        let mut parent = self.to_gd().upcast::<Node3D>();
        match self
            .character_preview
            .sync(&mut parent, selected.as_ref(), self.world_minutes, drag)
        {
            Ok(()) if startup.is_some() => self.sync_character_select_startup(delta),
            Ok(()) => self.sync_character_select_reveal(delta),
            Err(error) => {
                if startup.is_some() {
                    self.account.session.fail_saved_token_startup(error.clone());
                    self.sync_character_select_startup(0.0)?;
                }
                if let Some(ui) = self.loading_ui.as_mut() {
                    ui.bind_mut().advance_loading(0, &error, delta)?;
                }
                Err(error)
            }
        }
    }

    /// Character select stays behind the loading screen until the campsite, and the
    /// selected character if any, are shown.
    fn character_scene_waiting(&self) -> bool {
        !self.character_preview.is_ready()
    }

    fn sync_character_select_reveal(&mut self, delta: f32) -> Result<(), String> {
        if self.account.session.screen != SessionScreen::CharacterSelect {
            return Ok(());
        }
        if self.character_scene_waiting() {
            use game_engine_ui_model::loading_component::LoadingArtwork;
            self.attach_loading_ui(LoadingArtwork::Glue)?;
            self.set_account_ui_visibility(SessionScreen::Loading);
            self.loading_ui
                .as_mut()
                .expect("loading UI attached")
                .bind_mut()
                .advance_loading(0, "Preparing character scene...", delta)?;
        } else {
            self.set_account_ui_visibility(SessionScreen::CharacterSelect);
        }
        Ok(())
    }

    /// Original account-scene orbit: left-drag motion scaled by camera sensitivity.
    fn account_orbit_drag(&self) -> glam::Vec2 {
        use game_engine_core::input_bindings_data::{BindingMouseButton, InputState};
        if !self.physical_input.mouse_pressed(BindingMouseButton::Left) {
            return glam::Vec2::ZERO;
        }
        game_engine_core::char_select_camera_data::scaled_orbit_delta(
            glam::Vec2::from_array(self.physical_input.motion()),
            self.client_options.camera.mouse_sensitivity,
        )
    }

    fn update_creation_scene(&mut self, delta: f32) -> Result<(), String> {
        if self.account.session.screen != SessionScreen::CharacterCreate {
            self.creation_scene.reset();
            return Ok(());
        }
        let drag = self.account_orbit_drag();
        let size = self
            .base()
            .get_viewport()
            .ok_or("Character creation scene has no viewport")?
            .get_visible_rect()
            .size;
        let mut parent = self.to_gd().upcast::<Node3D>();
        let (Some(state), Some(db)) = (self.creation.as_mut(), self.creation_catalog.as_ref())
        else {
            self.creation_scene.reset();
            return Ok(());
        };
        self.creation_scene.sync(
            &mut parent,
            state,
            db,
            size.x / size.y.max(1.0),
            drag,
            delta,
        )
    }

    fn show_account_screen(&mut self, screen: SessionScreen) -> Result<(), String> {
        self.close_game_menu();
        self.apply_screen_ui_layout(screen)?;
        if screen != SessionScreen::InWorld {
            self.encounter.clear();
            self.logout.clear();
            self.sync_logout_overlay()?;
        }
        if screen != SessionScreen::CharacterSelect {
            self.close_character_select_startup();
            let _span = profile::span(|| "screen.preview_reset".to_owned());
            self.character_preview.reset();
        }
        if screen != SessionScreen::InWorld
            && let Some(ui) = self.errors_ui.as_mut()
            && ui.is_visible()
        {
            ui.bind_mut().clear_errors()?;
        }
        let span = profile::span(|| format!("screen.attach {screen:?}"));
        match screen {
            SessionScreen::CharacterSelect => self.attach_character_ui()?,
            SessionScreen::CharacterCreate => self.attach_create_ui()?,
            SessionScreen::Loading => {
                let artwork = self.world_loading_artwork();
                self.attach_loading_ui(artwork)?;
            }
            SessionScreen::InWorld => self.attach_errors_ui()?,
            SessionScreen::GameMenu => {}
            SessionScreen::Login => {
                self.attach_login_ui()?;
                if let Some(ui) = self.character_ui.take() {
                    ui.free();
                }
                if let Some(ui) = self.create_ui.take() {
                    ui.free();
                }
                if let Some(ui) = self.loading_ui.take() {
                    ui.free();
                }
            }
        }
        drop(span);
        let _span = profile::span(|| "screen.startup_panel".to_owned());
        self.apply_startup_panel(screen)?;
        self.set_account_ui_visibility(screen);
        if self.account.session.saved_token_startup().is_none() {
            self.sync_character_select_reveal(0.0)?;
        }
        let name = GString::from(format!("{screen:?}").as_str());
        self.base_mut()
            .emit_signal("screen_requested", &[name.to_variant()]);
        Ok(())
    }

    fn set_account_ui_visibility(&mut self, screen: SessionScreen) {
        if let Some(ui) = self.errors_ui.as_mut() {
            ui.set_visible(screen == SessionScreen::InWorld);
        }
        let startup_pending = self.account.session.saved_token_startup().is_some();
        for (ui, target) in [
            (&mut self.login_ui, SessionScreen::Login),
            (&mut self.character_ui, SessionScreen::CharacterSelect),
            (&mut self.create_ui, SessionScreen::CharacterCreate),
            (&mut self.loading_ui, SessionScreen::Loading),
        ] {
            if let Some(ui) = ui {
                ui.set_visible(screen == target && !startup_pending);
            }
        }
    }

    fn attach_errors_ui(&mut self) -> Result<(), String> {
        if self.errors_ui.is_some() {
            return Ok(());
        }
        let mut ui = ui::RegistryUi::new_alloc();
        ui.set_name("UIErrors");
        self.base_mut().add_child(&ui);
        let result = ui.bind_mut().show_errors();
        if let Err(error) = result {
            ui.free();
            return Err(error);
        }
        ui.set_visible(self.account.session.screen == SessionScreen::InWorld);
        self.errors_ui = Some(ui);
        Ok(())
    }

    fn add_world_error(&mut self, error: &str) -> Result<(), String> {
        self.attach_errors_ui()?;
        self.errors_ui
            .as_mut()
            .expect("error UI attached")
            .bind_mut()
            .add_error(error)
    }

    fn add_world_info(&mut self, text: &str) -> Result<(), String> {
        self.attach_errors_ui()?;
        self.errors_ui
            .as_mut()
            .expect("error UI attached")
            .bind_mut()
            .add_info(text)
    }

    fn update_world_errors(&mut self, delta: f32) -> Result<(), String> {
        if self.account.session.screen == SessionScreen::InWorld
            && let Some(ui) = self.errors_ui.as_mut()
        {
            ui.bind_mut().tick_errors(delta)?;
        }
        Ok(())
    }

    fn attach_character_ui(&mut self) -> Result<(), String> {
        let state = self.load_character_select_state()?;
        let mut ui = ui::RegistryUi::new_alloc();
        self.base_mut().add_child(&ui);
        let error = ui.bind_mut().show_character_select();
        if !error.is_empty() {
            ui.free();
            return Err(error.to_string());
        }
        self.delete_confirmation.clear();
        let span = profile::span(|| "attach.campsites".to_owned());
        let campsites = self.campsites.wait().clone();
        drop(span);
        let result = campsites.and_then(|campsite| {
            self.campsite = CampsiteState {
                selected_id: self.campsite.selected_id.or(campsite.selected_id),
                ..campsite
            };
            let _span = profile::span(|| "attach.roster_state".to_owned());
            ui.bind_mut().set_state(state)?;
            let _span = profile::span(|| "attach.campsite_state".to_owned());
            ui.bind_mut().set_state(self.campsite.clone())?;
            self.mirror_session_game_modes()?;
            self.game_modes.enter();
            ui.bind_mut().set_state(self.game_modes.clone())
        });
        if let Err(error) = result {
            ui.free();
            return Err(error);
        }
        if let Some(previous) = self.character_ui.replace(ui.clone()) {
            previous.free();
        }
        ui.set_name("CharacterSelectUI");
        Ok(())
    }

    fn attach_create_ui(&mut self) -> Result<(), String> {
        let mut ui = ui::RegistryUi::new_alloc();
        self.base_mut().add_child(&ui);
        let error = ui.bind_mut().show_character_create();
        if !error.is_empty() {
            ui.free();
            return Err(error.to_string());
        }
        if let Some(previous) = self.create_ui.replace(ui.clone()) {
            previous.free();
        }
        ui.set_name("CharacterCreateUI");
        self.start_creation()
    }

    fn attach_loading_ui(
        &mut self,
        artwork: game_engine_ui_model::loading_component::LoadingArtwork,
    ) -> Result<(), String> {
        // LoadTerrain and Enter World may both publish Loading. Update the backdrop
        // when the destination arrives, but do not restart progress on the visible UI.
        if let Some(ui) = self.loading_ui.as_mut().filter(|ui| ui.is_visible()) {
            return ui.bind_mut().set_state(artwork);
        }
        let mut ui = ui::RegistryUi::new_alloc();
        self.base_mut().add_child(&ui);
        let result = ui.bind_mut().initialize_loading(artwork);
        if let Err(error) = result {
            ui.free();
            return Err(error);
        }
        if let Some(previous) = self.loading_ui.replace(ui.clone()) {
            previous.free();
        }
        ui.set_name("LoadingUI");
        Ok(())
    }

    fn attach_login_ui(&mut self) -> Result<(), String> {
        if self.login_ui.is_some() {
            return Ok(());
        }
        let viewport = self.base().get_viewport().ok_or("Client has no viewport")?;
        let size = viewport.get_visible_rect().size;
        let mut login = ui::create_login_ui(size.x, size.y)?;
        login.set_name("LoginUI");
        self.base_mut().add_child(&login);
        if let Some(name) = self.launcher_login_name.take() {
            login.bind_mut().prefill_login(&name, "")?;
        } else if self.is_development_realm() {
            let credentials = game_engine_core::client_options_data::load_login_credentials()
                .unwrap_or(game_engine_core::client_options_data::LoginCredentials {
                    username: "admin".into(),
                    password: "admin".into(),
                });
            login
                .bind_mut()
                .prefill_login(&credentials.username, &credentials.password)?;
        }
        self.login_ui = Some(login);
        Ok(())
    }

    fn import_model_scene(&mut self, path: &GString) -> Result<(Aabb, PackedInt32Array), String> {
        let (model, missing_textures) = assets::load_model_node(path)?;
        let bounds = match scene::collect_mesh_bounds(&model) {
            Ok(bounds) => bounds,
            Err(error) => {
                model.free();
                return Err(error);
            }
        };
        let mut container = Node3D::new_alloc();
        container.set_name("ModelScene");
        container.add_child(&model);
        if let Some(previous) = self.model_scene.take() {
            self.base_mut().remove_child(&previous);
            previous.free();
        }
        self.base_mut().add_child(&container);
        scene::attach_preview_camera(&mut container, bounds);
        scene::attach_preview_light(&mut container);
        self.model_scene = Some(container);
        if let Some(login) = self.login_ui.as_mut() {
            login.set_visible(false);
        }
        Ok((bounds, missing_textures))
    }
}

impl GameClient {
    /// Original login prefills credentials only for the development realm.
    fn is_development_realm(&self) -> bool {
        use game_engine_core::realm_preset_data::RealmPreset;
        RealmPreset::ALL
            .into_iter()
            .find(|preset| preset.matches_hostname(&self.server_hostname))
            .is_some_and(RealmPreset::is_dev)
    }
}

fn credential_field(credentials: &VarDictionary, name: &str) -> Result<String, String> {
    let value = credentials
        .get(name)
        .ok_or_else(|| format!("Missing login field {name}"))?;
    let value = value
        .try_to::<GString>()
        .map_err(|_| format!("Invalid login field type {name}"))?;
    Ok(value.to_string())
}

/// Campsite selector entries from the authored Warband catalog, panel closed.
/// The authored campsites, the first selected.
fn authored_campsites(data_root: &std::path::Path) -> Result<CampsiteState, String> {
    use game_engine_core::warband_scene_data::{read_authored_catalog, read_texture_kit_art};
    let catalog = read_authored_catalog(data_root)?;
    let kits: Vec<u32> = catalog
        .scenes
        .iter()
        .map(|scene| scene.texture_kit)
        .collect();
    let art = read_texture_kit_art(data_root, &kits)?;
    Ok(CampsiteState {
        selected_id: catalog.scenes.first().map(|scene| scene.id),
        scenes: catalog
            .scenes
            .iter()
            .map(|scene| CampsiteEntry {
                id: scene.id,
                name: scene.name.clone(),
                preview_image: art.get(&scene.texture_kit).map(|art| CampsitePreview {
                    fdid: art.fdid,
                    tex_coords: art.tex_coords,
                }),
            })
            .collect(),
        panel_visible: false,
        page: 0,
    })
}

/// Profile label of an account event; kinds not named here are "other".
fn account_event_kind(event: &AccountEvent) -> String {
    match event {
        AccountEvent::Screen(screen) => format!("Screen({screen:?})"),
        AccountEvent::LoadTerrain(_) => "LoadTerrain".into(),
        AccountEvent::NewWorld(_) => "NewWorld".into(),
        AccountEvent::Combat(_) => "Combat".into(),
        AccountEvent::Replication(_) => "Replication".into(),
        AccountEvent::Npc(account::NpcMessage::Inventory(_)) => "Npc(Inventory)".into(),
        AccountEvent::Npc(account::NpcMessage::Equipment(_)) => "Npc(Equipment)".into(),
        AccountEvent::Npc(account::NpcMessage::InventoryChanged(_)) => {
            "Npc(InventoryChanged)".into()
        }
        AccountEvent::Npc(_) => "Npc".into(),
        _ => "other".into(),
    }
}
