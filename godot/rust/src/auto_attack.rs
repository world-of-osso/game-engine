//! The local player's auto-attack requests. Selecting a unit never attacks it (TrinityCore
//! `HandleSetSelectionOpcode` only sets the selection, MiscHandler.cpp:396-399); the
//! client asks with `AttackSwing` (`CMSG_ATTACK_SWING` → `Unit::Attack`) when the player
//! right-clicks an attackable unit, uses Auto Attack (6603, whose `SPELL_EFFECT_ATTACK`
//! the server leaves to the client, SpellEffects.cpp:170), or casts a spell that
//! initiates combat (`SpellAutoAttack`). While attacking, a new attackable selection
//! becomes the victim (the switch `Unit::Attack` handles, Unit.cpp:5927-5931) and any
//! other selection sends `AttackStop`. The server's `AttackStart` / `AttackStopped`
//! echoes keep the victim in step with server-side stops (death, evade, refusals).

use std::collections::HashMap;

use game_engine_core::spell_catalog::SpellAutoAttack;
use game_engine_network::replica::Replica;
use shared::components::{Health, Player, UnitFlags};
use shared::faction_reaction::{FactionTemplateEntry, Unit, can_attack};
use shared::protocol::{AttackStart, AttackStopped, SpellGo};

use crate::GameClient;
use crate::frame_error::SessionError;
use crate::replicated::UnitFields;

/// `Auto Attack`.
const AUTO_ATTACK_SPELL: u32 = 6603;

impl AutoAttack {
    fn can_request(&self, target: u64, alive: bool) -> bool {
        alive && self.victim != Some(target)
    }

    fn sync_life(&mut self, alive: bool) {
        if !alive {
            self.victim = None;
        }
    }
}

#[derive(Default)]
pub(crate) struct AutoAttack {
    /// The unit the local player auto-attacks, as last requested or echoed.
    victim: Option<u64>,
}

/// `UnitCanAttack(player, unit)`: a living, selectable, attackable unit other than the
/// player whose faction the player may attack (TrinityCore
/// `WorldObject::IsValidAttackTarget`: no dead, `UNIT_FLAG_NON_ATTACKABLE_2` or
/// friendly-reaction target), through the same FactionTemplate rows as the server.
pub(crate) fn player_can_attack(
    replica: &Replica,
    player: u64,
    id: u64,
    templates: &HashMap<u32, FactionTemplateEntry>,
    battleground: Option<&shared::protocol::BattlegroundSnapshot>,
) -> bool {
    let (Some(me), Some(unit)) = (replica.unit(player), replica.unit(id)) else {
        return false;
    };
    let alive = unit
        .get::<Health>()
        .is_none_or(|health| health.current > 0.0);
    let flags = UnitFlags(unit.unit_flags().unwrap_or_default());
    if id == player || !alive || !flags.can_be_attacked_by(true) {
        return false;
    }
    if let Some(permission) = arena_attack_permission(replica, player, id, battleground) {
        return permission;
    }
    let template = |id: Option<u32>| id.and_then(|id| templates.get(&id));
    can_attack(
        Unit {
            template: template(me.faction_template()),
            is_player: true,
        },
        Unit {
            template: template(unit.faction_template()),
            is_player: unit.has::<Player>(),
        },
    )
}

fn arena_attack_permission(
    replica: &Replica,
    player: u64,
    target: u64,
    bg: Option<&shared::protocol::BattlegroundSnapshot>,
) -> Option<bool> {
    let bg = bg?;
    let arena = bg.arena.as_ref()?;
    if !bg.accepted || bg.phase != shared::battleground::BgPhase::InProgress {
        return Some(false);
    }
    let controller = replica
        .unit(target)
        .and_then(|unit| unit.get::<shared::components::UnitSummonedBy>())
        .map_or(target, |owner| owner.0);
    let attacker = arena.units.iter().find(|unit| unit.entity == player);
    let victim = arena.units.iter().find(|unit| unit.entity == controller);
    Some(match (attacker, victim) {
        (Some(attacker), Some(victim)) => attacker.team != victim.team,
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faction_reaction::parse_faction_template_csv;
    use shared::components::{CharacterAppearance, Npc, UnitFactionTemplate};

    #[test]
    fn a_dead_attack_request_does_not_block_the_same_target_after_release() {
        let zombie = 42;
        let mut attack = AutoAttack::default();
        assert!(attack.can_request(zombie, true));
        attack.victim = Some(zombie);
        attack.sync_life(false);
        assert!(!attack.can_request(zombie, false));
        attack.sync_life(true);
        assert!(attack.can_request(zombie, true));
        attack.victim = Some(zombie);
        assert!(
            !attack.can_request(zombie, true),
            "only one request per living victim"
        );
    }

    #[test]
    fn zone_population_player_immunity_keeps_neutral_quest_ender_out_of_auto_attack() {
        // Retail FactionTemplate rows1/190; TDB Lord Autumnvale127080 flags320.
        let csv = "ID,Faction,Flags,FactionGroup,FriendGroup,EnemyGroup,Enemies_0,Enemies_1,Enemies_2,Enemies_3,Enemies_4,Enemies_5,Enemies_6,Enemies_7,Friend_0,Friend_1,Friend_2,Friend_3,Friend_4,Friend_5,Friend_6,Friend_7\n\
1,1,72,3,2,12,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0\n\
190,148,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0\n";
        let templates = parse_faction_template_csv(csv).unwrap();
        let mut replica = Replica::for_tests();
        replica.insert(
            1,
            Player {
                name: "Zonemod".into(),
                race: 1,
                class: 1,
                appearance: CharacterAppearance::default(),
            },
        );
        replica.insert(1, UnitFactionTemplate(1));
        replica.insert(
            2,
            Npc {
                template_id: 127080,
                name: "Lord Autumnvale".into(),
            },
        );
        replica.insert(2, UnitFactionTemplate(190));
        replica.insert(
            2,
            Health {
                current: 33796.0,
                max: 33796.0,
            },
        );
        replica.insert(2, UnitFlags(0));
        assert!(player_can_attack(&replica, 1, 2, &templates, None));
        replica.insert(2, UnitFlags(320));
        assert!(!player_can_attack(&replica, 1, 2, &templates, None));
        replica.insert(2, UnitFlags(0x200));
        assert!(
            player_can_attack(&replica, 1, 2, &templates, None),
            "NPC-only immunity is not player immunity"
        );
    }
}

impl GameClient {
    /// `UnitCanAttack("player", unit)` as the server decides it.
    pub(super) fn can_auto_attack(&mut self, id: u64) -> bool {
        let Some(player) = self.world.local_player_id() else {
            return false;
        };
        let Ok(templates) = self.nameplates.templates(&self.data_root) else {
            return false;
        };
        player_can_attack(
            &self.replica,
            player,
            id,
            templates,
            self.battleground.view.battleground(),
        )
    }

    /// The server silently ignores requests from the dead (TC Unit.cpp:5876).
    /// A local optimistic victim must not outlive that rejection or the death itself.
    fn can_send_auto_attack(&self) -> bool {
        if self.death_flow.is_dead() || self.death_flow.is_ghost() {
            return false;
        }
        self.world
            .local_player_id()
            .and_then(|id| self.replica.unit(id))
            .and_then(|unit| unit.get::<Health>())
            .is_some_and(|health| health.current > 0.0)
    }

    pub(super) fn sync_auto_attack_life(&mut self) {
        let alive = self.can_send_auto_attack();
        self.auto_attack.sync_life(alive);
    }

    /// `AttackTarget`: request auto-attack on an attackable `target`, once per victim.
    pub(super) fn start_auto_attack(&mut self, target: u64) -> Result<(), SessionError> {
        if !self
            .auto_attack
            .can_request(target, self.can_send_auto_attack())
            || !self.can_auto_attack(target)
        {
            return Ok(());
        }
        self.account.send_attack_swing(target)?;
        self.auto_attack.victim = Some(target);
        Ok(())
    }

    /// `StopAttack`.
    pub(super) fn stop_auto_attack(&mut self) -> Result<(), SessionError> {
        if self.auto_attack.victim.take().is_some() {
            self.account.send_attack_stop()?;
        }
        Ok(())
    }

    fn spell_auto_attack(&self, spell_id: u32) -> SpellAutoAttack {
        self.spells
            .catalog()
            .and_then(|catalog| catalog.get(spell_id))
            .map_or(SpellAutoAttack::None, |spell| spell.auto_attack)
    }

    /// A cast request: Auto Attack attacks the target; an `OnCast` spell attacks it too.
    /// Returns whether the request was Auto Attack, which is never sent as a cast.
    pub(super) fn auto_attack_on_cast(
        &mut self,
        spell_id: u32,
        target: Option<u64>,
    ) -> Result<bool, SessionError> {
        let auto_attack = spell_id == AUTO_ATTACK_SPELL;
        if let Some(target) = target
            && (auto_attack || self.spell_auto_attack(spell_id) == SpellAutoAttack::OnCast)
        {
            self.start_auto_attack(target)?;
        }
        Ok(auto_attack)
    }

    /// The local player's resolved `PostCast` spell attacks its explicit target.
    pub(super) fn auto_attack_post_cast(&mut self, go: &SpellGo) -> Result<(), SessionError> {
        if self.world.local_player_id() != Some(go.caster)
            || self.spell_auto_attack(go.spell_id) != SpellAutoAttack::PostCast
        {
            return Ok(());
        }
        match go.target {
            Some(target) => self.start_auto_attack(target),
            None => Ok(()),
        }
    }

    /// Per frame, after selection input: the auto-attack follows a new selection.
    pub(super) fn follow_selection_with_auto_attack(&mut self) -> Result<(), SessionError> {
        if !self.account.session.gameplay_input_allowed() || !self.can_send_auto_attack() {
            self.auto_attack.victim = None;
            return Ok(());
        }
        let Some(victim) = self.auto_attack.victim else {
            return Ok(());
        };
        match self.targeting_target() {
            Some(target) if target == victim => Ok(()),
            Some(target) if self.can_auto_attack(target) => self.start_auto_attack(target),
            _ => self.stop_auto_attack(),
        }
    }

    pub(super) fn receive_attack_start(&mut self, start: &AttackStart) {
        if self.world.local_player_id() == Some(start.attacker) && self.can_send_auto_attack() {
            self.auto_attack.victim = Some(start.victim);
        }
    }

    /// A stop of an earlier victim, echoed after the player switched, keeps the new one.
    pub(super) fn receive_attack_stopped(&mut self, stopped: &AttackStopped) {
        let current = stopped.victim.is_none() || stopped.victim == self.auto_attack.victim;
        if self.world.local_player_id() == Some(stopped.attacker) && current {
            self.auto_attack.victim = None;
        }
    }

    /// The local player's auto-attack victim, for automation.
    pub(super) fn auto_attack_victim(&self) -> Option<u64> {
        self.auto_attack.victim
    }
}
