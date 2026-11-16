//! Retail `ReputationFrame`, the CharacterFrame subframe of `CharacterFrameTab2`
//! (Blizzard_UIPanels_Game/Mainline/ReputationFrame.xml / .lua cited as RF.xml / RF.lua;
//! the Forever skin follows Camelot/ReputationFrame.xml / .lua, CRF.xml / CRF.lua): one
//! `ReputationEntryTemplate` per faction the server reports, in its order, with the
//! faction name and a `ReputationBarTemplate` showing the standing label over the progress
//! through the current standing. The server sends no faction headers, so every entry is
//! a top-level row, clipped and scrolled through the ScrollBox.

use shared::protocol_snapshots::ReputationEntrySnapshot;
use shared::reputation::{Standing, standing_for_value, tier_progress};
use ui_toolkit::atlas::{ActiveSkin, thread_skin};
use ui_toolkit::rsx;
use ui_toolkit::widget_def::Element;

use super::art::{WHITE, atlas, resolve_art, texture};
use super::{FRAME_H, text};
use crate::icon_mask::{IconMask, masked};
use crate::quest_art::{DynName, HIGHLIGHT_FONT_COLOR};

/// `characterFrameDisplayInfo.ReputationFrame` (Mainline/CharacterFrame.lua:11-15):
/// title `REPUTATION` in `NORMAL_FONT_COLOR`, width 400. Camelot keeps the frame size
/// (Camelot/CharacterFrame.lua:260-263).
pub const TITLE: &str = "Reputation";
const MODERN_W: f32 = 400.0;

/// `FACTION_STANDING_LABEL1`..`8` (GlobalStrings), by `Standing` order.
const STANDING_LABELS: [&str; 8] = [
    "Hated",
    "Hostile",
    "Unfriendly",
    "Neutral",
    "Friendly",
    "Honored",
    "Revered",
    "Exalted",
];
/// `FACTION_BAR_COLORS` (SharedColorConstants.lua:3-13): `FACTION_RED_COLOR` twice,
/// `FACTION_ORANGE_COLOR`, `FACTION_YELLOW_COLOR`, then `FACTION_GREEN_COLOR`.
const FACTION_BAR_COLORS: [&str; 8] = [
    "0.8,0.13,0.13,1.0",
    "0.8,0.13,0.13,1.0",
    "0.93,0.53,0.13,1.0",
    "0.8,0.73,0.13,1.0",
    "0.13,0.8,0.13,1.0",
    "0.13,0.8,0.13,1.0",
    "0.13,0.8,0.13,1.0",
    "0.13,0.8,0.13,1.0",
];

/// `Interface\PaperDollInfoFrame\UI-Character-ReputationBar` (RF.xml:89-102).
const REPUTATION_BAR_FRAME: u32 = 136_567;
/// `Interface\PaperDollInfoFrame\UI-Character-Skills-Bar`, the bar texture (RF.xml:124).
const SKILLS_BAR: u32 = 136_570;

/// One faction entry as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct ReputationRow {
    pub faction_id: u32,
    pub name: String,
    /// Faction.db2 Description_lang, when available locally.
    pub description: String,
    /// The player's DB2 reputation flags allow changing war; wire support is separate.
    pub allows_at_war: bool,
    /// `FACTION_STANDING_LABEL<reaction>`, the bar text.
    pub standing: &'static str,
    /// `FACTION_BAR_COLORS[reaction]`.
    pub color: &'static str,
    /// Bar fill: progress through the current standing (`NormalizeBarValues`).
    pub fill: f32,
}

/// `InitializeBarForStandardReputation` (RF.lua:482-503) per reported faction: the
/// standing of its value, the progress from that standing's threshold to the next, and a
/// full bar at the capped `MAX_REPUTATION_REACTION` (Exalted).
pub fn reputation_rows(entries: &[ReputationEntrySnapshot]) -> Vec<ReputationRow> {
    entries
        .iter()
        .map(|entry| {
            let standing = standing_for_value(entry.value);
            let reaction = standing as usize;
            let fill = if standing == Standing::Exalted {
                1.0
            } else {
                let (current, size) = tier_progress(entry.value);
                current as f32 / size as f32
            };
            ReputationRow {
                faction_id: entry.faction_id,
                name: entry.faction_name.clone(),
                description: String::new(),
                allows_at_war: false,
                standing: STANDING_LABELS[reaction],
                color: FACTION_BAR_COLORS[reaction],
                fill,
            }
        })
        .collect()
}

/// The CharacterFrame size while the ReputationFrame shows.
pub(super) fn frame_size(paperdoll: (f32, f32)) -> (f32, f32) {
    match thread_skin() {
        ActiveSkin::Modern => (MODERN_W, FRAME_H),
        ActiveSkin::Forever => paperdoll,
    }
}

/// The scroll box content rect `(left, top, right, bottom)` inside its padding of 10
/// (RF.lua:67-69, CRF.lua:70-72), the entry height and the bar size.
pub(super) struct ListLayout {
    pub rect: (f32, f32, f32, f32),
    pub entry_h: f32,
    pub bar: (f32, f32),
}

pub(super) fn list_layout() -> ListLayout {
    match thread_skin() {
        // ScrollBox Inset +4,-4 / -22,+2 (RF.xml:256-261); the Inset TOPLEFT 4,-60 and,
        // off the paper doll, BOTTOMRIGHT -6,4 (CharacterFrame.lua:123-141); entry 22
        // (RF.xml:129-130), bar 99×13 (RF.xml:76-77).
        ActiveSkin::Modern => ListLayout {
            rect: (
                4.0 + 4.0 + 10.0,
                60.0 + 4.0 + 10.0,
                MODERN_W - 6.0 - 22.0 - 10.0,
                FRAME_H - 4.0 - 2.0 - 10.0,
            ),
            entry_h: 22.0,
            bar: (99.0, 13.0),
        },
        // ScrollBox on the 398-wide LeftPaneHost (TOPLEFT 0,-20) +10,-40 / -25,+15
        // (CRF.xml:205-209); entry 30 (CRF.xml:79), bar 160×29 (CRF.xml:56-57).
        ActiveSkin::Forever => ListLayout {
            rect: (
                10.0 + 10.0,
                20.0 + 40.0 + 10.0,
                398.0 - 25.0 - 10.0,
                484.0 - 15.0 - 10.0,
            ),
            entry_h: 30.0,
            bar: (160.0, 29.0),
        },
    }
}

/// `elementSpacing` (RF.lua:68, CRF.lua:71).
pub(super) const ENTRY_SPACING: f32 = 3.0;
/// `ColoredProgressBarTemplate.FillArea` is inset by 6px on both sides (Camelot XML:8-12).
const FOREVER_FILL_INSET: f32 = 6.0;
/// `common-stat-bar-BG` `UiTextureAtlasElementSliceData` (Forever 1.60.1 row 378, element
/// 35755): unscaled 29px left and 14px right caps around a stretched centre, so the 67px
/// art's border keeps its 5px inner edge, just outside `FillArea`, at any bar width.
const FOREVER_BAR_CAPS: (f32, f32) = (29.0, 14.0);
/// A top-level entry's indent (`SetElementIndentCalculator`, RF.lua:34-46).
pub(super) const ENTRY_INDENT: f32 = 2.0;

/// The pane behind the list: Modern's Inset `character-panel-background` widened to the
/// frame (CharacterFrame.lua:136-139); Forever keeps its full-width panes without the
/// paper doll's stone cap and stats pane.
pub(super) fn backgrounds() -> Element {
    if thread_skin() == ActiveSkin::Forever {
        return super::art::forever_side_pane_backgrounds();
    }
    atlas(
        "CharacterFrameBackground".into(),
        &resolve_art("character-panel-background"),
        (4.0, 60.0, MODERN_W - 6.0 - 4.0, FRAME_H - 4.0 - 60.0),
        WHITE,
    )
}

/// RF.xml:256-267 / CRF.xml:205-248, with RF.lua:67-69 / CRF.lua:70-72 padding.
pub const REPUTATION_SCROLL: &str = "ReputationScrollBox";
/// ScrollBoxListView.lua:637-661: first entry extent plus spacing. Wheel doubles it
/// (ScrollController.lua:77-81,152-154); steppers use one (ScrollBar.lua:117-119).
pub fn reputation_pan_extent() -> usize {
    (list_layout().entry_h + ENTRY_SPACING) as usize
}

pub fn reputation_row_action(faction_id: u32) -> String {
    format!("reputation_faction:{faction_id}")
}

/// Rows intersecting the ScrollBox survive; its scroll-list projection clips their edges
/// (Blizzard_SharedXML/Shared/Scroll/ScrollBox.xml:20). Pixel offset preserves partial rows.
pub(super) fn entries(rows: &[ReputationRow], offset: usize) -> Element {
    use crate::minimal_scroll_bar::{
        BAR_W, MinimalScrollBar, Unscrollable, pixel_geometry, scroll_list_attr,
    };
    let layout = list_layout();
    let (left, top, right, bottom) = layout.rect;
    let (box_w, box_h) = (right - left + 20.0, bottom - top + 20.0);
    let content_h = 20.0
        + rows.len() as f32 * layout.entry_h
        + rows.len().saturating_sub(1) as f32 * ENTRY_SPACING;
    let geometry = pixel_geometry(box_h, content_h, box_h - 6.0);
    let offset = geometry.clamp(offset);
    let config = scroll_list_attr(&geometry);
    let bar = MinimalScrollBar {
        list: REPUTATION_SCROLL,
        left: box_w + 5.0,
        top: 2.0,
        height: box_h - 6.0,
        geometry,
        offset,
        unscrollable: Unscrollable::HideThumb,
    };
    let x = 10.0 + ENTRY_INDENT;
    let width = box_w - 10.0 - x;
    let mut children = Element::default();
    for (index, row) in rows.iter().enumerate() {
        let y = 10.0 + index as f32 * (layout.entry_h + ENTRY_SPACING) - offset as f32;
        if y + layout.entry_h <= 0.0 || y >= box_h {
            continue;
        }
        let name = format!("ReputationEntry{}", index + 1);
        let action = reputation_row_action(row.faction_id);
        children.extend(rsx! {
            r#frame {
                name: {DynName(name.clone())},
                width, height: {layout.entry_h}, mouse_enabled: true, onclick: {action},
                pos_type: "absolute", left: x, top: y,
            }
        });
        let (bar_w, bar_h) = layout.bar;
        // Bar RIGHT -3; Name from the hidden 23-wide `AccountWideIcon` (LEFT 2) to 10
        // left of the bar, `GameFontHighlight` (RF.xml:136-140,213-229,236-244).
        let bar = (x + width - 3.0 - bar_w, y + (layout.entry_h - bar_h) / 2.0);
        children.extend(text(
            format!("{name}Name"),
            &row.name,
            (
                x + 2.0 + 23.0,
                y + (layout.entry_h - 15.0) / 2.0,
                bar.0 - 10.0 - (x + 25.0),
                15.0,
            ),
            (12.0, HIGHLIGHT_FONT_COLOR),
            "LEFT",
        ));
        children.extend(reputation_bar(&name, row, (bar.0, bar.1, bar_w, bar_h)));
    }
    rsx! {
        r#frame {
            name: {DynName(REPUTATION_SCROLL.into())},
            width: {box_w + 5.0 + BAR_W}, height: box_h,
            mouse_enabled: true, scroll_list: {config},
            pos_type: "absolute", left: {left - 10.0}, top: {top - 10.0},
            {children}
            {bar.element()}
        }
    }
}

/// `ReputationBarTemplate`: Modern's black `Background`, the `UI-Character-Skills-Bar`
/// StatusBar revealed to the fill in the standing colour, the `UI-Character-ReputationBar`
/// frame halves and the `GameFontHighlightSmall` standing text (RF.xml:76-127); Forever's
/// `ColoredProgressBarTemplate` `common-stat-bar-BG`, the 15-tall `common-stat-bar-white`
/// fill and `GameFontHighlight` text (Camelot ColoredProgressBar.xml:3-33).
pub(super) fn reputation_bar(
    entry: &str,
    row: &ReputationRow,
    rect: (f32, f32, f32, f32),
) -> Element {
    progress_bar(
        &format!("{entry}ReputationBar"),
        row.standing,
        BarFill {
            fraction: row.fill,
            color: row.color,
            forever_atlas: "common-stat-bar-white",
        },
        rect,
    )
}

/// How a bar fills: Modern's `UI-Character-Skills-Bar` and Forever's
/// `ColoredProgressBarTemplate` fill atlas (`SetFillTextureByColorType`), tinted `color`.
pub(super) struct BarFill<'a> {
    pub fraction: f32,
    pub color: &'a str,
    pub forever_atlas: &'static str,
}

/// The `ReputationBarTemplate` / `ColoredProgressBarTemplate` art of [`reputation_bar`]
/// with any text and fill.
pub(super) fn progress_bar(
    name: &str,
    bar_text: &str,
    fill: BarFill,
    rect: (f32, f32, f32, f32),
) -> Element {
    let (x, y, width, height) = rect;
    let fill_w = width * fill.fraction;
    let (mut children, font_size) = match thread_skin() {
        ActiveSkin::Modern => {
            // `Background` `BLACK_FONT_COLOR` setAllPoints (RF.xml:78-82).
            let mut children = rsx! {
                r#frame {
                    name: {DynName(format!("{name}Background"))},
                    width,
                    height,
                    background_color: "0.0,0.0,0.0,1.0",
                    pos_type: "absolute",
                    left: x,
                    top: y,
                }
            };
            children.extend(texture(
                format!("{name}Fill"),
                SKILLS_BAR,
                (x, y, fill_w, height),
                &format!("0,{},0,1", fill.fraction),
                fill.color,
            ));
            children.extend(texture(
                format!("{name}LeftTexture"),
                REPUTATION_BAR_FRAME,
                (x, y - 1.0, 60.0, 15.0),
                "0.765625,1,0.046875,0.28125",
                WHITE,
            ));
            children.extend(texture(
                format!("{name}RightTexture"),
                REPUTATION_BAR_FRAME,
                (x + 60.0, y - 1.0, 39.0, 15.0),
                "0.0,0.15234375,0.390625,0.625",
                WHITE,
            ));
            (children, 10.0)
        }
        ActiveSkin::Forever => (forever_bar(name, &fill, rect), 12.0),
    };
    children.extend(text(
        format!("{name}BarText"),
        bar_text,
        rect,
        (font_size, HIGHLIGHT_FONT_COLOR),
        "CENTER",
    ));
    children
}

/// `ColoredProgressBarTemplate` `{name}`: its `common-stat-bar-BG`, and the Fill at the
/// `FillArea` inset, clipped by the bar's `common-stat-bar-Mask` (ColoredProgressBar.xml:3-33).
fn forever_bar(name: &str, fill: &BarFill, (x, y, width, height): (f32, f32, f32, f32)) -> Element {
    let mut art = forever_bar_background(&format!("{name}Background"), (0.0, 0.0, width, height));
    let fill_art = resolve_art(fill.forever_atlas);
    let fill_width = (width - 2.0 * FOREVER_FILL_INSET) * fill.fraction;
    art.extend(masked(
        texture(
            format!("{name}Fill"),
            fill_art.fdid,
            (FOREVER_FILL_INSET, (height - 15.0) / 2.0, fill_width, 15.0),
            &fill_art.tex_coords(fill.fraction),
            fill.color,
        ),
        IconMask::ForeverStatBar,
    ));
    rsx! {
        r#frame {
            name: {DynName(name.into())},
            width,
            height,
            pos_type: "absolute",
            left: x,
            top: y,
            {art}
        }
    }
}

/// `common-stat-bar-BG` three-sliced over `rect` as `{name}Left`, `Middle` and `Right`.
fn forever_bar_background(name: &str, rect: (f32, f32, f32, f32)) -> Element {
    let art = resolve_art("common-stat-bar-BG");
    let (x, y, width, height) = rect;
    let (left_cap, right_cap) = FOREVER_BAR_CAPS;
    let (art_left, art_right, art_top, art_bottom) = art.rect;
    let (sheet_w, sheet_h) = art.atlas;
    let center = (width - left_cap - right_cap).max(0.0);
    [
        ("Left", 0.0, left_cap, art_left, art_left + left_cap),
        (
            "Middle",
            left_cap,
            center,
            art_left + left_cap,
            art_right - right_cap,
        ),
        (
            "Right",
            left_cap + center,
            right_cap,
            art_right - right_cap,
            art_right,
        ),
    ]
    .into_iter()
    .flat_map(|(part, at, span, u0, u1)| {
        let coords = format!(
            "{},{},{},{}",
            u0 / sheet_w,
            u1 / sheet_w,
            art_top / sheet_h,
            art_bottom / sheet_h
        );
        texture(
            format!("{name}{part}"),
            art.fdid,
            (x + at, y, span, height),
            &coords,
            WHITE,
        )
    })
    .collect()
}

/// Art the pane draws, for the host to make drawable before it shows.
pub fn reputation_art_fdids() -> Vec<u32> {
    let mut fdids = match thread_skin() {
        ActiveSkin::Modern => vec![
            REPUTATION_BAR_FRAME,
            SKILLS_BAR,
            131_071,
            131_074,
            136_565,
            130_755,
            6_795_680, // Dialog border, shared native static_popup sheet.
        ],
        ActiveSkin::Forever => [
            "common-stat-bar-BG",
            "common-stat-bar-white",
            "UI-Character-Info-ScrollLine",
            "checkbox-minimal",
        ]
        .into_iter()
        .map(|name| resolve_art(name).fdid)
        .collect(),
    };
    // MinimalScrollBar.xml:15-139. Native projection reads authored sheets directly;
    // the host's drawable_fdid path must make the active skin's sheets available first.
    fdids.extend(
        [
            "minimal-scrollbar-arrow-top",
            "minimal-scrollbar-arrow-bottom",
            "minimal-scrollbar-track-top",
            "!minimal-scrollbar-track-middle",
            "minimal-scrollbar-track-bottom",
            "minimal-scrollbar-small-thumb-top",
            "minimal-scrollbar-small-thumb-middle",
            "minimal-scrollbar-small-thumb-bottom",
            "RedButton-Exit",
        ]
        .into_iter()
        .map(|name| resolve_art(name).fdid),
    );
    fdids.sort_unstable();
    fdids.dedup();
    fdids
}
