//! Retail `SecureUnitButton` clicks: left-click targets that frame's unit; right-click
//! opens the matching unit menu. TargetFrame, FocusFrame and PetFrame menu actions live here.
//! The original Bevy `rendering/ui/unit_frames.rs` `UnitFrameClick` handled this path.
//! Menus use Retail ordering, section titles and submenus for supported actions. Target
//! marker choices are nested under `Target Marker Icon`; a submenu click keeps the root open.
use game_engine_ui_model::group_state::{GroupMenuEntry, GroupState, group_menu_entries};
use game_engine_ui_model::inworld_unit_frames_component::{
    ACTION_UNIT_MENU_CLEAR_FOCUS, ACTION_UNIT_MENU_LEAVE_INSTANCE,
    ACTION_UNIT_MENU_OPEN_SUBMENU_PREFIX, ACTION_UNIT_MENU_SET_FOCUS, ACTION_UNIT_MENU_TRADE,
    UNIT_MENU_W, UnitFrameMenuState, UnitMenuItem, focus_menu_item, unit_menu_height,
};
use godot::classes::{InputEvent, InputEventMouseButton};
use godot::global::MouseButton;
use godot::prelude::*;
use shared::components::Player;
use shared::protocol::{GroupRoleSnapshot, InstanceLeaveKind};

use crate::GameClient;
use crate::frame_error::{FrameError, SessionError};
use crate::replicated::{UnitFields, is_unit};
use crate::ui::RegistryUi;

/// `UnitPopupRaidTarget<n>ButtonMixin:OnClick` → `SetRaidTargetIcon(unit, n)`.
const ACTION_UNIT_MENU_RAID_TARGET_PREFIX: &str = "unit_menu_raid_target:";
const SUBMENU_TARGET_MARKERS: &str = "target_markers";
const SUBMENU_ROLES: &str = "roles";
/// Retail UnitPopupAchievementButtonMixin opens SetAchievementComparison(unit).
const ACTION_COMPARE_ACHIEVEMENTS: &str = "unit_menu_compare_achievements";
const ACTION_DISMISS_PET: &str = "unit_menu_dismiss_pet";
const ACTION_RIDE_VEHICLE: &str = "unit_menu_ride_vehicle";
const ACTION_DISMISS_HUNTER_PET: &str = "unit_menu_dismiss_hunter_pet";
const DISMISS_PET_SPELL: u32 = 2641;
const HUNTER_CLASS: u8 = 3;
/// `UnitPopupRaidTargetButtonMixin:GetEntries` order with `RAID_TARGET_8..1` and
/// `RAID_TARGET_NONE` (GlobalStrings).
const RAID_TARGET_ENTRIES: [(u8, &str); 9] = [
    (8, "Skull"),
    (7, "Cross"),
    (6, "Square"),
    (5, "Moon"),
    (4, "Triangle"),
    (3, "Diamond"),
    (2, "Circle"),
    (1, "Star"),
    (0, "None"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum UnitMenuContext {
    SelfPlayer,
    PartyMember,
    Player,
    Target,
    Focus,
    Pet,
}

#[derive(Default)]
pub(crate) struct UnitMenu {
    /// The unit the open menu acts on, and its name when it is a player.
    unit: Option<u64>,
    player: Option<String>,
    group_member: bool,
    pub state: UnitFrameMenuState,
}

fn menu_action(name: &str) -> String {
    format!("{ACTION_UNIT_MENU_OPEN_SUBMENU_PREFIX}{name}")
}

fn section_item(key: &str, label: &str) -> UnitMenuItem {
    UnitMenuItem::title(format!("UnitFrameContextMenu{key}"), label)
}

fn group_item(entry: GroupMenuEntry) -> UnitMenuItem {
    group_item_enabled(entry, true)
}

fn group_item_enabled(entry: GroupMenuEntry, enabled: bool) -> UnitMenuItem {
    let mut item = UnitMenuItem::button(
        format!("UnitFrameContextMenu{}", entry.frame_key()),
        entry.label(),
        entry.action(),
    );
    item.enabled = enabled;
    item
}

fn target_marker_item() -> UnitMenuItem {
    UnitMenuItem::submenu(
        "UnitFrameContextMenuRaidTargetIcon",
        "Target Marker Icon",
        menu_action(SUBMENU_TARGET_MARKERS),
        raid_target_items(),
    )
}

/// The target marker choices, in Retail's submenu order.
pub(crate) fn raid_target_items() -> Vec<UnitMenuItem> {
    RAID_TARGET_ENTRIES
        .iter()
        .map(|&(index, label)| {
            let mut item = UnitMenuItem::button(
                format!("UnitFrameContextMenuRaidTarget{index}"),
                label,
                format!("{ACTION_UNIT_MENU_RAID_TARGET_PREFIX}{index}"),
            );
            // Keep zero so the None row retains Retail's empty 16px icon slot.
            item.icon_index = Some(index);
            item
        })
        .collect()
}

fn role_submenu(entries: &[GroupMenuEntry]) -> Option<UnitMenuItem> {
    let children: Vec<UnitMenuItem> = entries
        .iter()
        .filter_map(|&entry| {
            let GroupMenuEntry::SetRole(role) = entry else {
                return None;
            };
            let label = match role {
                GroupRoleSnapshot::Tank => "Tank",
                GroupRoleSnapshot::Healer => "Healer",
                GroupRoleSnapshot::Damage => "Damage",
                GroupRoleSnapshot::None => "No Role",
            };
            Some(UnitMenuItem::button(
                format!("UnitFrameContextMenu{}", entry.frame_key()),
                label,
                entry.action(),
            ))
        })
        .collect();
    (!children.is_empty()).then(|| {
        UnitMenuItem::submenu(
            "UnitFrameContextMenuSetRole",
            "Set Role",
            menu_action(SUBMENU_ROLES),
            children,
        )
    })
}

fn unit_target_items(has_unit: bool, from_focus_frame: bool) -> Vec<UnitMenuItem> {
    if !has_unit {
        return Vec::new();
    }
    vec![target_marker_item(), focus_menu_item(from_focus_frame)]
}

fn self_instance_items(
    entries: &[GroupMenuEntry],
    leave_kind: Option<InstanceLeaveKind>,
) -> Vec<UnitMenuItem> {
    let mut items = vec![section_item("InstanceOptions", "Instance Options")];
    if leave_kind.is_none() {
        items.extend(
            entries
                .iter()
                .copied()
                .filter(|entry| {
                    matches!(
                        entry,
                        GroupMenuEntry::ConvertToRaid | GroupMenuEntry::ConvertToParty
                    )
                })
                .map(group_item),
        );
    }
    items.extend([
        UnitMenuItem::submenu(
            "UnitFrameContextMenuDungeonDifficulty",
            "Dungeon Difficulty",
            "unit_menu_dungeon_open",
            Vec::new(),
        ),
        UnitMenuItem::submenu(
            "UnitFrameContextMenuRaidDifficulty",
            "Raid Difficulty",
            "unit_menu_raid_open",
            Vec::new(),
        ),
    ]);
    items
}

fn instance_leave_item(kind: InstanceLeaveKind) -> UnitMenuItem {
    let label = match kind {
        InstanceLeaveKind::LfgDungeon => "Leave Instance Group",
        InstanceLeaveKind::Delve => "Leave Delve",
    };
    UnitMenuItem::button(
        "UnitFrameContextMenuLeaveInstance",
        label,
        ACTION_UNIT_MENU_LEAVE_INSTANCE,
    )
}

fn self_leave_item(
    group: &GroupState,
    entries: &[GroupMenuEntry],
    leave_kind: Option<InstanceLeaveKind>,
) -> Option<UnitMenuItem> {
    if !group.in_group() {
        return None;
    }
    if let Some(kind) = leave_kind {
        return Some(instance_leave_item(kind));
    }
    entries
        .iter()
        .find(|&&entry| entry == GroupMenuEntry::Leave)
        .copied()
        .map(group_item)
}

fn self_other_items(
    group: &GroupState,
    entries: &[GroupMenuEntry],
    leave_kind: Option<InstanceLeaveKind>,
) -> Vec<UnitMenuItem> {
    let role = if leave_kind.is_none() {
        role_submenu(entries)
    } else {
        None
    };
    let leave = self_leave_item(group, entries, leave_kind);
    if role.is_none() && leave.is_none() {
        return Vec::new();
    }
    let mut items = vec![section_item("OtherOptions", "Other Options")];
    items.extend(role);
    items.extend(leave);
    items
}

fn self_menu_items(
    group: &GroupState,
    local: &str,
    has_unit: bool,
    leave_kind: Option<InstanceLeaveKind>,
) -> Vec<UnitMenuItem> {
    let entries = group_menu_entries(group, local, local);
    let mut items = unit_target_items(has_unit, false);
    items.extend(self_instance_items(&entries, leave_kind));
    items.extend(self_other_items(group, &entries, leave_kind));
    items
}

fn party_interact_items(
    group: &GroupState,
    unit: &str,
    has_unit: bool,
    extra: Vec<UnitMenuItem>,
) -> Vec<UnitMenuItem> {
    let can_interact = group.member(unit).is_some_and(|member| member.online);
    let mut items = Vec::new();
    if has_unit {
        let mut compare = UnitMenuItem::button(
            "UnitFrameContextMenuCompareAchievements",
            "Compare Achievements",
            ACTION_COMPARE_ACHIEVEMENTS,
        );
        compare.enabled = can_interact;
        items.push(compare);
    }
    let mut trade =
        UnitMenuItem::button("UnitFrameContextMenuTrade", "Trade", ACTION_UNIT_MENU_TRADE);
    trade.enabled = can_interact;
    items.push(trade);
    items.extend(extra);
    items
}

fn party_other_items(
    entries: &[GroupMenuEntry],
    leave_kind: Option<InstanceLeaveKind>,
) -> Vec<UnitMenuItem> {
    let role = if leave_kind.is_none() {
        role_submenu(entries)
    } else {
        None
    };
    let uninvite = entries
        .iter()
        .find(|&&entry| entry == GroupMenuEntry::Uninvite)
        .copied();
    if role.is_none() && uninvite.is_none() {
        return Vec::new();
    }
    let mut items = vec![section_item("OtherOptions", "Other Options")];
    if let Some(role) = role {
        items.push(role);
    }
    if let Some(uninvite) = uninvite {
        items.push(group_item(uninvite));
    }
    items
}

fn party_menu_items(
    group: &GroupState,
    local: &str,
    unit: &str,
    has_unit: bool,
    leave_kind: Option<InstanceLeaveKind>,
    extra: Vec<UnitMenuItem>,
) -> Vec<UnitMenuItem> {
    let entries = group_menu_entries(group, local, unit);
    let can_interact = group.member(unit).is_some_and(|member| member.online);
    let mut items = unit_target_items(has_unit, false);
    items.push(section_item("Interact", "Interact"));
    items.extend(
        entries
            .iter()
            .copied()
            .filter(|entry| *entry == GroupMenuEntry::Promote)
            .map(|entry| group_item_enabled(entry, can_interact)),
    );
    items.extend(party_interact_items(group, unit, has_unit, extra));
    items.extend(party_other_items(&entries, leave_kind));
    items
}

fn player_interact_items(
    entries: &[GroupMenuEntry],
    extra: Vec<UnitMenuItem>,
) -> Vec<UnitMenuItem> {
    let mut items = vec![section_item("Interact", "Interact")];
    if let Some(invite) = entries
        .iter()
        .find(|&&entry| entry == GroupMenuEntry::Invite)
        .copied()
    {
        items.push(group_item(invite));
    }
    items.extend([
        UnitMenuItem::button(
            "UnitFrameContextMenuCompareAchievements",
            "Compare Achievements",
            ACTION_COMPARE_ACHIEVEMENTS,
        ),
        UnitMenuItem::button("UnitFrameContextMenuTrade", "Trade", ACTION_UNIT_MENU_TRADE),
    ]);
    items.extend(extra);
    items
}

fn player_menu_items(
    group: &GroupState,
    local: &str,
    unit: &str,
    extra: Vec<UnitMenuItem>,
) -> Vec<UnitMenuItem> {
    let entries = group_menu_entries(group, local, unit);
    let mut items = unit_target_items(true, false);
    items.extend(player_interact_items(&entries, extra));
    items
}

fn menu_items(
    context: UnitMenuContext,
    group: &GroupState,
    local: &str,
    unit: Option<&str>,
    has_unit: bool,
    leave_kind: Option<InstanceLeaveKind>,
    extra: Vec<UnitMenuItem>,
) -> Vec<UnitMenuItem> {
    match context {
        UnitMenuContext::SelfPlayer => self_menu_items(group, local, has_unit, leave_kind),
        UnitMenuContext::PartyMember => unit.map_or_else(
            || unit_target_items(has_unit, false),
            |unit| party_menu_items(group, local, unit, has_unit, leave_kind, extra),
        ),
        UnitMenuContext::Player => unit.map_or_else(
            || unit_target_items(has_unit, false),
            |unit| player_menu_items(group, local, unit, extra),
        ),
        UnitMenuContext::Target => unit_target_items(has_unit, false),
        UnitMenuContext::Focus => unit_target_items(has_unit, true),
        UnitMenuContext::Pet => {
            let mut items = unit_target_items(has_unit, false);
            if !extra.is_empty() {
                items.push(section_item("Interact", "Interact"));
                items.extend(extra);
            }
            items
        }
    }
}

fn ride_item() -> UnitMenuItem {
    UnitMenuItem::button("UnitFrameContextMenuRide", "Ride", ACTION_RIDE_VEHICLE)
}

/// The focus after a focus entry's click on `unit`'s menu
/// (`UnitPopupSetFocusButtonMixin:OnClick` → `FocusUnit(unit)`,
/// `UnitPopupClearFocusButtonMixin:OnClick` → `ClearFocus()`).
fn focus_after(action: &str, unit: u64, focus: Option<u64>) -> Option<u64> {
    match action {
        ACTION_UNIT_MENU_SET_FOCUS => Some(unit),
        ACTION_UNIT_MENU_CLEAR_FOCUS => None,
        _ => focus,
    }
}

/// Retail UnitPopupSharedButtonMixins.lua:1037-1056: PET_DISMISS calls
/// PetDismiss for summoned pets, but casts learned 2641 for hunter pets.
fn pet_menu_items(hunter: bool, knows_dismiss: bool) -> Vec<UnitMenuItem> {
    if hunter && !knows_dismiss {
        return Vec::new();
    }
    let action = if hunter {
        ACTION_DISMISS_HUNTER_PET
    } else {
        ACTION_DISMISS_PET
    };
    vec![UnitMenuItem::button(
        "UnitFrameContextMenuDismissPet",
        "Dismiss Pet",
        action,
    )]
}

fn dismiss_pet_action(
    action: &str,
    unit: u64,
    pet: Option<u64>,
) -> Option<shared::protocol::PetAction> {
    if action != ACTION_DISMISS_PET || Some(unit) != pet {
        return None;
    }
    Some(shared::protocol::PetAction {
        pet: unit,
        action: shared::protocol::pet_action_button(
            shared::protocol::COMMAND_ABANDON,
            shared::protocol::ACT_COMMAND,
        ),
        target: None,
        position: None,
    })
}

fn inside([x, y, w, h]: [f32; 4], point: Vector2) -> bool {
    point.x >= x && point.x <= x + w && point.y >= y && point.y <= y + h
}

#[derive(Clone, Copy)]
struct UnitFrameClickTarget {
    rect: [f32; 4],
    unit: u64,
    from_focus_frame: bool,
}

fn clicked_unit_frame(point: Vector2, targets: &[UnitFrameClickTarget]) -> Option<(u64, bool)> {
    targets
        .iter()
        .find(|target| inside(target.rect, point))
        .map(|target| (target.unit, target.from_focus_frame))
}

fn apply_unit_frame_click(clicked_unit: Option<(u64, bool)>, selected: &mut Option<u64>) -> bool {
    let Some((unit, _)) = clicked_unit else {
        return false;
    };
    *selected = Some(unit);
    true
}

fn visible_frame_rect(ui: &RegistryUi, name: &str) -> Option<[f32; 4]> {
    let frame = ui.frame_control(name)?;
    if !frame.is_visible_in_tree() {
        return None;
    }
    ui.frame_rect(name).map(|(rect, _)| rect)
}

fn group_member_at<'a>(
    frames: &'a game_engine_ui_model::group_frames_component::GroupFramesState,
    compact: bool,
    point: Vector2,
    rect: impl Fn(&str) -> Option<[f32; 4]>,
) -> Option<&'a str> {
    let hit = |frame: String, name: &'a str| {
        rect(&frame)
            .filter(|bounds| inside(*bounds, point))
            .map(|_| name)
    };
    if frames.raid.iter().any(|group| !group.is_empty()) {
        return frames.raid.iter().enumerate().find_map(|(group, members)| {
            members.iter().enumerate().find_map(|(index, member)| {
                hit(
                    format!("CompactRaidGroup{}Member{}", group + 1, index + 1),
                    &member.name,
                )
            })
        });
    }
    if compact {
        return frames.party.iter().enumerate().find_map(|(index, member)| {
            hit(
                format!("CompactPartyFrameMember{}", index + 1),
                &member.name,
            )
        });
    }
    frames
        .portrait_party
        .members
        .iter()
        .enumerate()
        .find_map(|(index, member)| hit(format!("PartyMemberFrame{}", index + 1), &member.name))
}

fn group_member_target_at<'a>(
    frames: &'a game_engine_ui_model::group_frames_component::GroupFramesState,
    compact: bool,
    point: Vector2,
    rect: impl Fn(&str) -> Option<[f32; 4]>,
    unit_for_name: impl FnOnce(&str) -> Option<u64>,
) -> Option<u64> {
    let member = group_member_at(frames, compact, point, rect)?;
    unit_for_name(member)
}

impl GameClient {
    /// Unit-frame left clicks select their unit. Right clicks open the unit menu; clicks
    /// outside an open menu close it and continue through normal input dispatch.
    pub(super) fn unit_menu_pointer(&mut self, event: &Gd<InputEvent>) -> bool {
        let Ok(button) = event.clone().try_cast::<InputEventMouseButton>() else {
            return false;
        };
        if !button.is_pressed() || self.game_menu_ui.is_some() {
            return false;
        }
        let point = button.get_position();
        let mouse_button = button.get_button_index();
        // This handler runs before native GUI picking. The topmost cargo LootFrame,
        // not the covered unit-frame rectangle, owns the press.
        if matches!(mouse_button, MouseButton::LEFT | MouseButton::RIGHT)
            && self.vehicle_cargo_owns_point(point)
        {
            return false;
        }
        match mouse_button {
            MouseButton::RIGHT => {
                let opened = self.open_unit_menu(point);
                if opened {
                    self.mark_unit_frame_click_handled();
                }
                opened
            }
            MouseButton::LEFT if self.pointer_over_unit_menu() => false,
            MouseButton::LEFT => {
                self.unit_menu = UnitMenu::default();
                let mut selected = self.targeting_target();
                let clicked_unit = self.unit_frame_click_target(point);
                if !apply_unit_frame_click(clicked_unit, &mut selected) {
                    return false;
                }
                self.set_target(selected);
                self.mark_unit_frame_click_handled();
                true
            }
            _ => false,
        }
    }

    fn open_unit_menu(&mut self, point: Vector2) -> bool {
        self.unit_menu = UnitMenu::default();
        if self.open_group_member_menu(point) {
            return true;
        }
        let Some((unit, from_focus_frame)) = self.unit_frame_click_target(point) else {
            return false;
        };
        self.open_unit_frame_menu(point, unit, from_focus_frame)
    }

    fn open_unit_frame_menu(&mut self, point: Vector2, unit: u64, from_focus_frame: bool) -> bool {
        let Some(local) = self.account.session.selected_character_name.clone() else {
            return false;
        };
        let Some(name) = self.replica.unit(unit).and_then(|unit| unit.name()) else {
            return false;
        };
        let player = self.target_player_name(unit);
        let context = self.unit_menu_context(unit, from_focus_frame, player.as_deref());
        let items = menu_items(
            context,
            &self.account.group,
            &local,
            player.as_deref(),
            true,
            self.instance_leave_kind(),
            self.unit_menu_extra_items(context, player.as_deref()),
        );
        self.unit_menu = UnitMenu {
            state: self.unit_menu_state(name.to_owned(), items, point),
            unit: Some(unit),
            player,
            group_member: false,
        };
        true
    }

    fn unit_menu_context(
        &self,
        unit: u64,
        from_focus_frame: bool,
        player: Option<&str>,
    ) -> UnitMenuContext {
        if from_focus_frame {
            UnitMenuContext::Focus
        } else if Some(unit) == self.world.local_player_id() {
            UnitMenuContext::SelfPlayer
        } else if Some(unit) == self.local_pet_id() {
            UnitMenuContext::Pet
        } else if player.is_some_and(|name| self.account.group.member(name).is_some()) {
            UnitMenuContext::PartyMember
        } else if player.is_some() {
            UnitMenuContext::Player
        } else {
            UnitMenuContext::Target
        }
    }

    fn instance_leave_kind(&self) -> Option<InstanceLeaveKind> {
        self.account
            .world_server_info
            .and_then(|info| info.leave_kind)
    }

    fn unit_menu_extra_items(
        &self,
        context: UnitMenuContext,
        player: Option<&str>,
    ) -> Vec<UnitMenuItem> {
        if context == UnitMenuContext::Pet {
            let hunter = self
                .world
                .local_player_id()
                .and_then(|id| self.replica.unit(id))
                .and_then(|unit| unit.get::<Player>())
                .is_some_and(|player| player.class == HUNTER_CLASS);
            let knows_dismiss = self.account.spells.known().contains(&DISMISS_PET_SPELL);
            return pet_menu_items(hunter, knows_dismiss);
        }
        if matches!(
            context,
            UnitMenuContext::Player | UnitMenuContext::PartyMember
        ) && player.is_some_and(|name| self.ride_mount_id(name).is_some())
        {
            return vec![ride_item()];
        }
        Vec::new()
    }

    fn group_member_menu_target(&self, point: Vector2) -> Option<(String, Option<u64>)> {
        let ui = self.group_frames.frame_ui()?.clone();
        let frames = self.group_frames_view();
        let compact = game_engine_ui_model::hud_layout::active_layout_settings()
            .use_raid_style_party_frames
            .unwrap_or(true);
        let host = ui.bind();
        let member = group_member_at(&frames, compact, point, |name| {
            visible_frame_rect(&host, name)
        })?;
        Some((member.to_owned(), self.group_member_unit(member)))
    }

    fn open_group_member_menu(&mut self, point: Vector2) -> bool {
        let Some((member, unit)) = self.group_member_menu_target(point) else {
            return false;
        };
        let Some(local) = self.account.session.selected_character_name.clone() else {
            return false;
        };
        let is_self = member.eq_ignore_ascii_case(&local);
        let context = if is_self {
            UnitMenuContext::SelfPlayer
        } else {
            UnitMenuContext::PartyMember
        };
        let items = menu_items(
            context,
            &self.account.group,
            &local,
            Some(&member),
            unit.is_some(),
            self.instance_leave_kind(),
            self.unit_menu_extra_items(context, Some(&member)),
        );
        self.unit_menu = UnitMenu {
            state: self.unit_menu_state(member.clone(), items, point),
            unit,
            player: Some(member),
            group_member: true,
        };
        true
    }

    /// Group menus depend on roster membership, not replicated unit visibility.
    /// Other menus close once their unit is neither target, focus nor the local pet.
    fn unit_frame_click_target(&self, point: Vector2) -> Option<(u64, bool)> {
        if let Some(unit) = self.group_frame_unit_at(point) {
            return Some((unit, false));
        }
        let ui = self.targeting.frame_ui()?.clone();
        let targets = self.unit_frame_click_targets(&ui.bind());
        clicked_unit_frame(point, &targets)
    }

    fn group_frame_unit_at(&self, point: Vector2) -> Option<u64> {
        let ui = self.group_frames.frame_ui()?.clone();
        let frames = self.group_frames_view();
        let compact = game_engine_ui_model::hud_layout::active_layout_settings()
            .use_raid_style_party_frames
            .unwrap_or(true);
        let host = ui.bind();
        group_member_target_at(
            &frames,
            compact,
            point,
            |name| visible_frame_rect(&host, name),
            |name| self.group_member_unit(name),
        )
    }

    fn unit_frame_click_targets(&self, ui: &RegistryUi) -> Vec<UnitFrameClickTarget> {
        let target = self
            .targeting_target()
            .filter(|id| self.replica.unit(*id).is_some_and(is_unit));
        let target_of_target = target
            .and_then(|id| self.replica.unit(id)?.unit_target())
            .filter(|id| self.replica.unit(*id).is_some_and(is_unit));
        let focus = self
            .targeting
            .focus
            .filter(|id| self.replica.unit(*id).is_some_and(is_unit));
        let player = self
            .world
            .local_player_id()
            .filter(|id| self.replica.unit(*id).is_some_and(is_unit));
        let pet = self.local_pet_id();
        [
            ("PetFrame", pet, false),
            ("TargetOfTargetFrame", target_of_target, false),
            ("FocusFrame", focus, true),
            ("TargetFrame", target, false),
            ("PlayerFrame", player, false),
        ]
        .into_iter()
        .filter_map(|(name, unit, from_focus_frame)| {
            let unit = unit?;
            let rect = visible_frame_rect(ui, name)?;
            Some(UnitFrameClickTarget {
                rect,
                unit,
                from_focus_frame,
            })
        })
        .collect()
    }

    fn mark_unit_frame_click_handled(&mut self) {
        if let Some(mut viewport) = self.base().get_viewport() {
            viewport.set_input_as_handled();
        }
    }

    pub(super) fn close_unit_menu_without_unit(&mut self) {
        if self.unit_menu.group_member {
            let in_group = self
                .unit_menu
                .player
                .as_deref()
                .is_some_and(|name| self.account.group.member(name).is_some());
            if !in_group {
                self.unit_menu = UnitMenu::default();
            }
            return;
        }
        let Some(unit) = self.unit_menu.unit else {
            return;
        };
        let still_available = [
            self.targeting_target(),
            self.targeting.focus,
            self.local_pet_id(),
            self.world.local_player_id(),
        ]
        .contains(&Some(unit));
        if !still_available {
            self.unit_menu = UnitMenu::default();
        }
    }

    fn ride_mount_id(&self, name: &str) -> Option<u64> {
        let local_id = self.world.local_player_id()?;
        let local = self.replica.unit(local_id)?;
        if local.has::<shared::components::VehiclePassenger>()
            || local.has::<shared::components::Mounted>()
        {
            return None;
        }
        if !self
            .account
            .group
            .members
            .iter()
            .any(|member| member.name.eq_ignore_ascii_case(name))
        {
            return None;
        }
        self.replica
            .units()
            .find(|unit| {
                unit.server_id != local_id
                    && unit
                        .get::<Player>()
                        .is_some_and(|player| player.name.eq_ignore_ascii_case(name))
                    && unit
                        .get::<shared::components::Mounted>()
                        .is_some_and(|mount| mount.vehicle_id != 0)
            })
            .map(|unit| unit.server_id)
    }

    fn target_player_name(&self, unit: u64) -> Option<String> {
        self.replica
            .unit(unit)
            .and_then(|unit| unit.get::<Player>())
            .map(|player| player.name.clone())
    }

    /// The menu at the pointer, kept on screen (Bevy `UnitFrameClick::menu_for`).
    fn open_difficulty_submenu(&mut self, raid: bool) {
        use game_engine_ui_model::inworld_unit_frames_component::{
            DifficultyMenuEntry, DifficultyMenuState,
        };
        if !self.unit_menu.state.visible {
            return;
        }
        let local = self
            .account
            .session
            .selected_character_name
            .as_deref()
            .unwrap_or("");
        let leader = !self.account.group.in_group() || self.account.group.is_leader(local);
        let outside = self.world_map_id.is_some_and(|id| {
            self.raid_info
                .catalog
                .loaded()
                .and_then(|c| c.as_ref().ok())
                .is_some_and(|c| !c.is_instance(id))
        });
        let enabled = leader && outside;
        let selected = self.account.raid_difficulty;
        let normalized = selected.map(|s| match s.legacy_difficulty_id {
            5 => 3,
            6 => 4,
            id => id,
        });
        let ids: &[(u32, &str)] = if raid {
            &[
                (14, "Normal"),
                (15, "Heroic"),
                (16, "Mythic"),
                (3, "10 Player"),
                (4, "25 Player"),
            ]
        } else {
            &[(1, "Normal"), (2, "Heroic"), (23, "Mythic")]
        };
        let entries = ids
            .iter()
            .map(|&(id, label)| DifficultyMenuEntry {
                difficulty_id: id,
                label: label.into(),
                checked: if raid {
                    if id <= 4 {
                        normalized == Some(id)
                    } else {
                        selected.is_some_and(|s| s.difficulty_id == id)
                    }
                } else {
                    self.account.dungeon_difficulty == Some(id)
                },
                enabled: enabled
                    && if raid {
                        selected.is_some()
                            && (id > 4 || selected.is_some_and(|s| s.difficulty_id != 16))
                    } else {
                        self.account.dungeon_difficulty.is_some()
                    },
            })
            .collect();
        let menu = DifficultyMenuState {
            x: self.unit_menu.state.x + UNIT_MENU_W,
            y: self.unit_menu.state.y,
            entries,
        };
        self.unit_menu.state.open_submenu = None;
        self.unit_menu.state.difficulty_menu = None;
        self.unit_menu.state.raid_difficulty_menu = None;
        if raid {
            self.unit_menu.state.raid_difficulty_menu = Some(menu)
        } else {
            self.unit_menu.state.difficulty_menu = Some(menu)
        }
    }

    fn unit_menu_state(
        &self,
        title: String,
        items: Vec<UnitMenuItem>,
        point: Vector2,
    ) -> UnitFrameMenuState {
        let scale = self.effective_ui_scale();
        let viewport = self
            .base()
            .get_viewport()
            .map(|viewport| viewport.get_visible_rect().size / scale)
            .unwrap_or_default();
        let max_x = (viewport.x - UNIT_MENU_W).max(0.0);
        let max_y = (viewport.y - unit_menu_height(&title, &items)).max(0.0);
        UnitFrameMenuState {
            visible: true,
            title,
            x: (point.x / scale).clamp(0.0, max_x),
            y: (point.y / scale).clamp(0.0, max_y),
            items,
            open_submenu: None,
            difficulty_menu: None,
            raid_difficulty_menu: None,
        }
    }

    /// Whether the pointer is over the open menu (its frame or any entry).
    fn pointer_over_unit_menu(&self) -> bool {
        if !self.unit_menu.state.visible {
            return false;
        }
        let mut node = self
            .base()
            .get_viewport()
            .and_then(|viewport| viewport.gui_get_hovered_control())
            .map(|control| control.upcast::<Node>());
        while let Some(current) = node {
            if current
                .get_name()
                .to_string()
                .starts_with("UnitFrameContextMenu")
                || current
                    .get_name()
                    .to_string()
                    .starts_with("UnitFrameRaidDifficultyMenu")
                || current
                    .get_name()
                    .to_string()
                    .starts_with("UnitFrameDifficultyMenu")
            {
                return true;
            }
            node = current.get_parent();
        }
        false
    }

    /// The menu's button clicks; submenu actions update the open state, selections close it.
    pub(super) fn poll_unit_menu_actions(&mut self) -> Result<(), FrameError> {
        let Some(mut ui) = self.targeting.frame_ui().cloned() else {
            return Ok(());
        };
        let error = ui.bind_mut().sync_input();
        if !error.is_empty() {
            return Err(error.to_string().into());
        }
        loop {
            let action = ui.bind_mut().pop_action().to_string();
            if action.is_empty() {
                return Ok(());
            }
            self.run_unit_menu_action(&action)?;
        }
    }

    fn run_unit_menu_action(&mut self, action: &str) -> Result<(), FrameError> {
        if self.open_unit_menu_submenu(action) || self.open_difficulty_menu(action) {
            return Ok(());
        }
        if self.run_difficulty_menu_action(action)? {
            return Ok(());
        }
        let menu = std::mem::take(&mut self.unit_menu);
        if !menu.state.visible || self.run_unit_menu_target_action(&menu, action)? {
            return Ok(());
        }
        let Some(player) = menu.player else {
            return Ok(());
        };
        self.run_unit_menu_player_action(action, player)
    }

    fn open_unit_menu_submenu(&mut self, action: &str) -> bool {
        let Some(key) = action.strip_prefix(ACTION_UNIT_MENU_OPEN_SUBMENU_PREFIX) else {
            return false;
        };
        if self
            .unit_menu
            .state
            .items
            .iter()
            .any(|item| item.action == action)
        {
            self.unit_menu.state.open_submenu = Some(key.to_owned());
            self.unit_menu.state.difficulty_menu = None;
            self.unit_menu.state.raid_difficulty_menu = None;
        }
        true
    }

    fn open_difficulty_menu(&mut self, action: &str) -> bool {
        let Some(raid) = (match action {
            "unit_menu_raid_open" => Some(true),
            "unit_menu_dungeon_open" => Some(false),
            _ => None,
        }) else {
            return false;
        };
        self.open_difficulty_submenu(raid);
        true
    }

    fn run_difficulty_menu_action(&mut self, action: &str) -> Result<bool, SessionError> {
        if let Some(id) = action.strip_prefix("unit_menu_raid_difficulty:") {
            self.send_raid_difficulty_selection(id)?;
            return Ok(true);
        }
        if let Some(id) = action.strip_prefix("unit_menu_dungeon_difficulty:") {
            self.send_dungeon_difficulty_selection(id)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn send_raid_difficulty_selection(&mut self, id: &str) -> Result<(), SessionError> {
        let id: u32 = id
            .parse()
            .map_err(|error| SessionError(format!("Raid difficulty: {error}")))?;
        let enabled = self
            .unit_menu
            .state
            .raid_difficulty_menu
            .as_ref()
            .is_some_and(|menu| {
                menu.entries
                    .iter()
                    .any(|entry| entry.difficulty_id == id && entry.enabled)
            });
        if !enabled {
            return Ok(());
        }
        let selection = self
            .account
            .raid_difficulty
            .ok_or_else(|| SessionError("Raid selection unavailable".into()))?;
        for request in game_engine_ui_model::raid_info::raid_selection_requests(
            selection,
            id,
            id == 3 || id == 4,
        ) {
            self.account
                .send_raid_difficulty(request.difficulty_id, request.legacy)?;
        }
        self.unit_menu = UnitMenu::default();
        Ok(())
    }

    fn send_dungeon_difficulty_selection(&mut self, id: &str) -> Result<(), SessionError> {
        let id: u32 = id
            .parse()
            .map_err(|error| SessionError(format!("Dungeon difficulty: {error}")))?;
        let enabled = self
            .unit_menu
            .state
            .difficulty_menu
            .as_ref()
            .is_some_and(|menu| {
                menu.entries
                    .iter()
                    .any(|entry| entry.difficulty_id == id && entry.enabled)
            });
        if enabled {
            self.account.send_set_dungeon_difficulty(id)?;
            self.unit_menu = UnitMenu::default();
        }
        Ok(())
    }

    fn run_unit_menu_target_action(
        &mut self,
        menu: &UnitMenu,
        action: &str,
    ) -> Result<bool, FrameError> {
        if action == ACTION_UNIT_MENU_LEAVE_INSTANCE {
            self.account.send_leave_instance()?;
            return Ok(true);
        }
        if action == ACTION_COMPARE_ACHIEVEMENTS {
            self.send_achievement_comparison(menu)?;
            return Ok(true);
        }
        if self.run_unit_menu_pet_action(menu, action)? {
            return Ok(true);
        }
        if let Some(index) = action.strip_prefix(ACTION_UNIT_MENU_RAID_TARGET_PREFIX) {
            self.send_raid_target_action(menu, action, index)?;
            return Ok(true);
        }
        if let (ACTION_UNIT_MENU_SET_FOCUS | ACTION_UNIT_MENU_CLEAR_FOCUS, Some(unit)) =
            (action, menu.unit)
        {
            self.targeting.focus = focus_after(action, unit, self.targeting.focus);
            return Ok(true);
        }
        Ok(false)
    }

    fn send_achievement_comparison(&mut self, menu: &UnitMenu) -> Result<(), SessionError> {
        let target = menu
            .unit
            .ok_or_else(|| SessionError("No comparison target selected".into()))?;
        let requests = self
            .account
            .achievements
            .action(&format!("achievement:compare:{target}"));
        for request in requests {
            self.account.send_achievement_request(request)?;
        }
        Ok(())
    }

    fn run_unit_menu_pet_action(
        &mut self,
        menu: &UnitMenu,
        action: &str,
    ) -> Result<bool, FrameError> {
        let Some(unit) = menu.unit else {
            return Ok(false);
        };
        let pet = self.local_pet_id();
        if let Some(message) = dismiss_pet_action(action, unit, pet) {
            self.send_pet_action(message)?;
            return Ok(true);
        }
        if action == ACTION_DISMISS_HUNTER_PET && Some(unit) == pet {
            self.cast_spell(DISMISS_PET_SPELL)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn send_raid_target_action(
        &mut self,
        menu: &UnitMenu,
        action: &str,
        index: &str,
    ) -> Result<(), FrameError> {
        let index: u8 = index
            .parse()
            .map_err(|error| SessionError(format!("Raid target entry {action}: {error}")))?;
        if let Some(unit) = menu.unit {
            self.set_raid_icon(unit, index)?;
        }
        Ok(())
    }

    fn run_unit_menu_player_action(
        &mut self,
        action: &str,
        player: String,
    ) -> Result<(), FrameError> {
        match action {
            ACTION_RIDE_VEHICLE => match self.ride_mount_id(&player) {
                Some(driver) => Ok(self.account.send_board_vehicle(driver)?),
                None => Err(SessionError("Passenger mount is no longer available".into()).into()),
            },
            ACTION_UNIT_MENU_TRADE => Ok(self.initiate_trade(player)?),
            action => match GroupMenuEntry::from_action(action) {
                Some(entry) => Ok(self.account.send_group(entry.command(&player))?),
                None => {
                    Err(SessionError(format!("Unit menu action not converted: {action}")).into())
                }
            },
        }
    }
}

#[godot_api(secondary)]
impl GameClient {
    #[func]
    fn ride_player_mount(&self, name: GString) -> GString {
        match self.ride_mount_id(&name.to_string()) {
            Some(driver) => self
                .account
                .send_board_vehicle(driver)
                .err()
                .map_or_else(GString::new, |error| {
                    GString::from(error.to_string().as_str())
                }),
            None => GString::from("Party member has no available passenger mount"),
        }
    }

    #[func]
    fn leave_vehicle(&self) -> GString {
        self.account
            .send_exit_vehicle()
            .err()
            .map_or_else(GString::new, |error| {
                GString::from(error.to_string().as_str())
            })
    }

    #[func]
    fn vehicle_state(&self) -> VarDictionary {
        let mut state = VarDictionary::new();
        let Some(unit) = self
            .world
            .local_player_id()
            .and_then(|id| self.replica.unit(id))
        else {
            return state;
        };
        state.set("entity", unit.server_id as i64);
        if let Some(mount) = unit.get::<shared::components::Mounted>() {
            state.set("vehicle_id", mount.vehicle_id);
            state.set("display_id", mount.mount_display_id);
            state.set("passengers", mount.seats.iter().flatten().count() as i64);
        }
        if let Some(passenger) = unit.get::<shared::components::VehiclePassenger>() {
            state.set("driver", passenger.driver as i64);
            state.set("seat_index", passenger.seat_index as i64);
            state.set("seat_id", passenger.seat_id);
        }
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_engine_ui_model::menu_primitives::MenuElementKind;
    use shared::loot::LootMode;
    use shared::protocol::{GroupMemberSnapshot, GroupRosterSnapshot};

    const HOGGER: u64 = 42;
    const WOLF: u64 = 77;

    fn labels(items: &[UnitMenuItem]) -> Vec<&str> {
        items.iter().map(|item| item.label.as_str()).collect()
    }

    fn party() -> GroupState {
        let mut group = GroupState::default();
        group.apply_roster(GroupRosterSnapshot {
            is_raid: false,
            ready_count: 0,
            total_count: 2,
            members: [("Ann", true), ("Bob", false)]
                .into_iter()
                .enumerate()
                .map(|(index, (name, leader))| GroupMemberSnapshot {
                    character_id: index as u64 + 1,
                    name: name.into(),
                    role: GroupRoleSnapshot::None,
                    is_leader: leader,
                    online: true,
                    subgroup: 1,
                    class: 2,
                    level: 80,
                    entity: Some(index as u64 + 1),
                    portrait: Default::default(),
                })
                .collect(),
            loot_method: LootMode::PersonalLoot,
            loot_threshold: 2,
        });
        group
    }

    fn items(
        context: UnitMenuContext,
        unit: Option<&str>,
        leave: Option<InstanceLeaveKind>,
    ) -> Vec<UnitMenuItem> {
        menu_items(context, &party(), "Ann", unit, true, leave, Vec::new())
    }

    #[test]
    fn pet_dismiss_menu_entry_sends_command_three_only_for_own_pet() {
        let items = menu_items(
            UnitMenuContext::Pet,
            &GroupState::default(),
            "Ann",
            None,
            true,
            None,
            pet_menu_items(false, false),
        );
        let entry = items
            .iter()
            .find(|item| item.label == "Dismiss Pet")
            .expect("PET_DISMISS on the pet menu");
        let message = dismiss_pet_action(&entry.action, WOLF, Some(WOLF)).unwrap();
        assert_eq!(message.pet, WOLF);
        assert_eq!(
            shared::protocol::pet_action_button_action(message.action),
            3
        );
        assert_eq!(
            shared::protocol::pet_action_button_type(message.action),
            shared::protocol::ACT_COMMAND
        );
        assert_eq!(message.target, None);
        assert_eq!(message.position, None);
        assert!(dismiss_pet_action(&entry.action, HOGGER, Some(WOLF)).is_none());
        assert!(dismiss_pet_action(&entry.action, WOLF, None).is_none());
        assert!(dismiss_pet_action("not_a_pet_action", WOLF, Some(WOLF)).is_none());
    }

    #[test]
    fn hunter_pet_dismiss_requires_the_learned_spell_not_abandon_command() {
        assert!(pet_menu_items(true, false).is_empty());
        let items = pet_menu_items(true, true);
        assert_eq!(labels(&items), ["Dismiss Pet"]);
        assert!(dismiss_pet_action(&items[0].action, WOLF, Some(WOLF)).is_none());
    }

    #[test]
    fn target_marker_choices_are_nested_in_retail_order() {
        let target = items(UnitMenuContext::Target, None, None);
        assert_eq!(labels(&target), ["Target Marker Icon", "Set Focus"]);
        assert_eq!(
            target[0].kind,
            game_engine_ui_model::menu_primitives::MenuElementKind::Submenu
        );
        assert_eq!(
            labels(&target[0].children),
            [
                "Skull", "Cross", "Square", "Moon", "Triangle", "Diamond", "Circle", "Star", "None"
            ]
        );
        assert_eq!(target[0].children[0].icon_index, Some(8));
        assert_eq!(target[0].children[8].icon_index, Some(0));
        assert_eq!(
            target[0].children[8].action,
            format!("{ACTION_UNIT_MENU_RAID_TARGET_PREFIX}0")
        );
        assert!(target[0].action.ends_with("target_markers"));
    }

    #[test]
    fn self_menu_uses_instance_leave_label_and_hides_ordinary_leave() {
        let party = party();
        let ordinary = menu_items(
            UnitMenuContext::SelfPlayer,
            &party,
            "Ann",
            Some("Ann"),
            true,
            None,
            Vec::new(),
        );
        assert_eq!(
            labels(&ordinary),
            [
                "Target Marker Icon",
                "Set Focus",
                "Instance Options",
                "Convert To Raid",
                "Dungeon Difficulty",
                "Raid Difficulty",
                "Other Options",
                "Set Role",
                "Leave Party",
            ]
        );
        assert_eq!(ordinary[2].kind, MenuElementKind::Title);
        assert_eq!(ordinary[4].kind, MenuElementKind::Submenu);
        assert_eq!(ordinary[6].kind, MenuElementKind::Title);

        let ungrouped = self_menu_items(
            &GroupState::default(),
            "Ann",
            true,
            Some(InstanceLeaveKind::Delve),
        );
        assert!(!labels(&ungrouped).contains(&"Leave Delve"));
        assert!(!labels(&ungrouped).contains(&"Leave Party"));

        for (kind, label) in [
            (InstanceLeaveKind::LfgDungeon, "Leave Instance Group"),
            (InstanceLeaveKind::Delve, "Leave Delve"),
        ] {
            let instance = menu_items(
                UnitMenuContext::SelfPlayer,
                &party,
                "Ann",
                Some("Ann"),
                true,
                Some(kind),
                Vec::new(),
            );
            assert_eq!(
                labels(&instance),
                [
                    "Target Marker Icon",
                    "Set Focus",
                    "Instance Options",
                    "Dungeon Difficulty",
                    "Raid Difficulty",
                    "Other Options",
                    label,
                ]
            );
            assert!(!labels(&instance).contains(&"Leave Party"));
            assert_eq!(
                instance.last().map(|item| item.action.as_str()),
                Some(ACTION_UNIT_MENU_LEAVE_INSTANCE)
            );
        }
    }

    #[test]
    fn party_and_player_menus_keep_retail_sections_and_order() {
        let party_items = items(UnitMenuContext::PartyMember, Some("Bob"), None);
        assert_eq!(
            labels(&party_items),
            [
                "Target Marker Icon",
                "Set Focus",
                "Interact",
                "Promote to Leader",
                "Compare Achievements",
                "Trade",
                "Other Options",
                "Set Role",
                "Uninvite",
            ]
        );
        assert_eq!(party_items[0].kind, MenuElementKind::Submenu);
        assert_eq!(party_items[6].kind, MenuElementKind::Title);
        assert_eq!(party_items[7].kind, MenuElementKind::Submenu);
        assert_eq!(
            labels(&party_items[7].children),
            ["Tank", "Healer", "Damage", "No Role"]
        );

        let player_items = items(UnitMenuContext::Player, Some("Cara"), None);
        assert_eq!(
            labels(&player_items),
            [
                "Target Marker Icon",
                "Set Focus",
                "Interact",
                "Invite",
                "Compare Achievements",
                "Trade",
            ]
        );
    }

    #[test]
    fn party_menu_hides_unit_actions_and_disables_interactions_offline() {
        let mut group = party();
        group
            .members
            .iter_mut()
            .find(|member| member.name == "Bob")
            .unwrap()
            .online = false;
        let items = menu_items(
            UnitMenuContext::PartyMember,
            &group,
            "Ann",
            Some("Bob"),
            false,
            None,
            Vec::new(),
        );
        assert!(!labels(&items).contains(&"Target Marker Icon"));
        assert!(!labels(&items).contains(&"Set Focus"));
        assert!(!labels(&items).contains(&"Compare Achievements"));
        for label in ["Promote to Leader", "Trade"] {
            let item = items.iter().find(|item| item.label == label).unwrap();
            assert!(
                !item.enabled,
                "{label} must be disabled for an offline member"
            );
        }
        assert!(labels(&items).contains(&"Uninvite"));
    }

    /// Retail `TARGET` lists Set Focus; `FOCUS`, opened from FocusFrame, Clear Focus.
    #[test]
    fn clear_focus_is_offered_only_on_the_focus_units_menu() {
        let targets = [
            UnitFrameClickTarget {
                rect: [0.0, 0.0, 20.0, 20.0],
                unit: HOGGER,
                from_focus_frame: false,
            },
            UnitFrameClickTarget {
                rect: [30.0, 0.0, 20.0, 20.0],
                unit: WOLF,
                from_focus_frame: true,
            },
        ];
        let target_menu_unit = clicked_unit_frame(Vector2::new(10.0, 10.0), &targets);
        assert_eq!(target_menu_unit, Some((HOGGER, false)));
        let focus_menu_unit = clicked_unit_frame(Vector2::new(40.0, 10.0), &targets);
        assert_eq!(focus_menu_unit, Some((WOLF, true)));

        let target_items = menu_items(
            UnitMenuContext::Target,
            &GroupState::default(),
            "Ann",
            None,
            target_menu_unit.is_some(),
            None,
            Vec::new(),
        );
        assert_eq!(labels(&target_items)[1], "Set Focus");
        assert!(!labels(&target_items).contains(&"Clear Focus"));
        let focus_items = menu_items(
            UnitMenuContext::Focus,
            &GroupState::default(),
            "Ann",
            None,
            focus_menu_unit.is_some(),
            None,
            Vec::new(),
        );
        assert_eq!(labels(&focus_items)[1], "Clear Focus");
        assert!(!labels(&focus_items).contains(&"Set Focus"));
    }

    #[test]
    fn player_and_party_frame_clicks_target_the_displayed_unit() {
        const PLAYER: u64 = 101;
        const PARTY_MEMBER: u64 = 202;
        let player_frame = [UnitFrameClickTarget {
            rect: [0.0, 0.0, 100.0, 50.0],
            unit: PLAYER,
            from_focus_frame: false,
        }];
        let mut selected = Some(HOGGER);
        assert!(apply_unit_frame_click(
            clicked_unit_frame(Vector2::new(50.0, 25.0), &player_frame),
            &mut selected,
        ));
        assert_eq!(selected, Some(PLAYER));

        let mut frames = game_engine_ui_model::group_frames_component::GroupFramesState::default();
        frames.portrait_party.members.push(
            game_engine_ui_model::portrait_party_frame_component::PortraitPartyMemberView::named(
                "Ann",
            ),
        );
        let party_target = group_member_target_at(
            &frames,
            false,
            Vector2::new(160.0, 20.0),
            |name| (name == "PartyMemberFrame1").then_some([120.0, 0.0, 80.0, 40.0]),
            |name| (name == "Ann").then_some(PARTY_MEMBER),
        );
        selected = Some(PLAYER);
        assert!(apply_unit_frame_click(
            party_target.map(|unit| (unit, false)),
            &mut selected,
        ));
        assert_eq!(selected, Some(PARTY_MEMBER));
    }

    #[test]
    fn set_focus_takes_the_menus_unit_and_clear_focus_drops_it() {
        let focused = focus_after(ACTION_UNIT_MENU_SET_FOCUS, HOGGER, None);
        assert_eq!(focused, Some(HOGGER));
        assert_eq!(
            focus_after(ACTION_UNIT_MENU_SET_FOCUS, WOLF, focused),
            Some(WOLF)
        );
        assert_eq!(
            focus_after(ACTION_UNIT_MENU_CLEAR_FOCUS, HOGGER, focused),
            None
        );
        assert_eq!(focus_after("unrelated", HOGGER, focused), focused);
    }
}
