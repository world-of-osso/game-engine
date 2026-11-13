use std::path::PathBuf;

use game_engine_ui_model::inworld_unit_frames_component::{
    InWorldUnitFramesState, UnitFrameMenuState, UnitFrameState, UnitMenuItem,
    inworld_unit_frames_screen,
};
use ui_toolkit::atlas::ActiveSkin;
use ui_toolkit::frame::{Frame, WidgetData};
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};

fn frame<'a>(registry: &'a FrameRegistry, name: &str) -> &'a Frame {
    registry
        .get(registry.get_by_name(name).expect(name))
        .unwrap()
}

fn registry(skin: ActiveSkin) -> FrameRegistry {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let marker_choices = [
        (8, "Skull"),
        (7, "Cross"),
        (6, "Square"),
        (5, "Moon"),
        (4, "Triangle"),
        (3, "Diamond"),
        (2, "Circle"),
        (1, "Star"),
        (0, "None"),
    ]
    .into_iter()
    .map(|(index, label)| {
        let mut item = UnitMenuItem::button(
            format!("UnitFrameContextMenuRaidTarget{index}"),
            label,
            format!("unit_menu_raid_target:{index}"),
        );
        item.icon_index = (index > 0).then_some(index);
        item
    })
    .collect();
    let marker_menu = UnitMenuItem::submenu(
        "UnitFrameContextMenuRaidTargetIcon",
        "Target Marker Icon",
        "unit_menu_open_submenu:target_markers",
        marker_choices,
    );
    let menu = UnitFrameMenuState {
        visible: true,
        title: "Hogger".into(),
        x: 120.0,
        y: 90.0,
        items: vec![marker_menu],
        open_submenu: Some("target_markers".into()),
        ..Default::default()
    };
    let mut shared = SharedContext::new();
    shared.insert(skin);
    shared.insert(InWorldUnitFramesState {
        show_player_frame: false,
        show_target_frame: false,
        target_cast: None,
        player: UnitFrameState::named("Player"),
        target: None,
        target_of_target: None,
        focus: None,
        pet: None,
        bosses: Vec::new(),
        menu,
        personal_resource: None,
    });
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(inworld_unit_frames_screen).sync(&shared, &mut registry);
    registry
}

#[test]
fn unit_menu_renders_retail_heading_submenu_and_marker_icons_in_both_skins() {
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        let registry = registry(skin);
        assert!(!frame(&registry, "UnitFrameContextMenu").hidden);
        assert!(!frame(&registry, "UnitFrameContextMenuSubmenutarget_markers").hidden);
        assert!(registry.get_by_name("UnitFrameContextMenuClose").is_none());

        let Some(WidgetData::FontString(title)) =
            &frame(&registry, "UnitFrameContextMenuTitleText").widget_data
        else {
            panic!("unit name heading is missing");
        };
        assert_eq!(title.text, "Hogger");
        assert!(matches!(
            &frame(&registry, "UnitFrameContextMenuDivider").widget_data,
            Some(WidgetData::Texture(_))
        ));
        assert!(
            registry
                .get_by_name("UnitFrameContextMenuRaidTargetIconSubmenuArrow")
                .is_some()
        );

        let skull = frame(&registry, "UnitFrameContextMenuRaidTarget8Text");
        let Some(WidgetData::FontString(skull)) = &skull.widget_data else {
            panic!("Skull marker label is missing");
        };
        assert_eq!(skull.text, "Skull");
        let marker = frame(&registry, "UnitFrameContextMenuRaidTarget8");
        assert_eq!(marker.onclick.as_deref(), Some("unit_menu_raid_target:8"));
        assert!(
            registry
                .get_by_name("UnitFrameContextMenuSubmenutarget_markersMarkerIcon8")
                .is_some()
        );
    }
}
