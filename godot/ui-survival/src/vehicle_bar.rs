//! The vehicle bar's state from the server's `SurvivalVehicleState` (game-server
//! `docs/specs/survival-mode.md` section 16): shown while the survivor rides, with the
//! motorcycle's or the horse's actions on its buttons.

use game_engine_ui_model::item_catalog::item_catalog_entry;
use shared::protocol::{SurvivalVehicleAction, SurvivalVehicleKind, SurvivalVehicleState};

use crate::vehicle_bar_component::{VehicleBarState, VehicleBarValue, VehicleButton, VehicleSkin};

/// Goblin Rocket Fuel, the motorcycle's fuel (game-server `VehicleTuning::fuel_item`).
const FUEL_ITEM: u32 = 9061;
/// Shiny Red Apple and Refreshing Spring Water: the icons of feeding and watering.
const FEED_ICON_ITEM: u32 = 4536;
const WATER_ICON_ITEM: u32 = 159;
/// `Interface\Icons\Ability_Hunter_BeastSoothe` (Soothe Animal).
const CALM_ICON: u32 = 132_163;
/// `Interface\Icons\INV_Misc_Bag_08`.
const CARGO_ICON: u32 = 133_633;
/// `Interface\Icons\INV_Misc_QuestionMark`.
const UNKNOWN_ICON: u32 = 134_400;
/// Retail `PowerBarColor["FUEL"]` and `["ENERGY"]`.
const FUEL_COLOR: &str = "0.0,0.55,0.5,1.0";
const STAMINA_COLOR: &str = "1.0,1.0,0.0,1.0";
const HEALTH_COLOR: &str = "0.0,1.0,0.0,1.0";

/// What a vehicle bar button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VehicleButtonAction {
    Refuel,
    Feed,
    Water,
    Calm,
    Cargo,
}

impl VehicleButtonAction {
    fn request(self) -> SurvivalVehicleAction {
        match self {
            Self::Refuel => SurvivalVehicleAction::Refuel,
            Self::Feed => SurvivalVehicleAction::Feed,
            Self::Water => SurvivalVehicleAction::Water,
            Self::Calm => SurvivalVehicleAction::Calm,
            Self::Cargo => SurvivalVehicleAction::OpenCargo,
        }
    }

    fn icon(self) -> u32 {
        let item_icon = |item_id: u32| {
            item_catalog_entry(item_id).map_or(UNKNOWN_ICON, |entry| entry.icon_fdid)
        };
        match self {
            Self::Refuel => item_icon(FUEL_ITEM),
            Self::Feed => item_icon(FEED_ICON_ITEM),
            Self::Water => item_icon(WATER_ICON_ITEM),
            Self::Calm => CALM_ICON,
            Self::Cargo => CARGO_ICON,
        }
    }

    fn tooltip(self, kind: SurvivalVehicleKind) -> &'static str {
        match self {
            Self::Refuel => "Refuel\nFill the tank from the fuel in your bags.",
            Self::Feed => "Feed\nGive your horse food from your bags.",
            Self::Water => "Water\nGive your horse a drink from your bags.",
            Self::Calm => "Calm\nSettle your horse when the dead are close.",
            Self::Cargo => match kind {
                SurvivalVehicleKind::Horse => "Cargo\nOpen the saddlebags.",
                SurvivalVehicleKind::Motorcycle => "Cargo\nOpen the cargo box.",
            },
        }
    }
}

/// The bar's buttons for a vehicle of `kind`, in order.
pub fn buttons(kind: SurvivalVehicleKind) -> &'static [VehicleButtonAction] {
    use VehicleButtonAction as A;
    match kind {
        SurvivalVehicleKind::Motorcycle => &[A::Refuel, A::Cargo],
        SurvivalVehicleKind::Horse => &[A::Feed, A::Water, A::Calm, A::Cargo],
    }
}

/// The request of button `index` on a vehicle of `kind`.
pub fn button_request(kind: SurvivalVehicleKind, index: usize) -> Option<SurvivalVehicleAction> {
    buttons(kind).get(index).map(|action| action.request())
}

fn power(state: &SurvivalVehicleState) -> VehicleBarValue {
    let (color, label, decimals) = match state.kind {
        SurvivalVehicleKind::Motorcycle => (FUEL_COLOR, "Fuel", 1),
        SurvivalVehicleKind::Horse => (STAMINA_COLOR, "Stamina", 0),
    };
    VehicleBarValue {
        value: state.energy,
        max: state.energy_max,
        color: color.into(),
        label: label.into(),
        decimals,
    }
}

/// The bar while the survivor rides its vehicle; hidden otherwise.
pub fn bar_state(state: &SurvivalVehicleState) -> VehicleBarState {
    let skin = match state.kind {
        SurvivalVehicleKind::Motorcycle => VehicleSkin::Mechanical,
        SurvivalVehicleKind::Horse => VehicleSkin::Natural,
    };
    let health = VehicleBarValue {
        value: (state.condition * 100.0).round(),
        max: 100.0,
        color: HEALTH_COLOR.into(),
        label: "Condition".into(),
        decimals: 0,
    };
    let buttons = buttons(state.kind)
        .iter()
        .map(|action| VehicleButton {
            icon_fdid: action.icon(),
            tooltip: action.tooltip(state.kind).into(),
        })
        .collect();
    VehicleBarState {
        visible: state.mounted,
        skin,
        health,
        power: power(state),
        buttons,
        leave_pressed: false,
    }
}

/// Icon FDIDs the bar draws, for hosts that copy art out of local CASC.
pub fn art_fdids(state: &VehicleBarState) -> Vec<u32> {
    let mut fdids = vec![state.skin.fdid(), 137_012];
    fdids.extend(state.buttons.iter().map(|button| button.icon_fdid));
    fdids
}

#[cfg(test)]
mod tests {
    use shared::protocol::{SurvivalVehiclePart, SurvivalVehiclePartKind};

    use super::*;
    use crate::vehicle_bar_component::{MECHANICAL_SKIN, NATURAL_SKIN};

    fn motorcycle(mounted: bool) -> SurvivalVehicleState {
        SurvivalVehicleState {
            vehicle: 4_294_967_297,
            kind: SurvivalVehicleKind::Motorcycle,
            name: "Mechano-Hog".into(),
            mounted,
            energy: 2.6,
            energy_max: 8.0,
            condition: 0.99,
            parts: vec![SurvivalVehiclePart {
                part: SurvivalVehiclePartKind::Engine,
                condition: 0.99,
            }],
            cargo_grams: 0,
            cargo_capacity_grams: 20_000,
            food: 1.0,
            water: 1.0,
            panicking: false,
        }
    }

    #[test]
    fn a_ridden_motorcycle_shows_its_condition_and_fuel_on_the_mechanical_bar() {
        crate::test_data();
        let bar = bar_state(&motorcycle(true));
        assert!(bar.visible);
        assert_eq!(bar.skin.fdid(), MECHANICAL_SKIN);
        assert_eq!((bar.health.value, bar.health.max), (99.0, 100.0));
        assert_eq!((bar.power.value, bar.power.max), (2.6, 8.0));
        assert_eq!(bar.power.tooltip(), "Fuel\n2.6/8.0 (33%)");
        let reserve = SurvivalVehicleState {
            energy: 0.4,
            ..motorcycle(true)
        };
        assert_eq!(bar_state(&reserve).power.tooltip(), "Fuel\n0.4/8.0 (5%)");
        assert_eq!(bar.buttons.len(), 2);
        assert_eq!(bar.buttons[1].tooltip, "Cargo\nOpen the cargo box.");
        assert_eq!(
            button_request(SurvivalVehicleKind::Motorcycle, 0),
            Some(SurvivalVehicleAction::Refuel)
        );
        assert_eq!(
            button_request(SurvivalVehicleKind::Motorcycle, 1),
            Some(SurvivalVehicleAction::OpenCargo)
        );
        assert!(!bar_state(&motorcycle(false)).visible, "only while riding");
    }

    #[test]
    fn a_ridden_horse_has_the_natural_bar_with_stamina_and_its_care() {
        crate::test_data();
        let horse = SurvivalVehicleState {
            kind: SurvivalVehicleKind::Horse,
            energy: 150.0,
            energy_max: 300.0,
            condition: 0.25,
            ..motorcycle(true)
        };
        let bar = bar_state(&horse);
        assert_eq!(bar.skin.fdid(), NATURAL_SKIN);
        assert_eq!(bar.power.tooltip(), "Stamina\n150/300 (50%)");
        assert_eq!(bar.health.value, 25.0);
        assert_eq!(bar.buttons[2].icon_fdid, CALM_ICON);
        assert_eq!(
            bar.buttons[2].tooltip,
            "Calm\nSettle your horse when the dead are close."
        );
        assert_eq!(bar.buttons[3].tooltip, "Cargo\nOpen the saddlebags.");
        let requests: Vec<_> = (0..4)
            .filter_map(|index| button_request(SurvivalVehicleKind::Horse, index))
            .collect();
        assert_eq!(
            requests,
            [
                SurvivalVehicleAction::Feed,
                SurvivalVehicleAction::Water,
                SurvivalVehicleAction::Calm,
                SurvivalVehicleAction::OpenCargo
            ]
        );
    }
}
