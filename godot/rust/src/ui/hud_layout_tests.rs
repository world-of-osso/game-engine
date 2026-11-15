//! HUD frames sit where the active preset puts them: Modern at the Retail Modern Edit Mode
//! anchors, Forever at FlareUI's unit-frame positions and Forever's Camelot constants. A
//! preset switch goes through the canvas skin mirror, as `GameClient::apply_ui_layout` does.

use std::collections::HashMap;

use game_engine_core::client_options_data::{MAX_UI_SCALE, MIN_UI_SCALE};
use game_engine_ui_model::bags_bar_component::BagBarState;
use game_engine_ui_model::buff_frame_component::{
    BUFF_FRAME, BuffFrameState, DEBUFF_FRAME, buff_frame_screen,
};
use game_engine_ui_model::casting_bar_frame_component::{
    CastingBarState, casting_bar_frame_screen,
};
use game_engine_ui_model::chat_frame_component::{
    CHAT_FLARE_SKIN, CHAT_FRAME, ChatFrameView, chat_frame_screen,
};
use game_engine_ui_model::compact_unit_frame_component::{CompactUnitView, UnitStatus};
use game_engine_ui_model::damage_meter_component::{
    DAMAGE_METER_ROOT, damage_meter_row_name, damage_meter_screen,
};
use game_engine_ui_model::damage_meter_data::{DamageMeterRow, DamageMeterView};
use game_engine_ui_model::group_frames_component::{
    GroupFramesState, PARTY_FRAME, RAID_FRAME, group_frames_screen,
};
use game_engine_ui_model::inworld_unit_frames_component::class_bars::settled_view;
use game_engine_ui_model::inworld_unit_frames_component::{
    InWorldUnitFramesState, PetFrameState, PowerBarState, SmallUnitFrameState, UnitFrameMenuState,
    UnitFrameState, inworld_unit_frames_screen,
};
use game_engine_ui_model::main_action_bar_component::{
    ActionBar, MAIN_ACTION_BAR, MainActionBarState, main_action_bar_screen,
};
use game_engine_ui_model::micro_menu::{MICRO_MENU, MicroMenuView, micro_menu_screen};
use game_engine_ui_model::minimap::{
    FOREVER_CLUSTER_SIZE, MINIMAP_CLUSTER, MINIMAP_DISPLAY, MINIMAP_INFO_BAR, MINIMAP_INFO_BAR_GAP,
    MINIMAP_INFO_BAR_HEIGHT, MinimapClusterState, minimap_cluster_screen,
};
use game_engine_ui_model::objective_tracker_component::{
    ObjectiveLine, ObjectiveLineStyle, ObjectiveTrackerState, TRACKER_FRAME, TrackedQuest,
    objective_tracker_screen,
};
use game_engine_ui_model::pet_action_bar_component::{PetActionBarState, pet_action_bar_screen};
use game_engine_ui_model::status::{ClassBar, ClassBarResource};
use game_engine_ui_model::xp_bar_component::{XpBarState, xp_bar_screen};
use shared::components::PowerType;
use shared::protocol::GroupRoleSnapshot;
use ui_toolkit::atlas::ActiveSkin;
use ui_toolkit::layout::LayoutRect;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::widget_def::Element;

use super::ui_parent::UiParent;
use super::{RegistryModel, ScreenPostsetup};
use crate::ui::layout::compute_layout_with_intrinsics;

/// A 16:9 viewport whose UIParent canvas is 1366×768 UI units (scale 2).
const VIEWPORT: (f32, f32) = (2732.0, 1536.0);
/// `ClientOptions` default, checked with both configured scale limits.
const DEFAULT_USER_UI_SCALE: f32 = 1.0;

fn model<T: 'static>(state: T, build: fn(&SharedContext) -> Element) -> RegistryModel {
    set_data_root();
    let mut shared = SharedContext::new();
    shared.insert(state);
    RegistryModel {
        screen: Screen::new(build),
        shared,
        registry: UiParent::for_viewport(VIEWPORT.0, VIEWPORT.1).registry(),
        icon_masks: Default::default(),
        postsetup: ScreenPostsetup::None,
    }
}

fn member(name: &str) -> CompactUnitView {
    CompactUnitView {
        name: name.into(),
        class_rgb: [1.0, 1.0, 1.0],
        health_fraction: Some(1.0),
        power: None,
        role: GroupRoleSnapshot::None,
        status: UnitStatus::Online,
        in_range: true,
        selected: false,
        ready: None,
        debuffs: Vec::new(),
    }
}

/// Player, target, target of target, focus and pet frames, all shown.
fn unit_frames() -> InWorldUnitFramesState {
    let target = UnitFrameState::named("Fbhudtarget");
    InWorldUnitFramesState {
        show_player_frame: true,
        show_target_frame: true,
        target_cast: None,
        player: UnitFrameState::named("Fbhud"),
        target_of_target: Some(SmallUnitFrameState::from(&target)),
        focus: Some(SmallUnitFrameState::from(&target)),
        target: Some(target),
        pet: Some(PetFrameState {
            name: "Wolf".into(),
            health_fraction: 1.0,
            reaction: None,
            health_text: Default::default(),
            power: None,
            power_text: Default::default(),
        }),
        bosses: Vec::new(),
        menu: UnitFrameMenuState::default(),
        personal_resource: None,
    }
}

fn shown_micro_menu() -> RegistryModel {
    let mut model = model(MicroMenuView::default(), micro_menu_screen);
    model
        .shared
        .insert(game_engine_core::ui_layout_data::LayoutSettings {
            show_micro_menu: Some(true),
            ..Default::default()
        });
    model
}

/// Every HUD canvas with each positioned frame shown (micro menu explicitly opted in).
fn hud() -> Vec<RegistryModel> {
    // The objective tracker measures its header text.
    set_data_root();
    let groups = GroupFramesState {
        party: vec![member("Fbhud")],
        raid: vec![vec![member("Fbhud")]],
        ..Default::default()
    };
    let cast = CastingBarState {
        visible: true,
        ..Default::default()
    };
    vec![
        model(unit_frames(), inworld_unit_frames_screen),
        model(cast, casting_bar_frame_screen),
        // A paladin's bar.
        model(
            MainActionBarState {
                player_class: Some(2),
                ..Default::default()
            },
            main_action_bar_screen,
        ),
        model(
            PetActionBarState {
                visible: true,
                ..Default::default()
            },
            pet_action_bar_screen,
        ),
        shown_micro_menu(),
        // The bag bar as the client mounts it: inside the bags canvas's composed screen.
        model(
            crate::bags::BagsView::closed(BagBarState::default()),
            crate::bags::bags_screen,
        ),
        model(BuffFrameState::default(), buff_frame_screen),
        model(MinimapClusterState::default(), minimap_cluster_screen),
        model(groups, group_frames_screen),
        model(DamageMeterView::default(), damage_meter_screen),
        model(
            ChatFrameView {
                input_open: true,
                scrolled_up: true,
                ..Default::default()
            },
            chat_frame_screen,
        ),
        model(ObjectiveTrackerState::default(), objective_tracker_screen),
        model(
            XpBarState {
                xp: 250,
                next_level_xp: 1000,
                rested_xp: 400,
                hovered: false,
            },
            xp_bar_screen,
        ),
    ]
}

fn five_member_party() -> GroupFramesState {
    GroupFramesState {
        party: (0..5)
            .map(|index| {
                let name = if index == 0 {
                    "Player".to_owned()
                } else {
                    format!("Follower{index}")
                };
                member(&name)
            })
            .collect(),
        ..Default::default()
    }
}

fn five_member_damage_meter() -> DamageMeterView {
    DamageMeterView {
        rows: (0..5)
            .map(|index| DamageMeterRow {
                name_text: if index == 0 {
                    "1. Player".into()
                } else {
                    format!("{}. Follower{index}", index + 1)
                },
                value_text: format!("{}K (40.0)", 5 - index),
                fraction: 1.0 - index as f32 * 0.15,
                color: [0.25, 0.78, 0.92],
                class_id: 8,
                spec_icon_fdid: None,
                is_local_player: index == 0,
            })
            .collect(),
        ..Default::default()
    }
}

fn hud_with_five_member_party_and_meter() -> Vec<RegistryModel> {
    let mut hud = hud();
    for canvas in &mut hud {
        if canvas.shared.get::<GroupFramesState>().is_some() {
            canvas.shared.insert(five_member_party());
        }
        if canvas.shared.get::<DamageMeterView>().is_some() {
            canvas.shared.insert(five_member_damage_meter());
        }
    }
    hud
}

fn visible_rect(hud: &[RegistryModel], name: &str) -> Option<LayoutRect> {
    let model = hud
        .iter()
        .find(|model| model.registry.get_by_name(name).is_some())?;
    let id = model.registry.get_by_name(name)?;
    let mut parent = Some(id);
    while let Some(parent_id) = parent {
        let frame = model.registry.get(parent_id)?;
        if !frame.visible {
            return None;
        }
        parent = frame.parent_id;
    }
    let bounds = compute_layout_with_intrinsics(&model.registry, &HashMap::new()).ok()?;
    bounds.get(&id).cloned()
}

/// Use the same in-world scale and logical viewport dimensions as RegistryUi.
fn resize_to_inworld_viewport(
    hud: &mut [RegistryModel],
    viewport: [f32; 2],
    user_scale: f32,
) -> f32 {
    let scale = crate::ui_scale::effective_ui_scale(viewport, user_scale, true);
    let (width, height) = (viewport[0] / scale, viewport[1] / scale);
    for canvas in hud {
        canvas.registry = ui_toolkit::registry::FrameRegistry::new(width, height);
        canvas.registry.ui_scale = scale;
    }
    scale
}

/// Atlas tables and fonts load from the checkout's `data/`.
fn set_data_root() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
}

fn sync(hud: &mut [RegistryModel], skin: ActiveSkin) {
    // Production switches the atlas/chrome skin before mirroring it into each canvas.
    ui_toolkit::atlas::set_thread_skin(skin);
    for model in hud {
        model.sync_skin(skin);
    }
}

/// `name`'s rect on the canvas, in UI units.
fn rect(hud: &[RegistryModel], name: &str) -> LayoutRect {
    let model = hud
        .iter()
        .find(|model| model.registry.get_by_name(name).is_some())
        .unwrap_or_else(|| panic!("no canvas draws {name}"));
    let bounds = compute_layout_with_intrinsics(&model.registry, &HashMap::new()).unwrap();
    bounds[&model.registry.get_by_name(name).unwrap()].clone()
}

fn rects_overlap(left: &LayoutRect, right: &LayoutRect) -> bool {
    left.x < right.x + right.width
        && right.x < left.x + left.width
        && left.y < right.y + right.height
        && right.y < left.y + left.height
}

fn top_left(hud: &[RegistryModel], name: &str) -> (f32, f32) {
    let rect = rect(hud, name);
    (rect.x, rect.y)
}

/// Right edge and top.
fn top_right(hud: &[RegistryModel], name: &str) -> (f32, f32) {
    let rect = rect(hud, name);
    (rect.x + rect.width, rect.y)
}

fn assert_rect(hud: &[RegistryModel], name: &str, expected: (f32, f32, f32, f32)) {
    let r = rect(hud, name);
    let actual = (r.x, r.y, r.width, r.height);
    for (a, b) in [
        (actual.0, expected.0),
        (actual.1, expected.1),
        (actual.2, expected.2),
        (actual.3, expected.3),
    ] {
        assert!((a - b).abs() < 0.001, "{name}: {actual:?} != {expected:?}");
    }
}

fn assert_modern(hud: &[RegistryModel]) {
    // Centre x 683, bottom 768. PlayerFrame BOTTOMRIGHT and TargetFrame BOTTOMLEFT at BOTTOM
    // (∓300, 250), 232×100.
    assert_eq!(top_left(hud, "PlayerFrame"), (151.0, 418.0));
    assert_eq!(top_left(hud, "TargetFrame"), (983.0, 418.0));
    // 99.75×38.25 small frames right of the target, tops on its 67-high FrameTexture.
    assert_eq!(top_left(hud, "TargetOfTargetFrame"), (1223.0, 434.5));
    assert_eq!(top_left(hud, "FocusFrame"), (1330.75, 434.5));
    // 120×49 PetFrame under PlayerFrame's BOTTOM + (30, 25).
    assert_eq!(top_left(hud, "PetFrame"), (244.5, 493.0));
    // 264×28 cast bar BOTTOM 152; 562×45 main bar BOTTOM 45.
    assert_eq!(top_left(hud, "PlayerCastingBarFrame"), (551.0, 588.0));
    assert_eq!(top_left(hud, MAIN_ACTION_BAR.0), (402.0, 678.0));
    // 329×40 micro menu BOTTOMRIGHT (-6, 6); 208×47 bags bar TOPRIGHT (-6, 96).
    assert_eq!(top_left(hud, MICRO_MENU), (1031.0, 722.0));
    assert_eq!(top_right(hud, "BagsBar"), (1360.0, 672.0));
    assert_rect(hud, MAIN_ACTION_BAR.0, (402.0, 678.0, 562.0, 45.0));
    assert_rect(hud, "MainActionBarLeftEndCap", (306.5, 647.0, 104.5, 98.0));
    assert_rect(hud, "MainActionBarRightEndCap", (956.0, 647.0, 104.5, 98.0));
    assert_rect(hud, MICRO_MENU, (1031.0, 722.0, 329.0, 40.0));
    assert_rect(hud, "BagsBar", (1152.0, 672.0, 208.0, 47.0));
    assert_rect(hud, "PetActionBar", (402.0, 643.0, 318.0, 30.0));
    assert_rect(hud, DAMAGE_METER_ROOT.0, (0.0, 0.0, 400.0, 140.0));
    assert_rect(hud, CHAT_FRAME.0, (0.0, 448.0, 500.0, 280.0));
    assert_rect(hud, "ChatFrame1EditBox", (0.0, 696.0, 500.0, 32.0));
    assert_rect(
        hud,
        "ChatFrame1ScrollToBottomButton",
        (467.0, 657.0, 26.0, 28.0),
    );
    assert_modern_edit_mode_systems(hud);
    assert_eq!(top_left(hud, PARTY_FRAME), (22.0, 147.0));
    // Flush right (user decision 2026-10-05); Retail is TOPRIGHT (-110, -275),
    // Mainline/EditModePresetLayouts.lua:549-554.
    assert_eq!(top_right(hud, TRACKER_FRAME), (1366.0, 275.0));
}

/// Systems whose anchors the Forever preset shares with Modern.
fn assert_modern_edit_mode_systems(hud: &[RegistryModel]) {
    assert_eq!(top_right(hud, BUFF_FRAME.0), (1111.0, 10.0));
    assert_eq!(top_right(hud, DEBUFF_FRAME.0), (1096.0, 155.0));
    assert_eq!(top_right(hud, MINIMAP_CLUSTER), (1366.0, 0.0));
    assert_eq!(top_left(hud, RAID_FRAME), (22.0, 145.0));
}

#[test]
fn xp_bar_canvas_mirrors_skin_and_repositions_with_the_hud() {
    let mut hud = hud();
    sync(&mut hud, ActiveSkin::Modern);
    assert_rect(&hud, "ExperienceBar", (397.5, 751.0, 571.0, 17.0));
    sync(&mut hud, ActiveSkin::Forever);
    assert_rect(&hud, "ExperienceBar", (385.0, 6.0, 596.0, 17.0));
    sync(&mut hud, ActiveSkin::Modern);
    assert_rect(&hud, "ExperienceBar", (397.5, 751.0, 571.0, 17.0));
}

#[test]
fn modern_preset_keeps_the_retail_modern_hud_positions() {
    let mut hud = hud();
    sync(&mut hud, ActiveSkin::Modern);
    assert_modern(&hud);
}

#[test]
fn raidoverlap_two_member_raid_clears_player_in_both_presets_and_viewports() {
    for viewport in [(1920.0, 1080.0), (1280.0, 720.0)] {
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            let groups = GroupFramesState {
                raid: vec![vec![member("Mailalpha"), member("Mailbeta")]],
                ..Default::default()
            };
            let mut frames = vec![
                model(unit_frames(), inworld_unit_frames_screen),
                model(groups, group_frames_screen),
            ];
            for frame in &mut frames {
                // Options' explicit uiScale 1 uses viewport-sized logical bounds,
                // unlike the implicit Retail 768-unit canvas used by model().
                frame.registry = ui_toolkit::registry::FrameRegistry::new(viewport.0, viewport.1);
            }
            sync(&mut frames, skin);
            let player = rect(&frames, "PlayerFrame");
            let raid = rect(&frames, RAID_FRAME);
            assert_rect(&frames, RAID_FRAME, (22.0, 145.0, 576.0, 86.0));
            assert!(
                !intersects(&raid, &player),
                "{skin:?} {viewport:?}: raid {raid:?} overlaps player {player:?}"
            );
            for name in ["CompactRaidGroup1Member1", "CompactRaidGroup1Member2"] {
                assert!(!intersects(&rect(&frames, name), &player));
            }
        }
    }
}

fn intersects(a: &LayoutRect, b: &LayoutRect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// The reference block as the layout engine places it: three bars of 9, 9 and 10 buttons
/// centred on the 1366-wide canvas and stacked upward, class shields beside the lower rows
/// covering no button, the pet bar above all of it.
fn assert_forever_action_bars(hud: &[RegistryModel]) {
    let bar_names = [
        MAIN_ACTION_BAR.0,
        "MultiBarBottomLeft",
        "MultiBarBottomRight",
    ];
    let bars = bar_names.map(|name| rect(hud, name));
    for (name, bar) in bar_names.iter().zip(&bars) {
        assert!((bar.x + bar.width / 2.0 - 683.0).abs() < 0.001, "{name}");
    }
    assert!(bars[1].y + bars[1].height < bars[0].y);
    assert!(bars[2].y + bars[2].height < bars[1].y);
    let model = hud
        .iter()
        .find(|model| model.registry.get_by_name(MAIN_ACTION_BAR.0).is_some())
        .unwrap();
    let buttons: Vec<(String, LayoutRect)> = ActionBar::ALL
        .into_iter()
        .flat_map(|bar| (0..12).map(move |index| bar.button_name(index)))
        .filter(|name| model.registry.get_by_name(name).is_some())
        .map(|name| {
            let button = rect(hud, &name);
            (name, button)
        })
        .collect();
    assert_eq!(buttons.len(), 9 + 9 + 10);
    let caps = ["MainActionBarLeftEndCap", "MainActionBarRightEndCap"].map(|cap| rect(hud, cap));
    assert!(caps[0].x + caps[0].width <= bars[0].x);
    assert!(caps[1].x >= bars[0].x + bars[0].width);
    let pet = rect(hud, "PetActionBar");
    for (index, (name, button)) in buttons.iter().enumerate() {
        for cap in &caps {
            assert!(!intersects(button, cap), "{name} under an end cap");
        }
        assert!(!intersects(button, &pet), "{name} under the pet bar");
        for (other_name, other) in &buttons[index + 1..] {
            assert!(!intersects(button, other), "{name} overlaps {other_name}");
        }
    }
    assert!(pet.y + pet.height <= bars[2].y);
}

/// Micro menu and bags bar are shown inside the 1366×768 canvas, clear of each other and
/// of the meter, the chat panel, the action bars, their end caps and the pet bar.
fn assert_forever_utility_bars(hud: &[RegistryModel]) {
    let others = [
        DAMAGE_METER_ROOT.0,
        CHAT_FRAME.0,
        CHAT_FLARE_SKIN,
        MAIN_ACTION_BAR.0,
        "MultiBarBottomLeft",
        "MultiBarBottomRight",
        "MainActionBarLeftEndCap",
        "MainActionBarRightEndCap",
        "PetActionBar",
    ];
    let utility = [MICRO_MENU, "BagsBar"].map(|name| (name, rect(hud, name)));
    for (name, bar) in &utility {
        let model = hud
            .iter()
            .find(|model| model.registry.get_by_name(name).is_some())
            .unwrap();
        let id = model.registry.get_by_name(name).unwrap();
        assert!(model.registry.get(id).unwrap().visible, "{name} not shown");
        assert!(bar.width > 0.0 && bar.height > 0.0, "{name} is empty");
        assert!(
            bar.x >= 0.0
                && bar.y >= 0.0
                && bar.x + bar.width <= 1366.0
                && bar.y + bar.height <= 768.0,
            "{name} leaves the canvas: {bar:?}"
        );
        for other in others {
            let other_rect = rect(hud, other);
            assert!(
                !intersects(bar, &other_rect),
                "{name} {bar:?} overlaps {other} {other_rect:?}"
            );
        }
    }
    assert!(!intersects(&utility[0].1, &utility[1].1));
}

#[test]
fn forever_preset_moves_the_hud_and_modern_restores_it() {
    let mut hud = hud();
    sync(&mut hud, ActiveSkin::Modern);
    sync(&mut hud, ActiveSkin::Forever);
    // FlareUI UnitFrames.lua:1888-1894: CENTER (∓330, -270), canvas centre (683,384).
    // Forever's player frame has no portrait (user 2026-10-30).
    assert_rect(&hud, "PlayerFrame", (233.0, 624.0, 240.0, 60.0));
    assert!(
        hud.iter()
            .all(|m| m.registry.get_by_name("PlayerPortrait").is_none())
    );
    assert_rect(&hud, "TargetFrame", (893.0, 624.0, 240.0, 60.0));
    assert_eq!(top_left(&hud, "PetFrame"), (313.0, 690.0));
    // The 292×26 cast bar plus flush 26px icon inside its 326×34 holder at BOTTOM (0,268).
    assert_eq!(top_left(&hud, "PlayerCastingBarFrame"), (520.0, 466.0));
    let bar = rect(&hud, "CastingBarBackground");
    assert_eq!(
        (bar.x, bar.y, bar.width, bar.height),
        (550.0, 470.0, 292.0, 26.0)
    );
    assert_forever_action_bars(&hud);
    assert_forever_utility_bars(&hud);
    // Size still matches the chat skin; placement follows the user's top-left choice.
    let meter = rect(&hud, DAMAGE_METER_ROOT.0);
    let minimap = rect(&hud, MINIMAP_CLUSTER);
    assert_eq!(meter.x, 1366.0 - minimap.x - minimap.width);
    assert_eq!(meter.y, minimap.y);
    assert_eq!((meter.width, meter.height), (450.0, 214.0));
    assert_eq!(top_left(&hud, PARTY_FRAME), (22.0, 221.0));
    // User decision 2026-10-06: visible bronze edge corner-flush, input inside it.
    assert_rect(&hud, CHAT_FRAME.0, (-26.0, 563.0, 469.0, 235.0));
    assert_rect(&hud, CHAT_FLARE_SKIN, (-2.0, 556.0, 450.0, 214.0));
    assert_rect(&hud, "ChatFrame1Messages", (8.0, 590.0, 430.0, 138.0));
    assert_rect(&hud, "ChatFrame1EditBox", (1.0, 735.0, 442.0, 32.0));
    assert_rect(
        &hud,
        "ChatFrame1ScrollToBottomButton",
        (410.0, 695.0, 26.0, 28.0),
    );
    assert_modern_edit_mode_systems(&hud);

    sync(&mut hud, ActiveSkin::Modern);
    assert_modern(&hud);
}

#[test]
fn forever_default_party_and_meter_clear_visible_hud_roots_at_scale_limits() {
    let other_roots = [
        "PlayerFrame",
        "TargetFrame",
        "TargetOfTargetFrame",
        "FocusFrame",
        "PetFrame",
        "PlayerCastingBarFrame",
        MAIN_ACTION_BAR.0,
        "MultiBarBottomLeft",
        "MultiBarBottomRight",
        "MultiBarRight",
        "MultiBarLeft",
        "MainActionBarLeftEndCap",
        "MainActionBarRightEndCap",
        "PetActionBar",
        MICRO_MENU,
        "BagsBar",
        BUFF_FRAME.0,
        DEBUFF_FRAME.0,
        MINIMAP_CLUSTER,
        RAID_FRAME,
        TRACKER_FRAME,
        "ExperienceBar",
        CHAT_FRAME.0,
        "PartyFrame",
        DAMAGE_METER_ROOT.0,
    ];

    for viewport in [[1920.0, 1080.0], [1280.0, 720.0]] {
        for user_scale in [MIN_UI_SCALE, DEFAULT_USER_UI_SCALE, MAX_UI_SCALE] {
            let mut hud = hud_with_five_member_party_and_meter();
            let scale = resize_to_inworld_viewport(&mut hud, viewport, user_scale);
            sync(&mut hud, ActiveSkin::Forever);

            let party = visible_rect(&hud, PARTY_FRAME).expect("default compact party is shown");
            let meter = visible_rect(&hud, DAMAGE_METER_ROOT.0).expect("meter is shown");
            assert_eq!(
                (party.x, party.y, party.width, party.height),
                (22.0, 221.0, 98.0, 234.0)
            );
            assert_eq!(
                (meter.x, meter.y, meter.width, meter.height),
                (0.0, 0.0, 450.0, 214.0)
            );
            assert_eq!(party.y - (meter.y + meter.height), 7.0);
            assert!(!intersects(&party, &meter));
            assert!((party.y - meter.y - meter.height) * scale > 0.0);

            for index in 0..5 {
                let member_name = format!("CompactPartyFrameMember{}", index + 1);
                let member = visible_rect(&hud, &member_name)
                    .unwrap_or_else(|| panic!("missing compact party member {index}"));
                assert!(member.x >= party.x && member.y >= party.y);
                assert!(member.x + member.width <= party.x + party.width);
                assert!(member.y + member.height <= party.y + party.height);
                assert!(
                    !intersects(&member, &meter),
                    "party member {index} overlaps meter"
                );
                assert!(visible_rect(&hud, &damage_meter_row_name(index)).is_some());
            }

            for name in other_roots {
                if let Some(other) = visible_rect(&hud, name) {
                    assert!(
                        !intersects(&party, &other),
                        "{viewport:?} uiScale={user_scale}: party {party:?} overlaps {name} {other:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn chatflush_forever_visible_corner_and_input_clear_approved_frames() {
    let mut canvases = default_canvas_hud();
    sync(&mut canvases, ActiveSkin::Forever);
    let panel = rect(&canvases, CHAT_FLARE_SKIN);
    let input = rect(&canvases, "ChatFrame1EditBox");
    println!("CHATFLUSH panel {panel:?}; input {input:?}");
    for name in [
        MAIN_ACTION_BAR.0,
        "MultiBarBottomLeft",
        "MultiBarBottomRight",
        "MainActionBarLeftEndCap",
        "MainActionBarRightEndCap",
        "PetActionBar",
        "PlayerFrame",
        "BagsBar",
        "DamageMeterFlareSkin",
    ] {
        let other = rect(&canvases, name);
        println!("CHATFLUSH {name} {other:?}");
        assert!(
            !intersects(&panel, &other),
            "chat {panel:?} overlaps {name} {other:?}"
        );
        assert!(
            !intersects(&input, &other),
            "input {input:?} overlaps {name} {other:?}"
        );
    }
    // Reference's bronze border reaches x=0 and the last screen row. The authored
    // tooltip-border sheet's line is two units inside its outer rectangle.
    assert!((panel.x + 2.0).abs() < 0.001, "left edge: {panel:?}");
    assert!(
        (panel.y + panel.height - 2.0 - 1080.0).abs() < 0.001,
        "bottom edge: {panel:?}"
    );
    assert!(input.x >= 0.0 && input.y >= 0.0, "input {input:?}");
    assert!(
        input.x + input.width <= 1920.0 && input.y + input.height <= 1080.0,
        "input {input:?}"
    );
    let messages = rect(&canvases, "ChatFrame1Messages");
    assert!(
        messages.y + messages.height <= input.y,
        "messages {messages:?} under input {input:?}"
    );
    for index in 0..3 {
        let tab = rect(&canvases, &format!("ChatFrame1TabsTab{index}"));
        assert!(tab.x >= 0.0 && tab.y >= 0.0, "tab {tab:?}");
    }
}

fn default_canvas_hud() -> Vec<RegistryModel> {
    let mut canvases = hud();
    for canvas in &mut canvases {
        canvas.registry = ui_toolkit::registry::FrameRegistry::new(1920.0, 1080.0);
    }
    canvases
}

#[test]
fn launcher_clears_buff_area_on_default_1920x1080_canvas() {
    let mut canvases = default_canvas_hud();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        sync(&mut canvases, skin);
        let launcher = rect(&canvases, "MinimapLauncherButton");
        assert_eq!((launcher.width, launcher.height), (30.0, 30.0));
        // Every buff row, and the first debuff row: up to eight debuffs (DEBUFFS_PER_ROW).
        let buffs = rect(&canvases, BUFF_FRAME.0);
        let mut first_debuff_row = rect(&canvases, DEBUFF_FRAME.0);
        first_debuff_row.height = 40.0;
        for auras in [buffs, first_debuff_row] {
            assert!(
                !intersects(&launcher, &auras),
                "{skin:?}: {launcher:?} overlaps {auras:?}"
            );
        }
    }
}

#[test]
fn minimapgaps_forever_badge_preserves_approved_corner_placements() {
    let mut canvases = default_canvas_hud();
    sync(&mut canvases, ActiveSkin::Forever);
    assert_rect(&canvases, MINIMAP_CLUSTER, (1660.0, 0.0, 260.0, 280.0));
    assert_rect(
        &canvases,
        "MinimapLauncherButton",
        (1624.0, 230.0, 30.0, 30.0),
    );
    assert_rect(
        &canvases,
        "MinimapDayNightBadge",
        (1662.0, 226.0, 33.0, 32.0),
    );
    let badge = rect(&canvases, "MinimapDayNightBadge");
    let launcher = rect(&canvases, "MinimapLauncherButton");
    assert!(!intersects(&badge, &launcher));
    let minimap = rect(&canvases, MINIMAP_CLUSTER);
    for name in [TRACKER_FRAME, "ObjectiveTrackerFrameHeaderBackground"] {
        let tracker = rect(&canvases, name);
        assert!(!intersects(&tracker, &minimap), "{name}: {tracker:?}");
        assert!(!intersects(&tracker, &badge), "{name}: {tracker:?}");
    }
}

#[test]
fn bosslayout_managed_tracker_clears_bosses_and_returns_for_both_skins() {
    use game_engine_ui_model::objective_tracker_component::BossFrameCount;
    let mut canvases = default_canvas_hud();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        sync(&mut canvases, skin);
        let resting = rect(&canvases, TRACKER_FRAME);
        for count in [0, 1, 3, 0] {
            let mut units = unit_frames();
            units.bosses = (0..count)
                .map(|i| UnitFrameState::named(format!("Boss {i}")))
                .collect();
            for canvas in &mut canvases {
                if canvas.shared.get::<InWorldUnitFramesState>().is_some() {
                    canvas.shared.insert(units.clone());
                }
                if canvas.shared.get::<ObjectiveTrackerState>().is_some() {
                    canvas.shared.insert(BossFrameCount(count));
                }
            }
            sync(&mut canvases, skin);
            let tracker = rect(&canvases, TRACKER_FRAME);
            // Forever's frame ends 14 tracker units short so its header line meets the
            // minimap's right edge; that canvas snaps to whole pixels.
            let right = match skin {
                ActiveSkin::Modern => 1920.0,
                ActiveSkin::Forever => (1920.0f32 - 14.0 * 260.0 / 288.0).round(),
            };
            assert!((tracker.x + tracker.width - right).abs() < 0.001);
            if count == 0 {
                assert_eq!(tracker, resting, "{skin:?}: hidden bosses restore tracker");
            }
            let minimap = rect(&canvases, MINIMAP_CLUSTER);
            assert!(!intersects(&tracker, &minimap));
            let mut previous = None;
            for i in 0..count {
                let boss = rect(&canvases, &format!("Boss{}TargetFrame", i + 1));
                assert_eq!((boss.width, boss.height), (133.0, 51.0));
                assert!(!intersects(&boss, &minimap));
                assert!(
                    !intersects(&boss, &tracker),
                    "{skin:?}: {boss:?} overlaps {tracker:?}"
                );
                assert!(tracker.y > boss.y + boss.height);
                if let Some(last) = &previous {
                    assert!(!intersects(last, &boss));
                }
                previous = Some(boss);
            }
        }
    }
}

#[test]
fn tracker_clears_minimap_on_default_1920x1080_canvas() {
    let mut canvases = default_canvas_hud();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        sync(&mut canvases, skin);
        let minimap = rect(&canvases, MINIMAP_CLUSTER);
        let launcher = rect(&canvases, "MinimapLauncherButton");
        for name in [TRACKER_FRAME, "ObjectiveTrackerFrameHeaderBackground"] {
            let tracker = rect(&canvases, name);
            assert!(
                !intersects(&tracker, &minimap),
                "{skin:?}: {name} {tracker:?} overlaps {minimap:?}"
            );
            assert!(
                !intersects(&tracker, &launcher),
                "{skin:?}: {name} {tracker:?} overlaps {launcher:?}"
            );
        }
    }
}

#[test]
fn forever_tracker_matches_minimap_width_and_modern_restores_geometry() {
    let mut hud = hud();
    sync(&mut hud, ActiveSkin::Modern);
    assert_rect(&hud, TRACKER_FRAME, (1106.0, 275.0, 260.0, 32.0));
    let modern_header = rect(&hud, "ObjectiveTrackerFrameHeaderBackground");
    println!("MODERN_TRACKER_EMPTY_HASH {}", tracker_canvas_hash(&hud));
    sync(&mut hud, ActiveSkin::Forever);
    let map = rect(&hud, MINIMAP_CLUSTER);
    let tracker = rect(&hud, TRACKER_FRAME);
    let header = rect(&hud, "ObjectiveTrackerFrameHeaderBackground");
    // FlareUI Modules/Minimap.lua:371-379,401-406: SetScale(frame outer width / 288), the
    // 288 visible pixels of the 300-pixel header line; here 260 / 288. SetScale also scales
    // the TOPRIGHT offsets, so the header line's right end meets the minimap's: frame right
    // edge 1366 - 14 * 260/288, top 282 + 4 * 260/288.
    let actual = [
        tracker.x,
        tracker.y,
        tracker.width,
        tracker.height,
        header.width,
    ];
    let expected = [1118.6389, 285.61111, 234.72223, 28.88889, 270.83334];
    for (actual, expected) in actual.into_iter().zip(expected) {
        assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
    }
    assert!((header.width * 288.0 / 300.0 - map.width).abs() < 0.001);
    sync(&mut hud, ActiveSkin::Modern);
    assert_rect(&hud, TRACKER_FRAME, (1106.0, 275.0, 260.0, 32.0));
    assert_eq!(
        rect(&hud, "ObjectiveTrackerFrameHeaderBackground"),
        modern_header
    );
}

#[test]
fn forevertracker_header_line_sits_under_minimap_at_both_resolutions() {
    // 260/288 (FlareUI Modules/Minimap.lua:366-406): the header art is 300 wide, its line
    // fades over 6 units at each end, so 288 * scale = 260 shows, the minimap's width.
    let scale = 260.0 / 288.0;
    // The 1920 canvas has ui_scale 1, so layout snaps every edge to a whole pixel.
    for (mut canvases, width, tolerance) in
        [(default_canvas_hud(), 1920.0, 0.5), (hud(), 1366.0, 0.001)]
    {
        sync(&mut canvases, ActiveSkin::Modern);
        assert_rect(
            &canvases,
            TRACKER_FRAME,
            (width - 260.0, 275.0, 260.0, 32.0),
        );
        let modern_header = rect(&canvases, "ObjectiveTrackerFrameHeaderBackground");

        sync(&mut canvases, ActiveSkin::Forever);
        let minimap = rect(&canvases, MINIMAP_DISPLAY);
        let info_bar = rect(&canvases, MINIMAP_INFO_BAR);
        let tracker_header = rect(&canvases, "ObjectiveTrackerFrameHeaderBackground");
        let tracker = rect(&canvases, TRACKER_FRAME);
        assert!(
            !rects_overlap(&minimap, &info_bar),
            "Forever footer overlaps minimap: {minimap:?} {info_bar:?}"
        );
        assert!(
            info_bar.y >= minimap.y + minimap.height,
            "Forever footer is not beneath minimap: {minimap:?} {info_bar:?}"
        );
        assert!(
            !rects_overlap(&info_bar, &tracker_header),
            "Forever footer overlaps tracker header: {info_bar:?} {tracker_header:?}"
        );
        assert!(
            !rects_overlap(&info_bar, &tracker),
            "Forever footer overlaps tracker: {info_bar:?} {tracker:?}"
        );
        assert_rect(
            &canvases,
            MINIMAP_CLUSTER,
            (width - 260.0, 0.0, 260.0, 280.0),
        );
        // The tracker header starts two units below the info-bar footer and spans the
        // minimap's 260 columns; the frame starts 4 tracker units below the art.
        let footer_bottom = FOREVER_CLUSTER_SIZE + MINIMAP_INFO_BAR_GAP + MINIMAP_INFO_BAR_HEIGHT;
        let tracker_header_top = footer_bottom + MINIMAP_INFO_BAR_GAP;
        assert_edges(
            &canvases,
            "ObjectiveTrackerFrameHeaderBackground",
            (
                width - 260.0 - 6.0 * scale,
                tracker_header_top,
                300.0 * scale,
                40.0 * scale,
            ),
            tolerance,
        );
        assert_edges(
            &canvases,
            TRACKER_FRAME,
            (
                width - 14.0 * scale - 260.0 * scale,
                tracker_header_top + 4.0 * scale,
                260.0 * scale,
                32.0 * scale,
            ),
            tolerance,
        );
        let art = rect(&canvases, "ObjectiveTrackerFrameHeaderBackground");
        let map = rect(&canvases, MINIMAP_CLUSTER);
        let line_right = art.x + art.width - 6.0 * scale;
        assert!(
            (line_right - (map.x + map.width)).abs() <= tolerance,
            "{line_right}"
        );
        assert!((art.y - tracker_header_top).abs() <= tolerance, "{}", art.y);

        sync(&mut canvases, ActiveSkin::Modern);
        assert_rect(
            &canvases,
            TRACKER_FRAME,
            (width - 260.0, 275.0, 260.0, 32.0),
        );
        assert_eq!(
            rect(&canvases, "ObjectiveTrackerFrameHeaderBackground"),
            modern_header
        );
    }
}

/// `name`'s left, top, right and bottom edges each within `tolerance` of `expected`'s.
fn assert_edges(
    hud: &[RegistryModel],
    name: &str,
    (x, y, width, height): (f32, f32, f32, f32),
    tolerance: f32,
) {
    let r = rect(hud, name);
    let actual = [r.x, r.y, r.x + r.width, r.y + r.height];
    let expected = [x, y, x + width, y + height];
    for (a, b) in actual.into_iter().zip(expected) {
        assert!(
            (a - b).abs() <= tolerance,
            "{name}: {actual:?} != {expected:?}"
        );
    }
}

/// Snapshot the external frame data and computed bounds, not the RSX construction.
fn tracker_canvas_hash(hud: &[RegistryModel]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let registry = &hud.last().unwrap().registry;
    let rects = compute_layout_with_intrinsics(registry, &HashMap::new()).unwrap();
    let mut frames: Vec<_> = registry.frames_iter().collect();
    frames.sort_by_key(|frame| frame.id);
    let mut hash = DefaultHasher::new();
    for frame in frames {
        format!(
            "{:?} {:?} {:?} {} {} {:?} {:?} {:?} {:?}",
            frame.name,
            frame.parent_id,
            rects[&frame.id],
            frame.visible,
            frame.alpha,
            frame.background_color,
            frame.widget_data,
            frame.strata,
            frame.onclick,
        )
        .hash(&mut hash);
    }
    hash.finish()
}

#[test]
fn forever_tracker_scales_quest_text_art_and_hit_rects_without_changing_modern() {
    set_data_root();
    let state = ObjectiveTrackerState {
        quests: vec![TrackedQuest {
            quest_id: 783,
            title: "A Threat Within".into(),
            complete: false,
            lines: vec![
                ObjectiveLine {
                    text: "2/8 Defias slain".into(),
                    style: ObjectiveLineStyle::InProgress,
                },
                ObjectiveLine {
                    text: "Marshal McBride found".into(),
                    style: ObjectiveLineStyle::Completed,
                },
            ],
        }],
        ..Default::default()
    };
    let mut hud = [model(state, objective_tracker_screen)];
    sync(&mut hud, ActiveSkin::Modern);
    let modern = tracker_canvas_hash(&hud);
    println!("MODERN_TRACKER_POPULATED_HASH {modern}");
    sync(&mut hud, ActiveSkin::Forever);
    let registry = &hud[0].registry;
    for (name, expected) in [
        ("ObjectiveTrackerFrameHeaderText", 12.638889),
        ("QuestBlock783HeaderText", 10.833333),
        ("QuestBlock783Line0Text", 10.833333),
    ] {
        let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
        let Some(ui_toolkit::frame::WidgetData::FontString(font)) = &frame.widget_data else {
            panic!("{name} is not text");
        };
        assert!((font.font_size - expected).abs() < 0.001, "{name}");
    }
    let hit = rect(&hud, "QuestBlock783POIButton");
    assert!((hit.width - 18.055555).abs() < 0.001);
    assert!((hit.height - 18.055555).abs() < 0.001);
    let check = rect(&hud, "QuestBlock783Line1Check");
    assert!((check.width - 14.444445).abs() < 0.001);
    sync(&mut hud, ActiveSkin::Modern);
    assert_eq!(tracker_canvas_hash(&hud), modern);
}

/// Retail Arcane Charges: `PlayerFrameBottomManagedFramesContainer` top 4 px below the
/// 124-wide mana bar (PlayerFrame.lua:716-718,758) plus the bar's `topPadding` 7
/// (MageArcaneChargesBar.xml:134), centred 1 px left of the mana bar; four 21 px charges
/// 10 px apart (MageArcaneChargesBar.xml:6,125).
#[test]
fn arcane_charges_hang_below_the_mana_bar_clear_of_its_text() {
    set_data_root();
    let arcane = ClassBarResource {
        bar: ClassBar::ArcaneCharges,
        current: 0,
        max: 4,
        tenths: 0,
        dynamics: Default::default(),
        spec: None,
        in_combat: false,
    };
    let mut frames = unit_frames();
    frames.player.power = Some(PowerBarState {
        power: PowerType::Mana,
        current: 1000,
        max: 1000,
    });
    frames.player.class_bar = settled_view(&arcane);
    let mut hud = [model(frames, inworld_unit_frames_screen)];
    sync(&mut hud, ActiveSkin::Modern);
    let mana = rect(&hud, "PlayerManaBar");
    let row = rect(&hud, "PlayerSecondaryResourceRow");
    assert_eq!(row.y, mana.y + mana.height + 11.0);
    assert_eq!(row.x + row.width / 2.0, mana.x + mana.width / 2.0 - 1.0);
    assert_eq!((row.width, row.height), (4.0 * 21.0 + 3.0 * 10.0, 21.0));
}

#[test]
fn target_cast_follows_target_rect_and_switches_preset_without_moving_player_cast() {
    set_data_root();
    let mut state = unit_frames();
    state.target_of_target = None;
    state.focus = None;
    state.target_cast = Some(CastingBarState {
        visible: true,
        spell_name: "Frostbolt".into(),
        icon_fdid: Some(135846),
        timer_text: "1.5".into(),
        progress: 0.25,
        ..Default::default()
    });
    let mut hud = vec![model(state, inworld_unit_frames_screen)];
    sync(&mut hud, ActiveSkin::Modern);
    assert_rect(&hud, "TargetFrameSpellBar", (1026.0, 513.0, 150.0, 10.0));
    assert_rect(&hud, "TargetCastingBarIcon", (1004.0, 513.0, 20.0, 20.0));
    sync(&mut hud, ActiveSkin::Forever);
    assert_rect(&hud, "TargetFrameSpellBar", (893.0, 684.0, 240.0, 24.0));
    assert_rect(
        &hud,
        "TargetCastingBarBackground",
        (913.0, 688.0, 216.0, 16.0),
    );
    sync(&mut hud, ActiveSkin::Modern);
    assert_rect(&hud, "TargetFrameSpellBar", (1026.0, 513.0, 150.0, 10.0));
}

/// FlareUI's focus frame sits right of the target, top-aligned 10 units apart, and its
/// target of target left-aligned under the target's cast bar (the relations its edge-pinned
/// defaults, UnitFrames.lua:1890-1892, give on its own canvas), so on the 1080p canvas and
/// on the 1366x768 UIParent none of the four frames covers another.
#[test]
fn forever_focus_right_of_target_and_tot_under_its_cast_bar_overlap_nothing() {
    set_data_root();
    let mut state = unit_frames();
    state.target_cast = Some(CastingBarState {
        visible: true,
        spell_name: "Frostbolt".into(),
        icon_fdid: Some(135846),
        timer_text: "1.5".into(),
        progress: 0.25,
        ..Default::default()
    });
    for (width, height) in [(1920.0, 1080.0), (1366.0, 768.0)] {
        let mut hud = vec![model(state.clone(), inworld_unit_frames_screen)];
        hud[0].registry = ui_toolkit::registry::FrameRegistry::new(width, height);
        sync(&mut hud, ActiveSkin::Forever);
        let names = [
            "TargetFrame",
            "FocusFrame",
            "TargetOfTargetFrame",
            "TargetFrameSpellBar",
        ];
        let [target, focus, tot, cast] = names.map(|name| rect(&hud, name));
        assert_eq!(
            focus.y, target.y,
            "{width}: focus top-aligned with the target"
        );
        assert_eq!(
            focus.x - (target.x + target.width),
            10.0,
            "{width}: focus 10 right of the target"
        );
        assert_eq!(tot.x, target.x, "{width}: ToT left-aligned with the target");
        assert!(
            tot.y >= cast.y + cast.height,
            "{width}: ToT at {} above the cast bar's bottom {}",
            tot.y,
            cast.y + cast.height
        );
        let rects = [&target, &focus, &tot, &cast];
        for (i, a) in rects.iter().enumerate() {
            for (j, b) in rects.iter().enumerate().skip(i + 1) {
                assert!(
                    !intersects(a, b),
                    "{width}: {} {a:?} intersects {} {b:?}",
                    names[i],
                    names[j]
                );
            }
        }
    }
}

/// Party and raid members keep the same non-overlapping placement inside their group frame
/// under both skins; the shared title occupies its existing 14-unit header without moving
/// members. Only the party frame itself moves: Forever's preset puts it below the larger
/// damage meter (hud-edit-mode.md, `FOREVER_PARTY`), the raid keeps Modern's anchor.
#[test]
fn group_members_do_not_overlap_and_keep_their_place_under_both_skins() {
    use game_engine_ui_model::hud_layout::{FOREVER, MODERN};
    set_data_root();
    let five = || {
        (1..=5)
            .map(|n| member(&format!("Fbhud{n}")))
            .collect::<Vec<_>>()
    };
    let groups = GroupFramesState {
        party: five(),
        raid: vec![five(), five()],
        ..Default::default()
    };
    let mut hud = [model(groups, group_frames_screen)];
    let members: Vec<String> = (1..=5)
        .flat_map(|n| {
            [
                format!("CompactPartyFrameMember{n}"),
                format!("CompactRaidGroup1Member{n}"),
                format!("CompactRaidGroup2Member{n}"),
            ]
        })
        .collect();
    let mut rects = Vec::new();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        sync(&mut hud, skin);
        let placed: Vec<_> = members.iter().map(|name| rect(&hud, name)).collect();
        for (at, a) in placed.iter().enumerate() {
            for (other, b) in placed.iter().enumerate().skip(at + 1) {
                // The party and the raid are separate frames, never shown together.
                if members[at].contains("Party") != members[other].contains("Party") {
                    continue;
                }
                let apart = a.x + a.width <= b.x
                    || b.x + b.width <= a.x
                    || a.y + a.height <= b.y
                    || b.y + b.height <= a.y;
                assert!(
                    apart,
                    "{} overlaps {} under {skin:?}",
                    members[at], members[other]
                );
            }
        }
        let party = rect(&hud, PARTY_FRAME);
        let raid = rect(&hud, RAID_FRAME);
        let last = rect(&hud, "CompactPartyFrameMember5");
        assert_eq!(last.y + last.height, party.y + party.height, "{skin:?}");
        let layout = match skin {
            ActiveSkin::Modern => MODERN,
            ActiveSkin::Forever => FOREVER,
        };
        // TOPLEFT on UIParent's TOPLEFT: WoW's y offset grows upward.
        assert_eq!(
            (party.x, party.y),
            (layout.party.x, -layout.party.y),
            "{skin:?}"
        );
        assert_eq!(
            (raid.x, raid.y),
            (layout.raid.x, -layout.raid.y),
            "{skin:?}"
        );
        rects.push(
            members
                .iter()
                .zip(&placed)
                .map(|(name, r)| {
                    let group = if name.contains("Party") {
                        &party
                    } else {
                        &raid
                    };
                    (r.x - group.x, r.y - group.y, r.width, r.height)
                })
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!(rects[0], rects[1]);
}

/// The old launcher covered half of Forever's player name ("Launchpo...").
#[test]
fn launcher_panel_clears_player_name_on_default_1080p_layout() {
    use game_engine_ui_model::launcher::{LauncherView, launcher_screen};

    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_data_root();
        let mut units = unit_frames();
        units.player.name = "Launchpolish".into();
        let mut canvases = [
            model(units, inworld_unit_frames_screen),
            model(
                LauncherView {
                    open: true,
                    ..Default::default()
                },
                launcher_screen,
            ),
        ];
        for canvas in &mut canvases {
            canvas.registry = ui_toolkit::registry::FrameRegistry::new(1920.0, 1080.0);
        }
        sync(&mut canvases, skin);
        let panel = rect(&canvases, "LauncherPanel");
        let player = rect(&canvases, "PlayerFrame");
        assert!(
            !intersects(&panel, &player),
            "{skin:?}: launcher {panel:?} clips player {player:?}"
        );
    }
}

/// Launcher chrome must contain its controls, not just the title's baseline.
#[test]
fn launcher_header_contains_close_and_centres_title_in_both_skins() {
    use game_engine_ui_model::launcher::{LauncherView, launcher_screen};
    use ui_toolkit::frame::WidgetData;

    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_data_root();
        let mut canvases = [model(
            LauncherView {
                open: true,
                ..Default::default()
            },
            launcher_screen,
        )];
        sync(&mut canvases, skin);
        let header = rect(&canvases, "LauncherHeaderBar");
        let close = rect(&canvases, "LauncherCloseButton");
        let title = rect(&canvases, "LauncherTitleText");
        assert!(
            close.x >= header.x && close.x + close.width <= header.x + header.width,
            "{skin:?}: close {close:?} outside header {header:?}"
        );
        assert!(
            close.y >= header.y && close.y + close.height <= header.y + header.height,
            "{skin:?}: close {close:?} outside header {header:?}"
        );
        let header_centre = header.y + header.height / 2.0;
        assert!((close.y + close.height / 2.0 - header_centre).abs() <= 1.0);
        assert!((title.y + title.height / 2.0 - header_centre).abs() <= 1.0);
        let registry = &canvases[0].registry;
        let frame = registry
            .get(registry.get_by_name("LauncherTitleText").unwrap())
            .unwrap();
        let Some(WidgetData::FontString(text)) = &frame.widget_data else {
            panic!("Launcher title must be text");
        };
        assert!(text.font_size >= 18.0, "{skin:?}: title still too small");
        assert_eq!(
            text.justify_v,
            ui_toolkit::widgets::font_string::JustifyV::Middle
        );
    }
}

/// Preset defaults mirror the minimap's corner margins without covering other HUD frames.
#[test]
fn preset_meter_mirrors_minimap_and_clears_hud_at_both_resolutions() {
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        for (width, height) in [(1920.0, 1080.0), (1366.0, 768.0)] {
            let mut canvases = hud();
            let mut units = unit_frames();
            units.target_cast = Some(CastingBarState {
                visible: true,
                spell_name: "Frostbolt".into(),
                progress: 0.25,
                ..Default::default()
            });
            canvases[0].shared.insert(units);
            for canvas in &mut canvases {
                canvas.registry = ui_toolkit::registry::FrameRegistry::new(width, height);
            }
            sync(&mut canvases, skin);
            let meter = rect(&canvases, DAMAGE_METER_ROOT.0);
            let minimap = rect(&canvases, MINIMAP_CLUSTER);
            println!("HUD_RECT {skin:?} {width} {height} DamageMeter {meter:?}");
            let map_right_margin = width - minimap.x - minimap.width;
            assert_eq!(
                meter.x, map_right_margin,
                "{skin:?} {width}: mirrored margin"
            );
            assert_eq!(meter.y, minimap.y, "{skin:?} {width}: top margin");
            for name in [
                MINIMAP_CLUSTER,
                TRACKER_FRAME,
                BUFF_FRAME.0,
                DEBUFF_FRAME.0,
                CHAT_FRAME.0,
                "PlayerFrame",
                "TargetFrame",
                "FocusFrame",
                "TargetOfTargetFrame",
                "TargetFrameSpellBar",
                MICRO_MENU,
                "BagsBar",
                "MinimapLauncherButton",
            ] {
                let other = rect(&canvases, name);
                println!("HUD_RECT {skin:?} {width} {height} {name} {other:?}");
                assert!(
                    !intersects(&meter, &other),
                    "{skin:?} {width}x{height}: meter {meter:?} overlaps {name} {other:?}"
                );
            }
        }
    }
}

#[test]
fn preset_meter_menus_open_below_header_and_stay_on_screen() {
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        for (width, height) in [(1920.0, 1080.0), (1366.0, 768.0)] {
            let view = DamageMeterView {
                menu_open: true,
                type_menu_open: true,
                ..Default::default()
            };
            let mut canvases = [model(view, damage_meter_screen)];
            canvases[0].registry = ui_toolkit::registry::FrameRegistry::new(width, height);
            sync(&mut canvases, skin);
            let meter = rect(&canvases, DAMAGE_METER_ROOT.0);
            for name in ["DamageMeterTypeMenu", "DamageMeterSessionMenu"] {
                let menu = rect(&canvases, name);
                assert!(menu.x >= 0.0, "{skin:?} {width}: {name} left");
                assert!(menu.y > meter.y, "{skin:?} {width}: {name} opens down");
                assert!(
                    menu.x + menu.width <= width,
                    "{skin:?} {width}: {name} right"
                );
                assert!(
                    menu.y + menu.height <= height,
                    "{skin:?} {width}: {name} bottom"
                );
            }
        }
    }
}

/// A survivor's needs HUD as a survival world shows it.
fn survival_needs() -> RegistryModel {
    use game_engine_ui_model::survival_needs_hud::SurvivalNeedsHud;
    use game_engine_ui_survival::needs_hud_component::survival_needs_hud_screen;
    let status = shared::protocol::SurvivalStatus {
        hunger: 32.0,
        thirst: 68.0,
        body_temperature_c: 36.6,
        heart_rate_bpm: 92.0,
        ..Default::default()
    };
    model(
        SurvivalNeedsHud {
            status: Some(status),
            comforts: Vec::new(),
        },
        survival_needs_hud_screen,
    )
}

/// Lead decision 2026-11-15 (Gnomnom reference): the needs HUD sits bottom-centred just
/// above the action bars in both presets, its rings clear of the bars and the cast bar
/// and below the screen centre.
#[test]
fn survival_needs_hud_sits_bottom_centre_above_the_action_bars() {
    use game_engine_ui_model::survival_needs_hud::NeedRing;
    use game_engine_ui_survival::needs_hud_component::{SURVIVAL_NEEDS_FRAME, ring_frame};
    let mut hud = hud();
    hud.push(survival_needs());
    for (skin, top_bar, needs_y) in [
        // 4 above action bar 3's top, 138.846 above the bottom (Forever's 1.06-scaled
        // 9/9/10 stack).
        (ActiveSkin::Forever, "MultiBarBottomRight", 475.154),
        // 4 above the third bottom row (45 + 3 × 47 − 2), above the cast bar at 152.
        (ActiveSkin::Modern, MAIN_ACTION_BAR.0, 430.0),
    ] {
        sync(&mut hud, skin);
        let needs = rect(&hud, SURVIVAL_NEEDS_FRAME);
        assert!(
            (needs.x + needs.width / 2.0 - 683.0).abs() < 0.001,
            "{skin:?}: {needs:?} not centred"
        );
        assert!((needs.y - needs_y).abs() < 0.001, "{skin:?}: {needs:?}");
        let bar = rect(&hud, top_bar);
        assert!(needs.y + needs.height <= bar.y - 4.0 + 0.001, "{skin:?}");
        let cast = rect(&hud, "PlayerCastingBarFrame");
        for ring in NeedRing::ALL {
            let ring = rect(&hud, &ring_frame(ring));
            assert!(ring.y > 384.0, "{skin:?}: {ring:?} over the screen centre");
            assert!(
                !intersects(&ring, &cast),
                "{skin:?}: {ring:?} under {cast:?}"
            );
            for name in [
                MAIN_ACTION_BAR.0,
                "MultiBarBottomLeft",
                "MultiBarBottomRight",
            ] {
                if let Some(bar) = visible_rect(&hud, name) {
                    assert!(!intersects(&ring, &bar), "{skin:?}: {ring:?} over {name}");
                }
            }
        }
    }
}

/// The real needs HUD gets a "Survival Needs" mover over its frame, and a saved placement
/// moves the frame and its rings together, as every HUD Edit Mode root does.
#[test]
fn survival_needs_hud_moves_in_hud_edit_mode() {
    use game_engine_ui_model::hud_edit::{Placements, save_top_left};
    use game_engine_ui_model::hud_edit_elements::element_by_key;
    use game_engine_ui_survival::needs_hud_component::SURVIVAL_NEEDS_FRAME;
    let mut canvas = [survival_needs()];
    sync(&mut canvas, ActiveSkin::Forever);
    let registry = &mut canvas[0].registry;
    let authored = compute_layout_with_intrinsics(registry, &HashMap::new()).unwrap();
    for (id, rect) in &authored {
        registry.get_mut(*id).unwrap().layout_rect = Some(rect.clone());
    }
    let frame = registry.get_by_name(SURVIVAL_NEEDS_FRAME).unwrap();
    let ring = registry.get_by_name("SurvivalNeedsThirst").unwrap();
    let at = &authored[&frame];
    let boxes = super::hud_edit_layout::collect_selection_boxes(registry, None);
    let mover = boxes
        .iter()
        .find(|entry| entry.key == "survival_needs")
        .expect("a Survival Needs mover");
    assert_eq!(mover.label, "Survival Needs");
    assert_eq!(mover.rect, [at.x, at.y, at.width, at.height]);

    let element = element_by_key("survival_needs").unwrap();
    let mut placements = Placements::new();
    placements.insert(
        element.key.into(),
        save_top_left(
            element.default_anchor,
            [40.0, 300.0],
            [at.width, at.height],
            [1366.0, 768.0],
        ),
    );
    let mut moved = authored.clone();
    super::hud_edit_layout::apply_placements(registry, &mut moved, &placements);
    assert_eq!([moved[&frame].x, moved[&frame].y], [40.0, 300.0]);
    let (dx, dy) = (40.0 - at.x, 300.0 - at.y);
    assert_eq!(
        [moved[&ring].x, moved[&ring].y],
        [authored[&ring].x + dx, authored[&ring].y + dy]
    );
}

#[path = "hud_layout_settings_tests.rs"]
mod settings;
