//! Dev-tool requests answered from the live native client, in the original engine's
//! response text: `status network|sound|terrain` (src/ipc/format_status.rs,
//! src/ipc/format_terrain.rs), `map position` (src/ipc/format.rs), `camera set`
//! (src/ipc/plugin/camera_direction.rs), `hover` (src/ipc/plugin/hover.rs) and
//! `movement forward|stop` (src/ipc/plugin.rs).
use game_engine_network::{
    game_state_enum::GameState,
    ipc_wire::{Request, Response},
};
use godot::{
    classes::{AudioStreamPlayer, AudioStreamPlayer3D, InputEventMouseMotion},
    prelude::*,
};
use shared::components::Npc;

use crate::process_memory_status::current_process_memory_kb;

/// Height above an NPC's origin (its feet) that `hover --npc` aims at, in yards.
const NPC_AIM_HEIGHT: f32 = 1.0;

impl crate::GameClient {
    /// Requests the client answers, now or once the server replies; others come back.
    pub(crate) fn client_request(
        &mut self,
        request: Request,
        reply: super::Reply,
    ) -> Result<(), (Request, super::Reply)> {
        let (request, reply) = match self.lfg_request(request, reply) {
            Ok(()) => return Ok(()),
            Err(unserved) => unserved,
        };
        let (request, reply) = match self.trade_request(request, reply) {
            Ok(()) => return Ok(()),
            Err(unserved) => unserved,
        };
        match self.dev_request(request) {
            Ok(response) => {
                reply.send(response);
                Ok(())
            }
            Err(request) => Err((request, reply)),
        }
    }

    /// The dev-tool request's response, or the request when the client does not serve it.
    pub(crate) fn dev_request(&mut self, request: Request) -> Result<Response, Request> {
        let answer = match request {
            Request::NetworkStatus => Ok(self.network_status()),
            Request::SoundStatus => Ok(self.sound_status()),
            Request::TerrainStatus => Ok(self.terrain_status()),
            Request::MapPosition => self.map_position(),
            Request::MovementTraceStart => {
                self.movement_trace.start();
                Ok("movement trace started".into())
            }
            Request::MovementTrace => self.movement_trace.json(),
            Request::ProbeGround { feet, direction } => self.probe_ground(feet, direction),
            Request::SetCameraDirection {
                yaw_degrees,
                pitch_degrees,
            } => self.set_camera_direction(yaw_degrees, pitch_degrees),
            Request::ScriptedMovementForward {
                duration_secs,
                heading_degrees,
            } => self.start_scripted_movement(duration_secs, heading_degrees),
            Request::ScriptedMovementStop => {
                self.scripted_movement.stop();
                Ok("scripted movement stopped".into())
            }
            Request::HoverAt { x, y } => self.hover_at(Vector2::new(x, y)),
            Request::ExportScene { output_path } => {
                let semantic = self
                    .semantic_scene()
                    .map(|scene| scene.as_ref().map(crate::scene_export::snapshot));
                return Ok(super::export_scene(
                    &self.base().clone().upcast(),
                    semantic,
                    &output_path,
                ));
            }
            Request::HoverNpc { name } => self
                .npc_screen_point(&name)
                .and_then(|point| self.hover_at(point)),
            Request::HoverGameObject { entry } => self
                .game_object_screen_point(entry)
                .and_then(|point| self.hover_at(point)),
            request => return self.world_request(request),
        };
        Ok(match answer {
            Ok(text) => Response::Text(text),
            Err(error) => Response::Error(error),
        })
    }

    fn in_world(&self) -> bool {
        self.automation_game_state() == GameState::InWorld
    }

    fn network_status(&self) -> String {
        let link = self.account.link.as_ref();
        let connected = link.is_some_and(|link| link.connected);
        format!(
            "server_addr: {}\ngame_state: {:?}\nconnected: {}\nconnected_links: {}\nlocal_client_id: {}\nzone_id: {}\nremote_entities: {}\nlocal_players: {}\nchat_messages: {}",
            link.map_or_else(|| "-".into(), |link| link.server.to_string()),
            self.automation_game_state(),
            connected,
            usize::from(connected),
            link.map_or_else(|| "-".into(), |link| link.client_id.to_string()),
            self.current_zone_id().unwrap_or(0),
            self.replica.len(),
            usize::from(self.world.local_player_id().is_some()),
            self.chat.model.log.messages.len(),
        )
    }

    fn sound_status(&self) -> String {
        let options = &self.client_options.sound;
        let ambient = self
            .sound
            .as_ref()
            .is_some_and(|sound| sound.bind().ambient_playing());
        format!(
            "enabled: {}\nmuted: {}\nmaster_volume: {:.2}\nambient_volume: {:.2}\nambient_entities: {}\nactive_sinks: {}",
            self.sound.is_some(),
            options.muted,
            options.master_volume,
            options.ambient_volume,
            usize::from(ambient),
            self.playing_audio_players(),
        )
    }

    /// Audio players under the client that are playing: music, ambience, effects,
    /// footsteps and spell sounds.
    fn playing_audio_players(&self) -> usize {
        let client = self.base();
        let flat = client
            .find_children_ex("*")
            .type_("AudioStreamPlayer")
            .owned(false)
            .done()
            .iter_shared()
            .filter_map(|node| node.try_cast::<AudioStreamPlayer>().ok())
            .filter(|player| player.is_playing())
            .count();
        let spatial = client
            .find_children_ex("*")
            .type_("AudioStreamPlayer3D")
            .owned(false)
            .done()
            .iter_shared()
            .filter_map(|node| node.try_cast::<AudioStreamPlayer3D>().ok())
            .filter(|player| player.is_playing())
            .count();
        flat + spatial
    }

    /// The streamed map's request and tile state, this process's memory and the native
    /// model and material caches. Tiles are loaded once parsed: their heights and areas
    /// answer lookups (the original's heightmap tiles). The original's Bevy asset-store
    /// counters (images, meshes, M2 and effect materials, composited textures, model
    /// byte estimates) have no native store and are not reported.
    fn terrain_status(&self) -> String {
        let state = self.terrain.state();
        let memory = current_process_memory_kb();
        let primary = self
            .terrain
            .primary_tile()
            .map_or_else(|| "-".into(), |(y, x)| format!("{y},{x}"));
        let (terrain_materials, water_materials) = self.terrain_materials.material_counts();
        let performance = godot::classes::Performance::singleton();
        let monitor = |value: godot::classes::performance::Monitor| performance.get_monitor(value);
        format!(
            "map_name: {}\ninitial_tile: {primary}\nload_radius: {}\ninitial_tiles: {}\nloaded_tiles: {}\npending_tiles: {}\nfailed_tiles: {}\nserver_requested_tiles: {}\nheightmap_tiles: {}\nprocess_rss_kb: {}\nprocess_anon_kb: {}\nprocess_data_kb: {}\nprocess_swap_kb: {}\nm2_model_cache_entries: {}\nterrain_material_assets: {terrain_materials}\nwater_material_assets: {water_materials}\nworld_objects_spawned: {}\nworld_objects_pending: {}\nworld_model_cache_entries: {}\nworld_wmo_cache_entries: {}\nworld_surface_cells: {}\nworld_surface_wmo_cells: {}\nassets_batch_mesh_entries: {}\nassets_merged_mesh_entries: {}\nassets_texture_entries: {}\nassets_scenery_material_entries: {}\nassets_fade_material_entries: {}\nassets_shader_entries: {}\ngodot_memory_static_kb: {:.0}\ngodot_object_count: {:.0}\ngodot_resource_count: {:.0}\ngodot_node_count: {:.0}\ngodot_orphan_node_count: {:.0}\nrender_objects_in_frame: {:.0}\nrender_primitives_in_frame: {:.0}\nrender_draw_calls_in_frame: {:.0}\nrender_texture_mem_kb: {:.0}",
            state.map.as_deref().unwrap_or("-"),
            crate::terrain::streaming::LOAD_RADIUS,
            self.terrain.initial_tiles().len(),
            state.parsed_tiles.len(),
            state.pending_tiles.len(),
            state.failures.len(),
            self.terrain.requested_tile_count(),
            state.parsed_tiles.len(),
            memory.rss_kb,
            memory.anon_kb,
            memory.data_kb,
            memory.swap_kb,
            crate::assets::creature::model_cache_entries(),
            self.world_objects.spawned_count(),
            self.world_objects.pending_count(),
            self.world_objects.cache_counts().0,
            self.world_objects.cache_counts().1,
            self.world_objects.cache_counts().2,
            self.world_objects.cache_counts().3,
            crate::assets::mesh_cache_counts().0,
            crate::assets::mesh_cache_counts().1,
            crate::assets::material::cache_counts().0,
            crate::assets::material::cache_counts().1,
            crate::assets::material::cache_counts().2,
            crate::assets::material::cache_counts().3,
            monitor(godot::classes::performance::Monitor::MEMORY_STATIC) / 1024.0,
            monitor(godot::classes::performance::Monitor::OBJECT_COUNT),
            monitor(godot::classes::performance::Monitor::OBJECT_RESOURCE_COUNT),
            monitor(godot::classes::performance::Monitor::OBJECT_NODE_COUNT),
            monitor(godot::classes::performance::Monitor::OBJECT_ORPHAN_NODE_COUNT),
            monitor(godot::classes::performance::Monitor::RENDER_TOTAL_OBJECTS_IN_FRAME),
            monitor(godot::classes::performance::Monitor::RENDER_TOTAL_PRIMITIVES_IN_FRAME),
            monitor(godot::classes::performance::Monitor::RENDER_TOTAL_DRAW_CALLS_IN_FRAME),
            monitor(godot::classes::performance::Monitor::RENDER_TEXTURE_MEM_USED) / 1024.0,
        )
    }

    /// `format_map_position`. The native client has no death state, so no graveyard
    /// marker.
    pub(super) fn map_position(&self) -> Result<String, String> {
        let origin = self
            .world
            .local_player_transform()
            .ok_or("map position requires a local player")?
            .origin;
        let waypoint = self
            .map_waypoint
            .map_or_else(|| "-".into(), |(x, y)| format!("{x:.2},{y:.2}"));
        Ok(format!(
            "zone_id: {}\nposition: {:.2},{:.2}\nwaypoint: {waypoint}\ngraveyard_marker: -",
            self.current_zone_id().unwrap_or(0),
            origin.x,
            origin.z
        ))
    }

    fn set_camera_direction(
        &mut self,
        yaw_degrees: Option<f32>,
        pitch_degrees: Option<f32>,
    ) -> Result<String, String> {
        if !self.in_world() {
            return Err("camera direction requires InWorld".into());
        }
        if self.world_camera.camera().is_none() {
            return Err("no active in-world camera".into());
        }
        self.world_camera
            .set_direction_degrees(yaw_degrees, pitch_degrees)?;
        Ok(format!(
            "camera yaw={:.3} pitch={:.3} degrees",
            self.world_camera.yaw().to_degrees(),
            self.world_camera.pitch().to_degrees()
        ))
    }

    fn start_scripted_movement(
        &mut self,
        duration_secs: f32,
        heading_degrees: Option<f32>,
    ) -> Result<String, String> {
        if !self.in_world() {
            return Err("scripted movement requires InWorld".into());
        }
        self.scripted_movement
            .start(duration_secs, heading_degrees)?;
        // The original clears the map waypoint only once the run is accepted.
        self.map_waypoint = None;
        Ok("scripted movement started".into())
    }

    /// Window position of the nearest NPC named `name` in front of the world camera.
    fn npc_screen_point(&self, name: &str) -> Result<Vector2, String> {
        let camera = self
            .world_camera
            .camera()
            .ok_or("no active in-world camera")?;
        let eye = camera.get_global_position();
        self.replica
            .units()
            .filter(|unit| {
                unit.get::<Npc>()
                    .is_some_and(|npc| npc.name.eq_ignore_ascii_case(name))
            })
            .filter_map(|unit| {
                let aim = self.world.unit_node(unit.server_id)?.get_global_position()
                    + Vector3::UP * NPC_AIM_HEIGHT;
                (!camera.is_position_behind(aim))
                    .then(|| (aim.distance_squared_to(eye), camera.unproject_position(aim)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, point)| point)
            .ok_or_else(|| format!("no NPC named {name} in view"))
    }

    /// Window position, at the middle of its model's height, of the game object with
    /// template `entry` in front of the world camera nearest the player (the one `quest
    /// interact --gameobject` uses), else nearest the camera.
    fn game_object_screen_point(&self, entry: u32) -> Result<Vector2, String> {
        let camera = self
            .world_camera
            .camera()
            .ok_or("no active in-world camera")?;
        let eye = self
            .world
            .local_player_transform()
            .map_or_else(|| camera.get_global_position(), |player| player.origin);
        self.replica
            .units()
            .filter(|unit| {
                unit.get::<shared::protocol::GameObjectInfo>()
                    .is_some_and(|info| info.entry == entry)
            })
            .filter_map(|unit| {
                let base = self.game_objects.position(unit.server_id)?;
                let aim = self
                    .game_objects
                    .icon_anchor(unit.server_id)
                    .map_or(base, |top| (base + top) * 0.5);
                (!camera.is_position_behind(aim))
                    .then(|| (aim.distance_squared_to(eye), camera.unproject_position(aim)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, point)| point)
            .ok_or_else(|| format!("no game object with entry {entry} in view"))
    }

    /// Moves the pointer to `point` through the root window's input, so hover-driven UI
    /// (unit and frame tooltips) follows it until a real pointer event moves it.
    fn hover_at(&self, point: Vector2) -> Result<String, String> {
        let mut root = self.base().get_tree().get_root();
        let size = root.get_visible_rect().size;
        if point.x < 0.0 || point.y < 0.0 || point.x > size.x || point.y > size.y {
            return Err(format!(
                "({:.0}, {:.0}) is outside the window",
                point.x, point.y
            ));
        }
        let mut motion = InputEventMouseMotion::new_gd();
        motion.set_position(point);
        motion.set_global_position(point);
        // This runs inside the client's process; the client's own input handler sees
        // the event after it returns.
        root.call_deferred("push_input", &[motion.to_variant(), true.to_variant()]);
        Ok(format!("cursor at ({:.0}, {:.0})", point.x, point.y))
    }
}
