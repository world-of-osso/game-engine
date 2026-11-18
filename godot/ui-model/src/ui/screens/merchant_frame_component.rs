//! Retail `MerchantFrame` (Blizzard_UIPanels_Game/Mainline/MerchantFrame.xml, cited
//! as MF.xml): 336×444 `ButtonFrameTemplate` window with the 10-item merchant page
//! (12 on the buyback tab), paging, repair buttons, the last-sold buyback slot, the
//! player's money and the Merchant/Buyback tabs. Positions are top-left offsets in
//! frame space converted from the XML anchors; docs/specs/merchant-frame.md lists them.

use ui_toolkit::rsx;
use ui_toolkit::screen::SharedContext;
use ui_toolkit::text_measure::measure_text;
use ui_toolkit::widget_def::Element;
use ui_toolkit::widgets::font_string::GameFont;

use crate::ui::screens::inworld_unit_frames_component::PortraitSlot;
use crate::ui::screens::inworld_unit_frames_component::inworld_unit_frames_art::AtlasArt;
use crate::ui::screens::quest_art::{
    DynName, NORMAL_FONT_COLOR, atlas_texture, window_chrome, window_portrait,
    window_portrait_slot, window_portrait_texture,
};
use crate::ui::strata::FrameStrata;

pub const FRAME_NAME: &str = "MerchantFrame";
/// MerchantFrame.lua145–174: observe the session before native UI sync.
pub const LIFECYCLE_SOUNDS: ui_toolkit::lifecycle::LifecycleSounds =
    ui_toolkit::lifecycle::LifecycleSounds {
        on_show: Some(game_engine_core::ui_sound_kits::IG_CHARACTER_INFO_OPEN),
        on_hide: Some(game_engine_core::ui_sound_kits::IG_CHARACTER_INFO_CLOSE),
        on_enter: None,
        on_click: None,
    };
/// MF.xml:92 `<Size x="336" y="444"/>`.
pub const FRAME_W: f32 = 336.0;
pub const FRAME_H: f32 = 444.0;

/// `MerchantFramePortrait`: `MerchantFrame:SetPortraitToUnit("npc")` (MF.lua:269); the
/// host renders the vendor's portrait (`MerchantSession::portrait_unit`) into it.
pub const PORTRAIT: PortraitSlot = window_portrait_slot("MerchantFramePortrait");

pub const ACTION_CLOSE: &str = "merchant_close";
pub const ACTION_PAGE_PREV: &str = "merchant_page_prev";
pub const ACTION_PAGE_NEXT: &str = "merchant_page_next";
pub const ACTION_TAB_MERCHANT: &str = "merchant_tab:merchant";
pub const ACTION_TAB_BUYBACK: &str = "merchant_tab:buyback";
pub const ACTION_REPAIR_ALL: &str = "merchant_repair_all";
/// `MerchantGuildBankRepairButton`: `RepairAllItems(true)` (MF.xml:318-397).
pub const ACTION_GUILD_REPAIR: &str = "merchant_guild_repair";
/// `MerchantRepairItemButton`: toggles the repair cursor (MF.xml:305-313).
pub const ACTION_REPAIR_ITEM: &str = "merchant_repair_item";
pub const ACTION_BUYBACK_LAST: &str = "merchant_buyback_last";
pub const ACTION_SELL_ALL_JUNK: &str = "merchant_sell_all_junk";
/// The frame outside its buttons: a cursor item dropped there is sold
/// (`OnMouseUp` → `PickupMerchantItem(0)`, MF.xml:620-628).
pub const ACTION_FRAME: &str = "merchant_frame";
/// `merchant_item:<index on the page>`.
pub const ACTION_ITEM_PREFIX: &str = "merchant_item:";

/// `MerchantItemTemplate` 153×44 (MF.xml:3-4).
const CELL_W: f32 = 153.0;
const CELL_H: f32 = 44.0;
/// Item1 TOPLEFT 11,-69; Item2 at Item1 TOPRIGHT +12 (MF.xml:127-186).
const CELL_LEFT: [f32; 2] = [11.0, 176.0];
const CELL_TOP: f32 = 69.0;
/// Rows step by the cell height plus 8 (merchant) or 15 (buyback, MF.lua:516).
const MERCHANT_ROW_STEP: f32 = CELL_H + 8.0;
const BUYBACK_ROW_STEP: f32 = CELL_H + 15.0;
const ITEM_BUTTON: f32 = 37.0;

const EMPTY_SLOT: u32 = 130_766; // Interface\Buttons\UI-EmptySlot
const LABEL_SLOTS: u32 = 136_423; // Interface\MerchantFrame\UI-Merchant-LabelSlots
const QUICKSLOT: u32 = 130_841; // Interface\Buttons\UI-Quickslot2
const PAGE_BUTTON_BG: u32 = 130_822; // Interface\Buttons\UI-PageButton-Background
const PREV_PAGE_UP: u32 = 130_869; // UI-SpellbookIcon-PrevPage-Up
const PREV_PAGE_DISABLED: u32 = 130_867;
const NEXT_PAGE_UP: u32 = 130_866; // UI-SpellbookIcon-NextPage-Up
const NEXT_PAGE_DISABLED: u32 = 130_864;
const INSET_BG: u32 = 374_154; // Interface\FrameGeneral\UI-Background-Marble
const MONEY_EDGE: u32 = 525_911; // Interface\Common\Moneyframe (ThinGoldEdgeTemplate)
const BUTTON_HIGHLIGHT: u32 = 130_718; // Interface\Buttons\ButtonHilight-Square

/// UiTextureAtlas `interface/merchantframe/merchant.blp` 512×256.
const MERCHANT_ATLAS: (u32, (f32, f32)) = (5_222_222, (512.0, 256.0));
const fn merchant_art(rect: (f32, f32, f32, f32)) -> AtlasArt {
    AtlasArt {
        fdid: MERCHANT_ATLAS.0,
        atlas: MERCHANT_ATLAS.1,
        rect,
    }
}
/// `UI-Merchant-BotFrame` 332×61.
const BOT_FRAME: AtlasArt = merchant_art((1.0, 333.0, 1.0, 62.0));
/// `SpellIcon-256x256-RepairAll`.
const REPAIR_ALL_ICON: AtlasArt = merchant_art((1.0, 73.0, 138.0, 210.0));
/// `SpellIcon-256x256-RepairAllGuild` (UiTextureAtlasMember 23481).
const GUILD_REPAIR_ICON: AtlasArt = merchant_art((75.0, 147.0, 138.0, 210.0));
/// `SpellIcon-256x256-Repair`.
const REPAIR_ICON: AtlasArt = merchant_art((75.0, 147.0, 64.0, 136.0));
/// `SpellIcon-256x256-SellJunk`.
const SELL_JUNK_ICON: AtlasArt = merchant_art((1.0, 73.0, 64.0, 136.0));
/// `common-icon-undo`, atlas 3487944 2048×1024.
const UNDO_ICON: AtlasArt = AtlasArt {
    fdid: 3_487_944,
    atlas: (2048.0, 1024.0),
    rect: (775.0, 1031.0, 259.0, 515.0),
};
/// `coin-gold/silver/copper` (members `coin-*-20x20`), atlas 1667824 256×128.
const COIN_ATLAS: (u32, (f32, f32)) = (1_667_824, (256.0, 128.0));
const fn coin(left: f32) -> AtlasArt {
    AtlasArt {
        fdid: COIN_ATLAS.0,
        atlas: COIN_ATLAS.1,
        rect: (left, left + 20.0, 1.0, 21.0),
    }
}
const COIN_GOLD: AtlasArt = coin(197.0);
const COIN_SILVER: AtlasArt = coin(219.0);
const COIN_COPPER: AtlasArt = coin(175.0);

const HIGHLIGHT_FONT_COLOR: &str = "1.0,1.0,1.0,1.0";
const GRAY_FONT_COLOR: &str = "0.5,0.5,0.5,1.0";
const WHITE: &str = "1.0,1.0,1.0,1.0";

/// How an item cell is tinted (MerchantFrame.lua:362-390).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CellTint {
    #[default]
    Normal,
    /// Not usable by the player: red slot and icon.
    Unusable,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct MerchantCell {
    pub name: String,
    pub name_color: &'static str,
    pub icon_fdid: u32,
    /// Stack count shown on the button when above 1.
    pub count: u32,
    /// Limited stock, shown as `(%d)`.
    pub stock: Option<u32>,
    /// Copper (ordinary vendors only).
    pub price: u64,
    /// A survival item value, shown at `$parentAltCurrencyFrame` instead of coins.
    pub barter_value: Option<u32>,
    pub extra_costs: Vec<shared::protocol::VendorCost>,
    /// `canAfford == false` greys the price (MF.lua:316).
    pub price_gray: bool,
    pub tint: CellTint,
    pub action: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct MerchantFrameState {
    pub visible: bool,
    pub title: String,
    pub buyback_tab: bool,
    /// Survival stock has no coin, buyback, selling or repair services.
    pub barter: bool,
    pub cells: Vec<MerchantCell>,
    /// `MERCHANT_PAGE_NUMBER` text; `None` hides paging (10 items or fewer).
    pub page_text: Option<String>,
    pub prev_enabled: bool,
    pub next_enabled: bool,
    /// Repair buttons: `None` when the NPC can't repair; `Some(enabled)`.
    pub repair: Option<bool>,
    /// `InRepairMode()`: `MerchantRepairItemButton` keeps its highlight locked (MF.lua:136-142).
    pub repair_mode: bool,
    /// `CanGuildBankRepair()`: `MerchantGuildBankRepairButton` shows beside Repair All.
    pub guild_repair: bool,
    /// Most recent sale for `MerchantBuyBackItem` on the merchant tab.
    pub last_buyback: Option<MerchantCell>,
    pub money: u64,
    /// `MerchantSellAllJunkButton` enabled: a junk item is in the bags
    /// (`C_MerchantFrame.GetNumJunkItems() > 0`, MF.lua:196-198).
    pub has_junk: bool,
}

/// Retail MF.lua:508 `SetPortraitToAsset("Interface\\MerchantFrame\\UI-BuyBack-Icon")`
/// into the same `CircleMask`ed portrait (SharedUIPanelTemplates.xml:551-574).
fn merchant_portrait(buyback: bool) -> Element {
    if buyback {
        window_portrait_texture(
            &window_portrait_slot("MerchantBuybackPortraitIcon"),
            136_417,
        )
    } else {
        window_portrait(&PORTRAIT)
    }
}

pub fn merchant_frame_screen(ctx: &SharedContext) -> Element {
    let state = ctx
        .get::<MerchantFrameState>()
        .expect("MerchantFrameState must be in SharedContext");
    let hide = !state.visible;
    let mut children = window_chrome(FRAME_NAME, (FRAME_W, FRAME_H), &state.title, ACTION_CLOSE);
    children.extend(merchant_portrait(state.buyback_tab));
    children.extend(inset());
    children.extend(cells(state));
    if !state.buyback_tab {
        children.extend(merchant_tab_extras(state));
    }
    if !state.barter {
        children.extend(money_bar(state.money));
    }
    children.extend(tabs(state.buyback_tab, state.barter));
    crate::panel_lifecycle::bind_close(
        rsx! {
            r#frame {
                name: {DynName(FRAME_NAME.into())},
                lifecycle_on_show: {LIFECYCLE_SOUNDS.on_show.unwrap()},
                lifecycle_on_hide: {LIFECYCLE_SOUNDS.on_hide.unwrap()},
                width: FRAME_W,
                height: FRAME_H,
                strata: FrameStrata::Dialog,
                hidden: hide,
                mouse_enabled: true,
                onclick: ACTION_FRAME,
                pos_type: "absolute",
                left: 16.0,
                top: 104.0,
                {children}
            }
        },
        "merchant",
    )
}

fn texture(name: String, fdid: u32, rect: (f32, f32, f32, f32), color: &str) -> Element {
    let (x, y, width, height) = rect;
    rsx! {
        texture {
            name: {DynName(name)},
            width,
            height,
            texture_fdid: fdid,
            vertex_color: color,
            pos_type: "absolute",
            left: x,
            top: y,
        }
    }
}

struct Text<'a> {
    name: String,
    text: &'a str,
    rect: (f32, f32, f32, f32),
    font: GameFont,
    size: f32,
    color: &'a str,
    justify: &'a str,
}

fn text(t: Text) -> Element {
    let (x, y, width, height) = t.rect;
    rsx! {
        fontstring {
            name: {DynName(t.name)},
            width,
            height,
            text: t.text,
            font_object: "GameFontNormal",
            font: t.font,
            font_size: t.size,
            font_color: t.color,
            justify_h: t.justify,
            pos_type: "absolute",
            left: x,
            top: y,
        }
    }
}

/// `Inset` (InsetFrameTemplate) TOPLEFT 4,-60 / BOTTOMRIGHT -6,26.
fn inset() -> Element {
    texture(
        format!("{FRAME_NAME}InsetBg"),
        INSET_BG,
        (4.0, 60.0, FRAME_W - 10.0, FRAME_H - 86.0),
        WHITE,
    )
}

fn cells(state: &MerchantFrameState) -> Element {
    let step = if state.buyback_tab {
        BUYBACK_ROW_STEP
    } else {
        MERCHANT_ROW_STEP
    };
    let slots = if state.buyback_tab { 12 } else { 10 };
    (0..slots)
        .flat_map(|index| {
            let origin = (CELL_LEFT[index % 2], CELL_TOP + (index / 2) as f32 * step);
            item_cell(index, origin, state.cells.get(index))
        })
        .collect()
}

/// One `MerchantItemTemplate`; an empty cell keeps its dimmed slot art (MF.lua:399).
fn item_cell(index: usize, (x, y): (f32, f32), cell: Option<&MerchantCell>) -> Element {
    let prefix = format!("MerchantItem{}", index + 1);
    let (slot_color, label_color) = match cell.map(|cell| cell.tint) {
        None => ("0.4,0.4,0.4,1.0", "0.5,0.5,0.5,1.0"),
        Some(CellTint::Unusable) => ("1.0,0.0,0.0,1.0", "1.0,0.0,0.0,1.0"),
        Some(CellTint::Normal) => (WHITE, "0.5,0.5,0.5,1.0"),
    };
    let mut children = texture(
        format!("{prefix}SlotTexture"),
        EMPTY_SLOT,
        (-13.0, -13.0, 64.0, 64.0),
        slot_color,
    );
    children.extend(texture(
        format!("{prefix}NameFrame"),
        LABEL_SLOTS,
        (42.0, -2.0, 128.0, 78.0),
        label_color,
    ));
    if let Some(cell) = cell {
        children.extend(item_contents(&prefix, cell));
    }
    let action = cell.map_or("", |cell| cell.action.as_str());
    rsx! {
        r#frame {
            name: {DynName(prefix)},
            width: CELL_W,
            height: CELL_H,
            onclick: action,
            mouse_enabled: true,
            tooltip_provider: "merchant",
            pos_type: "absolute",
            left: x,
            top: y,
            {children}
        }
    }
}

fn item_contents(prefix: &str, cell: &MerchantCell) -> Element {
    let icon_color = match cell.tint {
        CellTint::Unusable => "0.9,0.0,0.0,1.0",
        CellTint::Normal => WHITE,
    };
    let mut children = item_button(&format!("{prefix}ItemButton"), cell, 1.0, icon_color);
    // `Name` 100×30, LEFT to the slot's RIGHT -5,7 (MF.xml:19-23).
    children.extend(text(Text {
        name: format!("{prefix}Name"),
        text: &cell.name,
        rect: (46.0, -3.0, 100.0, 30.0),
        font: GameFont::FrizQuadrata,
        size: 10.0,
        color: cell.name_color,
        justify: "LEFT",
    }));
    if let Some(value) = cell.barter_value {
        children.extend(barter_cost(prefix, value));
        return children;
    }
    // `$parentMoneyFrame` BOTTOMLEFT to NameFrame BOTTOMLEFT 2,31 (MF.xml:72-81).
    if cell.price > 0 || cell.extra_costs.is_empty() {
        children.extend(money(
            &format!("{prefix}MoneyFrame"),
            cell.price,
            (44.0, 45.0),
            MoneyAlign::Left,
            cell.price_gray,
        ));
    }
    children.extend(alternate_costs(prefix, cell));
    children
}

/// MF.xml:72-81, the alternate-cost anchor. No currency texture for a barter value.
fn barter_cost(prefix: &str, value: u32) -> Element {
    text(Text {
        name: format!("{prefix}AltCurrencyFrameValue"),
        text: &format!("Value: {value}"),
        rect: (44.0, 31.0, 100.0, MONEY_H),
        font: GameFont::ArialNarrow,
        size: MONEY_FONT_SIZE,
        color: WHITE,
        justify: "LEFT",
    })
}

/// SmallAlternateCurrencyFrameTemplate:13px denominations,4px between them.
fn alternate_costs(prefix: &str, cell: &MerchantCell) -> Element {
    let mut left = if cell.price > 0 {
        44.0 + money_width(cell.price) + 4.0
    } else {
        42.0
    };
    let color = if cell.price_gray {
        GRAY_FONT_COLOR
    } else {
        WHITE
    };
    let mut children = Vec::new();
    for (index, cost) in cell.extra_costs.iter().enumerate() {
        let name = format!("{prefix}AltCurrencyFrameItem{}", index + 1);
        let digits = cost.amount.to_string();
        let width = measure_text(&digits, GameFont::ArialNarrow, MONEY_FONT_SIZE)
            .expect("alternate currency number font")
            .0
            .ceil();
        children.extend(text(Text {
            name: format!("{name}Text"),
            text: &digits,
            rect: (left, 31.0, width + 1.0, MONEY_H),
            font: GameFont::ArialNarrow,
            size: MONEY_FONT_SIZE,
            color,
            justify: "LEFT",
        }));
        children.extend(texture(
            format!("{name}Texture"),
            cost.icon_file_data_id,
            (left + width + 1.0, 31.5, COIN_SIZE, COIN_SIZE),
            WHITE,
        ));
        left += width + 1.0 + COIN_SIZE + 4.0;
    }
    children
}

/// Intrinsic `ItemButton` 37×37 scaled by `scale`: icon, UI-Quickslot2 normal
/// texture, `Count` BOTTOMRIGHT -5,2 and `Stock` TOPLEFT 0,-2.
fn item_button(prefix: &str, cell: &MerchantCell, scale: f32, icon_color: &str) -> Element {
    let size = ITEM_BUTTON * scale;
    let mut children = texture(
        format!("{prefix}Icon"),
        cell.icon_fdid,
        (0.0, 0.0, size, size),
        icon_color,
    );
    let quick = 64.0 * scale;
    children.extend(texture(
        format!("{prefix}NormalTexture"),
        QUICKSLOT,
        (
            (size - quick) / 2.0,
            (size - quick) / 2.0 + scale,
            quick,
            quick,
        ),
        icon_color,
    ));
    if cell.count > 1 {
        children.extend(text(Text {
            name: format!("{prefix}Count"),
            text: &cell.count.to_string(),
            rect: (0.0, size - 16.0, size - 5.0, 14.0),
            font: GameFont::ArialNarrow,
            size: 14.0,
            color: WHITE,
            justify: "RIGHT",
        }));
    }
    if let Some(stock) = cell.stock {
        children.extend(text(Text {
            name: format!("{prefix}Stock"),
            text: &format!("({stock})"),
            rect: (0.0, 2.0, size, 14.0),
            font: GameFont::ArialNarrow,
            size: 14.0,
            color: NORMAL_FONT_COLOR,
            justify: "LEFT",
        }));
    }
    children
}

/// Paging, repair buttons, the last-sold buyback slot and the bottom border.
fn merchant_tab_extras(state: &MerchantFrameState) -> Element {
    // `MerchantFrameBottomLeftBorder` 334×61 at BOTTOMLEFT 1,26 (MF.xml:118-122).
    let mut children = atlas_texture(
        format!("{FRAME_NAME}BottomLeftBorder"),
        &BOT_FRAME,
        (1.0, FRAME_H - 26.0 - 61.0, 334.0, 61.0),
    );
    if let Some(page_text) = &state.page_text {
        children.extend(paging(page_text, state.prev_enabled, state.next_enabled));
    }
    if state.barter {
        return children;
    }
    let layout = state.repair.map(|_| RepairLayout::new(state.guild_repair));
    if let (Some(enabled), Some(layout)) = (state.repair, &layout) {
        children.extend(repair_buttons(layout, enabled, state.repair_mode));
    }
    children.extend(sell_all_junk_button(layout.as_ref(), state.has_junk));
    children.extend(buyback_slot(state.last_buyback.as_ref()));
    children
}

/// Prev/Next 32×32 centred at BOTTOMLEFT 25,96 and 310,96; `MerchantPageText`
/// BOTTOM 0,86 (MF.xml:110-114, 520-574).
fn paging(page_text: &str, prev: bool, next: bool) -> Element {
    let y = FRAME_H - 96.0 - 16.0;
    let mut children = page_button(
        "MerchantPrevPageButton",
        9.0,
        y,
        prev,
        PREV_PAGE_UP,
        PREV_PAGE_DISABLED,
        ACTION_PAGE_PREV,
    );
    children.extend(page_button(
        "MerchantNextPageButton",
        294.0,
        y,
        next,
        NEXT_PAGE_UP,
        NEXT_PAGE_DISABLED,
        ACTION_PAGE_NEXT,
    ));
    let label = |name: &str, x: f32, justify: &str, value: &str| {
        text(Text {
            name: name.into(),
            text: value,
            rect: (x, y + 9.0, 40.0, 14.0),
            font: GameFont::FrizQuadrata,
            size: 10.0,
            color: NORMAL_FONT_COLOR,
            justify,
        })
    };
    children.extend(label("MerchantPrevPageButtonText", 41.0, "LEFT", "Prev"));
    children.extend(label("MerchantNextPageButtonText", 251.0, "RIGHT", "Next"));
    children.extend(text(Text {
        name: "MerchantPageText".into(),
        text: page_text,
        rect: (FRAME_W / 2.0 - 52.0, FRAME_H - 86.0 - 14.0, 104.0, 14.0),
        font: GameFont::FrizQuadrata,
        size: 12.0,
        color: NORMAL_FONT_COLOR,
        justify: "CENTER",
    }));
    children
}

fn page_button(
    name: &str,
    x: f32,
    y: f32,
    enabled: bool,
    up: u32,
    disabled: u32,
    action: &str,
) -> Element {
    let action = if enabled { action } else { "" };
    let art = if enabled { up } else { disabled };
    let mut children = texture(
        format!("{name}Background"),
        PAGE_BUTTON_BG,
        (0.0, -1.0, 32.0, 32.0),
        WHITE,
    );
    children.extend(texture(
        format!("{name}Normal"),
        art,
        (0.0, 0.0, 32.0, 32.0),
        WHITE,
    ));
    rsx! {
        r#frame {
            name: {DynName(name.into())},
            width: 32.0,
            height: 32.0,
            onclick: action,
            mouse_enabled: true,
            pos_type: "absolute",
            left: x,
            top: y,
            {children}
        }
    }
}

/// The 36×36 service buttons along the bottom edge (BOTTOMRIGHT at BOTTOMLEFT …,33).
const SERVICE_Y: f32 = FRAME_H - 33.0 - 36.0;
const SERVICE_SIZE: f32 = 36.0;

/// `MerchantFrame_UpdateRepairButtons` (MF.lua:933-960): left edges of the repair
/// buttons and the right edge of Sell All Junk at a repairer.
struct RepairLayout {
    repair_all: f32,
    repair_item: f32,
    /// `MerchantGuildBankRepairButton` when `CanGuildBankRepair()`.
    guild: Option<f32>,
    sell_junk_right: f32,
}

impl RepairLayout {
    fn new(guild: bool) -> Self {
        if guild {
            // RepairAll BOTTOMRIGHT at BOTTOMLEFT 96,33; RepairItem RIGHT at its LEFT -9;
            // SellJunk RIGHT at its LEFT +128; the guild button LEFT at its RIGHT +8 (MF.xml:320-322).
            let repair_all = 96.0 - SERVICE_SIZE;
            Self {
                repair_all,
                repair_item: repair_all - 9.0 - SERVICE_SIZE,
                guild: Some(96.0 + 8.0),
                sell_junk_right: repair_all + 128.0,
            }
        } else {
            // RepairAll at 118,33; RepairItem LEFT -8; SellJunk LEFT +80.
            let repair_all = 118.0 - SERVICE_SIZE;
            Self {
                repair_all,
                repair_item: repair_all - 8.0 - SERVICE_SIZE,
                guild: None,
                sell_junk_right: repair_all + 80.0,
            }
        }
    }
}

struct ServiceButton<'a> {
    name: &'a str,
    x: f32,
    icon: &'a AtlasArt,
    enabled: bool,
    action: &'a str,
    /// `LockHighlight` (`Some(true)`) for a button with a `ButtonHilight-Square`.
    highlight: Option<bool>,
}

/// `MerchantRepairAllButton`, `MerchantRepairItemButton` and, for a guild repairer,
/// `MerchantGuildBankRepairButton`, all 36×36. The guild button is enabled with Repair
/// All (`GetRepairAllCost`, MF.lua:922-931); the item button is always enabled and its
/// highlight stays lit in repair mode.
fn repair_buttons(layout: &RepairLayout, enabled: bool, repair_mode: bool) -> Element {
    let mut children = service_button(ServiceButton {
        name: "MerchantRepairAllButton",
        x: layout.repair_all,
        icon: &REPAIR_ALL_ICON,
        enabled,
        action: ACTION_REPAIR_ALL,
        highlight: None,
    });
    children.extend(service_button(ServiceButton {
        name: "MerchantRepairItemButton",
        x: layout.repair_item,
        icon: &REPAIR_ICON,
        enabled: true,
        action: ACTION_REPAIR_ITEM,
        highlight: Some(repair_mode),
    }));
    if let Some(x) = layout.guild {
        children.extend(service_button(ServiceButton {
            name: "MerchantGuildBankRepairButton",
            x,
            icon: &GUILD_REPAIR_ICON,
            enabled,
            action: ACTION_GUILD_REPAIR,
            highlight: None,
        }));
    }
    children
}

/// `MerchantSellAllJunkButton` 36×36: placed by the repair layout at a repairer
/// (MF.lua:943-946), else BOTTOMRIGHT at BOTTOMRIGHT -148,33 (MF.lua:954).
fn sell_all_junk_button(repair: Option<&RepairLayout>, enabled: bool) -> Element {
    let right = repair.map_or(FRAME_W - 148.0, |layout| layout.sell_junk_right);
    service_button(ServiceButton {
        name: "MerchantSellAllJunkButton",
        x: right - SERVICE_SIZE,
        icon: &SELL_JUNK_ICON,
        enabled,
        action: ACTION_SELL_ALL_JUNK,
        highlight: None,
    })
}

fn service_button(button: ServiceButton) -> Element {
    let name = button.name;
    let action = if button.enabled { button.action } else { "" };
    // Disabled buttons desaturate their icon (MF.lua:909-931).
    let icon_color = if button.enabled {
        WHITE
    } else {
        "0.4,0.4,0.4,1.0"
    };
    let mut children = texture(
        format!("{name}Slot"),
        EMPTY_SLOT,
        (-13.0, -14.0, 64.0, 64.0),
        WHITE,
    );
    let icon = button.icon;
    let coords = icon.tex_coords(1.0);
    children.extend(rsx! {
        texture {
            name: {DynName(format!("{name}Icon"))},
            width: 36.0,
            height: 36.0,
            texture_fdid: {icon.fdid},
            tex_coords: {coords.as_str()},
            vertex_color: icon_color,
            pos_type: "absolute",
            left: 0.0,
            top: 0.0,
        }
    });
    if let Some(lit) = button.highlight {
        let unlit = !lit;
        children.extend(rsx! {
            texture {
                name: {DynName(format!("{name}Highlight"))},
                width: 36.0,
                height: 36.0,
                texture_fdid: BUTTON_HIGHLIGHT,
                // MerchantFrame.xml:316 HighlightTexture alphaMode="ADD".
                blend_mode: "ADD",
                hidden: unlit,
                pos_type: "absolute",
                left: 0.0,
                top: 0.0,
            }
        });
    }
    rsx! {
        r#frame {
            name: {DynName(name.into())},
            width: 36.0,
            height: 36.0,
            onclick: action,
            mouse_enabled: true,
            tooltip_provider: "merchant_button",
            pos_type: "absolute",
            left: {button.x},
            top: SERVICE_Y,
            {children}
        }
    }
}

/// `MerchantBuyBackItem` 115×37 at MerchantItem10 BOTTOMLEFT 30,-53 (MF.xml:402-486):
/// the most recent sale on a 0.65-scale button with the undo arrow.
fn buyback_slot(last: Option<&MerchantCell>) -> Element {
    let (x, y) = (
        CELL_LEFT[1] + 30.0,
        CELL_TOP + 4.0 * MERCHANT_ROW_STEP + CELL_H + 53.0,
    );
    let name = "MerchantBuyBackItem";
    let mut children = texture(
        format!("{name}SlotTexture"),
        EMPTY_SLOT,
        (-13.0, -13.0, 64.0, 64.0),
        WHITE,
    );
    let button = ITEM_BUTTON * 0.65;
    match last {
        Some(cell) => {
            children.extend(item_button(&format!("{name}ItemButton"), cell, 0.65, WHITE));
            children.extend(text(Text {
                name: format!("{name}Name"),
                text: &cell.name,
                rect: (46.0, 1.0, 70.0, 35.0),
                font: GameFont::FrizQuadrata,
                size: 10.0,
                color: cell.name_color,
                justify: "LEFT",
            }));
            children.extend(money(
                &format!("{name}MoneyFrame"),
                cell.price,
                (42.0, 36.0),
                MoneyAlign::Left,
                cell.price_gray,
            ));
        }
        None => {
            // `UndoFrame.Arrow` desaturated while nothing was sold.
            let coords = UNDO_ICON.tex_coords(1.0);
            children.extend(rsx! {
                texture {
                    name: {DynName(format!("{name}UndoArrow"))},
                    width: 20.0,
                    height: 20.0,
                    texture_fdid: {UNDO_ICON.fdid},
                    tex_coords: {coords.as_str()},
                    vertex_color: "0.5,0.5,0.5,1.0",
                    pos_type: "absolute",
                    left: {(button - 20.0) / 2.0},
                    top: {(button - 20.0) / 2.0 + 1.0},
                }
            });
        }
    }
    let action = if last.is_some() {
        ACTION_BUYBACK_LAST
    } else {
        ""
    };
    rsx! {
        r#frame {
            name: {DynName(name.into())},
            width: 115.0,
            height: 37.0,
            onclick: action,
            mouse_enabled: true,
            tooltip_provider: "merchant_button",
            pos_type: "absolute",
            left: x,
            top: y,
            {children}
        }
    }
}

/// `MerchantMoneyBg` (ThinGoldEdgeTemplate, UIPanelTemplates.xml:1314: 7 px caps and a
/// stretched middle cut from Interface\Common\Moneyframe) at BOTTOMRIGHT −7,6 ..
/// −166,25, and `MerchantMoneyFrame` at BOTTOMRIGHT −4,8 when the vendor sells for no
/// currency.
fn money_bar(copper: u64) -> Element {
    let (x, y, width, height) = (FRAME_W - 166.0, FRAME_H - 25.0, 159.0, 19.0);
    let piece = |name: &str, coords: &str, rect: (f32, f32, f32, f32)| {
        let (px, py, pw, ph) = rect;
        rsx! {
            texture {
                name: {DynName(format!("MerchantMoneyBg{name}"))},
                width: pw,
                height: ph,
                texture_fdid: MONEY_EDGE,
                tex_coords: coords,
                pos_type: "absolute",
                left: px,
                top: py,
            }
        }
    };
    let mut children = piece(
        "Left",
        "0.953125,0.9921875,0.0,0.296875",
        (x, y, 7.0, height),
    );
    children.extend(piece(
        "Middle",
        "0.0,0.9921875,0.3125,0.609375",
        (x + 7.0, y, width - 14.0, height),
    ));
    children.extend(piece(
        "Right",
        "0.0,0.0546875,0.0,0.296875",
        (x + width - 7.0, y, 7.0, height),
    ));
    children.extend(money(
        "MerchantMoneyFrame",
        copper,
        (FRAME_W - 4.0 - 6.0, FRAME_H - 8.0),
        MoneyAlign::Right,
        false,
    ));
    children
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MoneyAlign {
    Left,
    Right,
}

const COIN_SIZE: f32 = 13.0;
const MONEY_FONT_SIZE: f32 = 12.0;
const MONEY_H: f32 = 14.0;

/// Denominations a `SmallMoneyFrameTemplate` shows: every non-zero one, or 0 copper.
fn coins(copper: u64) -> Vec<(u64, &'static AtlasArt)> {
    let parts = [
        (copper / 10_000, &COIN_GOLD),
        (copper / 100 % 100, &COIN_SILVER),
        (copper % 100, &COIN_COPPER),
    ];
    let shown: Vec<_> = parts
        .into_iter()
        .filter(|(amount, _)| *amount > 0)
        .collect();
    if shown.is_empty() {
        vec![(0, &COIN_COPPER)]
    } else {
        shown
    }
}

/// Amount + coin pairs, 4 px apart; `anchor` is the bottom-left (Left) or
/// bottom-right (Right) corner in parent space.
pub fn money(
    prefix: &str,
    copper: u64,
    anchor: (f32, f32),
    align: MoneyAlign,
    gray: bool,
) -> Element {
    let color = if gray {
        GRAY_FONT_COLOR
    } else {
        HIGHLIGHT_FONT_COLOR
    };
    money_colored(prefix, copper, anchor, align, color)
}

/// Each shown denomination's digits, their width and its coin.
fn money_parts(copper: u64) -> Vec<(String, f32, &'static AtlasArt)> {
    money_parts_for(coins(copper))
}

fn money_parts_for(coins: Vec<(u64, &'static AtlasArt)>) -> Vec<(String, f32, &'static AtlasArt)> {
    coins
        .into_iter()
        .map(|(amount, art)| {
            let digits = amount.to_string();
            let width = measure_text(&digits, GameFont::ArialNarrow, MONEY_FONT_SIZE)
                .map_or(7.0 * digits.len() as f32, |(w, _)| w.ceil());
            (digits, width, art)
        })
        .collect()
}

fn parts_width(parts: &[(String, f32, &AtlasArt)]) -> f32 {
    parts
        .iter()
        .map(|(_, w, _)| w + 1.0 + COIN_SIZE)
        .sum::<f32>()
        + 4.0 * (parts.len() as f32 - 1.0)
}

/// Width of [`money`]'s coins for `copper`.
pub fn money_width(copper: u64) -> f32 {
    parts_width(&money_parts(copper))
}

/// Retail PLAYER money keeps zero lower denominations; STATIC service costs remain collapsed.
/// Blizzard_MoneyFrame/Mainline/MoneyFrame.lua:302-368.
pub(crate) fn player_money(
    prefix: &str,
    copper: u64,
    anchor: (f32, f32),
    align: MoneyAlign,
) -> Element {
    let parts = [
        (copper / 10_000, &COIN_GOLD),
        (copper / 100 % 100, &COIN_SILVER),
        (copper % 100, &COIN_COPPER),
    ];
    let first = if copper >= 10_000 {
        0
    } else if copper >= 100 {
        1
    } else {
        2
    };
    let coins = parts.into_iter().skip(first).collect();
    render_money_parts(
        prefix,
        money_parts_for(coins),
        anchor,
        align,
        HIGHLIGHT_FONT_COLOR,
    )
}

/// [`money`] with the amounts in `color` (the trainer's red unaffordable cost).
pub fn money_colored(
    prefix: &str,
    copper: u64,
    anchor: (f32, f32),
    align: MoneyAlign,
    color: &str,
) -> Element {
    render_money_parts(prefix, money_parts(copper), anchor, align, color)
}

fn render_money_parts(
    prefix: &str,
    parts: Vec<(String, f32, &'static AtlasArt)>,
    anchor: (f32, f32),
    align: MoneyAlign,
    color: &str,
) -> Element {
    let total = parts_width(&parts);
    let mut x = match align {
        MoneyAlign::Left => anchor.0,
        MoneyAlign::Right => anchor.0 - total,
    };
    let top = anchor.1 - MONEY_H;
    let mut children = Element::default();
    for (index, (digits, width, art)) in parts.iter().enumerate() {
        children.extend(text(Text {
            name: format!("{prefix}Amount{index}"),
            text: digits,
            rect: (x, top, *width + 1.0, MONEY_H),
            font: GameFont::ArialNarrow,
            size: MONEY_FONT_SIZE,
            color,
            justify: "RIGHT",
        }));
        x += width + 1.0;
        children.extend(atlas_texture(
            format!("{prefix}Coin{index}"),
            art,
            (x, top + (MONEY_H - COIN_SIZE) / 2.0, COIN_SIZE, COIN_SIZE),
        ));
        x += COIN_SIZE + 4.0;
    }
    children
}

/// `MerchantFrameTab1` CENTER at BOTTOMLEFT 50,-15 (MF.xml:583-594). Its
/// `PanelTemplates_SetNumTabs` call replaces the XML's -16 chain with LEFT-to-RIGHT +3.
fn tabs(buyback_tab: bool, barter: bool) -> Element {
    let tabs = [
        PanelTab::new(
            "MerchantFrameTab1",
            "Merchant",
            ACTION_TAB_MERCHANT,
            !buyback_tab,
        ),
        PanelTab::new(
            "MerchantFrameTab2",
            "Buyback",
            ACTION_TAB_BUYBACK,
            buyback_tab,
        ),
    ];
    let tabs = if barter { &tabs[..1] } else { &tabs };
    panel_tabs_centered_first(
        tabs,
        50.0,
        FRAME_H + 15.0 - 16.0,
        PanelTabResize::default(),
        ui_toolkit::tab_art::TabLayout::Panel,
    )
}

#[path = "merchant_frame_component_achievement.rs"]
mod achievement_tab;

pub enum TabLabel<'a> {
    Panel(&'a str),
    Minimal(&'a str),
    Achievement(&'a str),
}
impl<'a> From<&'a str> for TabLabel<'a> {
    fn from(label: &'a str) -> Self {
        Self::Panel(label)
    }
}

pub const PANEL_TAB_SIDES_PADDING: f32 = 20.0;
pub const PANEL_TAB_SIDE_WIDTHS: f32 = 72.0;

/// Width inputs from `PanelTemplates_TabResize`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelTabResize {
    pub padding: f32,
    pub absolute_width: Option<f32>,
    pub min_width: Option<f32>,
    pub max_width: Option<f32>,
}
impl Default for PanelTabResize {
    fn default() -> Self {
        Self {
            padding: 0.0,
            absolute_width: None,
            min_width: None,
            max_width: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelTabSize {
    pub width: f32,
    pub text_width: f32,
}

/// Apply Retail `PanelTemplates_TabResize` to one `GameFontNormalSmall` caption.
pub fn resize_panel_tab(label: &str, resize: PanelTabResize) -> PanelTabSize {
    let font = ui_toolkit::font_object::resolve_font_object("GameFontNormalSmall");
    let (measured_text_width, _) = measure_text(label, font.font, font.font_size)
        .expect("PanelTabButtonTemplate font metrics");
    let natural_width = measured_text_width + PANEL_TAB_SIDES_PADDING + resize.padding;
    let constrained_text_width = |width| width - PANEL_TAB_SIDES_PADDING - resize.padding;

    let (width, text_width) = if let Some(absolute_width) = resize.absolute_width {
        let width = absolute_width.max(PANEL_TAB_SIDE_WIDTHS);
        (width, constrained_text_width(width))
    } else if let Some(max_width) = resize.max_width
        && natural_width > max_width
    {
        (max_width, constrained_text_width(max_width))
    } else {
        let min_width = resize.min_width.unwrap_or(PANEL_TAB_SIDE_WIDTHS);
        if natural_width < min_width {
            (min_width, constrained_text_width(min_width))
        } else {
            (natural_width, measured_text_width)
        }
    };

    PanelTabSize { width, text_width }
}

/// Advance a tab by its measured width and the authored left-to-right offset.
pub fn next_panel_tab_left(left: f32, width: f32, offset: f32) -> f32 {
    left + width + offset
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelTab {
    pub name: String,
    pub label: String,
    pub action: String,
    pub selected: bool,
}
impl PanelTab {
    pub fn new(
        name: impl Into<String>,
        label: impl Into<String>,
        action: impl Into<String>,
        selected: bool,
    ) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            action: action.into(),
            selected,
        }
    }
}

pub enum TabGeometry {
    Panel(f32, f32, f32),
    Minimal(f32, f32, f32),
    Achievement(f32, f32, f32),
}
impl From<(f32, f32, f32)> for TabGeometry {
    fn from((x, y, width): (f32, f32, f32)) -> Self {
        Self::Panel(x, y, width)
    }
}

pub const PANEL_TABS_ANCHOR_OFFSET: f32 = 3.0;

/// Build a row anchored by `PanelTemplates_AnchorTabs` at LEFT-to-RIGHT +3.
pub fn panel_tabs(
    tabs: &[PanelTab],
    start: (f32, f32),
    resize: PanelTabResize,
    layout: ui_toolkit::tab_art::TabLayout,
) -> Element {
    let (mut left, top) = start;
    let mut inactive = Element::default();
    let mut selected = Element::default();
    for tab in tabs {
        let size = resize_panel_tab(&tab.label, resize);
        let element = panel_tab(
            &tab.name,
            &tab.label,
            &tab.action,
            tab.selected,
            (left, top),
            size,
            layout,
        );
        if tab.selected {
            selected.extend(element);
        } else {
            inactive.extend(element);
        }
        left = next_panel_tab_left(left, size.width, PANEL_TABS_ANCHOR_OFFSET);
    }
    inactive.extend(selected);
    inactive
}

/// Center the first tab on its horizontal source anchor, then use shared row geometry.
pub fn panel_tabs_centered_first(
    tabs: &[PanelTab],
    center_x: f32,
    top: f32,
    resize: PanelTabResize,
    layout: ui_toolkit::tab_art::TabLayout,
) -> Element {
    let first = tabs.first().expect("PanelTabButtonTemplate needs one tab");
    let first_width = resize_panel_tab(&first.label, resize).width;
    panel_tabs(tabs, (center_x - first_width / 2.0, top), resize, layout)
}

pub fn tab_width<'a>(label: impl Into<TabLabel<'a>>) -> f32 {
    match label.into() {
        TabLabel::Panel(label) => resize_panel_tab(label, PanelTabResize::default())
            .width
            .ceil(),
        TabLabel::Achievement(label) => {
            resize_panel_tab(
                label,
                PanelTabResize {
                    padding: 30.0,
                    min_width: Some(39.0),
                    ..PanelTabResize::default()
                },
            )
            .width
        }
        // MinimalTabMixin:OnLoad: GameFontNormal string width +40.
        TabLabel::Minimal(label) => (measure_text(label, GameFont::FrizQuadrata, 12.0)
            .expect("MinimalTab requires GameFontNormal")
            .0
            + 40.0)
            .ceil(),
    }
}

/// MinimalTab.xml anchors each cap to BOTTOM, center between their TOP corners.
fn minimal_tab(
    name: &str,
    label: &str,
    (x, y, width): (f32, f32, f32),
    selected: bool,
    action: &str,
) -> Element {
    let prefix = if selected {
        "Options_Tab_Active"
    } else {
        "Options_Tab"
    };
    let left =
        ui_toolkit::atlas::get_region(&format!("{prefix}_Left")).expect("MinimalTab left atlas");
    let right =
        ui_toolkit::atlas::get_region(&format!("{prefix}_Right")).expect("MinimalTab right atlas");
    let art = [
        ("Left", (0.0, 37.0 - left.height, left.width, left.height)),
        (
            "Right",
            (
                width - right.width,
                37.0 - right.height,
                right.width,
                right.height,
            ),
        ),
        (
            "Middle",
            (
                left.width,
                37.0 - left.height,
                width - left.width - right.width,
                left.height,
            ),
        ),
    ]
    .into_iter()
    .flat_map(|(part, rect)| {
        crate::quest_art::named_atlas_texture(
            format!("{name}{part}"),
            &format!("{prefix}_{part}"),
            rect,
        )
    })
    .collect::<Element>();
    // MinimalTabMixin:OnSelected uses GameFont[Highlight|Normal]Small at BOTTOM +6/+4.
    let text_y = if selected { 21.0 } else { 23.0 };
    let color = if selected {
        HIGHLIGHT_FONT_COLOR
    } else {
        NORMAL_FONT_COLOR
    };
    let text = text(Text {
        name: format!("{name}Text"),
        text: label,
        rect: (0.0, text_y, width, 10.0),
        font: GameFont::FrizQuadrata,
        size: 10.0,
        color,
        justify: "CENTER",
    });
    let action = if selected { "" } else { action };
    rsx! { r#frame {name:DynName(name.into()),width,height:37.0,onclick:action,mouse_enabled:true,
    pos_type:"absolute",left:x,top:y,{art}{text} } }
}

pub fn tab(
    name: &str,
    label: &str,
    geometry: impl Into<TabGeometry>,
    selected: bool,
    action: &str,
) -> Element {
    let (x, y, width) = match geometry.into() {
        TabGeometry::Panel(x, y, width) => (x, y, width),
        TabGeometry::Achievement(x, y, width) => {
            return achievement_tab::tab(name, label, (x, y, width), selected, action);
        }
        TabGeometry::Minimal(x, y, width) => {
            return minimal_tab(name, label, (x, y, width), selected, action);
        }
    };
    panel_tab(
        name,
        label,
        action,
        selected,
        (x, y),
        PanelTabSize {
            width,
            text_width: width,
        },
        ui_toolkit::tab_art::TabLayout::Panel,
    )
}

fn panel_tab(
    name: &str,
    label: &str,
    action: &str,
    selected: bool,
    (x, y): (f32, f32),
    size: PanelTabSize,
    layout: ui_toolkit::tab_art::TabLayout,
) -> Element {
    use ui_toolkit::tab_art::{TabArtSpec, tab_art, text_y_offset};
    let mut children = tab_art(name, TabArtSpec::new(layout, selected, [size.width, 32.0]));
    let text_left = (size.width - size.text_width) / 2.0;
    let text_y = (32.0 - 10.0) / 2.0 - text_y_offset(layout, selected);
    let color = if selected {
        HIGHLIGHT_FONT_COLOR
    } else {
        NORMAL_FONT_COLOR
    };
    children.extend(text(Text {
        name: format!("{name}Text"),
        text: label,
        rect: (text_left, text_y, size.text_width, 10.0),
        font: GameFont::FrizQuadrata,
        size: 10.0,
        color,
        justify: "CENTER",
    }));
    let action = if selected { "" } else { action };
    let mouse_enabled = !selected;
    rsx! {
        button {
            name: {DynName(name.into())},
            width: size.width,
            height: 32.0,
            onclick: action,
            button_default_skin: false,
            disabled: selected,
            mouse_enabled,
            pos_type: "absolute",
            left: x,
            top: y,
            {children}
        }
    }
}
