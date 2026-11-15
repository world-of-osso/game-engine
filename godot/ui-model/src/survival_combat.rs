//! Survival combat on the client (game-server `docs/specs/survival-mode.md` section 8 and
//! the abilities of section 4): the survivor's abilities on its action bar
//! (`SurvivalActionBar`, `SetSurvivalAction`), their cooldowns from the skills snapshot,
//! its ranged weapon's ammunition (`SurvivalAmmo`) shown as the count of the abilities that
//! fire it, its last noise (`SurvivalNoise`), its aimed or channelled ability on the cast
//! bar, and the texts of refused attacks.

use std::collections::{BTreeMap, HashMap};

use shared::casting::CastState;
use shared::protocol::{
    SetSurvivalAction, SurvivalAbilityId, SurvivalAbilityInfo, SurvivalAbilityRefusal,
    SurvivalAbilityResult, SurvivalActionBar, SurvivalAmmo, SurvivalCombatRefusal,
    SurvivalLoadState, SurvivalNoise, SurvivalSkills,
};

use crate::character_frame::{ability_detail, ability_icon, refusal_text};
use crate::game_tooltip::GameTooltip;
use crate::main_action_bar_component::Usability;
use crate::survival_ability_cast::AbilityCast;
use crate::tooltip_presentation::{
    TOOLTIP_DESCRIPTION_COLOR, TOOLTIP_WHITE, TooltipLineState, TooltipPresentation,
};

/// `ActionButton_UpdateCount` (Wrath FrameXML ActionButton.lua:330-343): a count above the
/// button's `maxDisplayCount` (9999 by default) shows as `*`.
const MAX_DISPLAY_COUNT: u32 = 9999;

/// What a survival ability's action button shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalButton {
    pub icon_fdid: u32,
    /// The `Count` text: ammunition of an ability that fires it.
    pub count: String,
    pub usability: Usability,
    /// `UpdateState`: a toggle that is on (Sprint).
    pub checked: bool,
    /// Seconds left of the cooldown and its length; 0 when ready.
    pub cooldown_remaining: f32,
    pub cooldown_duration: f32,
}

/// What the survivor's state allows, read by the button views.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurvivorReadiness {
    /// `SurvivalStatus` stamina, `None` before the first status.
    pub stamina: Option<f32>,
    pub stamina_locked: bool,
    pub load: Option<SurvivalLoadState>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cooldown {
    duration: f32,
    remaining: f32,
}

/// What the server told this survivor about its combat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalCombatState {
    bar: BTreeMap<u8, SurvivalAbilityId>,
    ammo: SurvivalAmmo,
    noise: Option<SurvivalNoise>,
    cooldowns: HashMap<SurvivalAbilityId, Cooldown>,
    cast: AbilityCast,
}

/// Abilities that fire the ranged weapon's ammunition.
pub fn fires_ammunition(ability: SurvivalAbilityId) -> bool {
    matches!(
        ability,
        SurvivalAbilityId::AimedShot | SurvivalAbilityId::SteadyAim
    )
}

impl SurvivalCombatState {
    pub fn receive_bar(&mut self, bar: SurvivalActionBar) {
        self.bar = bar.slots.into_iter().collect();
    }

    pub fn receive_ammo(&mut self, ammo: SurvivalAmmo) {
        self.ammo = ammo;
    }

    pub fn receive_noise(&mut self, noise: SurvivalNoise) {
        self.noise = Some(noise);
    }

    pub fn receive_ability_result(&mut self, result: &SurvivalAbilityResult) {
        self.cast.receive(result);
    }

    /// A skills snapshot restarts each ability's cooldown from what was left when it was
    /// sent.
    pub fn receive_skills(&mut self, skills: &SurvivalSkills) {
        self.cooldowns = skills
            .abilities
            .iter()
            .filter(|info| info.cooldown_left_ms > 0)
            .map(|info| {
                (
                    info.ability,
                    Cooldown {
                        duration: info.cooldown_ms.max(info.cooldown_left_ms) as f32 / 1000.0,
                        remaining: info.cooldown_left_ms as f32 / 1000.0,
                    },
                )
            })
            .collect();
    }

    /// `dt` seconds pass.
    pub fn tick(&mut self, dt: f32) {
        self.cast.advance(dt);
        self.cooldowns.retain(|_, cooldown| {
            cooldown.remaining = (cooldown.remaining - dt).max(0.0);
            cooldown.remaining > 0.0
        });
    }

    /// Another character entered the world: its own bar, ammunition and noise follow.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The ability on action `slot`.
    pub fn slot(&self, slot: u8) -> Option<SurvivalAbilityId> {
        self.bar.get(&slot).copied()
    }

    pub fn ammo(&self) -> SurvivalAmmo {
        self.ammo
    }

    pub fn noise(&self) -> Option<SurvivalNoise> {
        self.noise
    }

    /// The aimed or channelled ability in progress, for the player cast bar.
    pub fn cast(&self) -> Option<&CastState> {
        self.cast.cast()
    }

    /// Casts ended since the last call: `(cast ID, interrupted)`.
    pub fn take_ended_casts(&mut self) -> Vec<(u32, bool)> {
        self.cast.take_ended()
    }

    /// Place `ability` on `slot` (or clear it) at once, as the server will; the request
    /// that tells it.
    pub fn set(&mut self, slot: u8, ability: Option<SurvivalAbilityId>) -> SetSurvivalAction {
        match ability {
            Some(ability) => self.bar.insert(slot, ability),
            None => self.bar.remove(&slot),
        };
        SetSurvivalAction { slot, ability }
    }

    /// The button of `ability`, whose snapshot entry is `info`.
    pub fn button(
        &self,
        ability: SurvivalAbilityId,
        info: Option<&SurvivalAbilityInfo>,
        readiness: SurvivorReadiness,
    ) -> SurvivalButton {
        let cooldown = self.cooldowns.get(&ability).copied();
        let mut button = SurvivalButton {
            icon_fdid: ability_icon(ability),
            checked: info.is_some_and(|info| info.active),
            cooldown_remaining: cooldown.map_or(0.0, |cooldown| cooldown.remaining),
            cooldown_duration: cooldown.map_or(0.0, |cooldown| cooldown.duration),
            ..Default::default()
        };
        if fires_ammunition(ability) && self.ammo.kind.is_some() {
            button.count = if self.ammo.count > MAX_DISPLAY_COUNT {
                "*".into()
            } else {
                self.ammo.count.to_string()
            };
        }
        button.usability = self.usability(ability, info, readiness);
        button
    }

    fn usability(
        &self,
        ability: SurvivalAbilityId,
        info: Option<&SurvivalAbilityInfo>,
        readiness: SurvivorReadiness,
    ) -> Usability {
        let overloaded = matches!(
            readiness.load,
            Some(SurvivalLoadState::Overloaded | SurvivalLoadState::OverLimit)
        );
        let unusable = match ability {
            _ if fires_ammunition(ability) => self.ammo.kind.is_none() || self.ammo.count == 0,
            SurvivalAbilityId::Sprint | SurvivalAbilityId::Dodge => overloaded,
            _ => false,
        };
        if unusable {
            return Usability::Unusable;
        }
        let cost = info.map_or(0.0, |info| info.stamina_cost);
        let short = readiness
            .stamina
            .is_some_and(|stamina| readiness.stamina_locked || stamina < cost);
        if cost > 0.0 && short && !info.is_some_and(|info| info.active) {
            return Usability::NotEnoughPower;
        }
        Usability::Usable
    }

    /// The tooltip of `ability` on the action bar: its name, cost, cast and cooldown, what
    /// it does, and the ammunition it fires.
    pub fn ability_tooltip(
        &self,
        ability: SurvivalAbilityId,
        info: Option<&SurvivalAbilityInfo>,
    ) -> GameTooltip {
        let mut lines = Vec::new();
        if let Some(info) = info {
            lines.push(TooltipLineState::colored(
                ability_detail(info),
                TOOLTIP_WHITE,
            ));
        }
        if let Some(remaining) = self
            .cooldowns
            .get(&ability)
            .map(|cooldown| cooldown.remaining)
        {
            // ITEM_COOLDOWN_TIME_SEC (GlobalStrings): "Cooldown remaining: %d sec".
            lines.push(TooltipLineState::colored(
                format!("Cooldown remaining: {} sec", remaining.ceil()),
                TOOLTIP_WHITE,
            ));
        }
        lines.push(TooltipLineState::colored(
            ability_description(ability),
            TOOLTIP_DESCRIPTION_COLOR,
        ));
        if fires_ammunition(ability)
            && let Some(kind) = self.ammo.kind
        {
            lines.push(TooltipLineState::colored(
                format!("{}: {}", kind.name(), self.ammo.count),
                TOOLTIP_WHITE,
            ));
        }
        GameTooltip::new(
            TooltipPresentation {
                title: ability.name().into(),
                title_color: TOOLTIP_WHITE,
                lines,
                ..TooltipPresentation::hidden()
            },
            None,
        )
    }
}

/// What each ability does (spec 4 "Abilities"; numbers are the server's defaults).
pub fn ability_description(ability: SurvivalAbilityId) -> &'static str {
    match ability {
        SurvivalAbilityId::Shove => "Shove a target in reach 3 yards back.",
        SurvivalAbilityId::AimedShot => {
            "Aim your ranged weapon, then fire one shot for 50% more damage that does not miss."
        }
        SurvivalAbilityId::Bandage => "Bandage wounds: stops bleeding and heals a little.",
        SurvivalAbilityId::Sprint => "Run 35% faster while on. Costs stamina every second.",
        SurvivalAbilityId::Barricade => "Board up a door or window with planks and nails.",
        SurvivalAbilityId::Dodge => {
            "Step 4 yards back. The next attack within half a second misses."
        }
        SurvivalAbilityId::Triage => "See all injuries of a target.",
        SurvivalAbilityId::FieldRepair => "Restore 20% durability to an item without a workbench.",
        SurvivalAbilityId::Track => "Show nearby tracks and zombie groups within 60 yards.",
        SurvivalAbilityId::QuickBrace => "Brace a structure: 50% more health for 60 seconds.",
        SurvivalAbilityId::Forage => "Gather edible plants nearby.",
        SurvivalAbilityId::SteadyAim => {
            "A Militia's Aimed Shot: aim for only 0.75 seconds, then fire for 50% more damage."
        }
    }
}

/// The UI error of an attack that could not happen (GlobalStrings `SPELL_FAILED_NO_AMMO`,
/// `ERR_INVALID_ATTACK_TARGET`; stamina after `ERR_OUT_OF_ENERGY`; the broken weapon and
/// fracture texts are this mode's).
pub fn combat_error_text(refusal: SurvivalCombatRefusal) -> &'static str {
    match refusal {
        SurvivalCombatRefusal::OutOfAmmo => "Out of ammo",
        SurvivalCombatRefusal::WeaponBroken => "Your weapon is broken",
        SurvivalCombatRefusal::CannotWieldTwoHanded => {
            "You cannot wield a two-handed weapon with a fracture"
        }
        SurvivalCombatRefusal::NotEnoughStamina => "Not enough stamina",
        SurvivalCombatRefusal::CannotAttackSurvivors => "You cannot attack that target.",
    }
}

/// The UI error of a refused ability: a shot without ammunition is `SPELL_FAILED_NO_AMMO`.
pub fn ability_refusal_text(
    ability: SurvivalAbilityId,
    refusal: &SurvivalAbilityRefusal,
) -> String {
    if fires_ammunition(ability) && *refusal == SurvivalAbilityRefusal::MissingItems {
        return combat_error_text(SurvivalCombatRefusal::OutOfAmmo).into();
    }
    refusal_text(refusal)
}

#[cfg(test)]
#[path = "survival_combat_tests.rs"]
mod tests;
