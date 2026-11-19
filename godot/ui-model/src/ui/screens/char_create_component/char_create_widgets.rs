use ui_toolkit::rsx;
use ui_toolkit::widget_def::Element;

use crate::char_create_data::{FULL_ICON, Faction, RACE_ICON_ATLAS, RaceInfo, race_atlas_crop};
use crate::icon_mask::IconMask;
use crate::survival_races::survival_race_text;
use crate::ui::screens::default_button_atlas::{
    DISABLED as BUTTON_ATLAS_DISABLED, HIGHLIGHT as BUTTON_ATLAS_HIGHLIGHT,
    PRESSED as BUTTON_ATLAS_PRESSED, UP as BUTTON_ATLAS_UP,
};
use crate::ui::widgets::font_string::{FontColor, GameFont, JustifyH};

use super::reference_layout::*;
use super::{
    BACK_BUTTON, COLOR_DISABLED, COLOR_GOLD, COLOR_WHITE, CREATE_BUTTON, CREATE_NAME_INPUT,
    CameraControl, CharCreateAction, CharCreateMode, CharCreateUiState, CustomizationCategoryUi,
    DynName, ERROR_TEXT, NEXT_BUTTON,
};

/// Text size of character select's equally sized Enter World button.
const NAV_FONT_SIZE: f32 = 18.0;

pub(super) fn atlas_centered(
    name: String,
    atlas: &str,
    width: f32,
    height: f32,
    hidden: bool,
) -> Element {
    rsx! {
        texture { name: DynName(name), width, height, texture_atlas: atlas, hidden,
            pos_type: "absolute", left: "50%", top: "50%", translate_x: "-50%", translate_y: "-50%",
        }
    }
}

fn ring(name: &str, atlas: &str, size: [f32; 2]) -> Element {
    atlas_centered(format!("{name}_Ring"), atlas, size[0], size[1], false)
}

fn hover_ring_art<'a>(
    selected: bool,
    ring_atlas: &'a str,
    ring_size: [f32; 2],
    selected_size: f32,
) -> (&'a str, String) {
    let (atlas, [width, height]) = if selected {
        ("charactercreate-ring-select", [selected_size; 2])
    } else {
        (ring_atlas, ring_size)
    };
    (atlas, format!("{width},{height}"))
}

fn selection_ring(name: &str, size: f32, selected: bool) -> Element {
    atlas_centered(
        format!("{name}_Selected"),
        "charactercreate-ring-select",
        size,
        size,
        !selected,
    )
}

/// `crop` is the normalized (left, right, top, bottom) region of `fdid`, rounded by the
/// `RingedMaskedButtonTemplate` `CircleMask` (RingedFrameTemplate.xml:51).
fn icon(name: &str, fdid: u32, crop: [f32; 4], size: f32, disabled: bool) -> Element {
    let alpha = if disabled { 0.25 } else { 1.0 };
    let coords = format!("{},{},{},{}", crop[0], crop[1], crop[2], crop[3]);
    rsx! {
        texture { name: DynName(format!("{name}_Icon")), width: size, height: size,
            texture_fdid: fdid, alpha, tex_coords: {coords.as_str()}, mask: IconMask::Circle,
            pos_type: "absolute", left: "50%", top: "50%", translate_x: "-50%", translate_y: "-50%",
        }
    }
}

/// `size` is the label box and `font_size` its text; the text word-wraps in the box.
fn tile_label(
    frame_name: &str,
    label: &str,
    size: [f32; 2],
    font_size: f32,
    y: f32,
    color: FontColor,
    hidden: bool,
) -> Element {
    rsx! {
        fontstring { name: DynName(format!("{frame_name}_Label")), width: size[0], height: size[1],
            text: label, hidden, font: GameFont::FrizQuadrata, font_size, font_color: color,
            pos_type: "absolute", left: "50%", top: y, translate_x: "-50%",
        }
    }
}

/// `label` is the race's name; survival creation shows its survival name.
fn race_button(race: &RaceInfo, label: &str, selected: bool, position: [f32; 2]) -> Element {
    let frame_name = format!("Race_{}", race.id);
    let ring_atlas = match race.faction {
        Faction::Alliance => "charactercreate-ring-alliance",
        Faction::Horde => "charactercreate-ring-horde",
    };
    let (highlight_atlas, highlight_size) =
        hover_ring_art(selected, ring_atlas, [139.0, 140.0], 118.0);
    rsx! {
        button { name: DynName(frame_name.clone()), width: 79.0, height: 79.0,
            button_default_skin: "false",
            onclick: CharCreateAction::SelectRace(race.id),
            button_atlas_highlight: highlight_atlas, button_highlight_size: highlight_size,
            pos_type: "absolute", left: position[0], top: position[1],
            {icon(&frame_name, race.icon_fdid, race.icon_crop, 79.0, false)}
            {ring(&frame_name, ring_atlas, [139.0, 140.0])}
            {selection_ring(&frame_name, 118.0, selected)}
            // Retail's RaceName is a child Frame holding the OVERLAY FontString
            // (Blizzard_CharacterCreate.xml:90-104), a level above the next race's icon.
            r#frame { name: DynName(format!("{frame_name}RaceName")), width: 79.0, height: 79.0,
                pos_type: "absolute", left: 0.0, top: 0.0,
                {tile_label(&frame_name, label, [112.0, 40.0], 12.0, 72.0, COLOR_GOLD, !selected)}
            }
        }
    }
}

fn calculate_race_button_position(
    faction: Faction,
    allied: bool,
    index: usize,
    step: f32,
) -> [f32; 2] {
    let x = match (faction, allied) {
        (Faction::Alliance, false) => 68.0,
        (Faction::Alliance, true) => 165.0,
        (Faction::Horde, false) => 103.0,
        (Faction::Horde, true) => 6.0,
    };
    let top = if allied { 174.0 } else { 106.0 };
    [x, top + index as f32 * step]
}

fn build_faction_race_buttons(faction: Faction, state: &CharCreateUiState) -> Element {
    let races: Vec<_> = crate::char_create_data::offered_races(state.survival.is_some())
        .filter(|race| race.faction == faction)
        .collect();
    let base_count = races.iter().filter(|race| race.id < 27).count();
    let allied_count = races.len() - base_count;
    let space = state.viewport_height as f32 - 106.0 - NAV_HEIGHT - NAV_BOTTOM - 20.0;
    // The allied column starts 68 px lower, so it fits in less space.
    let gap = fit_spacing(space, base_count, 79.0, 18.0).min(fit_spacing(
        space - 68.0,
        allied_count,
        79.0,
        18.0,
    ));
    let step = 79.0 + gap;
    let mut counts = [0, 0];
    races
        .into_iter()
        .flat_map(|race| {
            let allied = race.id >= 27;
            let column = usize::from(allied);
            let position = calculate_race_button_position(faction, allied, counts[column], step);
            counts[column] += 1;
            let label = if state.survival.is_some() {
                survival_race_text(race.id, race.name)
            } else {
                race.name
            };
            race_button(race, label, race.id == state.selected_race, position)
        })
        .collect()
}

fn build_faction_header(name: &str, alliance: bool) -> Element {
    let (atlas, icon_x, text_x, justify) = if alliance {
        ("charactercreate-icon-alliance", 3.0, 77.0, JustifyH::Left)
    } else {
        ("charactercreate-icon-horde", 155.0, 6.0, JustifyH::Right)
    };
    rsx! {
        texture { name: DynName(format!("{name}Emblem")), width: 92.0, height: 100.0,
            texture_atlas: atlas, pos_type: "absolute", left: icon_x, top: 10.0,
        }
        fontstring { name: DynName(format!("{name}Label")), width: 167.0, height: 26.0,
            text: name, font: GameFont::FrizQuadrata, font_size: 20.0, font_color: COLOR_GOLD, justify_h: justify,
            pos_type: "absolute", left: text_x, top: 47.0,
        }
    }
}

pub(super) fn faction_column(faction: Faction, state: &CharCreateUiState) -> Element {
    let alliance = faction == Faction::Alliance;
    let name = if alliance { "Alliance" } else { "Horde" };
    let x = if alliance {
        0.0
    } else {
        state.viewport_width as f32 - 250.0
    };
    let buttons = build_faction_race_buttons(faction, state);
    rsx! {
        r#frame { name: DynName(format!("{name}Races")), width: 250.0, height: "fill",
            pos_type: "absolute", left: x, top: 0.0,
            {build_faction_header(name, alliance)}
            {buttons}
        }
    }
}

pub(super) struct ClassStyleChoice<'a> {
    pub frame_name: String,
    pub label: &'a str,
    pub icon_fdid: u32,
    pub action: CharCreateAction,
}

/// The Retail class button's mask, ring, hover, checked and disabled art.
pub(super) fn class_style_button(
    choice: ClassStyleChoice<'_>,
    selected: bool,
    available: bool,
    bounds: [f32; 3],
) -> Element {
    let ClassStyleChoice {
        frame_name,
        label,
        icon_fdid,
        action,
    } = choice;
    let disabled = !available;
    let ring_atlas = if disabled {
        "charactercreate-ring-metaldark-disabled"
    } else {
        "charactercreate-ring-metaldark"
    };
    let color = if disabled {
        COLOR_DISABLED
    } else if selected {
        COLOR_GOLD
    } else {
        COLOR_WHITE
    };
    // Retail `ClassName`: GameFontNormalMed2 (Friz Quadrata 13) in an 85x50 box, TOP
    // 3 px above the icon's BOTTOM (Blizzard_CharacterCreate.xml:72-77); `SetScale`
    // scales the whole button (Blizzard_CharacterCreate.lua UpdateClassButtons).
    let scale = bounds[2] / 67.0;
    let onclick = action.when_enabled(available);
    let (highlight_atlas, highlight_size) = hover_ring_art(
        selected && available,
        ring_atlas,
        [116.0 * scale, 117.0 * scale],
        99.0 * scale,
    );
    rsx! {
        button { name: DynName(frame_name.clone()), width: bounds[2], height: bounds[2], disabled,
            button_default_skin: "false",
            onclick,
            button_atlas_highlight: highlight_atlas, button_highlight_size: highlight_size,
            pos_type: "absolute", left: bounds[0], top: bounds[1],
            {icon(&frame_name, icon_fdid, FULL_ICON, bounds[2], disabled)}
            {ring(&frame_name, ring_atlas, [116.0 * scale, 117.0 * scale])}
            {selection_ring(&frame_name, 99.0 * scale, selected && available)}
            {tile_label(&frame_name, label, [85.0 * scale, 50.0 * scale], 13.0 * scale, bounds[2] - 3.0 * scale, color, false)}
        }
    }
}

pub(super) fn category_button(
    category: &CustomizationCategoryUi,
    selected: bool,
    x: f32,
) -> Element {
    let frame_name = format!("Category_{}", category.id);
    let (highlight_atlas, highlight_size) = hover_ring_art(
        selected,
        "charactercreate-ring-metallight",
        [108.0, 109.0],
        93.0,
    );
    let normal = category
        .icon_atlas
        .as_deref()
        .map(|atlas| {
            atlas_centered(
                format!("{frame_name}_Icon"),
                atlas,
                104.0,
                105.0,
                selected && category.selected_icon_atlas.is_some(),
            )
        })
        .unwrap_or_default();
    let active = category
        .selected_icon_atlas
        .as_deref()
        .map(|atlas| {
            atlas_centered(
                format!("{frame_name}_SelectedIcon"),
                atlas,
                104.0,
                105.0,
                !selected,
            )
        })
        .unwrap_or_default();
    rsx! {
        button { name: DynName(frame_name.clone()), width: CATEGORY_WIDTH, height: CATEGORY_HEIGHT,
            button_default_skin: "false",
            onclick: CharCreateAction::SelectCategory(category.id),
            hit_rect_insets: "15,15,15,15",
            button_atlas_highlight: highlight_atlas, button_highlight_size: highlight_size,
            pos_type: "absolute", left: x, top: 0.0,
            {normal}
            {active}
            {ring(&frame_name, "charactercreate-ring-metallight", [108.0, 109.0])}
            {selection_ring(&frame_name, 93.0, selected)}
        }
    }
}

pub(super) fn small_button(
    name: &str,
    icon_atlas: &str,
    action: CharCreateAction,
    x: f32,
    y: f32,
) -> Element {
    rsx! {
        button { name: DynName(name.to_string()), width: 48.0, height: 48.0, onclick: action,
            button_atlas_up: BUTTON_ATLAS_UP,
            button_atlas_pressed: BUTTON_ATLAS_PRESSED,
            button_atlas_highlight: BUTTON_ATLAS_HIGHLIGHT,
            button_atlas_disabled: BUTTON_ATLAS_DISABLED,
            pos_type: "absolute", left: x, top: y,
            {atlas_centered(format!("{name}_Icon"), icon_atlas, 24.0, 23.0, false)}
        }
    }
}

pub(super) fn camera_controls() -> Element {
    let controls = [
        (CameraControl::Reset, "common-icon-undo", 0.0),
        (CameraControl::ZoomOut, "common-icon-zoomout", 43.0),
        (CameraControl::ZoomIn, "common-icon-zoomin", 86.0),
        (CameraControl::RotateLeft, "common-icon-rotateleft", 159.0),
        (CameraControl::RotateRight, "common-icon-rotateright", 202.0),
    ];
    let buttons: Element = controls
        .into_iter()
        .flat_map(|(control, atlas, x)| {
            small_button(
                &format!("Camera_{}", control.as_str()),
                atlas,
                CharCreateAction::Camera(control),
                x,
                0.0,
            )
        })
        .collect();
    rsx! {
        r#frame { name: "CharCreateCameraControls", width: 250.0, height: 48.0,
            pos_type: "absolute", left: 40.0, top: 30.0,
            {buttons}
        }
    }
}

fn body_type_button(sex: u8, selected: bool, x: f32) -> Element {
    let name = format!("CharCreateSex_{sex}");
    let (highlight_atlas, highlight_size) = hover_ring_art(
        selected,
        "charactercreate-ring-metaldark",
        [99.0, 100.0],
        84.0,
    );
    let atlas = match (sex, selected) {
        (0, false) => "charactercreate-gendericon-male",
        (0, true) => "charactercreate-gendericon-male-selected",
        (_, false) => "charactercreate-gendericon-female",
        (_, true) => "charactercreate-gendericon-female-selected",
    };
    rsx! {
        button { name: DynName(name.clone()), width: 46.0, height: 46.0,
            button_default_skin: "false",
            onclick: CharCreateAction::SelectSex(sex),
            button_atlas_highlight: highlight_atlas, button_highlight_size: highlight_size,
            pos_type: "absolute", left: x, top: 0.0,
            {atlas_centered(format!("{name}_Icon"), atlas, 46.0, 46.0, false)}
            {ring(&name, "charactercreate-ring-metaldark", [99.0, 100.0])}
            {selection_ring(&name, 84.0, selected)}
        }
    }
}

/// Retail `CharCustomizeFrame.AlteredForms`: TOPRIGHT -41,-37, 79 px masked buttons
/// 18 px apart (Blizzard_CharacterCustomize.xml:19-31, 88-95).
const ALTERED_FORM_SIZE: f32 = 79.0;
const ALTERED_FORM_SPACING: f32 = 18.0;
const ALTERED_FORMS_WIDTH: f32 = 2.0 * ALTERED_FORM_SIZE + ALTERED_FORM_SPACING;

/// `raceicon128-dracthyr-*` and `raceicon128-dracthyrvisage-*` in atlas 897, per sex.
fn altered_form_icon(visage: bool, sex: u8) -> [f32; 4] {
    let top = match (visage, sex) {
        (false, 0) => 521,
        (false, _) => 391,
        (true, 0) => 781,
        (true, _) => 651,
    };
    race_atlas_crop(261, 389, top, top + 128)
}

pub(super) fn altered_form_buttons(state: &CharCreateUiState) -> Element {
    let Some(visage_shown) = state
        .altered_form
        .filter(|_| state.mode == CharCreateMode::Customize)
    else {
        return Element::default();
    };
    let left = state.viewport_width as f32 - 41.0 - ALTERED_FORMS_WIDTH;
    [false, true]
        .into_iter()
        .enumerate()
        .flat_map(|(index, visage)| {
            let frame_name = format!("Form_{}", u8::from(visage));
            let selected = visage == visage_shown;
            let (highlight_atlas, highlight_size) = hover_ring_art(
                selected,
                "charactercreate-ring-metallight",
                [139.0, 140.0],
                118.0,
            );
            let x = left + index as f32 * (ALTERED_FORM_SIZE + ALTERED_FORM_SPACING);
            rsx! {
                button { name: DynName(frame_name.clone()), width: ALTERED_FORM_SIZE, height: ALTERED_FORM_SIZE,
                    button_default_skin: "false",
                    onclick: CharCreateAction::SetForm(visage),
                    button_atlas_highlight: highlight_atlas, button_highlight_size: highlight_size,
                    pos_type: "absolute", left: x, top: 37.0,
                    {icon(&frame_name, RACE_ICON_ATLAS, altered_form_icon(visage, state.selected_sex), ALTERED_FORM_SIZE, false)}
                    {ring(&frame_name, "charactercreate-ring-metallight", [139.0, 140.0])}
                    {selection_ring(&frame_name, 118.0, selected)}
                }
            }
        })
        .collect()
}

pub(super) fn body_type_buttons(state: &CharCreateUiState) -> Element {
    // Beside the altered forms, the body types move left of them.
    let forms = if state.altered_form.is_some() {
        ALTERED_FORMS_WIDTH + ALTERED_FORM_SPACING
    } else {
        0.0
    };
    let x = match state.mode {
        CharCreateMode::RaceClass => (state.viewport_width as f32 - 114.0) / 2.0,
        CharCreateMode::Customize => state.viewport_width as f32 - 41.0 - 114.0 - forms,
    };
    let y = if state.mode == CharCreateMode::RaceClass {
        27.0
    } else {
        37.0
    };
    rsx! {
        r#frame { name: "CharCreateBodyTypes", width: 114.0, height: 46.0,
            pos_type: "absolute", left: x, top: y,
            {body_type_button(0, state.selected_sex == 0, 0.0)}
            {body_type_button(1, state.selected_sex == 1, 68.0)}
        }
    }
}

pub(super) fn name_input_field(state: &CharCreateUiState) -> Element {
    let base = "data/ui/Common-Input-Border-";
    let center = if state.name_input_focused {
        "data/ui/editbox-white-fill.ktx2"
    } else {
        "data/ui/Common-Input-Border-M.blp"
    };
    let textures = [
        format!("{base}TL.blp"),
        format!("{base}T.blp"),
        format!("{base}TR.blp"),
        format!("{base}L.blp"),
        center.to_string(),
        format!("{base}R.blp"),
        format!("{base}BL.blp"),
        format!("{base}B.blp"),
        format!("{base}BR.blp"),
    ];
    let bg = if state.name_input_focused {
        "0.14,0.10,0.07,0.5"
    } else {
        "1,1,1,1"
    };
    let name_button_disabled = !state.random_name_available;
    let name_button_action =
        CharCreateAction::RandomizeName.when_enabled(state.random_name_available);
    rsx! {
        r#frame { name: "NamePanel", width: 400.0, height: 100.0,
            pos_type: "absolute", left: "50%", top: 34.0, translate_x: "-50%",
            fontstring { name: "NameLabel", width: 300.0, height: 24.0, text: "Name",
                font: GameFont::FrizQuadrata, font_size: 20.0, font_color: COLOR_WHITE,
                pos_type: "absolute", left: "50%", translate_x: "-50%", top: 0.0,
            }
            button { name: super::RANDOM_NAME_BUTTON, width: 48.0, height: 48.0,
                disabled: name_button_disabled, onclick: name_button_action,
                hit_rect_insets: "6,6,6,6",
                button_atlas_up: BUTTON_ATLAS_UP,
                button_atlas_pressed: BUTTON_ATLAS_PRESSED,
                button_atlas_highlight: BUTTON_ATLAS_HIGHLIGHT,
                button_atlas_disabled: BUTTON_ATLAS_DISABLED,
                pos_type: "absolute", left: 2.0, top: 20.0,
                {atlas_centered("RandomNameIcon".to_string(), "charactercreate-icon-dice", 24.0, 23.0, false)}
            }
            editbox { name: CREATE_NAME_INPUT, width: 300.0, height: 38.0, text: state.name.clone(),
                font: GameFont::ArialNarrow, font_size: 20.0, font_color: COLOR_GOLD,
                text_insets: "12,5,8,8",
                nine_slice { edge_size: 8, bg_color: bg, border_color: "1,1,1,1", textures: textures, }
                pos_type: "absolute", left: "50%", translate_x: "-50%", top: 26.0,
            }
            {name_status(state)}
        }
    }
}

fn name_status(state: &CharCreateUiState) -> Element {
    // Retail NameAvailabilityState: icon is LEFT to EditBox RIGHT +22, then the
    // GameFontNormalMed2 status anchors BOTTOMLEFT to the icon's TOPRIGHT.
    // Keep the status visible without requiring a hover on our inline error.
    const ICON_LEFT: f32 = 372.0; // Right edge of the centered 300-wide input +22.
    const ICON_TOP: f32 = 35.0;
    const ICON_SIZE: f32 = 20.0;
    const STATUS_HEIGHT: f32 = 20.0;
    let hidden = state.error_text.is_none();
    let text = state.error_text.as_deref().unwrap_or("");
    let text_left = ICON_LEFT + ICON_SIZE;
    let text_top = ICON_TOP - STATUS_HEIGHT;
    rsx! {
        texture { name: "CharCreateNameAvailability", texture_atlas: "common-icon-redx",
            width: ICON_SIZE, height: ICON_SIZE, hidden,
            pos_type: "absolute", left: ICON_LEFT, top: ICON_TOP,
        }
        fontstring { name: ERROR_TEXT, width: 400.0, height: STATUS_HEIGHT, text, hidden,
            font_object: super::CREATION_STATUS_FONT, font_color: FontColor::new(1.0, 0.1, 0.1, 1.0),
            justify_h: "LEFT", pos_type: "absolute", left: text_left, top: text_top,
        }
    }
}

pub(super) fn bottom_buttons(mode: CharCreateMode, forward_enabled: bool) -> Element {
    let forward_disabled = !forward_enabled;
    let (forward_name, text, action) = match mode {
        CharCreateMode::RaceClass => (NEXT_BUTTON, "Customize", CharCreateAction::NextMode),
        CharCreateMode::Customize => (
            CREATE_BUTTON,
            "Create Character",
            CharCreateAction::CreateConfirm,
        ),
    };
    rsx! {
        button { name: BACK_BUTTON, width: NAV_WIDTH, height: NAV_HEIGHT,
            text: "Back", font_size: NAV_FONT_SIZE, onclick: CharCreateAction::Back,
            button_atlas_up: BUTTON_ATLAS_UP,
            button_atlas_pressed: BUTTON_ATLAS_PRESSED,
            button_atlas_highlight: BUTTON_ATLAS_HIGHLIGHT,
            button_atlas_disabled: BUTTON_ATLAS_DISABLED,
            pos_type: "absolute", left: NAV_SIDE, bottom: NAV_BOTTOM,
        }
        button { name: forward_name, width: NAV_WIDTH, height: NAV_HEIGHT,
            text, font_size: NAV_FONT_SIZE, onclick: {action.when_enabled(forward_enabled)},
            disabled: forward_disabled,
            button_atlas_up: BUTTON_ATLAS_UP,
            button_atlas_pressed: BUTTON_ATLAS_PRESSED,
            button_atlas_highlight: BUTTON_ATLAS_HIGHLIGHT,
            button_atlas_disabled: BUTTON_ATLAS_DISABLED,
            pos_type: "absolute", right: NAV_SIDE, bottom: NAV_BOTTOM,
        }
    }
}
