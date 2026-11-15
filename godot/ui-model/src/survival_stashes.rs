//! Survival corpse stashes (game-server `docs/specs/survival-mode.md` section 7 "Death"):
//! the bag contents a dead survivor left at its death place, shown to it and its group on
//! the minimap (the corpse arrow, Retail `Rotating-MinimapCorpseArrow`) and the world map
//! (a corpse pin), and offered back with a StaticPopup when a survivor stands within reach.

use shared::protocol::{DeathPositionSnapshot, SurvivalCorpseStash, SurvivalCorpseStashes};

use crate::popup::{PopupOutcome, PopupResult, PopupSpec, PopupStack};

pub const STASH_POPUP: &str = "SURVIVAL_RECOVER_STASH";

/// The stash offer: which stash the popup asks about, one the player declined (not asked
/// again until it leaves reach), and a request in flight.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StashFlow {
    offered: Option<u64>,
    declined: Option<u64>,
    pending: Option<u64>,
}

fn distance(stash: &SurvivalCorpseStash, at: &DeathPositionSnapshot) -> Option<f32> {
    (stash.position.map_id == at.map_id).then(|| {
        let p = &stash.position;
        ((p.x - at.x).powi(2) + (p.y - at.y).powi(2) + (p.z - at.z).powi(2)).sqrt()
    })
}

/// The nearest stash within reach of `at`.
pub fn stash_in_reach<'a>(
    stashes: &'a SurvivalCorpseStashes,
    at: &DeathPositionSnapshot,
) -> Option<&'a SurvivalCorpseStash> {
    stashes
        .stashes
        .iter()
        .filter_map(|stash| Some((stash, distance(stash, at)?)))
        .filter(|(_, yards)| *yards <= stashes.reach_yd)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(stash, _)| stash)
}

fn popup_text(stash: &SurvivalCorpseStash, own_character: Option<u64>) -> String {
    if Some(stash.owner_character_id) == own_character {
        "Take back your belongings?".into()
    } else {
        format!("Take {}'s belongings?", stash.owner_name)
    }
}

impl StashFlow {
    /// A new stash list arrived: a request in flight is answered.
    pub fn receive(&mut self) {
        self.pending = None;
    }

    /// Offer the stash within reach of a living survivor at `at`; hide the offer when it
    /// leaves reach, dies or the stash is gone.
    pub fn sync_popup(
        &mut self,
        popups: &mut PopupStack,
        stashes: &SurvivalCorpseStashes,
        at: Option<&DeathPositionSnapshot>,
        alive: bool,
        own_character: Option<u64>,
    ) {
        let near = at
            .filter(|_| alive)
            .and_then(|at| stash_in_reach(stashes, at));
        let near_id = near.map(|stash| stash.stash_id);
        if self.declined.is_some() && self.declined != near_id {
            self.declined = None;
        }
        let wanted = near.filter(|stash| {
            Some(stash.stash_id) != self.declined && Some(stash.stash_id) != self.pending
        });
        match wanted {
            Some(stash) if self.offered == Some(stash.stash_id) && popups.contains(STASH_POPUP) => {
            }
            Some(stash) => {
                popups.push(PopupSpec {
                    key: STASH_POPUP.into(),
                    text: popup_text(stash, own_character),
                    accept_label: "Accept".into(),
                    cancel_label: Some("Cancel".into()),
                    timeout: None,
                    confirm_text: None,
                });
                self.offered = Some(stash.stash_id);
            }
            None => {
                if self.offered.take().is_some() {
                    popups.hide(STASH_POPUP);
                }
            }
        }
    }

    /// The stash to take back when the player accepted the offer.
    pub fn popup_results(&mut self, results: &[PopupResult]) -> Option<u64> {
        let result = results.iter().find(|result| result.key == STASH_POPUP)?;
        let stash = self.offered.take()?;
        if result.outcome == PopupOutcome::Accepted {
            self.pending = Some(stash);
            Some(stash)
        } else {
            self.declined = Some(stash);
            None
        }
    }
}

/// The corpse arrow of every stash on `map_id`; a distant one stays on the map edge in its
/// true direction (the own corpse's rule, `death_flow::corpse_minimap_blip`).
pub fn stash_minimap_blips(
    stashes: &SurvivalCorpseStashes,
    view: &game_engine_core::minimap_data::MinimapView,
    map_id: u32,
) -> Vec<crate::minimap::MinimapBlip> {
    stashes
        .stashes
        .iter()
        .filter(|stash| u32::from(stash.position.map_id) == map_id)
        .map(|stash| crate::death_flow::corpse_blip(stash.stash_id, &stash.position, view))
        .collect()
}

/// The world map pin label of a stash.
pub fn stash_pin_label(stash: &SurvivalCorpseStash) -> String {
    format!("{}'s belongings", stash.owner_name)
}

#[cfg(test)]
#[path = "survival_stashes_tests.rs"]
mod tests;
