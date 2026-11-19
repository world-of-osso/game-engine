//! In-world World Map (docs/specs/world-map.md) over the shared view model: the
//! `ToggleWorldMap` binding (M) opens the player's zone; right-click or wheel-down
//! on the canvas zooms out, left-click or wheel-up zooms into the map under the
//! cursor, breadcrumbs jump up the hierarchy, and Escape or M closes it. Keyboard
//! movement keeps working while it is open, like the Retail windowed map.

use std::collections::{HashMap, HashSet};

use game_engine_core::input_bindings_data::InputAction;
use game_engine_session::SessionScreen;
use game_engine_ui_model::quest_area_data::quest_area_overlay;
use game_engine_ui_model::world_map_frame_component::{
    MapPin, MapPinType, PANEL_SLOT, QUEST_AREA_TEXTURE_SIZE, QuestMapPanel, WORLD_MAP_CLOSE_BUTTON,
    WORLD_MAP_MAXIMIZE_BUTTON, WorldMapClick, WorldMapDisplay, WorldMapFrameState, WorldMapLayout,
    world_map_frame_screen, world_map_texture_fdids,
};
use game_engine_ui_model::world_map_view_data::{
    MapVignette, WorldMapData, WorldMapPlayer, WorldMapRequest, engine_to_world, player_map,
    world_map_frame_state, zoom_in, zoom_out,
};
use godot::classes::{InputEvent, InputEventMouseButton, InputEventMouseMotion};
use godot::global::MouseButton;
use godot::prelude::*;

use crate::frame_error::FrameError;
use crate::{GameClient, ui::RegistryUi};

mod state;

const DB2_DIR: &str = "db2/active";

/// Map navigation and the open frame.
#[derive(Default)]
pub(crate) struct WorldMap {
    pub(crate) ui: Option<Gd<RegistryUi>>,
    data: Option<Result<WorldMapData, String>>,
    /// Displayed `UiMap`.
    map_id: u32,
    /// Cursor on the canvas, as a map UV.
    hovered: Option<[f32; 2]>,
    /// Whether each texture FDID is on disk (copied out of local CASC if needed).
    available: HashMap<u32, bool>,
    /// Art tiles of the displayed map missing from local CASC.
    missing_tiles: usize,
    /// Saved top-left in logical UI units; None uses Wide slot.
    position: Option<[f32; 2]>,
    drag: Option<WindowDrag>,
    /// Objective area polygons last drawn into the overlay texture.
    drawn_areas: Option<Vec<Vec<[f32; 2]>>>,
    drawn_selection: Option<u32>,
    /// Maximized or windowed (like Retail's `miniWorldMap` CVar it survives closing
    /// the map, this session only) and the quest panel's page.
    display: WorldMapDisplay,
    /// Quest panel textures already looked up in local CASC.
    panel_textures: HashSet<u32>,
}

impl WorldMap {
    pub fn is_open(&self) -> bool {
        self.ui.is_some()
    }

    pub(super) fn quest_log_is_open(&self) -> bool {
        self.is_open() && !self.display.maximized
    }

    pub(super) fn data(&self) -> Option<&WorldMapData> {
        self.data.as_ref()?.as_ref().ok()
    }

    fn reset_position(&mut self) {
        self.position = None;
        self.drag = None;
    }
}

/// The windowed frame at its saved top-left, else the left panel slot, clamped on
/// screen; the maximized frame is centred and does not move.
fn placed_map_layout(
    viewport: [f32; 2],
    saved: Option<[f32; 2]>,
    maximized: bool,
) -> WorldMapLayout {
    let mut layout = WorldMapLayout::new(viewport, maximized, !maximized);
    if maximized {
        return layout;
    }
    let [_, _, width, height] = layout.frame_rect();
    let [x, y] = saved.unwrap_or(PANEL_SLOT);
    layout.origin = [
        x.clamp(0.0, (viewport[0] - width).max(0.0)),
        y.clamp(0.0, (viewport[1] - height).max(0.0)),
    ];
    layout
}

pub(crate) fn title_hit(
    rect: [f32; 4],
    physical: Vector2,
    scale: f32,
    buttons: &[[f32; 4]],
) -> bool {
    let point = physical / scale;
    let [x, y, width, _] = rect;
    point.x >= x
        && point.x <= x + width
        && point.y >= y
        && point.y <= y + 24.0
        && !buttons.iter().any(|rect| inside(*rect, point))
}

pub(crate) struct WindowDrag {
    grab: Vector2,
}

impl WindowDrag {
    pub(crate) fn begin(point: Vector2, origin: [f32; 2]) -> Self {
        Self {
            grab: point - Vector2::new(origin[0], origin[1]),
        }
    }

    pub(crate) fn position(&self, point: Vector2, viewport: [f32; 2], size: [f32; 2]) -> [f32; 2] {
        let target = point - self.grab;
        [
            target.x.clamp(0.0, (viewport[0] - size[0]).max(0.0)),
            target.y.clamp(0.0, (viewport[1] - size[1]).max(0.0)),
        ]
    }
}

/// The objective area overlay for map-UV polygons, at `QUEST_AREA_TEXTURE_SIZE`.
fn quest_area_pixels(
    areas: &[Vec<[f32; 2]>],
    art: &game_engine_core::quest_area_data::QuestAreaArt,
) -> Vec<u8> {
    let [width, height] = QUEST_AREA_TEXTURE_SIZE;
    let polygons: Vec<Vec<[f32; 2]>> = areas
        .iter()
        .map(|area| {
            area.iter()
                .map(|[u, v]| [u * width as f32, v * height as f32])
                .collect()
        })
        .collect();
    quest_area_overlay(width, height, &polygons, art, false)
}

fn canvas_uv(layout: &WorldMapLayout, point: Vector2) -> Option<[f32; 2]> {
    let [x, y, w, h] = layout.canvas_rect();
    let uv = [(point.x - x) / w, (point.y - y) / h];
    uv.iter()
        .all(|value| (0.0..=1.0).contains(value))
        .then_some(uv)
}

fn inside([x, y, w, h]: [f32; 4], point: Vector2) -> bool {
    point.x >= x && point.x <= x + w && point.y >= y && point.y <= y + h
}

/// Whether the pointer is over the map (anywhere while maximized: the `BlackoutFrame`
/// takes the mouse, Blizzard_WorldMap.xml:30) and its canvas UV.
fn map_pointer(
    layout: &WorldMapLayout,
    physical: Vector2,
    scale: f32,
    maximized: bool,
) -> (bool, Option<[f32; 2]>) {
    let logical = physical / scale;
    (
        maximized || inside(layout.frame_rect(), logical),
        canvas_uv(layout, logical),
    )
}

#[cfg(test)]
mod pointer_tests {
    use super::*;

    #[test]
    fn map_title_drag_clamps_at_effective_scale_without_grabbing_buttons_or_canvas() {
        let viewport = [1280.0, 720.0];
        let layout = placed_map_layout(viewport, None, false);
        let [x, y, width, height] = layout.frame_rect();
        assert_eq!([x, y], PANEL_SLOT);
        let scale = 1.25;
        let title = Vector2::new(x + 100.0, y + 12.0);
        let button = [x + 90.0, y + 3.0, 40.0, 20.0];
        assert!(!title_hit(
            layout.frame_rect(),
            title * scale,
            scale,
            &[button]
        ));
        assert!(title_hit(layout.frame_rect(), title * scale, scale, &[]));
        let canvas = layout.canvas_rect();
        assert!(!title_hit(
            layout.frame_rect(),
            Vector2::new(canvas[0] + 10.0, canvas[1] + 10.0) * scale,
            scale,
            &[]
        ));
        let drag = WindowDrag::begin(title, layout.origin);
        let moved = drag.position(Vector2::new(4000.0, 4000.0), viewport, [width, height]);
        assert_eq!(moved, [viewport[0] - width, viewport[1] - height]);
        let smaller = placed_map_layout([900.0, 600.0], Some(moved), false);
        let [sx, sy, sw, sh] = smaller.frame_rect();
        assert_eq!([sx, sy], [(900.0 - sw).max(0.0), (600.0 - sh).max(0.0)]);
    }

    #[test]
    fn reset_repositions_an_already_open_map_to_wide_slot() {
        let mut map = WorldMap::default();
        map.position = Some([15.0, 20.0]);
        let viewport = [1280.0, 720.0];
        assert_ne!(
            placed_map_layout(viewport, map.position, false).origin,
            placed_map_layout(viewport, None, false).origin
        );
        map.reset_position();
        assert_eq!(
            placed_map_layout(viewport, map.position, false).origin,
            placed_map_layout(viewport, None, false).origin
        );
    }

    #[test]
    fn scaled_physical_map_pointer_hits_logical_canvas_and_frame() {
        let layout = WorldMapLayout::new([2560.0, 1440.0], false, true);
        let [x, y, w, h] = layout.canvas_rect();
        let center = Vector2::new(x + w * 0.5, y + h * 0.5);
        let (inside_frame, uv) = map_pointer(&layout, center * 0.5, 0.5, false);
        assert!(inside_frame);
        assert_eq!(uv, Some([0.5, 0.5]));
        assert_eq!(
            map_pointer(&layout, Vector2::ZERO, 0.5, false),
            (false, None)
        );
        // The maximized map's blackout covers the screen.
        let maximized = WorldMapLayout::new([2560.0, 1440.0], true, false);
        assert_eq!(
            map_pointer(&maximized, Vector2::ZERO, 0.5, true),
            (true, None)
        );
    }

    /// Retail windowed sizes (Blizzard_WorldMap.lua:95-97, QuestLogOwnerMixin.lua:166):
    /// 702×534, 333 wider with the quest log; maximized keeps the windowed map aspect
    /// at the viewport height (Blizzard_WorldMap.lua:438-451).
    #[test]
    fn windowed_map_has_retail_size_and_maximize_fills_the_height() {
        let viewport = [1920.0, 1080.0];
        let windowed = placed_map_layout(viewport, None, false);
        assert_eq!(windowed.frame_rect(), [16.0, 116.0, 1035.0, 534.0]);
        let maximized = placed_map_layout(viewport, None, true);
        let [x, y, width, height] = maximized.frame_rect();
        assert_eq!([width, height], [1522.0, 1080.0]);
        assert_eq!([x, y], [199.0, 0.0]);
        let [_, _, canvas_w, canvas_h] = maximized.canvas_rect();
        assert_eq!([canvas_w, canvas_h], [1517.0, 1011.0]);
    }
}

impl GameClient {
    fn world_map_viewport(&self) -> [f32; 2] {
        let size = self
            .base()
            .get_viewport()
            .map(|viewport| viewport.get_visible_rect().size)
            .unwrap_or_default();
        let scale = self.effective_ui_scale();
        [size.x / scale, size.y / scale]
    }

    fn world_map_player(&self) -> Option<WorldMapPlayer> {
        let transform = self.world.local_player_transform()?;
        let origin = transform.origin;
        let session = &self.account.session;
        let race = session
            .characters
            .iter()
            .find(|entry| Some(entry.character_id) == session.selected_character_id)
            .map(|entry| entry.race);
        Some(WorldMapPlayer {
            map_id: self.world_map_id?,
            position: engine_to_world([origin.x, origin.y, origin.z]),
            yaw: self.world.local_player_facing()?,
            faction: race.and_then(|race| self.world_map.data()?.race_faction(race)),
        })
    }

    /// The `onWorldMap` vignettes near the player; none until the catalogs load.
    fn world_map_vignettes(&self) -> Result<Vec<MapVignette>, String> {
        let (Some(rows), Some(map_id)) = (self.minimap.vignette_rows(), self.world_map_id) else {
            return Ok(Vec::new());
        };
        let sightings = crate::vignettes::sightings(&self.replica, rows)?;
        Ok(crate::vignettes::map_vignettes(map_id, &sightings))
    }

    fn world_map_view(&self) -> Option<WorldMapFrameState> {
        let data = self.world_map.data()?;
        let player = self.world_map_player();
        let vignettes = self
            .world_map_vignettes()
            .inspect_err(|error| {
                godot_error!("World map vignettes: {error}");
            })
            .unwrap_or_default();
        let ordinary_quests: Vec<_> = self
            .account
            .quests
            .map_entries()
            .into_iter()
            .filter(|entry| !self.account.quests.is_world_quest(entry.quest_id))
            .collect();
        let mut state = world_map_frame_state(
            data,
            WorldMapRequest {
                visible: true,
                viewport: self.world_map_viewport(),
                map_id: self.world_map.map_id,
                hovered: self.world_map.hovered,
                player: player.as_ref(),
                quests: &ordinary_quests,
                // QuestBlobDataProvider Refresh adds the hovered quest to super-tracking.
                // Both use the native source's unchanged fill128/border192.
                quest_areas: &self.account.quests.map_objective_areas(&self.quests.ui),
                vignettes: &vignettes,
            },
        );
        let now = crate::account::quest_local_unix();
        state
            .pins
            .extend(game_engine_ui_model::world_quest_ui::map_pins(
                &data.catalog,
                state.map_id,
                &self.account.quests,
                now,
            ));
        state
            .pins
            .extend(game_engine_ui_model::survival_story::story_map_pins(
                &data.catalog,
                state.map_id,
                self.survival_story_pois(),
            ));
        self.update_map_pin_tooltip(&mut state, now);
        state.highlighted_quest = self.quests.ui.highlighted.or(self.quests.ui.super_tracked);
        state
            .pins
            .extend(self.world_map_quest_offer_pins(&data.catalog, state.map_id));
        if let Some(corpse) = self.death_flow.corpse()
            && let Some([x, y]) = data.catalog.map_position(
                state.map_id,
                u32::from(corpse.map_id),
                engine_to_world([corpse.x, corpse.y, corpse.z]),
            )
        {
            state.pins.push(MapPin {
                pin_type: MapPinType::Corpse,
                quest_id: None,
                label: "Corpse".into(),
                badge: String::new(),
                x,
                y,
            });
        }
        for stash in &self.survival_health.stashes.stashes {
            let at = &stash.position;
            if let Some([x, y]) = data.catalog.map_position(
                state.map_id,
                u32::from(at.map_id),
                engine_to_world([at.x, at.y, at.z]),
            ) {
                state.pins.push(MapPin {
                    pin_type: MapPinType::Corpse,
                    quest_id: None,
                    label: game_engine_ui_model::survival_stashes::stash_pin_label(stash),
                    badge: String::new(),
                    x,
                    y,
                });
            }
        }
        Some(state)
    }

    fn update_map_pin_tooltip(&self, state: &mut WorldMapFrameState, now: i64) {
        use game_engine_ui_model::{survival_story::story_area_poi_name_at, world_quest_ui};
        let Some(uv) = self.world_map.hovered else {
            return;
        };
        let layout = WorldMapLayout::new(state.viewport, self.world_map.display.maximized, true);
        let [_, _, w, h] = layout.canvas_rect();
        let [x, y] = [
            (uv[0] * w + 18.).min((w - 300.).max(0.)),
            (uv[1] * h + 18.).min((h - 160.).max(0.)),
        ];
        if let Some(name) = story_area_poi_name_at(&state.pins, uv, [w, h]) {
            state.world_quest_tooltip = Some(
                game_engine_ui_model::tooltip_presentation::TooltipPresentation {
                    visible: true,
                    x,
                    y,
                    title: name.into(),
                    ..Default::default()
                },
            );
            return;
        }
        let hovered = world_quest_ui::pin_at(&state.pins, uv, [w, h]);
        let quest = hovered.and_then(|id| {
            self.account
                .quests
                .world_quests
                .iter()
                .find(|q| q.quest_id == id)
        });
        if let Some(quest) = quest {
            state.world_quest_tooltip = Some(world_quest_ui::tooltip(
                quest,
                now + self.account.quests.server_clock_offset,
                [x, y],
            ));
        }
    }

    fn world_map_quest_offer_pins(
        &self,
        catalog: &game_engine_ui_model::ui_map_data::UiMapCatalog,
        map_id: u32,
    ) -> Vec<MapPin> {
        let Some(world_map) = self.world_map_id else {
            return Vec::new();
        };
        self.account
            .quests
            .giver_status
            .iter()
            .filter_map(|(&unit, &status)| {
                let position = self
                    .replica
                    .unit(unit)?
                    .get::<shared::components::Position>()?;
                game_engine_ui_model::world_map_view_data::quest_offer_pin(
                    catalog,
                    map_id,
                    &self.npc_name(unit),
                    status,
                    (
                        world_map,
                        engine_to_world([position.x, position.y, position.z]),
                    ),
                )
            })
            .collect()
    }

    pub(super) fn load_world_map_data(&mut self) -> Result<(), String> {
        if self.world_map.data.is_none() {
            let dir = self.data_root.join(DB2_DIR);
            self.world_map.data = Some(WorldMapData::load(&dir));
        }
        match self.world_map.data.as_ref() {
            Some(Err(error)) => Err(format!("World map data: {error}")),
            _ => Ok(()),
        }
    }

    /// Copy every texture the state draws out of local CASC; record which exist.
    pub(super) fn cache_world_map_textures(&mut self, state: &WorldMapFrameState) {
        let unknown: Vec<u32> = world_map_texture_fdids(state)
            .into_iter()
            .filter(|fdid| !self.world_map.available.contains_key(fdid))
            .collect();
        if unknown.is_empty() {
            return;
        }
        let resolver = crate::assets::creature::local_resolver(&self.data_root);
        let textures = self.data_root.join("textures");
        for fdid in unknown {
            let path = textures.join(format!("{fdid}.blp"));
            let found = match resolver.ensure_cached(fdid, &path) {
                Ok(file) => {
                    let found = file.is_some() || path.exists();
                    if !found {
                        godot_warn!("World map texture FDID {fdid} is not in local CASC");
                    }
                    found
                }
                Err(error) => {
                    godot_warn!("{error}");
                    false
                }
            };
            self.world_map.available.insert(fdid, found);
        }
    }

    /// Copy the quest panel's textures (quest log art) out of local CASC; a missing one
    /// is reported and left undrawn, like the Quest Log window.
    fn cache_quest_panel_textures(&mut self, state: &WorldMapFrameState) {
        if state.quest_panel.is_none() {
            return;
        }
        let panel_only = WorldMapFrameState {
            tiles: Vec::new(),
            highlight: None,
            ..state.clone()
        };
        let chrome = world_map_texture_fdids(&panel_only);
        let new: Vec<u32> = crate::quests::screen_texture_fdids(panel_only, world_map_frame_screen)
            .into_iter()
            .filter(|fdid| !chrome.contains(fdid) && self.world_map.panel_textures.insert(*fdid))
            .collect();
        if new.is_empty() {
            return;
        }
        let resolver = crate::assets::creature::local_resolver(&self.data_root);
        for fdid in new {
            let path = self.data_root.join("textures").join(format!("{fdid}.blp"));
            if !path.exists() {
                match resolver.ensure_cached(fdid, &path) {
                    Ok(Some(_)) => {}
                    Ok(None) => {
                        godot_warn!("Quest panel texture FDID {fdid} is not in local CASC");
                    }
                    Err(error) => {
                        godot_warn!("{error}");
                    }
                }
            }
        }
    }

    /// The view model restricted to textures on disk: art missing from the local
    /// install stays black instead of failing the frame.
    fn drawable_world_map(&mut self) -> Result<WorldMapFrameState, String> {
        let mut state = self.world_map_view().ok_or("World map data not loaded")?;
        state.maximized = self.world_map.display.maximized;
        state.nav_overflow_open = self.world_map.display.nav_overflow_open;
        if let Some(id) = self.world_map.display.nav_menu {
            let catalog = &self
                .world_map
                .data()
                .ok_or("World map data not loaded")?
                .catalog;
            let items = catalog.nav_dropdown_maps(id).iter().filter_map(|id| {
                let map = catalog.map(*id)?;
                Some((map.id, map.name.clone()))
            });
            state.nav_menu = Some((id, items.collect()));
        }
        state.quest_panel = (!state.maximized).then(|| QuestMapPanel {
            log: self.quest_map_log(),
            details: self.world_map.display.quest_details,
        });
        self.cache_world_map_textures(&state);
        self.cache_quest_panel_textures(&state);
        let available = |fdid: &u32| self.world_map.available.get(fdid) == Some(&true);
        let tiles = state.tiles.len();
        state.tiles.retain(|tile| available(&tile.fdid));
        self.world_map.missing_tiles = tiles - state.tiles.len();
        if let Some(highlight) = state.highlight.as_mut()
            && !available(&highlight.fdid)
        {
            highlight.fdid = 0;
        }
        let chrome_missing = world_map_texture_fdids(&state)
            .into_iter()
            .find(|fdid| !available(fdid));
        match chrome_missing {
            Some(fdid) => Err(format!("World map texture FDID {fdid} missing")),
            None => Ok(state),
        }
    }

    fn open_world_map(&mut self) -> Result<(), String> {
        self.load_and_apply_quest_pois()?;
        self.load_world_map_data()?;
        let player = self.world_map_player();
        let data = self.world_map.data().ok_or("World map data not loaded")?;
        // Auto-watched tasks author their own UiMapID, including phased task maps.
        let task = self
            .account
            .quests
            .world_quests
            .iter()
            .find(|quest| self.account.quests.is_watched(quest.quest_id));
        let opened = match task {
            Some(quest) => quest.pois.first().map(|poi| poi.ui_map_id),
            None => player.as_ref().and_then(|player| player_map(data, player)),
        };
        self.world_map.map_id = opened.ok_or("World map: no map under the player")?;
        self.world_map.hovered = None;
        let id = self
            .account
            .session
            .selected_character_id
            .ok_or("World map requires selected server character ID")?;
        let path =
            game_engine_core::client_options_data::options_path().with_file_name("ui_layout.ron");
        self.world_map.position =
            game_engine_core::ui_layout_data::window_position(&path, id, "WorldMapFrame")?;
        let state = self.drawable_world_map()?;
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("WorldMapUI");
        ui.bind_mut().set_canvas_layer_base(5);
        self.base_mut().add_child(&ui);
        ui.bind_mut().set_ui_scale(self.effective_ui_scale())?;
        let shown = ui.bind_mut().show_world_map(state);
        if let Err(error) = shown {
            ui.free();
            return Err(error);
        }
        self.world_map.ui = Some(ui);
        self.sync_world_map()?;
        Ok(())
    }

    /// QuestLogOwnerMixin.lua:54-61: L closes a shown dock, otherwise opens minimized with log.
    pub(super) fn toggle_quest_map(&mut self) -> Result<(), String> {
        if self.world_map.quest_log_is_open() {
            self.close_world_map();
            Ok(())
        } else {
            self.open_quest_map()
        }
    }

    pub(super) fn open_quest_details(&mut self) -> Result<(), String> {
        self.world_map.display.quest_details = true;
        self.open_quest_map()
    }

    pub(super) fn open_quest_map(&mut self) -> Result<(), String> {
        self.world_map.display.maximized = false;
        if self.world_map.is_open() {
            self.sync_world_map()
        } else {
            self.open_world_map()
        }
    }

    /// `ToggleWorldMap`: the M binding and the minimap zone text button.
    pub(super) fn toggle_world_map(&mut self) -> Result<(), String> {
        if self.world_map.is_open() {
            self.close_world_map();
            Ok(())
        } else {
            self.open_world_map()
        }
    }

    pub(super) fn close_world_map(&mut self) {
        if let Some(ui) = self.world_map.ui.take() {
            ui.free();
        }
        self.world_map.hovered = None;
        self.world_map.position = None;
        self.world_map.drag = None;
        self.world_map.drawn_areas = None;
        self.world_map.display.quest_details = false;
        self.world_map.display.close_nav_menus();
    }

    fn world_map_binding_pressed(&self, action: InputAction) -> bool {
        let Some(viewport) = self.base().get_viewport() else {
            return false;
        };
        let keyboard = !viewport
            .gui_get_focus_owner()
            .is_some_and(|focus| focus.is_class("LineEdit") || focus.is_class("TextEdit"));
        let input = self.physical_input.gameplay_state(keyboard);
        self.client_options.bindings.is_just_pressed(action, &input)
    }

    /// Per frame: the toggle binding, frame actions, and the live view model. A map
    /// failure is reported and closes the map; it does not end the session. Quest
    /// panel actions go through the quest log reducer, whose send failures do.
    pub(super) fn update_world_map(&mut self) -> Result<(), FrameError> {
        match self.drive_world_map() {
            Ok(Some(action)) => self.apply_quest_action(&action)?,
            Ok(None) => {}
            Err(error) => {
                godot_error!("World map: {error}");
                self.close_world_map();
            }
        }
        Ok(())
    }

    fn drive_world_map(&mut self) -> Result<Option<String>, String> {
        let in_world = self.account.session.screen == SessionScreen::InWorld;
        if !in_world {
            self.close_world_map();
            return Ok(None);
        }
        if self.game_menu_ui.is_some() {
            return Ok(None);
        }
        if self.world_map_binding_pressed(InputAction::ToggleWorldMapSize) {
            self.world_map.display.maximized = !self.world_map.display.maximized;
            self.world_map.drag = None;
            self.world_map.hovered = None;
        }
        if self.world_map_binding_pressed(InputAction::ToggleWorldMap) {
            self.toggle_world_map()?;
        }
        let quest_action = self.poll_world_map_actions()?;
        self.sync_world_map()?;
        Ok(quest_action)
    }

    /// Frame actions; returns a quest log action for the quest reducer.
    fn poll_world_map_actions(&mut self) -> Result<Option<String>, String> {
        let Some(ui) = self.world_map.ui.as_mut() else {
            return Ok(None);
        };
        let action = ui.bind_mut().pop_action().to_string();
        let maximized = self.world_map.display.maximized;
        match self.world_map.display.click(&action)? {
            WorldMapClick::None => {}
            WorldMapClick::Close => self.close_world_map(),
            WorldMapClick::Navigate(id) => {
                self.world_map.map_id = id;
                self.world_map.hovered = None;
            }
            WorldMapClick::QuestLog(action) => return Ok(Some(action.to_owned())),
        }
        if maximized != self.world_map.display.maximized {
            self.world_map.drag = None;
            self.world_map.hovered = None;
        }
        Ok(None)
    }

    pub(super) fn sync_world_map(&mut self) -> Result<(), String> {
        if !self.world_map.is_open() {
            return Ok(());
        }
        let state = self.drawable_world_map()?;
        let scale = self.effective_ui_scale();
        let layout = placed_map_layout(
            self.world_map_viewport(),
            self.world_map.position,
            self.world_map.display.maximized,
        );
        let selection = self.quests.ui.super_tracked;
        let changed = self.world_map.drawn_areas.as_ref() != Some(&state.quest_areas)
            || self.world_map.drawn_selection != selection;
        let overlay = if changed {
            Some(quest_area_pixels(
                &state.quest_areas,
                self.quests
                    .map_blob_art
                    .as_ref()
                    .ok_or("Quest blob art missing")?,
            ))
        } else {
            None
        };
        self.world_map.drawn_areas = Some(state.quest_areas.clone());
        self.world_map.drawn_selection = selection;
        let ui = self.world_map.ui.as_mut().ok_or("World map UI vanished")?;
        ui.bind_mut().set_ui_scale(scale)?;
        ui.bind_mut().set_world_map(state, overlay)?;
        ui.bind_mut()
            .set_window_position("WorldMapBorderFrame", layout.origin)
    }

    pub(super) fn reset_open_world_map_position(&mut self) {
        self.world_map.reset_position();
    }

    /// Mouse over the open frame drives the map instead of the camera. Returns whether
    /// `event` was consumed; clicks on frame buttons still reach their controls.
    pub(super) fn world_map_pointer(&mut self, event: &Gd<InputEvent>) -> bool {
        if !self.world_map.is_open() {
            return false;
        }
        if self.game_menu_ui.is_some() {
            return false;
        }
        if let Some(ui) = self.world_map.ui.as_mut() {
            match ui.bind_mut().scroll_list_input(event) {
                Ok(true) => return true,
                Ok(false) => {}
                Err(error) => {
                    godot_error!("Quest map scroll: {error}");
                    return true;
                }
            }
        }
        let viewport = self.world_map_viewport();
        let layout = placed_map_layout(
            viewport,
            self.world_map.position,
            self.world_map.display.maximized,
        );
        let scale = self.effective_ui_scale();
        if let Ok(motion) = event.clone().try_cast::<InputEventMouseMotion>() {
            return self.world_map_motion(&motion, &layout, viewport, scale);
        }
        let Ok(button) = event.clone().try_cast::<InputEventMouseButton>() else {
            return false;
        };
        if self.world_map_nav_popup_click(&button, scale) {
            return false; // Let RegistryUi deliver the click instead of zooming the canvas.
        }
        self.world_map_button(&button, &layout, scale)
    }

    fn world_map_nav_popup_click(
        &mut self,
        button: &Gd<InputEventMouseButton>,
        scale: f32,
    ) -> bool {
        if !button.is_pressed() || button.get_button_index() != MouseButton::LEFT {
            return false;
        }
        let display = self.world_map.display;
        if !display.nav_overflow_open && display.nav_menu.is_none() {
            return false;
        }
        let at = button.get_position() / scale;
        if self.world_map_nav_regions_contain(at) {
            return true;
        }
        self.world_map.display.close_nav_menus();
        false
    }

    fn world_map_nav_regions_contain(&self, at: Vector2) -> bool {
        let Some(ui) = &self.world_map.ui else {
            return false;
        };
        let host = ui.bind();
        let Some(registry) = host.registry() else {
            return false;
        };
        registry.frames_iter().any(|frame| {
            let Some(name) = frame.name.as_deref() else {
                return false;
            };
            let nav_region = name == "WorldMapNavBar"
                || (name.starts_with("WorldMapNav") && name.ends_with("Menu"));
            nav_region
                && frame.layout_rect.as_ref().is_some_and(|rect| {
                    Rect2::new(
                        Vector2::new(rect.x, rect.y),
                        Vector2::new(rect.width, rect.height),
                    )
                    .contains_point(at)
                })
        })
    }

    fn world_map_motion(
        &mut self,
        motion: &Gd<InputEventMouseMotion>,
        layout: &WorldMapLayout,
        viewport: [f32; 2],
        scale: f32,
    ) -> bool {
        if let Some(drag) = &self.world_map.drag {
            let [_, _, width, height] = layout.frame_rect();
            self.world_map.position =
                Some(drag.position(motion.get_position() / scale, viewport, [width, height]));
            if let Err(error) = self.sync_world_map() {
                godot_error!("World map drag: {error}");
            }
            return true;
        }
        let (inside_frame, uv) = map_pointer(
            layout,
            motion.get_position(),
            scale,
            self.world_map.display.maximized,
        );
        self.world_map.hovered = uv;
        inside_frame
    }

    fn world_map_button(
        &mut self,
        button: &Gd<InputEventMouseButton>,
        layout: &WorldMapLayout,
        scale: f32,
    ) -> bool {
        if button.get_button_index() == MouseButton::LEFT {
            if !button.is_pressed() && self.world_map.drag.take().is_some() {
                self.persist_world_map_position();
                return true;
            }
            if button.is_pressed() && !self.world_map.display.maximized {
                let buttons = self.world_map_title_buttons(scale);
                if title_hit(layout.frame_rect(), button.get_position(), scale, &buttons) {
                    self.world_map.drag = Some(WindowDrag::begin(
                        button.get_position() / scale,
                        layout.origin,
                    ));
                    return true;
                }
            }
        }
        self.world_map_canvas_button(button, layout, scale)
    }

    fn persist_world_map_position(&self) {
        if let (Some(id), Some(position)) = (
            self.account.session.selected_character_id,
            self.world_map.position,
        ) {
            let path = game_engine_core::client_options_data::options_path()
                .with_file_name("ui_layout.ron");
            if let Err(error) = game_engine_core::ui_layout_data::save_window_position(
                &path,
                id,
                "WorldMapFrame",
                position,
            ) {
                godot_error!("World map placement: {error}");
            }
        }
    }

    fn world_map_canvas_button(
        &mut self,
        button: &Gd<InputEventMouseButton>,
        layout: &WorldMapLayout,
        scale: f32,
    ) -> bool {
        let (inside_frame, uv) = map_pointer(
            layout,
            button.get_position(),
            scale,
            self.world_map.display.maximized,
        );
        // Releases always reach gameplay input so a drag begun outside cannot stick.
        if !button.is_pressed() || !inside_frame {
            return false;
        }
        if let Some(uv) = uv {
            if button.get_button_index() == MouseButton::LEFT
                && let Some(id) = self.world_quest_pin_at(uv, layout)
            {
                let prefix = game_engine_ui_model::world_quest_ui::SELECT_PREFIX;
                if let Err(error) = self.apply_quest_action(&format!("{prefix}{id}")) {
                    godot_error!("World quest selection: {error}");
                }
            } else {
                self.navigate_world_map(button.get_button_index(), uv);
            }
        }
        true
    }

    fn world_quest_pin_at(&self, uv: [f32; 2], layout: &WorldMapLayout) -> Option<u32> {
        let state = self.world_map_view()?;
        let [_, _, width, height] = layout.canvas_rect();
        game_engine_ui_model::world_quest_ui::pin_at(&state.pins, uv, [width, height])
    }

    fn world_map_title_buttons(&self, scale: f32) -> Vec<[f32; 4]> {
        let Some(ui) = &self.world_map.ui else {
            return Vec::new();
        };
        let mut buttons = Vec::new();
        for name in [WORLD_MAP_CLOSE_BUTTON, WORLD_MAP_MAXIMIZE_BUTTON] {
            if let Some(node) = ui.find_child_ex(name).owned(false).done()
                && let Ok(control) = node.try_cast::<godot::classes::Control>()
            {
                let rect = control.get_global_rect();
                buttons.push([
                    rect.position.x / scale,
                    rect.position.y / scale,
                    rect.size.x / scale,
                    rect.size.y / scale,
                ]);
            }
        }
        buttons
    }

    fn navigate_world_map(&mut self, button: MouseButton, uv: [f32; 2]) {
        let Some(data) = self.world_map.data() else {
            return;
        };
        let map = self.world_map.map_id;
        let target = match button {
            MouseButton::RIGHT | MouseButton::WHEEL_DOWN => zoom_out(data, map),
            MouseButton::LEFT | MouseButton::WHEEL_UP => zoom_in(data, map, uv),
            _ => None,
        };
        if let Some(target) = target {
            self.world_map.map_id = target;
            self.world_map.display.close_nav_menus();
            self.world_map.hovered = Some(uv);
        }
    }
}
