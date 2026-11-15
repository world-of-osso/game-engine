//! A survivor's skills and abilities on the wire (game-server docs/specs/survival-mode.md
//! section 4): the `SurvivalSkills` snapshot, ability outcomes, and ability requests.

use game_engine_network::ProtocolMessage;
use shared::protocol::{
    SurvivalAbility, SurvivalAbilityId, SurvivalAbilityResult, SurvivalChannel, SurvivalSkills,
};

use super::{Account, AccountEvent, SessionError, decode};

impl Account {
    pub(super) fn is_survival_skill_message(message: &ProtocolMessage) -> bool {
        message.is::<SurvivalSkills>() || message.is::<SurvivalAbilityResult>()
    }

    pub(super) fn dispatch_survival_skill_message(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        if message.is::<SurvivalSkills>() {
            let skills: SurvivalSkills = decode(message)?;
            self.survival_combat.receive_skills(&skills);
            self.session.receive_survival_skills(skills);
            output.push(AccountEvent::SurvivalSkillsChanged);
            return Ok(());
        }
        output.push(AccountEvent::SurvivalAbility(decode(message)?));
        Ok(())
    }

    /// Use a survivor ability; `target` is the selected unit's server entity bits.
    pub fn send_survival_ability(
        &self,
        ability: SurvivalAbilityId,
        target: Option<u64>,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(SurvivalAbility { ability, target })
            .map_err(SessionError)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use game_engine_session::SessionOptions;
    use shared::protocol::{
        LoginResponse, SurvivalAbilityOutcome, SurvivalAbilityRefusal, SurvivalSkillId,
        SurvivalSkillProgress,
    };

    use super::*;

    fn dispatch(account: &mut Account, message: ProtocolMessage) -> Vec<AccountEvent> {
        let mut events = vec![];
        account.dispatch_message(message, &mut events).unwrap();
        events
    }

    #[test]
    fn skills_snapshots_reach_the_session_and_ability_outcomes_the_host() {
        let mut account = Account::new(PathBuf::from("/unused-survival-skill-data"));
        account.session.receive_login(
            LoginResponse {
                success: true,
                token: "token".into(),
                characters: Vec::new(),
                error: None,
            },
            SessionOptions::default(),
        );
        let snapshot = SurvivalSkills {
            skills: vec![SurvivalSkillProgress {
                skill: SurvivalSkillId::Carpentry,
                level: 3,
                experience: 5,
                next_level: 800,
            }],
            abilities: Vec::new(),
            known_recipes: Vec::new(),
        };
        let events = dispatch(&mut account, ProtocolMessage::for_tests(snapshot.clone()));
        assert!(matches!(
            events.as_slice(),
            [AccountEvent::SurvivalSkillsChanged]
        ));
        assert_eq!(account.session.game_modes.skills, Some(snapshot));

        let refused = SurvivalAbilityResult {
            ability: SurvivalAbilityId::Shove,
            outcome: SurvivalAbilityOutcome::Refused(SurvivalAbilityRefusal::Cooldown),
        };
        let events = dispatch(&mut account, ProtocolMessage::for_tests(refused.clone()));
        assert!(matches!(
            events.as_slice(),
            [AccountEvent::SurvivalAbility(result)] if *result == refused
        ));
    }
}
