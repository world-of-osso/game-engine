//! Survival character creation: a starting background replaces the class
//! (game-server docs/specs/survival-mode.md "Backgrounds, skills and abilities").
use ui_toolkit::rsx;
use ui_toolkit::widget_def::{Attr, Element, WidgetChild};

use crate::ui::widgets::font_string::{GameFont, JustifyH};

use super::char_create_widgets::{ClassStyleChoice, class_style_button};
use super::reference_layout::{CLASS_PICKER_BOTTOM, class_layout};
use super::{COLOR_GOLD, CharCreateAction};

pub use shared::protocol::SurvivalBackground;

/// Starting skills, kit and signature action of each background (game-server
/// docs/specs/survival-mode.md section 4 "Backgrounds" and "Abilities"; the numbers are
/// the spec's TUNABLE defaults).
pub fn background_description(background: SurvivalBackground) -> &'static str {
    match background {
        SurvivalBackground::Medic => {
            "First Aid 3, Scavenging 1. Kit: 4 bandages, a splint, disinfectant. \
             Triage: see every injury of a target."
        }
        SurvivalBackground::Mechanic => {
            "Mechanics 3, Blunt 1. Kit: toolbox, wrench, scrap. \
             Field Repair: restore 20% durability without a bench."
        }
        SurvivalBackground::Hunter => {
            "Archery 3, Sneaking 1. Kit: bow, 20 arrows, knife. \
             Track: show tracks and zombie groups within 60 yards."
        }
        SurvivalBackground::Builder => {
            "Carpentry 3, Athletics 1. Kit: hammer, nails, planks. \
             Quick Brace: +50% health to a structure for 60 sec."
        }
        SurvivalBackground::Farmer => {
            "Farming 3, Cooking 1. Kit: hoe, 6 seed packets, watering can. \
             Forage: gather edible plants."
        }
        SurvivalBackground::Militia => {
            "Firearms 2, Blunt 1, Athletics 1. Kit: pistol, 8 bullets, club. \
             Steady Aim: aim an Aimed Shot in 0.75 sec."
        }
    }
}

/// Position of `background` in `SurvivalBackground::ALL`: its `SelectBackground` index.
pub fn background_index(background: SurvivalBackground) -> u8 {
    let position = SurvivalBackground::ALL
        .iter()
        .position(|listed| *listed == background)
        .expect("every background is listed");
    position as u8
}

pub fn background_at(index: u8) -> Option<SurvivalBackground> {
    SurvivalBackground::ALL.get(usize::from(index)).copied()
}

/// Survival creation step: `None` until the player picks a background.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurvivalCreateUi {
    pub background: Option<SurvivalBackground>,
}

pub const BACKGROUND_TITLE: &str = "Choose a Background";
const TITLE_HEIGHT: f32 = 26.0;
/// Leave room below the title for the class ring, which overhangs its button by 25 px.
const TITLE_TO_BUTTON: f32 = 56.0;

pub fn background_button_name(background: SurvivalBackground) -> String {
    format!("SurvivalBackground_{}", background.name())
}

/// Installed Retail Interface/Icons paths (community listfile; all cached as BLPs).
fn background_icon(background: SurvivalBackground) -> u32 {
    match background {
        SurvivalBackground::Medic => 133673,    // inv_misc_bandage_03
        SurvivalBackground::Mechanic => 134520, // inv_misc_wrench_01
        SurvivalBackground::Hunter => 135495,   // inv_weapon_bow_07
        SurvivalBackground::Builder => 1060564, // inv_misc_1h_lumbermallet_a_01
        SurvivalBackground::Farmer => 134058,   // inv_misc_food_wheat_01
        SurvivalBackground::Militia => 1373908, // ability_rogue_pistolshot
    }
}

fn background_button(background: SurvivalBackground, selected: bool, bounds: [f32; 3]) -> Element {
    let label = background.name();
    let choice = ClassStyleChoice {
        frame_name: background_button_name(background),
        label,
        icon_fdid: background_icon(background),
        action: CharCreateAction::SelectBackground(background_index(background)),
    };
    // All six backgrounds are available to every survivor race. The shared widget still
    // owns the disabled rendering and action policy.
    let mut element = class_style_button(choice, selected, true, bounds);
    let [WidgetChild::Widget(owner)] = element.as_mut_slice() else {
        unreachable!("the class-style button is a single tooltip owner");
    };
    // CharacterCreateClassButtonTemplate uses ANCHOR_RIGHT, x=0, y=10 (Retail y-up).
    owner.attrs.extend([
        Attr::new_dynamic("tooltip_title", label.into()),
        Attr::new_dynamic("tooltip_text", background_description(background).into()),
        Attr::new_static("tooltip_anchor", "ANCHOR_RIGHT".into()),
        Attr::new_static("tooltip_offset_y", "10".into()),
    ]);
    element
}

/// The backgrounds occupy the class grid's bottom anchor, with a title above them.
pub(super) fn background_picker(survival: &SurvivalCreateUi, viewport_width: u32) -> Element {
    let layout = class_layout(viewport_width, SurvivalBackground::ALL.len());
    let buttons: Element = SurvivalBackground::ALL
        .into_iter()
        .enumerate()
        .flat_map(|(index, background)| {
            let [x, y, size] = layout.button_bounds(index);
            let selected = survival.background == Some(background);
            background_button(background, selected, [x, TITLE_TO_BUTTON + y, size])
        })
        .collect();
    let width = layout.width;
    let height = TITLE_TO_BUTTON + layout.height;
    rsx! {
        r#frame {
            name: "SurvivalBackgroundPicker", width, height,
            pos_type: "absolute", left: "50%", bottom: CLASS_PICKER_BOTTOM, translate_x: "-50%",
            fontstring {
                name: "SurvivalBackgroundTitle", width, height: TITLE_HEIGHT,
                text: BACKGROUND_TITLE, font: GameFont::FrizQuadrata, font_size: 22.0,
                font_color: COLOR_GOLD, justify_h: JustifyH::Center,
                pos_type: "absolute", left: 0.0, top: 0.0,
            }
            {buttons}
        }
    }
}
