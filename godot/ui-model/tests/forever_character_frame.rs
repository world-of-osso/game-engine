//! Character/paperdoll first slice: Modern base bytes and Camelot art/layout.
#[path = "fixtures/modern_character_trees.rs"]
mod fixture;
use game_engine_ui_model::character_frame::{
    CharacterFrameView, LevelLine, MODE_TAB_PORTRAIT, PaperDollSlotView, StatLine,
    apply_character_frame_postsetup, character_frame_screen,
};
use std::fmt::Write;
use std::path::PathBuf;
use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};

fn dump_frame(registry: &FrameRegistry, id: u64, out: &mut String) {
    super::golden_layer_census::record(registry, id);
    let f = registry.get(id).unwrap();
    // Freeze approved chrome, not the newly bound live portrait host. Its geometry is
    // covered separately by textfit_character_portrait_has_a_foreground_render_slot_in_both_skins.
    if f.name.as_deref() == Some("CharacterFramePortrait") {
        return;
    }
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

fn view(populated: bool) -> CharacterFrameView {
    let mut view = CharacterFrameView {
        visible: populated,
        title: "Azerothia".into(),
        level: LevelLine {
            level: "Level 60 ".into(),
            class_text: "Protection Warrior".into(),
            class_color: "0.78,0.61,0.43,1.0".into(),
        },
        slots: vec![PaperDollSlotView::default(); 18],
        item_level: populated.then(|| "42".into()),
        attributes: Vec::new(),
        enhancements: Vec::new(),
        race_id: 1,
        class_id: 1,
        ..CharacterFrameView::default()
    };
    if populated {
        view.slots[0] = PaperDollSlotView {
            icon_fdid: 135274,
            quality_border: "0.0,1.0,0.0,1.0",
            count: 2,
            locked: true,
        };
        view.attributes = vec![
            StatLine {
                label: "Strength:",
                value: "125".into(),
            },
            StatLine {
                label: "Stamina:",
                value: "98".into(),
            },
            StatLine {
                label: "Armor:",
                value: "2,450".into(),
            },
        ];
        view.enhancements = vec![
            StatLine {
                label: "Critical Strike:",
                value: "12%".into(),
            },
            StatLine {
                label: "Haste:",
                value: "5%".into(),
            },
        ];
    }
    view
}

fn build(view: CharacterFrameView) -> FrameRegistry {
    let mut shared = SharedContext::new();
    let tab = view.tab;
    shared.insert(view);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(character_frame_screen).sync(&shared, &mut registry);
    apply_character_frame_postsetup(&mut registry, tab);
    registry
}

fn modern_trees() -> String {
    let mut out = String::new();
    for populated in [false, true] {
        let registry = build(view(populated));
        dump_frame(
            &registry,
            registry.get_by_name("CharacterFrame").unwrap(),
            &mut out,
        );
    }
    out
}

#[test]
fn forever_mode_tabs_use_only_discovered_currency_and_the_authored_icon_ids() {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Forever);

    let reputation_only = build(view(true));
    assert!(reputation_only.get_by_name("CharacterFrameTab3").is_none());
    assert!(reputation_only.get_by_name("CharacterFrameTab5").is_none());
    assert!(
        reputation_only
            .get_by_name("CharacterFrameTab1Text")
            .is_none()
    );
    assert!(
        reputation_only
            .get_by_name("CharacterFrameTab2Text")
            .is_none()
    );
    let frame_width = size(&reputation_only, "CharacterFrame").0;
    assert_eq!(size(&reputation_only, "CharacterFrameTab1"), (55.0, 55.0));
    assert_eq!(
        pos(&reputation_only, "CharacterFrameTab1"),
        (frame_width, 30.0)
    );
    assert_eq!(size(&reputation_only, "CharacterFrameTab2"), (55.0, 55.0));
    assert_eq!(
        pos(&reputation_only, "CharacterFrameTab2"),
        (frame_width, 87.0)
    );
    assert_eq!(
        icon_fdid(&reputation_only, "CharacterFrameTab2Icon"),
        8_197_103
    );
    assert!(
        reputation_only
            .get_by_name("CharacterFrameTab1Icon")
            .is_some()
    );
    assert!(
        reputation_only
            .get_by_name("CharacterFrameTab1Selected")
            .is_some()
    );
    assert_eq!(
        size(&reputation_only, "CharacterFrameTab1Icon"),
        (50.0, 50.0)
    );
    assert_eq!(pos(&reputation_only, "CharacterFrameTab1Icon"), (-0.5, 2.5));
    assert_eq!(MODE_TAB_PORTRAIT.mask_fdid, 8_254_784);
    assert_eq!(MODE_TAB_PORTRAIT.mask_rect, (0.0, -2.5, 55.0, 60.0));
    assert_eq!(pos(&reputation_only, "CharacterFrameTab2Icon"), (-0.5, 2.5));
    assert_eq!(
        size(&reputation_only, "CharacterFrameTab2Icon"),
        (50.0, 50.0)
    );

    let mut with_currency = view(true);
    with_currency.has_currencies = true;
    with_currency.tab = game_engine_ui_model::character_frame::CharacterTab::Currency;
    let all_tabs = build(with_currency);
    assert_eq!(size(&all_tabs, "CharacterFrame"), (631.0, 484.0));
    assert_eq!(icon_fdid(&all_tabs, "CharacterFrameTab2Icon"), 8_197_103);
    assert_eq!(icon_fdid(&all_tabs, "CharacterFrameTab5Icon"), 8_197_078);
    assert_eq!(pos(&all_tabs, "CharacterFrameTab5"), (frame_width, 144.0));
    assert!(all_tabs.get_by_name("CharacterFrameTab5Selected").is_some());
}

use ui_toolkit::frame::{Dimension, Frame, WidgetData};
use ui_toolkit::layout_values::Val;
use ui_toolkit::widgets::font_string::Outline;
use ui_toolkit::widgets::texture::{TextureData, TextureSource};

fn frame<'a>(registry: &'a FrameRegistry, node: &str) -> &'a Frame {
    registry
        .get(
            registry
                .get_by_name(node)
                .unwrap_or_else(|| panic!("missing {node}")),
        )
        .unwrap()
}

/// The art `node` draws: a source and a non-empty crop of it.
fn art(registry: &FrameRegistry, node: &str) -> String {
    let (source, tex_coords) = match &frame(registry, node).widget_data {
        Some(WidgetData::Texture(TextureData {
            source, tex_coords, ..
        })) => (source, tex_coords),
        Some(WidgetData::Button(button)) => {
            let region = button.base_texture().expect("authored button region");
            (&region.source, &region.tex_coords)
        }
        _ => panic!("not textured artwork: {node}"),
    };
    assert_ne!(*source, TextureSource::None, "{node} draws nothing");
    let [left, right, top, bottom] = *tex_coords;
    assert!(
        left != right && top != bottom,
        "{node}: empty crop {tex_coords:?}"
    );
    format!("{source:?} {tex_coords:?}")
}

fn icon_fdid(registry: &FrameRegistry, node: &str) -> u32 {
    let Some(WidgetData::Texture(texture)) = &frame(registry, node).widget_data else {
        panic!("not texture art: {node}");
    };
    let TextureSource::FileDataId(fdid) = &texture.source else {
        panic!("{node} is not an authored FileDataID: {:?}", texture.source);
    };
    *fdid
}

/// `(left, top)` of a frame placed with pixel offsets.
fn pos(registry: &FrameRegistry, node: &str) -> (f32, f32) {
    let f = frame(registry, node);
    let (Val::Px(x), Val::Px(y)) = (f.position.left, f.position.top) else {
        panic!("{node} not placed in pixels: {:?}", f.position)
    };
    (x, y)
}

/// `(width, height)` of a fixed-size frame.
fn size(registry: &FrameRegistry, node: &str) -> (f32, f32) {
    let f = frame(registry, node);
    let (Dimension::Fixed(w), Dimension::Fixed(h)) = (f.width, f.height) else {
        panic!("{node} not fixed: {:?} {:?}", f.width, f.height)
    };
    (w, h)
}

/// `(left, top, width, height)` of a frame placed with fixed pixels.
fn rect(registry: &FrameRegistry, node: &str) -> (f32, f32, f32, f32) {
    let ((x, y), (w, h)) = (pos(registry, node), size(registry, node));
    (x, y, w, h)
}

#[test]
fn concurrent_character_frames_keep_each_threads_skin_art() {
    use std::sync::Barrier;
    use ui_toolkit::atlas::{AtlasSource, resolve_region};

    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    let modern_set = Barrier::new(2);
    let both_set = Barrier::new(2);
    std::thread::scope(|scope| {
        let build_skin = |skin| {
            if skin == ActiveSkin::Modern {
                set_thread_skin(skin);
                modern_set.wait();
            } else {
                modern_set.wait();
                set_thread_skin(skin);
            }
            both_set.wait();
            let registry = build(view(true));
            let atlas = match skin {
                ActiveSkin::Modern => "character-panel-background",
                ActiveSkin::Forever => "UI-Character-Info-General-BG",
            };
            let expected = resolve_region(atlas, skin).unwrap();
            let AtlasSource::FileDataId(fdid) = expected.source else {
                panic!("character background must use DB2 art");
            };
            let Some(WidgetData::Texture(texture)) =
                &frame(&registry, "CharacterFrameBackground").widget_data
            else {
                panic!("missing character background art");
            };
            assert_eq!(texture.source, TextureSource::FileDataId(fdid), "{skin:?}");
            assert_eq!(
                texture.tex_coords,
                [expected.left, expected.right, expected.top, expected.bottom],
                "{skin:?}"
            );
        };
        let modern = scope.spawn(move || build_skin(ActiveSkin::Modern));
        let forever = scope.spawn(move || build_skin(ActiveSkin::Forever));
        modern.join().unwrap();
        forever.join().unwrap();
    });
}

#[test]
#[ignore = "fixture capture only"]
fn capture_base_trees() {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Modern);
    println!(
        "BEGIN_CHARACTER_TREES\n{}END_CHARACTER_TREES",
        modern_trees()
    );
}

#[test]
fn character_frame_skin_art_and_layout_preserve_modern_bytes() {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Modern);
    // CharacterFrame.lua:103 calls PanelTemplates_SetNumTabs; SharedUIPanelTemplates.lua:475-480 anchors later tabs at +3.
    assert_eq!(modern_trees().as_bytes(), fixture::TREES.as_bytes());
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let registry = build(view(true));
        let border = frame(&registry, "CharacterFrameNineSlice");
        let stats = frame(&registry, "CharacterStatsPaneClassBackground");
        assert_eq!(border.frame_level, 500, "{skin:?}: template border layer");
        assert!(
            border.frame_level > stats.frame_level,
            "{skin:?}: metal border remains above opaque stats art"
        );
        for node in [
            "CharacterStatsPaneItemLevelCategoryBackground",
            "CharacterStatsPaneStat2Background",
            "CharacterStatsPaneItemLevelFrameBackground",
            "CharacterFrameCloseButton",
            "CharacterFrameBackground",
        ] {
            art(&registry, node);
        }
        // Every class draws its own stats background.
        let mut class_art: Vec<String> = (1..=12)
            .map(|class| {
                let mut data = view(true);
                data.class_id = class;
                art(&build(data), "CharacterStatsPaneClassBackground")
            })
            .collect();
        class_art.sort();
        class_art.dedup();
        assert_eq!(class_art.len(), 12, "{skin:?}: classes share art");
        if skin == ActiveSkin::Modern {
            art(&registry, "CharacterFrameTopTileStreaks");
            // The selected tab is drawn differently from the other.
            for suffix in ["Left", "Middle", "Right"] {
                assert_ne!(
                    art(&registry, &format!("CharacterFrameTab1{suffix}")),
                    art(&registry, &format!("CharacterFrameTab2{suffix}")),
                    "{suffix}"
                );
            }
            continue;
        }
        for node in [
            "CharacterFrameInsetRightBg",
            "CharacterFrameStoneBg",
            "CharacterFrameInsetRightBorderTopLeft",
            "CharacterFrameInsetRightBorderTopRight",
            "CharacterFrameInsetRightBorderBottomLeft",
            "CharacterFrameInsetRightBorderBottomRight",
            "CharacterFrameInsetRightBorderTopEdge",
            "CharacterFrameInsetRightBorderBottomEdge",
            "CharacterFrameInsetRightBorderLeftEdge",
            "CharacterFrameInsetRightBorderRightEdge",
            "CharacterModelFrameBackgroundOverlay",
            "CharacterFrameDivider",
            "CharacterFrameTopBackgroundStrip",
            "CharacterFrameTopBackgroundStripBottomEdge",
        ] {
            art(&registry, node);
        }
        // Both side tabs share one background; the selected one adds its own highlight.
        let tab = art(&registry, "CharacterFrameTab1Background");
        assert_eq!(art(&registry, "CharacterFrameTab2Background"), tab);
        assert_ne!(art(&registry, "CharacterFrameTab1Selected"), tab);
        // Every paperdoll slot wears the same frame.
        let slots: Vec<String> = game_engine_ui_model::character_frame::PAPERDOLL_BUTTONS
            .iter()
            .map(|button| art(&registry, &format!("{}Frame", button.name)))
            .collect();
        assert!(slots.iter().all(|slot| *slot == slots[0]), "{slots:?}");

        // The model scene and the stats pane tile the frame side by side; the model fills
        // the frame's height below the title.
        let (frame_w, frame_h) = size(&registry, "CharacterFrame");
        let model = rect(&registry, "CharacterModelScene");
        let stats = rect(&registry, "CharacterStatsPaneClassBackground");
        assert_eq!(model.0, 0.0);
        assert_eq!(
            model.0 + model.2,
            stats.0,
            "stats pane starts where the model ends"
        );
        assert_eq!(
            stats.0 + stats.2,
            frame_w,
            "stats pane reaches the frame's right edge"
        );
        assert_eq!(
            model.1 + model.3,
            frame_h,
            "model reaches the frame's bottom"
        );
        // Side tabs hang off the frame's right edge, stacked without overlap.
        let tab1 = rect(&registry, "CharacterFrameTab1");
        let tab2 = pos(&registry, "CharacterFrameTab2");
        assert_eq!((tab1.0, tab2.0), (frame_w, frame_w));
        assert!(tab2.1 >= tab1.1 + tab1.3, "tabs overlap");
        let tab_bg = size(&registry, "CharacterFrameTab1Background");
        assert_eq!(tab_bg.0, tab1.2);
        assert!(tab_bg.1 >= tab1.3);
        // Slot columns: head and hands share a row, head and wrist a column, the weapons
        // sit side by side on the bottom row.
        let slot = |name: &str| pos(&registry, name);
        assert_eq!(slot("CharacterHeadSlot").1, slot("CharacterHandsSlot").1);
        assert!(slot("CharacterHeadSlot").0 < slot("CharacterHandsSlot").0);
        assert_eq!(slot("CharacterHeadSlot").0, slot("CharacterWristSlot").0);
        assert!(slot("CharacterWristSlot").1 > slot("CharacterHeadSlot").1);
        let (main_hand, off_hand) = (
            slot("CharacterMainHandSlot"),
            slot("CharacterSecondaryHandSlot"),
        );
        assert_eq!(main_hand.1, off_hand.1);
        assert!(main_hand.1 > slot("CharacterWristSlot").1);
        assert!(main_hand.0 < off_hand.0);
        let head_frame = size(&registry, "CharacterHeadSlotFrame");
        assert_eq!(head_frame.0, head_frame.1, "square slot frame");
        assert!(
            registry
                .get_by_name("PaperDollInnerBorderTopLeft")
                .is_none()
        );
        assert!(
            registry
                .get_by_name("CharacterMainHandSlotFrameCap")
                .is_none()
        );
        assert!(registry.get_by_name("CharacterFrameTab1Left").is_none());
        assert!(registry.get_by_name("CharacterRangedSlot").is_none());
        assert!(registry.get_by_name("CharacterAmmoSlot").is_none());
        assert!(
            registry
                .get_by_name("CharacterFrameTopTileStreaks")
                .is_none()
        );
        for node in [
            "CharacterStatsPaneStat2Label",
            "CharacterStatsPaneStat2Value",
            "CharacterStatsPaneItemLevelCategoryTitle",
        ] {
            let Some(WidgetData::FontString(text)) = &frame(&registry, node).widget_data else {
                panic!("not text: {node}")
            };
            assert_eq!(text.font_size, 12.0, "{node}");
        }
        for node in [
            "CharacterStatsPaneStat2Background",
            "CharacterStatsPaneItemLevelFrameBackground",
        ] {
            let Some(WidgetData::Texture(texture)) = &frame(&registry, node).widget_data else {
                panic!("not a texture")
            };
            assert_eq!(texture.vertex_color, [1.0; 4], "{node}");
        }
    }
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn survival_ranged_slot_is_a_forever_only_equipment_button() {
    use game_engine_ui_model::character_frame::{
        paperdoll_button_by_name, parse_equipment_slot_action,
    };
    use shared::protocol::EquipmentSlot;
    use ui_toolkit::tooltip::{TooltipAnchor, tooltip_owner};
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Forever);
    let standard = build(view(true));
    assert!(standard.get_by_name("CharacterRangedSlot").is_none());

    let mut survivor = view(true);
    survivor.survival_ranged_slot = Some(PaperDollSlotView::default());
    let empty = build(survivor.clone());
    assert_eq!(icon_fdid(&empty, "CharacterRangedSlotIconTexture"), 136_520);
    let icon = empty.get_by_name("CharacterRangedSlotIconTexture").unwrap();
    let (owner, binding) = tooltip_owner(&empty, icon).expect("Ranged tooltip owner");
    assert_eq!(binding.provider.as_deref(), Some("paperdoll"));
    assert_eq!(binding.anchor, TooltipAnchor::Right);
    let button = paperdoll_button_by_name(owner.name.as_deref().unwrap()).unwrap();
    assert_eq!(button.slot, EquipmentSlot::Ranged);
    assert_eq!(button.label, "Ranged");

    // Snubnose Blunderbuss: ItemAppearance 1464, DefaultIconFileDataID.
    survivor.survival_ranged_slot.as_mut().unwrap().icon_fdid = 135_610;
    let equipped = build(survivor.clone());
    assert_eq!(
        icon_fdid(&equipped, "CharacterRangedSlotIconTexture"),
        135_610
    );
    let off_hand = rect(&equipped, "CharacterSecondaryHandSlot");
    let ranged = rect(&equipped, "CharacterRangedSlot");
    assert_eq!(
        ranged,
        (
            off_hand.0 + off_hand.2 + 6.0,
            off_hand.1,
            off_hand.2,
            off_hand.3
        )
    );
    let button = frame(&equipped, "CharacterRangedSlot");
    assert_eq!(
        parse_equipment_slot_action(button.onclick.as_deref().unwrap()),
        Some(EquipmentSlot::Ranged)
    );

    set_thread_skin(ActiveSkin::Modern);
    assert!(build(survivor).get_by_name("CharacterRangedSlot").is_none());
}

#[test]
fn forever_level_line_uses_the_top_strip_and_renders_the_full_colored_label() {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Forever);

    let mut data = view(true);
    data.level = LevelLine {
        level: "Level 10 ".into(),
        class_text: "Holy Paladin".into(),
        class_color: "0.96,0.55,0.73,1.0".into(),
    };
    data.race_id = 31;
    data.class_id = 2;
    let registry = build(data);

    assert_eq!(
        pos(&registry, "CharacterFrameTopBackgroundStripHost"),
        (0.0, 20.0)
    );
    assert_eq!(
        size(&registry, "CharacterFrameTopBackgroundStripHost"),
        (398.0, 36.0)
    );
    assert_eq!(
        icon_fdid(&registry, "CharacterFrameTopBackgroundStrip"),
        374_155
    );
    let Some(WidgetData::Texture(strip)) =
        &frame(&registry, "CharacterFrameTopBackgroundStrip").widget_data
    else {
        panic!("top strip is not texture art")
    };
    assert!(strip.horiz_tile && strip.vert_tile);
    let Some(WidgetData::Texture(edge)) =
        &frame(&registry, "CharacterFrameTopBackgroundStripBottomEdge").widget_data
    else {
        panic!("top strip edge is not texture art")
    };
    assert!(edge.horiz_tile);

    assert_eq!(pos(&registry, "PaperDollLevelInfo"), (89.0, 30.0));
    assert_eq!(size(&registry, "PaperDollLevelInfo"), (220.0, 20.0));
    assert_eq!(
        frame(&registry, "PaperDollLevelInfo").strata,
        ui_toolkit::strata::FrameStrata::High
    );
    assert_eq!(frame(&registry, "PaperDollLevelInfo").frame_level, 520);
    assert_eq!(pos(&registry, "CharacterModelScene"), (0.0, 56.0));
    assert_eq!(size(&registry, "CharacterModelScene"), (398.0, 428.0));
    assert_eq!(
        rect(&registry, "CharacterModelFrameBackgroundTopLeft"),
        (0.0, 56.0, 319.0, 299.0)
    );
    assert_eq!(
        rect(&registry, "CharacterModelFrameBackgroundBotRight"),
        (318.0, 354.0, 80.0, 130.0)
    );
    assert_eq!(
        rect(&registry, "CharacterModelFrameBackgroundOverlay"),
        (0.0, 56.0, 398.0, 428.0)
    );

    let Some(WidgetData::FontString(level)) = &frame(&registry, "CharacterLevelText").widget_data
    else {
        panic!("level label is not text")
    };
    assert_eq!(level.text, "Level 10 ");
    assert_eq!(level.font_size, 14.0);
    assert_eq!(level.outline, Outline::Outline);
    assert_eq!(level.shadow_color, Some([0.0, 0.0, 0.0, 1.0]));
    assert_eq!(level.shadow_offset, [1.0, -1.0]);

    let Some(WidgetData::FontString(class)) =
        &frame(&registry, "CharacterLevelTextClass").widget_data
    else {
        panic!("class label is not text")
    };
    assert_eq!(class.text, "Holy Paladin");
    assert_eq!(class.color, [0.96, 0.55, 0.73, 1.0]);
    assert_eq!(class.font_size, 14.0);
    assert_eq!(class.outline, Outline::Outline);
    assert!(
        registry
            .get_by_name("CharacterLevelTextBackground")
            .is_none()
    );
    set_thread_skin(ActiveSkin::Modern);
}

#[test]
fn forever_stats_class_art_stays_inside_the_character_frame() {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Forever);
    let size = |frame: &ui_toolkit::frame::Frame| match (frame.width, frame.height) {
        (Dimension::Fixed(w), Dimension::Fixed(h)) => (w, h),
        other => panic!("{other:?}"),
    };
    for class_id in 1..=12 {
        let mut data = view(true);
        data.class_id = class_id;
        let registry = build(data);
        let get = |name: &str| registry.get(registry.get_by_name(name).unwrap()).unwrap();
        let (frame_w, frame_h) = size(get("CharacterFrame"));
        let art = get("CharacterStatsPaneClassBackground");
        let (w, h) = size(art);
        let (Val::Px(x), Val::Px(y)) = (art.position.left, art.position.top) else {
            panic!("{:?}", art.position)
        };
        assert!(
            x >= 0.0 && y >= 0.0 && x + w <= frame_w && y + h <= frame_h,
            "class {class_id}: art {x},{y} {w}x{h} outside the {frame_w}x{frame_h} frame"
        );
    }
    set_thread_skin(ActiveSkin::Modern);
}
