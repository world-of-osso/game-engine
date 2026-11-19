//! A survivor's abilities on the action bar (game-server docs/specs/survival-mode.md
//! sections 4 and 8): the slots of `SurvivalActionBar` show and use survival abilities
//! instead of the standard bar's actions, with their cooldown, the ammunition count of the
//! shots and the toggled Sprint.

use game_engine_ui_model::character_frame::ability_icon;
use game_engine_ui_model::main_action_bar_component::ActionButtonView;
use game_engine_ui_model::survival_combat::SurvivorReadiness;
use godot::builtin::Vector2;
use shared::protocol::{SurvivalAbilityId, SurvivalAbilityInfo};

use super::action_bar::cooldown_text;
use crate::GameClient;
use crate::bag_cursor::{DragAction, SpellDrag};
use crate::frame_error::FrameError;

/// Cooldown numbers appear only on timers longer than the GCD.
const COUNTDOWN_MIN_SECS: f32 = 2.0;

impl GameClient {
    /// The survival ability on action `slot` of a survivor.
    pub(crate) fn survival_slot(&self, slot: usize) -> Option<SurvivalAbilityId> {
        if !self.account.is_survivor() {
            return None;
        }
        self.account.survival_combat.slot(u8::try_from(slot).ok()?)
    }

    fn survival_ability_info(&self, ability: SurvivalAbilityId) -> Option<&SurvivalAbilityInfo> {
        self.account
            .session
            .game_modes
            .skills
            .as_ref()?
            .abilities
            .iter()
            .find(|info| info.ability == ability)
    }

    fn survivor_readiness(&self) -> SurvivorReadiness {
        let status = self.survival_hud.hud.status.as_ref();
        SurvivorReadiness {
            stamina: status.map(|status| status.stamina),
            stamina_locked: status.is_some_and(|status| status.stamina_locked),
            load: self.account.survival_items.load().map(|load| load.state),
        }
    }

    /// Fill `button` with the survival ability on `slot`; false when the slot has none.
    pub(super) fn survival_button_view(
        &mut self,
        slot: usize,
        button: &mut ActionButtonView,
    ) -> bool {
        let Some(ability) = self.survival_slot(slot) else {
            return false;
        };
        let view = self.account.survival_combat.button(
            ability,
            self.survival_ability_info(ability),
            self.survivor_readiness(),
        );
        button.icon_fdid = self.drawable_fdid(view.icon_fdid);
        button.count = view.count;
        button.usability = view.usability;
        button.checked = view.checked;
        if view.cooldown_duration > 0.0 {
            button.cooldown_fraction = view.cooldown_remaining / view.cooldown_duration;
            if view.cooldown_duration >= COUNTDOWN_MIN_SECS {
                button.cooldown_text = cooldown_text(view.cooldown_remaining);
            }
        }
        true
    }

    /// `UseAction` of a survival slot: the ability at the current target.
    pub(super) fn use_survival_slot(&mut self, slot: usize) -> Option<Result<(), FrameError>> {
        let ability = self.survival_slot(slot)?;
        Some(self.use_survival_ability(ability))
    }

    pub(crate) fn use_survival_ability(
        &mut self,
        ability: SurvivalAbilityId,
    ) -> Result<(), FrameError> {
        let target = self.targeting_target();
        Ok(self.account.send_survival_ability(ability, target)?)
    }

    pub(crate) fn begin_survival_ability_drag(
        &mut self,
        owner: i64,
        origin: Vector2,
        ability: SurvivalAbilityId,
    ) {
        let icon_fdid = self.drawable_fdid(ability_icon(ability));
        self.bags.cursor.spell_drag = Some(SpellDrag {
            owner,
            origin,
            action: DragAction::Survival(ability),
            icon_fdid,
        });
    }

    /// The tooltip of the survival ability on `slot`.
    pub(crate) fn survival_slot_tooltip(
        &self,
        slot: usize,
    ) -> Option<game_engine_ui_model::game_tooltip::GameTooltip> {
        let ability = self.survival_slot(slot)?;
        Some(self.survival_ability_tooltip(ability))
    }

    pub(crate) fn survival_ability_tooltip(
        &self,
        ability: SurvivalAbilityId,
    ) -> game_engine_ui_model::game_tooltip::GameTooltip {
        self.account
            .survival_combat
            .ability_tooltip(ability, self.survival_ability_info(ability))
    }
}
