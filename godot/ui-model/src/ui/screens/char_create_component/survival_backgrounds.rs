//! Survival character creation: a starting background replaces the class
//! (game-server docs/specs/survival-mode.md "Backgrounds and skills"). No Blizzard
//! screen exists; the cards reuse character select's glue card art.
use ui_toolkit::rsx;
use ui_toolkit::widget_def::Element;

use crate::ui::widgets::font_string::{FontColor, GameFont, JustifyH};

use super::{COLOR_GOLD, CharCreateAction, DynName};

/// shared-protocol `SurvivalBackground` (survival/foundation 93089d5), in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurvivalBackground {
    Medic,
    Mechanic,
    Hunter,
    Builder,
    Farmer,
    Militia,
}

impl SurvivalBackground {
    pub const ALL: [Self; 6] = [
        Self::Medic,
        Self::Mechanic,
        Self::Hunter,
        Self::Builder,
        Self::Farmer,
        Self::Militia,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Medic => "Medic",
            Self::Mechanic => "Mechanic",
            Self::Hunter => "Hunter",
            Self::Builder => "Builder",
            Self::Farmer => "Farmer",
            Self::Militia => "Militia",
        }
    }

    /// PLACEHOLDER copy, unverified: written from the survival-mode concept's
    /// background list until design text exists. The UI shows the label.
    pub fn description(self) -> &'static str {
        match self {
            Self::Medic => {
                "Placeholder: starts with bandages; treats wounds, illness and infection faster."
            }
            Self::Mechanic => {
                "Placeholder: repairs tools and generators; salvages more parts from scrap."
            }
            Self::Hunter => {
                "Placeholder: tracks and hunts wildlife; steadier with bows and aimed shots."
            }
            Self::Builder => {
                "Placeholder: raises and reinforces barricades and shelters with less material."
            }
            Self::Farmer => {
                "Placeholder: grows crops and keeps food fresh longer; knows safe plants."
            }
            Self::Militia => {
                "Placeholder: trained with melee weapons and shoving; starts with sturdier gear."
            }
        }
    }

    pub fn index(self) -> u8 {
        Self::ALL
            .iter()
            .position(|background| *background == self)
            .expect("every background is listed") as u8
    }

    pub fn from_index(index: u8) -> Option<Self> {
        Self::ALL.get(usize::from(index)).copied()
    }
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
            onclick: CharCreateAction::SelectBackground(background.index()),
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
                text: background.description(), font: GameFont::FrizQuadrata, font_size: 12.0,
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
