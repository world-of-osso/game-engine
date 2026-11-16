//! A survivor's aimed or channelled ability on the player cast bar (game-server
//! `docs/specs/survival-mode.md` section 4 "Abilities"): `SurvivalAbilityResult::Started`
//! becomes a cast for Retail's `PlayerCastingBarFrame` with the ability's name; `Done`
//! finishes it, `Cancelled` and a refusal at its end interrupt it.

use shared::casting::CastState;
use shared::protocol::{SurvivalAbilityId, SurvivalAbilityOutcome, SurvivalAbilityResult};

/// Cast bar spell IDs of abilities: this base plus the ability's index in
/// `SurvivalAbilityId::ALL`, above every Retail spell ID and below the scavenging
/// (0x5355_0000) and treatment (0x5400_0000) casts.
const ABILITY_CAST_BASE: u32 = 0x5341_0000;
/// A refusal with more of the cast left than this answers another press (the server's
/// `Busy`); one at its end is the aimed action failing. Covers the server's tick and the
/// client's clock drift, like the treatment cast.
const FINISH_SLACK_SECS: f32 = 0.3;

/// The ability the survivor aims or channels, as a cast.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbilityCast {
    cast: Option<CastState>,
    /// Ended casts the cast bar has not shown yet: `(cast ID, interrupted)`.
    ended: Vec<(u32, bool)>,
}

impl AbilityCast {
    /// The ability behind a cast bar spell ID.
    pub fn ability_of(cast_id: u32) -> Option<SurvivalAbilityId> {
        let index = cast_id.checked_sub(ABILITY_CAST_BASE)?;
        SurvivalAbilityId::ALL
            .get(usize::try_from(index).ok()?)
            .copied()
    }

    fn cast_id(ability: SurvivalAbilityId) -> u32 {
        let index = SurvivalAbilityId::ALL
            .iter()
            .position(|known| *known == ability)
            .expect("ALL lists every ability");
        ABILITY_CAST_BASE + index as u32
    }

    /// The server's answer to an ability request or the end of its cast.
    pub fn receive(&mut self, result: &SurvivalAbilityResult) {
        match &result.outcome {
            SurvivalAbilityOutcome::Started { cast_ms } => {
                self.end(true);
                let duration = *cast_ms as f32 / 1000.0;
                let mut cast = CastState::normal(Self::cast_id(result.ability), 0, duration, true);
                cast.spell_name = result.ability.name().into();
                self.cast = Some(cast);
            }
            SurvivalAbilityOutcome::Done if self.casting(result.ability) => self.end(false),
            SurvivalAbilityOutcome::Cancelled if self.casting(result.ability) => self.end(true),
            SurvivalAbilityOutcome::Refused(_) if self.casting(result.ability) && self.at_end() => {
                self.end(true);
            }
            _ => {}
        }
    }

    /// Whether the running cast has reached its end, within the slack.
    fn at_end(&self) -> bool {
        self.cast
            .as_ref()
            .is_some_and(|cast| cast.duration - cast.elapsed <= FINISH_SLACK_SECS)
    }

    fn casting(&self, ability: SurvivalAbilityId) -> bool {
        self.cast
            .as_ref()
            .is_some_and(|cast| cast.spell_id == Self::cast_id(ability))
    }

    fn end(&mut self, interrupted: bool) {
        if let Some(cast) = self.cast.take() {
            self.ended.push((cast.spell_id, interrupted));
        }
    }

    /// One frame of the cast's clock.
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
#[path = "survival_ability_cast_tests.rs"]
mod tests;
