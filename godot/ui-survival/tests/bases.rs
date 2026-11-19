//! Build mode and the base panel (spec 12, 17, 19): Retail housing controls, the chest
//! drawer's tiles, Basic Decor mode instructions and a ButtonFrameTemplate base panel
//! with its storage, in both skins.

use game_engine_ui_model::survival_bases::{
    BuildTile, StorageView, StoredSlot, SurvivalBuildView, SurvivalPanelView,
};
use game_engine_ui_model::ui_errors_data::UiErrorsData;
use game_engine_ui_model::ui_errors_frame_component::ui_errors_frame_screen;
use game_engine_ui_survival::bases_component::{
    BUILD_PICK_PREFIX, BUILD_TOGGLE_ACTION, GRANT_NAME_BOX, PANEL_BARRICADE_ACTION,
    PANEL_BRACE_ACTION, PANEL_LOCK_ACTION, PANEL_REPAIR_ACTION, STORAGE_TAKE_PREFIX,
    SURVIVAL_BASE_PANEL, SURVIVAL_BUILD_FRAME, apply_build_keycaps, survival_base_panel_screen,
    survival_build_screen,
};
use shared::protocol::{SurvivalFieldError, SurvivalStructureKind};
use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
use ui_toolkit::frame::WidgetData;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::strata::FrameStrata;

fn data_root() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
}

fn tile(kind: SurvivalStructureKind, learned: bool, placing: bool) -> BuildTile {
    BuildTile {
        kind,
        name: kind.name().into(),
        icon_fdid: 132_362,
        learned,
        affordable: learned,
        placing,
    }
}

fn build_view(open: bool, placing: bool) -> SurvivalBuildView {
    SurvivalBuildView {
        viewport: [1366.0, 768.0],
        open,
        placing,
        tiles: vec![
            tile(SurvivalStructureKind::ClaimStake, true, placing),
            tile(SurvivalStructureKind::Barricade, true, false),
            tile(SurvivalStructureKind::MetalWall, false, false),
        ],
        status: "No base: place a Claim Stake to claim one.".into(),
        rotate_left: "Mouse Wheel Up".into(),
        rotate_right: "Mouse Wheel Down".into(),
        toggle_key: None,
        invalid: placing.then_some("Too close to another base."),
    }
}

fn sync<T: 'static>(
    state: T,
    build: fn(&SharedContext) -> ui_toolkit::widget_def::Element,
) -> FrameRegistry {
    let mut shared = SharedContext::new();
    shared.insert(state);
    let mut registry = FrameRegistry::new(1366.0, 768.0);
    let mut screen = Screen::new(build);
    screen.sync(&shared, &mut registry);
    registry
}

fn has(registry: &FrameRegistry, name: &str) -> bool {
    registry.get_by_name(name).is_some()
}

fn onclick(registry: &FrameRegistry, name: &str) -> Option<String> {
    let id = registry
        .get_by_name(name)
        .unwrap_or_else(|| panic!("{name} missing"));
    registry.get(id).and_then(|frame| frame.onclick.clone())
}

fn text(registry: &FrameRegistry, name: &str) -> String {
    let id = registry
        .get_by_name(name)
        .unwrap_or_else(|| panic!("{name} missing"));
    match registry
        .get(id)
        .and_then(|frame| frame.widget_data.as_ref())
    {
        Some(WidgetData::FontString(text)) => text.text.clone(),
        Some(WidgetData::Button(button)) => button.text.clone(),
        other => panic!("{name} has no text: {other:?}"),
    }
}

#[test]
fn ui_errors_keep_the_retail_anchor_and_clear_build_controls() {
    data_root();
    set_thread_skin(ActiveSkin::Modern);

    let mut shared = SharedContext::new();
    let mut build = build_view(false, false);
    build.viewport = [1920.0, 1080.0];
    shared.insert(build);
    let mut errors = UiErrorsData::default();
    let refusal = SurvivalFieldError::Winter
        .message()
        .expect("approved refusal text");
    errors.add(refusal);
    shared.insert(errors);

    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(survival_build_screen).sync(&shared, &mut registry);
    Screen::new(ui_errors_frame_screen).sync(&shared, &mut registry);

    let frame = |name: &str| {
        let id = registry
            .get_by_name(name)
            .unwrap_or_else(|| panic!("{name} missing"));
        registry.get(id).unwrap_or_else(|| panic!("{name} missing"))
    };
    let ui_errors = frame("UIErrorsFrame");
    let error_line = frame("UIErrorsFrameLine1");
    let build_controls = frame("SurvivalBuildControls");
    let build_button = frame("SurvivalBuildButton");
    let build_icon = frame("SurvivalBuildButtonIcon");

    assert_eq!(
        ui_errors.position.top,
        ui_toolkit::layout_values::Val::Px(122.0)
    );
    assert_eq!(ui_errors.strata, FrameStrata::Dialog);
    assert_eq!(ui_errors.frame_level, 1);
    assert_eq!(error_line.strata, FrameStrata::Dialog);
    assert_eq!(text(&registry, "UIErrorsFrameLine1"), refusal);
    let pixel = |value: &ui_toolkit::layout_values::Val| match value {
        ui_toolkit::layout_values::Val::Px(value) => *value,
        other => panic!("expected pixel position, got {other:?}"),
    };
    let error_top = pixel(&ui_errors.position.top) + pixel(&error_line.position.top);
    let icon_top = pixel(&build_controls.position.top)
        + pixel(&build_button.position.top)
        + pixel(&build_icon.position.top);
    assert!(
        error_top >= icon_top + build_icon.height.value(),
        "UIErrorsFrame text and build HUD icon must not overlap"
    );
}

#[test]
fn build_controls_open_the_drawer_and_the_instructions_follow_placing() {
    data_root();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let closed = sync(build_view(false, false), survival_build_screen);
        assert!(has(&closed, SURVIVAL_BUILD_FRAME));
        assert_eq!(
            onclick(&closed, "SurvivalBuildButton").as_deref(),
            Some(BUILD_TOGGLE_ACTION)
        );
        assert!(!has(&closed, "SurvivalBuildDrawer"), "{skin:?}: closed");
        assert!(!has(&closed, "SurvivalBuildInstructions"));

        let open = sync(build_view(true, false), survival_build_screen);
        assert_eq!(text(&open, "SurvivalBuildDrawerTitle"), "Build");
        assert_eq!(
            text(&open, "SurvivalBuildDrawerStatus"),
            "No base: place a Claim Stake to claim one."
        );
        assert_eq!(
            onclick(&open, "SurvivalBuildTileBarricade").as_deref(),
            Some(format!("{BUILD_PICK_PREFIX}Barricade").as_str())
        );
        assert_eq!(text(&open, "SurvivalBuildTileMetalWallName"), "Metal Wall");
        let metal = open.get_by_name("SurvivalBuildTileMetalWall").unwrap();
        let (_, tooltip) = ui_toolkit::tooltip::tooltip_owner(&open, metal)
            .expect("unlearned structures still show their requirements");
        assert_eq!(tooltip.provider.as_deref(), Some("survival_build_tile"));
        assert!(
            matches!(open.get(metal).and_then(|f| f.widget_data.as_ref()), Some(WidgetData::Button(button)) if button.state == ui_toolkit::widgets::button::ButtonState::Disabled),
            "{skin:?}: an unlearned structure is disabled"
        );
        assert!(has(&open, "SurvivalBuildSelectInstruction"));
        assert!(!has(&open, "SurvivalBuildPlaceInstruction"));

        let placing = sync(build_view(true, true), survival_build_screen);
        for row in ["Place", "RotateLeft", "RotateRight", "Cancel"] {
            assert!(
                has(&placing, &format!("SurvivalBuild{row}Instruction")),
                "{row}"
            );
        }
        assert_eq!(
            text(&placing, "SurvivalBuildRotateLeftInstructionControlText"),
            "Mouse Wheel Up"
        );
        assert_eq!(
            text(&placing, "SurvivalBuildCancelInstructionControlText"),
            "Escape"
        );
        assert_eq!(
            text(&placing, "SurvivalBuildInvalid"),
            "Too close to another base."
        );
    }
}

#[test]
fn forever_build_keycaps_fit_complete_wheel_text_and_align_right() {
    use ui_toolkit::layout_values::Val;
    use ui_toolkit::text_measure::measure_text;
    let mut registry = {
        data_root();
        set_thread_skin(ActiveSkin::Forever);
        sync(build_view(true, true), survival_build_screen)
    };
    apply_build_keycaps(&mut registry);
    let get = |name| registry.get(registry.get_by_name(name).unwrap()).unwrap();
    let instructions = get("SurvivalBuildInstructions");
    let width = instructions.width.value();
    assert_eq!(instructions.position.left, Val::Px(1366.0 - 30.0 - width));
    for (row, key) in [
        ("RotateLeft", "Mouse Wheel Up"),
        ("RotateRight", "Mouse Wheel Down"),
        ("Cancel", "Escape"),
    ] {
        let prefix = format!("SurvivalBuild{row}InstructionControl");
        let control = get(&prefix);
        assert_eq!(
            control.position.left,
            Val::Px(width - control.width.value())
        );
        let background = get(&format!("{prefix}Background"));
        assert_eq!(background.height.value(), 40.0);
        assert_eq!(background.width, control.width);
        assert!(background.nine_slice.is_some());
        let label = get(&format!("{prefix}Text"));
        let Some(WidgetData::FontString(font)) = &label.widget_data else {
            panic!("missing key label")
        };
        assert_eq!(font.text, key);
        assert!(!font.word_wrap);
        let measured = measure_text(
            key,
            ui_toolkit::widgets::font_string::GameFont::ArialNarrow,
            16.0,
        )
        .unwrap()
        .0;
        assert!(label.width.value() >= measured + 26.0);
    }
}

#[test]
fn forever_build_toggle_and_tile_expose_retail_mouseover() {
    use ui_toolkit::frame::TextureSource;
    use ui_toolkit::tooltip::tooltip_owner;
    use ui_toolkit::widgets::texture::BlendMode;
    data_root();
    set_thread_skin(ActiveSkin::Forever);
    let mut view = build_view(true, false);
    view.toggle_key = Some("F9".into());
    let registry = sync(view, survival_build_screen);
    let check_hover = |name, atlas, alpha| {
        let id = registry.get_by_name(name).unwrap();
        let frame = registry.get(id).unwrap();
        let Some(WidgetData::Button(button)) = &frame.widget_data else {
            panic!("missing {name} button")
        };
        let highlight = button.highlight_texture.as_ref().expect("hover artwork");
        assert_eq!(highlight.source, TextureSource::Atlas(String::from(atlas)));
        assert_eq!(highlight.alpha, alpha);
        assert_eq!(highlight.blend_mode, BlendMode::Additive);
        tooltip_owner(&registry, id).unwrap().1
    };
    let button = check_hover(
        "SurvivalBuildButton",
        "decor-controls-decoratemode-active",
        0.5,
    );
    assert_eq!(button.title.as_deref(), Some("Exit Build Mode (F9)"));
    let tile = check_hover(
        "SurvivalBuildTileClaimStake",
        "house-chest-list-item-default",
        0.75,
    );
    assert_eq!(tile.provider.as_deref(), Some("survival_build_tile"));
    let unbound = sync(build_view(false, false), survival_build_screen);
    let button = unbound.get_by_name("SurvivalBuildButton").unwrap();
    assert_eq!(
        tooltip_owner(&unbound, button).unwrap().1.title.as_deref(),
        Some("Enter Build Mode")
    );
}

fn panel_view() -> SurvivalPanelView {
    SurvivalPanelView {
        viewport: [1366.0, 768.0],
        object: 20,
        title: "Storage Chest".into(),
        icon_fdid: 132_597,
        lines: vec!["|cffffd100Health:|r 250 / 300".into(), "Locked".into()],
        can_repair: true,
        can_take_down: false,
        lock: Some(true),
        can_grant: true,
        granted: vec!["Rowan".into()],
        barricade: false,
        brace: true,
        storage: Some(StorageView {
            slots: vec![
                None,
                Some(StoredSlot {
                    slot: 1,
                    item_id: 4470,
                    icon_fdid: 135_142,
                    count: 12,
                    name: "Simple Wood".into(),
                }),
            ],
            weight: "|cffffd100Weight:|r 12.5 / 100 kg".into(),
        }),
    }
}

#[test]
fn the_base_panel_shows_state_actions_grants_and_storage() {
    data_root();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let panel = sync(panel_view(), survival_base_panel_screen);
        assert!(has(&panel, SURVIVAL_BASE_PANEL));
        assert_eq!(text(&panel, "SurvivalBasePanelLine1"), "Locked");
        assert_eq!(
            onclick(&panel, "SurvivalBasePanelRepair").as_deref(),
            Some(PANEL_REPAIR_ACTION)
        );
        assert_eq!(
            onclick(&panel, "SurvivalBasePanelTakeDown").as_deref(),
            Some(""),
            "{skin:?}: a disabled button carries no action"
        );
        assert_eq!(text(&panel, "SurvivalBasePanelLock"), "Unlock");
        assert_eq!(
            onclick(&panel, "SurvivalBasePanelLock").as_deref(),
            Some(PANEL_LOCK_ACTION)
        );
        assert!(has(&panel, GRANT_NAME_BOX));
        assert_eq!(text(&panel, "SurvivalBasePanelGranted0"), "Rowan");
        assert_eq!(
            onclick(&panel, "SurvivalStorageSlot1").as_deref(),
            Some(format!("{STORAGE_TAKE_PREFIX}1").as_str())
        );
        assert_eq!(text(&panel, "SurvivalStorageSlot1Count"), "12");
        assert!(!has(&panel, "SurvivalStorageSlot0Icon"), "an empty slot");
        assert_eq!(
            text(&panel, "SurvivalStorageWeight"),
            "|cffffd100Weight:|r 12.5 / 100 kg"
        );

        let mut wall = panel_view();
        wall.lock = None;
        wall.can_grant = false;
        wall.storage = None;
        let wall = sync(wall, survival_base_panel_screen);
        assert!(!has(&wall, "SurvivalBasePanelLock"));
        assert!(!has(&wall, GRANT_NAME_BOX));
        assert!(!has(&wall, "SurvivalStorageWeight"));
        assert_eq!(
            onclick(&panel, "SurvivalBasePanelBrace").as_deref(),
            Some(PANEL_BRACE_ACTION)
        );
        assert!(!has(&panel, "SurvivalBasePanelBarricade"));
        let mut door = panel_view();
        door.title = "Door".into();
        door.barricade = true;
        let door = sync(door, survival_base_panel_screen);
        assert_eq!(
            onclick(&door, "SurvivalBasePanelBarricade").as_deref(),
            Some(PANEL_BARRICADE_ACTION)
        );
    }
}

/// The 26 buildable structures, including WP16 stations and perimeter fences, fill six
/// rows. The drawer shows three rows and scrolls to every remaining tile.
#[test]
fn a_full_drawer_shows_three_rows_and_scrolls_to_the_rest() {
    use game_engine_ui_survival::bases_component::TILE_LIST;
    data_root();
    set_thread_skin(ActiveSkin::Forever);
    let kinds: Vec<SurvivalStructureKind> = SurvivalStructureKind::ALL
        .into_iter()
        .filter(|kind| *kind != SurvivalStructureKind::Debris)
        .collect();
    assert_eq!(kinds.len(), 26);
    let view = SurvivalBuildView {
        tiles: kinds.iter().map(|&kind| tile(kind, true, false)).collect(),
        ..build_view(true, false)
    };
    let mut shared = SharedContext::new();
    shared.insert(view);
    let mut registry = FrameRegistry::new(1366.0, 768.0);
    let mut screen = Screen::new(survival_build_screen);
    screen.sync(&shared, &mut registry);
    let rect = |registry: &FrameRegistry, name: &str| {
        let id = registry.get_by_name(name).unwrap();
        let frame = registry.get(id).unwrap();
        (frame.width.clone(), frame.height.clone())
    };
    // Three rows of 97 px tiles 107 apart under the 101 px header, 20 px padding: 432.
    use ui_toolkit::frame::Dimension;
    assert_eq!(
        rect(&registry, "SurvivalBuildDrawer"),
        (Dimension::Fixed(545.0), Dimension::Fixed(432.0))
    );
    assert!(!has(&registry, "SurvivalBuildTileLeanTo"));
    assert!(!has(&registry, "SurvivalBuildTileWatchtower"));
    assert!(
        has(&registry, "SurvivalBuildTileSlopedRoof"),
        "the 15th tile ends row three"
    );
    assert!(has(&registry, &format!("{TILE_LIST}ScrollThumb")));
    assert!(registry.scroll_lists.scroll_to(TILE_LIST, 1));
    screen.sync(&shared, &mut registry);
    assert!(
        !has(&registry, "SurvivalBuildTileClaimStake"),
        "row one scrolled away"
    );
    assert_eq!(
        onclick(&registry, "SurvivalBuildTileWatchtower").as_deref(),
        Some(format!("{BUILD_PICK_PREFIX}Watchtower").as_str())
    );
    assert!(has(&registry, "SurvivalBuildTileLeanTo"));
    assert!(registry.scroll_lists.scroll_to(TILE_LIST, 2));
    screen.sync(&shared, &mut registry);
    for kind in [
        SurvivalStructureKind::Forge,
        SurvivalStructureKind::Anvil,
        SurvivalStructureKind::Stove,
        SurvivalStructureKind::TanningRack,
        SurvivalStructureKind::Loom,
        SurvivalStructureKind::AlchemyTable,
        SurvivalStructureKind::Smokehouse,
    ] {
        assert_eq!(
            onclick(&registry, &format!("SurvivalBuildTile{kind:?}")).as_deref(),
            Some(format!("{BUILD_PICK_PREFIX}{kind:?}").as_str()),
            "{kind:?} is reachable in the last three rows"
        );
    }
    assert!(registry.scroll_lists.scroll_to(TILE_LIST, 3));
    screen.sync(&shared, &mut registry);
    for kind in [
        SurvivalStructureKind::LowFence,
        SurvivalStructureKind::Palisade,
    ] {
        assert!(has(&registry, &format!("SurvivalBuildTile{kind:?}")));
        assert_eq!(
            onclick(&registry, &format!("SurvivalBuildTile{kind:?}")).as_deref(),
            Some(format!("{BUILD_PICK_PREFIX}{kind:?}").as_str())
        );
    }
    // It stops beyond the last row.
    assert!(!registry.scroll_lists.scroll_to(TILE_LIST, 5));
}
