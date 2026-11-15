use std::path::PathBuf;

use game_engine_core::client_options_data::ExtraActionBars;
use game_engine_ui_model::main_action_bar_component::{MainActionBarState, main_action_bar_screen};
use game_engine_ui_model::talking_head::{
    CLOSE_ACTION, DockedFrame, FRAME_CLICK_ACTION, MODEL_FRAME, TalkingHead, TalkingHeadLine,
    TalkingHeadView, TextureKit, talking_head_screen,
};
use ui_toolkit::atlas::ActiveSkin;
use ui_toolkit::atlas::{AtlasSource, resolve_region};
use ui_toolkit::frame::{Dimension, Frame, WidgetData};
use ui_toolkit::layout_values::Val;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::widgets::texture::TextureSource;

fn line(text: &str, duration: f32) -> TalkingHeadLine {
    TalkingHeadLine {
        name: "Marshal Dughan".into(),
        text: text.into(),
        display_id: 1985,
        duration,
        texture_kit: TextureKit::Normal,
    }
}

/// A line `age` seconds in. Its view measures the text, so the fonts are set up first.
fn playing(text: &str, duration: f32, age: f32) -> TalkingHead {
    setup();
    let mut head = TalkingHead::default();
    head.play(line(text, duration));
    head.advance(age);
    head
}

fn view_at(age: f32) -> TalkingHeadView {
    playing("Stay off the roads.", 30.0, age).view(ExtraActionBars::default())
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn talking_head_fades_and_glows_in_on_the_retail_timeline() {
    let start = view_at(0.0);
    assert!(start.shown);
    // `Reset` leaves every animated region at 0.01 until its animation starts.
    assert_eq!(start.name_alpha, 0.01);
    assert_eq!(start.text_alpha, 0.01);
    assert_eq!(start.text_background, 0.01);
    assert_eq!(start.close_button, 0.01);
    assert_eq!(start.model, 0.0, "the model's fade starts at once");

    let half = view_at(0.5);
    // TextBackground 0→1 from 0.4 s over 0.75 s; Portrait and Model over 0.75 s.
    assert!(close(half.text_background, 0.1 / 0.75));
    assert!(close(half.portrait, 0.5 / 0.75));
    assert!(close(half.model, 0.5 / 0.75));
    // NameFrame.Fadein at 0.5 s; TextFrame.Fadein at 0.75 s, 0.25 s each.
    assert_eq!(half.name_alpha, 0.0);
    assert_eq!(half.text_alpha, 0.01);
    // Glow_TopBar 0→0.7 over 0.15-0.4 s while scaling 0.25→1.5 wide, then 0.7→0 by 0.9 s.
    assert!(close(half.top_bar.alpha, 0.7 - 0.7 * 0.1 / 0.5));
    assert!(close(half.top_bar.scale_x, 1.5));

    let one = view_at(1.0);
    assert_eq!(one.name_alpha, 1.0);
    assert_eq!(one.text_alpha, 1.0);
    assert_eq!(one.top_bar.alpha, 0.0);
    // Glow_LeftBar fades out from 0.85 s, Glow_RightBar from 0.95 s; both grow 0.5→1.6
    // tall from their top over 0.35-1.05 s and move down 10 px over 0.35-1.15 s.
    assert!(close(one.left_bar.alpha, 0.7 - 0.7 * 0.15 / 0.25));
    assert!(close(one.right_bar.alpha, 0.7 - 0.7 * 0.05 / 0.25));
    assert!(close(one.left_bar.scale_y, 0.5 + 1.1 * 0.65 / 0.7));
    assert!(close(one.left_bar.down, 10.0 * 0.65 / 0.8));
    // Sheen 0→0.7 over 0.5-1.0 s, then out; TextSheen 0.25 s later, scaling from 0.25.
    assert!(close(one.sheen.alpha, 0.7));
    assert!(close(one.text_sheen.alpha, 0.35));
    assert!(close(one.text_sheen.scale_x, 1.0));
    assert!(close(one.close_button, 0.25 / 0.75));

    // From 1.75 s the frame stands still: the same view every frame, glows gone.
    let still = view_at(1.75);
    assert_eq!(still, view_at(2.0));
    assert_eq!(still, view_at(25.0));
    for glow in [
        still.sheen,
        still.text_sheen,
        still.top_bar,
        still.left_bar,
        still.right_bar,
    ] {
        assert_eq!(glow.alpha, 0.0);
    }
    assert_eq!(
        (
            still.model,
            still.portrait,
            still.text_background,
            still.close_button
        ),
        (1.0, 1.0, 1.0, 1.0)
    );
}

#[test]
fn a_line_fades_out_over_a_second_when_its_duration_ends() {
    let mut head = playing("Stay off the roads.", 4.0, 3.9);
    assert!(!head.is_closing());
    head.advance(0.1);
    assert!(head.is_closing());
    assert_eq!(head.view(ExtraActionBars::default()).model, 1.0);
    head.advance(0.5);
    let fading = head.view(ExtraActionBars::default());
    for alpha in [
        fading.model,
        fading.portrait,
        fading.text_background,
        fading.name_alpha,
        fading.text_alpha,
        fading.close_button,
    ] {
        assert!(close(alpha, 0.5), "{alpha}");
    }
    head.advance(0.5);
    assert!(head.line().is_none());
    assert!(!head.view(ExtraActionBars::default()).shown);

    let mut closed = playing("Stay off the roads.", 30.0, 3.0);
    closed.close();
    closed.advance(1.0);
    assert!(closed.line().is_none(), "Close fades it out early");
    let mut gone = playing("Stay off the roads.", 30.0, 3.0);
    gone.close_immediately();
    assert_eq!(gone, TalkingHead::default());
}

#[test]
fn long_lines_shrink_from_16_to_no_less_than_12() {
    assert_eq!(view_at(2.0).text_size, 16.0);
    let long = "A horde of some 50 is gathering at Northshire Valley. It moves out on day 3 \
                at 20:00, along the Northshire road, the Westbrook road, the Westfall road, \
                the Sentinel Hill road, the Westfall south road and the Moonbrook road, and \
                reaches Moonbrook on day 4 at 04:00. Stay clear of its path.";
    let size = playing(long, 30.0, 2.0)
        .view(ExtraActionBars::default())
        .text_size;
    assert!((12.0..16.0).contains(&size), "{size}");
}

fn setup() {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
}

fn frame<'a>(registry: &'a FrameRegistry, name: &str) -> &'a Frame {
    registry
        .get(registry.get_by_name(name).expect(name))
        .expect(name)
}

fn px(value: Val) -> f32 {
    match value {
        Val::Px(px) => px,
        other => panic!("{other:?}"),
    }
}

fn fixed(dimension: Dimension) -> f32 {
    match dimension {
        Dimension::Fixed(size) => size,
        other => panic!("{other:?}"),
    }
}

/// A child's (left, top, width, height) inside its parent.
fn local_rect(registry: &FrameRegistry, name: &str) -> (f32, f32, f32, f32) {
    let f = frame(registry, name);
    (
        px(f.position.left),
        px(f.position.top),
        fixed(f.width),
        fixed(f.height),
    )
}

/// The bottom of a frame placed `left: 50%`, `bottom` on the 1920×1080 canvas, and its
/// horizontal centre offset.
fn bottom_centre(registry: &FrameRegistry, name: &str) -> (f32, f32) {
    let f = frame(registry, name);
    let Val::Percent(50.0) = f.position.left else {
        panic!("{name} is not centred");
    };
    (
        px(f.position.bottom),
        px(f.margin.left) + fixed(f.width) / 2.0,
    )
}

fn render(skin: ActiveSkin, view: TalkingHeadView) -> FrameRegistry {
    let mut shared = SharedContext::new();
    shared.insert(skin);
    shared.insert(view);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(talking_head_screen).sync(&shared, &mut registry);
    registry
}

/// The top of the main action bar (and bars 2 and 3) as the action bar screen draws them.
fn rendered_bars_top(skin: ActiveSkin, extra: ExtraActionBars) -> f32 {
    let mut shared = SharedContext::new();
    shared.insert(skin);
    shared.insert(MainActionBarState {
        extra_action_bars: extra,
        ..Default::default()
    });
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(main_action_bar_screen).sync(&shared, &mut registry);
    ["MainActionBar", "MultiBarBottomLeft", "MultiBarBottomRight"]
        .into_iter()
        .filter_map(|name| registry.get_by_name(name).and_then(|id| registry.get(id)))
        .map(|bar| px(bar.position.bottom) + fixed(bar.height))
        .fold(0.0, f32::max)
}

#[test]
fn the_frame_docks_15_px_above_the_shown_bottom_action_bars_in_both_skins() {
    setup();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        for extra in [
            ExtraActionBars::default(),
            ExtraActionBars {
                action_bar_2: Some(true),
                action_bar_3: Some(true),
                ..Default::default()
            },
        ] {
            let view = playing("Stay off the roads.", 30.0, 2.0).view(extra);
            let registry = render(skin, view);
            let root = frame(&registry, "TalkingHeadFrame");
            assert_eq!((fixed(root.width), fixed(root.height)), (570.0, 155.0));
            let (bottom, centre) = bottom_centre(&registry, "TalkingHeadFrame");
            assert_eq!(centre, 0.0);
            assert_eq!(
                bottom,
                rendered_bars_top(skin, extra) + 15.0,
                "{skin:?} {extra:?}"
            );
        }
    }
    // Retail's default layout: the 45 px main bar 45 px up, so 105.
    let registry = render(ActiveSkin::Modern, view_at(2.0));
    assert_eq!(bottom_centre(&registry, "TalkingHeadFrame").0, 105.0);
}

#[test]
fn the_frame_stacks_above_a_frame_docked_in_its_place_and_ignores_one_elsewhere() {
    setup();
    let at = |docked_below| {
        let view = TalkingHeadView {
            docked_below,
            ..view_at(2.0)
        };
        bottom_centre(&render(ActiveSkin::Modern, view), "TalkingHeadFrame").0
    };
    // The survival needs HUD bottom-centred above the bars: 15 px above its top.
    let needs = DockedFrame {
        left: -150.0,
        right: 150.0,
        bottom: 94.0,
        top: 170.0,
    };
    assert_eq!(at(Some(needs)), 185.0);
    // Moved aside, below the bars or above the frame, it is not in the way.
    for elsewhere in [
        DockedFrame {
            left: 300.0,
            right: 600.0,
            ..needs
        },
        DockedFrame {
            bottom: 0.0,
            top: 40.0,
            ..needs
        },
        DockedFrame {
            bottom: 400.0,
            top: 470.0,
            ..needs
        },
    ] {
        assert_eq!(at(Some(elsewhere)), 105.0, "{elsewhere:?}");
    }
    assert_eq!(at(None), 105.0);
}

#[test]
fn the_frame_lays_out_the_retail_regions() {
    setup();
    let registry = render(ActiveSkin::Forever, view_at(2.0));
    let root = frame(&registry, "TalkingHeadFrame");
    assert!(!root.hidden);
    assert_eq!(root.onclick.as_deref(), Some(FRAME_CLICK_ACTION));
    for (name, rect) in [
        ("TalkingHeadFrameTextBackground", (0.0, 0.0, 570.0, 155.0)),
        (
            "TalkingHeadFrameModelPortraitBg",
            (21.0, 21.0, 115.0, 115.0),
        ),
        (MODEL_FRAME, (21.0, 21.0, 115.0, 115.0)),
        ("TalkingHeadFramePortrait", (5.0, 6.0, 143.0, 143.0)),
        ("TalkingHeadFrameName", (150.0, 25.0, 378.0, 22.0)),
        ("TalkingHeadFrameText", (150.0, 50.0, 378.0, 93.0)),
        ("TalkingHeadFrameCloseButton", (534.0, 12.0, 24.0, 24.0)),
    ] {
        assert_eq!(local_rect(&registry, name), rect, "{name}");
    }
    let Some(WidgetData::FontString(name)) = &frame(&registry, "TalkingHeadFrameName").widget_data
    else {
        panic!("name");
    };
    assert_eq!(name.text, "Marshal Dughan");
    assert_eq!(name.color, [1.0, 0.82, 0.02, 1.0]);
    let Some(WidgetData::FontString(text)) = &frame(&registry, "TalkingHeadFrameText").widget_data
    else {
        panic!("text");
    };
    assert_eq!(text.text, "Stay off the roads.");
    assert_eq!(text.color, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(
        frame(&registry, "TalkingHeadFrameCloseButton")
            .onclick
            .as_deref(),
        Some(CLOSE_ACTION)
    );
    // The glows are gone once the fade-in ended.
    assert!(frame(&registry, "TalkingHeadFrameSheen").hidden);
    assert!(frame(&registry, "TalkingHeadFrameGlowTopBar").hidden);

    // Mid fade-in the top bar is 1.5 times its 81 px around the portrait's top centre.
    let registry = render(ActiveSkin::Forever, view_at(0.5));
    let (left, top, width, height) = local_rect(&registry, "TalkingHeadFrameGlowTopBar");
    assert!(close(width, 121.5) && close(height, 23.0));
    assert!(close(left + width / 2.0, 76.5) && close(top + height / 2.0, 17.0));

    let registry = render(
        ActiveSkin::Forever,
        TalkingHead::default().view(ExtraActionBars::default()),
    );
    assert!(frame(&registry, "TalkingHeadFrame").hidden);
    // Hidden, its text keeps the 16 font size: the projection refuses 0.
    let Some(WidgetData::FontString(text)) = &frame(&registry, "TalkingHeadFrameText").widget_data
    else {
        panic!("text");
    };
    assert_eq!(text.font_size, 16.0);
}

/// The source texture `name` draws.
fn drawn(registry: &FrameRegistry, name: &str) -> TextureSource {
    let Some(WidgetData::Texture(texture)) = &frame(registry, name).widget_data else {
        panic!("{name} is not a texture");
    };
    texture.source.clone()
}

#[test]
fn each_texture_kit_draws_its_retail_atlas_members_and_colours() {
    setup();
    // UiTextureAtlas 604 is FileDataID 1111217, copied from local CASC.
    let atlas = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/textures/1111217.blp");
    assert!(atlas.is_file(), "{}", atlas.display());
    for (kit, background, portrait, name_rgb, text_rgb) in [
        (
            TextureKit::Normal,
            "TalkingHeads-TextBackground",
            "TalkingHeads-Alliance-PortraitFrame",
            [1.0, 0.82, 0.02],
            [1.0, 1.0, 1.0],
        ),
        (
            TextureKit::Neutral,
            "TalkingHeads-Neutral-TextBackground",
            "TalkingHeads-Neutral-PortraitFrame",
            [0.33, 0.16, 0.02],
            [0.0, 0.0, 0.0],
        ),
        (
            TextureKit::Alliance,
            "TalkingHeads-Alliance-TextBackground",
            "TalkingHeads-Alliance-PortraitFrame",
            [0.02, 0.17, 0.33],
            [0.0, 0.0, 0.0],
        ),
        (
            TextureKit::Horde,
            "TalkingHeads-Horde-TextBackground",
            "TalkingHeads-Horde-PortraitFrame",
            [0.28, 0.02, 0.02],
            [0.0, 0.0, 0.0],
        ),
    ] {
        let mut head = playing("Stay off the roads.", 30.0, 2.0);
        head.play(TalkingHeadLine {
            texture_kit: kit,
            ..line("Stay off the roads.", 30.0)
        });
        head.advance(2.0);
        let registry = render(ActiveSkin::Forever, head.view(ExtraActionBars::default()));
        for (frame_name, member) in [
            ("TalkingHeadFrameTextBackground", background),
            ("TalkingHeadFramePortrait", portrait),
            ("TalkingHeadFrameModelPortraitBg", "TalkingHeads-PortraitBg"),
        ] {
            assert_eq!(
                drawn(&registry, frame_name),
                TextureSource::Atlas(member.into()),
                "{kit:?} {frame_name}"
            );
            let region = resolve_region(member, ActiveSkin::Forever).expect(member);
            assert_eq!(
                region.source,
                AtlasSource::FileDataId(1_111_217),
                "{member}"
            );
        }
        let Some(WidgetData::FontString(name)) =
            &frame(&registry, "TalkingHeadFrameName").widget_data
        else {
            panic!("name");
        };
        let Some(WidgetData::FontString(text)) =
            &frame(&registry, "TalkingHeadFrameText").widget_data
        else {
            panic!("text");
        };
        assert_eq!(name.color[..3], name_rgb, "{kit:?}");
        assert_eq!(text.color[..3], text_rgb, "{kit:?}");
    }
}
