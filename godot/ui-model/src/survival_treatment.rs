//! A survivor's treatment in progress on the player cast bar (game-engine
//! `docs/specs/survival-health-hud.md`): the server's `SurvivalHealth.treating` becomes a
//! cast for Retail's `PlayerCastingBarFrame`, the treatment item's name and icon on it.

use shared::casting::CastState;
use shared::protocol::SurvivalTreating;

/// Cast bar spell IDs of treatments: this base plus the item ID, above every Retail spell
/// ID and the survival scavenging casts, so no spell art or catalog entry matches them.
const TREATMENT_CAST_BASE: u32 = 0x5400_0000;
/// A treatment gone with more time left than this was stopped, not finished. The server
/// sends the end at once; this covers its tick and the client's clock drift.
const FINISH_SLACK_SECS: f32 = 0.3;

/// The treatment the survivor applies, as a cast.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreatmentCast {
    cast: Option<CastState>,
    /// Ended treatments the cast bar has not shown yet: `(cast ID, interrupted)`.
    ended: Vec<(u32, bool)>,
}

impl TreatmentCast {
    /// The treatment item behind a cast bar spell ID.
    pub fn item_of(cast_id: u32) -> Option<u32> {
        cast_id.checked_sub(TREATMENT_CAST_BASE)
    }

    /// The server's treatment this survivor applies now; `name` gives the item's name.
    pub fn receive(
        &mut self,
        treating: Option<&SurvivalTreating>,
        name: impl FnOnce(u32) -> String,
    ) {
        let Some(treating) = treating else {
            if let Some(cast) = self.cast.take() {
                let interrupted = cast.duration - cast.elapsed > FINISH_SLACK_SECS;
                self.ended.push((cast.spell_id, interrupted));
            }
            return;
        };
        let id = TREATMENT_CAST_BASE + treating.item_id;
        let duration = treating.total_ms as f32 / 1000.0;
        let elapsed = treating.total_ms.saturating_sub(treating.remaining_ms) as f32 / 1000.0;
        match &mut self.cast {
            Some(cast) if cast.spell_id == id => {
                cast.duration = duration;
                cast.elapsed = elapsed.max(cast.elapsed).min(duration);
            }
            _ => {
                let mut cast = CastState::normal(id, treating.target, duration, true);
                cast.spell_name = name(treating.item_id);
                cast.elapsed = elapsed;
                self.cast = Some(cast);
            }
        }
    }

    /// One frame of the treatment's clock.
    pub fn advance(&mut self, seconds: f32) {
        if let Some(cast) = &mut self.cast {
            cast.elapsed = (cast.elapsed + seconds).min(cast.duration);
        }
    }

    pub fn cast(&self) -> Option<&CastState> {
        self.cast.as_ref()
    }

    pub fn take_ended(&mut self) -> Vec<(u32, bool)> {
        std::mem::take(&mut self.ended)
    }
}

#[cfg(test)]
#[path = "survival_treatment_tests.rs"]
mod tests;
