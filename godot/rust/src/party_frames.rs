//! Raid-style party and raid frames and the `PARTY_INVITE` popup (docs/specs/group-frames.md).
//!
//! The server owns the group: `GroupRosterSnapshot`, `GroupMemberStates` and the invite
//! messages fill the account's `GroupState` (`account.rs`), and these frames show it as the
//! root client's `scenes/group_frames` does. Accept on the popup sends
//! `RespondGroupInvite { accept: true }`; Decline and the 60 s timeout decline.

#[cfg(debug_assertions)]
#[path = "party_frames_ready_difficulty_fixture.rs"]
mod ready_difficulty_fixture;
#[cfg(debug_assertions)]
#[path = "party_frames_ready_sound_fixture.rs"]
mod ready_sound_fixture;

use std::time::Duration;

use game_engine_session::SessionScreen;
use game_engine_ui_model::aura_display_data::DebuffType;
use game_engine_ui_model::compact_unit_frame_component::{
    CompactDebuffView, CompactUnitView, FRIENDLY_HEALTH_RGB, UnitStatus,
};
use game_engine_ui_model::damage_meter_data::class_color;
use game_engine_ui_model::group_frames_component::{GroupFramesState, RAID_GROUPS};
use game_engine_ui_model::group_state::{GroupCommand, GroupState};
use game_engine_ui_model::inworld_unit_frames_component::power_bar_rgb;
use game_engine_ui_model::popup::{PopupOutcome, PopupResult, PopupSpec, PopupStack};
use game_engine_ui_model::ready_check_frame_component::{
    ACTION_READY_CHECK_NO, ACTION_READY_CHECK_YES, LIFECYCLE_SOUNDS, READY_CHECK_FRAME,
    ReadyCheckFrameState,
};
use game_engine_ui_model::static_popup_component::{StaticPopupState, parse_popup_action};
use godot::prelude::*;
use shared::components::Player;
use shared::death::DeathState;
use shared::protocol::{GROUP_INVITE_TIMEOUT_SECS, GroupMemberSnapshot};
use ui_toolkit::lifecycle::VisibilityEdge;

use crate::{GameClient, frame_error::FrameError, ui::RegistryUi};

/// `CompactUnitFrame_UpdateInRange`: members beyond 40 yd fade.
const GROUP_FRAME_RANGE: f32 = 40.0;
const PARTY_INVITE_POPUP: &str = "PARTY_INVITE";
const DISCONNECTED_POPUP: &str = "DISCONNECTED";
/// Native Dialog canvases (GameMenuUI also uses 10), above map/journal panels.
const POPUP_LAYER: i32 = 10;

#[derive(Default)]
pub(crate) struct GroupFramesHud {
    frames: Option<Gd<RegistryUi>>,
    popups_ui: Option<Gd<RegistryUi>>,
    popups_shown: bool,
    ready_visibility: VisibilityEdge,
    ready_difficulties:
        Option<game_engine_ui_model::ready_check_difficulty::ReadyCheckDifficulties>,
    pub(crate) popups: PopupStack,
    manager_expanded: bool,
}

impl GroupFramesHud {
    pub(crate) fn frame_ui(&self) -> Option<&Gd<RegistryUi>> {
        self.frames.as_ref()
    }

    pub(crate) fn visit_uis(
        &mut self,
        visit: &mut impl FnMut(&mut Gd<RegistryUi>) -> Result<(), String>,
    ) -> Result<(), String> {
        for ui in [&mut self.frames, &mut self.popups_ui]
            .into_iter()
            .flatten()
        {
            visit(ui)?;
        }
        Ok(())
    }

    fn listener_is_shown(&self) -> bool {
        self.frames
            .as_ref()
            .and_then(|ui| ui.bind().frame_control(READY_CHECK_FRAME))
            .is_some_and(|frame| frame.is_visible_in_tree())
    }

    fn close(&mut self) {
        self.ready_visibility.reset();
        for ui in [self.frames.take(), self.popups_ui.take()]
            .into_iter()
            .flatten()
        {
            ui.free();
        }
        self.popups.clear();
    }
}

/// Who the frames are seen by: the player's name and the current target's.
pub(crate) struct GroupViewer<'a> {
    pub local_name: Option<&'a str>,
    pub target_name: Option<&'a str>,
    /// The viewer is a survivor. A survival group holds only survivors of one world
    /// (game-server `docs/specs/survival-mode.md` section 3), and survivors have no class.
    pub survivors: bool,
}

/// Party mode lists the player first, then the others in roster order (`CRFSort_Group`);
/// raid mode fills each subgroup column in roster order.
pub(crate) fn group_frames_state(
    group: &GroupState,
    viewer: &GroupViewer,
    icon_fdid: &dyn Fn(u32) -> u32,
) -> GroupFramesState {
    let mut state = GroupFramesState {
        raid: vec![Vec::new(); RAID_GROUPS],
        countdown: group.countdown.clone(),
        ready_check: ReadyCheckFrameState {
            visible: viewer
                .local_name
                .is_some_and(|name| group.awaits_ready_answer(name)),
            initiator: group
                .ready_check
                .as_ref()
                .map_or_else(String::new, |check| check.update.initiator_name.clone()),
            difficulty_name: None,
        },
        ..Default::default()
    };
    if group.is_raid {
        for member in &group.members {
            let index = usize::from(member.subgroup.clamp(1, RAID_GROUPS as u8) - 1);
            state.raid[index].push(member_view(group, viewer, member, icon_fdid));
        }
        return state;
    }
    let mut ordered: Vec<&GroupMemberSnapshot> = group.members.iter().collect();
    ordered.sort_by_key(|member| Some(member.name.as_str()) != viewer.local_name);
    state.portrait_party = portrait_party_state(group, viewer);
    state.party = ordered
        .into_iter()
        .map(|member| member_view(group, viewer, member, icon_fdid))
        .collect();
    state
}

fn portrait_party_state(
    group: &GroupState,
    viewer: &GroupViewer,
) -> game_engine_ui_model::portrait_party_frame_component::PortraitPartyFrameState {
    use game_engine_ui_model::portrait_party_frame_component::PortraitPartyFrameState;
    let members = group
        .members
        .iter()
        .filter(|member| Some(member.name.as_str()) != viewer.local_name)
        .map(|member| portrait_member_view(group, viewer, member))
        .collect();
    PortraitPartyFrameState {
        members,
        ..Default::default()
    }
}

fn portrait_member_view(
    group: &GroupState,
    viewer: &GroupViewer,
    member: &GroupMemberSnapshot,
) -> game_engine_ui_model::portrait_party_frame_component::PortraitPartyMemberView {
    use game_engine_ui_model::portrait_party_frame_component::PortraitPartyMemberView;
    let live = group.live.get(&member.name).filter(|_| member.online);
    let power = live.and_then(|state| state.power.as_ref());
    let named = PortraitPartyMemberView::named(&member.name);
    PortraitPartyMemberView {
        name: member.name.clone(),
        // A survivor's name keeps the frame's default colour: it has no class colour.
        class_rgb: if viewer.survivors {
            named.class_rgb
        } else {
            class_color(member.class)
        },
        health_fraction: live.map_or(0.0, |state| {
            fraction(i64::from(state.health), i64::from(state.max_health))
        }),
        power_fraction: power.map_or(0.0, |power| {
            fraction(i64::from(power.current), i64::from(power.max))
        }),
        power_type: power.map_or(shared::components::PowerType::Mana, |power| power.power),
        leader: member.is_leader,
        role: member.role,
        offline: !member.online,
        dead: live.is_some_and(|state| matches!(state.death, DeathState::Dead | DeathState::Ghost)),
        ..named
    }
}

/// One member's frame from the roster and its live state; before the first live state
/// the bars are empty, as nothing is invented.
fn member_view(
    group: &GroupState,
    viewer: &GroupViewer,
    member: &GroupMemberSnapshot,
    icon_fdid: &dyn Fn(u32) -> u32,
) -> CompactUnitView {
    let live = group.live.get(&member.name).filter(|_| member.online);
    let status = match (member.online, live.map(|l| l.death)) {
        (false, _) => UnitStatus::Offline,
        (true, Some(DeathState::Dead | DeathState::Ghost)) => UnitStatus::Dead,
        _ => UnitStatus::Online,
    };
    CompactUnitView {
        name: member.name.clone(),
        class_rgb: if viewer.survivors {
            FRIENDLY_HEALTH_RGB
        } else {
            class_color(member.class)
        },
        health_fraction: live.map(|l| fraction(i64::from(l.health), i64::from(l.max_health))),
        power: live.and_then(|l| l.power.as_ref()).map(|power| {
            (
                fraction(i64::from(power.current), i64::from(power.max)),
                power_bar_rgb(power.power),
            )
        }),
        role: member.role,
        status,
        in_range: in_range(group, viewer, member),
        selected: viewer.target_name == Some(member.name.as_str()),
        ready: group.ready_mark(&member.name),
        debuffs: live
            .map(|l| {
                l.debuffs
                    .iter()
                    .map(|aura| CompactDebuffView {
                        icon_fdid: icon_fdid(aura.spell_id),
                        dispel: DebuffType::from_dispel_id(aura.dispel_type),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// Offline members and members without a known position are out of range; the player is
/// always in range.
fn in_range(group: &GroupState, viewer: &GroupViewer, member: &GroupMemberSnapshot) -> bool {
    if viewer.local_name == Some(member.name.as_str()) {
        return true;
    }
    let (Some(local), Some(other)) = (
        viewer.local_name.and_then(|name| group.live.get(name)),
        group.live.get(&member.name).filter(|_| member.online),
    ) else {
        return false;
    };
    let (a, b) = (local.position, other.position);
    let d2 = (a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2);
    d2 <= GROUP_FRAME_RANGE.powi(2)
}

fn fraction(current: i64, max: i64) -> f32 {
    if max <= 0 {
        return 0.0;
    }
    (current as f32 / max as f32).clamp(0.0, 1.0)
}

fn ready_check_command(action: &str) -> Result<GroupCommand, String> {
    match action {
        ACTION_READY_CHECK_YES => Ok(GroupCommand::RespondReadyCheck(true)),
        ACTION_READY_CHECK_NO => Ok(GroupCommand::RespondReadyCheck(false)),
        _ => Err(format!("Unknown group frame action: {action}")),
    }
}

/// `PARTY_INVITE`: "%s invites you to a group." (`INVITATION`), Accept / Decline, 60 s.
pub(crate) fn invite_popup_spec(inviter: &str) -> PopupSpec {
    PopupSpec {
        key: PARTY_INVITE_POPUP.into(),
        text: format!("{inviter} invites you to a group."),
        accept_label: "Accept".into(),
        cancel_label: Some("Decline".into()),
        timeout: Some(Duration::from_secs_f32(GROUP_INVITE_TIMEOUT_SECS)),
        confirm_text: None,
    }
}

fn disconnected_popup_spec(text: &str) -> PopupSpec {
    PopupSpec {
        key: DISCONNECTED_POPUP.into(),
        text: text.into(),
        accept_label: "Okay".into(),
        cancel_label: None,
        timeout: None,
        confirm_text: None,
    }
}

/// Show the pending invite's popup, or hide it once the server cancels the invite.
fn sync_invite_popup(group: &GroupState, popups: &mut PopupStack) {
    match &group.pending_invite {
        Some(inviter) if !popups.contains(PARTY_INVITE_POPUP) => {
            popups.push(invite_popup_spec(inviter));
        }
        None if popups.contains(PARTY_INVITE_POPUP) => {
            popups.hide(PARTY_INVITE_POPUP);
        }
        _ => {}
    }
}

/// Answers of closed invite popups: Accept joins; Decline and the timeout decline, as
/// Retail's `PARTY_INVITE` `OnHide` does.
fn invite_answers(results: &[PopupResult]) -> Vec<bool> {
    results
        .iter()
        .filter(|result| result.key == PARTY_INVITE_POPUP)
        .map(|result| result.outcome == PopupOutcome::Accepted)
        .collect()
}

/// Original DELETE_GOOD_ITEM editbox limit, measured in Unicode characters.
const POPUP_EDITBOX_LETTERS: usize = 32;

fn type_popup_key(
    entry: &mut game_engine_ui_model::popup::PopupEntry,
    key: &godot::classes::InputEventKey,
) {
    if key.get_keycode() == godot::global::Key::BACKSPACE {
        entry.typed.pop();
    } else if let Some(character) = char::from_u32(key.get_unicode()) {
        let below_limit = entry.typed.chars().count() < POPUP_EDITBOX_LETTERS;
        if !character.is_control() && below_limit {
            entry.typed.push(character);
        }
    }
}

impl GameClient {
    pub(super) fn show_disconnected_popup(&mut self, text: &str) {
        self.group_frames.popups.push(disconnected_popup_spec(text));
    }

    pub(super) fn hide_disconnected_popup(&mut self) {
        self.group_frames.popups.hide(DISCONNECTED_POPUP);
    }

    /// Popup keyboard ownership precedes chat and gameplay bindings.
    pub(super) fn static_popup_key(&mut self, event: &Gd<godot::classes::InputEvent>) -> bool {
        let Ok(key) = event.clone().try_cast::<godot::classes::InputEventKey>() else {
            return false;
        };
        if !key.is_pressed() || !self.group_frames.popups.is_open() {
            return false;
        }
        self.update_summon_popup(Duration::ZERO);
        let stack = &mut self.group_frames.popups;
        match key.get_keycode() {
            godot::global::Key::ESCAPE => {
                // Retail DEATH.hideOnEscape=false: skip it; an unconsumed Escape
                // continues to GameMenuFrame_Show in the normal input route.
                let Some(popup) =
                    stack.visible().into_iter().rev().find(|popup| {
                        popup.spec.key != game_engine_ui_model::death_flow::DEATH_POPUP
                    })
                else {
                    return false;
                };
                stack.resolve(popup.id, PopupOutcome::Cancelled);
            }
            godot::global::Key::ENTER | godot::global::Key::KP_ENTER => stack.accept_top(),
            _ => {
                let Some(entry) = stack.typing_target() else {
                    return false;
                };
                type_popup_key(entry, &key);
            }
        }
        true
    }

    /// Per frame in the world: the invite popup's clicks and timeout, then the frames.
    pub(super) fn update_group_frames(&mut self, delta: f32) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::InWorld {
            self.clear_party_portraits();
            self.clear_ready_check_portrait();
            self.group_frames.close();
            return Ok(());
        }
        self.account.group.tick_ready_check(delta.max(0.0));
        self.account.group.tick_countdown(delta);
        for kit in self.account.group.drain_countdown_sounds() {
            self.play_ui_sound_kit(kit)?;
        }
        self.poll_group_frame_actions()?;
        self.sync_death_popups();
        self.sync_stash_popup();
        self.update_summon_popup(Duration::from_secs_f32(delta.max(0.0)));
        self.auction
            .session
            .sync_popup(&mut self.group_frames.popups);
        self.poll_invite_popup_actions()?;
        let hud = &mut self.group_frames;
        hud.popups.tick(Duration::from_secs_f32(delta.max(0.0)));
        let results = hud.popups.drain_results();
        self.auction.session.popup_results(&results);
        self.dispatch_bag_destroy_results(&results)?;
        self.dispatch_quest_abandon_results(&results)?;
        self.dispatch_bank_popup_results(&results)?;
        self.dispatch_stable_popup_results(&results);
        self.dispatch_housing_popup_results(&results)?;
        self.dispatch_mail_popup_results(&results)?;
        self.dispatch_death_popup_results(&results)?;
        self.dispatch_stash_popup_results(&results)?;
        self.dispatch_summon_popup_results(&results)?;
        self.hide_stale_bag_destroy_popups();
        for accept in invite_answers(&results) {
            self.account.group.pending_invite = None;
            self.account
                .send_group(GroupCommand::RespondInvite(accept))?;
        }
        for request in self.trade.session.popup_results(&results) {
            self.account.send_trade(request)?;
        }
        self.trade.session.sync_popup(&mut self.group_frames.popups);
        sync_invite_popup(&self.account.group, &mut self.group_frames.popups);
        let popups = StaticPopupState {
            popups: self.group_frames.popups.visible(),
        };
        let mut frames = self.group_frames_view();
        self.populate_ready_check_difficulty(&mut frames.ready_check)?;
        self.show_group_ui(frames, popups)?;
        let shown = self.group_frames.listener_is_shown();
        let kit = self
            .group_frames
            .ready_visibility
            .observe(shown, &LIFECYCLE_SOUNDS);
        self.play_ui_lifecycle_sound(kit)?;
        self.sync_party_portraits()?;
        self.sync_ready_check_portrait()?;
        Ok(())
    }

    fn populate_ready_check_difficulty(
        &mut self,
        state: &mut ReadyCheckFrameState,
    ) -> Result<(), String> {
        if !state.visible {
            return Ok(());
        }
        let catalog = &mut self.group_frames.ready_difficulties;
        if catalog.is_none() {
            *catalog = Some(
                game_engine_ui_model::ready_check_difficulty::ReadyCheckDifficulties::load(
                    &self.data_root.join("db2/active"),
                )?,
            );
        }
        state.difficulty_name = self.account.ready_check_difficulty_name(
            catalog
                .as_ref()
                .expect("ReadyCheck difficulty catalog loaded"),
        )?;
        Ok(())
    }

    pub(crate) fn group_frames_view(&self) -> GroupFramesState {
        let target_name = self
            .targeting_target()
            .and_then(|id| self.replica.unit(id))
            .and_then(|unit| unit.get::<Player>())
            .map(|player| player.name.clone());
        let local_name = self.account.session.selected_character_name.clone();
        let viewer = GroupViewer {
            local_name: local_name.as_deref(),
            target_name: target_name.as_deref(),
            survivors: self.account.is_survivor(),
        };
        let catalog = self.spells.catalog();
        let icon = |spell_id: u32| {
            catalog
                .and_then(|data| data.get(spell_id))
                .map_or(0, |spell| spell.icon_fdid)
        };
        let mut frames = group_frames_state(&self.account.group, &viewer, &icon);
        let name = local_name.as_deref().unwrap_or("");
        frames.manager = game_engine_ui_model::raid_manager_component::RaidManagerState {
            visible: self.account.group.in_group(),
            expanded: self.group_frames.manager_expanded,
            is_raid: self.account.group.is_raid,
            is_leader: self.account.group.is_leader(name),
            can_check: self.account.group.can_start_group_checks(name),
        };
        self.populate_party_replica_views(&mut frames);
        game_engine_ui_model::group_frames_component::sorted_party_state(
            &frames,
            game_engine_ui_model::hud_layout::active_layout_settings()
                .party
                .sort
                .unwrap_or_default(),
        )
    }

    fn populate_party_replica_views(&self, frames: &mut GroupFramesState) {
        use crate::replicated::local_pet;
        use game_engine_ui_model::compact_unit_frame_component::PartyAuraView;
        use game_engine_ui_model::portrait_party_frame_component::PortraitPartyPetView;
        use shared::components::Health;
        for unit in self.replica.units() {
            let Some(player) = unit.get::<Player>() else {
                continue;
            };
            let grouped = frames
                .party
                .iter()
                .chain(frames.raid.iter().flatten())
                .any(|member| member.name == player.name);
            if !grouped {
                continue;
            }
            let buffs = self
                .unit_auras(unit.server_id)
                .into_iter()
                .filter(|aura| !aura.is_debuff && aura.icon_fdid != 0)
                .map(|aura| aura.icon_fdid)
                .collect();
            frames.party_auras.insert(
                player.name.clone(),
                PartyAuraView {
                    buffs,
                    defensive: None,
                },
            );
            let pet = local_pet(&self.replica, unit.server_id)
                .and_then(|id| self.replica.unit(id))
                .and_then(|unit| unit.get::<Health>())
                .map(|health| PortraitPartyPetView {
                    health_fraction: if health.max > 0.0 {
                        (health.current / health.max).clamp(0.0, 1.0)
                    } else {
                        0.0
                    },
                    dead: health.current <= 0.0,
                });
            if let Some(pet) = pet.as_ref() {
                frames.party_pets.insert(player.name.clone(), pet.clone());
            }
            if let Some(member) = frames
                .portrait_party
                .members
                .iter_mut()
                .find(|member| member.name == player.name)
            {
                member.pet = pet;
            }
        }
    }

    fn show_group_ui(
        &mut self,
        frames: GroupFramesState,
        popups: StaticPopupState,
    ) -> Result<(), String> {
        if let Some(ui) = self.group_frames.frames.as_mut() {
            ui.bind_mut().set_state(frames)?;
        } else {
            let ui = self.attach_group_ui("GroupFramesUI", |ui| ui.show_group_frames(frames))?;
            self.group_frames.frames = Some(ui);
        }
        self.show_popup_ui(popups)
    }

    fn show_popup_ui(&mut self, popups: StaticPopupState) -> Result<(), String> {
        let shown = !popups.popups.is_empty();
        if let Some(ui) = self.group_frames.popups_ui.as_mut() {
            ui.bind_mut().set_state(popups)?;
        } else {
            let mut ui =
                self.attach_group_ui("StaticPopupUI", |ui| ui.show_static_popups(popups))?;
            ui.bind_mut().set_canvas_layer_base(POPUP_LAYER);
            self.group_frames.popups_ui = Some(ui);
        }
        // StaticPopup.lua:582,880: Dialog strata and Raise on show.
        if shown && !self.group_frames.popups_shown {
            let ui = self
                .group_frames
                .popups_ui
                .as_ref()
                .expect("mounted above")
                .clone();
            self.raise_above_layer(&ui)?;
        }
        self.group_frames.popups_shown = shown;
        Ok(())
    }

    fn attach_group_ui(
        &mut self,
        name: &str,
        show: impl FnOnce(&mut RegistryUi) -> Result<(), String>,
    ) -> Result<Gd<RegistryUi>, String> {
        let mut ui = RegistryUi::new_alloc();
        ui.set_name(name);
        self.base_mut().add_child(&ui);
        let shown = show(&mut ui.bind_mut());
        if let Err(error) = shown {
            ui.free();
            return Err(error);
        }
        Ok(ui)
    }

    fn poll_group_frame_actions(&mut self) -> Result<(), String> {
        let Some(ui) = self.group_frames.frames.as_mut() else {
            return Ok(());
        };
        loop {
            let action = ui.bind_mut().pop_action().to_string();
            if action.is_empty() {
                return Ok(());
            }
            if action == game_engine_ui_model::raid_manager_component::ACTION_MANAGER_TOGGLE {
                self.group_frames.manager_expanded = !self.group_frames.manager_expanded;
                continue;
            }
            let command =
                match game_engine_ui_model::raid_manager_component::manager_command(&action) {
                    Some(command) => command,
                    None => ready_check_command(&action)?,
                };
            self.account
                .send_group(command)
                .map_err(|error| error.to_string())?;
        }
    }

    /// Accept / Decline clicks on the popups.
    fn poll_invite_popup_actions(&mut self) -> Result<(), String> {
        let Some(ui) = self.group_frames.popups_ui.as_mut() else {
            return Ok(());
        };
        loop {
            let action = ui.bind_mut().pop_action().to_string();
            if action.is_empty() {
                return Ok(());
            }
            let (id, outcome) = parse_popup_action(&action)
                .ok_or_else(|| format!("Unknown popup action: {action}"))?;
            self.group_frames.popups.resolve(id, outcome);
        }
    }
}

#[godot_api(secondary)]
impl GameClient {
    /// Group state for automation: roster, the pending invite and the party frames' fills.
    #[func]
    fn group_state(&self) -> VarDictionary {
        let mut state = VarDictionary::new();
        let group = &self.account.group;
        state.set("in_group", group.in_group());
        state.set("is_raid", group.is_raid);
        state.set(
            "pending_invite",
            group.pending_invite.clone().unwrap_or_default().as_str(),
        );
        let frames = self.group_frames_view();
        let party: Array<VarDictionary> = frames
            .party
            .iter()
            .map(|view| {
                let mut member = VarDictionary::new();
                member.set("name", view.name.as_str());
                member.set("health", view.health_fraction.unwrap_or(-1.0));
                member.set("power", view.power.map_or(-1.0, |(fill, _)| fill));
                member.set("status", format!("{:?}", view.status).as_str());
                member.set("selected", view.selected);
                member.set("in_range", view.in_range);
                member
            })
            .collect();
        state.set("party", &party);
        state.set("popups", self.group_frames.popups.visible().len() as i64);
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::components::{AuraView, Position, PowerEntry, PowerType};
    use shared::protocol::{GroupMemberState, GroupRoleSnapshot, GroupRosterSnapshot};

    #[test]
    fn raid_ready_check_projects_pending_member_popup_and_finished_marks() {
        use shared::protocol::{ReadyCheckAnswer, ReadyCheckMemberSnapshot, ReadyCheckUpdate};
        let mut group = GroupState {
            is_raid: true,
            members: vec![member("Ann", 2, true), member("Bob", 9, true)],
            ..Default::default()
        };
        let mut update = ReadyCheckUpdate {
            initiator_name: "Ann".into(),
            time_remaining_secs: 30.0,
            members: vec![
                ReadyCheckMemberSnapshot {
                    name: "Ann".into(),
                    answer: ReadyCheckAnswer::Ready,
                },
                ReadyCheckMemberSnapshot {
                    name: "Bob".into(),
                    answer: ReadyCheckAnswer::Pending,
                },
            ],
            finished: false,
        };
        group.apply_ready_check(update.clone());
        let viewer = GroupViewer {
            local_name: Some("Bob"),
            target_name: None,
            survivors: false,
        };
        let frames = group_frames_state(&group, &viewer, &|_| 0);
        assert!(frames.ready_check.visible);
        assert_eq!(frames.ready_check.initiator, "Ann");
        assert_eq!(
            frames.raid[0][1].ready,
            Some(game_engine_ui_model::group_state::ReadyMark::Waiting)
        );
        let leader = GroupViewer {
            local_name: Some("Ann"),
            target_name: None,
            survivors: false,
        };
        assert!(
            !group_frames_state(&group, &leader, &|_| 0)
                .ready_check
                .visible
        );
        update.finished = true;
        group.apply_ready_check(update);
        let frames = group_frames_state(&group, &viewer, &|_| 0);
        assert!(!frames.ready_check.visible);
        assert_eq!(
            frames.raid[0][1].ready,
            Some(game_engine_ui_model::group_state::ReadyMark::NotReady)
        );
        group.tick_ready_check(11.0);
        assert_eq!(
            group_frames_state(&group, &viewer, &|_| 0).raid[0][1].ready,
            None
        );
    }

    #[test]
    fn ready_check_sound_only_plays_on_pending_listener_show_edge() {
        use shared::protocol::{ReadyCheckAnswer, ReadyCheckMemberSnapshot, ReadyCheckUpdate};
        let mut group = GroupState {
            members: vec![member("Ann", 2, true), member("Bob", 9, true)],
            ..Default::default()
        };
        let visible = |group: &GroupState, local_name| {
            group_frames_state(
                group,
                &GroupViewer {
                    local_name,
                    target_name: None,
                    survivors: false,
                },
                &|_| 0,
            )
            .ready_check
            .visible
        };
        let mut listener = VisibilityEdge::default();
        let mut sound = |shown| listener.observe(shown, &LIFECYCLE_SOUNDS);
        assert_eq!(sound(visible(&group, Some("Bob"))), None);
        let mut update = ReadyCheckUpdate {
            initiator_name: "Ann".into(),
            time_remaining_secs: 30.0,
            members: vec![
                ReadyCheckMemberSnapshot {
                    name: "Ann".into(),
                    answer: ReadyCheckAnswer::Ready,
                },
                ReadyCheckMemberSnapshot {
                    name: "Bob".into(),
                    answer: ReadyCheckAnswer::Pending,
                },
            ],
            finished: false,
        };
        group.apply_ready_check(update.clone());
        assert_eq!(sound(visible(&group, None)), None);
        assert_eq!(sound(visible(&group, Some("Ann"))), None);
        let shown = visible(&group, Some("Bob"));
        assert_eq!(sound(shown), Some(8960));
        // Reliable snapshot/remaining-time refresh does not replay OnShow.
        update.time_remaining_secs = 23.0;
        group.apply_ready_check(update.clone());
        assert_eq!(sound(visible(&group, Some("Bob"))), None);
        update.members[1].answer = ReadyCheckAnswer::Ready;
        group.apply_ready_check(update.clone());
        let answered = visible(&group, Some("Bob"));
        assert!(!answered);
        assert_eq!(sound(answered), None);
        update.members[1].answer = ReadyCheckAnswer::Pending;
        group.apply_ready_check(update.clone());
        assert_eq!(sound(visible(&group, Some("Bob"))), Some(8960));
        update.finished = true;
        group.apply_ready_check(update);
        assert_eq!(sound(visible(&group, Some("Bob"))), None);
    }

    #[test]
    fn ready_check_sound_hidden_visibility_is_quiet_and_show_can_rearm() {
        let observed = [false, false, true, true, false, false, true, true];
        let mut listener = VisibilityEdge::default();
        let emitted: Vec<_> = observed
            .into_iter()
            .filter_map(|shown| listener.observe(shown, &LIFECYCLE_SOUNDS))
            .collect();
        assert_eq!(emitted, [8960, 8960]);
    }

    #[test]
    fn ready_check_buttons_send_both_answers_and_reject_unknown_actions() {
        assert_eq!(
            ready_check_command(ACTION_READY_CHECK_YES).unwrap(),
            GroupCommand::RespondReadyCheck(true)
        );
        assert_eq!(
            ready_check_command(ACTION_READY_CHECK_NO).unwrap(),
            GroupCommand::RespondReadyCheck(false)
        );
        assert_eq!(
            ready_check_command("invalid").unwrap_err(),
            "Unknown group frame action: invalid"
        );
    }

    fn member(name: &str, class: u8, online: bool) -> GroupMemberSnapshot {
        GroupMemberSnapshot {
            character_id: 7,
            name: name.into(),
            role: GroupRoleSnapshot::None,
            is_leader: name == "Ann",
            online,
            subgroup: 1,
            class,
            level: 10,
            entity: None,
            portrait: Default::default(),
        }
    }

    fn live(name: &str, health: u32, death: DeathState, x: f32) -> GroupMemberState {
        GroupMemberState {
            name: name.into(),
            health,
            max_health: 400,
            power: Some(PowerEntry {
                power: PowerType::Mana,
                current: 250,
                max: 1000,
                partial: 0,
                regen_per_sec: 0.0,
            }),
            death,
            position: Position { x, y: 0.0, z: 0.0 },
            debuffs: Vec::<AuraView>::new(),
        }
    }

    /// Ann leads Bob (the player), Cid (a ghost 90 yd away) and Dee (offline): Bob's own
    /// frame comes first, each shows its live health and mana, Cid shows Dead and faded,
    /// Dee Offline with empty bars, and the target is highlighted.
    #[test]
    fn party_frames_show_the_player_first_with_live_bars_status_and_range() {
        let mut group = GroupState::default();
        group.apply_roster(GroupRosterSnapshot {
            is_raid: false,
            ready_count: 0,
            total_count: 4,
            members: vec![
                member("Ann", 1, true),
                member("Bob", 8, true),
                member("Cid", 5, true),
                member("Dee", 4, false),
            ],
            loot_method: shared::loot::LootMode::PersonalLoot,
            loot_threshold: 2,
        });
        group.apply_member_states(vec![
            live("Ann", 300, DeathState::Alive, 10.0),
            live("Bob", 400, DeathState::Alive, 0.0),
            live("Cid", 0, DeathState::Ghost, 90.0),
        ]);
        let viewer = GroupViewer {
            local_name: Some("Bob"),
            target_name: Some("Ann"),
            survivors: false,
        };
        let state = group_frames_state(&group, &viewer, &|_| 0);
        let names: Vec<_> = state.party.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["Bob", "Ann", "Cid", "Dee"]);
        let [bob, ann, cid, dee] = &state.party[..] else {
            panic!("four frames");
        };
        assert_eq!(bob.health_fraction, Some(1.0));
        assert_eq!(ann.health_fraction, Some(0.75));
        assert_eq!(ann.power, Some((0.25, [0.0, 0.0, 1.0])));
        assert_eq!(bob.class_rgb, [0.25, 0.78, 0.92], "mage RAID_CLASS_COLORS");
        // Survivors have no class: Retail's friendly custom health colour and the portrait
        // name's default gold instead of the stored Mage/Paladin colours.
        let survivors = GroupViewer {
            survivors: true,
            ..viewer
        };
        let survival = group_frames_state(&group, &survivors, &|_| 0);
        assert!(
            survival
                .party
                .iter()
                .all(|member| member.class_rgb == FRIENDLY_HEALTH_RGB)
        );
        assert!(
            survival
                .portrait_party
                .members
                .iter()
                .all(|member| member.class_rgb == [1.0, 0.82, 0.0])
        );
        assert!(ann.selected && !bob.selected);
        assert!(ann.in_range);
        assert_eq!(cid.status, UnitStatus::Dead);
        assert!(!cid.in_range, "90 yd away");
        assert_eq!(dee.status, UnitStatus::Offline);
        assert_eq!((dee.health_fraction, dee.power), (None, None));
        assert!(state.raid.iter().all(Vec::is_empty));

        // Leaving empties the roster and removes the frames.
        group.apply_roster(GroupRosterSnapshot {
            is_raid: false,
            ready_count: 0,
            total_count: 0,
            members: Vec::new(),
            loot_method: shared::loot::LootMode::PersonalLoot,
            loot_threshold: 2,
        });
        assert!(group_frames_state(&group, &viewer, &|_| 0).party.is_empty());
    }

    fn assert_portrait_roster_drawn(frames: &GroupFramesState) {
        use game_engine_core::ui_layout_data::LayoutSettings;
        use game_engine_ui_model::group_frames_component::group_frames_screen;
        use game_engine_ui_model::portrait_party_frame_component::apply_portrait_party_postsetup;
        use ui_toolkit::frame::WidgetData;
        use ui_toolkit::screen::{Screen, SharedContext};
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        let mut shared = SharedContext::new();
        shared.insert(ui_toolkit::atlas::ActiveSkin::Modern);
        shared.insert(LayoutSettings {
            use_raid_style_party_frames: Some(false),
            ..Default::default()
        });
        shared.insert(frames.clone());
        let mut registry = ui_toolkit::registry::FrameRegistry::new(1920.0, 1080.0);
        Screen::new(group_frames_screen).sync(&shared, &mut registry);
        apply_portrait_party_postsetup(&frames.portrait_party, &mut registry);
        let frame = |name: &str| {
            registry
                .get(registry.get_by_name(name).expect(name))
                .unwrap()
        };
        assert!(frame("CompactPartyFrame").hidden);
        assert_eq!(
            frame("PartyFrame").hidden,
            frames.portrait_party.members.is_empty()
        );
        for (index, member) in frames.portrait_party.members.iter().enumerate() {
            let root = format!("PartyMemberFrame{}", index + 1);
            let Some(WidgetData::FontString(name)) = &frame(&format!("{root}Name")).widget_data
            else {
                panic!("name")
            };
            assert_eq!(name.text, member.name);
            assert_eq!(
                name.color,
                [
                    member.class_rgb[0],
                    member.class_rgb[1],
                    member.class_rgb[2],
                    1.0
                ]
            );
            assert_eq!(frame(&format!("{root}LeaderIcon")).hidden, !member.leader);
            let Some(WidgetData::FontString(status)) =
                &frame(&format!("{root}HealthBarText")).widget_data
            else {
                panic!("status")
            };
            assert_eq!(
                status.text,
                if member.offline {
                    "Offline"
                } else if member.dead {
                    "Dead"
                } else {
                    ""
                }
            );
            let fraction = if member.offline {
                1.0
            } else {
                member.health_fraction
            };
            assert_eq!(
                frame(&format!("{root}HealthBarFill")).width,
                ui_toolkit::frame::Dimension::Fixed(70.0 * fraction)
            );
        }
        assert!(
            registry
                .get_by_name(&format!(
                    "PartyMemberFrame{}",
                    frames.portrait_party.members.len() + 1
                ))
                .is_none()
        );
    }

    #[test]
    fn portrait_party_roster_tracks_join_leader_offline_death_and_leave() {
        let mut group = GroupState::default();
        let viewer = GroupViewer {
            local_name: Some("Bob"),
            target_name: None,
            survivors: false,
        };
        let roster = |members: Vec<GroupMemberSnapshot>| GroupRosterSnapshot {
            is_raid: false,
            ready_count: 0,
            total_count: members.len() as u16,
            members,
            loot_method: shared::loot::LootMode::PersonalLoot,
            loot_threshold: 2,
        };
        group.apply_roster(roster(vec![member("Bob", 8, true), member("Ann", 1, true)]));
        group.apply_member_states(vec![live("Ann", 300, DeathState::Alive, 10.0)]);
        let frames = group_frames_state(&group, &viewer, &|_| 0);
        assert_portrait_roster_drawn(&frames);
        let ann = &frames.portrait_party.members[0];
        assert_eq!(ann.name, "Ann");
        assert_eq!(ann.class_rgb, class_color(1));
        assert_eq!((ann.health_fraction, ann.power_fraction), (0.75, 0.25));
        assert!(ann.leader);
        assert_eq!(ann.power_type, PowerType::Mana);

        let mut ann = member("Ann", 1, true);
        ann.is_leader = false;
        let mut cid = member("Cid", 5, true);
        cid.is_leader = true;
        cid.role = GroupRoleSnapshot::Healer;
        group.apply_roster(roster(vec![
            member("Bob", 8, true),
            ann.clone(),
            cid.clone(),
            member("Dee", 4, true),
        ]));
        group.apply_member_states(vec![
            live("Cid", 200, DeathState::Alive, 12.0),
            live("Dee", 100, DeathState::Alive, 15.0),
        ]);
        let frames = group_frames_state(&group, &viewer, &|_| 0);
        assert_eq!(
            frames
                .portrait_party
                .members
                .iter()
                .map(|v| v.name.as_str())
                .collect::<Vec<_>>(),
            ["Ann", "Cid", "Dee"]
        );
        assert_portrait_roster_drawn(&frames);
        assert!(!frames.portrait_party.members[0].leader);
        assert!(frames.portrait_party.members[1].leader);
        assert_eq!(
            frames.portrait_party.members[1].role,
            GroupRoleSnapshot::Healer
        );

        ann.online = false;
        group.apply_roster(roster(vec![
            member("Bob", 8, true),
            ann,
            cid.clone(),
            member("Dee", 4, true),
        ]));
        group.apply_member_states(vec![live("Cid", 0, DeathState::Dead, 12.0)]);
        let frames = group_frames_state(&group, &viewer, &|_| 0);
        assert_portrait_roster_drawn(&frames);
        assert!(frames.portrait_party.members[0].offline);
        assert_eq!(
            frames.portrait_party.members[0].health_fraction, 0.0,
            "no stale live data"
        );
        assert!(frames.portrait_party.members[1].dead);
        assert_eq!(frames.portrait_party.members[1].health_fraction, 0.0);
        group.apply_roster(roster(vec![member("Bob", 8, true), cid]));
        let frames = group_frames_state(&group, &viewer, &|_| 0);
        assert_portrait_roster_drawn(&frames);
        assert_eq!(frames.portrait_party.members.len(), 1);
        group.apply_roster(roster(vec![]));
        let frames = group_frames_state(&group, &viewer, &|_| 0);
        assert_portrait_roster_drawn(&frames);
        assert!(frames.portrait_party.members.is_empty());
    }

    /// A pending invite opens `PARTY_INVITE`; Accept answers true once, and a server
    /// cancel closes a popup without an answer.
    #[test]
    fn invite_popup_answers_accept_and_closes_on_cancel() {
        let mut group = GroupState {
            pending_invite: Some("Ann".into()),
            ..Default::default()
        };
        let mut popups = PopupStack::default();
        sync_invite_popup(&group, &mut popups);
        let shown = popups.visible();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].spec.text, "Ann invites you to a group.");
        popups.resolve(shown[0].id, PopupOutcome::Accepted);
        assert_eq!(invite_answers(&popups.drain_results()), [true]);
        assert!(invite_answers(&popups.drain_results()).is_empty());

        sync_invite_popup(&group, &mut popups);
        group.pending_invite = None;
        sync_invite_popup(&group, &mut popups);
        assert!(popups.visible().is_empty());
        assert!(invite_answers(&popups.drain_results()).is_empty());

        group.pending_invite = Some("Ann".into());
        sync_invite_popup(&group, &mut popups);
        popups.tick(Duration::from_secs_f32(GROUP_INVITE_TIMEOUT_SECS));
        assert_eq!(
            invite_answers(&popups.drain_results()),
            [false],
            "the timeout declines"
        );
    }
}
