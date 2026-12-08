//! Offline production-screen fixtures for Retail control comparisons, without network mutation.
use super::{RegistryUi, ScreenPostsetup, party_preview};
use game_engine_ui_collections::transmog::{TransmogBook, WardrobeTab};
use game_engine_ui_collections::transmog_frame::TransmogView;
use game_engine_ui_model::damage_meter_component::damage_meter_screen;
use game_engine_ui_model::inworld_unit_frames_component::{
    DifficultyMenuEntry, DifficultyMenuState, InWorldUnitFramesState, UnitFrameMenuState,
    UnitFrameState, inworld_unit_frames_screen,
};
use game_engine_ui_model::minimap::{MinimapClusterState, TrackingState, minimap_cluster_screen};
use godot::prelude::*;
use ui_toolkit::{
    atlas::{ActiveSkin, set_thread_skin},
    screen::SharedContext,
    widget_def::Element,
};

#[derive(Clone, PartialEq)]
struct Preview {
    page: String,
    skin: ActiveSkin,
}

fn screen(ctx: &SharedContext) -> Element {
    let preview = ctx.get::<Preview>().expect("gameplay preview");
    let mut shared = SharedContext::new();
    shared.insert(preview.skin);
    match preview.page.as_str() {
        "meter" => {
            let mut view = super::meter_preview::view();
            view.menu_open = true;
            view.type_menu_open = true;
            shared.insert(view);
            damage_meter_screen(&shared)
        }
        "tracking" => {
            shared.insert(MinimapClusterState {
                tracking: TrackingState {
                    open: true,
                    ..Default::default()
                },
                ..Default::default()
            });
            minimap_cluster_screen(&shared)
        }
        "difficulty" => {
            shared.insert(InWorldUnitFramesState {
                show_player_frame: false,
                show_target_frame: false,
                target_cast: None,
                player: UnitFrameState::named("Player"),
                target: None,
                target_of_target: None,
                focus: None,
                pet: None,
                bosses: vec![],
                personal_resource: None,
                menu: UnitFrameMenuState {
                    difficulty_menu: Some(DifficultyMenuState {
                        x: 800.0,
                        y: 200.0,
                        entries: [
                            (1, "Normal", false),
                            (2, "Heroic", true),
                            (23, "Mythic", false),
                        ]
                        .into_iter()
                        .map(|(difficulty_id, label, checked)| DifficultyMenuEntry {
                            difficulty_id,
                            label: label.into(),
                            checked,
                            enabled: true,
                        })
                        .collect(),
                    }),
                    ..Default::default()
                },
            });
            inworld_unit_frames_screen(&shared)
        }
        _ => unreachable!("validated gameplay preview page"),
    }
}

fn raid_state() -> Result<game_engine_ui_model::raid_info::RaidInfoState, String> {
    use game_engine_ui_model::raid_info::{RaidCatalog, RaidInfoState};
    let catalog = RaidCatalog::load(&game_engine_ui_model::paths::resolve_data_path(
        "db2/12.1.0.69933",
    ))?;
    // MapDifficulty.csv: Vanilla40=9, ten-player=3, twenty-five-player=4.
    let locks: Vec<_> = [
        (409, 9),
        (469, 9),
        (533, 3),
        (249, 3),
        (532, 3),
        (565, 4),
        (544, 4),
        (580, 4),
    ]
    .into_iter()
    .enumerate()
    .map(
        |(index, (map_id, difficulty_id))| shared::protocol::InstanceLockInfo {
            map_id,
            difficulty_id,
            instance_id: index as u32 + 1,
            time_remaining_secs: 4000,
            completed_mask: 0,
            locked: true,
            extended: false,
        },
    )
    .collect();
    Ok(RaidInfoState {
        visible: true,
        rows: catalog.rows(&locks, 0)?,
        ..Default::default()
    })
}

fn scoreboard_view() -> game_engine_ui_pvp::battleground::PvpView {
    use shared::{
        battleground::{BgPhase, BgTeam, FlagObjective},
        protocol::{BattlegroundPlayerScoreSnapshot, BattlegroundSnapshot, PvpSnapshot},
    };
    game_engine_ui_pvp::battleground::PvpView {
        scoreboard: true,
        viewport: [1920.0, 1080.0],
        snapshot: Some(PvpSnapshot {
            lifetime_honor_xp: 0,
            account_lifetime_honor_xp: 0,
            honor_level: None,
            honor: 0,
            honor_max: 0,
            conquest: 0,
            conquest_max: None,
            brackets: vec![],
            queue: None,
            war_mode: None,
            talents: None,
            battleground: Some(BattlegroundSnapshot {
                match_id: 71,
                battleground_id: 1014,
                name: "Warsong Gulch".into(),
                map_id: 2106,
                team: BgTeam::A,
                phase: BgPhase::InProgress,
                accepted: true,
                invitation_time_left_secs: None,
                score_a: 2,
                score_b: 1,
                flags: FlagObjective::default(),
                world_states: vec![],
                outcome: None,
                players: vec![BattlegroundPlayerScoreSnapshot {
                    character_id: 81,
                    name: "Flagrunner".into(),
                    class: 1,
                    level: 90,
                    team: BgTeam::A,
                    killing_blows: 0,
                    deaths: 0,
                    damage_done: 0,
                    healing_done: 0,
                    objective_scores: vec![(929, 1), (928, 2)],
                    honorable_kills: None,
                    honor_level: None,
                }],
                honor_reward: None,
                arena: None,
            }),
        }),
        ..Default::default()
    }
}

fn battleground_hud_view(
    battleground_id: u32,
    map_id: u32,
    viewport: [f32; 2],
    world_states: Vec<(u32, i32)>,
) -> Result<game_engine_ui_pvp::battleground::PvpView, String> {
    let template = shared::battleground::template_by_id(battleground_id)
        .ok_or("Unknown battleground preview template")?;
    let mut view = scoreboard_view();
    view.viewport = viewport;
    view.scoreboard = false;
    let bg = view
        .snapshot
        .as_mut()
        .unwrap()
        .battleground
        .as_mut()
        .unwrap();
    bg.battleground_id = battleground_id;
    bg.map_id = map_id;
    bg.name = template.name;
    bg.world_states = world_states;
    Ok(view)
}

fn ready_dialog_view(
    waiting: bool,
    viewport: [f32; 2],
) -> game_engine_ui_pvp::battleground::PvpView {
    let mut view = scoreboard_view();
    view.viewport = viewport;
    view.visible = true;
    view.scoreboard = false;
    let bg = view
        .snapshot
        .as_mut()
        .unwrap()
        .battleground
        .as_mut()
        .unwrap();
    bg.accepted = false;
    bg.phase = if waiting {
        shared::battleground::BgPhase::Waiting
    } else {
        shared::battleground::BgPhase::InProgress
    };
    view
}

#[godot_api(secondary)]
impl RegistryUi {
    /// Read the production top-hit/action resolver; never synthesize a click.
    #[func]
    fn pvp_ready_pointer_action(&self, at: Vector2) -> GString {
        self.pointer_frame_at(at)
            .and_then(|id| self.frame_click_action(id))
            .unwrap_or_default()
            .as_str()
            .into()
    }

    /// Name the production top hit at body/sidebar overlap, independent of button actions.
    #[func]
    fn pvp_ready_pointer_frame(&self, at: Vector2) -> GString {
        self.pointer_frame_at(at)
            .and_then(|id| self.model.as_ref()?.registry.get(id)?.name.as_deref())
            .unwrap_or_default()
            .into()
    }

    /// Project an offline Forever HUD through the same registry as a live match.
    #[func]
    fn show_battleground_hud_preview(
        &mut self,
        battleground_id: u32,
        map_id: u32,
        world_states: Array<Vector2i>,
    ) -> GString {
        let result = (|| {
            party_preview::load_data_root()?;
            set_thread_skin(ActiveSkin::Forever);
            self.set_ui_scale(1.0)?;
            let size = self
                .base()
                .get_viewport()
                .ok_or("Preview has no viewport")?
                .get_visible_rect()
                .size;
            let world_states = world_states
                .iter_shared()
                .map(|entry| (entry.x as u32, entry.y))
                .collect();
            let view =
                battleground_hud_view(battleground_id, map_id, [size.x, size.y], world_states)?;
            self.show_pvp(view)
        })();
        match result {
            Ok(()) => GString::new(),
            Err(error) => error.as_str().into(),
        }
    }

    #[func]
    pub fn show_gameplay_panels_preview(&mut self, forever: bool, page: GString) -> GString {
        let page = page.to_string();
        if ![
            "meter",
            "tracking",
            "transmog",
            "difficulty",
            "raid",
            "scoreboard",
            "pvp-ready-waiting",
            "pvp-ready-running",
            "arena-quick",
            "arena-rated",
            "talent-menu",
            "talent-dialog",
            "talent-choice",
        ]
        .contains(&page.as_str())
        {
            return GString::from("Unknown gameplay preview page");
        }
        let skin = if forever {
            ActiveSkin::Forever
        } else {
            ActiveSkin::Modern
        };
        let result = party_preview::load_data_root().and_then(|()| {
            set_thread_skin(skin);
            self.set_ui_scale(1.0)?;
            if page == "raid" {
                return self.show_raid_info(raid_state()?);
            }
            if page == "scoreboard" {
                return self.show_pvp(scoreboard_view());
            }
            if page.starts_with("pvp-ready-") {
                let size = self
                    .base()
                    .get_viewport()
                    .ok_or("Preview has no viewport")?
                    .get_visible_rect()
                    .size;
                return self.show_pvp(ready_dialog_view(
                    page == "pvp-ready-waiting",
                    [size.x, size.y],
                ));
            }
            if page.starts_with("arena-") {
                let mut view = scoreboard_view();
                view.visible = true;
                view.scoreboard = false;
                view.snapshot
                    .as_mut()
                    .expect("Offline PvP snapshot")
                    .battleground = None;
                view.category = if page == "arena-rated" {
                    game_engine_ui_pvp::battleground::PvpCategory::Rated
                } else {
                    game_engine_ui_pvp::battleground::PvpCategory::QuickMatch
                };
                return self.show_pvp(view);
            }
            if page.starts_with("talent-") {
                let data = game_engine_ui_model::paths::resolve_data_path("");
                let mut state =
                    game_engine_ui_player_spells::spellbook_preview::load_preview_state(
                        &data,
                        &crate::user_data::cache_directory(),
                        game_engine_ui_model::player_spells_data::PlayerSpellsTab::Talents,
                    )?;
                let talents = state
                    .talents
                    .as_mut()
                    .ok_or("Talent preview missing graph")?;
                if page == "talent-menu" {
                    talents.editor.loadout_menu = true;
                } else if page == "talent-choice" {
                    let choice = talents
                        .nodes()
                        .find(|node| node.node_type != 3 && node.entries.len() > 1)
                        .ok_or("Authored talent preview has no non-subtree choice")?
                        .id;
                    talents.editor.choice_node = Some(choice);
                } else {
                    talents.editor.loadout_dialog =
                        Some(game_engine_ui_model::talents::LoadoutDialog::Create);
                    talents.editor.loadout_name = "Raid Night".into();
                }
                return self.show_spellbook(state);
            }
            if page == "transmog" {
                let book = TransmogBook {
                    state: Some(shared::protocol::TransmogState::default()),
                    tab: WardrobeTab::Sets,
                    filters_open: true,
                    ..Default::default()
                };
                return self.show_transmog(TransmogView {
                    book,
                    viewport_width: 1920.0,
                    ..Default::default()
                });
            }
            self.show_viewport_screen(Preview { page, skin }, screen, ScreenPostsetup::None)
        });
        GString::from(result.err().unwrap_or_default().as_str())
    }
}
