//! A survivor's Skills tab (game-server docs/specs/survival-mode.md section 4): its view
//! from the session's `SurvivalSkills` snapshot, header, skill and ability clicks, and the
//! outcome of an ability request.

use std::collections::BTreeSet;

use game_engine_ui_model::character_frame::{
    CharacterTab, SkillsView, ability_icon, parse_ability_action, parse_header_action,
    parse_skill_action, skills_art_fdids, skills_view,
};
use game_engine_ui_model::merchant::Click;
use game_engine_ui_model::survival_combat::ability_refusal_text;
use godot::builtin::Vector2;
use shared::protocol::{SurvivalAbilityOutcome, SurvivalAbilityResult, SurvivalSkillId};

use crate::GameClient;
use crate::bag_cursor::{DragAction, SpellDrag};
use crate::frame_error::FrameError;

/// The Skills tab's collapsed headers and selected skill.
#[derive(Debug, Default)]
pub(crate) struct SkillsTabState {
    collapsed: BTreeSet<u8>,
    selected: Option<SurvivalSkillId>,
}

impl GameClient {
    /// The character in the world is a survivor: its skills snapshot arrived.
    pub(super) fn is_survivor(&self) -> bool {
        self.account.session.game_modes.skills.is_some()
    }

    /// A survivor's Reputation and Currency keys open Skills (survivors have neither).
    pub(super) fn survivor_tab(&self, tab: CharacterTab) -> CharacterTab {
        match tab {
            CharacterTab::Reputation | CharacterTab::Currency if self.is_survivor() => {
                CharacterTab::Skills
            }
            CharacterTab::Skills if !self.is_survivor() => CharacterTab::PaperDoll,
            tab => tab,
        }
    }

    /// The Skills tab of a survivor; `None` for a standard character.
    pub(super) fn survival_skills_view(&mut self) -> Option<SkillsView> {
        let session = &self.account.session;
        let snapshot = session.game_modes.skills.as_ref()?;
        let journal = session
            .selected_character_id
            .zip(session.game_modes.session.as_ref())
            .and_then(|(character, survival)| {
                self.account
                    .survival_story
                    .legacy_journal(character, survival.world_id)
            });
        let state = &self.character_frame.skills;
        let view = skills_view(snapshot, &state.collapsed, state.selected, journal);
        if self.character_frame.tab == CharacterTab::Skills {
            for fdid in skills_art_fdids(&view) {
                self.drawable_fdid(fdid);
            }
        }
        Some(view)
    }

    /// Header, skill and ability clicks; `None` for other actions.
    pub(super) fn survival_skills_click(
        &mut self,
        action: &str,
        click: Click,
    ) -> Option<Result<(), FrameError>> {
        if click.right {
            return None;
        }
        if let Some(header) = parse_header_action(action) {
            let collapsed = &mut self.character_frame.skills.collapsed;
            if !collapsed.remove(&header) {
                collapsed.insert(header);
            }
            return Some(Ok(()));
        }
        if let Some(skill) = parse_skill_action(action) {
            self.character_frame.skills.selected = Some(skill);
            return Some(Ok(()));
        }
        let ability = parse_ability_action(action)?;
        let target = self.targeting_target();
        Some(
            self.account
                .send_survival_ability(ability, target)
                .map_err(FrameError::from),
        )
    }

    /// A press on an ability row picks it up for the action bar (Retail spellbook
    /// `PickupSpell`); releasing it there without dragging uses it.
    pub(crate) fn survival_ability_cursor_press(
        &mut self,
        owner: i64,
        action: &str,
        click: Click,
        at: Option<Vector2>,
    ) -> bool {
        if click.right || !self.character_frame_input_owner(owner) {
            return false;
        }
        let (Some(ability), Some(origin)) = (parse_ability_action(action), at) else {
            return false;
        };
        let icon_fdid = self.drawable_fdid(ability_icon(ability));
        self.bags.cursor.spell_drag = Some(SpellDrag {
            owner,
            origin,
            action: DragAction::Survival(ability),
            icon_fdid,
        });
        true
    }

    /// A refused ability shows its reason in the UI errors frame.
    pub(crate) fn receive_survival_ability(
        &mut self,
        result: SurvivalAbilityResult,
    ) -> Result<(), String> {
        if let SurvivalAbilityOutcome::Refused(refusal) = &result.outcome {
            self.add_world_error(&ability_refusal_text(result.ability, refusal))?;
        }
        Ok(())
    }
}
