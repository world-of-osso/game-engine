//! A survivor's combat on the wire (game-server docs/specs/survival-mode.md section 8): its
//! abilities on the action bar, its ranged weapon's ammunition, its last noise and the
//! attacks the server held back.

use game_engine_network::ProtocolMessage;
use shared::protocol::{
    SetSurvivalAction, SurvivalAbilityId, SurvivalActionBar, SurvivalAmmo, SurvivalChannel,
    SurvivalCombatError, SurvivalNoise,
};

use super::{Account, AccountEvent, SessionError, decode};

impl Account {
    pub(super) fn is_survival_combat_message(message: &ProtocolMessage) -> bool {
        message.is::<SurvivalActionBar>()
            || message.is::<SurvivalAmmo>()
            || message.is::<SurvivalNoise>()
            || message.is::<SurvivalCombatError>()
    }

    pub(super) fn dispatch_survival_combat_message(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        if message.is::<SurvivalActionBar>() {
            self.survival_combat.receive_bar(decode(message)?);
        } else if message.is::<SurvivalAmmo>() {
            self.survival_combat.receive_ammo(decode(message)?);
        } else if message.is::<SurvivalNoise>() {
            self.survival_combat.receive_noise(decode(message)?);
        } else {
            let error: SurvivalCombatError = decode(message)?;
            output.push(AccountEvent::SurvivalCombatError(error.reason));
        }
        Ok(())
    }

    /// Place a survivor ability on action `slot`, or clear it; the bar shows it at once.
    pub fn send_survival_action(
        &mut self,
        slot: u8,
        ability: Option<SurvivalAbilityId>,
    ) -> Result<(), SessionError> {
        let request: SetSurvivalAction = self.survival_combat.set(slot, ability);
        self.bridge()?
            .send::<_, SurvivalChannel>(request)
            .map_err(SessionError)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use shared::protocol::{SurvivalAmmoKind, SurvivalCombatRefusal, SurvivalNoiseSource};

    use super::*;

    fn dispatch(account: &mut Account, message: ProtocolMessage) -> Vec<AccountEvent> {
        let mut events = vec![];
        account.dispatch_message(message, &mut events).unwrap();
        events
    }

    #[test]
    fn the_account_connection_subscribes_to_every_combat_message() {
        let config = game_engine_network::NetworkBridge::account_config();
        assert!(config.receives::<SurvivalActionBar>());
        assert!(config.receives::<SurvivalAmmo>());
        assert!(config.receives::<SurvivalNoise>());
        assert!(config.receives::<SurvivalCombatError>());
    }

    #[test]
    fn combat_messages_reach_the_survivors_state_and_held_attacks_the_host() {
        let mut account = Account::new(PathBuf::from("/unused-survival-combat-data"));
        let bar = SurvivalActionBar {
            slots: vec![
                (0, SurvivalAbilityId::Shove),
                (1, SurvivalAbilityId::AimedShot),
            ],
        };
        assert!(dispatch(&mut account, ProtocolMessage::for_tests(bar)).is_empty());
        assert_eq!(
            account.survival_combat.slot(1),
            Some(SurvivalAbilityId::AimedShot)
        );
        let ammo = SurvivalAmmo {
            kind: Some(SurvivalAmmoKind::Arrow),
            count: 19,
        };
        dispatch(&mut account, ProtocolMessage::for_tests(ammo));
        assert_eq!(account.survival_combat.ammo(), ammo);
        let noise = SurvivalNoise {
            radius: 8.0,
            source: SurvivalNoiseSource::Shot,
        };
        dispatch(&mut account, ProtocolMessage::for_tests(noise));
        assert_eq!(account.survival_combat.noise(), Some(noise));
        let events = dispatch(
            &mut account,
            ProtocolMessage::for_tests(SurvivalCombatError {
                reason: SurvivalCombatRefusal::OutOfAmmo,
            }),
        );
        assert!(matches!(
            events.as_slice(),
            [AccountEvent::SurvivalCombatError(
                SurvivalCombatRefusal::OutOfAmmo
            )]
        ));
    }
}
