use game_engine_ui_model::follower_dungeons::{Action, View, follower_screen};
use game_engine_ui_model::game_tooltip::GameTooltip;
use shared::protocol::*;
use ui_toolkit::{
    atlas::{ActiveSkin, set_thread_skin},
    frame::{Dimension, WidgetData},
    layout_values::Val,
    registry::FrameRegistry,
    screen::{Screen, SharedContext},
    tooltip::tooltip_owner,
    widgets::{
        button::ButtonState,
        texture::{BlendMode, TextureSource},
    },
};

const PVE_FRAME_WIDTH: f32 = 563.0;
const PVE_TAB_LEFT: f32 = 19.0;
const PVE_TAB_TOP: f32 = 426.0;
const PANEL_TAB_HEIGHT: f32 = 32.0;
const PANEL_TAB_ANCHOR_GAP: f32 = 3.0;

fn catalog() -> FollowerDungeons {
    FollowerDungeons {
        entries: vec![FollowerDungeonEntry {
            id: 2436,
            name: "Ruby Life Pools".into(),
            map_id: 2521,
            min_level: 10,
            max_level: 70,
        }],
    }
}
fn set_data_root() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
}
fn render(view: View, skin: ActiveSkin) -> FrameRegistry {
    set_data_root();
    set_thread_skin(skin);
    let mut shared = SharedContext::new();
    shared.insert(skin);
    shared.insert(view);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(follower_screen).sync(&shared, &mut registry);
    game_engine_ui_model::follower_dungeons::apply_follower_postsetup(&mut registry);
    registry
}
fn hovered_tooltip(registry: &FrameRegistry, id: u64) -> Option<GameTooltip> {
    let frame = registry.get(id)?;
    let Some(WidgetData::Button(button)) = &frame.widget_data else {
        return None;
    };
    if !button.hovered {
        return None;
    }
    let (_, binding) = tooltip_owner(registry, id)?;
    GameTooltip::from_binding(binding, button.state != ButtonState::Disabled, [0.0; 4])
}

#[test]
fn follower_group_finder_role_templates_include_solo_leader_and_centered_backgrounds() {
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        let registry = render(
            View {
                visible: true,
                ..Default::default()
            },
            skin,
        );
        let leader = registry
            .get(
                registry
                    .get_by_name("LFDQueueFrameRoleButtonLeader")
                    .expect("solo leader remains visible"),
            )
            .unwrap();
        assert_eq!((leader.width.value(), leader.height.value()), (48.0, 48.0));
        assert_eq!(
            button(&registry, "LFDQueueFrameRoleButtonLeader").0,
            ButtonState::Normal
        );
        assert!(
            registry
                .get_by_name("LFDQueueFrameRoleButtonLeaderCheckBox")
                .is_some()
        );
        for role in ["Tank", "Healer", "DPS"] {
            let background = registry
                .get(
                    registry
                        .get_by_name(&format!("LFDQueueFrameRoleButton{role}Background"))
                        .expect("inherited role background"),
                )
                .unwrap();
            assert_eq!(
                (background.width.value(), background.height.value()),
                (80.0, 80.0)
            );
            assert_eq!(
                background.draw_layer,
                ui_toolkit::strata::DrawLayer::Background
            );
        }
    }
}

#[test]
fn follower_group_finder_role_hover_shows_checkbox_highlight_and_globalstring_until_leave() {
    let mut registry = render(
        View {
            visible: true,
            ..Default::default()
        },
        ActiveSkin::Forever,
    );
    for (role, description) in [
        (
            "Tank",
            "Indicates that you are willing to protect allies from harm by ensuring that enemies are attacking you instead of them.",
        ),
        (
            "Healer",
            "Indicates that you are willing to heal your allies when they take damage.",
        ),
        (
            "DPS",
            "Indicates that you are willing to take on the role of dealing damage to enemies.",
        ),
    ] {
        let name = format!("LFDQueueFrameRoleButton{role}");
        let id = registry.get_by_name(&name).unwrap();
        assert_eq!(button(&registry, &name).0, ButtonState::Normal);
        assert!(hovered_tooltip(&registry, id).is_none());
        assert!(match &registry.get(id).unwrap().widget_data {
            Some(WidgetData::Button(button)) => button.highlight_region().is_none(),
            _ => false,
        });

        let Some(WidgetData::Button(button)) = registry
            .get_mut(id)
            .and_then(|frame| frame.widget_data.as_mut())
        else {
            panic!("{name} is not a button")
        };
        button.hovered = true;
        let Some(WidgetData::Button(button)) = &registry.get(id).unwrap().widget_data else {
            panic!("{name} is not a button")
        };
        let highlight = button.highlight_region().expect("hover highlight appears");
        assert_eq!(
            highlight.source,
            TextureSource::Atlas("checkbox-minimal".into())
        );
        assert_eq!(highlight.blend_mode, BlendMode::Additive);
        assert_eq!(highlight.size, Some([21.0, 20.3]));
        assert_eq!(highlight.offset, [-17.0, 16.65]);
        assert_eq!(
            hovered_tooltip(&registry, id).unwrap().content.title,
            description
        );

        let Some(WidgetData::Button(button)) = registry
            .get_mut(id)
            .and_then(|frame| frame.widget_data.as_mut())
        else {
            panic!("{name} is not a button")
        };
        button.hovered = false;
        assert!(button.highlight_region().is_none());
        assert!(hovered_tooltip(&registry, id).is_none());
    }
}

#[test]
fn follower_group_finder_leader_selection_tracks_leadership_without_changing_combat_role() {
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        let mut view = View {
            visible: true,
            ..Default::default()
        };
        view.action("follower:leader");
        assert!(view.volunteer_leader, "solo guide selection follows Retail");
        view.leader_available = false;
        view.volunteer_leader = false;
        assert_eq!(
            button(&render(view.clone(), skin), "LFDQueueFrameRoleButtonLeader").0,
            ButtonState::Disabled
        );
        view.action("follower:leader");
        assert!(
            !view.volunteer_leader,
            "grouped non-leader cannot volunteer"
        );
        view.leader_available = true;
        let registry = render(view.clone(), skin);
        assert_eq!(
            button(&registry, "LFDQueueFrameRoleButtonLeader").0,
            ButtonState::Normal
        );
        assert!(
            registry
                .get_by_name("LFDQueueFrameRoleButtonLeaderCheckBox")
                .is_some()
        );
        view.action("follower:leader");
        assert!(view.volunteer_leader);
        assert_eq!(view.role, GroupRoleSnapshot::Damage);
        assert!(
            render(view.clone(), skin)
                .get_by_name("LFDQueueFrameRoleButtonLeaderCheck")
                .is_some()
        );
        view.pending = true;
        view.action("follower:leader");
        assert!(view.volunteer_leader);
        assert_eq!(
            button(&render(view, skin), "LFDQueueFrameRoleButtonLeader").0,
            ButtonState::Disabled
        );
    }
}

#[test]
fn follower_group_finder_preserves_native_paper_and_disabled_category_art_in_both_skins() {
    use ui_toolkit::widgets::texture::TextureSource;
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        let registry = render(
            View {
                visible: true,
                ..Default::default()
            },
            skin,
        );
        let paper = registry
            .get(registry.get_by_name("LFDQueueFrameBackground").unwrap())
            .unwrap();
        assert_eq!((paper.width.value(), paper.height.value()), (512.0, 256.0));
        let Some(WidgetData::Texture(texture)) = &paper.widget_data else {
            panic!("paper texture")
        };
        assert_eq!(texture.source, TextureSource::FileDataId(337_492));
        for index in 1..=3 {
            let name = format!("GroupFinderFrameGroupButton{index}");
            assert_eq!(
                button(&registry, &name).0,
                if index == 1 {
                    ButtonState::Normal
                } else {
                    ButtonState::Disabled
                }
            );
            for part in ["Ring", "Icon"] {
                let frame = registry
                    .get(registry.get_by_name(&format!("{name}{part}")).unwrap())
                    .unwrap();
                let Some(WidgetData::Texture(texture)) = &frame.widget_data else {
                    panic!("category texture")
                };
                assert_eq!(texture.desaturated, index != 1);
            }
        }
    }
}

#[test]
fn follower_group_finder_type_menu_is_a_checked_radio_without_invented_heading() {
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        let registry = render(
            View {
                visible: true,
                type_open: true,
                ..Default::default()
            },
            skin,
        );
        assert!(registry.get_by_name("LFDQueueFrameTypeTitle").is_none());
        assert!(registry.get_by_name("LFDQueueFrameTypeDivider").is_none());
        let menu = registry
            .get(
                registry
                    .get_by_name("LFDQueueFrameTypeDropdownMenu")
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(menu.height.value(), 43.0);
        assert!(
            registry
                .get_by_name("LFDQueueFrameTypeFollowerTick")
                .is_some()
        );
        assert_eq!(
            button(&registry, "LFDQueueFrameTypeFollower").1.as_deref(),
            Some("follower:type:follower")
        );
    }
}

fn button(registry: &FrameRegistry, name: &str) -> (ButtonState, Option<String>) {
    let frame = registry
        .get(registry.get_by_name(name).expect(name))
        .unwrap();
    let Some(WidgetData::Button(button)) = &frame.widget_data else {
        panic!("{name} not a button")
    };
    (button.state, frame.onclick.clone())
}
#[test]
fn follower_group_finder_both_skins_use_the_server_catalog_and_real_queue_action() {
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        let mut view = View {
            visible: true,
            ..Default::default()
        };
        view.receive_catalog(catalog());
        assert_eq!(view.action("follower:select:2436"), None);
        view.action("follower:role:healer");
        let registry = render(view.clone(), skin);
        assert!(registry.get_by_name("PVEFrame").is_some());
        assert_eq!(
            button(&registry, "LFDQueueFrameFindGroupButton")
                .1
                .as_deref(),
            Some("follower:queue")
        );
        assert_eq!(
            button(&registry, "LFDQueueFrameFollowerDungeon2436")
                .1
                .as_deref(),
            Some("follower:select:2436")
        );
        assert_eq!(
            view.action("follower:queue"),
            Some(Action::Queue(QueueForLfg {
                role: GroupRoleSnapshot::Healer,
                dungeon_ids: vec![2436]
            }))
        );
        assert!(view.pending);
        assert_eq!(view.action("follower:queue"), None);
        assert_eq!(
            button(&render(view.clone(), skin), "LFDQueueFrameFindGroupButton").0,
            ButtonState::Disabled
        );
        view.receive(LfgStateUpdate {
            snapshot: None,
            message: None,
            error: Some("already in a group".into()),
        });
        assert!(!view.pending);
        assert_eq!(
            view.state.as_ref().unwrap().error.as_deref(),
            Some("already in a group")
        );
        assert_eq!(
            button(&render(view, skin), "LFDQueueFrameFindGroupButton").0,
            ButtonState::Normal
        );
    }
}
#[test]
fn follower_group_finder_locks_out_of_range_rows_and_blocks_queueing() {
    set_data_root();
    let mut below_range = View {
        visible: true,
        player_level: Some(9),
        ..Default::default()
    };
    below_range.receive_catalog(catalog());
    assert_eq!(
        below_range.level_lock_key(2436),
        Some("LFG_LOCKSTATUS_TOO_LOW_LEVEL")
    );
    assert!(!below_range.can_select(2436));
    assert_eq!(below_range.action("follower:select:2436"), None);

    let locked = render(below_range.clone(), ActiveSkin::Forever);
    let row_name = "LFDQueueFrameFollowerDungeon2436";
    assert_eq!(button(&locked, row_name).0, ButtonState::Disabled);
    assert!(
        locked
            .get_by_name("LFDQueueFrameFollowerDungeon2436CheckBox")
            .is_none()
    );
    let locked_indicator_id = locked
        .get_by_name("LFDQueueFrameFollowerDungeon2436LockedIndicator")
        .expect("locked row has a Retail lock image");
    let locked_indicator = locked.get(locked_indicator_id).unwrap();
    assert_eq!(
        (
            locked_indicator.width.value(),
            locked_indicator.height.value()
        ),
        (12.0, 14.0)
    );
    let Some(WidgetData::Texture(lock_image)) = &locked_indicator.widget_data else {
        panic!("locked row image")
    };
    assert_eq!(lock_image.source, TextureSource::FileDataId(340_023));
    assert_eq!(lock_image.tex_coords, [0.0, 0.71875, 0.0, 0.875]);
    let row_id = locked.get_by_name(row_name).unwrap();
    let (_, binding) = tooltip_owner(&locked, row_id).expect("locked row has a tooltip");
    let tooltip = GameTooltip::from_binding(binding, false, [0.0; 4]).unwrap();
    assert_eq!(tooltip.content.title, "You must advance to a higher level.");
    below_range.selected = Some(2436);
    assert!(!below_range.can_queue());
    assert_eq!(below_range.action("follower:queue"), None);

    let mut in_range = View {
        visible: true,
        player_level: Some(10),
        ..Default::default()
    };
    in_range.receive_catalog(catalog());
    assert_eq!(in_range.level_lock_key(2436), None);
    assert!(in_range.can_select(2436));
    let unlocked = render(in_range.clone(), ActiveSkin::Forever);
    assert_eq!(button(&unlocked, row_name).0, ButtonState::Normal);
    assert!(
        unlocked
            .get_by_name("LFDQueueFrameFollowerDungeon2436CheckBox")
            .is_some()
    );
    assert!(
        unlocked
            .get_by_name("LFDQueueFrameFollowerDungeon2436LockedIndicator")
            .is_none()
    );
    assert_eq!(in_range.action("follower:select:2436"), None);
    assert_eq!(
        in_range.action("follower:queue"),
        Some(Action::Queue(QueueForLfg {
            role: GroupRoleSnapshot::Damage,
            dungeon_ids: vec![2436],
        }))
    );

    let mut above_range = View {
        player_level: Some(71),
        ..Default::default()
    };
    above_range.receive_catalog(catalog());
    assert_eq!(
        above_range.level_lock_key(2436),
        Some("LFG_LOCKSTATUS_TOO_HIGH_LEVEL")
    );
}

#[test]
fn follower_group_finder_localizes_unavailable_gear_source_error() {
    set_data_root();
    let mut view = View {
        visible: true,
        ..Default::default()
    };
    view.receive_catalog(catalog());
    view.receive(LfgStateUpdate {
        snapshot: None,
        message: None,
        error: Some("FOLLOWER_GEAR_SOURCE_UNAVAILABLE".into()),
    });
    let registry = render(view, ActiveSkin::Forever);
    let description = registry
        .get(
            registry
                .get_by_name("LFDQueueFrameFollowerDescription")
                .unwrap(),
        )
        .unwrap();
    let Some(WidgetData::FontString(description)) = &description.widget_data else {
        panic!("follower error should remain visible in the Group Finder description");
    };
    assert_eq!(
        description.text,
        "You cannot enter. This instance is temporarily disabled."
    );
}

#[test]
fn follower_group_finder_localizes_server_level_refusal() {
    set_data_root();
    let mut view = View {
        visible: true,
        ..Default::default()
    };
    view.receive_catalog(catalog());
    view.receive(LfgStateUpdate {
        snapshot: None,
        message: None,
        error: Some("LFG_LOCKSTATUS_TOO_LOW_LEVEL".into()),
    });
    let registry = render(view, ActiveSkin::Forever);
    let description = registry
        .get(
            registry
                .get_by_name("LFDQueueFrameFollowerDescription")
                .unwrap(),
        )
        .unwrap();
    let Some(WidgetData::FontString(description)) = &description.widget_data else {
        panic!("server level refusal should remain visible in the Group Finder description");
    };
    assert_eq!(description.text, "You must advance to a higher level.");
}

#[test]
fn follower_group_finder_empty_catalog_and_stale_selection_cannot_queue() {
    let mut view = View {
        visible: true,
        ..Default::default()
    };
    assert_eq!(view.action("follower:queue"), None);
    view.receive_catalog(catalog());
    view.action("follower:select:99999");
    assert_eq!(view.selected, None);
    view.action("follower:select:2436");
    assert_eq!(view.selected, Some(2436));
    view.receive_catalog(FollowerDungeons { entries: vec![] });
    assert_eq!(view.selected, None);
    assert_eq!(view.action("follower:queue"), None);
    let registry = render(view, ActiveSkin::Modern);
    assert_eq!(
        button(&registry, "LFDQueueFrameFindGroupButton").0,
        ButtonState::Disabled
    );
    assert!(
        registry
            .get_by_name("LFDQueueFrameFollowerDungeon2436")
            .is_none()
    );
}
#[test]
fn follower_group_finder_authoritative_match_stops_duplicate_queue_and_preserves_roles() {
    let mut view = View {
        visible: true,
        ..Default::default()
    };
    view.receive_catalog(catalog());
    view.action("follower:select:2436");
    view.action("follower:queue");
    let update = LfgStateUpdate {
        snapshot: Some(LfgSnapshot {
            queued: false,
            selected_role: Some(GroupRoleSnapshot::Damage),
            dungeon_ids: vec![2436],
            queue_size: 0,
            average_wait_secs: 0,
            in_demand_roles: vec![],
            role_check: None,
            match_found: Some(LfgMatchFoundSnapshot {
                dungeon_id: 2436,
                dungeon_name: "Ruby Life Pools".into(),
                assigned_role: GroupRoleSnapshot::Damage,
                members: [
                    ("Followproof", GroupRoleSnapshot::Damage),
                    ("Captain Garrick", GroupRoleSnapshot::Tank),
                    ("Crenna Earth-Daughter", GroupRoleSnapshot::Healer),
                    ("Meredy Huntswell", GroupRoleSnapshot::Damage),
                    ("Shuja Grimaxe", GroupRoleSnapshot::Damage),
                ]
                .into_iter()
                .map(|(name, role)| LfgMatchMemberSnapshot {
                    name: name.into(),
                    role,
                })
                .collect(),
            }),
        }),
        message: Some("follower party ready".into()),
        error: None,
    };
    view.receive(update.clone());
    assert!(!view.pending);
    assert_eq!(view.state, Some(update));
    assert_eq!(view.action("follower:queue"), None);
    assert_eq!(
        button(
            &render(view, ActiveSkin::Modern),
            "LFDQueueFrameFindGroupButton"
        )
        .0,
        ButtonState::Disabled
    );
}

#[test]
fn follower_group_finder_hides_challenges_tab_below_retail_level_cap_in_forever() {
    let registry = render(
        View {
            visible: true,
            player_level: Some(10),
            ..Default::default()
        },
        ActiveSkin::Forever,
    );

    assert!(registry.get_by_name("PVEFrameTab1").is_some());
    assert!(registry.get_by_name("PVEFrameTab2").is_some());
    assert!(registry.get_by_name("PVEFrameTab3").is_none());
}

#[test]
fn follower_group_finder_panel_tabs_measure_captions_and_follow_set_num_tabs_anchors() {
    let registry = render(
        View {
            visible: true,
            player_level: Some(90),
            ..Default::default()
        },
        ActiveSkin::Forever,
    );
    let labels = ["Group Finder", "Player vs. Player", "Mythic+ Dungeons"];
    let resize = game_engine_ui_model::merchant_frame_component::PanelTabResize {
        max_width: Some((PVE_FRAME_WIDTH - PVE_TAB_LEFT) / labels.len() as f32),
        ..Default::default()
    };
    let mut previous = None;
    for (index, label) in labels.into_iter().enumerate() {
        let name = format!("PVEFrameTab{}", index + 1);
        let frame = registry
            .get(registry.get_by_name(&name).expect(&name))
            .unwrap();
        let (Val::Px(left), Val::Px(top)) = (frame.position.left, frame.position.top) else {
            panic!("{name} position is not in pixels");
        };
        let (Dimension::Fixed(width), Dimension::Fixed(height)) = (frame.width, frame.height)
        else {
            panic!("{name} size is not fixed");
        };
        let expected =
            game_engine_ui_model::merchant_frame_component::resize_panel_tab(label, resize);
        assert_eq!((width, height), (expected.width, PANEL_TAB_HEIGHT));
        assert_eq!(top, PVE_TAB_TOP);
        if let Some((previous_left, previous_width)) = previous {
            assert_eq!(left, previous_left + previous_width + PANEL_TAB_ANCHOR_GAP);
            assert!(left >= previous_left + previous_width, "tabs overlap");
        } else {
            assert_eq!(left, PVE_TAB_LEFT);
        }
        let text = registry
            .get(registry.get_by_name(&format!("{name}Text")).unwrap())
            .unwrap();
        let (Val::Px(text_left), _) = (text.position.left, text.position.top) else {
            panic!("{name} caption position is not in pixels");
        };
        let Dimension::Fixed(text_width) = text.width else {
            panic!("{name} caption width is not fixed");
        };
        assert!(text_left >= 0.0);
        assert!(text_left + text_width <= width);
        previous = Some((left, width));
    }
}
