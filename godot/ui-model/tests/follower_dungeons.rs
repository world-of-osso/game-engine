use game_engine_ui_model::follower_dungeons::{Action, GroupFinderPage, View, follower_screen};
use game_engine_ui_model::game_tooltip::{GameTooltip, OwnerSide, TooltipAnchor};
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
    shared.insert(view.clone());
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(follower_screen).sync(&shared, &mut registry);
    game_engine_ui_model::follower_dungeons::apply_follower_postsetup(&mut registry, &view);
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
fn follower_group_finder_role_hover_shows_role_title_wrapped_body_and_right_anchor() {
    let mut registry = render(
        View {
            visible: true,
            ..Default::default()
        },
        ActiveSkin::Forever,
    );
    for (role, title, description) in [
        (
            "Tank",
            "Tank",
            "Indicates that you are willing to protect allies from harm by ensuring that enemies are attacking you instead of them.",
        ),
        (
            "Healer",
            "Healer",
            "Indicates that you are willing to heal your allies when they take damage.",
        ),
        (
            "DPS",
            "Damage",
            "Indicates that you are willing to take on the role of dealing damage to enemies.",
        ),
        (
            "Leader",
            "Guide",
            "Indicates that you are an experienced player and are comfortable instructing the group in how to overcome the encounters.",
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

        let tooltip = hovered_tooltip(&registry, id).expect("hovered role tooltip");
        assert_eq!(tooltip.content.title, title);
        assert_eq!(
            tooltip
                .content
                .lines
                .iter()
                .map(|line| line.left_text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            description
        );
        assert!(
            tooltip.content.lines.len() > 1,
            "description wraps to lines"
        );
        assert!(matches!(
            tooltip.anchor,
            TooltipAnchor::OwnerOffset {
                side: OwnerSide::Right,
                ..
            }
        ));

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
fn follower_group_finder_pending_roles_keep_hover_content_and_append_a_red_reason() {
    let mut view = View {
        visible: true,
        ..Default::default()
    };
    view.receive_catalog(catalog());
    view.action("follower:select:2436");
    let ready = render(view.clone(), ActiveSkin::Forever);
    assert!(matches!(
        view.action("follower:queue"),
        Some(Action::Queue(_))
    ));
    let pending = render(view, ActiveSkin::Forever);
    for role in ["Tank", "Healer", "DPS", "Leader"] {
        let name = format!("LFDQueueFrameRoleButton{role}");
        let original = role_tooltip(&ready, &name);
        let disabled = role_tooltip(&pending, &name);
        assert_eq!(button(&pending, &name).0, ButtonState::Disabled);
        assert_eq!(disabled.content.title, original.content.title);
        assert_eq!(disabled.content.title_color, original.content.title_color);
        assert!(
            disabled.content.lines.len() > original.content.lines.len(),
            "{role} lost its description or reason"
        );
        assert_eq!(disabled.anchor, original.anchor);
        let (body, reason) = disabled
            .content
            .lines
            .split_at(original.content.lines.len());
        assert_eq!(body, original.content.lines);
        assert!(
            reason
                .iter()
                .all(|line| line.left_color == [1.0, 0.0, 0.0, 1.0])
        );
        assert_eq!(
            reason
                .iter()
                .map(|line| line.left_text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            "You cannot change roles while your queue request is pending."
        );
    }
}

fn role_tooltip(registry: &FrameRegistry, name: &str) -> GameTooltip {
    let id = registry.get_by_name(name).unwrap();
    let (_, binding) = tooltip_owner(registry, id).unwrap();
    let enabled = button(registry, name).0 != ButtonState::Disabled;
    GameTooltip::from_binding(binding, enabled, [0.0; 4]).expect("role tooltip")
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
        let guide = "LFDQueueFrameRoleButtonLeader";
        let unavailable = render(view.clone(), skin);
        assert_eq!(button(&unavailable, guide).0, ButtonState::Disabled);
        let tooltip = role_tooltip(&unavailable, guide);
        assert_eq!(tooltip.content.title, "Guide");
        assert!(!tooltip.content.lines.is_empty());
        assert!(
            tooltip
                .content
                .lines
                .iter()
                .all(|line| line.left_color != [1.0, 0.0, 0.0, 1.0])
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
fn follower_group_finder_list_uses_retail_background_and_checkbox_art() {
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        let mut view = View {
            visible: true,
            ..Default::default()
        };
        view.receive_catalog(catalog());
        view.selected = Some(2436);
        let mut registry = render(view, skin);

        let parent_id = registry
            .get_by_name("LFDParentFrame")
            .expect("Retail LFD parent frame");
        let streak_id = registry
            .get_by_name("LFDParentFrameTopTileStreaks")
            .expect("Retail top tile streaks");
        let streak = registry.get(streak_id).unwrap();
        assert_eq!(streak.parent_id, Some(parent_id));
        assert!(streak.visible);
        assert_eq!(
            (
                streak.position.left,
                streak.position.top,
                streak.width.value(),
                streak.height.value(),
            ),
            (Val::Px(0.0), Val::Px(-21.0), 336.0, 43.0)
        );
        assert_eq!(streak.draw_layer, ui_toolkit::strata::DrawLayer::Border);
        let Some(WidgetData::Texture(streak_texture)) = &streak.widget_data else {
            panic!("top tile streak texture")
        };
        assert!(streak_texture.horiz_tile);
        assert!(matches!(
            streak_texture.source,
            TextureSource::FileDataId(_)
        ));
        if skin == ActiveSkin::Forever {
            assert_eq!(streak_texture.source, TextureSource::FileDataId(1_723_833));
        }

        let queue_id = registry.get_by_name("LFDQueueFrame").expect("queue frame");
        let paper_id = registry
            .get_by_name("LFDQueueFrameBackground")
            .expect("Retail queue paper");
        let paper = registry.get(paper_id).unwrap();
        assert_eq!(paper.parent_id, Some(queue_id));
        assert_eq!(
            (
                paper.position.left,
                paper.position.top,
                paper.width.value(),
                paper.height.value(),
            ),
            (Val::Px(6.0), Val::Px(146.0), 512.0, 256.0)
        );
        assert_eq!(paper.draw_layer, ui_toolkit::strata::DrawLayer::Border);
        let Some(WidgetData::Texture(paper_texture)) = &paper.widget_data else {
            panic!("queue paper texture")
        };
        assert_eq!(paper_texture.source, TextureSource::FileDataId(337_492));

        let inset_id = registry
            .get_by_name("LFDParentFrameInset")
            .expect("Retail inset frame");
        let inset_bg = registry
            .get(registry.get_by_name("LFDParentFrameInsetBg").unwrap())
            .unwrap();
        assert_eq!(inset_bg.parent_id, Some(inset_id));
        assert_eq!(
            inset_bg.draw_layer,
            ui_toolkit::strata::DrawLayer::Background
        );
        let Some(WidgetData::Texture(inset_texture)) = &inset_bg.widget_data else {
            panic!("inset background texture")
        };
        assert_eq!(inset_texture.source, TextureSource::FileDataId(374_154));
        assert!(inset_texture.horiz_tile && inset_texture.vert_tile);

        let checkbox_id = registry
            .get_by_name("LFDQueueFrameFollowerDungeon2436CheckBox")
            .expect("dungeon checkbox art");
        let checkbox = registry.get(checkbox_id).unwrap();
        assert_eq!(
            (
                checkbox.position.left,
                checkbox.position.top,
                checkbox.width.value(),
                checkbox.height.value(),
            ),
            (Val::Px(21.0), Val::Px(0.0), 20.0, 20.0)
        );
        let Some(WidgetData::Button(checkbox_data)) = &checkbox.widget_data else {
            panic!("dungeon checkbox control")
        };
        assert!(checkbox_data.checked);
        assert_eq!(
            checkbox_data.checked_region().unwrap().source,
            TextureSource::FileDataId(130_751)
        );
        let mut pushed_checkbox = checkbox_data.clone();
        pushed_checkbox.state = ButtonState::Pushed;
        assert_eq!(
            pushed_checkbox.base_texture().unwrap().source,
            TextureSource::FileDataId(130_752)
        );
        assert_eq!(
            checkbox_data.normal_texture.as_ref().unwrap().source,
            TextureSource::FileDataId(130_755)
        );
        assert_eq!(
            checkbox_data.pushed_texture.as_ref().unwrap().source,
            TextureSource::FileDataId(130_752)
        );
        let highlight = checkbox_data.highlight_texture.as_ref().unwrap();
        assert_eq!(highlight.source, TextureSource::FileDataId(130_753));
        assert_eq!(highlight.blend_mode, BlendMode::Additive);
        assert_eq!(
            checkbox_data.checked_texture.as_ref().unwrap().source,
            TextureSource::FileDataId(130_751)
        );
        assert_eq!(
            checkbox_data
                .disabled_checked_texture
                .as_ref()
                .unwrap()
                .source,
            TextureSource::FileDataId(130_750)
        );
        assert_eq!(
            button(&registry, "LFDQueueFrameFollowerDungeon2436CheckBox")
                .1
                .as_deref(),
            Some("follower:select:2436")
        );
        let Some(WidgetData::Button(checkbox)) = registry
            .get_mut(checkbox_id)
            .and_then(|frame| frame.widget_data.as_mut())
        else {
            panic!("dungeon checkbox control")
        };
        checkbox.hovered = true;
        let Some(WidgetData::Button(checkbox)) = &registry.get(checkbox_id).unwrap().widget_data
        else {
            panic!("dungeon checkbox control")
        };
        let hover = checkbox.highlight_region().expect("checkbox hover art");
        assert_eq!(hover.source, TextureSource::FileDataId(130_753));
        assert_eq!(hover.blend_mode, BlendMode::Additive);

        let mut unchecked_view = View {
            visible: true,
            ..Default::default()
        };
        unchecked_view.receive_catalog(catalog());
        let unchecked = render(unchecked_view, skin);
        let unchecked_id = unchecked
            .get_by_name("LFDQueueFrameFollowerDungeon2436CheckBox")
            .unwrap();
        let Some(WidgetData::Button(unchecked_checkbox)) =
            &unchecked.get(unchecked_id).unwrap().widget_data
        else {
            panic!("unchecked dungeon checkbox")
        };
        assert!(!unchecked_checkbox.checked);
        assert!(unchecked_checkbox.checked_region().is_none());

        let mut pending_view = View {
            visible: true,
            ..Default::default()
        };
        pending_view.receive_catalog(catalog());
        pending_view.selected = Some(2436);
        pending_view.pending = true;
        let pending = render(pending_view, skin);
        let pending_id = pending
            .get_by_name("LFDQueueFrameFollowerDungeon2436CheckBox")
            .unwrap();
        let Some(WidgetData::Button(pending_checkbox)) =
            &pending.get(pending_id).unwrap().widget_data
        else {
            panic!("disabled dungeon checkbox")
        };
        assert_eq!(pending_checkbox.state, ButtonState::Disabled);
        assert_eq!(
            pending_checkbox.checked_region().unwrap().source,
            TextureSource::FileDataId(130_750)
        );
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
    view.action("follower:role:tank");
    assert_eq!(view.role, GroupRoleSnapshot::Damage);
    let registry = render(view, ActiveSkin::Modern);
    assert_eq!(
        button(&registry, "LFDQueueFrameFindGroupButton").0,
        ButtonState::Disabled
    );
    let tank = "LFDQueueFrameRoleButtonTank";
    assert_eq!(button(&registry, tank).0, ButtonState::Disabled);
    let tooltip = role_tooltip(&registry, tank);
    let reason = tooltip
        .content
        .lines
        .iter()
        .filter(|line| line.left_color == [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(
        reason
            .map(|line| line.left_text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        "You cannot change roles in an active follower dungeon."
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

fn challenges_page(score: Option<u32>) -> View {
    let dungeons = [
        (588, 2_993, "Altar of Fangs", 7_956_176),
        (399, 2_521, "Ruby Life Pools", 4_746_639),
        (250, 1_877, "Temple of Sethraliss", 2_178_734),
        (249, 1_762, "Kings' Rest", 2_178_730),
        (584, 2_859, "The Blinding Vale", 7_478_534),
        (585, 2_923, "Voidscar Arena", 7_479_112),
        (586, 2_825, "Den of Nalorakk", 7_478_536),
        (587, 2_813, "Murder Row", 7_467_179),
    ]
    .into_iter()
    .enumerate()
    .map(
        |(index, (challenge_id, map_id, name, icon_file_data_id))| MythicPlusSeasonDungeon {
            challenge_id,
            map_id,
            name: name.into(),
            icon_file_data_id,
            best: (index == 0).then_some(MythicPlusBestRun {
                level: 8,
                elapsed_ms: 1_465_000,
                time_limit_ms: 1_800_000,
            }),
        },
    )
    .collect();
    View {
        visible: true,
        player_level: Some(90),
        page: GroupFinderPage::MythicPlus,
        challenge: ChallengeSnapshot {
            keys: vec![KeystoneInfo {
                item_guid: 42,
                item_id: 180_653,
                challenge_id: 588,
                level: 8,
                affixes: vec![148, 10],
            }],
            ..Default::default()
        },
        mythic_plus: Some(MythicPlusPageSnapshot {
            season_id: 120,
            season_name: "Midnight Season 2".into(),
            weekly_affixes: vec![
                MythicPlusAffix {
                    id: 148,
                    name: "Xal'atath's Bargain: Ascendant".into(),
                    icon_file_data_id: 5_976_939,
                },
                MythicPlusAffix {
                    id: 10,
                    name: "Fortified".into(),
                    icon_file_data_id: 463_829,
                },
            ],
            dungeons,
            overall_score: score,
            error: None,
        }),
        ..Default::default()
    }
}

fn test_frame<'a>(registry: &'a FrameRegistry, name: &str) -> &'a ui_toolkit::frame::Frame {
    registry
        .get(registry.get_by_name(name).expect(name))
        .expect(name)
}

fn label_text(registry: &FrameRegistry, name: &str) -> String {
    let frame = test_frame(registry, name);
    let Some(WidgetData::FontString(label)) = &frame.widget_data else {
        panic!("{name} must be a FontString")
    };
    label.text.clone()
}

#[test]
fn group_finder_challenges_tab_is_forever_only_and_level_gated() {
    for (skin, level, opens) in [
        (ActiveSkin::Forever, 89, false),
        (ActiveSkin::Forever, 90, true),
        (ActiveSkin::Modern, 90, false),
    ] {
        set_thread_skin(skin);
        let mut view = View {
            visible: true,
            player_level: Some(level),
            ..Default::default()
        };
        assert_eq!(
            view.action("follower:mythic-plus"),
            opens.then_some(Action::MythicPlus),
            "{skin:?} level {level}"
        );
        let registry = render(view, skin);
        assert_eq!(
            registry.get_by_name("PVEFrameTab3").is_some(),
            skin == ActiveSkin::Forever && level >= 90
        );
    }
}

#[test]
fn forever_challenges_page_renders_server_affixes_keystone_bests_and_optional_score() {
    let view = challenges_page(None);
    let registry = render(view, ActiveSkin::Forever);

    assert!(registry.get_by_name("ChallengesFrame").is_some());
    assert!(registry.get_by_name("LFDParentFrame").is_none());
    assert_eq!(
        label_text(&registry, "ChallengesCurrentKeystoneLevel"),
        "Current Keystone +8"
    );
    assert_eq!(
        label_text(&registry, "ChallengesCurrentKeystoneDungeon"),
        "Altar of Fangs"
    );
    assert_eq!(
        label_text(&registry, "ChallengesDungeonIcon1HighestLevel"),
        "8"
    );
    assert_eq!(label_text(&registry, "ChallengesSeasonBest"), "SEASON BEST");
    assert_eq!(
        label_text(&registry, "PVEFrameTitleText"),
        "Midnight Season 2"
    );
    assert!(registry.get_by_name("ChallengesDungeonScore").is_none());
    assert!(registry.get_by_name("ChallengesAffix2").is_some());
    assert!(registry.get_by_name("ChallengesAffix3").is_none());
    assert!(registry.get_by_name("ChallengesDungeonIcon8").is_some());

    let large_rune = test_frame(&registry, "ChallengesRunesLarge");
    assert_eq!(
        (large_rune.width.value(), large_rune.height.value()),
        (196.0, 196.0)
    );
    assert_eq!(large_rune.position.left, Val::Px(83.0));
    assert_eq!(large_rune.position.top, Val::Px(60.0));
    let small_rune = test_frame(&registry, "ChallengesRunesSmall");
    assert_eq!(
        (small_rune.width.value(), small_rune.height.value()),
        (125.0, 125.0)
    );
    assert_eq!(small_rune.position.left, Val::Px(117.5));
    assert_eq!(small_rune.position.top, Val::Px(95.5));
    let affix = test_frame(&registry, "ChallengesAffix1");
    assert_eq!(affix.position.left, Val::Px(224.0));
    assert_eq!(affix.position.top, Val::Px(67.0));

    let icon = test_frame(&registry, "ChallengesDungeonIcon1");
    assert_eq!((icon.width.value(), icon.height.value()), (66.75, 66.75));
    assert_eq!(icon.position.left, Val::Px(6.5));
    assert_eq!(icon.position.top, Val::Px(356.25));
    assert!(matches!(
        &test_frame(&registry, "ChallengesDungeonIcon1Icon").widget_data,
        Some(WidgetData::Texture(texture)) if !texture.desaturated
    ));
    assert!(matches!(
        &test_frame(&registry, "ChallengesDungeonIcon2Icon").widget_data,
        Some(WidgetData::Texture(texture)) if texture.desaturated
    ));

    let (_, binding) = tooltip_owner(
        &registry,
        registry.get_by_name("ChallengesDungeonIcon1").unwrap(),
    )
    .expect("season best has a tooltip");
    assert_eq!(binding.title.as_deref(), Some("Altar of Fangs"));
    assert_eq!(binding.text.as_deref(), Some("Best Run: +8 — 24:25"));
    let (_, affix) = tooltip_owner(&registry, registry.get_by_name("ChallengesAffix1").unwrap())
        .expect("weekly affix has a tooltip");
    assert_eq!(
        affix.title.as_deref(),
        Some("Xal'atath's Bargain: Ascendant")
    );

    let zero = render(challenges_page(Some(0)), ActiveSkin::Forever);
    assert_eq!(label_text(&zero, "ChallengesDungeonScore"), "0");
}
