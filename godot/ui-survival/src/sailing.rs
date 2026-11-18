//! Vehicle bar and cast state for the active survival helm.
use shared::casting::CastState;
use shared::protocol::{
    SurvivalActionState, SurvivalBoatAction, SurvivalBoatBerth, SurvivalBoatRepair, SurvivalHelm,
};

use crate::vehicle_bar_component::{VehicleBarState, VehicleBarValue, VehicleButton, VehicleSkin};

pub const REPAIR_CAST: u32 = 9_000_117;
/// Retail `INV_Hammer_20` (Blacksmith Hammer build art).
pub const REPAIR_ICON: u32 = 133_057;

// Retail SpellMisc.SpellIconFileDataID: Kul Tiran Corvette override set 931
// supplies Ahead, Port and Starboard (249491, 249489, 249490). It has no
// reverse or anchor slots: use the Retail Back (334375) and Weighing Anchor
// (269646) art for those Survival actions.
const BUTTONS: [(SurvivalBoatAction, u32, &str); 5] = [
    (SurvivalBoatAction::Ahead, 1_126_431, "Ahead"),
    (SurvivalBoatAction::Astern, 450_905, "Astern"),
    (SurvivalBoatAction::Port, 450_906, "Port"),
    (SurvivalBoatAction::Starboard, 450_908, "Starboard"),
    (SurvivalBoatAction::Anchor, 1_686_581, "Anchor"),
];

pub fn button(index: usize) -> Option<SurvivalBoatAction> {
    BUTTONS.get(index).map(|entry| entry.0)
}

pub fn vehicle_bar(helm: SurvivalHelm) -> VehicleBarState {
    let berthed = match helm.berth {
        SurvivalBoatBerth::Moored => "Cast Off",
        SurvivalBoatBerth::Anchored => "Raise Anchor",
        SurvivalBoatBerth::Underway => "Drop Anchor / Moor",
    };
    let buttons = BUTTONS
        .iter()
        .map(|&(action, icon_fdid, text)| VehicleButton {
            icon_fdid,
            tooltip: if action == SurvivalBoatAction::Anchor {
                berthed
            } else {
                text
            }
            .into(),
        })
        .collect();
    VehicleBarState {
        visible: helm.boat.is_some(),
        skin: VehicleSkin::Mechanical,
        power: VehicleBarValue {
            value: f32::from(helm.speed) / 10.0,
            max: 8.0,
            color: "0.0,0.55,0.5,1.0".into(),
            label: "Sailing speed".into(),
            decimals: 0,
        },
        buttons,
        ..Default::default()
    }
}

#[derive(Default)]
pub struct Sailing {
    pub helm: Option<SurvivalHelm>,
    pub keys: (i8, i8),
    pub repair: Option<(u64, CastState)>,
    pub ended: Option<bool>,
}

impl Sailing {
    pub fn receive_helm(&mut self, helm: SurvivalHelm) {
        if self.helm.and_then(|current| current.boat) != helm.boat {
            self.keys = (0, 0);
        }
        self.helm = helm.boat.map(|_| helm);
    }

    pub fn receive_repair(&mut self, progress: SurvivalBoatRepair) {
        match progress.state {
            SurvivalActionState::Started { duration_ms } => {
                let duration = duration_ms as f32 / 1000.0;
                let mut cast = CastState::normal(REPAIR_CAST, 0, duration, true);
                let Some(name) = ["Patch the Hull", "Make the Deck Sound", "Rig the Ship"]
                    .get(progress.stage as usize)
                else {
                    return;
                };
                cast.spell_name = (*name).into();
                self.repair = Some((progress.boat, cast));
            }
            SurvivalActionState::Completed | SurvivalActionState::Interrupted => {
                self.repair = None;
                self.ended = Some(progress.state == SurvivalActionState::Interrupted);
            }
        }
    }

    pub fn advance(&mut self, delta: f32) {
        if let Some((_, cast)) = &mut self.repair {
            cast.elapsed = (cast.elapsed + delta).min(cast.duration);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helm_uses_the_existing_bar_and_leaving_drops_its_input() {
        let mut sailing = Sailing::default();
        let helm = SurvivalHelm {
            boat: Some(741),
            berth: SurvivalBoatBerth::Moored,
            speed: 0,
        };
        sailing.receive_helm(helm);
        let bar = vehicle_bar(sailing.helm.unwrap());
        assert!(bar.visible);
        let icons: Vec<_> = bar.buttons.iter().map(|button| button.icon_fdid).collect();
        assert_eq!(icons, [1_126_431, 450_905, 450_906, 450_908, 1_686_581]);
        assert_eq!(bar.buttons[4].tooltip, "Cast Off");
        assert_eq!(button(4), Some(SurvivalBoatAction::Anchor));
        sailing.keys = (1, -1);
        sailing.receive_helm(SurvivalHelm { boat: None, ..helm });
        assert!(sailing.helm.is_none());
        assert_eq!(sailing.keys, (0, 0));
    }
}
