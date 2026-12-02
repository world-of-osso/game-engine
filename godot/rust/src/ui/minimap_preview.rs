//! Offline minimap capture through the production screens, without a server.
use game_engine_ui_model::minimap::{
    MinimapClusterState, apply_minimap_postsetup, minimap_cluster_screen,
};
use game_engine_ui_model::objective_tracker_component::objective_tracker_screen;
use godot::prelude::*;
use ui_toolkit::atlas::ActiveSkin;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::widget_def::Element;

use super::{RegistryModel, RegistryUi, ScreenPostsetup};

fn preview_screen(ctx: &SharedContext) -> Element {
    let mut elements = minimap_cluster_screen(ctx);
    elements.extend(objective_tracker_screen(ctx));
    elements
}

impl RegistryUi {
    pub(super) fn initialize_minimap_preview(&mut self) -> Result<(), String> {
        if self.model.is_some() {
            return Err("RegistryUi already has a screen".into());
        }
        super::party_preview::load_data_root()?;
        ui_toolkit::atlas::set_thread_skin(ActiveSkin::Forever);
        let viewport = self
            .base()
            .get_viewport()
            .ok_or("RegistryUi has no viewport")?;
        let size = viewport.get_visible_rect().size;
        let mut model = load_preview_model(size.x, size.y)?;
        model.sync_skin(ActiveSkin::Forever);
        let state = model.shared.get::<MinimapClusterState>().unwrap().clone();
        apply_minimap_postsetup(&state, &mut model.registry);
        self.initialize_model(model, size.x, size.y)
    }
}

fn load_preview_model(width: f32, height: f32) -> Result<RegistryModel, String> {
    let mut registry = FrameRegistry::new(width, height);
    let tile = super::assets::decode_blp("data/minimap/map32_48.blp")?;
    let map_texture = registry.create_dynamic_texture(tile.width, tile.height, tile.pixels)?;
    let mut shared = SharedContext::new();
    shared.insert(MinimapClusterState {
        zone_text: "Elwynn Forest".into(),
        clock_text: "12:00".into(),
        calendar_day: Some(6),
        map_texture: Some(map_texture),
        ..Default::default()
    });
    shared.insert(super::dungeon_preview::tracker());
    Ok(RegistryModel {
        screen: Screen::new(preview_screen),
        shared,
        registry,
        icon_masks: Default::default(),
        postsetup: ScreenPostsetup::None,
    })
}

fn boss_preview_screen(ctx: &SharedContext) -> Element {
    let mut elements = preview_screen(ctx);
    elements.extend(
        game_engine_ui_model::inworld_unit_frames_component::inworld_unit_frames_screen(ctx),
    );
    elements
}

fn preview_boss_units()
-> game_engine_ui_model::inworld_unit_frames_component::InWorldUnitFramesState {
    use game_engine_ui_model::inworld_unit_frames_component::{
        InWorldUnitFramesState, PowerBarState, UnitFrameState,
    };
    InWorldUnitFramesState {
        show_player_frame: false,
        show_target_frame: false,
        target_cast: None,
        player: UnitFrameState::named("Offline"),
        target: None,
        target_of_target: None,
        focus: None,
        pet: None,
        menu: Default::default(),
        personal_resource: None,
        bosses: ["Hogger", "Lord Overheat"]
            .into_iter()
            .map(|name| UnitFrameState {
                health_fraction: 0.75,
                level_text: "60".into(),
                reaction: Some(game_engine_ui_model::faction_reaction::Reaction::Hostile),
                power: Some(PowerBarState {
                    power: shared::components::PowerType::Mana,
                    current: 40,
                    max: 100,
                }),
                ..UnitFrameState::named(name)
            })
            .collect(),
    }
}

impl RegistryUi {
    fn initialize_boss_preview(&mut self, skin: ActiveSkin) -> Result<(), String> {
        use game_engine_ui_model::objective_tracker_component::BossFrameCount;
        super::party_preview::load_data_root()?;
        ui_toolkit::atlas::set_thread_skin(skin);
        let viewport = self
            .base()
            .get_viewport()
            .ok_or("RegistryUi has no viewport")?;
        let size = viewport.get_visible_rect().size;
        let mut model = load_preview_model(size.x, size.y)?;
        model.screen = Screen::new(boss_preview_screen);
        model.shared.insert(preview_boss_units());
        model.shared.insert(BossFrameCount(2));
        model.sync_skin(skin);
        let state = model.shared.get::<MinimapClusterState>().unwrap().clone();
        apply_minimap_postsetup(&state, &mut model.registry);
        self.initialize_model(model, size.x, size.y)
    }
}

#[godot_api(secondary)]
impl RegistryUi {
    #[func]
    pub fn show_bosslayout_preview(&mut self) -> GString {
        GString::from(
            self.initialize_boss_preview(ActiveSkin::Modern)
                .err()
                .unwrap_or_default()
                .as_str(),
        )
    }

    #[func]
    pub fn show_forever_bosslayout_preview(&mut self) -> GString {
        GString::from(
            self.initialize_boss_preview(ActiveSkin::Forever)
                .err()
                .unwrap_or_default()
                .as_str(),
        )
    }

    /// Production minimap screen with supplied zoom state for source-state pixel proof.
    #[func]
    pub fn show_minimap_zoom_preview(&mut self, forever: bool, zoom: u8) -> GString {
        let result = (|| {
            super::party_preview::load_data_root()?;
            let skin = if forever {
                ActiveSkin::Forever
            } else {
                ActiveSkin::Modern
            };
            ui_toolkit::atlas::set_thread_skin(skin);
            let viewport = self.base().get_viewport().ok_or("Missing viewport")?;
            let size = viewport.get_visible_rect().size;
            let mut model = load_preview_model(size.x, size.y)?;
            model.shared.insert(MinimapClusterState {
                zoom,
                zoom_buttons: true,
                ..model.shared.get::<MinimapClusterState>().unwrap().clone()
            });
            model.sync_skin(skin);
            let state = model.shared.get::<MinimapClusterState>().unwrap().clone();
            apply_minimap_postsetup(&state, &mut model.registry);
            self.initialize_model(model, size.x, size.y)
        })();
        GString::from(result.err().unwrap_or_default().as_str())
    }

    /// Offline paired repaint of a stable sample across ordinary minimap changes.
    #[func]
    fn show_forever_performance_preview(&mut self) -> GString {
        use game_engine_ui_model::minimap_info_bar::{MinimapInfoBarLabels, MinimapInfoBarState};
        let result = self.initialize_minimap_preview().and_then(|()| {
            let sample = MinimapInfoBarState::from_sources(
                &Default::default(),
                60.0,
                Some(std::time::Duration::from_millis(100)),
                &MinimapInfoBarLabels::localized(),
            );
            self.set_minimap_info_bar(&sample)?;
            let mut state = self
                .model
                .as_ref()
                .expect("minimap preview mounted")
                .shared
                .get::<MinimapClusterState>()
                .expect("minimap preview state")
                .clone();
            state.clock_text = "12:01".into();
            self.set_state(state)
        });
        result.err().unwrap_or_default().as_str().into()
    }

    /// Add a server-shaped survival stash and chapter POI after mounting the minimap.
    #[func]
    fn set_survival_minimap_preview(
        &mut self,
        north: f32,
        east: f32,
        poi_north: f32,
        poi_east: f32,
    ) -> GString {
        use game_engine_core::minimap_data::MinimapView;
        use game_engine_ui_model::corpse_markers::corpse_minimap_blips;
        use game_engine_ui_model::minimap::cluster_style;
        use game_engine_ui_model::survival_story::story_minimap_blips;
        use shared::protocol::{
            DeathPositionSnapshot, SurvivalCorpseStash, SurvivalCorpseStashes, SurvivalStoryPoi,
        };

        let result = (|| {
            let model = self.model.as_mut().ok_or("Minimap preview not mounted")?;
            model.postsetup = ScreenPostsetup::Minimap;
            let mut state = model
                .shared
                .get::<MinimapClusterState>()
                .ok_or("Missing minimap state")?
                .clone();
            let style = cluster_style(ActiveSkin::Forever);
            let view = MinimapView::new([-9465.0, -74.0], 0).masked(style.mask);
            let stashes = SurvivalCorpseStashes {
                reach_yd: 5.0,
                stashes: vec![SurvivalCorpseStash {
                    stash_id: 1,
                    owner_character_id: 30,
                    owner_name: "Wren".into(),
                    position: DeathPositionSnapshot {
                        map_id: 0,
                        x: view.center[0] + north,
                        y: 56.0,
                        z: view.center[1] + east,
                    },
                    stacks: 2,
                    expires_in_secs: 7000,
                }],
            };
            let poi = SurvivalStoryPoi {
                objective_id: 101,
                map_id: 0,
                position: [
                    view.center[0] + poi_north,
                    -(view.center[1] + poi_east),
                    56.0,
                ],
                label: "Goldshire".into(),
            };
            state.blips = story_minimap_blips(&view, 0, &[poi]);
            state.blips.extend(corpse_minimap_blips(
                &Default::default(),
                &stashes,
                &view,
                0,
                style.map_size,
            ));
            self.set_state(state)
        })();
        result.err().unwrap_or_default().as_str().into()
    }

    /// Offline Forever minimap chrome, badge and tracker for capture_ui_screen.gd.
    #[func]
    pub fn show_forever_minimap_preview(&mut self) -> GString {
        GString::from(
            self.initialize_minimap_preview()
                .err()
                .unwrap_or_default()
                .as_str(),
        )
    }
}
