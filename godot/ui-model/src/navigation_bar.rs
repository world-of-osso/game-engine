//! Retail 12.1.5.70783 Blizzard_FrameXML/Mainline/NavigationBar.xml and .lua.
//! The caller provides measured captions and owns the state of each popup.
use crate::menu_primitives::{ContextMenuItem, MenuElementKind, context_menu_description};
use crate::quest_art::DynName;
use ui_toolkit::{rsx, widget_def::Element};

pub const HEIGHT: f32 = 34.0;
const BUTTON_HEIGHT: f32 = 30.0;
const WIDTH_BUFFER: f32 = 20.0;
const HOME_OVERLAP: f32 = -15.0;
const OVERFLOW_OVERLAP: f32 = -18.0;
const OVERFLOW_WIDTH: f32 = 44.0;
const CAPTION_HEIGHT: f32 = 12.0;
const HOME_PADDING: f32 = 50.0;
const CRUMB_PADDING: f32 = 30.0;
const CRUMB_WITH_MENU_PADDING: f32 = 53.0;
const SEAM_WIDTH: f32 = 21.0;
const MENU_ARROW_WIDTH: f32 = 27.0;
const MENU_ARROW_RIGHT_INSET: f32 = 2.0;
const MENU_ARROW_HEIGHT: f32 = 31.0;
const MENU_ART_SIZE: f32 = 32.0;

// Both Retail and Forever XML point to these files. The Forever atlas has no NavMenu members.
const SHEET: u32 = 516763;
const TILE: u32 = 516764;
const HOME_SHADOW: u32 = 423811;
const SQUARE_BUTTON_GLYPHS: u32 = 423808;
const MENU_ARROW_UP: u32 = 796424;
const MENU_ARROW_DOWN: u32 = 796423;
const MENU_MOUSE_HIGHLIGHT: u32 = 130757;

#[derive(Clone, Copy)]
pub struct NavButtonMenu<'a> {
    pub toggle_action: &'a str,
    /// A closed menu has no entries in the view; its arrow is still interactive.
    pub open_items: Option<&'a [ContextMenuItem<'a>]>,
}

#[derive(Clone, Copy)]
pub struct NavButton<'a> {
    pub name: &'a str,
    pub text: &'a str,
    pub action: &'a str,
    pub text_width: f32,
    pub menu: Option<NavButtonMenu<'a>>,
}

pub struct NavBar<'a> {
    pub name: &'a str,
    pub rect: (f32, f32, f32, f32),
    /// First element is home. The current crumb's body is disabled, not its dropdown.
    pub buttons: &'a [NavButton<'a>],
    pub overflow_action: &'a str,
    pub overflow_open: bool,
}

struct NavLayout {
    widths: Vec<f32>,
    first_shown: usize,
    positions: Vec<f32>,
}

/// NavigationBar.lua:114–123,194–222,240–265: budget full widths before overlap.
fn layout(width: f32, buttons: &[NavButton<'_>]) -> NavLayout {
    let widths: Vec<_> = buttons.iter().enumerate().map(button_width).collect();
    let first_shown = first_visible_breadcrumb(width, &widths);
    let positions = breadcrumb_positions(&widths, first_shown);
    NavLayout {
        widths,
        first_shown,
        positions,
    }
}

fn button_width((index, button): (usize, &NavButton<'_>)) -> f32 {
    if index == 0 {
        return (button.text_width + HOME_PADDING).min(128.0);
    }
    let padding = if button.menu.is_some() {
        CRUMB_WITH_MENU_PADDING
    } else {
        CRUMB_PADDING
    };
    button.text_width + padding
}

fn first_visible_breadcrumb(width: f32, widths: &[f32]) -> usize {
    let max_width = width - WIDTH_BUFFER;
    let mut total = 0.0;
    let mut first_shown = widths.len();
    for (index, w) in widths.iter().enumerate().rev() {
        total += w;
        if total <= max_width {
            first_shown = index;
        }
    }
    if first_shown > 0 {
        let visible: f32 = widths[first_shown..].iter().sum();
        if visible + OVERFLOW_WIDTH > max_width {
            first_shown = (first_shown + 1).min(widths.len());
        }
    }
    first_shown
}

fn breadcrumb_positions(widths: &[f32], first_shown: usize) -> Vec<f32> {
    let mut left = if first_shown == 0 {
        0.0
    } else {
        OVERFLOW_WIDTH + OVERFLOW_OVERLAP
    };
    widths
        .iter()
        .enumerate()
        .map(|(index, width)| {
            let x = left;
            if index >= first_shown {
                // Only home has a negative xoffset. The chevron paints over the next body.
                left += width + if index == 0 { HOME_OVERLAP } else { 0.0 };
            }
            x
        })
        .collect()
}

pub fn nav_bar(props: NavBar<'_>) -> Element {
    let (x, y, width, height) = props.rect;
    let layout = layout(width, props.buttons);
    let mut contents = rail(&props, false);
    if layout.first_shown > 0 {
        contents.extend(overflow_button(&props, &layout));
    }
    contents.extend(visible_breadcrumbs(&props, &layout));
    contents.extend(rail(&props, true));
    if props.overflow_open && layout.first_shown > 0 {
        contents.extend(overflow_menu(&props, &layout));
    }
    rsx! { r#frame { name: {DynName(props.name.into())}, left:x, top:y, width, height, pos_type:"absolute", {contents} } }
}

fn rail(props: &NavBar<'_>, overlay: bool) -> Element {
    let suffix = if overlay { "Overlay" } else { "Background" };
    let (top, bottom, level, layer) = if overlay {
        (0.2578125, 0.32421875, 50.0, "OVERLAY")
    } else {
        (0.1875, 0.25390625, 0.0, "BACKGROUND")
    };
    let coords = format!("0,1,{top},{bottom}");
    rsx! { texture {
        name:{DynName(format!("{}{suffix}",props.name))}, width:props.rect.2, height:props.rect.3,
        left:0.0,top:0.0,pos_type:"absolute",texture_fdid:TILE,tex_coords:coords.as_str(),
        horiz_tile:true,frame_level_offset:level,draw_layer:layer
    } }
}

fn visible_breadcrumbs(props: &NavBar<'_>, layout: &NavLayout) -> Element {
    let count = props.buttons.len();
    props
        .buttons
        .iter()
        .enumerate()
        .skip(layout.first_shown)
        .flat_map(|(index, button)| {
            let rect = (
                layout.positions[index],
                button_top(props),
                layout.widths[index],
            );
            // Lua:217–219 raises each preceding button one level above its successor.
            // This is what keeps its external arrow (and home's metal endcap) in front.
            let level = (count - index) as f32;
            nav_button(*button, index == 0, level == 1.0, rect, level)
        })
        .collect()
}

fn button_top(props: &NavBar<'_>) -> f32 {
    (props.rect.3 - BUTTON_HEIGHT) / 2.0
}

fn nav_button(
    button: NavButton<'_>,
    home: bool,
    current: bool,
    rect: (f32, f32, f32),
    level: f32,
) -> Element {
    let (x, y, width) = rect;
    let mut contents = if home {
        home_art(button.name, width)
    } else {
        breadcrumb_art(button.name, width, current)
    };
    let menu = button.menu.filter(|_| !home);
    contents.extend(caption(button, width, home, menu.is_some()));
    if let Some(menu) = menu {
        contents.extend(breadcrumb_menu(button.name, menu, width));
    }
    let onclick = if current { "" } else { button.action };
    let mouse_enabled = !current;
    rsx! { button {
        name:{DynName(button.name.into())},left:x,top:y,width,height:BUTTON_HEIGHT,
        frame_level_offset:level,pos_type:"absolute",button_default_skin:false,disabled:current,onclick,mouse_enabled,{contents}
    } }
}

fn caption(button: NavButton<'_>, width: f32, home: bool, has_menu: bool) -> Element {
    // XML:233–238,331–337; reserve the menu arrow's 23 additional units.
    let (left, right) = if home {
        (10.0, 30.0)
    } else if has_menu {
        (20.0, 33.0)
    } else {
        (20.0, 10.0)
    };
    rsx! { fontstring {
        name:{DynName(format!("{}Text",button.name))},width:{(width-left-right).max(0.0)},height:CAPTION_HEIGHT,
        text:button.text,font_object:"GameFontNormal",justify_h:"LEFT",word_wrap:false,max_lines:1,
        left,top:{(BUTTON_HEIGHT-CAPTION_HEIGHT)/2.0},pos_type:"absolute",frame_level_offset:0.0,draw_layer:"OVERLAY"
    } }
}

/// XML:296–337: home is a right-locked crop, not a squeezed 128px sprite.
fn home_art(name: &str, width: f32) -> Element {
    let left = 0.703125 - (width / 128.0) * 0.25;
    let rect = (0.0, 0.0, width, BUTTON_HEIGHT);
    let mut art = state_crops(
        name,
        SHEET,
        [left, 0.703125, 0.0078125, 0.2421875],
        [left, 0.703125, 0.2578125, 0.4921875],
        rect,
        "ARTWORK",
    );
    art.extend(highlight_crop(
        name,
        SHEET,
        [left, 0.713125, 0.5078125, 0.7421875],
        rect,
        1.0,
    ));
    art.extend(crop(
        format!("{name}Shadow"),
        HOME_SHADOW,
        [0.0, 1.0, 0.0, 1.0],
        (0.0, 0.0, 30.0, BUTTON_HEIGHT),
        "OVERLAY",
    ));
    art
}

/// XML:123–148,206–232: tiled button body, selection overlay, external 21x30 seam.
fn breadcrumb_art(name: &str, width: f32, current: bool) -> Element {
    let rect = (0.0, 0.0, width, BUTTON_HEIGHT);
    let mut art = state_crops(
        name,
        TILE,
        [0.0, 1.0, 0.0625, 0.12109375],
        [0.0, 1.0, 0.125, 0.18359375],
        rect,
        "ARTWORK",
    );
    if current {
        art.extend(crop(
            format!("{name}Selected"),
            SHEET,
            [0.00195313, 0.25195313, 0.375, 0.640625],
            rect,
            "OVERLAY",
        ));
    }
    art.extend(state_crops(
        &format!("{name}Arrow"),
        SHEET,
        [0.888_671_9, 0.9296875, 0.296875, 0.53125],
        [0.6328125, 0.673_828_1, 0.7578125, 0.9921875],
        (width, 0.0, SEAM_WIDTH, BUTTON_HEIGHT),
        "OVERLAY",
    ));
    art.extend(highlight_crop(
        name,
        SHEET,
        [0.00195313, 0.25195313, 0.65625, 0.921875],
        rect,
        1.0,
    ));
    art
}

/// XML:151–201: independent dropdown inside the body, not the external seam art.
fn breadcrumb_menu(name: &str, menu: NavButtonMenu<'_>, width: f32) -> Element {
    let left = width - MENU_ARROW_RIGHT_INSET - MENU_ARROW_WIDTH;
    let top = (BUTTON_HEIGHT - MENU_ARROW_HEIGHT) / 2.0;
    let mut contents = menu_arrow_art(name);
    if let Some(items) = menu.open_items {
        let menu_name = format!("{name}Menu");
        contents.extend(item_menu(
            &menu_name,
            (0.0, MENU_ARROW_HEIGHT),
            MENU_ARROW_WIDTH,
            items,
        ));
    }
    rsx! { button {
        name:{DynName(format!("{name}MenuArrowButton"))},left,top,width:MENU_ARROW_WIDTH,height:MENU_ARROW_HEIGHT,
        pos_type:"absolute",button_default_skin:false,onclick:menu.toggle_action,{contents}
    } }
}

fn menu_arrow_art(name: &str) -> Element {
    let rect = (
        (MENU_ARROW_WIDTH - MENU_ART_SIZE) / 2.0,
        (MENU_ARROW_HEIGHT - MENU_ART_SIZE) / 2.0,
        MENU_ART_SIZE,
        MENU_ART_SIZE,
    );
    let whole = [0.0, 1.0, 0.0, 1.0];
    let mut art = menu_arrow_background(format!("{name}MenuArrowUp"), MENU_ARROW_UP, rect);
    art.extend(menu_arrow_background(
        format!("{name}MenuArrowDown"),
        MENU_ARROW_DOWN,
        rect,
    ));
    art.extend(highlight_crop(
        &format!("{name}MenuArrow"),
        MENU_MOUSE_HIGHLIGHT,
        whole,
        rect,
        1.0,
    ));
    let glyph = 12.0;
    let coords = "0.453125,0.640625,0.203125,0.015625";
    art.extend(rsx! { texture {
        name:{DynName(format!("{name}MenuArrowGlyph"))},width:glyph,height:glyph,
        texture_fdid:SQUARE_BUTTON_GLYPHS,tex_coords:coords,draw_layer:"OVERLAY",frame_level_offset:0.0,
        left:{(MENU_ARROW_WIDTH-glyph)/2.0},top:{(MENU_ARROW_HEIGHT-glyph)/2.0+1.0},pos_type:"absolute"
    } });
    art
}

fn menu_arrow_background(
    name: String,
    fdid: u32,
    (x, y, width, height): (f32, f32, f32, f32),
) -> Element {
    rsx! { texture {
        name:{DynName(name)},width,height,left:x,top:y,pos_type:"absolute",texture_fdid:fdid,
        hidden:true,frame_level_offset:0.0,draw_layer:"ARTWORK"
    } }
}

fn overflow_button(props: &NavBar<'_>, layout: &NavLayout) -> Element {
    let name = format!("{}OverflowButton", props.name);
    let rect = (0.0, 0.0, OVERFLOW_WIDTH, BUTTON_HEIGHT);
    let normal = [0.54296875, 0.62890625, 0.7578125, 0.9921875];
    let mut contents = state_crops(
        &name,
        SHEET,
        normal,
        [0.453125, 0.5390625, 0.7578125, 0.9921875],
        rect,
        "ARTWORK",
    );
    contents.extend(highlight_crop(&name, SHEET, normal, rect, 0.4));
    let level = (props.buttons.len() - layout.first_shown + 1) as f32;
    rsx! { button {
        name:{DynName(name)},left:0.0,top:{button_top(props)},width:OVERFLOW_WIDTH,height:BUTTON_HEIGHT,
        frame_level_offset:level,pos_type:"absolute",button_default_skin:false,onclick:props.overflow_action,{contents}
    } }
}

fn overflow_menu(props: &NavBar<'_>, layout: &NavLayout) -> Element {
    let items: Vec<_> = props.buttons[..layout.first_shown]
        .iter()
        .map(|button| ContextMenuItem {
            name: button.name,
            label: button.text,
            action: button.action,
        })
        .collect();
    let name = format!("{}OverflowMenu", props.name);
    item_menu(
        &name,
        (0.0, button_top(props) + BUTTON_HEIGHT),
        OVERFLOW_WIDTH,
        &items,
    )
}

fn item_menu(name: &str, point: (f32, f32), width: f32, items: &[ContextMenuItem<'_>]) -> Element {
    let entries: Vec<_> = items
        .iter()
        .map(|item| (*item, MenuElementKind::Button, true))
        .collect();
    context_menu_description(name, point, width, &entries)
}

fn state_crops(
    name: &str,
    fdid: u32,
    normal: [f32; 4],
    pushed: [f32; 4],
    rect: (f32, f32, f32, f32),
    layer: &str,
) -> Element {
    let mut art = crop(format!("{name}NormalArt"), fdid, normal, rect, layer);
    let (x, y, width, height) = rect;
    let coords = uv_string(pushed);
    art.extend(rsx! { texture {
        name:{DynName(format!("{name}PushedArt"))},width,height,left:x,top:y,pos_type:"absolute",texture_fdid:fdid,
        tex_coords:coords.as_str(),hidden:true,horiz_tile:{fdid==TILE},frame_level_offset:0.0,draw_layer:layer
    } });
    art
}

fn highlight_crop(
    name: &str,
    fdid: u32,
    coords: [f32; 4],
    rect: (f32, f32, f32, f32),
    alpha: f32,
) -> Element {
    let (x, y, width, height) = rect;
    let coords = uv_string(coords);
    rsx! { texture {
        name:{DynName(format!("{name}Highlight"))},width,height,left:x,top:y,pos_type:"absolute",texture_fdid:fdid,
        tex_coords:coords.as_str(),draw_layer:"HIGHLIGHT",blend_mode:"ADD",alpha,frame_level_offset:0.0
    } }
}

fn crop(
    name: String,
    fdid: u32,
    coords: [f32; 4],
    rect: (f32, f32, f32, f32),
    layer: &str,
) -> Element {
    let (x, y, width, height) = rect;
    let coords = uv_string(coords);
    rsx! { texture {
        name:{DynName(name)},width,height,left:x,top:y,pos_type:"absolute",texture_fdid:fdid,
        tex_coords:coords.as_str(),horiz_tile:{fdid==TILE},frame_level_offset:0.0,draw_layer:layer
    } }
}

fn uv_string([left, right, top, bottom]: [f32; 4]) -> String {
    format!("{left},{right},{top},{bottom}")
}
