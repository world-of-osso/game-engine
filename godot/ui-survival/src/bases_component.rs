//! Survival build mode and base panel (game-server `docs/specs/survival-mode.md` sections
//! 12, 17, 19; game-engine `docs/specs/survival-bases-client.md`).
//!
//! Build mode follows Retail housing: the owner bar of `HousingControlsFrame`
//! (Blizzard_HousingControls.xml: 150×50 at TOP -30, `controls-frame` 310×39 behind a
//! 68×68 `HouseEditorButtonTemplate` at CENTER 0,-12) toggles it; the build drawer uses
//! the `HouseEditorStorageFrame` chest art and catalog tiles; the instructions are
//! `HouseEditorBasicDecorModeTemplate`'s (HouseEditorInstructionTemplate rows of 45 px,
//! 10 px spacing, anchored RIGHT -30). The base panel is a `ButtonFrameTemplate` window
//! with the structure's icon as its portrait and its storage as item buttons.

use game_engine_ui_model::bank_art::{ITEM_BUTTON, SlotItem, edit_box, item_slot, texture};
use game_engine_ui_model::minimal_scroll_bar::{MinimalScrollBar, Unscrollable, scroll_list_attr};
use game_engine_ui_model::quest_art::{
    DynName, named_atlas_texture, panel_button, window_chrome, window_portrait_slot,
    window_portrait_texture,
};
use game_engine_ui_model::survival_bases::{BuildTile, SurvivalBuildView, SurvivalPanelView};
use game_engine_ui_model::ui::strata::FrameStrata;
use ui_toolkit::frame::NineSlice;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::rsx;
use ui_toolkit::screen::SharedContext;
use ui_toolkit::text_measure::measure_text;
use ui_toolkit::widget_def::Element;
use ui_toolkit::widgets::font_string::GameFont;
use ui_toolkit::widgets::scroll_list::ScrollGeometry;
use ui_toolkit::widgets::texture::TextureSource;

pub const SURVIVAL_BUILD_FRAME: &str = "SurvivalBuildFrame";
pub const SURVIVAL_BASE_PANEL: &str = "SurvivalBasePanel";
pub const BUILD_TOGGLE_ACTION: &str = "survival:build:toggle";
pub const BUILD_PICK_PREFIX: &str = "survival:build:pick:";
pub const BUILD_TILE_PREFIX: &str = "SurvivalBuildTile";
pub const PANEL_CLOSE_ACTION: &str = "survival:panel:close";
pub const PANEL_REPAIR_ACTION: &str = "survival:panel:repair";
pub const PANEL_TAKE_DOWN_ACTION: &str = "survival:panel:takedown";
pub const PANEL_LOCK_ACTION: &str = "survival:panel:lock";
pub const PANEL_GRANT_ACTION: &str = "survival:panel:grant";
/// Use Barricade / Quick Brace on the panel's structure (spec 4: a survivor's
/// ability with that structure as its target).
pub const PANEL_BARRICADE_ACTION: &str = "survival:panel:barricade";
pub const PANEL_BRACE_ACTION: &str = "survival:panel:brace";
pub const PANEL_REVOKE_PREFIX: &str = "survival:panel:revoke:";
pub const STORAGE_TAKE_PREFIX: &str = "survival:storage:take:";
/// The edit box the owner types a survivor's name into.
pub const GRANT_NAME_BOX: &str = "SurvivalBaseGrantName";

/// Frames the build screen draws over the world: a click on them is not a world click.
pub const BUILD_FRAMES: [&str; 3] = [
    "SurvivalBuildControls",
    "SurvivalBuildDrawer",
    "SurvivalBuildInstructions",
];

const TILE: f32 = 97.0;
const COLUMN_PITCH: f32 = 102.0;
const ROW_PITCH: f32 = 107.0;
const COLUMNS: usize = 5;
/// The drawer's tiles start under its 68 px header and status line.
const TILES_TOP: f32 = 101.0;
const DRAWER_PAD: f32 = 20.0;
const DRAWER_TOP: f32 = 150.0;
const ROW: f32 = 45.0;
const GAP: f32 = 10.0;
const KEY_FONT_SIZE: f32 = 16.0;
const KEY_HEIGHT: f32 = 40.0;
const KEY_ATLAS: &str = "housing-hotkey-icon-key-9slice";
const KEY_ROWS: &[&str] = &["RotateLeft", "RotateRight", "Cancel"];
// Retail 1× member: a 32px keycap with its corners entirely in the outer 10px.
// Preserve those proportions at the XML's 40px height; only the middle grows.
const KEY_ART_EDGE: f32 = 10.0;
const KEY_DRAW_EDGE: f32 = KEY_ART_EDGE * KEY_HEIGHT / 32.0;
/// Tile rows the drawer shows; more scroll (Retail `HouseEditorStorageFrame` scrolls its
/// catalog grid in a fixed frame). Chosen: three rows keep the drawer clear of the chat
/// frame at the bottom left, which Retail hides in the house editor and build mode keeps.
const VISIBLE_ROWS: usize = 3;
/// The scroll list of the drawer's tiles: one scroll row is one tile row.
pub const TILE_LIST: &str = "SurvivalBuildTiles";
const DEFAULT_TILE: &str = "house-chest-list-item-default";
const ACTIVE_TILE: &str = "house-chest-list-item-active";

/// The build controls, and in build mode the drawer and the instructions.
pub fn survival_build_screen(ctx: &SharedContext) -> Element {
    let view = ctx
        .get::<SurvivalBuildView>()
        .expect("SurvivalBuildView in context");
    let controls = controls(view);
    let (drawer, instructions) = if view.open {
        (drawer(ctx, view), instructions(view))
    } else {
        (Element::default(), Element::default())
    };
    let [width, height] = view.viewport;
    rsx! {r#frame {name:{DynName(SURVIVAL_BUILD_FRAME.into())},width,height,pos_type:"absolute",left:0.0,top:0.0,
        {controls}{drawer}{instructions}
    }}
}

/// `HousingControlsFrame.OwnerControlFrame` with only its House Editor button.
fn controls(view: &SurvivalBuildView) -> Element {
    let left = (view.viewport[0] - 150.0) / 2.0;
    let background = named_atlas_texture(
        "SurvivalBuildControlsBackground".into(),
        "controls-frame",
        (-80.0, 5.5, 310.0, 39.0),
    );
    let icon_atlas = if view.open {
        "decor-controls-decoratemode-active"
    } else {
        "decor-controls-decoratemode-inactive"
    };
    let icon = named_atlas_texture(
        "SurvivalBuildButtonIcon".into(),
        icon_atlas,
        (0.0, 0.0, 68.0, 68.0),
    );
    let title = if view.open {
        "Exit Build Mode"
    } else {
        "Enter Build Mode"
    };
    let tooltip = view
        .toggle_key
        .as_ref()
        .map_or_else(|| title.to_owned(), |key| format!("{title} ({key})"));
    rsx! {r#frame {name:"SurvivalBuildControls",width:150.0,height:50.0,left,top:30.0,pos_type:"absolute",strata:FrameStrata::Dialog,
        {background}
        button {name:"SurvivalBuildButton",width:68.0,height:68.0,left:41.0,top:3.0,pos_type:"absolute",onclick:BUILD_TOGGLE_ACTION,button_default_skin:false,tooltip_title:{tooltip.as_str()},tooltip_anchor:"ANCHOR_RIGHT",button_atlas_highlight:icon_atlas,button_highlight_blend_mode:"ADD",button_highlight_alpha:0.5,
            {icon}
        }
    }}
}

/// The build drawer: `HouseEditorStorageFrame`'s chest art with one catalog tile per
/// structure, at the screen's left edge like the storage drawer; past three rows the tiles
/// scroll beside a `MinimalScrollBar`.
fn drawer(ctx: &SharedContext, view: &SurvivalBuildView) -> Element {
    let rows = view.tiles.len().div_ceil(COLUMNS).max(1);
    let shown = rows.min(VISIBLE_ROWS);
    let grid_width = COLUMNS as f32 * COLUMN_PITCH - (COLUMN_PITCH - TILE);
    let width = 2.0 * DRAWER_PAD + grid_width;
    let grid_height = shown as f32 * ROW_PITCH - (ROW_PITCH - TILE);
    let height = TILES_TOP + grid_height + DRAWER_PAD;
    // Chosen: under the top-left damage and threat meters, which Retail hides in the
    // house editor and survival build mode keeps.
    let top = DRAWER_TOP.min((view.viewport[1] - height).max(0.0));
    let background = named_atlas_texture(
        "SurvivalBuildDrawerBackground".into(),
        "house-chest-container-bg",
        (0.0, 0.0, width, height),
    );
    let header = named_atlas_texture(
        "SurvivalBuildDrawerHeader".into(),
        "house-chest-header-bg",
        (0.0, 0.0, width, 68.0),
    );
    let tiles = tile_grid(ctx, view, rows, (grid_width, grid_height));
    let status = view.status.as_str();
    let title_width = width - 2.0 * DRAWER_PAD;
    rsx! {r#frame {name:"SurvivalBuildDrawer",width,height,left:0.0,top,pos_type:"absolute",mouse_enabled:true,strata:FrameStrata::Dialog,
        {background}{header}
        fontstring {name:"SurvivalBuildDrawerTitle",text:"Build",width:title_width,height:28.0,left:DRAWER_PAD,top:20.0,pos_type:"absolute",font_size:18.0,font_color:"1.0,0.82,0.0,1.0",justify_h:"LEFT",shadow_color:"0.0,0.0,0.0,1.0",shadow_offset:"1,-1",mouse_enabled:false}
        fontstring {name:"SurvivalBuildDrawerStatus",text:status,width:title_width,height:20.0,left:DRAWER_PAD,top:72.0,pos_type:"absolute",font_size:12.0,justify_h:"LEFT",mouse_enabled:false}
        {tiles}
    }}
}

/// The tiles of the rows scrolled into view, and the bar beside them while there are more.
fn tile_grid(
    ctx: &SharedContext,
    view: &SurvivalBuildView,
    rows: usize,
    (width, height): (f32, f32),
) -> Element {
    let geometry = ScrollGeometry {
        row_count: rows,
        visible_rows: VISIBLE_ROWS,
        row_height: ROW_PITCH,
        track_height: height - 38.0,
    };
    let first = geometry.clamp(ctx.scroll_first_row(TILE_LIST));
    let tiles: Element = view
        .tiles
        .iter()
        .enumerate()
        .skip(first * COLUMNS)
        .take(VISIBLE_ROWS * COLUMNS)
        .flat_map(|(index, tile)| {
            let left = (index % COLUMNS) as f32 * COLUMN_PITCH;
            let top = (index / COLUMNS - first) as f32 * ROW_PITCH;
            build_tile(tile, left, top)
        })
        .collect();
    let bar = MinimalScrollBar {
        list: TILE_LIST,
        left: width + 4.0,
        top: 0.0,
        height,
        geometry,
        offset: first,
        unscrollable: Unscrollable::HideBar,
    }
    .element();
    let config = scroll_list_attr(&geometry);
    rsx! {r#frame {name:{DynName(TILE_LIST.into())},width,height,left:DRAWER_PAD,top:TILES_TOP,pos_type:"absolute",mouse_enabled:true,scroll_list:config,
        {tiles}{bar}
    }}
}

/// A `HousingCatalogEntry` tile: the structure's icon over the chest tile art, its name
/// under it (chosen: Retail tiles name decor only in their tooltip), the active art while
/// it is placed. Unlearned structures are disabled; unaffordable ones are desaturated.
fn build_tile(tile: &BuildTile, left: f32, top: f32) -> Element {
    let prefix = format!("{BUILD_TILE_PREFIX}{:?}", tile.kind);
    let atlas = if tile.placing {
        ACTIVE_TILE
    } else {
        DEFAULT_TILE
    };
    let background =
        named_atlas_texture(format!("{prefix}Background"), atlas, (0.0, 0.0, TILE, TILE));
    let disabled = !tile.learned;
    let dim = disabled || !tile.affordable;
    let alpha = if dim { "0.5" } else { "1.0" };
    let color = if disabled {
        "0.5,0.5,0.5,1.0"
    } else {
        "1.0,1.0,1.0,1.0"
    };
    let action = format!("{BUILD_PICK_PREFIX}{:?}", tile.kind);
    rsx! {button {name:{DynName(prefix.clone())},width:TILE,height:TILE,left,top,pos_type:"absolute",onclick:action,disabled,button_default_skin:false,
        tooltip_provider:"survival_build_tile",tooltip_anchor:"ANCHOR_RIGHT",button_atlas_highlight:DEFAULT_TILE,button_highlight_blend_mode:"ADD",button_highlight_alpha:0.75,
        {background}
        texture {name:{DynName(format!("{prefix}Icon"))},texture_fdid:{tile.icon_fdid},width:56.0,height:56.0,left:20.5,top:10.0,pos_type:"absolute",alpha,desaturated:dim,mouse_enabled:false}
        fontstring {name:{DynName(format!("{prefix}Name"))},text:{tile.name.as_str()},width:89.0,height:24.0,left:4.0,top:68.0,pos_type:"absolute",font_size:11.0,font_color:color,justify_h:"CENTER",shadow_color:"0.0,0.0,0.0,1.0",shadow_offset:"1,-1",mouse_enabled:false}
    }}
}

fn text_width(text: &str) -> f32 {
    measure_text(text, GameFont::FrizQuadrata, 16.0)
        .expect("Build instructions require initialized fonts")
        .0
}

fn key_width(text: &str) -> f32 {
    let number16_width = measure_text(text, GameFont::ArialNarrow, KEY_FONT_SIZE)
        .expect("Build instruction keys require initialized fonts")
        .0;
    // HouseEditorInstructionMixin:UpdateControl uses Number16Font width + 26.
    number16_width.ceil() + 26.0
}

/// Apply the keycap atlas as a nine-slice rather than stretching its corners.
pub fn apply_build_keycaps(registry: &mut FrameRegistry) {
    for row in KEY_ROWS {
        let name = format!("SurvivalBuild{row}InstructionControlBackground");
        if let Some(frame) = registry
            .get_by_name(&name)
            .and_then(|id| registry.get_mut(id))
        {
            frame.nine_slice = Some(NineSlice {
                texture: Some(TextureSource::Atlas(KEY_ATLAS.into())),
                edge_size: KEY_DRAW_EDGE,
                uv_edge_size: Some(KEY_ART_EDGE),
                bg_color: [1.0; 4],
                border_color: [1.0; 4],
                ..Default::default()
            });
        }
    }
}

/// `HouseEditorBasicDecorModeTemplate.Instructions`: Select while nothing is placed;
/// Place, Rotate Left, Rotate Right and Cancel while placing, and why an invalid preview
/// may not stand (chosen: Retail tints the decor only).
fn instructions(view: &SurvivalBuildView) -> Element {
    let rows: Vec<(&str, &str, Option<&str>)> = if view.placing {
        vec![
            ("Place", "Place Structure", None),
            ("RotateLeft", "Rotate Left", Some(view.rotate_left.as_str())),
            (
                "RotateRight",
                "Rotate Right",
                Some(view.rotate_right.as_str()),
            ),
            ("Cancel", "Cancel", Some("Escape")),
        ]
    } else {
        vec![("Select", "Select Structure", None)]
    };
    let label_width = rows
        .iter()
        .map(|(_, label, _)| text_width(label))
        .fold(0.0, f32::max);
    let control_width = rows
        .iter()
        .filter_map(|(_, _, key)| *key)
        .map(key_width)
        .fold(ROW, f32::max);
    let width = label_width + GAP + control_width;
    let height = rows.len() as f32 * ROW;
    let left = view.viewport[0] - 30.0 - width;
    let top = (view.viewport[1] - height) / 2.0;
    let mut children: Element = rows
        .into_iter()
        .enumerate()
        .flat_map(|(index, row)| instruction_row(row, label_width, width, index as f32 * ROW))
        .collect();
    if let Some(reason) = view.invalid {
        let reason_width = text_width(reason).max(width);
        let reason_left = width - reason_width;
        children.extend(rsx! {fontstring {name:"SurvivalBuildInvalid",text:reason,width:reason_width,height:24.0,left:reason_left,top:height,pos_type:"absolute",font_size:16.0,font_color:"1.0,0.125,0.125,1.0",justify_h:"RIGHT",shadow_color:"0.0,0.0,0.0,1.0",shadow_offset:"1,-1",mouse_enabled:false}});
    }
    rsx! {r#frame {name:"SurvivalBuildInstructions",width,height,left,top,pos_type:"absolute",{children}}}
}

fn instruction_row(
    (name, label, key): (&str, &str, Option<&str>),
    label_width: f32,
    width: f32,
    top: f32,
) -> Element {
    let prefix = format!("SurvivalBuild{name}Instruction");
    let control_width = key.map(key_width).unwrap_or(ROW);
    let left = width - control_width;
    let art = if let Some(key) = key {
        let key_top = (ROW - KEY_HEIGHT) / 2.0;
        rsx! {r#frame {name:{DynName(format!("{prefix}Control"))},width:control_width,height:ROW,left,top:0.0,pos_type:"absolute",
            r#frame {name:{DynName(format!("{prefix}ControlBackground"))},width:control_width,height:KEY_HEIGHT,left:0.0,top:key_top,pos_type:"absolute",mouse_enabled:false}
            fontstring {name:{DynName(format!("{prefix}ControlText"))},text:key,width:control_width,height:KEY_HEIGHT,left:0.0,top:key_top,pos_type:"absolute",font_size:KEY_FONT_SIZE,font:GameFont::ArialNarrow,justify_h:"CENTER",word_wrap:false,mouse_enabled:false}
        }}
    } else {
        let icon = named_atlas_texture(
            format!("{prefix}ControlIcon"),
            "housing-hotkey-icon-leftclick",
            (control_width - 32.0, 6.5, 32.0, 32.0),
        );
        rsx! {r#frame {name:{DynName(format!("{prefix}Control"))},width:control_width,height:45.0,left,top:0.0,pos_type:"absolute",{icon}}}
    };
    rsx! {r#frame {name:{DynName(prefix.clone())},width,height:45.0,left:0.0,top,pos_type:"absolute",
        fontstring {name:{DynName(format!("{prefix}Text"))},text:label,width:label_width,height:45.0,font_size:16.0,justify_h:"RIGHT",shadow_color:"0.0,0.0,0.0,1.0",shadow_offset:"1,-1",mouse_enabled:false}
        {art}
    }}
}

const PANEL_WIDTH: f32 = 338.0;
const LINE: f32 = 16.0;
/// ButtonFrameTemplate's inset starts under the portrait and title bar.
const CONTENT_TOP: f32 = 64.0;
const CONTENT_LEFT: f32 = 20.0;
const BUTTON_HEIGHT: f32 = 22.0;
const SLOT_PITCH: f32 = ITEM_BUTTON + 5.0;
const SLOT_COLUMNS: usize = 7;
/// `Interface/PaperDoll/UI-Backpack-EmptySlot`, the ContainerFrame item slot.
pub const EMPTY_SLOT: u32 = 136_509;

/// The base panel: the structure's state, its actions, the owner's access grants and its
/// storage.
pub fn survival_base_panel_screen(ctx: &SharedContext) -> Element {
    let view = ctx
        .get::<SurvivalPanelView>()
        .expect("SurvivalPanelView in context");
    let mut content = Element::default();
    let mut y = CONTENT_TOP;
    for (index, line) in view.lines.iter().enumerate() {
        let text = line.as_str();
        let width = PANEL_WIDTH - 2.0 * CONTENT_LEFT;
        content.extend(rsx! {fontstring {name:{DynName(format!("SurvivalBasePanelLine{index}"))},text,width,height:LINE,left:CONTENT_LEFT,top:y,pos_type:"absolute",font_size:12.0,justify_h:"LEFT",mouse_enabled:false}});
        y += LINE;
    }
    y += 8.0;
    content.extend(actions(view, y));
    y += BUTTON_HEIGHT + 10.0;
    if view.barricade || view.brace {
        content.extend(abilities(view, y));
        y += BUTTON_HEIGHT + 10.0;
    }
    if view.can_grant {
        let (grants, bottom) = grants(view, y);
        content.extend(grants);
        y = bottom;
    }
    if let Some(storage) = &view.storage {
        let (slots, bottom) = storage_slots(storage, y);
        content.extend(slots);
        y = bottom;
    }
    let height = y + 16.0;
    let mut chrome = window_chrome(
        SURVIVAL_BASE_PANEL,
        (PANEL_WIDTH, height),
        &view.title,
        PANEL_CLOSE_ACTION,
    );
    chrome.extend(window_portrait_texture(
        &window_portrait_slot("SurvivalBasePanelPortrait"),
        view.icon_fdid,
    ));
    chrome.extend(content);
    rsx! {r#frame {name:{DynName(SURVIVAL_BASE_PANEL.into())},width:PANEL_WIDTH,height,left:16.0,top:116.0,pos_type:"absolute",mouse_enabled:true,strata:FrameStrata::Dialog,
        {chrome}
    }}
}

/// Repair, Take Down and Lock/Unlock as `UIPanelButtonTemplate`s; one the survivor may
/// not use is disabled.
fn actions(view: &SurvivalPanelView, top: f32) -> Element {
    let lock_text = if view.lock == Some(true) {
        "Unlock"
    } else {
        "Lock"
    };
    let mut buttons = panel_button(
        "SurvivalBasePanelRepair".into(),
        "Repair",
        PANEL_REPAIR_ACTION,
        view.can_repair,
        (CONTENT_LEFT, top, 96.0, BUTTON_HEIGHT),
    );
    buttons.extend(panel_button(
        "SurvivalBasePanelTakeDown".into(),
        "Take Down",
        PANEL_TAKE_DOWN_ACTION,
        view.can_take_down,
        (CONTENT_LEFT + 100.0, top, 96.0, BUTTON_HEIGHT),
    ));
    if view.lock.is_some() {
        buttons.extend(panel_button(
            "SurvivalBasePanelLock".into(),
            lock_text,
            PANEL_LOCK_ACTION,
            true,
            (CONTENT_LEFT + 200.0, top, 96.0, BUTTON_HEIGHT),
        ));
    }
    buttons
}

/// The survivor's base abilities on this structure: Barricade on a door, Quick Brace.
fn abilities(view: &SurvivalPanelView, top: f32) -> Element {
    let shown = [
        (
            view.barricade,
            "Barricade",
            "SurvivalBasePanelBarricade",
            PANEL_BARRICADE_ACTION,
        ),
        (
            view.brace,
            "Quick Brace",
            "SurvivalBasePanelBrace",
            PANEL_BRACE_ACTION,
        ),
    ];
    shown
        .into_iter()
        .filter(|(show, ..)| *show)
        .enumerate()
        .flat_map(|(index, (_, text, name, action))| {
            let left = CONTENT_LEFT + index as f32 * 100.0;
            panel_button(
                name.into(),
                text,
                action,
                true,
                (left, top, 96.0, BUTTON_HEIGHT),
            )
        })
        .collect()
}

/// The owner's grant box with a Grant button, and each granted survivor with Remove.
fn grants(view: &SurvivalPanelView, top: f32) -> (Element, f32) {
    let mut elements = rsx! {fontstring {name:"SurvivalBasePanelGrantLabel",text:"Grant access to:",width:200.0,height:LINE,left:CONTENT_LEFT,top,pos_type:"absolute",font_size:12.0,font_color:"1.0,0.82,0.0,1.0",justify_h:"LEFT",mouse_enabled:false}};
    let mut y = top + LINE + 4.0;
    let name_left = CONTENT_LEFT + 6.0;
    elements.extend(edit_box(GRANT_NAME_BOX, (name_left, y, 180.0, 20.0)));
    elements.extend(panel_button(
        "SurvivalBasePanelGrant".into(),
        "Grant",
        PANEL_GRANT_ACTION,
        true,
        (CONTENT_LEFT + 200.0, y - 1.0, 96.0, BUTTON_HEIGHT),
    ));
    y += BUTTON_HEIGHT + 6.0;
    for (index, name) in view.granted.iter().enumerate() {
        let text = name.as_str();
        elements.extend(rsx! {fontstring {name:{DynName(format!("SurvivalBasePanelGranted{index}"))},text,width:180.0,height:BUTTON_HEIGHT,left:name_left,top:y,pos_type:"absolute",font_size:12.0,justify_h:"LEFT",mouse_enabled:false}});
        elements.extend(panel_button(
            format!("SurvivalBasePanelRevoke{index}"),
            "Remove",
            &format!("{PANEL_REVOKE_PREFIX}{name}"),
            true,
            (CONTENT_LEFT + 200.0, y, 96.0, BUTTON_HEIGHT),
        ));
        y += BUTTON_HEIGHT + 2.0;
    }
    (elements, y + 8.0)
}

/// The storage as ContainerFrame item buttons, seven to a row; a click takes the stack,
/// a right-click on a bag item stores it.
fn storage_slots(
    storage: &game_engine_ui_model::survival_bases::StorageView,
    top: f32,
) -> (Element, f32) {
    let mut elements = Element::default();
    for (index, slot) in storage.slots.iter().enumerate() {
        let x = CONTENT_LEFT + (index % SLOT_COLUMNS) as f32 * SLOT_PITCH;
        let y = top + (index / SLOT_COLUMNS) as f32 * SLOT_PITCH;
        let prefix = format!("SurvivalStorageSlot{index}");
        let background = texture(
            format!("{prefix}Background"),
            EMPTY_SLOT,
            (0.0, 0.0, ITEM_BUTTON, ITEM_BUTTON),
            "1.0,1.0,1.0,1.0",
        );
        let item = slot.as_ref().map(|stack| SlotItem {
            icon_fdid: stack.icon_fdid,
            count: stack.count,
            quality_border: "1.0,1.0,1.0,1.0".into(),
        });
        let action = slot
            .as_ref()
            .map(|stack| format!("{STORAGE_TAKE_PREFIX}{}", stack.slot))
            .unwrap_or_default();
        elements.extend(item_slot(
            &prefix,
            (x, y),
            background,
            item.as_ref(),
            &action,
        ));
    }
    let rows = storage.slots.len().div_ceil(SLOT_COLUMNS);
    let y = top + rows as f32 * SLOT_PITCH + 4.0;
    let weight = storage.weight.as_str();
    elements.extend(rsx! {fontstring {name:"SurvivalStorageWeight",text:weight,width:200.0,height:LINE,left:CONTENT_LEFT,top:y,pos_type:"absolute",font_size:12.0,justify_h:"LEFT",mouse_enabled:false}});
    let hint_width = PANEL_WIDTH - 2.0 * CONTENT_LEFT;
    let hint_top = y + LINE;
    elements.extend(rsx! {fontstring {name:"SurvivalStorageHint",text:"Right-click items in your bags to store them.",width:hint_width,height:LINE,left:CONTENT_LEFT,top:hint_top,pos_type:"absolute",font_size:11.0,font_color:"0.5,0.5,0.5,1.0",justify_h:"LEFT",mouse_enabled:false}});
    (elements, y + 2.0 * LINE)
}
