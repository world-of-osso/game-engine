//! Survival traders, mission givers and bot survivors in the Retail QuestFrame
//! (game-server `docs/specs/survival-mode.md` sections 15, 19): a `SurvivalNpcDialog` is
//! the frame's greeting (GossipFrame options and the giver's missions), a
//! `SurvivalMissionDetail` its detail, progress or reward page, and the active missions
//! join the quest log and objective tracker. Missions take quest IDs from
//! [`MISSION_QUEST_BASE`] and options gossip option IDs from [`OPTION_BASE`], so the
//! frame's own requests route back to the survival messages ([`route`]).

use game_engine_ui_model::item_catalog::item_catalog_entry;
use game_engine_ui_model::quest_runtime::{NpcInteractionRequest, QuestDialogPage};
use shared::protocol::{
    GossipMenu, GossipMenuOption, QuestEntrySnapshot, QuestGiverOfferReward,
    QuestGiverQuestDetails, QuestGiverQuestEntry, QuestGiverQuestList, QuestGiverQuestState,
    QuestGiverRequestItems, QuestLogSnapshot, QuestObjectiveKind, QuestObjectiveSnapshot,
    QuestRepeatability, QuestRewardItem, QuestRewards, SurvivalActiveMission, SurvivalItemCount,
    SurvivalMissionAbandon, SurvivalMissionAction, SurvivalMissionDetail, SurvivalMissionEvent,
    SurvivalMissionInfo, SurvivalMissionListingState, SurvivalMissionLog, SurvivalMissionPage,
    SurvivalMissionRequest, SurvivalMissionState, SurvivalNpcChoose, SurvivalNpcDialog,
    SurvivalNpcOption, SurvivalTrust, SurvivalTrustTier,
};

/// Quest ID of mission 0; mission `n` is `MISSION_QUEST_BASE + n`, above every Retail
/// quest ID.
pub const MISSION_QUEST_BASE: u32 = 0x7F00_0000;
/// Gossip option ID of the first [`SurvivalNpcOption`]; above every `gossip_menu_option`.
pub const OPTION_BASE: u32 = 0x7F00_0000;
/// `gossip_menu.MenuID` of a survival dialog (no Retail menu has it).
pub const SURVIVAL_MENU: u32 = 0x7F00_0000;
/// Quest log header (`QuestEntrySnapshot::zone`) of the missions.
pub const MISSIONS_HEADER: &str = "Missions";
/// A single QuestMapFrame header for all survival missions, outside Retail's sort IDs.
pub const MISSIONS_SORT_ID: i32 = -0x7F00_0000;

const OPTIONS: [SurvivalNpcOption; 5] = [
    SurvivalNpcOption::Barter,
    SurvivalNpcOption::Recruit,
    SurvivalNpcOption::GiveSupplies,
    SurvivalNpcOption::Dismiss,
    SurvivalNpcOption::Collect,
];

pub fn mission_quest_id(mission: u32) -> u32 {
    MISSION_QUEST_BASE + mission
}

/// The mission behind a quest ID, if it is one.
pub fn quest_mission(quest_id: u32) -> Option<u32> {
    quest_id.checked_sub(MISSION_QUEST_BASE)
}

fn option_id(option: SurvivalNpcOption) -> u32 {
    let index = OPTIONS
        .iter()
        .position(|known| *known == option)
        .unwrap_or(0);
    OPTION_BASE + index as u32
}

fn option_of(option_id: u32) -> Option<SurvivalNpcOption> {
    let index = option_id.checked_sub(OPTION_BASE)?;
    OPTIONS.get(index as usize).copied()
}

/// `FACTION_STANDING_LABEL1..8` of a trust tier (Neutral is standing 4).
pub fn tier_name(tier: SurvivalTrustTier) -> &'static str {
    match tier {
        SurvivalTrustTier::Neutral => "Neutral",
        SurvivalTrustTier::Friendly => "Friendly",
        SurvivalTrustTier::Honored => "Honored",
        SurvivalTrustTier::Revered => "Revered",
        SurvivalTrustTier::Exalted => "Exalted",
    }
}

/// `Sentinel Hill: Friendly (120/300)`, as the reputation bar's text.
pub fn trust_line(trust: &SurvivalTrust) -> String {
    let tier = tier_name(trust.tier);
    match trust.next_tier_at {
        Some(next) => format!("{}: {tier} ({}/{next})", trust.settlement, trust.points),
        None => format!("{}: {tier}", trust.settlement),
    }
}

fn listing_state(state: SurvivalMissionListingState) -> QuestGiverQuestState {
    match state {
        SurvivalMissionListingState::Available => QuestGiverQuestState::Available,
        SurvivalMissionListingState::InProgress => QuestGiverQuestState::Incomplete,
        SurvivalMissionListingState::Complete => QuestGiverQuestState::Complete,
    }
}

/// The greeting: the NPC's text and trust, its options as gossip options and its
/// missions as the giver's quest list.
pub fn greeting(dialog: &SurvivalNpcDialog) -> (GossipMenu, QuestGiverQuestList) {
    let mut text = dialog.text.clone();
    if let Some(trust) = &dialog.trust {
        text = format!("{text}\n\n{}", trust_line(trust));
    }
    let options = dialog
        .options
        .iter()
        .map(|entry| GossipMenuOption {
            option_id: option_id(entry.option),
            icon: u8::from(entry.option.is_vendor()),
            text: entry.text.clone(),
        })
        .collect();
    let quests = dialog
        .missions
        .iter()
        .map(|listing| QuestGiverQuestEntry {
            quest_id: mission_quest_id(listing.mission),
            title: listing.title.clone(),
            level: -1,
            state: listing_state(listing.state),
        })
        .collect();
    let menu = GossipMenu {
        menu_id: SURVIVAL_MENU,
        text,
        options,
    };
    let list = QuestGiverQuestList {
        npc: dialog.npc,
        quests,
    };
    (menu, list)
}

/// An item and count with its name from the local item catalog.
fn reward_item(item: &SurvivalItemCount) -> QuestRewardItem {
    QuestRewardItem {
        item_id: item.item_id,
        name: item_catalog_entry(item.item_id).map_or_else(String::new, |entry| entry.name.clone()),
        count: u32::from(item.count),
    }
}

fn rewards(info: &SurvivalMissionInfo) -> QuestRewards {
    QuestRewards {
        money: 0,
        items: info.reward_items.iter().map(reward_item).collect(),
        choice_items: Vec::new(),
    }
}

fn objectives(info: &SurvivalMissionInfo) -> Vec<QuestObjectiveSnapshot> {
    let items = info.required_items.iter().map(|item| item.item_id);
    let kinds = items
        .map(|item| (QuestObjectiveKind::Item, item))
        .chain(std::iter::repeat((QuestObjectiveKind::Monster, 0)));
    info.objectives
        .iter()
        .zip(kinds)
        .map(|(objective, (kind, object_id))| QuestObjectiveSnapshot {
            text: objective.text.clone(),
            current: objective.have,
            required: objective.need,
            completed: objective.have >= objective.need,
            optional: false,
            kind,
            object_id,
        })
        .collect()
}

/// The trust a mission earns, after its story: survivors earn trust, not reputation.
fn with_trust(text: &str, info: &SurvivalMissionInfo) -> String {
    if info.trust_reward == 0 {
        return text.to_string();
    }
    format!(
        "{text}\n\nYou will earn {} trust with {}.",
        info.trust_reward, info.settlement
    )
}

/// The detail (offer), progress or reward page of a mission.
pub fn mission_page(detail: &SurvivalMissionDetail) -> QuestDialogPage {
    let info = &detail.mission;
    let quest_id = mission_quest_id(info.mission);
    match detail.page {
        SurvivalMissionPage::Offer => QuestDialogPage::Detail(QuestGiverQuestDetails {
            npc: detail.npc,
            quest_id,
            title: info.title.clone(),
            description: with_trust(&info.description, info),
            objectives_text: info.objectives_text.clone(),
            level: -1,
            min_level: 0,
            suggested_group: 0,
            objectives: objectives(info),
            rewards: rewards(info),
        }),
        SurvivalMissionPage::Progress { can_complete } => {
            QuestDialogPage::Progress(QuestGiverRequestItems {
                npc: detail.npc,
                quest_id,
                title: info.title.clone(),
                completion_text: info.objectives_text.clone(),
                required_items: info.required_items.iter().map(reward_item).collect(),
                can_complete,
            })
        }
        SurvivalMissionPage::Reward => QuestDialogPage::Reward {
            offer: QuestGiverOfferReward {
                npc: detail.npc,
                quest_id,
                title: info.title.clone(),
                reward_text: with_trust(&info.description, info),
                rewards: rewards(info),
            },
            choice: None,
        },
    }
}

/// What a QuestFrame request on a survival dialog sends instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SurvivalNpcRequest {
    Choose(SurvivalNpcChoose),
    Mission(SurvivalMissionRequest),
    Abandon(SurvivalMissionAbandon),
    /// The frame closed: nothing to tell the server.
    Closed,
}

fn mission_request(
    npc: u64,
    quest_id: u32,
    action: SurvivalMissionAction,
) -> Option<SurvivalNpcRequest> {
    let mission = quest_mission(quest_id)?;
    Some(SurvivalNpcRequest::Mission(SurvivalMissionRequest {
        npc,
        mission,
        action,
    }))
}

/// The survival message for a QuestFrame, quest log or tracker request, when it is about
/// a survival dialog (`survival_npc`), mission or option. `Complete` is the greeting's
/// click on an accepted mission (its progress page) or the progress page's Continue
/// (`page`).
pub fn route(
    request: &NpcInteractionRequest,
    survival_npc: Option<u64>,
    page: Option<&QuestDialogPage>,
) -> Option<SurvivalNpcRequest> {
    use NpcInteractionRequest as R;
    match *request {
        R::SelectGossip { npc, option_id } => option_of(option_id)
            .map(|option| SurvivalNpcRequest::Choose(SurvivalNpcChoose { npc, option })),
        R::QueryQuest { npc, quest_id } => {
            mission_request(npc, quest_id, SurvivalMissionAction::View)
        }
        R::Accept { npc, quest_id } => {
            mission_request(npc, quest_id, SurvivalMissionAction::Accept)
        }
        R::Complete { npc, quest_id } => {
            let on_progress = matches!(page, Some(QuestDialogPage::Progress(_)));
            let action = if on_progress {
                SurvivalMissionAction::Continue
            } else {
                SurvivalMissionAction::View
            };
            mission_request(npc, quest_id, action)
        }
        R::ChooseReward { npc, quest_id, .. } => {
            mission_request(npc, quest_id, SurvivalMissionAction::Complete)
        }
        R::Abandon { quest_id } => quest_mission(quest_id)
            .map(|mission| SurvivalNpcRequest::Abandon(SurvivalMissionAbandon { mission })),
        R::SetWatched { quest_id, .. } | R::Share { quest_id } => {
            // Missions are always tracked and cannot be shared.
            quest_mission(quest_id).map(|_| SurvivalNpcRequest::Closed)
        }
        R::Hello { npc } | R::Close { npc } => {
            (survival_npc == Some(npc)).then_some(SurvivalNpcRequest::Closed)
        }
        R::RespondShare { .. } => None,
    }
}

fn log_entry(active: &SurvivalActiveMission) -> QuestEntrySnapshot {
    let info = &active.info;
    QuestEntrySnapshot {
        quest_id: mission_quest_id(info.mission),
        title: info.title.clone(),
        zone: MISSIONS_HEADER.into(),
        completed: active.state == SurvivalMissionState::Complete,
        expires_at: None,
        timer_sampled_at: None,
        failed: active.state == SurvivalMissionState::Failed,
        repeatability: QuestRepeatability::Normal,
        objectives: objectives(info),
        level: -1,
        sort_id: MISSIONS_SORT_ID,
        objectives_text: info.objectives_text.clone(),
        description: with_trust(&info.description, info),
        rewards: rewards(info),
        pushable: false,
        completion_text: String::new(),
        watched: true,
        pois: Vec::new(),
    }
}

/// The active missions as the quest log, all tracked.
pub fn mission_log_snapshot(log: &SurvivalMissionLog) -> QuestLogSnapshot {
    let entries: Vec<QuestEntrySnapshot> = log.missions.iter().map(log_entry).collect();
    let watched_quest_ids = entries.iter().map(|entry| entry.quest_id).collect();
    QuestLogSnapshot {
        entries,
        watched_quest_ids,
    }
}

/// The chat line (`false`) or UIErrorsFrame line (`true`) a mission event shows
/// (`ERR_QUEST_ACCEPTED_S`, `ERR_QUEST_COMPLETE_S`, `ERR_QUEST_FAILED_S`,
/// `ERR_QUEST_OBJECTIVE_COMPLETE_S`).
pub fn event_text(title: &str, event: SurvivalMissionEvent) -> (String, bool) {
    match event {
        SurvivalMissionEvent::Accepted => (format!("Quest accepted: {title}"), false),
        SurvivalMissionEvent::Completed => (format!("{title} completed."), false),
        SurvivalMissionEvent::ObjectivesDone => (format!("{title} (Complete)"), false),
        SurvivalMissionEvent::Failed => (format!("{title} failed."), true),
        SurvivalMissionEvent::Abandoned => (format!("{title} abandoned."), false),
        SurvivalMissionEvent::Refused(refusal) => (refusal.message().to_string(), true),
    }
}

#[cfg(test)]
mod tests {
    use shared::protocol::{
        SurvivalMissionKind, SurvivalMissionListing, SurvivalMissionRefusal,
        SurvivalNpcOptionEntry, SurvivalObjective,
    };

    use super::*;

    const NPC: u64 = 77;

    fn info() -> SurvivalMissionInfo {
        SurvivalMissionInfo {
            mission: 1,
            kind: SurvivalMissionKind::Fetch,
            title: "Fuel for the Hill".into(),
            description: "Bring fuel.".into(),
            objectives_text: "Bring 3 Goblin Rocket Fuel.".into(),
            objectives: vec![SurvivalObjective {
                text: "Goblin Rocket Fuel".into(),
                have: 1,
                need: 3,
            }],
            required_items: vec![SurvivalItemCount {
                item_id: 9061,
                count: 3,
            }],
            reward_items: vec![SurvivalItemCount {
                item_id: 728,
                count: 1,
            }],
            settlement: "Sentinel Hill".into(),
            trust_reward: 60,
            place: None,
        }
    }

    #[test]
    fn a_dialog_is_a_greeting_with_options_trust_and_missions() {
        crate::test_data();
        let dialog = SurvivalNpcDialog {
            npc: NPC,
            name: "Gryan Stoutmantle".into(),
            text: "The Hill stands.".into(),
            trust: Some(SurvivalTrust {
                settlement: "Sentinel Hill".into(),
                tier: SurvivalTrustTier::Friendly,
                points: 120,
                next_tier_at: Some(300),
            }),
            options: vec![SurvivalNpcOptionEntry {
                option: SurvivalNpcOption::Collect,
                text: "What have you made?".into(),
            }],
            missions: vec![SurvivalMissionListing {
                mission: 4,
                title: "Rescue".into(),
                state: SurvivalMissionListingState::InProgress,
            }],
        };
        let (menu, list) = greeting(&dialog);
        assert_eq!(
            menu.text,
            "The Hill stands.\n\nSentinel Hill: Friendly (120/300)"
        );
        assert_eq!(menu.options[0].option_id, OPTION_BASE + 4);
        assert_eq!(list.quests[0].quest_id, MISSION_QUEST_BASE + 4);
        assert_eq!(list.quests[0].state, QuestGiverQuestState::Incomplete);
        let choose = route(
            &NpcInteractionRequest::SelectGossip {
                npc: NPC,
                option_id: menu.options[0].option_id,
            },
            Some(NPC),
            None,
        );
        assert_eq!(
            choose,
            Some(SurvivalNpcRequest::Choose(SurvivalNpcChoose {
                npc: NPC,
                option: SurvivalNpcOption::Collect,
            }))
        );
    }

    #[test]
    fn mission_pages_follow_the_quest_frame_and_its_requests_come_back() {
        crate::test_data();
        let offer = SurvivalMissionDetail {
            npc: NPC,
            page: SurvivalMissionPage::Offer,
            mission: info(),
        };
        let QuestDialogPage::Detail(details) = mission_page(&offer) else {
            panic!("an offer is the detail page");
        };
        assert_eq!(details.quest_id, MISSION_QUEST_BASE + 1);
        assert_eq!(details.objectives[0].kind, QuestObjectiveKind::Item);
        assert_eq!(details.objectives[0].object_id, 9061);
        assert!(
            details
                .description
                .ends_with("You will earn 60 trust with Sentinel Hill.")
        );
        assert_eq!(details.rewards.money, 0);
        let quest_id = details.quest_id;
        let send = |request, page: Option<&QuestDialogPage>| route(&request, Some(NPC), page);
        let mission = |action| {
            Some(SurvivalNpcRequest::Mission(SurvivalMissionRequest {
                npc: NPC,
                mission: 1,
                action,
            }))
        };
        assert_eq!(
            send(NpcInteractionRequest::Accept { npc: NPC, quest_id }, None),
            mission(SurvivalMissionAction::Accept)
        );
        let progress = mission_page(&SurvivalMissionDetail {
            page: SurvivalMissionPage::Progress { can_complete: true },
            ..offer.clone()
        });
        let complete = NpcInteractionRequest::Complete { npc: NPC, quest_id };
        assert_eq!(
            send(complete.clone(), Some(&progress)),
            mission(SurvivalMissionAction::Continue)
        );
        assert_eq!(send(complete, None), mission(SurvivalMissionAction::View));
        let reward = NpcInteractionRequest::ChooseReward {
            npc: NPC,
            quest_id,
            choice: None,
        };
        assert_eq!(send(reward, None), mission(SurvivalMissionAction::Complete));
        // Standard quests and NPCs stay the frame's own.
        let standard = NpcInteractionRequest::Accept {
            npc: 5,
            quest_id: 176,
        };
        assert_eq!(route(&standard, Some(NPC), None), None);
        assert_eq!(
            route(&NpcInteractionRequest::Close { npc: 5 }, Some(NPC), None),
            None
        );
        assert_eq!(
            route(&NpcInteractionRequest::Close { npc: NPC }, Some(NPC), None),
            Some(SurvivalNpcRequest::Closed)
        );
    }

    #[test]
    fn active_missions_are_a_tracked_quest_log() {
        crate::test_data();
        let log = SurvivalMissionLog {
            missions: vec![SurvivalActiveMission {
                info: info(),
                state: SurvivalMissionState::Active,
            }],
            max_active: 3,
        };
        let second = SurvivalMissionInfo {
            mission: 2,
            title: "The Moonbrook Dead".into(),
            ..info()
        };
        let mut log = log;
        log.missions.push(SurvivalActiveMission {
            info: second,
            state: SurvivalMissionState::Complete,
        });
        let snapshot = mission_log_snapshot(&log);
        assert_eq!(
            snapshot.watched_quest_ids,
            [MISSION_QUEST_BASE + 1, MISSION_QUEST_BASE + 2]
        );
        let mut runtime = game_engine_ui_model::quest_runtime::QuestRuntime::default();
        runtime.apply_snapshot(snapshot.clone());
        let view = game_engine_ui_model::quest_view::quest_log_state(
            &runtime,
            &Default::default(),
            false,
            &Default::default(),
            &mut |sort| {
                if sort == MISSIONS_SORT_ID {
                    MISSIONS_HEADER.into()
                } else {
                    "Unknown".into()
                }
            },
            1,
            true,
        );
        assert_eq!(view.groups.len(), 1);
        assert_eq!(view.groups[0].name, "Missions");
        let rows = &view.groups[0].quests;
        let completed =
            |row: &game_engine_ui_model::ui::screens::quest_log_frame_component::QuestLogRow| {
                runtime.entry(row.quest_id).map(|entry| entry.completed)
            };
        assert_eq!(
            (&*rows[0].title, completed(&rows[0])),
            ("Fuel for the Hill", Some(false))
        );
        assert_eq!(
            (&*rows[1].title, completed(&rows[1])),
            ("The Moonbrook Dead", Some(true))
        );
        let entry = &snapshot.entries[0];
        assert_eq!(
            (entry.zone.as_str(), entry.completed),
            (MISSIONS_HEADER, false)
        );
        assert_eq!(
            (entry.objectives[0].current, entry.objectives[0].required),
            (1, 3)
        );
        assert_eq!(
            route(
                &NpcInteractionRequest::Abandon {
                    quest_id: entry.quest_id
                },
                None,
                None
            ),
            Some(SurvivalNpcRequest::Abandon(SurvivalMissionAbandon {
                mission: 1
            }))
        );
        assert_eq!(
            event_text("Fuel for the Hill", SurvivalMissionEvent::Accepted),
            ("Quest accepted: Fuel for the Hill".into(), false)
        );
        assert_eq!(
            event_text(
                "x",
                SurvivalMissionEvent::Refused(SurvivalMissionRefusal::LogFull)
            ),
            ("Your quest log is full.".into(), true)
        );
    }
}
