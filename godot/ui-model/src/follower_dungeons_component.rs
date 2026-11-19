//! LFDFrame.xml: follower roles, type dropdown, explanation, ScrollBox and Find Group.
use crate::bank_art::{WHITE, label, texture};
use crate::follower_dungeons::{GroupFinderPage, View, localize_error};
use crate::icon_mask::{IconMask, masked};
use crate::menu_primitives::{
    ContextMenu, ContextMenuItem, DropdownButton, DropdownState, MenuElementKind,
    context_menu_with_rows, dropdown_button_with_state, menu_element, menu_row_rect_with_heading,
};
use crate::minimal_scroll_bar::{MinimalScrollBar, Unscrollable, pixel_geometry, scroll_list_attr};
use crate::quest_art::{
    DynName, NORMAL_FONT_COLOR, named_atlas_texture, panel_button, window_chrome,
};
use crate::ui::screens::auction_house_frame_component::inset_border;
use crate::ui::screens::merchant_frame_component::{PanelTab, PanelTabResize, panel_tabs};
use shared::protocol::GroupRoleSnapshot;
use ui_toolkit::{
    rsx,
    screen::SharedContext,
    strata::FrameStrata,
    widget_def::{Attr, Element, WidgetChild},
};

pub const FOLLOWER_LIST: &str = "LFDQueueFrameFollowerScrollBox";
pub const ROW_HEIGHT: usize = 20;
const LIST_HEIGHT: f32 = 177.0;
const QUEUE_LEFT: f32 = 224.0;
const FRAME_W: f32 = 563.0;
const FRAME_H: f32 = 428.0;
const TABS_LEFT: f32 = 19.0;
// LFGRole.lua locks the nested checkbox highlight on enter. Its minimal art is 30×29
// scaled by 0.7, matching LFGRole.xml's BOTTOMLEFT checkbox anchor.
const ROLE_CHECKBOX_HIGHLIGHT_SIZE: &str = "21,20.3";
const ROLE_CHECKBOX_HIGHLIGHT_OFFSET: &str = "-17,16.65";
const RETAIL_DUNGEON_LOCK_ICON_FDID: u32 = 340_023;
const RETAIL_DUNGEON_LOCK_ICON_TEX_COORDS: &str = "0,0.71875,0,0.875";
const RETAIL_DUNGEON_LOCK_ICON_RECT: (f32, f32, f32, f32) = (25.0, 3.0, 12.0, 14.0);
const RETAIL_DUNGEON_CHECKBOX_UP_FDID: u32 = 130_755;
const RETAIL_DUNGEON_CHECKBOX_PRESSED_FDID: u32 = 130_752;
const RETAIL_DUNGEON_CHECKBOX_HIGHLIGHT_FDID: u32 = 130_753;
const RETAIL_DUNGEON_CHECKBOX_CHECK_FDID: u32 = 130_751;
const RETAIL_DUNGEON_CHECKBOX_DISABLED_CHECK_FDID: u32 = 130_750;
const RETAIL_DUNGEON_CHECKBOX_RECT: (f32, f32, f32, f32) = (21.0, 0.0, 20.0, 20.0);

#[derive(Clone, Copy)]
struct RoleButtonSpec {
    key: &'static str,
    action: &'static str,
    role: Option<GroupRoleSnapshot>,
    atlas: &'static str,
    disabled_atlas: Option<&'static str>,
    background: bool,
    tooltip_title: &'static str,
    tooltip_text: &'static str,
    left: f32,
}

#[derive(Clone, Copy)]
struct RoleButtonState {
    disabled: bool,
    disabled_reason: Option<&'static str>,
    checked: bool,
    atlas: &'static str,
}

const ROLE_BUTTONS: [RoleButtonSpec; 4] = [
    RoleButtonSpec {
        key: "Tank",
        action: "follower:role:tank",
        role: Some(GroupRoleSnapshot::Tank),
        atlas: "UI-LFG-RoleIcon-Tank",
        disabled_atlas: None,
        background: true,
        tooltip_title: "ROLE_TANK",
        tooltip_text: "ROLE_DESCRIPTION_TANK",
        left: 50.0,
    },
    RoleButtonSpec {
        key: "Healer",
        action: "follower:role:healer",
        role: Some(GroupRoleSnapshot::Healer),
        atlas: "UI-LFG-RoleIcon-Healer",
        disabled_atlas: None,
        background: true,
        tooltip_title: "ROLE_HEALER",
        tooltip_text: "ROLE_DESCRIPTION_HEALER",
        left: 123.0,
    },
    RoleButtonSpec {
        key: "DPS",
        action: "follower:role:damage",
        role: Some(GroupRoleSnapshot::Damage),
        atlas: "UI-LFG-RoleIcon-DPS",
        disabled_atlas: None,
        background: true,
        tooltip_title: "ROLE_DAMAGER",
        tooltip_text: "ROLE_DESCRIPTION_DAMAGER",
        left: 194.0,
    },
    RoleButtonSpec {
        key: "Leader",
        action: "follower:leader",
        role: None,
        atlas: "UI-LFG-RoleIcon-Leader",
        disabled_atlas: Some("UI-LFG-RoleIcon-Leader-Disabled"),
        background: false,
        tooltip_title: "GUIDE",
        tooltip_text: "GUIDE_TOOLTIP",
        left: 274.0,
    },
];

pub(super) fn screen(shared: &SharedContext) -> Element {
    let view = shared.get::<View>().cloned().unwrap_or_default();
    if !view.visible {
        return vec![];
    }
    let challenges = view.page == GroupFinderPage::MythicPlus && view.can_open_mythic_plus();
    let title = if challenges {
        view.mythic_plus
            .as_ref()
            .map_or("Challenges", |snapshot| snapshot.season_name.as_str())
    } else {
        "Group Finder"
    };
    let mut children = window_chrome("PVEFrame", (FRAME_W, FRAME_H), title, "follower:close");
    children.extend(if challenges {
        challenges_page_content(&view)
    } else {
        group_finder_content(shared, &view)
    });
    children.extend(tabs(&view));
    rsx! { r#frame { name: "PVEFrame", width: FRAME_W, height: FRAME_H, left: 100.0, top: 84.0,
    pos_type: "absolute", strata: FrameStrata::Dialog, mouse_enabled: true, {children} } }
}

fn challenges_page_content(view: &View) -> Element {
    // Blizzard_ChallengesUI.lua:136 SetPortraitToAsset.
    let mut children = crate::quest_art::window_portrait_texture(
        &crate::quest_art::window_portrait_slot("PVEFramePortrait"),
        236_393,
    );
    children.extend(crate::mythic_plus_page_component::challenges_frame(view));
    children
}

fn group_finder_content(shared: &SharedContext, view: &View) -> Element {
    // PVEFrame.lua:361 SetPortraitAtlasRaw.
    let mut children = crate::quest_art::window_portrait_atlas(
        &crate::quest_art::window_portrait_slot("PVEFramePortrait"),
        "groupfinder-eye-frame",
    );
    children.extend(left_panel());
    children.extend(categories());
    children.extend(queue_panel(shared, view));
    children
}

/// PVEFrame.lua calls SetNumTabs, which reanchors these templates at +3 and sets
/// maxTabWidth to (frame width - 19) / tab count.
fn tabs(view: &View) -> Element {
    let show_challenges = view.can_open_mythic_plus();
    let tabs = [
        PanelTab::new(
            "PVEFrameTab1",
            "Group Finder",
            "follower:main",
            !show_challenges,
        ),
        PanelTab::new("PVEFrameTab2", "Player vs. Player", "follower:pvp", false),
        PanelTab::new(
            "PVEFrameTab3",
            "Mythic+ Dungeons",
            "follower:mythic-plus",
            show_challenges && view.page == GroupFinderPage::MythicPlus,
        ),
    ];
    let visible_tabs = if show_challenges {
        &tabs[..]
    } else {
        &tabs[..2]
    };
    panel_tabs(
        visible_tabs,
        (TABS_LEFT, FRAME_H + 30.0 - 32.0),
        PanelTabResize {
            max_width: Some((FRAME_W - TABS_LEFT) / visible_tabs.len() as f32),
            ..PanelTabResize::default()
        },
        ui_toolkit::tab_art::TabLayout::Panel,
    )
}
fn categories() -> Element {
    [
        ("Dungeon Finder", 133_076, true),
        ("Raid Finder", 341_547, false),
        ("Premade Groups", 464_820, false),
    ]
    .into_iter()
    .enumerate()
    .flat_map(|(index, (title, icon, enabled))| category(index, title, icon, enabled))
    .collect()
}
/// GroupFinderGroupButtonTemplate; PVEFrame.lua no-scenarios anchors101/191/281.
fn category(index: usize, title: &str, icon: u32, enabled: bool) -> Element {
    let name = format!("GroupFinderFrameGroupButton{}", index + 1);
    let mut art = category_surfaces(&name, icon, enabled);
    let color = if enabled {
        NORMAL_FONT_COLOR
    } else {
        "0.5,0.5,0.5,1"
    };
    art.extend(label(
        format!("{name}Name"),
        title,
        (83.0, 0.0, 106.0, 60.0),
        (16.0, color, "LEFT"),
    ));
    let top = 101.0 + index as f32 * 90.0;
    let disabled = !enabled;
    rsx! { button { name: {DynName(name)}, width: 203.0, height: 60.0,
    left: 10.0, top, pos_type: "absolute", button_default_skin: false,
    onclick: "follower:type:follower", disabled, {art} } }
}
fn category_surfaces(name: &str, icon: u32, enabled: bool) -> Element {
    let coords = if enabled {
        "0.00390625,0.87890625,0.75195313,0.83007813"
    } else {
        "0.00390625,0.87890625,0.671875,0.75000000"
    };
    let mut art = blue_texture(
        format!("{name}Background"),
        593_918,
        (-10.5, -10.0, 224.0, 80.0),
        coords,
    );
    art.extend(named_atlas_texture(
        format!("{name}Ring"),
        "bluemenu-Ring",
        (-12.0, -17.0, 95.0, 96.0),
    ));
    art.extend(masked(
        texture(format!("{name}Icon"), icon, (2.5, -2.0, 66.0, 66.0), WHITE),
        IconMask::GroupFinderButton,
    ));
    art.extend(category_highlight(name));
    art
}
fn category_highlight(name: &str) -> Element {
    rsx! { texture { name: {DynName(format!("{name}Highlight"))},
    width: 224.0, height: 80.0, left: {-10.5}, top: -10.0, pos_type: "absolute",
    texture_fdid: 593_918, tex_coords: "0.00390625,0.87890625,0.75195313,0.83007813",
    draw_layer: "HIGHLIGHT", blend_mode: "ADD", alpha: "0.8" } }
}
/// PVEFrame.xml BlueBg, corners, lines and filigree. UVs are source TexCoords.
fn left_panel() -> Element {
    let inset = inset_border("PVEFrameLeftInset", (0.0, 0.0, 217.0, 400.0));
    let mut art = rsx! { r#frame { name: "PVEFrameLeftInset", width: 217.0, height: 400.0,
    left: 4.0, top: 24.0, pos_type: "absolute", {inset} } };
    art.extend(left_panel_textures());
    art
}
fn left_panel_textures() -> Element {
    [
        (
            "BlueBg",
            593_918,
            (7.0, 23.0, 209.0, 399.0),
            "0.00390625,0.82421875,0.18554688,0.58984375",
        ),
        (
            "TLCorner",
            593_918,
            (7.0, 23.0, 64.0, 64.0),
            "0.00390625,0.25390625,0.00097656,0.06347656",
        ),
        (
            "TRCorner",
            593_918,
            (151.0, 23.0, 64.0, 64.0),
            "0.51953125,0.76953125,0.00097656,0.06347656",
        ),
        (
            "BRCorner",
            593_918,
            (151.0, 357.0, 64.0, 64.0),
            "0.00390625,0.25390625,0.06542969,0.12792969",
        ),
        (
            "BLCorner",
            593_918,
            (7.0, 357.0, 64.0, 64.0),
            "0.26171875,0.51171875,0.00097656,0.06347656",
        ),
        (
            "LLVert",
            593_919,
            (7.0, 87.0, 43.0, 270.0),
            "0.0625,0.3984375,0,1",
        ),
        (
            "RLVert",
            593_919,
            (172.0, 87.0, 43.0, 270.0),
            "0.4140625,0.75,0,1",
        ),
        (
            "BottomLine",
            593_917,
            (71.0, 378.0, 80.0, 43.0),
            "0,1,0.359375,0.6953125",
        ),
        (
            "TopLine",
            593_917,
            (71.0, 23.0, 80.0, 43.0),
            "0,1,0.0078125,0.34375",
        ),
        (
            "TopFiligree",
            593_918,
            (19.0, 29.0, 185.0, 55.0),
            "0.00390625,0.7265625,0.12988281,0.18359375",
        ),
        (
            "BottomFiligree",
            593_918,
            (19.0, 363.0, 185.0, 55.0),
            "0.26171875,0.984375,0.06542969,0.11914063",
        ),
    ]
    .into_iter()
    .flat_map(|(part, fdid, rect, uv)| blue_texture(format!("PVEFrame{part}"), fdid, rect, uv))
    .collect()
}
fn blue_texture(
    name: String,
    fdid: u32,
    (left, top, width, height): (f32, f32, f32, f32),
    uv: &str,
) -> Element {
    rsx! { texture { name: {DynName(name)}, texture_fdid: fdid, tex_coords: uv,
    left, top, width, height, pos_type: "absolute" } }
}
fn queue_panel(shared: &SharedContext, view: &View) -> Element {
    let mut children = queue_background();
    children.extend(roles(view));
    children.extend(dungeon_type(view));
    children.extend(label(
        "LFDQueueFrameFollowerTitle".into(),
        "Follower Dungeons",
        (15.0, 156.0, 280.0, 24.0),
        (18.0, NORMAL_FONT_COLOR, "LEFT"),
    ));
    children.extend(label(
        "LFDQueueFrameFollowerDescription".into(),
        &description(view),
        (15.0, 183.0, 280.0, 37.0),
        (12.0, WHITE, "LEFT"),
    ));
    children.extend(dungeon_list(shared, view));
    children.extend(panel_button(
        "LFDQueueFrameFindGroupButton".into(),
        "Find Group",
        "follower:queue",
        view.can_queue(),
        (101.5, 402.0, 135.0, 22.0),
    ));
    rsx! { r#frame { name: "LFDParentFrame", width: 338.0, height: 428.0,
    left: QUEUE_LEFT, top: 0.0, pos_type: "absolute", {children} } }
}
/// LFDFrame.xml: role backdrop, tiled InsetFrameTemplate, and queue paper at BOTTOMLEFT6,26.
fn queue_background() -> Element {
    let mut art = rsx! { texture {
        name: "LFDParentFrameRoleBackground", texture_fdid: 517_165,
        width: 512.0, height: 128.0, left: 2.0, top: 25.0,
        pos_type: "absolute", draw_layer: "BACKGROUND",
    } };
    art.extend(top_tile_streaks());
    let inset_background = rsx! { texture {
        name: "LFDParentFrameInsetBg", texture_fdid: 374_154,
        width: 328.0, height: 342.0, left: 0.0, top: 0.0,
        pos_type: "absolute", draw_layer: "BACKGROUND", horiz_tile: true, vert_tile: true,
    } };
    art.extend(
        rsx! { r#frame { name: "LFDParentFrameInset", width: 328.0, height: 342.0,
        left: 4.0, top: 60.0, pos_type: "absolute", {inset_background} } },
    );
    let paper = rsx! { texture {
        name: "LFDQueueFrameBackground", texture_fdid: 337_492,
        width: 512.0, height: 256.0, left: 6.0, top: 146.0,
        pos_type: "absolute", draw_layer: "BORDER",
    } };
    art.extend(
        rsx! { r#frame { name: "LFDQueueFrame", width: 338.0, height: 428.0,
        left: 0.0, top: 0.0, pos_type: "absolute", {paper} } },
    );
    art.extend(inset_border(
        "LFDParentFrameInsetBorder",
        (4.0, 60.0, 328.0, 342.0),
    ));
    art
}
/// LFDFrame.xml: 256×43 atlas tile, stretched across the frame's 336px top span at y=-21.
fn top_tile_streaks() -> Element {
    let mut art = named_atlas_texture(
        "LFDParentFrameTopTileStreaks".into(),
        "_UI-Frame-TopTileStreaks",
        (0.0, -21.0, 336.0, 43.0),
    );
    let [WidgetChild::Widget(texture)] = art.as_mut_slice() else {
        unreachable!("top tile atlas art is one texture")
    };
    texture.attrs.extend([
        Attr::new_static("draw_layer", "BORDER".to_owned()),
        Attr::new_static("horiz_tile", "true".to_owned()),
    ]);
    art
}
fn roles(view: &View) -> Element {
    ROLE_BUTTONS
        .into_iter()
        .flat_map(|spec| role_style_button(view, spec))
        .collect()
}
fn role_style_button(view: &View, spec: RoleButtonSpec) -> Element {
    let name = format!("LFDQueueFrameRoleButton{}", spec.key);
    let state = role_button_state(view, spec);
    let art = role_button_art(&name, spec, state);
    let title = crate::auction_mail::text(spec.tooltip_title);
    let description = crate::auction_mail::text(spec.tooltip_text);
    // LFGRoleButtonTemplate leaves hover active; LFDRoleButton_OnEnter appends a red reason.
    let mut button = rsx! { button { name: {DynName(name)}, width: 48.0, height: 48.0, left: {spec.left},
    top: 46.0, pos_type: "absolute", button_default_skin: false,
    button_atlas_highlight: "checkbox-minimal", button_highlight_blend_mode: "ADD",
    button_highlight_size: ROLE_CHECKBOX_HIGHLIGHT_SIZE,
    button_highlight_offset: ROLE_CHECKBOX_HIGHLIGHT_OFFSET,
    tooltip_title: {title}, tooltip_text: {description}, tooltip_wrap: true,
    tooltip_anchor: "ANCHOR_RIGHT", motion_scripts_while_disabled: true,
    disabled_tooltip_color: "1,0,0,1",
    onclick: {spec.action}, disabled: {state.disabled}, {art} } };
    if let Some(reason) = state.disabled_reason {
        let [WidgetChild::Widget(owner)] = button.as_mut_slice() else {
            unreachable!("a role button renders one widget");
        };
        owner
            .attrs
            .push(Attr::new_static("disabled_tooltip", reason.into()));
    }
    button
}
fn role_button_state(view: &View, spec: RoleButtonSpec) -> RoleButtonState {
    // Retail does not supply a queue-lock string here. Report the client's actual lock state.
    let disabled_reason = if view.pending {
        Some("You cannot change roles while your queue request is pending.")
    } else if view.matched() {
        Some("You cannot change roles in an active follower dungeon.")
    } else {
        None
    };
    let guide_unavailable = spec.role.is_none() && !view.leader_available;
    let disabled = disabled_reason.is_some() || guide_unavailable;
    let checked = match spec.role {
        Some(role) => view.role == role,
        None => view.volunteer_leader,
    };
    let atlas = if disabled {
        spec.disabled_atlas.unwrap_or(spec.atlas)
    } else {
        spec.atlas
    };
    RoleButtonState {
        disabled,
        disabled_reason,
        checked,
        atlas,
    }
}
fn role_button_art(name: &str, spec: RoleButtonSpec, state: RoleButtonState) -> Element {
    let mut art = Element::new();
    if spec.background {
        art.extend(
            rsx! { texture { name: {DynName(format!("{name}Background"))},
            texture_atlas: {format!("{}-Background", spec.atlas)}, width: 80.0, height: 80.0,
            left: -16.0, top: -16.0, pos_type: "absolute", draw_layer: "BACKGROUND" } },
        );
    }
    art.extend(named_atlas_texture(
        format!("{name}Icon"),
        state.atlas,
        (0.0, 0.0, 48.0, 48.0),
    ));
    if spec.role.is_some() || !state.disabled {
        art.extend(role_checkbox(name, state.checked));
    }
    art
}
fn role_checkbox(name: &str, checked: bool) -> Element {
    let mut art = named_atlas_texture(
        format!("{name}CheckBox"),
        "checkbox-minimal",
        (-3.5, 30.5, 21.0, 20.3),
    );
    if checked {
        art.extend(named_atlas_texture(
            format!("{name}Check"),
            "checkmark-minimal",
            (-3.5, 30.5, 21.0, 20.3),
        ));
    }
    art
}
fn dungeon_type(view: &View) -> Element {
    let mut elements = label(
        "LFDQueueFrameTypeDropdownName".into(),
        "Type:",
        (6.0, 116.5, 115.0, 24.0),
        (13.0, NORMAL_FONT_COLOR, "RIGHT"),
    );
    elements.extend(type_dropdown(view.type_open));
    if view.type_open {
        elements.extend(type_menu());
    }
    elements
}
fn type_dropdown(open: bool) -> Element {
    dropdown_button_with_state(
        DropdownButton {
            frame_name: "LFDQueueFrameTypeDropdown",
            label_name: "LFDQueueFrameTypeDropdownText",
            arrow_name: "LFDQueueFrameTypeDropdownArrow",
            text: "Follower Dungeons",
            width: 200.0,
            height: 25.0,
            x: 131.0,
            y: -116.0,
            background_color: "",
            text_color: NORMAL_FONT_COLOR,
            arrow_color: "",
            onclick: Some("follower:type"),
        },
        DropdownState {
            open,
            ..Default::default()
        },
    )
}
fn type_menu() -> Element {
    let item = ContextMenuItem {
        name: "LFDQueueFrameTypeFollower",
        label: "Follower Dungeons",
        action: "follower:type:follower",
    };
    let width = 200.0;
    let rows = menu_element(
        item,
        MenuElementKind::Radio { checked: true },
        true,
        menu_row_rect_with_heading(width, 0, false),
    );
    context_menu_with_rows(
        ContextMenu {
            frame_name: "LFDQueueFrameTypeDropdownMenu",
            title_name: "LFDQueueFrameTypeTitle",
            divider_name: "LFDQueueFrameTypeDivider",
            title: "",
            hidden: false,
            width,
            x: 131.0,
            y: 141.0,
            items: &[item],
        },
        rows,
    )
}
fn description(view: &View) -> String {
    if let Some(error) = view.state.as_ref().and_then(|state| state.error.as_ref()) {
        return error.clone();
    }
    if view.pending {
        return "Waiting for server admission…".into();
    }
    if view.matched() {
        return "Follower party ready.".into();
    }
    match &view.catalog {
        None => "Loading available follower dungeons…".into(),
        Some(catalog) if catalog.entries.is_empty() => {
            "No follower dungeons have prepared instance data.".into()
        }
        Some(_) => "NPC companions fill the remaining tank, healer and damage roles.".into(),
    }
}
fn dungeon_list(shared: &SharedContext, view: &View) -> Element {
    let count = view
        .catalog
        .as_ref()
        .map_or(0, |catalog| catalog.entries.len());
    let height = (count as f32 * ROW_HEIGHT as f32).max(LIST_HEIGHT);
    let geometry = pixel_geometry(LIST_HEIGHT, height, LIST_HEIGHT);
    let offset = geometry.clamp(shared.scroll_first_row(FOLLOWER_LIST));
    let child_top = -(offset as f32);
    let config = scroll_list_attr(&geometry);
    let rows: Element = view
        .catalog
        .iter()
        .flat_map(|catalog| &catalog.entries)
        .enumerate()
        .flat_map(|(index, entry)| dungeon_row(view, entry.id, &entry.name, index))
        .collect();
    let bar = MinimalScrollBar {
        list: FOLLOWER_LIST,
        left: 303.0,
        top: 4.0,
        height: LIST_HEIGHT - 8.0,
        geometry,
        offset,
        unscrollable: Unscrollable::HideThumb,
    };
    rsx! { r#frame { name: "LFDQueueFrameFollowerScrollBox", width: 317.0, height: LIST_HEIGHT,
        left: 5.0, top: 225.0, pos_type: "absolute", mouse_enabled: true, scroll_list: config,
        r#frame { name: "LFDQueueFrameFollowerScrollChild", width: 295.0, height,
            left: 0.0, top: child_top, pos_type: "absolute", {rows} }
        {bar.element()}
    } }
}
fn dungeon_row(view: &View, id: u32, title: &str, index: usize) -> Element {
    let name = format!("LFDQueueFrameFollowerDungeon{id}");
    let top = index as f32 * ROW_HEIGHT as f32;
    let lock_reason = view.level_lock_key(id).map(localize_error);
    let enabled = view.can_select(id);
    let action = format!("follower:select:{id}");
    let mut art = build_dungeon_row_icon(&name, id, view, lock_reason.is_some(), enabled, &action);
    art.extend(build_dungeon_row_label(&name, title, enabled));
    crate::selection_list::build_row_with_disabled_tooltip(
        name,
        &action,
        enabled,
        (0.0, top, 295.0, ROW_HEIGHT as f32),
        (&crate::selection_list::AUTHORED, view.selected == Some(id)),
        art,
        lock_reason.as_deref(),
    )
}

fn build_dungeon_row_icon(
    name: &str,
    id: u32,
    view: &View,
    locked: bool,
    enabled: bool,
    action: &str,
) -> Element {
    if locked {
        return build_retail_dungeon_lock_icon(name);
    }
    let (left, top, width, height) = RETAIL_DUNGEON_CHECKBOX_RECT;
    let disabled = !enabled;
    let action = if enabled { action } else { "" };
    rsx! { button {
        name: {DynName(format!("{name}CheckBox"))},
        width, height, left, top, pos_type: "absolute", button_default_skin: false,
        button_checked: {view.selected == Some(id)}, onclick: action, disabled,
        button_fdid_up: RETAIL_DUNGEON_CHECKBOX_UP_FDID,
        button_fdid_pressed: RETAIL_DUNGEON_CHECKBOX_PRESSED_FDID,
        button_fdid_highlight: RETAIL_DUNGEON_CHECKBOX_HIGHLIGHT_FDID,
        button_highlight_blend_mode: "ADD",
        button_fdid_checked: RETAIL_DUNGEON_CHECKBOX_CHECK_FDID,
        button_fdid_disabled_checked: RETAIL_DUNGEON_CHECKBOX_DISABLED_CHECK_FDID,
    } }
}

fn build_retail_dungeon_lock_icon(name: &str) -> Element {
    let (left, top, width, height) = RETAIL_DUNGEON_LOCK_ICON_RECT;
    rsx! { texture {
        name: {DynName(format!("{name}LockedIndicator"))},
        width, height, texture_fdid: RETAIL_DUNGEON_LOCK_ICON_FDID,
        tex_coords: RETAIL_DUNGEON_LOCK_ICON_TEX_COORDS,
        left, top, pos_type: "absolute", draw_layer: "ARTWORK",
    } }
}

fn build_dungeon_row_label(name: &str, title: &str, enabled: bool) -> Element {
    let color = if enabled {
        NORMAL_FONT_COLOR
    } else {
        "0.5,0.5,0.5,1"
    };
    label(
        format!("{name}InstanceName"),
        title,
        (40.0, 0.0, 255.0, 20.0),
        (13.0, color, "LEFT"),
    )
}
