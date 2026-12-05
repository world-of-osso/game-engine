//! CharacterFrame art: the inset and stats-pane backgrounds, the race backdrop behind the
//! model, the paperdoll inner border and the slot frames (CF.xml texture templates).

use ui_toolkit::atlas::{ActiveSkin, AtlasSource, resolve_region, thread_skin};
use ui_toolkit::rsx;
use ui_toolkit::widget_def::Element;

use super::{Column, FRAME_NAME, INSET, INSET_RIGHT, PaperDollButton, SLOT, STATS};
use crate::quest_art::DynName;
use crate::ui::screens::inworld_unit_frames_component::inworld_unit_frames_art::AtlasArt;

pub(super) const WHITE: &str = "1.0,1.0,1.0,1.0";
pub(super) const FULL: &str = "0,1,0,1";
const INSET_BG: u32 = 374_154; // Interface\FrameGeneral\UI-Background-Marble
pub(super) const WHITE_ICON_FRAME: u32 = 651_080; // Interface\Common\WhiteIconFrame
/// `Interface\CharacterFrame\Char-Paperdoll-Parts` and its tiled border strips.
const PAPERDOLL_PARTS: u32 = 410_248;
const PAPERDOLL_HORIZONTAL: u32 = 410_247;
const PAPERDOLL_VERTICAL: u32 = 410_249;

/// Resolve the authored name, then preserve the existing FDID/UV representation.
/// Sources and exact CSV rows: docs/specs/character-frame.md, Forever first slice.
pub(super) fn resolve_art(name: &str) -> AtlasArt {
    let region = resolve_region(name, thread_skin())
        .unwrap_or_else(|| panic!("CharacterFrame atlas missing: {name}"));
    let AtlasSource::FileDataId(fdid) = region.source else {
        panic!("CharacterFrame atlas is not a DB2 sheet: {name}");
    };
    let width = region.width / (region.right - region.left);
    let height = region.height / (region.bottom - region.top);
    AtlasArt {
        fdid,
        atlas: (width, height),
        rect: (
            region.left * width,
            region.right * width,
            region.top * height,
            region.bottom * height,
        ),
    }
}

/// `UI-Character-Info-<CLASS>-BG` by `ChrClasses` id; Evoker has no authored backdrop.
pub fn class_background(class_id: u8) -> Option<AtlasArt> {
    let class = match class_id {
        1 => "Warrior",
        2 => "Paladin",
        3 => "Hunter",
        4 => "Rogue",
        5 => "Priest",
        6 => "DeathKnight",
        7 => "Shaman",
        8 => "Mage",
        9 => "Warlock",
        10 => "Monk",
        11 => "Druid",
        12 => "DemonHunter",
        _ => return None,
    };
    Some(resolve_art(&format!("UI-Character-Info-{class}-BG")))
}

/// `Interface\DressUpFrame\DressUpBackground-<ChrRaces.ClientFileString>1`; the four
/// quarters are consecutive FileDataIDs (community listfile).
pub fn race_background(race_id: u8) -> Option<u32> {
    Some(match race_id {
        1 => 131_093,
        2 => 131_101,
        3 => 131_089,
        4 => 131_097,
        5 => 131_105,
        6 => 131_109,
        7 => 455_998,
        8 => 456_006,
        9 => 456_002,
        10 => 131_081,
        11 => 131_085,
        22 => 456_010,
        24..=26 => 603_300,
        27 => 1_821_879,
        28 => 1_776_814,
        29 => 1_776_826,
        30 => 1_776_818,
        31 => 2_763_598,
        32 => 2_734_964,
        34 => 2_054_328,
        35 => 3_185_304,
        36 => 2_055_420,
        37 => 3_185_300,
        52 | 70 => 4_709_136,
        _ => return None,
    })
}

/// `SetPaperDollBackground`'s per-race `BackgroundOverlay` alpha (PDF.lua:2648-2662).
pub fn race_overlay_alpha(race_id: u8) -> f32 {
    match race_id {
        10 => 0.8,
        2 | 4 | 8 | 9 => 0.6,
        5 => 0.3,
        22 => 0.5,
        _ => 0.7,
    }
}

pub(super) fn texture(
    name: String,
    fdid: u32,
    rect: (f32, f32, f32, f32),
    coords: &str,
    color: &str,
) -> Element {
    let (x, y, width, height) = rect;
    rsx! {
        texture {
            name: {DynName(name)},
            width,
            height,
            texture_fdid: fdid,
            tex_coords: coords,
            vertex_color: color,
            pos_type: "absolute",
            left: x,
            top: y,
        }
    }
}

pub(super) fn atlas(
    name: String,
    art: &AtlasArt,
    rect: (f32, f32, f32, f32),
    color: &str,
) -> Element {
    texture(name, art.fdid, rect, &art.tex_coords(1.0), color)
}

/// `Inset.Background` `character-panel-background`; `InsetRight` (InsetFrameTemplate)
/// with the class background of the stats pane.
pub(super) fn inset_backgrounds(class_id: u8) -> Element {
    if thread_skin() == ActiveSkin::Forever {
        return forever_pane_backgrounds(class_id);
    }
    let (left, top, right, bottom) = INSET;
    let mut children = atlas(
        format!("{FRAME_NAME}Background"),
        &resolve_art("character-panel-background"),
        (left, top, right - left, bottom - top),
        WHITE,
    );
    let (left, top, right, bottom) = INSET_RIGHT;
    children.extend(texture(
        format!("{FRAME_NAME}InsetRightBg"),
        INSET_BG,
        (left, top, right - left, bottom - top),
        FULL,
        WHITE,
    ));
    if let Some(art) = class_background(class_id) {
        let (w, h) = art.size();
        children.extend(atlas(
            "CharacterStatsPaneClassBackground".into(),
            &art,
            (STATS.0, STATS.1, w, h),
            WHITE,
        ));
    }
    children
}

/// Camelot `LeftPaneHost` (398 wide, TOPLEFT 0,-20 to the bottom) with its
/// `UI-Character-Info-General-BG` (CharacterFrame.xml:407-422).
const FOREVER_LEFT_PANE: (f32, f32, f32, f32) = (0.0, 20.0, 398.0, 464.0);
/// Camelot `TopBackgroundStripHost`: tiled rock art spans the left pane's first 36px.
const FOREVER_TOP_BACKGROUND_STRIP_HEIGHT: f32 = 36.0;
pub(super) const FOREVER_TOP_BACKGROUND_STRIP: (f32, f32, f32, f32) = (
    FOREVER_LEFT_PANE.0,
    FOREVER_LEFT_PANE.1,
    FOREVER_LEFT_PANE.2,
    FOREVER_TOP_BACKGROUND_STRIP_HEIGHT,
);
const FOREVER_LEVEL_INFO_WIDTH: f32 = 220.0;
const FOREVER_LEVEL_INFO_HEIGHT: f32 = 20.0;
/// XML y=-2 moves two pixels down in top-left frame coordinates.
const FOREVER_LEVEL_INFO_Y_OFFSET: f32 = 2.0;
pub(super) const FOREVER_LEVEL_INFO: (f32, f32, f32, f32) = (
    FOREVER_TOP_BACKGROUND_STRIP.0
        + (FOREVER_TOP_BACKGROUND_STRIP.2 - FOREVER_LEVEL_INFO_WIDTH) / 2.0,
    FOREVER_TOP_BACKGROUND_STRIP.1
        + (FOREVER_TOP_BACKGROUND_STRIP.3 - FOREVER_LEVEL_INFO_HEIGHT) / 2.0
        + FOREVER_LEVEL_INFO_Y_OFFSET,
    FOREVER_LEVEL_INFO_WIDTH,
    FOREVER_LEVEL_INFO_HEIGHT,
);
pub(super) const FOREVER_LEVEL_FONT_SIZE: f32 = 14.0;
const FOREVER_TOP_BACKGROUND_STRIP_FRAME_LEVEL: f32 = 50.0;
pub(super) const FOREVER_LEVEL_INFO_FRAME_LEVEL: f32 = 520.0;
const FOREVER_RACE_BACKDROP_RIGHT_WIDTH: f32 = 80.0;
const FOREVER_RACE_BACKDROP_BOTTOM_HEIGHT: f32 = 130.0;
const FOREVER_RACE_BACKDROP_TOP_BOTTOM_INSET: f32 = 129.0;
const FOREVER_RACE_BACKDROP_QUARTER_OVERLAP: f32 = 1.0;
/// Camelot `CharacterModelScene` starts at the top strip's bottom (:609-612).
pub(super) const FOREVER_MODEL: (f32, f32, f32, f32) = (
    FOREVER_LEFT_PANE.0,
    FOREVER_TOP_BACKGROUND_STRIP.1 + FOREVER_TOP_BACKGROUND_STRIP.3,
    FOREVER_LEFT_PANE.2,
    FOREVER_LEFT_PANE.1 + FOREVER_LEFT_PANE.3
        - FOREVER_TOP_BACKGROUND_STRIP.1
        - FOREVER_TOP_BACKGROUND_STRIP.3,
);
/// Camelot `Interface\\FrameGeneral\\UI-Background-Rock` top-strip texture.
const FOREVER_TOP_BACKGROUND_ROCK: u32 = 374_155;
/// Camelot `RightPaneHost`, 233 wide beside the left pane down to its bottom (:424-430).
const FOREVER_RIGHT_PANE: (f32, f32, f32, f32) = (398.0, 20.0, 233.0, 464.0);
/// The `common-framedivider` along the right pane's left edge (:441-454).
const FOREVER_DIVIDER: (f32, f32, f32, f32) = (392.0, 21.0, 11.0, 463.0);

/// Camelot PaperDollFrame.xml:556-590: a tiled rock strip and its repeated inner-top edge.
pub(super) fn top_background_strip() -> Element {
    if thread_skin() != ActiveSkin::Forever {
        return Element::default();
    }

    let (left, top, width, height) = FOREVER_TOP_BACKGROUND_STRIP;
    let mut children = build_top_background_rock(width, height);
    children.extend(build_top_background_bottom_edge(width, height));
    rsx! {
        r#frame {
            name: "CharacterFrameTopBackgroundStripHost",
            width,
            height,
            frame_level: FOREVER_TOP_BACKGROUND_STRIP_FRAME_LEVEL,
            pos_type: "absolute",
            left,
            top,
            {children}
        }
    }
}

fn build_top_background_rock(width: f32, height: f32) -> Element {
    rsx! {
        texture {
            name: "CharacterFrameTopBackgroundStrip",
            width,
            height,
            texture_fdid: FOREVER_TOP_BACKGROUND_ROCK,
            horiz_tile: true,
            vert_tile: true,
            vertex_color: WHITE,
            draw_layer: "ARTWORK",
            pos_type: "absolute",
            left: 0.0,
            top: 0.0,
        }
    }
}

fn build_top_background_bottom_edge(width: f32, height: f32) -> Element {
    let edge = resolve_art("_UI-Frame-InnerTopTile");
    let edge_height = edge.size().1;
    let edge_coords = edge.tex_coords(1.0);
    rsx! {
        texture {
            name: "CharacterFrameTopBackgroundStripBottomEdge",
            width,
            height: edge_height,
            texture_fdid: {edge.fdid},
            tex_coords: {edge_coords.as_str()},
            horiz_tile: true,
            vertex_color: WHITE,
            draw_layer: "ARTWORK",
            pos_type: "absolute",
            left: 0.0,
            top: {height - edge_height},
        }
    }
}

/// Camelot CharacterFrame.xml:408-454. The stats class art is the `ClassBackground` of
/// `CharacterStatsPaneScrollBox`, whose top is the stone cap's bottom (20 + 85), at
/// TOPLEFT (0, 5) of it (:463-475).
fn forever_pane_backgrounds(class_id: u8) -> Element {
    let (_, top, _, _) = FOREVER_RIGHT_PANE;
    let mut children = Element::default();
    for (node, name, rect) in [
        (
            "CharacterFrameBackground",
            "UI-Character-Info-General-BG",
            FOREVER_LEFT_PANE,
        ),
        (
            "CharacterFrameInsetRightBg",
            "UI-Character-Info-Stat-BG",
            (398.0, top, 233.0, 383.0),
        ),
        (
            "CharacterFrameStoneBg",
            "UI-Character-Info-Stat-StoneBG",
            (398.0, top, 233.0, 85.0),
        ),
        (
            "CharacterFrameDivider",
            "common-framedivider",
            FOREVER_DIVIDER,
        ),
    ] {
        children.extend(atlas(node.into(), &resolve_art(name), rect, WHITE));
    }
    if let Some(art) = class_background(class_id) {
        let (w, h) = art.size();
        children.extend(atlas(
            "CharacterStatsPaneClassBackground".into(),
            &art,
            (398.0, top + 85.0 - 5.0, w, h),
            WHITE,
        ));
    }
    children
}

/// Forever's `InsetRight` uses the shared `InsetFrameTemplate`; Modern keeps its captured tree.
pub(super) fn inset_right_border() -> Element {
    if thread_skin() == ActiveSkin::Modern {
        return Element::default();
    }
    crate::auction_house_frame_component::inset_border(
        "CharacterFrameInsetRightBorder",
        FOREVER_RIGHT_PANE,
    )
}

/// Forever's panes off the paper doll. Camelot keeps the frame 631 wide on every tab
/// (`UpdateSize` takes only the right-pane collapse setting, Camelot/CharacterFrame.lua:
/// 260-263) and keeps `RightPaneHost` shown (`RefreshRightPane`, :306-309) for the tab's
/// side pane (ReputationFrame.xml:251 `ReputationDetailFrame`). The stone cap hides
/// (`UpdateRightPaneHeader`, :370-372) and the stats pane with its class art
/// (`PaperDollFrame_OnHide` -> `Collapse`, PaperDollFrame.lua:1528, CharacterFrame.lua:
/// 798-805). The class art is what covers the right pane below the 383-tall `Stat-BG` on
/// the paper doll, so here `Stat-BG` fills the whole right pane: the window keeps no gap.
pub(super) fn forever_side_pane_backgrounds() -> Element {
    let mut children = atlas(
        "CharacterFrameBackground".into(),
        &resolve_art("UI-Character-Info-General-BG"),
        FOREVER_LEFT_PANE,
        WHITE,
    );
    children.extend(atlas(
        "CharacterFrameInsetRightBg".into(),
        &resolve_art("UI-Character-Info-Stat-BG"),
        FOREVER_RIGHT_PANE,
        WHITE,
    ));
    children.extend(atlas(
        "CharacterFrameDivider".into(),
        &resolve_art("common-framedivider"),
        FOREVER_DIVIDER,
        WHITE,
    ));
    children
}

pub(super) const MODEL_BACKGROUND_NAMES: [&str; 4] = [
    "CharacterModelFrameBackgroundTopLeft",
    "CharacterModelFrameBackgroundTopRight",
    "CharacterModelFrameBackgroundBotLeft",
    "CharacterModelFrameBackgroundBotRight",
];

/// The race backdrop quarters and their black `BackgroundOverlay` (PDF.xml:626-664).
pub(super) fn race_backdrop(race_id: u8) -> Element {
    let Some(first) = race_background(race_id) else {
        return Element::default();
    };
    let (x, y, ..) = super::read_character_layout().model;
    // (size, offset, tex coords) of TopLeft, TopRight, BotLeft, BotRight.
    let quarters = [
        (
            (212.0, 245.0),
            (0.0, 0.0),
            "0.171875,1,0.0392156862745098,1",
        ),
        (
            (19.0, 245.0),
            (212.0, 0.0),
            "0,0.296875,0.0392156862745098,1",
        ),
        ((212.0, 128.0), (0.0, 245.0), "0.171875,1,0,1"),
        ((19.0, 128.0), (212.0, 245.0), "0,0.296875,0,1"),
    ];
    if thread_skin() == ActiveSkin::Forever {
        return forever_race_backdrop(first);
    }
    let mut children: Element = quarters
        .into_iter()
        .zip(MODEL_BACKGROUND_NAMES)
        .zip(first..)
        .flat_map(|((((w, h), (dx, dy), coords), name), fdid)| {
            texture(name.into(), fdid, (x + dx, y + dy, w, h), coords, WHITE)
        })
        .collect();
    // TopLeft to BotRight, its bottom 52 up.
    let overlay = format!("0.0,0.0,0.0,{}", race_overlay_alpha(race_id));
    children.extend(rsx! {
        r#frame {
            name: "CharacterModelFrameBackgroundOverlay",
            width: 231.0,
            height: {245.0 + 128.0 - 52.0},
            background_color: {overlay.as_str()},
            pos_type: "absolute",
            left: x,
            top: y,
        }
    });
    children
}

/// Camelot PaperDollFrame.xml:613-647: quarters overlap by one pixel at their seams.
fn forever_race_backdrop(first: u32) -> Element {
    let model = super::read_character_layout().model;
    let mut children: Element = forever_race_backdrop_quarters(model)
        .into_iter()
        .zip(MODEL_BACKGROUND_NAMES)
        .zip(first..)
        .flat_map(|(((rect, coords), name), fdid)| texture(name.into(), fdid, rect, coords, WHITE))
        .collect();
    children.extend(atlas(
        "CharacterModelFrameBackgroundOverlay".into(),
        &resolve_art("UI-Character-Info-RaceBG-Overlay"),
        model,
        WHITE,
    ));
    children
}

type BackdropQuarter = ((f32, f32, f32, f32), &'static str);

fn forever_race_backdrop_quarters(
    (left, top, width, height): (f32, f32, f32, f32),
) -> [BackdropQuarter; 4] {
    let right_x = width - FOREVER_RACE_BACKDROP_RIGHT_WIDTH;
    let left_width = right_x + FOREVER_RACE_BACKDROP_QUARTER_OVERLAP;
    let top_height = height - FOREVER_RACE_BACKDROP_TOP_BOTTOM_INSET;
    let bottom_top = top + height - FOREVER_RACE_BACKDROP_BOTTOM_HEIGHT;
    [
        (
            (left, top, left_width, top_height),
            "0.171875,1,0.0392156862745098,1",
        ),
        (
            (
                left + right_x,
                top,
                FOREVER_RACE_BACKDROP_RIGHT_WIDTH,
                top_height,
            ),
            "0,0.296875,0.0392156862745098,1",
        ),
        (
            (
                left,
                bottom_top,
                left_width,
                FOREVER_RACE_BACKDROP_BOTTOM_HEIGHT,
            ),
            "0.171875,1,0,0.62",
        ),
        (
            (
                left + right_x,
                bottom_top,
                FOREVER_RACE_BACKDROP_RIGHT_WIDTH,
                FOREVER_RACE_BACKDROP_BOTTOM_HEIGHT,
            ),
            "0,0.296875,0,0.62",
        ),
    ]
}

/// `PaperDollInnerBorder*` corners (`Char-Corner-*`, relative to the Inset).
fn inner_corners() -> [(&'static str, (f32, f32), &'static str); 4] {
    let (left, top, right, bottom) = INSET;
    let (x_left, x_right) = (left + 46.0, right - 47.0 - 7.0);
    let (y_top, y_bottom) = (top + 4.0, bottom - 31.0 - 7.0);
    [
        (
            "TopLeft",
            (x_left, y_top),
            "0.40625,0.43359375,0.8046875,0.859375",
        ),
        (
            "TopRight",
            (x_right, y_top),
            "0.40625,0.43359375,0.734375,0.7890625",
        ),
        (
            "BottomLeft",
            (x_left, y_bottom),
            "0.40625,0.43359375,0.6640625,0.71875",
        ),
        (
            "BottomRight",
            (x_right, y_bottom),
            "0.40625,0.43359375,0.59375,0.6484375",
        ),
    ]
}

/// The paperdoll inner border: corners, the tiled edges between them and `Bottom2` 27
/// above the Inset bottom (PDF.xml:667-716).
pub(super) fn inner_border() -> Element {
    if thread_skin() == ActiveSkin::Forever {
        return Element::default();
    }
    let corners = inner_corners();
    let mut children: Element = corners
        .iter()
        .flat_map(|(name, (x, y), coords)| {
            let name = format!("PaperDollInnerBorder{name}");
            texture(name, PAPERDOLL_PARTS, (*x, *y, 7.0, 7.0), coords, WHITE)
        })
        .collect();
    let (tl, tr, bl) = (corners[0].1, corners[1].1, corners[2].1);
    let (side_h, top_w) = (bl.1 - tl.1 - 7.0, tr.0 - tl.0 - 7.0);
    let (left, _, right, bottom) = INSET;
    let edges = [
        (
            "Left",
            PAPERDOLL_VERTICAL,
            (tl.0 - 1.0, tl.1 + 7.0, 5.0, side_h),
            "0.0625,0.375,0,1",
        ),
        (
            "Right",
            PAPERDOLL_VERTICAL,
            (tr.0 + 3.0, tr.1 + 7.0, 5.0, side_h),
            "0.5,0.8125,0,1",
        ),
        (
            "Top",
            PAPERDOLL_HORIZONTAL,
            (tl.0 + 7.0, tl.1 - 1.0, top_w, 5.0),
            "0,1,0.5,0.8125",
        ),
        (
            "Bottom",
            PAPERDOLL_HORIZONTAL,
            (tl.0 + 7.0, bl.1 + 3.0, top_w, 5.0),
            "0,1,0.0625,0.375",
        ),
        (
            "Bottom2",
            PAPERDOLL_HORIZONTAL,
            (left, bottom - 32.0, right - left, 5.0),
            "0,1,0.0625,0.375",
        ),
    ];
    for (name, fdid, rect, coords) in edges {
        children.extend(texture(
            format!("PaperDollInnerBorder{name}"),
            fdid,
            rect,
            coords,
            WHITE,
        ));
    }
    children
}

/// `Char-LeftSlot` 49×44 TOPLEFT -4, `Char-RightSlot` 50×44 TOPRIGHT +4, `Char-BottomSlot`
/// 42×53 TOPLEFT -4,+8, plus the weapon pair's outer caps `Char-Slot-Bottom-Left/Right`.
pub(super) fn slot_frame_art(button: &PaperDollButton) -> Element {
    let name = button.name;
    if thread_skin() == ActiveSkin::Forever {
        // Camelot PaperDollFrame.xml:67-70: GearSlot centered on the 37px button.
        let art = resolve_art("UI-Character-Info-GearSlot");
        let (w, h) = art.size();
        return atlas(
            format!("{name}Frame"),
            &art,
            ((SLOT - w) / 2.0, (SLOT - h) / 2.0, w, h),
            WHITE,
        );
    }
    let (rect, coords) = match button.column {
        Column::Left => (
            (-4.0, 0.0, 49.0, 44.0),
            "0.20703125,0.3984375,0.59375,0.9375",
        ),
        Column::Right => (
            (SLOT + 4.0 - 50.0, 0.0, 50.0, 44.0),
            "0.00390625,0.19921875,0.59375,0.9375",
        ),
        Column::Bottom => (
            (-4.0, -8.0, 42.0, 53.0),
            "0.671875,0.8359375,0.0078125,0.421875",
        ),
    };
    let mut children = texture(format!("{name}Frame"), PAPERDOLL_PARTS, rect, coords, WHITE);
    let cap = match (button.column, button.row) {
        (Column::Bottom, 0) => Some((
            (-10.0, -8.0, 6.0, 54.0),
            "0.70703125,0.73046875,0.4375,0.859375",
        )),
        (Column::Bottom, _) => Some((
            (38.0, -8.0, 7.0, 54.0),
            "0.671875,0.69921875,0.4375,0.859375",
        )),
        _ => None,
    };
    if let Some((rect, coords)) = cap {
        children.extend(texture(
            format!("{name}FrameCap"),
            PAPERDOLL_PARTS,
            rect,
            coords,
            WHITE,
        ));
    }
    children
}
