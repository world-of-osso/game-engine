//! Forever RealmList.xml: 640×512 HelpFrame background, column tabs and one selected row.
use crate::char_select_component::REALM_NAME;
use crate::quest_art::{DynName, named_atlas_texture};
use crate::ui::strata::FrameStrata;
use crate::ui::widgets::font_string::{GameFont, JustifyH};
use ui_toolkit::rsx;
use ui_toolkit::widget_def::Element;

pub const OPEN_REALMS: &str = "realm_list_open";
pub const CLOSE_REALMS: &str = "realm_list_close";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct RealmListState(pub bool);

pub fn realm_list(count: usize) -> Element {
    rsx! {
        r#frame { name: "RealmListOverlay", stretch: true, strata: FrameStrata::Dialog,
            mouse_enabled: true, background_color: "0,0,0,0.75", }
        r#frame {
            name: "RealmList", width: 640.0, height: 512.0, strata: FrameStrata::Dialog,
            mouse_enabled: true, pos_type: "absolute", left: "50%", top: "50%",
            translate_x: "-50%", translate_y: "-50%", margin_left: 24.0,
            {background()}
            {title()}
            {columns()}
            {realm_row(count)}
            {footer_button("RealmListOkButton", "Okay", 332.0)}
            {footer_button("RealmListCancelButton", "Cancel", 462.0)}
            button {
                name: "RealmListCloseButton", width: 32.0, height: 32.0,
                button_template: "UIPanelCloseButton", onclick: CLOSE_REALMS,
                pos_type: "absolute", left: 563.0, top: 5.0,
            }
        }
    }
}

fn background() -> Element {
    // Interface/HelpFrame/HelpFrame-{TopLeft,Top,TopRight,BotLeft,Bottom,BotRight}.
    [132081u32, 132080, 132082, 132077, 132079, 132078]
        .into_iter()
        .enumerate()
        .flat_map(|(i, fdid)| {
            let width = if i % 3 == 2 { 128.0 } else { 256.0 };
            rsx! { texture {
                name: DynName(format!("RealmListBackground{i}")), texture_fdid: fdid,
                width, height: 256.0, pos_type: "absolute",
                left: {(i % 3) as f32 * 256.0}, top: {(i / 3) as f32 * 256.0},
            } }
        })
        .collect()
}

fn title() -> Element {
    let width =
        ui_toolkit::text_measure::measure_text("Server Selection", GameFont::FrizQuadrata, 14.0)
            .expect("RealmList DialogHeader requires loaded Friz Quadrata font")
            .0
            + 64.0;
    rsx! {
        r#frame { name: "RealmListHeader", width, height: 39.0, pos_type: "absolute",
            left: 308.0, top: -11.0, translate_x: "-50%",
            {named_atlas_texture("RealmListHeaderLeft".into(), "UI-Frame-DiamondMetal-Header-CornerLeft", (0.0, 0.0, 32.0, 39.0))}
            {named_atlas_texture("RealmListHeaderRight".into(), "UI-Frame-DiamondMetal-Header-CornerRight", (width - 32.0, 0.0, 32.0, 39.0))}
            {named_atlas_texture("RealmListHeaderCenter".into(), "_UI-Frame-DiamondMetal-Header-Tile", (32.0, 0.0, width - 64.0, 39.0))}
            fontstring { name: "RealmListTitle", width, height: 16.0, text: "Server Selection",
                font_size: 14.0, color: "1,0.82,0,1", pos_type: "absolute", left: 0.0, top: 13.0, }
        }
    }
}

fn columns() -> Element {
    [("Name", 21.0, 223.0), ("Type", 244.0, 80.0), ("Characters", 324.0, 100.0), ("Population", 424.0, 138.0)]
        .into_iter()
        .flat_map(|(label, x, width)| rsx! {
            r#frame { name: DynName(format!("RealmListColumn{label}")), width, height: 19.0,
                pos_type: "absolute", left: x, top: 31.0,
                {column_texture(label, "Left", 0.0, 5.0, "0,0.078125,0,0.59375")}
                {column_texture(label, "Middle", 5.0, width - 9.0, "0.078125,0.90625,0,0.59375")}
                {column_texture(label, "Right", width - 4.0, 4.0, "0.90625,1,0,0.59375")}
                fontstring { name: DynName(format!("RealmListColumn{label}Text")), width: {width - 8.0}, height: 19.0,
                    text: label, font: GameFont::FrizQuadrata, font_size: 12.0,
                    justify_h: JustifyH::Left, pos_type: "absolute", left: 8.0, top: 0.0, }
            }
        })
        .collect()
}

fn column_texture(label: &str, part: &str, x: f32, width: f32, coords: &str) -> Element {
    rsx! { texture { name: DynName(format!("RealmListColumn{label}{part}")), texture_fdid: 131139u32,
    tex_coords: coords, width, height: 19.0, pos_type: "absolute", left: x, top: 0.0, } }
}

fn realm_row(count: usize) -> Element {
    let count = count.to_string();
    rsx! { button {
        name: "CurrentRealmRow", width: 542.0, height: 20.0, button_default_skin: false,
        onclick: CLOSE_REALMS, pos_type: "absolute", left: 22.0, top: 56.0,
        texture { name: "CurrentRealmSelected", texture_fdid: 136809u32,
            width: 542.0, height: 16.0, blend_mode: "ADD", pos_type: "absolute", left: 0.0, top: 2.0, }
        fontstring { name: "CurrentRealmName", text: REALM_NAME, width: 220.0, height: 20.0,
            font: GameFont::FrizQuadrata, font_size: 14.0, color: "1,1,1,1", justify_h: JustifyH::Left,
            pos_type: "absolute", left: 5.0, top: 0.0, }
        {row_cell("CurrentRealmType", "—", 235.0, 60.0)}
        {row_cell("CurrentRealmCharacters", &count, 335.0, 32.0)}
        {row_cell("CurrentRealmPopulation", "—", 412.0, 110.0)}
    } }
}

fn row_cell(name: &str, text: &str, x: f32, width: f32) -> Element {
    rsx! { fontstring { name: DynName(name.into()), text, width, height: 20.0,
    font: GameFont::FrizQuadrata, font_size: 12.0, color: "1,1,1,1",
    pos_type: "absolute", left: x, top: 0.0, } }
}

fn footer_button(name: &str, text: &str, x: f32) -> Element {
    rsx! { button { name: DynName(name.into()), text, width: 125.0, height: 26.0, font_size: 13.0,
    onclick: CLOSE_REALMS, button_template: "SharedButtonTemplate", pos_type: "absolute", left: x, top: 467.0, } }
}
