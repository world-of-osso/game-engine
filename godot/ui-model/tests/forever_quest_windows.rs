//! Quest chrome resolves by name; captured Modern trees cover native quest scroll flow.
#[path = "fixtures/modern_quest_options_menu_trees.rs"]
mod fixture;
use std::fmt::Write;
use std::path::PathBuf;

use game_engine_ui_model::client_options_data::{
    CameraOptionsFile, GraphicsOptionsFile, HudOptionsFile, SoundOptionsFile,
};
use game_engine_ui_model::game_menu_component::{GameMenuView, game_menu_screen};
use game_engine_ui_model::input_bindings_data::{BindingSection, InputBindingsData};
use game_engine_ui_model::options_menu_component::OptionsCategory;
use game_engine_ui_model::options_menu_data::*;
use game_engine_ui_model::panel_style_data::{MetalGeometry, MetalTopLeft, metal_frame_style};
use game_engine_ui_model::quest_frame_component::{
    QuestFramePage, QuestFrameState, RewardView, quest_frame_screen,
};
use game_engine_ui_model::quest_log_frame_component::{QuestLogFrameState, QuestLogGroup};
use game_engine_ui_model::world_map_frame_component::{WorldMapFrameState, world_map_frame_screen};
use ui_toolkit::atlas::{ActiveSkin, AtlasSource, resolve_region, set_thread_skin};
use ui_toolkit::frame::WidgetData;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::widget_def::Element;
use ui_toolkit::widgets::texture::{DynamicTextureId, TextureSource};

fn load_tables() {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
}

fn dump_frame(registry: &FrameRegistry, id: u64, out: &mut String) {
    super::golden_layer_census::record(registry, id);
    let f = registry.get(id).unwrap();
    writeln!(out, "{:?} {:?} size={:?},{:?} pos={:?},{:?} anchor={:?} translate={:?} margin={:?} layout={:?} visibility={},{} alpha={},{} scale={},{} strata={:?} level={} raise={} layer={:?},{} input={},{},{:?} bg={:?} backdrop={:?} nine={:?} three={:?} border={:?} style={:?},{:?} behavior={},{},{} click={:?} flex={:?} data={:?}",
        f.name, f.widget_type, f.width, f.height, f.position, f.position_type, f.anchor,
        f.translation, f.margin, f.layout_rect, f.hidden, f.visible, f.alpha, f.effective_alpha,
        f.scale, f.effective_scale, f.strata, f.frame_level, f.raise_order, f.draw_layer,
        f.draw_sub_layer, f.mouse_enabled, f.keyboard_enabled, f.hit_rect_insets,
        f.background_color, f.backdrop, f.nine_slice, f.three_slice, f.border,
        f.panel_style, f.three_slice_style, f.clamped_to_screen, f.movable, f.resizable,
        f.onclick, f.flex_layout, f.widget_data).unwrap();
    for child in &f.children {
        dump_frame(registry, *child, out);
    }
}

fn registry<T: 'static>(state: T, screen: fn(&SharedContext) -> Element) -> FrameRegistry {
    let mut ctx = SharedContext::new();
    ctx.insert(state);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    for corner in [MetalTopLeft::Portrait, MetalTopLeft::Plain] {
        registry.register_panel_style(
            corner.style_name(),
            metal_frame_style(
                TextureSource::Dynamic(DynamicTextureId(1)),
                MetalGeometry::active().unwrap(),
            ),
        );
    }
    Screen::new(screen).sync(&ctx, &mut registry);
    registry
}

fn dump<T: 'static>(state: T, screen: fn(&SharedContext) -> Element, root: &str) -> String {
    let registry = registry(state, screen);
    let mut out = String::new();
    dump_frame(&registry, registry.get_by_name(root).unwrap(), &mut out);
    out
}

fn options_model() -> OptionsModel {
    let graphics = graphics_draft_from_file(&GraphicsOptionsFile::default());
    let sound = sound_draft_from_file(&SoundOptionsFile::default());
    let camera = camera_draft_from_file(&CameraOptionsFile::default());
    let hud = hud_draft_from_file(&HudOptionsFile::default());
    OptionsModel {
        logged_in: true,
        view: GameMenuView::Options,
        category: OptionsCategory::Graphics,
        search: String::new(),
        addons_tab: false,
        modal_position: [0.0, 0.0],
        draft_graphics: graphics.clone(),
        committed_graphics: graphics,
        draft_sound: sound.clone(),
        committed_sound: sound,
        draft_camera: camera.clone(),
        committed_camera: camera,
        draft_hud: hud.clone(),
        committed_hud: hud,
        draft_bindings: InputBindingsData::default(),
        committed_bindings: InputBindingsData::default(),
        binding_section: BindingSection::Movement,
        binding_capture: BindingCapture::None,
        layout: Default::default(),
    }
}

fn modern_trees() -> String {
    let mut out = String::new();
    for page in [
        QuestFramePage::Greeting {
            text: "Welcome, traveler.".into(),
            options: vec![],
            quests: vec![],
        },
        QuestFramePage::Detail {
            title: "A Threat Within".into(),
            description: "Defend Northshire.".into(),
            objectives_text: "Speak to McBride.".into(),
            rewards: RewardView::default(),
        },
        QuestFramePage::Progress {
            title: "A Threat Within".into(),
            text: "Have you finished?".into(),
            required: vec![],
            can_complete: true,
        },
        QuestFramePage::Reward {
            title: "A Threat Within".into(),
            text: "Well done.".into(),
            rewards: RewardView::default(),
        },
    ] {
        out += &dump(
            QuestFrameState {
                visible: true,
                npc_name: "Marshal McBride".into(),
                page,
            },
            quest_frame_screen,
            "QuestFrame",
        );
    }
    out += &dump(
        WorldMapFrameState::default().with_quest_panel(
            QuestLogFrameState {
                visible: true,
                ..Default::default()
            },
            false,
        ),
        world_map_frame_screen,
        "WorldMapFrame",
    );
    let mut view = build_view_model(&options_model());
    for logged_in in [false, true] {
        view.logged_in = logged_in;
        view.view = GameMenuView::MainMenu;
        out += &dump(view.clone(), game_menu_screen, "GameMenuRoot");
    }
    view.view = GameMenuView::Options;
    for category in OptionsCategory::ALL {
        view.options.category = category;
        view.options.addons_tab = category == OptionsCategory::SocialAddons;
        out += &dump(view.clone(), game_menu_screen, "GameMenuRoot");
    }
    out
}

/// `frame` draws the non-empty atlas member `atlas` resolves to under `skin`; returns its file.
fn assert_draws_member(
    registry: &FrameRegistry,
    frame: &str,
    atlas: &str,
    skin: ActiveSkin,
) -> u32 {
    let region = resolve_region(atlas, skin).unwrap_or_else(|| panic!("{atlas} {skin:?}"));
    let AtlasSource::FileDataId(fdid) = region.source else {
        panic!("{atlas} {skin:?} is not a file: {:?}", region.source)
    };
    assert!(
        region.left < region.right && region.top < region.bottom,
        "{atlas} {skin:?} is empty"
    );
    let data = registry.get(registry.get_by_name(frame).unwrap()).unwrap();
    let (source, coords) = match &data.widget_data {
        Some(WidgetData::Texture(data)) => (&data.source, data.tex_coords),
        Some(WidgetData::Button(button)) => {
            let region = button.base_texture().expect("authored close region");
            (&region.source, region.tex_coords)
        }
        _ => panic!("expected textured artwork {frame}"),
    };
    let (actual_fdid, bounds) = match source {
        TextureSource::FileDataId(fdid) => (*fdid, [0.0, 1.0, 0.0, 1.0]),
        TextureSource::Atlas(name) => {
            let actual = resolve_region(name, skin).expect("sampled atlas member");
            let AtlasSource::FileDataId(fdid) = actual.source else {
                panic!("sampled atlas file")
            };
            (fdid, [actual.left, actual.right, actual.top, actual.bottom])
        }
        other => panic!("unsupported sampled artwork {other:?}"),
    };
    let [l, r, t, b] = bounds;
    let sampled = [
        l + coords[0] * (r - l),
        l + coords[1] * (r - l),
        t + coords[2] * (b - t),
        t + coords[3] * (b - t),
    ];
    assert_eq!(actual_fdid, fdid, "{frame} {skin:?}");
    assert_eq!(
        sampled,
        [region.left, region.right, region.top, region.bottom],
        "{frame} {skin:?}"
    );
    fdid
}

fn assert_quest_chrome(skin: ActiveSkin) {
    set_thread_skin(skin);
    let dialog = registry(QuestFrameState::default(), quest_frame_screen);
    let log = registry(
        WorldMapFrameState::default().with_quest_panel(
            QuestLogFrameState {
                visible: true,
                groups: vec![QuestLogGroup {
                    sort_id: 12,
                    name: "Elwynn Forest".into(),
                    collapsed: false,
                    quests: vec![],
                }],
                ..Default::default()
            },
            false,
        ),
        world_map_frame_screen,
    );
    for (registry, name, atlas) in [
        (
            &dialog,
            "QuestFrameTopTileStreaks",
            "_UI-Frame-TopTileStreaks",
        ),
        (&dialog, "QuestFrameParchment", "QuestBG-Parchment"),
        (
            &log,
            "QuestLogHeader12Background",
            "common-button-list-collapseExpand",
        ),
    ] {
        assert_draws_member(registry, name, atlas, skin);
    }
}

/// QuestFrame uses skin-resolved `RedButton-Exit`; WorldMap retains its own chrome.
fn assert_close_texture(skin: ActiveSkin) -> u32 {
    set_thread_skin(skin);
    let dialog = registry(QuestFrameState::default(), quest_frame_screen);
    assert_draws_member(&dialog, "QuestFrameCloseButton", "RedButton-Exit", skin)
}

#[test]
#[ignore = "base fixture capture only"]
fn capture_base_trees() {
    load_tables();
    set_thread_skin(ActiveSkin::Modern);
    println!("BEGIN_BASE_TREES\n{}END_BASE_TREES", modern_trees());
    println!(
        "Modern close {:?}",
        resolve_region("RedButton-Exit", ActiveSkin::Modern)
    );
    println!(
        "Forever close {:?}",
        resolve_region("RedButton-Exit", ActiveSkin::Forever)
    );
}

#[test]
fn graphics_settings_remain_reachable_after_scrolling() {
    use game_engine_ui_model::options_menu_component::{OptionsViewModel, options_view};

    load_tables();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let view = build_view_model(&options_model());
        let mut shared = SharedContext::new();
        shared.insert((view.options.clone(), 0usize));
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        let mut screen = Screen::new(|ctx: &SharedContext| {
            let (view, offset) = ctx.get::<(OptionsViewModel, usize)>().unwrap();
            options_view(view, *offset, None)
        });
        screen.sync(&shared, &mut registry);
        // Retail's529px viewport mounts partially clipped rows at the edge.
        // Prove actual overflow rather than treating row retention as visibility.
        let list = registry
            .scroll_lists
            .get(game_engine_ui_model::options_menu_component::OPTIONS_CONTENT_SCROLL)
            .unwrap();
        let maximum = list.geometry.row_count - list.geometry.visible_rows;
        assert!(maximum > 0, "Graphics must have a second scroll position");
        assert_eq!(list.first_row, 0);

        // Use the production registry scroll state, not a separately injected offset.
        let list_name = game_engine_ui_model::options_menu_component::OPTIONS_CONTENT_SCROLL;
        assert!(registry.scroll_lists.scroll_by(list_name, maximum as isize));
        let offset = registry.scroll_lists.get(list_name).unwrap().first_row;
        shared.insert((view.options, offset));
        screen.sync(&shared, &mut registry);
        assert_eq!(
            registry
                .scroll_lists
                .get(game_engine_ui_model::options_menu_component::OPTIONS_CONTENT_SCROLL)
                .unwrap()
                .first_row,
            maximum
        );
        assert!(registry.get_by_name("SliderRowbloom_intensity").is_some());
        let particles = registry.get_by_name("SliderLabelparticle_density").unwrap();
        assert!(matches!(
            &registry.get(particles).unwrap().widget_data,
            Some(WidgetData::FontString(data)) if data.text == "Particle Density"
        ));
        let draping = registry
            .get_by_name("ToggleSwitchground_effect_draping_enabledChecked")
            .unwrap();
        assert!(registry.get(draping).unwrap().visible);
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn quest_chrome_preserves_modern_and_resolves_forever() {
    load_tables();
    set_thread_skin(ActiveSkin::Modern);
    let trees = modern_trees();
    if std::env::var_os("PRINT_MODERN_TREES").is_some() {
        println!("<<<MODERN_TREES\n{trees}MODERN_TREES>>>");
    }
    // Retail SettingsList uses a managed ScrollBox with a content-proportional thumb
    // (Blizzard_Settings_Shared/Blizzard_SettingsList.xml:48-58; Shared/Scroll/ScrollBar.lua:219-266).
    assert!(trees == fixture::MODERN_TREES, "Modern frame trees changed");
    // Forever draws its own close-button art, not Modern's.
    assert_ne!(
        assert_close_texture(ActiveSkin::Modern),
        assert_close_texture(ActiveSkin::Forever)
    );
    assert_quest_chrome(ActiveSkin::Modern);
    assert_quest_chrome(ActiveSkin::Forever);
    set_thread_skin(ActiveSkin::Modern);
}
