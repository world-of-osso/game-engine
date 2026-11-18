//! A survivor's Skills tab (game-server docs/specs/survival-mode.md section 4), shown in
//! place of Reputation for survival characters. Retail Mainline has no skills frame; this
//! is the Classic `SkillFrame` (era Blizzard_UIPanels_Game/Classic/SkillFrame.xml), skinned
//! by Forever's `SkillsFrame` (Camelot/SkillsFrame.xml / .lua, CSF.xml / CSF.lua): the
//! `CharacterFrameLeftPaneHost` ScrollBox of `SkillsHeaderTemplate` headers and
//! `SkillsEntryTemplate` rows, each with a `SkillsBarTemplate` showing `rank / maxRank`, and
//! the `SkillDetailFrame` side pane with the selected skill's `RankBar` and description.
//! The survivor's abilities follow in their own header; clicking one uses it.

use std::collections::BTreeSet;

use shared::protocol::{
    SurvivalAbilityId, SurvivalAbilityInfo, SurvivalAbilityRefusal, SurvivalLegacyChoice,
    SurvivalLegacyJournal, SurvivalSkillId, SurvivalSkillProgress, SurvivalSkills,
};
use ui_toolkit::atlas::{ActiveSkin, thread_skin};
use ui_toolkit::rsx;
use ui_toolkit::widget_def::Element;

use super::art::{WHITE, atlas, resolve_art, texture};
use super::reputation::{
    BarFill, ENTRY_INDENT, ENTRY_SPACING, list_layout, progress_bar, reputation_art_fdids,
};
use super::text;
use crate::quest_art::{
    DynName, HIGHLIGHT_FONT_COLOR, NORMAL_FONT_COLOR, line_height, wrapped_text_height,
};

/// Classic `SKILLS` (CharacterFrame tab 4) and Forever's `CHARACTER_FRAME_TAB.Skills`.
pub const TITLE: &str = "Skills";
/// Forever `CHARACTER_MODE_TAB_ICONS[Skills]`: `Interface/ICONS/Ability_Racial_JackofAllTrades`
/// (Camelot/CharacterFrame.lua:61).
pub const SKILLS_TAB_ICON: u32 = 2_447_783;
pub const SKILLS_SCROLL: &str = "SkillsScrollBox";
/// Survival skills run to level 10 (spec 4); the bar shows `level / 10`.
pub const MAX_SKILL_LEVEL: u8 = 10;
/// `SkillsHeaderTemplate` height (CSF.xml:4).
const HEADER_H: f32 = 28.0;
/// `SKILL_DETAIL_DESCRIPTION_HEIGHT` (CSF.lua:195).
const DESCRIPTION_H: f32 = 120.0;
/// `SkillDetailFrame.RankBar` (CSF.xml:174-179).
const RANK_BAR: (f32, f32) = (180.0, 29.0);

const ACTION_HEADER: &str = "survival_skills_header:";
const ACTION_SKILL: &str = "survival_skill:";
const ACTION_ABILITY: &str = "survival_ability:";

/// The skill groups, after Classic's skill categories: class skills, weapon skills,
/// professions and secondary skills (Classic SkillFrame.lua headers).
const GROUPS: [(&str, &[SurvivalSkillId]); 4] = [
    (
        "Survival Skills",
        &[
            SurvivalSkillId::Athletics,
            SurvivalSkillId::Sneaking,
            SurvivalSkillId::Scavenging,
        ],
    ),
    (
        "Weapon Skills",
        &[
            SurvivalSkillId::Blunt,
            SurvivalSkillId::Blades,
            SurvivalSkillId::Spears,
            SurvivalSkillId::Firearms,
            SurvivalSkillId::Archery,
        ],
    ),
    (
        "Professions",
        &[
            SurvivalSkillId::Mechanics,
            SurvivalSkillId::Carpentry,
            SurvivalSkillId::Farming,
        ],
    ),
    (
        "Secondary Skills",
        &[
            SurvivalSkillId::FirstAid,
            SurvivalSkillId::Cooking,
            SurvivalSkillId::Fishing,
            SurvivalSkillId::Riding,
        ],
    ),
];
/// The abilities header follows the skill groups.
pub const ABILITIES_HEADER: u8 = GROUPS.len() as u8;
const ABILITIES_TITLE: &str = "Abilities";
pub const LEGACIES_HEADER: u8 = ABILITIES_HEADER + 1;

/// One skill as its row and the detail pane show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkillRow {
    pub skill: SurvivalSkillId,
    pub level: u8,
    pub experience: u32,
    /// Experience the next level needs; 0 at the maximum level.
    pub next_level: u32,
}

/// One ability the survivor knows.
#[derive(Clone, Debug, PartialEq)]
pub struct AbilityRow {
    pub ability: SurvivalAbilityId,
    pub icon: u32,
    /// Cost, cast time and cooldown, as a spell tooltip states them.
    pub detail: String,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SkillsEntry {
    Header {
        index: u8,
        name: String,
        collapsed: bool,
    },
    Skill(SkillRow),
    Ability(AbilityRow),
    Legacy(SurvivalLegacyChoice),
}

/// What the Skills tab shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SkillsView {
    pub entries: Vec<SkillsEntry>,
    /// `SelectFirstSkillIfNoneSelected` (CSF.lua:144-162): the first skill when none is.
    pub selected: Option<SkillRow>,
}

/// UNVERIFIED placeholder art: Retail icons chosen by listfile name until survival icons
/// exist.
pub fn ability_icon(ability: SurvivalAbilityId) -> u32 {
    match ability {
        SurvivalAbilityId::Shove => 132_219,       // ability_kick
        SurvivalAbilityId::AimedShot => 135_130,   // inv_spear_07 (Retail Aimed Shot)
        SurvivalAbilityId::Bandage => 133_685,     // inv_misc_bandage_15
        SurvivalAbilityId::Sprint => 132_307,      // ability_rogue_sprint
        SurvivalAbilityId::Barricade => 975_739,   // garrison_building_lumbermill
        SurvivalAbilityId::Dodge => 132_294,       // ability_rogue_feint
        SurvivalAbilityId::Triage => 135_953,      // spell_holy_renew
        SurvivalAbilityId::FieldRepair => 134_520, // inv_misc_wrench_01
        SurvivalAbilityId::Track => 132_328,       // ability_tracking
        SurvivalAbilityId::QuickBrace => 133_057,  // inv_hammer_20
        SurvivalAbilityId::Forage => 136_246,      // trade_herbalism
        SurvivalAbilityId::SteadyAim => 132_213,   // ability_hunter_steadyshot
    }
}

/// What each skill improves (spec 4 "Skill effects per level"); the numbers are the
/// server's.
pub fn skill_description(skill: SurvivalSkillId) -> &'static str {
    match skill {
        SurvivalSkillId::Blunt => {
            "Clubs, hammers and wrenches: more damage and hit chance, less stamina per swing."
        }
        SurvivalSkillId::Blades => {
            "Knives, axes and swords: more damage and hit chance, less stamina per swing."
        }
        SurvivalSkillId::Spears => {
            "Spears and polearms: more damage and hit chance, less stamina per thrust."
        }
        SurvivalSkillId::Firearms => {
            "Pistols, rifles and shotguns: more damage and hit chance, less stamina per shot."
        }
        SurvivalSkillId::Archery => {
            "Bows and crossbows: more damage and hit chance, less stamina per shot."
        }
        SurvivalSkillId::Athletics => {
            "More maximum stamina, faster sprinting, more health and more you can carry."
        }
        SurvivalSkillId::Sneaking => "Quieter footsteps, so zombies hear you later.",
        SurvivalSkillId::Scavenging => {
            "Faster searching, and extra finds in containers at levels 4, 8 and 10."
        }
        SurvivalSkillId::FirstAid => "Faster treatments that heal more.",
        SurvivalSkillId::Mechanics => {
            "Repairs and mechanical recipes; new recipes at levels 2, 4, 6, 8 and 10."
        }
        SurvivalSkillId::Carpentry => {
            "Building and wooden recipes; new recipes at levels 2, 4, 6, 8 and 10."
        }
        SurvivalSkillId::Farming => "Larger harvests.",
        SurvivalSkillId::Fishing => "A wider tension window when reeling in.",
        SurvivalSkillId::Cooking => "Cooked food restores more.",
        SurvivalSkillId::Riding => "Horses and vehicles tire more slowly.",
    }
}

fn seconds(ms: u32) -> String {
    let secs = ms as f32 / 1000.0;
    if secs.fract() == 0.0 {
        format!("{secs:.0}")
    } else {
        format!("{secs:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

/// Spell tooltip lines: the cost (`%d Energy` style; per sec for Sprint, the toggle of
/// spec 4), `SPELL_CAST_TIME_INSTANT` / `SPELL_CAST_TIME_SEC` ("%s sec cast") and
/// `SPELL_RECAST_TIME_SEC` ("%s sec cooldown").
pub fn ability_detail(info: &SurvivalAbilityInfo) -> String {
    let mut parts = Vec::new();
    if info.stamina_cost > 0.0 {
        let cost = info.stamina_cost.round() as u32;
        if info.ability == SurvivalAbilityId::Sprint {
            parts.push(format!("{cost} Stamina per sec"));
        } else {
            parts.push(format!("{cost} Stamina"));
        }
    }
    parts.push(if info.cast_ms == 0 {
        "Instant".to_string()
    } else {
        format!("{} sec cast", seconds(info.cast_ms))
    });
    if info.cooldown_ms > 0 {
        parts.push(format!("{} sec cooldown", seconds(info.cooldown_ms)));
    }
    parts.join(", ")
}

fn progress_of(snapshot: &SurvivalSkills, skill: SurvivalSkillId) -> SkillRow {
    let progress = snapshot
        .skills
        .iter()
        .find(|progress| progress.skill == skill)
        .copied()
        .unwrap_or(SurvivalSkillProgress {
            skill,
            level: 0,
            experience: 0,
            next_level: 0,
        });
    SkillRow {
        skill,
        level: progress.level,
        experience: progress.experience,
        next_level: progress.next_level,
    }
}

/// The list in group order, collapsed headers without their rows, and the selected skill.
pub fn skills_view(
    snapshot: &SurvivalSkills,
    collapsed: &BTreeSet<u8>,
    selected: Option<SurvivalSkillId>,
    journal: Option<&SurvivalLegacyJournal>,
) -> SkillsView {
    let mut entries = Vec::new();
    for (index, (name, skills)) in GROUPS.iter().enumerate() {
        let index = index as u8;
        let closed = collapsed.contains(&index);
        entries.push(SkillsEntry::Header {
            index,
            name: (*name).into(),
            collapsed: closed,
        });
        if !closed {
            entries.extend(
                skills
                    .iter()
                    .map(|&skill| SkillsEntry::Skill(progress_of(snapshot, skill))),
            );
        }
    }
    let closed = collapsed.contains(&ABILITIES_HEADER);
    entries.push(SkillsEntry::Header {
        index: ABILITIES_HEADER,
        name: ABILITIES_TITLE.into(),
        collapsed: closed,
    });
    if !closed {
        entries.extend(snapshot.abilities.iter().map(|info| {
            SkillsEntry::Ability(AbilityRow {
                ability: info.ability,
                icon: ability_icon(info.ability),
                detail: ability_detail(info),
                active: info.active,
            })
        }));
    }
    if let Some(journal) = journal.filter(|journal| !journal.perks.is_empty()) {
        let closed = collapsed.contains(&LEGACIES_HEADER);
        entries.push(SkillsEntry::Header {
            index: LEGACIES_HEADER,
            name: journal.rank_label.clone(),
            collapsed: closed,
        });
        if !closed {
            entries.extend(journal.perks.iter().cloned().map(SkillsEntry::Legacy));
        }
    }
    let selected = selected.unwrap_or(GROUPS[0].1[0]);
    SkillsView {
        entries,
        selected: Some(progress_of(snapshot, selected)),
    }
}

pub fn skill_action(skill: SurvivalSkillId) -> String {
    format!("{ACTION_SKILL}{}", skill_index(skill))
}

pub fn parse_skill_action(action: &str) -> Option<SurvivalSkillId> {
    let index: usize = action.strip_prefix(ACTION_SKILL)?.parse().ok()?;
    SurvivalSkillId::ALL.get(index).copied()
}

pub fn ability_action(ability: SurvivalAbilityId) -> String {
    format!("{ACTION_ABILITY}{}", ability_index(ability))
}

pub fn parse_ability_action(action: &str) -> Option<SurvivalAbilityId> {
    let index: usize = action.strip_prefix(ACTION_ABILITY)?.parse().ok()?;
    SurvivalAbilityId::ALL.get(index).copied()
}

pub fn header_action(index: u8) -> String {
    format!("{ACTION_HEADER}{index}")
}

pub fn parse_header_action(action: &str) -> Option<u8> {
    action
        .strip_prefix(ACTION_HEADER)?
        .parse()
        .ok()
        .filter(|&index| index <= LEGACIES_HEADER)
}

/// The UI error for a refused ability (GlobalStrings `ERR_ABILITY_COOLDOWN`,
/// `ERR_GENERIC_NO_TARGET`, `SPELL_FAILED_BAD_TARGETS`, `ERR_OUT_OF_RANGE`,
/// `SPELL_FAILED_SPELL_IN_PROGRESS`; stamina after `ERR_OUT_OF_ENERGY`).
pub fn refusal_text(refusal: &SurvivalAbilityRefusal) -> String {
    match refusal {
        SurvivalAbilityRefusal::NotKnown => "Ability not learned".into(),
        SurvivalAbilityRefusal::Cooldown => "Ability is not ready yet.".into(),
        SurvivalAbilityRefusal::NotEnoughStamina => "Not enough stamina".into(),
        SurvivalAbilityRefusal::Busy => "Another action is in progress".into(),
        SurvivalAbilityRefusal::NoTarget => "You have no target.".into(),
        SurvivalAbilityRefusal::InvalidTarget => "Invalid target".into(),
        SurvivalAbilityRefusal::OutOfRange => "Out of range.".into(),
        SurvivalAbilityRefusal::MissingItems => "Missing items".into(),
        SurvivalAbilityRefusal::Unavailable => "That ability cannot be used yet.".into(),
        SurvivalAbilityRefusal::Other(text) => text.clone(),
    }
}

/// `InitializeBarForStandardSkill` (CSF.lua:429-451): `rank / maxRank` over a blue fill
/// (`ColorType.Blue`, `WHITE_FONT_COLOR` vertex colour). Modern keeps Classic's
/// `SkillStatusBarTemplate` bar colour 0.25, 0.25, 0.75 (SkillFrame.xml:60).
fn skill_bar(name: &str, row: &SkillRow, rect: (f32, f32, f32, f32)) -> Element {
    let color = match thread_skin() {
        ActiveSkin::Forever => WHITE,
        ActiveSkin::Modern => "0.25,0.25,0.75,1.0",
    };
    progress_bar(
        name,
        &format!("{} / {MAX_SKILL_LEVEL}", row.level),
        BarFill {
            fraction: f32::from(row.level) / f32::from(MAX_SKILL_LEVEL),
            color,
            forever_atlas: "common-stat-bar-blue",
        },
        rect,
    )
}

/// The ScrollBox rows, clipped and scrolled like the ReputationFrame's.
pub(super) fn entries(view: &SkillsView, offset: usize) -> Element {
    use crate::minimal_scroll_bar::{
        BAR_W, MinimalScrollBar, Unscrollable, pixel_geometry, scroll_list_attr,
    };
    let layout = list_layout();
    let (left, top, right, bottom) = layout.rect;
    let (box_w, box_h) = (right - left + 20.0, bottom - top + 20.0);
    let height_of = |entry: &SkillsEntry| match entry {
        SkillsEntry::Header { .. } => HEADER_H,
        _ => layout.entry_h,
    };
    let content_h = 20.0
        + view.entries.iter().map(height_of).sum::<f32>()
        + view.entries.len().saturating_sub(1) as f32 * ENTRY_SPACING;
    let geometry = pixel_geometry(box_h, content_h, box_h - 6.0);
    let offset = geometry.clamp(offset);
    let config = scroll_list_attr(&geometry);
    let bar = MinimalScrollBar {
        list: SKILLS_SCROLL,
        left: box_w + 5.0,
        top: 2.0,
        height: box_h - 6.0,
        geometry,
        offset,
        unscrollable: Unscrollable::HideThumb,
    };
    let mut children = Element::default();
    let mut y = 10.0 - offset as f32;
    let selected = view.selected.map(|row| row.skill);
    for entry in &view.entries {
        let h = height_of(entry);
        if y + h > 0.0 && y < box_h {
            let name = entry_name(entry);
            children.extend(match entry {
                SkillsEntry::Header {
                    index,
                    name: title,
                    collapsed,
                } => header(&name, *index, title, *collapsed, (10.0, y, box_w - 20.0)),
                SkillsEntry::Skill(row) => skill_entry(
                    &name,
                    row,
                    Some(row.skill) == selected,
                    (10.0 + ENTRY_INDENT, y, box_w - 20.0 - ENTRY_INDENT),
                ),
                SkillsEntry::Ability(row) => ability_entry(
                    &name,
                    row,
                    (10.0 + ENTRY_INDENT, y, box_w - 20.0 - ENTRY_INDENT),
                ),
                SkillsEntry::Legacy(row) => legacy_entry(
                    &name,
                    row,
                    (10.0 + ENTRY_INDENT, y, box_w - 20.0 - ENTRY_INDENT),
                ),
            });
        }
        y += h + ENTRY_SPACING;
    }
    rsx! {
        r#frame {
            name: {DynName(SKILLS_SCROLL.into())},
            width: {box_w + 5.0 + BAR_W}, height: box_h,
            mouse_enabled: true, scroll_list: {config},
            pos_type: "absolute", left: {left - 10.0}, top: {top - 10.0},
            {children}
            {bar.element()}
        }
    }
}

/// A row keeps its frame name across rebuilds, as ScrollBox pools frames per template: a
/// collapsed header never hands its name to another row.
fn entry_name(entry: &SkillsEntry) -> String {
    match entry {
        SkillsEntry::Header { index, .. } => format!("SkillsHeader{index}"),
        SkillsEntry::Skill(row) => format!("SkillsSkill{}", skill_index(row.skill)),
        SkillsEntry::Ability(row) => format!("SkillsAbility{}", ability_index(row.ability)),
        SkillsEntry::Legacy(row) => format!("SkillsLegacy_{}", row.key),
    }
}

fn skill_index(skill: SurvivalSkillId) -> usize {
    SurvivalSkillId::ALL
        .iter()
        .position(|&listed| listed == skill)
        .expect("every skill is listed")
}

fn ability_index(ability: SurvivalAbilityId) -> usize {
    SurvivalAbilityId::ALL
        .iter()
        .position(|&listed| listed == ability)
        .expect("every ability is listed")
}

/// `common-button-list-collapseExpand` with no anchors fills the header (an XML region
/// without anchors is `SetAllPoints`), three-sliced by its 18px caps
/// (UiTextureAtlasElementSliceData row 338, element 35035).
fn header_plate(name: &str, width: f32) -> Element {
    const CAP: f32 = 18.0;
    let art = resolve_art("common-button-list-collapseExpand");
    let (left, right, top, bottom) = art.rect;
    let (sheet_w, sheet_h) = art.atlas;
    let center = (width - 2.0 * CAP).max(0.0);
    [
        ("Left", 0.0, CAP, left, left + CAP),
        ("Middle", CAP, center, left + CAP, right - CAP),
        ("Right", CAP + center, CAP, right - CAP, right),
    ]
    .into_iter()
    .flat_map(|(part, at, span, u0, u1)| {
        let coords = format!(
            "{},{},{},{}",
            u0 / sheet_w,
            u1 / sheet_w,
            top / sheet_h,
            bottom / sheet_h
        );
        rsx! {
            texture {
                name: {DynName(format!("{name}Background{part}"))},
                width: span, height: HEADER_H, texture_fdid: art.fdid,
                tex_coords: {coords.as_str()}, vertex_color: WHITE, draw_layer: "BACKGROUND",
                pos_type: "absolute", left: at, top: 0.0,
            }
        }
    })
    .collect()
}

/// `SkillsHeaderTemplate` (CSF.xml:3-32): the `common-button-list-collapseExpand` plate,
/// `Name` `GameFontNormalLeft` at LEFT 10, `StateIcon` minus or plus at RIGHT -8,-1.
fn header(
    name: &str,
    index: u8,
    title: &str,
    collapsed: bool,
    (x, y, width): (f32, f32, f32),
) -> Element {
    let mut children = header_plate(name, width);
    let marker = resolve_art(if collapsed {
        "common-button-list-plus"
    } else {
        "common-button-list-minus"
    });
    let (marker_w, marker_h) = marker.size();
    children.extend(atlas(
        format!("{name}StateIcon"),
        &marker,
        (
            width - 8.0 - marker_w,
            (HEADER_H - marker_h) / 2.0 + 1.0,
            marker_w,
            marker_h,
        ),
        WHITE,
    ));
    children.extend(text(
        format!("{name}Name"),
        title,
        (
            10.0,
            (HEADER_H - 15.0) / 2.0,
            width - 10.0 - 8.0 - marker_w,
            15.0,
        ),
        (12.0, NORMAL_FONT_COLOR),
        "LEFT",
    ));
    let action = header_action(index);
    rsx! {
        button {
            name: {DynName(name.into())}, width, height: HEADER_H,
            button_default_skin: false, mouse_enabled: true, onclick: {action.as_str()},
            pos_type: "absolute", left: x, top: y,
            {children}
        }
    }
}

/// `SkillsEntryTemplate` (CSF.xml:57-118): the selected row's `BackgroundHighlight` at
/// alpha 0.20 (CSF.lua:405-415), `Name` `GameFontHighlight` from LEFT 2 to 10 left of the
/// `SkillsBar` at RIGHT -3.
fn skill_entry(
    name: &str,
    row: &SkillRow,
    selected: bool,
    (x, y, width): (f32, f32, f32),
) -> Element {
    let layout = list_layout();
    let height = layout.entry_h;
    let mut children = Element::default();
    if selected {
        children.extend(row_highlight(name, width, height));
    }
    let (bar_w, bar_h) = layout.bar;
    let bar_x = width - 3.0 - bar_w;
    children.extend(text(
        format!("{name}Name"),
        row.skill.name(),
        (2.0, (height - 15.0) / 2.0, bar_x - 10.0 - 2.0, 15.0),
        (12.0, HIGHLIGHT_FONT_COLOR),
        "LEFT",
    ));
    children.extend(skill_bar(
        &format!("{name}SkillsBar"),
        row,
        (bar_x, (height - bar_h) / 2.0, bar_w, bar_h),
    ));
    let action = skill_action(row.skill);
    rsx! {
        button {
            name: {DynName(name.into())}, width, height,
            button_default_skin: false, mouse_enabled: true, onclick: {action.as_str()},
            pos_type: "absolute", left: x, top: y,
            {children}
        }
    }
}

/// `BackgroundHighlight`: `charactercreate-customize-dropdown-linemouseover-side` caps,
/// the right one mirrored, around the stretched `-middle`, in `WHITE_FONT_COLOR`.
fn row_highlight(name: &str, width: f32, height: f32) -> Element {
    const ALPHA: &str = "1.0,1.0,1.0,0.2";
    let side = resolve_art("charactercreate-customize-dropdown-linemouseover-side");
    let middle = resolve_art("charactercreate-customize-dropdown-linemouseover-middle");
    let mut children = atlas(
        format!("{name}HighlightLeft"),
        &side,
        (0.0, 0.0, 6.0, height),
        ALPHA,
    );
    children.extend(atlas(
        format!("{name}HighlightMiddle"),
        &middle,
        (6.0, 0.0, width - 12.0, height),
        ALPHA,
    ));
    let (left, right, top, bottom) = side.rect;
    let (sheet_w, sheet_h) = side.atlas;
    children.extend(texture(
        format!("{name}HighlightRight"),
        side.fdid,
        (width - 6.0, 0.0, 6.0, height),
        &format!(
            "{},{},{},{}",
            right / sheet_w,
            left / sheet_w,
            top / sheet_h,
            bottom / sheet_h
        ),
        ALPHA,
    ));
    children
}

/// An ability in the list: its icon, name and tooltip line on the row of a skill entry;
/// a switched-on toggle shows highlighted.
fn ability_entry(name: &str, row: &AbilityRow, (x, y, width): (f32, f32, f32)) -> Element {
    let height = list_layout().entry_h;
    let icon = height - 4.0;
    let mut children = Element::default();
    if row.active {
        children.extend(row_highlight(name, width, height));
    }
    children.extend(texture(
        format!("{name}Icon"),
        row.icon,
        (2.0, 2.0, icon, icon),
        "0.08,0.92,0.08,0.92",
        WHITE,
    ));
    let label_x = 2.0 + icon + 6.0;
    children.extend(text(
        format!("{name}Name"),
        row.ability.name(),
        (label_x, (height - 15.0) / 2.0, 110.0, 15.0),
        (12.0, HIGHLIGHT_FONT_COLOR),
        "LEFT",
    ));
    let detail_x = label_x + 110.0;
    children.extend(text(
        format!("{name}Detail"),
        &row.detail,
        (
            detail_x,
            (height - 13.0) / 2.0,
            width - 3.0 - detail_x,
            13.0,
        ),
        (10.0, HIGHLIGHT_FONT_COLOR),
        "RIGHT",
    ));
    let action = ability_action(row.ability);
    rsx! {
        button {
            name: {DynName(name.into())}, width, height,
            button_default_skin: false, mouse_enabled: true, onclick: {action.as_str()},
            pos_type: "absolute", left: x, top: y,
            {children}
        }
    }
}

/// A read-only SkillsEntryTemplate row. The current effect belongs to the row's tooltip,
/// not to the live ability or rank-bar actions.
fn legacy_entry(name: &str, row: &SurvivalLegacyChoice, (x, y, width): (f32, f32, f32)) -> Element {
    let height = list_layout().entry_h;
    let icon = height - 4.0;
    let label_x = 2.0 + icon + 6.0;
    let mut children = texture(
        format!("{name}Icon"),
        row.icon_file_data_id,
        (2.0, 2.0, icon, icon),
        "0.08,0.92,0.08,0.92",
        WHITE,
    );
    children.extend(text(
        format!("{name}Name"),
        &row.name,
        (label_x, (height - 15.0) / 2.0, width - label_x, 15.0),
        (12.0, HIGHLIGHT_FONT_COLOR),
        "LEFT",
    ));
    rsx! {
        r#frame {
            name: {DynName(name.into())}, width, height, mouse_enabled: true,
            pos_type: "absolute", left: x, top: y,
            tooltip_title: {row.name.as_str()}, tooltip_text: {row.description.as_str()},
            tooltip_anchor: "ANCHOR_RIGHT", tooltip_wrap: true,
            {children}
        }
    }
}

/// `SkillDetailFrame` (CSF.xml:172-181, CSF.lua:198-260) on Forever's
/// `CharacterFrameSidePaneTemplate` (Camelot CharacterFrame.xml:317-388): the skill name as
/// `Title`, the `Divider`, the `RankBar` 6 below it and the description 8 below that,
/// 120 tall. Modern shows the same column at the ReputationDetailFrame's place.
pub(super) fn detail(row: Option<&SkillRow>) -> Element {
    let Some(row) = row else {
        return Element::default();
    };
    let forever = thread_skin() == ActiveSkin::Forever;
    let (left, top, width, font) = if forever {
        (398.0 + 16.0, 20.0 + 14.0, 233.0 - 16.0 - 12.0, 16.0)
    } else {
        (400.0, 28.0, 212.0, 12.0)
    };
    let title_w = 195.0;
    let title_x = (width - title_w) / 2.0;
    let title_h = wrapped_text_height(row.skill.name(), title_w, font);
    let mut children = text(
        "SkillDetailFrameTitle".into(),
        row.skill.name(),
        (title_x, 0.0, title_w, title_h),
        (font, NORMAL_FONT_COLOR),
        "CENTER",
    );
    // The empty Subtitle keeps its 3px gap; Forever's Divider sits 4 below it.
    let divider_y = title_h + 3.0 + 4.0;
    let divider_h = if forever {
        let divider = resolve_art("UI-Character-Info-ScrollLine");
        let (divider_w, divider_h) = divider.size();
        children.extend(atlas(
            "SkillDetailFrameDivider".into(),
            &divider,
            ((width - divider_w) / 2.0, divider_y, divider_w, divider_h),
            WHITE,
        ));
        divider_h
    } else {
        0.0
    };
    let bar_y = divider_y + divider_h + 6.0;
    children.extend(skill_bar(
        "SkillDetailFrameRankBar",
        row,
        ((width - RANK_BAR.0) / 2.0, bar_y, RANK_BAR.0, RANK_BAR.1),
    ));
    let experience = if row.next_level == 0 {
        "Maximum level".to_string()
    } else {
        format!("Experience: {} / {}", row.experience, row.next_level)
    };
    let description_y = bar_y + RANK_BAR.1 + 8.0;
    children.extend(text(
        "SkillDetailFrameExperience".into(),
        &experience,
        (0.0, description_y, width - 14.0, line_height(12.0)),
        (12.0, HIGHLIGHT_FONT_COLOR),
        "CENTER",
    ));
    let description = skill_description(row.skill);
    let text_y = description_y + line_height(12.0) + 6.0;
    children.extend(text(
        "SkillDetailFrameDescription".into(),
        description,
        (
            0.0,
            text_y,
            width - 14.0,
            wrapped_text_height(description, width - 14.0, 12.0).min(DESCRIPTION_H),
        ),
        (12.0, NORMAL_FONT_COLOR),
        "LEFT",
    ));
    rsx! {
        r#frame {
            name: "SkillDetailFrame", width, height: {description_y + DESCRIPTION_H},
            frame_level: 100.0, mouse_enabled: true, pos_type: "absolute", left, top,
            {children}
        }
    }
}

/// Art the tab draws, for the host to make drawable before it shows.
pub fn skills_art_fdids(view: &SkillsView) -> Vec<u32> {
    let mut fdids = reputation_art_fdids();
    if thread_skin() == ActiveSkin::Forever {
        fdids.extend(
            [
                "common-stat-bar-blue",
                "common-button-list-collapseExpand",
                "common-button-list-minus",
                "common-button-list-plus",
                "charactercreate-customize-dropdown-linemouseover-side",
                "charactercreate-customize-dropdown-linemouseover-middle",
            ]
            .into_iter()
            .map(|name| resolve_art(name).fdid),
        );
        fdids.push(SKILLS_TAB_ICON);
    }
    fdids.extend(view.entries.iter().filter_map(|entry| match entry {
        SkillsEntry::Ability(row) => Some(row.icon),
        SkillsEntry::Legacy(row) => Some(row.icon_file_data_id),
        _ => None,
    }));
    fdids.sort_unstable();
    fdids.dedup();
    fdids
}
