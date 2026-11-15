//! Survival character creation: a starting background replaces the class
//! (game-server docs/specs/survival-mode.md "Backgrounds and skills"). No Blizzard
//! screen exists; the cards reuse character select's glue card art.
use ui_toolkit::rsx;
use ui_toolkit::widget_def::Element;

use crate::ui::widgets::font_string::{FontColor, GameFont, JustifyH};

use super::{COLOR_GOLD, CharCreateAction, DynName};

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
const CARD_SIZE: [f32; 2] = [347.0, 95.0];
const CARD_GAP: f32 = 8.0;
const COLUMNS: usize = 3;
const TITLE_HEIGHT: f32 = 32.0;
/// Bottom edge of the class grid the picker replaces.
const GRID_BOTTOM: f32 = 62.0;
const COLOR_DESCRIPTION: FontColor = FontColor::new(0.92, 0.88, 0.74, 1.0);

pub fn background_card_name(background: SurvivalBackground) -> String {
    format!("SurvivalBackground_{}", background.name())
}

fn card(background: SurvivalBackground, selected: bool, position: [f32; 2]) -> Element {
    let name = background_card_name(background);
    let hide_selected = !selected;
    rsx! {
        r#frame {
            name: DynName(name.clone()), width: {CARD_SIZE[0]}, height: {CARD_SIZE[1]},
            onclick: CharCreateAction::SelectBackground(background_index(background)),
            pos_type: "absolute", left: {position[0]}, top: {position[1]},
            texture {
                name: DynName(format!("{name}Backdrop")), width: 310.0, height: 89.0,
                texture_atlas: "glues-characterselect-card-singles",
                pos_type: "absolute", left: "50%", top: "50%",
                translate_x: "-50%", translate_y: "-50%",
            }
            texture {
                name: DynName(format!("{name}Selected")), width: 342.0, height: 122.0,
                texture_atlas: "glues-characterselect-card-selected",
                vertex_color: "0.82,0.74,0.46,0.9", hidden: hide_selected,
                pos_type: "absolute", left: 7.0, top: -14.0,
            }
            fontstring {
                name: DynName(format!("{name}Name")), width: 270.0, height: 24.0,
                text: background.name(), font: GameFont::FrizQuadrata, font_size: 20.0,
                font_color: COLOR_GOLD, justify_h: JustifyH::Left,
                pos_type: "absolute", left: 40.0, top: 12.0,
            }
            fontstring {
                name: DynName(format!("{name}Description")), width: 280.0, height: 44.0,
                text: background_description(background), font: GameFont::FrizQuadrata, font_size: 12.0,
                font_color: COLOR_DESCRIPTION, justify_h: JustifyH::Left,
                pos_type: "absolute", left: 40.0, top: 40.0,
            }
        }
    }
}

/// The six backgrounds in a 3x2 grid above the bottom buttons, where the class grid
/// would be.
pub(super) fn background_picker(survival: &SurvivalCreateUi) -> Element {
    let rows = SurvivalBackground::ALL.len().div_ceil(COLUMNS);
    let width = COLUMNS as f32 * CARD_SIZE[0] + (COLUMNS - 1) as f32 * CARD_GAP;
    let height = TITLE_HEIGHT + rows as f32 * (CARD_SIZE[1] + CARD_GAP) - CARD_GAP;
    let cards: Element = SurvivalBackground::ALL
        .iter()
        .enumerate()
        .flat_map(|(index, background)| {
            let column = (index % COLUMNS) as f32;
            let row = (index / COLUMNS) as f32;
            card(
                *background,
                survival.background == Some(*background),
                [
                    column * (CARD_SIZE[0] + CARD_GAP),
                    TITLE_HEIGHT + row * (CARD_SIZE[1] + CARD_GAP),
                ],
            )
        })
        .collect();
    rsx! {
        r#frame {
            name: "SurvivalBackgroundPicker", width, height,
            pos_type: "absolute", left: "50%", bottom: GRID_BOTTOM, translate_x: "-50%",
            fontstring {
                name: "SurvivalBackgroundTitle", width, height: TITLE_HEIGHT,
                text: BACKGROUND_TITLE, font: GameFont::FrizQuadrata, font_size: 22.0,
                font_color: COLOR_GOLD, justify_h: JustifyH::Center,
                pos_type: "absolute", left: 0.0, top: 0.0,
            }
            {cards}
        }
    }
}
