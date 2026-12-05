//! Retail `CharacterFrame` with its `PaperDollFrame` (Blizzard_UIPanels_Game/Mainline/
//! CharacterFrame.xml / .lua cited as CF.xml / CF.lua, PaperDollFrame.xml / .lua as
//! PDF.xml / PDF.lua): the expanded 540×424 `ButtonFrameTemplate` window with the 18
//! paperdoll item buttons, the character model scene, the level line, the
//! `CharacterStatsPane` and the Character / Reputation tabs; the Reputation tab swaps the
//! PaperDollFrame for the `ReputationFrame` ([`reputation`]). Positions are top-left
//! offsets in frame space converted from the XML anchors. docs/specs/character-frame.md.

mod art;
mod currency;
mod reputation;
mod reputation_catalog;
mod reputation_detail;
mod skills;

pub use currency::{
    ACTION_CURRENCY_COLLAPSE, CurrencyRow, TOKEN_SCROLL, currency_rows, currency_tooltip,
    token_pan_extent,
};
pub use reputation_catalog::enrich_reputation_rows;
pub use reputation_detail::{
    ACTION_REPUTATION_DETAIL_CLOSE, REPUTATION_DESCRIPTION_SCROLL,
    reputation_description_pan_extent, reputation_selection,
};
pub use skills::{
    ABILITIES_HEADER, AbilityRow, LEGACIES_HEADER, SKILLS_SCROLL, SkillRow, SkillsEntry,
    SkillsView, ability_action, ability_detail, ability_icon, parse_ability_action,
    parse_header_action, parse_skill_action, refusal_text, skill_action, skills_art_fdids,
    skills_view,
};

use game_engine_core::spell_catalog::PrimaryStat;
use shared::components::{CombatRatings, DerivedStats, UnitStats};
use shared::protocol::{EquipmentSlot, ItemLocation};
use ui_toolkit::atlas::{ActiveSkin, AtlasSource, resolve_region, thread_skin};
use ui_toolkit::frame::WidgetData;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::rsx;
use ui_toolkit::screen::SharedContext;
use ui_toolkit::text_measure::measure_text;
use ui_toolkit::widget_def::Element;
use ui_toolkit::widgets::font_string::GameFont;
use ui_toolkit::widgets::texture::TextureSource;

use art::{FULL, WHITE, WHITE_ICON_FRAME, atlas, texture};
pub use art::{class_background, race_background, race_overlay_alpha};
pub use reputation::{
    REPUTATION_SCROLL, ReputationRow, reputation_art_fdids, reputation_pan_extent,
    reputation_row_action, reputation_rows,
};

use crate::bag_data::{InventoryRequest, InventoryState};
use crate::icon_mask::{IconMask, masked};
use crate::merchant::Click;

/// `PaperDollItemSlotButton_OnClick` → `UseInventoryItem`: unequip ordinary gear.
pub fn paperdoll_unequip_request(
    inventory: &InventoryState,
    slot: EquipmentSlot,
    click: Click,
) -> Result<Option<InventoryRequest>, &'static str> {
    if !click.right || click.shift || inventory.equipped(slot).is_none() {
        return Ok(None);
    }
    let (bag, bag_slot) = inventory.first_empty_slot().ok_or("Inventory is full.")?;
    Ok(Some(InventoryRequest::Swap(shared::protocol::SwapItem {
        from: ItemLocation::Equipment(slot),
        to: ItemLocation::Bag {
            bag: bag as u8,
            slot: bag_slot as u8,
        },
    })))
}
pub use crate::character_frame_component::{equipment_slot_action, parse_equipment_slot_action};
use crate::inworld_unit_frames_component::PortraitSlot;
use crate::merchant_frame_component::{PanelTab, PanelTabResize, panel_tabs};
use crate::quest_art::{
    DynName, HIGHLIGHT_FONT_COLOR, NORMAL_FONT_COLOR, portrait_border, window_chrome,
    window_portrait, window_portrait_slot,
};
use crate::ui::strata::FrameStrata;

pub const FRAME_NAME: &str = "CharacterFrame";
/// Player head rendered by the native unit-portrait host in either skin.
pub const PORTRAIT: crate::inworld_unit_frames_component::PortraitSlot =
    window_portrait_slot("CharacterFramePortrait");
/// Player portrait and c60 mask hosted by Forever `CharacterFrameModeTab1.Icon`.
pub const MODE_TAB_PORTRAIT: PortraitSlot = PortraitSlot {
    frame: "CharacterFrameTab1Icon",
    rect: (-0.5, 2.5, 50.0, 50.0),
    mask_fdid: 8_254_784,
    mask_rect: (0.0, -2.5, 55.0, 60.0),
    tex_coords: [0.03125, 0.96875, 0.03125, 0.96875],
};
/// `CHARACTERFRAME_EXPANDED_WIDTH` (CF.lua:2): PaperDollFrame_OnShow expands the frame.
pub const FRAME_W: f32 = 540.0;
/// `PANEL_DEFAULT_WIDTH` (Constants.lua:299): the PaperDollFrame inset keeps this width.
const PANEL_DEFAULT_WIDTH: f32 = 338.0;
/// `ButtonFrameBaseTemplate` height.
pub const FRAME_H: f32 = 424.0;
/// The Retail left UI panel slot, as the native MerchantFrame uses it.
pub const PANEL_LEFT: f32 = 16.0;
pub const PANEL_TOP: f32 = 104.0;

pub const ACTION_CLOSE: &str = "character_close";
pub const ACTION_TAB_CHARACTER: &str = "character_tab:character";
pub const ACTION_TAB_REPUTATION: &str = "character_tab:reputation";
pub const ACTION_TAB_CURRENCY: &str = "character_tab:currency";
pub const ACTION_TAB_SKILLS: &str = "character_tab:skills";
/// The model scene: left-drag rotates it (`PanningModelSceneMixin`).
pub const ACTION_MODEL: &str = "character_model";
/// The PaperDollFrame outside its buttons (`enableMouse`): it blocks the world.
pub const ACTION_FRAME: &str = "character_frame";
/// Frame the host draws the model preview into.
pub const MODEL_SCENE: &str = "CharacterModelScene";
/// Mainline and Camelot PDF.xml: `CharacterModelScene` is above the pane art;
/// `PaperDollItemsFrame` is above it. The native tree flattens that items frame.
const MODEL_SCENE_FRAME_LEVEL: f32 = 50.0;
const ITEMS_FRAME_LEVEL: f32 = 100.0;

/// `Inset` TOPLEFT 4,-60 and, for the PaperDollFrame (CF.lua:132), BOTTOMRIGHT at
/// BOTTOMLEFT `PANEL_DEFAULT_WIDTH + PANEL_INSET_RIGHT_OFFSET`, `PANEL_INSET_BOTTOM_OFFSET`.
const INSET: (f32, f32, f32, f32) = (4.0, 60.0, PANEL_DEFAULT_WIDTH - 6.0, FRAME_H - 4.0);
/// `InsetRight` TOPLEFT Inset TOPRIGHT +1 / BOTTOMRIGHT -4,4 (CF.xml).
const INSET_RIGHT: (f32, f32, f32, f32) = (INSET.2 + 1.0, INSET.1, FRAME_W - 4.0, FRAME_H - 4.0);
/// `CharacterStatsPane` InsetRight +3,-3 / -3,2.
const STATS: (f32, f32) = (INSET_RIGHT.0 + 3.0, INSET_RIGHT.1 + 3.0);
const STATS_W: f32 = INSET_RIGHT.2 - 3.0 - STATS.0;

/// Intrinsic `ItemButton` size.
const SLOT: f32 = 37.0;
/// Slot buttons stack `BOTTOMLEFT 0,-4` below each other (PDF.xml:820-897).
const SLOT_STEP: f32 = SLOT + 4.0;
/// `CharacterHeadSlot` TOPLEFT Inset 4,-2; `CharacterHandsSlot` TOPRIGHT Inset -4,-2.
const LEFT_COLUMN: f32 = INSET.0 + 4.0;
const RIGHT_COLUMN: f32 = INSET.2 - 4.0 - SLOT;
const COLUMN_TOP: f32 = INSET.1 + 2.0;
/// `CharacterMainHandSlot` BOTTOMLEFT 130,16; the off hand TOPRIGHT +5.
const MAIN_HAND: (f32, f32) = (130.0, FRAME_H - 16.0 - SLOT);
const OFF_HAND_X: f32 = MAIN_HAND.0 + SLOT + 5.0;

/// `CharacterModelScene` 231×320 at TOPLEFT 52,-66.
const MODEL: (f32, f32, f32, f32) = (52.0, 66.0, 231.0, 320.0);

#[derive(Clone, Copy)]
struct CharacterLayout {
    size: (f32, f32),
    model: (f32, f32, f32, f32),
    stats: (f32, f32, f32),
    columns: (f32, f32, f32, f32),
    main_hand: (f32, f32),
    off_hand_x: f32,
}

fn read_character_layout() -> CharacterLayout {
    character_layout(thread_skin())
}

/// Camelot CharacterFrameConstants.lua:4-5; CharacterFrame.xml:408-482;
/// PaperDollFrame.xml:607-609,773-850; PaperDollFrame.lua:1880 (existing two-hand row).
fn character_layout(skin: ActiveSkin) -> CharacterLayout {
    match skin {
        ActiveSkin::Modern => CharacterLayout {
            size: (FRAME_W, FRAME_H),
            model: MODEL,
            stats: (STATS.0, STATS.1, STATS_W),
            columns: (LEFT_COLUMN, RIGHT_COLUMN, COLUMN_TOP, SLOT_STEP),
            main_hand: MAIN_HAND,
            off_hand_x: OFF_HAND_X,
        },
        // Camelot's model scene begins at the bottom of TopBackgroundStripHost.
        ActiveSkin::Forever => CharacterLayout {
            size: (631.0, 484.0),
            model: art::FOREVER_MODEL,
            stats: (398.0, 105.0, 233.0),
            columns: (20.0, 398.0 - 20.0 - SLOT, 80.0, SLOT + 6.0),
            main_hand: (398.0 / 2.0 - 40.0 - SLOT / 2.0, 484.0 - 30.0 - SLOT),
            off_hand_x: 398.0 / 2.0 - 40.0 + SLOT / 2.0 + 6.0,
        },
    }
}

/// One paperdoll button: its Retail name, `<SLOT>SLOT` label, empty texture and column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaperDollButton {
    pub slot: EquipmentSlot,
    /// Registry name, as Retail names the buttons (`CharacterHeadSlot`).
    pub name: &'static str,
    /// `<SLOT>SLOT` GlobalString: the tooltip of an empty slot.
    pub label: &'static str,
    /// `Interface\PaperDoll\UI-PaperDoll-Slot-*` (`GetInventorySlotInfo`).
    pub empty_texture: u32,
    pub column: Column,
    /// Row in its column (0 top), or index in the bottom weapon row.
    pub row: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Left,
    Right,
    Bottom,
}

const fn button(
    slot: EquipmentSlot,
    name: &'static str,
    label: &'static str,
    empty_texture: u32,
    (column, row): (Column, u8),
) -> PaperDollButton {
    PaperDollButton {
        slot,
        name,
        label,
        empty_texture,
        column,
        row,
    }
}

/// PDF.xml:820-930. Retail has no ranged slot button since Mists of Pandaria.
pub const PAPERDOLL_BUTTONS: [PaperDollButton; 18] = {
    use Column::*;
    use EquipmentSlot as S;
    [
        button(S::Head, "CharacterHeadSlot", "Head", 136_516, (Left, 0)),
        button(S::Neck, "CharacterNeckSlot", "Neck", 136_519, (Left, 1)),
        button(
            S::Shoulder,
            "CharacterShoulderSlot",
            "Shoulders",
            136_526,
            (Left, 2),
        ),
        // The back slot draws UI-PaperDoll-Slot-Chest.
        button(S::Back, "CharacterBackSlot", "Back", 136_512, (Left, 3)),
        button(S::Chest, "CharacterChestSlot", "Chest", 136_512, (Left, 4)),
        button(S::Shirt, "CharacterShirtSlot", "Shirt", 136_525, (Left, 5)),
        button(
            S::Tabard,
            "CharacterTabardSlot",
            "Tabard",
            136_527,
            (Left, 6),
        ),
        button(S::Wrist, "CharacterWristSlot", "Wrist", 136_530, (Left, 7)),
        button(S::Hands, "CharacterHandsSlot", "Hands", 136_515, (Right, 0)),
        button(S::Waist, "CharacterWaistSlot", "Waist", 136_529, (Right, 1)),
        button(S::Legs, "CharacterLegsSlot", "Legs", 136_517, (Right, 2)),
        button(S::Feet, "CharacterFeetSlot", "Feet", 136_513, (Right, 3)),
        button(
            S::Finger1,
            "CharacterFinger0Slot",
            "Finger",
            136_514,
            (Right, 4),
        ),
        button(
            S::Finger2,
            "CharacterFinger1Slot",
            "Finger",
            136_514,
            (Right, 5),
        ),
        button(
            S::Trinket1,
            "CharacterTrinket0Slot",
            "Trinket",
            136_528,
            (Right, 6),
        ),
        button(
            S::Trinket2,
            "CharacterTrinket1Slot",
            "Trinket",
            136_528,
            (Right, 7),
        ),
        button(
            S::MainHand,
            "CharacterMainHandSlot",
            "Main Hand",
            136_518,
            (Bottom, 0),
        ),
        button(
            S::OffHand,
            "CharacterSecondaryHandSlot",
            "Off Hand",
            136_524,
            (Bottom, 1),
        ),
    ]
};

// Blizzard_CharacterFrame/Vanilla/PaperDollFrame.xml: CharacterRangedSlot is the
// same item button, one step to the right of CharacterSecondaryHandSlot.
pub const SURVIVAL_RANGED_BUTTON: PaperDollButton = button(
    EquipmentSlot::Ranged,
    "CharacterRangedSlot",
    "Ranged",
    136_520,
    (Column::Bottom, 2),
);

/// Look up a slot in the Retail paper doll, without Survival's extra button.
pub fn paperdoll_button(slot: EquipmentSlot) -> Option<&'static PaperDollButton> {
    PAPERDOLL_BUTTONS.iter().find(|button| button.slot == slot)
}

/// Resolve a rendered tooltip owner by button name (`PDF.lua:1497-1505,1542-1545`).
/// The paper doll only renders `CharacterRangedSlot` for a Forever survivor.
pub fn paperdoll_button_by_name(name: &str) -> Option<&'static PaperDollButton> {
    PAPERDOLL_BUTTONS
        .iter()
        .chain([&SURVIVAL_RANGED_BUTTON])
        .find(|button| button.name == name)
}

impl PaperDollButton {
    /// Top-left of the button in CharacterFrame space.
    pub fn origin(&self) -> (f32, f32) {
        let row = f32::from(self.row);
        let layout = read_character_layout();
        let (left, right, top, step) = layout.columns;
        match self.column {
            Column::Left => (left, top + row * step),
            Column::Right => (right, top + row * step),
            Column::Bottom if self.row == 0 => layout.main_hand,
            Column::Bottom => {
                let step = layout.off_hand_x - layout.main_hand.0;
                (layout.main_hand.0 + row * step, layout.main_hand.1)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct PaperDollSlotView {
    /// Equipped item icon; 0 shows the empty-slot texture.
    pub icon_fdid: u32,
    /// `BAG_ITEM_QUALITY_COLORS` `WhiteIconFrame` tint; empty for none.
    pub quality_border: &'static str,
    pub count: u32,
    /// On the cursor: the icon is dimmed.
    pub locked: bool,
}

/// `CharacterLevelText`: `PLAYER_LEVEL` "Level %s |c%s%s %s|r", the spec and class in the
/// class colour (`PLAYER_LEVEL_NO_SPEC` "Level %s |c%s%s|r" without a spec).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LevelLine {
    pub level: String,
    pub class_text: String,
    pub class_color: String,
}

pub fn level_line(level: u8, spec: Option<&str>, class: &str, rgb: [f32; 3]) -> LevelLine {
    let class_text = match spec.filter(|spec| !spec.is_empty()) {
        Some(spec) => format!("{spec} {class}"),
        None => class.to_owned(),
    };
    LevelLine {
        level: format!("Level {level} "),
        class_text,
        class_color: format!("{},{},{},1.0", rgb[0], rgb[1], rgb[2]),
    }
}

/// Survivors use their server-supplied background instead of a class or specialization.
pub fn survival_level_line(
    level: u8,
    background: Option<shared::protocol::SurvivalBackground>,
) -> LevelLine {
    level_line(
        level,
        None,
        background.map_or("", |background| background.name()),
        [1.0; 3],
    )
}

/// The CharacterFrame subframe its tabs select (`CHARACTERFRAME_SUBFRAMES`,
/// Mainline/CharacterFrame.lua:1; `CharacterFrameTabButtonMixin:OnClick`, :394-406).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CharacterTab {
    /// `PaperDollFrame`, `CharacterFrameTab1`.
    #[default]
    PaperDoll,
    /// `ReputationFrame`, `CharacterFrameTab2`.
    Reputation,
    /// Retail CharacterFrameTab3 and Forever ModeTab5; visible only with discovered entries.
    Currency,
    /// A survivor's skills (Classic `SkillFrame`, Forever `SkillsFrame` ModeTab3); survivors
    /// have it instead of Reputation and Currency.
    Skills,
}

impl CharacterTab {
    /// The tab a `character_tab:*` click selects.
    pub fn from_action(action: &str) -> Option<Self> {
        match action {
            ACTION_TAB_CHARACTER => Some(Self::PaperDoll),
            ACTION_TAB_REPUTATION => Some(Self::Reputation),
            ACTION_TAB_CURRENCY => Some(Self::Currency),
            ACTION_TAB_SKILLS => Some(Self::Skills),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CharacterFrameView {
    pub visible: bool,
    pub tab: CharacterTab,
    /// The ReputationFrame entries; shown only on [`CharacterTab::Reputation`].
    pub reputation: Vec<ReputationRow>,
    /// Selected faction ID, not its position in a mutable snapshot.
    pub selected_reputation: Option<u32>,
    pub has_currencies: bool,
    pub currencies: Vec<CurrencyRow>,
    /// A survivor's skills: the frame shows Character and Skills tabs only.
    pub skills: Option<SkillsView>,
    pub currency_collapsed: bool,
    /// `UnitPVPName("player")`.
    pub title: String,
    pub level: LevelLine,
    /// One per [`PAPERDOLL_BUTTONS`] entry, in that order.
    pub slots: Vec<PaperDollSlotView>,
    /// Present for a survivor, even when slot 18 is empty. Only Forever draws it.
    pub survival_ranged_slot: Option<PaperDollSlotView>,
    /// `STAT_AVERAGE_ITEM_LEVEL` value; `None` below [`MIN_LEVEL_FOR_ITEM_LEVEL`].
    pub item_level: Option<String>,
    /// `AttributesCategory` lines; empty hides the category.
    pub attributes: Vec<StatLine>,
    /// `EnhancementsCategory` lines; empty hides the category.
    pub enhancements: Vec<StatLine>,
    pub race_id: u8,
    pub class_id: u8,
}

/// One `CharacterStatFrameTemplate`: `STAT_FORMAT` label and its value text.
#[derive(Clone, Debug, PartialEq)]
pub struct StatLine {
    pub label: &'static str,
    pub value: String,
}

/// Standard Stamina is a class stat; Survival Stamina is the survivor's maximum resource.
#[derive(Clone, Copy)]
pub enum StaminaSource {
    ClassStat,
    Survival(Option<f32>),
}

/// `PAPERDOLL_STATCATEGORIES` Attributes from the replicated sheet stats (PDF.lua:246-257):
/// Strength, Agility and Intellect, of which a specialization shows only its primary stat
/// (`stat.primary ~= primaryStat`, PDF.lua:1940-1945; all three without one), Stamina
/// (`UnitStat`, an integer), and Armor (`UnitArmor`). Stagger and mana regen need a
/// role, which the client does not know. `None` before the stats arrive.
pub fn attribute_lines(
    stats: Option<(&UnitStats, &CombatRatings)>,
    spec_primary: Option<PrimaryStat>,
    stamina: StaminaSource,
) -> Vec<StatLine> {
    let unit = stats.map(|(unit, _)| unit);
    let stat = |primary, value: fn(&UnitStats) -> f32| {
        unit.filter(|_| spec_primary.is_none_or(|spec| spec == primary))
            .map(value)
    };
    let stamina = match stamina {
        StaminaSource::ClassStat => unit.map(|unit| unit.stamina),
        StaminaSource::Survival(max) => max.map(f32::round),
    };
    [
        (
            "Strength:",
            stat(PrimaryStat::Strength, |unit| unit.strength),
        ),
        ("Agility:", stat(PrimaryStat::Agility, |unit| unit.agility)),
        (
            "Intellect:",
            stat(PrimaryStat::Intellect, |unit| unit.intellect),
        ),
        ("Stamina:", stamina),
        ("Armor:", stats.map(|(_, ratings)| ratings.armor)),
    ]
    .into_iter()
    .filter_map(|(label, value)| {
        Some(StatLine {
            label,
            value: break_up_large_numbers(value?.trunc() as i64),
        })
    })
    .collect()
}

/// `PAPERDOLL_STATCATEGORIES` Enhancements (PDF.lua:259-273) from the replicated
/// `DerivedStats`: Critical Strike (`PaperDollFrame_SetCritChance`), Haste
/// (`PaperDollFrame_SetHaste`), Mastery (`GetMasteryEffect`), Versatility (its damage
/// done bonus), Leech, Avoidance and Speed (`GetLifesteal`, `GetAvoidance`, `GetSpeed`,
/// PDF.lua:1229-1275), each `format("%d%%", value + 0.5)` (`PaperDollFrame_SetLabelAndText`,
/// PDF.lua:1993-2002) and hidden at exactly 0 (`hideAt = 0`). `None` before the stats arrive.
pub fn enhancement_lines(derived: Option<&DerivedStats>) -> Vec<StatLine> {
    let Some(derived) = derived else {
        return Vec::new();
    };
    [
        ("Critical Strike:", derived.crit_pct),
        ("Haste:", derived.haste_pct),
        ("Mastery:", derived.mastery_pct),
        ("Versatility:", derived.versatility_pct),
        ("Leech:", derived.leech_pct),
        ("Avoidance:", derived.avoidance_pct),
        ("Speed:", derived.speed_pct),
    ]
    .into_iter()
    .filter(|&(_, value)| value != 0.0)
    .map(|(label, value)| StatLine {
        label,
        value: format!("{}%", (value + 0.5) as i64),
    })
    .collect()
}

/// `BreakUpLargeNumbers`: thousands separated by `LARGE_NUMBER_SEPERATOR` ",".
pub fn break_up_large_numbers(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if value < 0 {
        grouped.insert(0, '-');
    }
    grouped
}

/// `MIN_PLAYER_LEVEL_FOR_ITEM_LEVEL_DISPLAY` (PDF.lua:77).
pub const MIN_LEVEL_FOR_ITEM_LEVEL: u8 = 10;

/// The paperdoll's slot states from the authoritative equipment.
pub fn paperdoll_slots(
    inventory: &InventoryState,
    cursor_source: Option<ItemLocation>,
) -> Vec<PaperDollSlotView> {
    PAPERDOLL_BUTTONS
        .iter()
        .map(|button| paperdoll_slot(inventory, button.slot, cursor_source))
        .collect()
}

pub fn paperdoll_slot(
    inventory: &InventoryState,
    slot: EquipmentSlot,
    cursor_source: Option<ItemLocation>,
) -> PaperDollSlotView {
    let location = ItemLocation::Equipment(slot);
    let Some(item) = inventory.item_at(location) else {
        return PaperDollSlotView::default();
    };
    PaperDollSlotView {
        icon_fdid: item.icon_fdid,
        quality_border: item.quality.border_color(),
        count: item.count,
        locked: cursor_source == Some(location),
    }
}

/// The 16 slots `GetAverageItemLevel` counts: every slot but shirt and tabard.
const ITEM_LEVEL_SLOTS: [EquipmentSlot; 16] = {
    use EquipmentSlot as S;
    [
        S::Head,
        S::Neck,
        S::Shoulder,
        S::Back,
        S::Chest,
        S::Wrist,
        S::Hands,
        S::Waist,
        S::Legs,
        S::Feet,
        S::Finger1,
        S::Finger2,
        S::Trinket1,
        S::Trinket2,
        S::MainHand,
        S::OffHand,
    ]
};

/// Inventory types that hold both hands: Two-Hand, Ranged, Ranged (right).
const TWO_HANDED: [u8; 3] = [17, 15, 26];

/// `GetAverageItemLevel` "equipped": item levels of [`ITEM_LEVEL_SLOTS`] over 16, a
/// two-handed main hand also counting for the empty off hand. `item` gives
/// `(item_level, inventory_type)` for the owned slot's source and item ID.
pub fn average_equipped_item_level(
    inventory: &InventoryState,
    item: impl Fn(&crate::bag_data::InventorySlot) -> Option<(u16, u8)>,
) -> f32 {
    let level = |slot| {
        inventory
            .item_at(ItemLocation::Equipment(slot))
            .and_then(&item)
    };
    let mut total: u32 = ITEM_LEVEL_SLOTS
        .iter()
        .filter_map(|&slot| level(slot))
        .map(|(item_level, _)| u32::from(item_level))
        .sum();
    if level(EquipmentSlot::OffHand).is_none()
        && let Some((item_level, inventory_type)) = level(EquipmentSlot::MainHand)
        && TWO_HANDED.contains(&inventory_type)
    {
        total += u32::from(item_level);
    }
    total as f32 / ITEM_LEVEL_SLOTS.len() as f32
}

pub fn character_frame_screen(ctx: &SharedContext) -> Element {
    // The chrome below follows thread_skin(); reading the skin rebuilds it on a layout switch.
    let _ = ctx.get::<ActiveSkin>();
    let view = ctx
        .get::<CharacterFrameView>()
        .expect("CharacterFrameView must be in SharedContext");
    let hide = !view.visible;
    let paperdoll = view.tab == CharacterTab::PaperDoll;
    let skin = thread_skin();
    let (width, height) = match skin {
        ActiveSkin::Forever => read_character_layout().size,
        ActiveSkin::Modern => match view.tab {
            CharacterTab::PaperDoll => read_character_layout().size,
            CharacterTab::Reputation | CharacterTab::Skills => {
                reputation::frame_size(read_character_layout().size)
            }
            CharacterTab::Currency => (currency::WIDTH, FRAME_H),
        },
    };
    let title = match view.tab {
        CharacterTab::PaperDoll => &view.title,
        CharacterTab::Reputation => reputation::TITLE,
        CharacterTab::Currency => "Currency",
        CharacterTab::Skills => skills::TITLE,
    };
    let mut children = match thread_skin() {
        ActiveSkin::Modern => window_chrome(FRAME_NAME, (width, height), title, ACTION_CLOSE),
        // Camelot CharacterFrame.xml:403 uses PortraitFrameBaseTemplate, not the rock fill.
        ActiveSkin::Forever => portrait_border(FRAME_NAME, (width, height), title, ACTION_CLOSE),
    };
    children.extend(window_portrait(&PORTRAIT));
    if paperdoll {
        children.extend(paperdoll_frame(view));
    } else if let (CharacterTab::Skills, Some(skills)) = (view.tab, &view.skills) {
        children.extend(reputation::backgrounds());
        children.extend(skills::entries(skills, ctx.scroll_first_row(SKILLS_SCROLL)));
        children.extend(skills::detail(skills.selected.as_ref()));
    } else if view.tab == CharacterTab::Currency {
        children.extend(currency::backgrounds());
        children.extend(currency::entries(
            &view.currencies,
            view.currency_collapsed,
            ctx.scroll_first_row(currency::TOKEN_SCROLL),
        ));
    } else {
        children.extend(reputation::backgrounds());
        children.extend(reputation::entries(
            &view.reputation,
            ctx.scroll_first_row(reputation::REPUTATION_SCROLL),
        ));
        let selected = view
            .reputation
            .iter()
            .find(|row| Some(row.faction_id) == view.selected_reputation);
        children.extend(reputation_detail::detail(selected, ctx));
    }
    children.extend(tabs(view.tab, TabSet::of(view), (width, height)));
    crate::panel_lifecycle::bind_close(
        rsx! {
            r#frame {
                name: {DynName(FRAME_NAME.into())},
                width,
                height,
                strata: FrameStrata::Medium,
                hidden: hide,
                mouse_enabled: true,
                onclick: ACTION_FRAME,
                pos_type: "absolute",
                left: PANEL_LEFT,
                top: PANEL_TOP,
                {children}
            }
        },
        "character",
    )
}

/// The `PaperDollFrame`: pane backgrounds, race backdrop, model scene, level line, stats
/// pane and the paperdoll item buttons.
fn paperdoll_frame(view: &CharacterFrameView) -> Element {
    let mut children = art::inset_backgrounds(view.class_id);
    children.extend(art::race_backdrop(view.race_id));
    children.extend(art::top_background_strip());
    children.extend(art::inner_border());
    children.extend(model_scene_frame());
    children.extend(level_text(&view.level));
    children.extend(stats_pane(
        view.item_level.as_deref(),
        &view.attributes,
        &view.enhancements,
    ));
    children.extend(slots(&view.slots));
    if thread_skin() == ActiveSkin::Forever
        && let Some(ranged) = &view.survival_ranged_slot
    {
        children.extend(slot_button(&SURVIVAL_RANGED_BUTTON, ranged));
    }
    children.extend(art::inset_right_border());
    children
}

/// Styles RSX attributes do not express: the selected tab's art, the paper doll's white
/// title (`characterFrameDisplayInfo.Default.titleColor`; Reputation keeps
/// `NORMAL_FONT_COLOR`) and the desaturated race backdrop (`PaperDollBgDesaturate(true)`).
pub fn apply_character_frame_postsetup(registry: &mut FrameRegistry, tab: CharacterTab) {
    apply_named_chrome(registry, tab);
    if tab != CharacterTab::PaperDoll {
        return;
    }
    let title = format!("{FRAME_NAME}TitleText");
    if let Some(WidgetData::FontString(text)) = widget_mut(registry, &title) {
        text.color = [1.0, 1.0, 1.0, 1.0];
    }
    for quarter in art::MODEL_BACKGROUND_NAMES {
        if let Some(WidgetData::Texture(texture)) = widget_mut(registry, quarter) {
            texture.desaturated = true;
        }
    }
}

/// Name the art emitted by shared helpers without changing other windows.
fn apply_named_chrome(registry: &mut FrameRegistry, tab: CharacterTab) {
    if thread_skin() == ActiveSkin::Modern {
        apply_named_texture(
            registry,
            "CharacterFrameTopTileStreaks",
            "_UI-Frame-TopTileStreaks",
        );
        // A survivor's Tab2 is Skills, everyone else's Reputation.
        let selected_index = match tab {
            CharacterTab::PaperDoll => 1,
            CharacterTab::Reputation | CharacterTab::Skills => 2,
            CharacterTab::Currency => 3,
        };
        for index in 1..=3 {
            if registry
                .get_by_name(&format!("CharacterFrameTab{index}"))
                .is_none()
            {
                continue; // Tab3 is intentionally absent for an empty wallet.
            }
            let prefix = if index == selected_index {
                "uiframe-activetab"
            } else {
                "uiframe-tab"
            };
            for (part, suffix) in [("Left", "left"), ("Middle", "center"), ("Right", "right")] {
                let tile = if part == "Middle" { "_" } else { "" };
                apply_named_texture(
                    registry,
                    &format!("CharacterFrameTab{index}{part}"),
                    &format!("{tile}{prefix}-{suffix}"),
                );
            }
        }
    }
}

fn apply_named_texture(registry: &mut FrameRegistry, node: &str, atlas: &str) {
    let region = resolve_region(atlas, thread_skin())
        .unwrap_or_else(|| panic!("CharacterFrame atlas missing: {atlas}"));
    let AtlasSource::FileDataId(fdid) = region.source else {
        panic!("CharacterFrame chrome is not a DB2 sheet: {atlas}");
    };
    let Some(WidgetData::Texture(texture)) = widget_mut(registry, node) else {
        panic!("CharacterFrame texture missing: {node}");
    };
    texture.source = TextureSource::FileDataId(fdid);
    texture.tex_coords = [region.left, region.right, region.top, region.bottom];
}

fn widget_mut<'a>(registry: &'a mut FrameRegistry, name: &str) -> Option<&'a mut WidgetData> {
    let id = registry.get_by_name(name)?;
    registry.get_mut(id)?.widget_data.as_mut()
}

fn text(
    name: String,
    value: &str,
    rect: (f32, f32, f32, f32),
    (size, color): (f32, &str),
    justify: &str,
) -> Element {
    let (x, y, width, height) = rect;
    rsx! {
        fontstring {
            name: {DynName(name)},
            width,
            height,
            text: value,
            font_object: "GameFontNormal",
            font_size: size,
            font_color: color,
            justify_h: justify,
            pos_type: "absolute",
            left: x,
            top: y,
        }
    }
}

/// The scene frame the host renders the model into; it takes the rotate drag.
fn model_scene_frame() -> Element {
    let (x, y, width, height) = read_character_layout().model;
    rsx! {
        r#frame {
            name: {DynName(MODEL_SCENE.into())},
            width,
            height,
            frame_level: MODEL_SCENE_FRAME_LEVEL,
            mouse_enabled: true,
            onclick: ACTION_MODEL,
            pos_type: "absolute",
            left: x,
            top: y,
        }
    }
}

/// Mainline `CharacterLevelText` is 220×24 at PaperDollFrame TOP -42 and uses
/// `GameFontNormalSmall2` (PDF.xml:460-462; PDF.lua:462-479). Camelot puts its 220×20
/// `PaperDollLevelInfo` in the 398×36 top strip at y=-2 and uses
/// `GameFontNormalMed2Outline` (Camelot/PDF.xml:556-590).
fn level_text(line: &LevelLine) -> Element {
    match thread_skin() {
        ActiveSkin::Modern => modern_level_text(line),
        ActiveSkin::Forever => forever_level_text(line),
    }
}

fn modern_level_text(line: &LevelLine) -> Element {
    let size = 12.0;
    let line_height = 24.0;
    let top = 42.0 - size;
    let (level_width, class_width) = measure_level_parts(line, size);
    let start = FRAME_W / 2.0 - (level_width + class_width) / 2.0;
    let mut children = text(
        "CharacterLevelText".into(),
        &line.level,
        (start, top, level_width + 1.0, line_height),
        (size, NORMAL_FONT_COLOR),
        "LEFT",
    );
    children.extend(text(
        "CharacterLevelTextClass".into(),
        &line.class_text,
        (start + level_width, top, class_width + 1.0, line_height),
        (size, &line.class_color),
        "LEFT",
    ));
    children
}

fn forever_level_text(line: &LevelLine) -> Element {
    let (left, top, width, height) = art::FOREVER_LEVEL_INFO;
    let size = art::FOREVER_LEVEL_FONT_SIZE;
    let (level_width, class_width) = measure_level_parts(line, size);
    let start = (width - level_width - class_width) / 2.0;
    let mut children = outlined_level_text(
        "CharacterLevelText",
        &line.level,
        (start, 0.0, level_width + 1.0, height),
        NORMAL_FONT_COLOR,
    );
    children.extend(outlined_level_text(
        "CharacterLevelTextClass",
        &line.class_text,
        (start + level_width, 0.0, class_width + 1.0, height),
        &line.class_color,
    ));
    rsx! {
        r#frame {
            name: "PaperDollLevelInfo",
            width,
            height,
            strata: FrameStrata::High,
            frame_level: {art::FOREVER_LEVEL_INFO_FRAME_LEVEL},
            pos_type: "absolute",
            left,
            top,
            {children}
        }
    }
}

fn measure_level_parts(line: &LevelLine, size: f32) -> (f32, f32) {
    let measure = |text: &str| {
        measure_text(text, GameFont::FrizQuadrata, size).map_or(0.0, |(width, _)| width)
    };
    (measure(&line.level), measure(&line.class_text))
}

fn outlined_level_text(
    name: &'static str,
    value: &str,
    rect: (f32, f32, f32, f32),
    color: &str,
) -> Element {
    let (left, top, width, height) = rect;
    rsx! {
        fontstring {
            name: {DynName(name.into())},
            width,
            height,
            text: value,
            font: GameFont::FrizQuadrata,
            font_size: {art::FOREVER_LEVEL_FONT_SIZE},
            font_color: color,
            outline: "OUTLINE",
            shadow_color: "0.0,0.0,0.0,1.0",
            shadow_offset: "1.0,-1.0",
            justify_h: "LEFT",
            justify_v: "MIDDLE",
            pos_type: "absolute",
            left,
            top,
        }
    }
}

/// `CharacterStatsPane` (`PaperDollFrame_UpdateStats`, PDF.lua:1912): from level 10
/// `ItemLevelCategory` (TOP 0,-2) and `ItemLevelFrame` below it, then the
/// `AttributesCategory` under the item level frame, or at TOP 0,-2 with -5 between stats
/// below level 10. The Enhancements category follows the last shown stat
/// (`catFrame:SetPoint("TOP", lastAnchor, "BOTTOM", 0, categoryYOffset)`, -11 below level
/// 10). A category hides without a stat (`catFrame:SetShown(numStatInCat > 0)`,
/// PDF.lua:1985). Stat lines number on across categories, as Retail's shared frame pool.
fn stats_pane(
    item_level: Option<&str>,
    attributes: &[StatLine],
    enhancements: &[StatLine],
) -> Element {
    let (stats_x, stats_y, stats_w) = read_character_layout().stats;
    let y = stats_y + 2.0;
    let mut children = Element::default();
    let (mut category_y, stat_gap, category_gap) = match item_level {
        Some(item_level) => {
            children.extend(item_level_frames(item_level, y));
            (y + 40.0 + 29.0, 0.0, 0.0)
        }
        None => (y, 5.0, 11.0),
    };
    let mut first_stat = 1;
    for (name, title, lines) in [
        (
            "CharacterStatsPaneAttributesCategory",
            "Attributes",
            attributes,
        ),
        (
            "CharacterStatsPaneEnhancementsCategory",
            "Enhancements",
            enhancements,
        ),
    ] {
        if lines.is_empty() {
            continue;
        }
        children.extend(category(
            name,
            title,
            stats_x + (stats_w - 197.0) / 2.0,
            category_y,
        ));
        let top = category_y + 40.0 + 2.0;
        children.extend(stat_lines(lines, first_stat, top, stat_gap));
        first_stat += lines.len();
        let count = lines.len() as f32;
        category_y = top + count * 15.0 + (count - 1.0) * stat_gap + category_gap;
    }
    children
}

fn item_level_frames(item_level: &str, y: f32) -> Element {
    let (stats_x, _, stats_w) = read_character_layout().stats;
    let art = art::resolve_art("UI-Character-Info-ItemLevel-Bounce");
    let (w, h) = art.size();
    let mut children = category(
        "CharacterStatsPaneItemLevelCategory",
        "Item Level",
        stats_x + (stats_w - 197.0) / 2.0,
        y,
    );
    let frame_x = stats_x + (stats_w - 187.0) / 2.0;
    let frame_y = y + 40.0;
    let color = match thread_skin() {
        ActiveSkin::Modern => "1.0,1.0,1.0,0.3",
        ActiveSkin::Forever => WHITE, // Camelot CharacterFrame.xml:507 has no alpha override.
    };
    children.extend(atlas(
        "CharacterStatsPaneItemLevelFrameBackground".into(),
        &art,
        (
            frame_x + (187.0 - w) / 2.0,
            frame_y + (29.0 - h) / 2.0,
            w,
            h,
        ),
        color,
    ));
    children.extend(text(
        "CharacterStatsPaneItemLevelFrameValue".into(),
        item_level,
        (frame_x, frame_y + 1.0, 187.0, 29.0),
        (15.0, HIGHLIGHT_FONT_COLOR),
        "CENTER",
    ));
    children
}

/// `CharacterStatFrameTemplate` 187×15 stacked TOP to BOTTOM: `Label`
/// (`GameFontNormalSmall`) LEFT 11, `Value` (`GameFontHighlightSmall`) RIGHT -8, and the
/// `UI-Character-Info-Line-Bounce` band (alpha 0.3) behind every second line.
fn stat_lines(lines: &[StatLine], first: usize, top: f32, gap: f32) -> Element {
    let size = match thread_skin() {
        ActiveSkin::Modern => 10.0,
        ActiveSkin::Forever => 12.0, // Camelot CharacterFrame.xml:112,117; shared Fonts.xml:277.
    };
    let (stats_x, _, stats_w) = read_character_layout().stats;
    let x = stats_x + (stats_w - 187.0) / 2.0;
    let art = art::resolve_art("UI-Character-Info-Line-Bounce");
    let (w, h) = art.size();
    let color = match thread_skin() {
        ActiveSkin::Modern => "1.0,1.0,1.0,0.3",
        ActiveSkin::Forever => WHITE, // Camelot CharacterFrame.xml:105 has no alpha override.
    };
    let mut children = Element::default();
    for (index, line) in lines.iter().enumerate() {
        let y = top + index as f32 * (15.0 + gap);
        let name = format!("CharacterStatsPaneStat{}", first + index);
        if index % 2 == 1 {
            children.extend(atlas(
                format!("{name}Background"),
                &art,
                (x + (187.0 - w) / 2.0, y + (15.0 - h) / 2.0, w, h),
                color,
            ));
        }
        children.extend(text(
            format!("{name}Label"),
            line.label,
            (x + 11.0, y, 187.0 - 19.0, 15.0),
            (size, NORMAL_FONT_COLOR),
            "LEFT",
        ));
        children.extend(text(
            format!("{name}Value"),
            &line.value,
            (x + 11.0, y, 187.0 - 19.0, 15.0),
            (size, HIGHLIGHT_FONT_COLOR),
            "RIGHT",
        ));
    }
    children
}

/// `CharacterStatFrameCategoryTemplate` 197×40: `UI-Character-Info-Title` and its
/// `GameFontHighlight` title CENTER 0,1.
fn category(name: &str, title: &str, x: f32, y: f32) -> Element {
    let art = art::resolve_art("UI-Character-Info-Title");
    let width = match thread_skin() {
        ActiveSkin::Modern => 196.0,
        ActiveSkin::Forever => 197.0, // Camelot CharacterFrame.xml:83-90, both anchors.
    };
    let mut children = atlas(
        format!("{name}Background"),
        &art,
        (x, y, width, 40.0),
        WHITE,
    );
    let font_size = match thread_skin() {
        ActiveSkin::Modern => 13.0,
        ActiveSkin::Forever => 12.0, // GameFontHighlight, shared Fonts.xml:277.
    };
    children.extend(text(
        format!("{name}Title"),
        title,
        (x, y - 1.0, 197.0, 40.0),
        (font_size, HIGHLIGHT_FONT_COLOR),
        "CENTER",
    ));
    children
}

fn slots(views: &[PaperDollSlotView]) -> Element {
    PAPERDOLL_BUTTONS
        .iter()
        .zip(views)
        .flat_map(|(button, view)| slot_button(button, view))
        .collect()
}

/// `PaperDollItemSlotButton{Left,Right,Bottom}Template`: the slot frame art behind the
/// button, the item or empty-slot icon, its quality border and stack count.
fn slot_button(button: &PaperDollButton, view: &PaperDollSlotView) -> Element {
    let (x, y) = button.origin();
    let mut children = art::slot_frame_art(button);
    children.extend(slot_icon(button, view));
    let action = equipment_slot_action(button.slot);
    rsx! {
        r#frame {
            name: {DynName(button.name.into())},
            width: SLOT,
            height: SLOT,
            frame_level: ITEMS_FRAME_LEVEL,
            mouse_enabled: true,
            tooltip_provider: "paperdoll",
            onclick: {action.as_str()},
            pos_type: "absolute",
            left: x,
            top: y,
            {children}
        }
    }
}

fn slot_icon(button: &PaperDollButton, view: &PaperDollSlotView) -> Element {
    let name = button.name;
    let rect = (0.0, 0.0, SLOT, SLOT);
    if view.icon_fdid == 0 {
        return texture(
            format!("{name}IconTexture"),
            button.empty_texture,
            rect,
            FULL,
            WHITE,
        );
    }
    let color = if view.locked {
        crate::bag_frame_component::LOCKED_ICON
    } else {
        WHITE
    };
    let mut children = texture(
        format!("{name}IconTexture"),
        view.icon_fdid,
        rect,
        FULL,
        color,
    );
    if !view.quality_border.is_empty() {
        let border = format!("{name}IconBorder");
        children.extend(texture(
            border,
            WHITE_ICON_FRAME,
            rect,
            FULL,
            view.quality_border,
        ));
    }
    if view.count > 1 {
        children.extend(text(
            format!("{name}Count"),
            &view.count.to_string(),
            (0.0, SLOT - 16.0, SLOT - 5.0, 14.0),
            (14.0, WHITE),
            "RIGHT",
        ));
    }
    children
}

/// Which tabs the frame has: a survivor's Character and Skills, else Character,
/// Reputation and, with discovered entries, Currency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TabSet {
    survivor: bool,
    has_currencies: bool,
}

impl TabSet {
    fn of(view: &CharacterFrameView) -> Self {
        Self {
            survivor: view.skills.is_some(),
            has_currencies: view.has_currencies,
        }
    }

    fn shows(self, tab: CharacterTab) -> bool {
        match tab {
            CharacterTab::PaperDoll => true,
            CharacterTab::Reputation => !self.survivor,
            CharacterTab::Currency => !self.survivor && self.has_currencies,
            CharacterTab::Skills => self.survivor,
        }
    }
}

/// CF.xml: first BOTTOMLEFT11,2; `SetNumTabs` replaces later XML +1 anchors with +3.
/// CF.lua67–73/TokenUI.lua: undiscovered wallets do not expose Currency. A survivor's
/// second tab is Skills.
fn tabs(selected: CharacterTab, set: TabSet, size: (f32, f32)) -> Element {
    if thread_skin() == ActiveSkin::Forever {
        return forever_tabs(selected, size.0, set);
    }
    let definitions = [
        (
            1,
            "Character",
            CharacterTab::PaperDoll,
            ACTION_TAB_CHARACTER,
        ),
        (
            2,
            "Reputation",
            CharacterTab::Reputation,
            ACTION_TAB_REPUTATION,
        ),
        (2, skills::TITLE, CharacterTab::Skills, ACTION_TAB_SKILLS),
        (3, "Currency", CharacterTab::Currency, ACTION_TAB_CURRENCY),
    ];
    let tabs: Vec<_> = definitions
        .into_iter()
        .filter(|(_, _, which, _)| set.shows(*which))
        .map(|(id, title, which, action)| {
            PanelTab::new(
                format!("CharacterFrameTab{id}"),
                title,
                action,
                which == selected,
            )
        })
        .collect();
    panel_tabs(
        &tabs,
        (11.0, size.1 - 2.0),
        PanelTabResize::default(),
        ui_toolkit::tab_art::TabLayout::Panel,
    )
}

/// Forever `CharacterFrameModeSideTabTemplate` tabs backed by the supported Character states.
fn forever_tabs(selected: CharacterTab, frame_width: f32, set: TabSet) -> Element {
    const ICON_SIZE: f32 = 50.0;
    const ICON_CENTER_OFFSET_X: f32 = -3.0;
    const TAB_ART_VERTICAL_TRIM: f32 = 5.0;
    const FIRST_TAB_TOP: f32 = 30.0;
    const TAB_VERTICAL_GAP: f32 = 2.0;
    const ICON_TEX_COORDS: &str = "0.03125,0.96875,0.03125,0.96875";
    let background = art::resolve_art("common-sidetab");
    let (width, art_height) = background.size();
    let height = art_height - TAB_ART_VERTICAL_TRIM;
    let icon_left = (width - ICON_SIZE) / 2.0 + ICON_CENTER_OFFSET_X;
    let icon_top = (height - ICON_SIZE) / 2.0;
    [
        (
            1,
            "Character",
            CharacterTab::PaperDoll,
            ACTION_TAB_CHARACTER,
            None,
        ),
        (
            2,
            "Reputation",
            CharacterTab::Reputation,
            ACTION_TAB_REPUTATION,
            Some(819_7103),
        ),
        (
            3,
            skills::TITLE,
            CharacterTab::Skills,
            ACTION_TAB_SKILLS,
            Some(skills::SKILLS_TAB_ICON),
        ),
        (
            5,
            "Currency",
            CharacterTab::Currency,
            ACTION_TAB_CURRENCY,
            Some(819_7078),
        ),
    ]
    .into_iter()
    .filter(|(_, _, tab, _, _)| set.shows(*tab))
    .enumerate()
    .flat_map(|(position, (index, tooltip, tab, action, icon_fdid))| {
        let name = format!("CharacterFrameTab{index}");
        let top = FIRST_TAB_TOP + position as f32 * (height + TAB_VERTICAL_GAP);
        let mut children = atlas(
            format!("{name}Background"),
            &background,
            (0.0, (height - art_height) / 2.0, width, art_height),
            WHITE,
        );
        if let Some(fdid) = icon_fdid {
            children.extend(masked(
                art::texture(
                    format!("{name}Icon"),
                    fdid,
                    (icon_left, icon_top, ICON_SIZE, ICON_SIZE),
                    ICON_TEX_COORDS,
                    WHITE,
                ),
                IconMask::SideTab,
            ));
        } else {
            children.extend(rsx! {
                r#frame {
                    name: {DynName(MODE_TAB_PORTRAIT.frame.into())},
                    width: MODE_TAB_PORTRAIT.rect.2,
                    height: MODE_TAB_PORTRAIT.rect.3,
                    pos_type: "absolute",
                    left: MODE_TAB_PORTRAIT.rect.0,
                    top: MODE_TAB_PORTRAIT.rect.1,
                }
            });
        }
        if tab == selected {
            children.extend(atlas(
                format!("{name}Selected"),
                &art::resolve_art("common-sidetab-selected"),
                (0.0, (height - art_height) / 2.0, width, art_height),
                WHITE,
            ));
        }
        rsx! {
            button {
                name: {DynName(name)},
                width,
                height,
                button_default_skin: false,
                button_atlas_highlight: "common-sidetab-hover",
                mouse_enabled: true,
                onclick: action,
                tooltip_title: tooltip,
                tooltip_anchor: "ANCHOR_RIGHT",
                tooltip_offset_x: -4.0,
                tooltip_offset_y: -4.0,
                pos_type: "absolute",
                left: frame_width,
                top,
                {children}
            }
        }
    })
    .collect()
}
