//! A survivor's dealings with survival NPCs and its vehicle on the client (game-server
//! `docs/specs/survival-mode.md` sections 15, 16, 19): the open dialog and mission pages
//! in the QuestFrame, the mission log, the barter, the vehicle and its cargo, a vehicle
//! work on the cast bar, and the lines each server answer shows. The server is the only
//! authority; this keeps what it last said.

use std::collections::HashMap;

use game_engine_ui_model::item_catalog::item_catalog_entry;
use game_engine_ui_model::quest_runtime::{QuestDialog, QuestDialogPage, QuestRuntime};
use shared::casting::CastState;
use shared::protocol::{
    LootContent, LootResponse, LootSlot, SurvivalActionState, SurvivalBarterState,
    SurvivalMissionDetail, SurvivalMissionEvent, SurvivalMissionLog, SurvivalMissionResult,
    SurvivalNpcDialog, SurvivalNpcOutcome, SurvivalNpcResult, SurvivalRescueAlert,
    SurvivalRescueEnded, SurvivalVehicleCargo, SurvivalVehiclePartKind, SurvivalVehicleProgress,
    SurvivalVehicleState, SurvivalVehicleWork,
};

use crate::npc_dialogs::{
    event_text, greeting, mission_log_snapshot, mission_page, mission_quest_id,
};

/// Cast bar spell ID of a vehicle work: server-defined, above every Retail spell ID (after
/// the scavenging searches and crafts).
pub const VEHICLE_WORK_CAST_ID: u32 = 0x535A_0000;
/// `Interface\Icons\Trade_Engineering` and `Ability_Hunter_BeastTaming`: the cast bar art
/// of a repair and a taming.
const REPAIR_ICON: u32 = 136_243;
const TAME_ICON: u32 = 132_164;

/// A line for the chat frame or the UIErrorsFrame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NpcLine {
    /// A system line in the chat frame.
    Chat(String),
    /// A red UIErrorsFrame line.
    Error(String),
    /// A yellow UIErrorsFrame line (Retail `UI_INFO_MESSAGE`).
    Info(String),
}

/// Which LootFrame-style window the survivor has open, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurvivalLootWindow {
    /// A vehicle's cargo.
    Cargo(u64),
}

impl SurvivalLootWindow {
    /// The vehicle ID the LootFrame shows as its `corpse`.
    pub fn id(self) -> u64 {
        let Self::Cargo(id) = self;
        id
    }
}

#[derive(Default)]
pub struct SurvivalNpcClient {
    /// The NPC whose dialog or mission page the QuestFrame shows.
    pub dialog_npc: Option<u64>,
    /// Mission titles by mission, from the dialogs, pages and log.
    titles: HashMap<u32, String>,
    /// Besieged bots' names by rescue event.
    sieges: HashMap<u32, String>,
    pub barter: Option<SurvivalBarterState>,
    pub barter_page: usize,
    pub mission_limit: Option<u8>,
    pub vehicle: Option<SurvivalVehicleState>,
    pub cargo: Option<SurvivalVehicleCargo>,
    work: Option<CastState>,
    /// The latest work, whose icon its cast bar shows until it fades.
    last_work: Option<SurvivalVehicleWork>,
    ended: Vec<(u32, bool)>,
}

/// `Repair Engine`, `Taming`: the cast bar text of a vehicle work.
pub fn work_name(work: SurvivalVehicleWork) -> String {
    let part = |part: SurvivalVehiclePartKind| match part {
        SurvivalVehiclePartKind::Engine => "Engine",
        SurvivalVehiclePartKind::FuelLine => "Fuel Line",
        SurvivalVehiclePartKind::Drivetrain => "Drivetrain",
        SurvivalVehiclePartKind::Frame => "Frame",
    };
    match work {
        SurvivalVehicleWork::Repair(kind) => format!("Repair {}", part(kind)),
        SurvivalVehicleWork::Tame => "Taming".into(),
    }
}

impl SurvivalNpcClient {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The QuestFrame greets with `dialog` (named by the replica, else its own name).
    pub fn open_dialog(&mut self, dialog: &SurvivalNpcDialog, quests: &mut QuestRuntime) {
        for listing in &dialog.missions {
            self.titles.insert(listing.mission, listing.title.clone());
        }
        let (menu, list) = greeting(dialog);
        quests.open_gossip(dialog.npc, dialog.name.clone(), menu);
        quests.apply_quest_list(list);
        self.dialog_npc = Some(dialog.npc);
    }

    /// A mission's offer, progress or reward page replaces the greeting.
    pub fn show_mission(
        &mut self,
        detail: &SurvivalMissionDetail,
        npc_name: String,
        quests: &mut QuestRuntime,
    ) {
        let info = &detail.mission;
        self.titles.insert(info.mission, info.title.clone());
        quests.dialog = Some(QuestDialog {
            npc: detail.npc,
            npc_name,
            page: mission_page(detail),
        });
        self.dialog_npc = Some(detail.npc);
    }

    /// The server closed the dialog (out of reach, the NPC gone).
    pub fn close_dialog(&mut self, npc: u64, quests: &mut QuestRuntime) {
        quests.close_dialog_for(npc);
        if self.dialog_npc == Some(npc) {
            self.dialog_npc = None;
        }
    }

    /// The QuestFrame closed on this side.
    pub fn dialog_closed(&mut self, quests: &QuestRuntime) {
        let open = quests.dialog.as_ref().map(|dialog| dialog.npc);
        if open != self.dialog_npc {
            self.dialog_npc = None;
        }
    }

    /// The active missions become the quest log and the objective tracker.
    pub fn receive_log(&mut self, log: &SurvivalMissionLog, quests: &mut QuestRuntime) {
        for active in &log.missions {
            self.titles
                .insert(active.info.mission, active.info.title.clone());
        }
        self.mission_limit = Some(log.max_active);
        quests.apply_snapshot(mission_log_snapshot(log));
    }

    /// A turned-in mission closes its reward page (`QUEST_FINISHED`).
    pub fn mission_finished(&mut self, result: &SurvivalMissionResult, quests: &mut QuestRuntime) {
        if result.event != SurvivalMissionEvent::Completed {
            return;
        }
        let quest_id = mission_quest_id(result.mission);
        let rewarding = quests.dialog.as_ref().is_some_and(|dialog| {
            matches!(&dialog.page, QuestDialogPage::Reward { offer, .. } if offer.quest_id == quest_id)
        });
        if rewarding {
            quests.dialog = None;
            self.dialog_npc = None;
        }
    }

    pub fn mission_line(&self, result: &SurvivalMissionResult) -> NpcLine {
        let title = self.titles.get(&result.mission).map_or("", String::as_str);
        match event_text(title, result.event) {
            (text, true) => NpcLine::Error(text),
            (text, false) => NpcLine::Chat(text),
        }
    }

    /// What a recruit, supply, dismiss or collect choice said, about the NPC `name`.
    pub fn npc_line(result: &SurvivalNpcResult, name: &str) -> Result<NpcLine, String> {
        if let SurvivalNpcOutcome::Failed(error) = result.outcome {
            return Ok(NpcLine::Error(error.message().into()));
        }
        if name.trim().is_empty() {
            return Err(format!(
                "Survival NPC {} has no name for {:?}",
                result.npc, result.outcome
            ));
        }
        let text = match result.outcome {
            SurvivalNpcOutcome::Recruited => format!("{name} joins your base."),
            SurvivalNpcOutcome::Supplied => format!("{name} eats and drinks."),
            SurvivalNpcOutcome::Dismissed => format!("{name} leaves your base."),
            SurvivalNpcOutcome::Collected => format!("You collect what {name} made."),
            SurvivalNpcOutcome::Failed(_) => unreachable!("failure returned above"),
        };
        Ok(NpcLine::Chat(text))
    }

    /// A bot under siege: every survivor of the world hears where.
    pub fn rescue_alert(&mut self, alert: &SurvivalRescueAlert) -> Result<Vec<NpcLine>, String> {
        if alert.survivor_name.trim().is_empty() || alert.place_name.trim().is_empty() {
            return Err(format!(
                "Rescue event {} lacks a survivor name or named location",
                alert.event
            ));
        }
        self.sieges.insert(alert.event, alert.survivor_name.clone());
        let text = format!(
            "{} is under attack near {}!",
            alert.survivor_name, alert.place_name
        );
        Ok(vec![NpcLine::Info(text.clone()), NpcLine::Chat(text)])
    }

    pub fn rescue_ended(&mut self, ended: &SurvivalRescueEnded) -> Result<NpcLine, String> {
        let name = self.sieges.remove(&ended.event).ok_or_else(|| {
            format!(
                "Rescue event {} ended without a known survivor name",
                ended.event
            )
        })?;
        let text = if ended.rescued {
            format!("{name} was rescued.")
        } else {
            format!("{name} didn't make it.")
        };
        Ok(NpcLine::Chat(text))
    }

    /// A barter opened or changed; `None` once it closed.
    pub fn receive_barter(&mut self, barter: Option<SurvivalBarterState>) {
        let incoming = barter.as_ref().map(|state| state.npc);
        let current = self.barter.as_ref().map(|state| state.npc);
        if incoming != current {
            self.barter_page = 0;
        }
        if let Some(state) = &barter {
            self.barter_page = self.barter_page.min(crate::barter::page_count(state) - 1);
        }
        self.barter = barter;
    }

    pub fn receive_vehicle(&mut self, state: Option<SurvivalVehicleState>) -> Option<NpcLine> {
        let previous = std::mem::replace(&mut self.vehicle, state);
        let current_id = self.vehicle_id();
        if self
            .cargo
            .as_ref()
            .is_some_and(|cargo| Some(cargo.vehicle) != current_id)
        {
            self.close_cargo();
        }
        let state = self.vehicle.as_ref()?;
        self.cargo.as_ref()?;
        let changed_load = previous.is_none_or(|previous| {
            previous.vehicle != state.vehicle || previous.cargo_grams != state.cargo_grams
        });
        changed_load.then(|| cargo_load_line(state))
    }

    /// The vehicle the bar acts on: the one ridden or stood by.
    pub fn vehicle_id(&self) -> Option<u64> {
        self.vehicle.as_ref().map(|state| state.vehicle)
    }

    /// The cargo opened or changed; the line says its load (an empty cargo has no rows to
    /// show).
    pub fn receive_cargo(&mut self, cargo: SurvivalVehicleCargo) -> Option<NpcLine> {
        let opened = self
            .cargo
            .as_ref()
            .is_none_or(|open| open.vehicle != cargo.vehicle);
        let vehicle = cargo.vehicle;
        self.cargo = Some(cargo);
        let state = self
            .vehicle
            .as_ref()
            .filter(|state| opened && state.vehicle == vehicle)?;
        Some(cargo_load_line(state))
    }

    pub fn close_cargo(&mut self) {
        self.cargo = None;
    }

    /// A repair or taming on the player cast bar.
    pub fn receive_work(&mut self, progress: SurvivalVehicleProgress) {
        match progress.state {
            SurvivalActionState::Started { duration_ms } => {
                let seconds = duration_ms as f32 / 1000.0;
                let mut cast = CastState::normal(VEHICLE_WORK_CAST_ID, 0, seconds, true);
                cast.spell_name = work_name(progress.work);
                self.work = Some(cast);
                self.last_work = Some(progress.work);
            }
            SurvivalActionState::Completed | SurvivalActionState::Interrupted => {
                self.work = None;
                let interrupted = progress.state == SurvivalActionState::Interrupted;
                self.ended.push((VEHICLE_WORK_CAST_ID, interrupted));
            }
        }
    }

    pub fn advance(&mut self, seconds: f32) {
        if let Some(cast) = &mut self.work {
            cast.elapsed = (cast.elapsed + seconds).min(cast.duration);
        }
    }

    pub fn cast(&self) -> Option<&CastState> {
        self.work.as_ref()
    }

    /// The cast bar art of the latest work.
    pub fn work_icon(&self) -> Option<u32> {
        match self.last_work? {
            SurvivalVehicleWork::Repair(_) => Some(REPAIR_ICON),
            SurvivalVehicleWork::Tame => Some(TAME_ICON),
        }
    }

    pub fn take_ended(&mut self) -> Vec<(u32, bool)> {
        std::mem::take(&mut self.ended)
    }

    /// The vehicle's cargo as LootFrame rows.
    pub fn loot_window(&self) -> Option<(SurvivalLootWindow, LootResponse)> {
        let cargo = self.cargo.as_ref()?;
        let slots = cargo
            .items
            .iter()
            .map(|item| LootSlot {
                slot: item.slot,
                content: LootContent::Item {
                    item_id: item.item_id,
                    name: item_catalog_entry(item.item_id)
                        .map_or_else(String::new, |entry| entry.name.clone()),
                    quality: item_catalog_entry(item.item_id).map_or(1, |entry| entry.quality),
                    count: u32::from(item.count),
                },
            })
            .collect();
        let response = LootResponse {
            corpse: cargo.vehicle,
            auto: false,
            slots,
        };
        Some((SurvivalLootWindow::Cargo(cargo.vehicle), response))
    }
}

fn cargo_load_line(state: &SurvivalVehicleState) -> NpcLine {
    let kg = |grams: u32| grams as f32 / 1000.0;
    NpcLine::Info(format!(
        "{} cargo: {:.1}/{:.0} kg",
        state.name,
        kg(state.cargo_grams),
        kg(state.cargo_capacity_grams)
    ))
}

#[cfg(test)]
mod tests {
    use shared::protocol::{
        SurvivalActiveMission, SurvivalCargoItem, SurvivalItemCount, SurvivalMissionInfo,
        SurvivalMissionKind, SurvivalMissionListing, SurvivalMissionListingState,
        SurvivalMissionPage, SurvivalMissionState, SurvivalNpcError, SurvivalObjective,
        SurvivalVehicleKind,
    };

    use super::*;
    use crate::npc_dialogs::MISSION_QUEST_BASE;

    fn info() -> SurvivalMissionInfo {
        SurvivalMissionInfo {
            mission: 2,
            kind: SurvivalMissionKind::Clear,
            title: "Clear Moonbrook".into(),
            description: "The dead walk Moonbrook.".into(),
            objectives_text: "Kill 10 zombies near Moonbrook.".into(),
            objectives: vec![SurvivalObjective {
                text: "Zombies slain".into(),
                have: 1,
                need: 10,
            }],
            required_items: Vec::new(),
            reward_items: vec![SurvivalItemCount {
                item_id: 2516,
                count: 50,
            }],
            settlement: "Sentinel Hill".into(),
            trust_reward: 80,
            place: None,
        }
    }

    #[test]
    fn dialogs_pages_and_the_log_drive_the_quest_frame_and_name_the_events() {
        crate::test_data();
        let mut client = SurvivalNpcClient::default();
        let mut quests = QuestRuntime::default();
        let dialog = SurvivalNpcDialog {
            npc: 9,
            name: "Gryan Stoutmantle".into(),
            text: "Hold the Hill.".into(),
            trust: None,
            options: Vec::new(),
            missions: vec![SurvivalMissionListing {
                mission: 2,
                title: "Clear Moonbrook".into(),
                state: SurvivalMissionListingState::Available,
            }],
        };
        client.open_dialog(&dialog, &mut quests);
        let open = quests.dialog.as_ref().unwrap();
        let QuestDialogPage::Greeting { quests: listed, .. } = &open.page else {
            panic!("a greeting");
        };
        assert_eq!(listed[0].quest_id, MISSION_QUEST_BASE + 2);
        assert_eq!(client.dialog_npc, Some(9));
        let detail = SurvivalMissionDetail {
            npc: 9,
            page: SurvivalMissionPage::Offer,
            mission: info(),
        };
        client.show_mission(&detail, "Gryan Stoutmantle".into(), &mut quests);
        assert!(matches!(
            quests.dialog.as_ref().unwrap().page,
            QuestDialogPage::Detail(_)
        ));
        let accepted = SurvivalMissionResult {
            mission: 2,
            event: SurvivalMissionEvent::Accepted,
        };
        assert_eq!(
            client.mission_line(&accepted),
            NpcLine::Chat("Quest accepted: Clear Moonbrook".into())
        );
        client.receive_log(
            &SurvivalMissionLog {
                missions: vec![SurvivalActiveMission {
                    info: info(),
                    state: SurvivalMissionState::Active,
                }],
                max_active: 3,
            },
            &mut quests,
        );
        assert_eq!(quests.log.len(), 1);
        assert!(quests.is_watched(MISSION_QUEST_BASE + 2));
        // Turned in, its reward page closes.
        let reward = SurvivalMissionDetail {
            page: SurvivalMissionPage::Reward,
            ..detail.clone()
        };
        client.show_mission(&reward, "Gryan Stoutmantle".into(), &mut quests);
        let completed = SurvivalMissionResult {
            mission: 2,
            event: SurvivalMissionEvent::Completed,
        };
        client.mission_finished(&completed, &mut quests);
        assert!(quests.dialog.is_none());
        client.open_dialog(&dialog, &mut quests);
        client.close_dialog(9, &mut quests);
        assert!(quests.dialog.is_none());
        assert_eq!(client.dialog_npc, None);
        let refused = SurvivalNpcResult {
            npc: 9,
            outcome: SurvivalNpcOutcome::Failed(SurvivalNpcError::BaseFull),
        };
        assert!(matches!(
            SurvivalNpcClient::npc_line(&refused, "Transient").unwrap(),
            NpcLine::Error(_)
        ));
    }

    #[test]
    fn rescue_alerts_name_the_bot_and_its_end() {
        let mut client = SurvivalNpcClient::default();
        let alert = SurvivalRescueAlert {
            event: 3,
            survivor_name: "Transient".into(),
            place_name: "Goldshire".into(),
            place: shared::protocol::SurvivalMapPoint {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        };
        let lines = client.rescue_alert(&alert).unwrap();
        assert_eq!(
            lines[0],
            NpcLine::Info("Transient is under attack near Goldshire!".into())
        );
        let ended = SurvivalRescueEnded {
            event: 3,
            rescued: true,
        };
        assert_eq!(
            client.rescue_ended(&ended).unwrap(),
            NpcLine::Chat("Transient was rescued.".into())
        );
    }

    #[test]
    fn missing_npc_or_rescue_names_produce_errors_not_player_lines() {
        for outcome in [
            SurvivalNpcOutcome::Recruited,
            SurvivalNpcOutcome::Supplied,
            SurvivalNpcOutcome::Dismissed,
            SurvivalNpcOutcome::Collected,
        ] {
            let result = SurvivalNpcResult { npc: 9, outcome };
            assert!(SurvivalNpcClient::npc_line(&result, "").is_err());
            assert!(SurvivalNpcClient::npc_line(&result, " ").is_err());
        }
        let mut client = SurvivalNpcClient::default();
        for (name, place) in [("", "Goldshire"), ("Transient", ""), (" ", "Goldshire")] {
            let alert = SurvivalRescueAlert {
                event: 3,
                survivor_name: name.into(),
                place_name: place.into(),
                place: shared::protocol::SurvivalMapPoint {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
            };
            assert!(client.rescue_alert(&alert).is_err());
            assert!(
                client
                    .rescue_ended(&SurvivalRescueEnded {
                        event: 3,
                        rescued: false
                    })
                    .is_err()
            );
        }
    }

    #[test]
    fn a_vehicle_work_runs_on_the_cast_bar_and_cargo_shows_in_the_loot_frame() {
        crate::test_data();
        let mut client = SurvivalNpcClient::default();
        client.receive_work(SurvivalVehicleProgress {
            vehicle: 1,
            work: SurvivalVehicleWork::Repair(SurvivalVehiclePartKind::FuelLine),
            state: SurvivalActionState::Started {
                duration_ms: 10_000,
            },
        });
        let cast = client.cast().unwrap();
        assert_eq!((cast.spell_id, cast.duration), (VEHICLE_WORK_CAST_ID, 10.0));
        assert_eq!(cast.spell_name, "Repair Fuel Line");
        assert_eq!(client.work_icon(), Some(REPAIR_ICON));
        client.advance(4.0);
        assert_eq!(client.cast().unwrap().elapsed, 4.0);
        client.receive_work(SurvivalVehicleProgress {
            vehicle: 1,
            work: SurvivalVehicleWork::Tame,
            state: SurvivalActionState::Completed,
        });
        assert!(client.cast().is_none());
        assert_eq!(client.take_ended(), [(VEHICLE_WORK_CAST_ID, false)]);

        let state = SurvivalVehicleState {
            vehicle: 1,
            kind: SurvivalVehicleKind::Motorcycle,
            name: "Mechano-Hog".into(),
            mounted: false,
            energy: 3.0,
            energy_max: 8.0,
            condition: 1.0,
            parts: Vec::new(),
            cargo_grams: 15_000,
            cargo_capacity_grams: 20_000,
            food: 1.0,
            water: 1.0,
            panicking: false,
        };
        assert_eq!(client.receive_vehicle(Some(state.clone())), None);
        let line = client.receive_cargo(SurvivalVehicleCargo {
            vehicle: 1,
            slots: 16,
            items: vec![SurvivalCargoItem {
                slot: 0,
                item_id: 9061,
                count: 15,
            }],
        });
        assert_eq!(
            line,
            Some(NpcLine::Info("Mechano-Hog cargo: 15.0/20 kg".into()))
        );
        let (window, rows) = client.loot_window().unwrap();
        assert_eq!(window, SurvivalLootWindow::Cargo(1));
        assert!(matches!(
            rows.slots[0].content,
            LootContent::Item {
                item_id: 9061,
                count: 15,
                ..
            }
        ));
        // Contents use the cargo message; the authoritative weight can arrive later.
        assert_eq!(
            client.receive_cargo(SurvivalVehicleCargo {
                vehicle: 1,
                slots: 16,
                items: vec![],
            }),
            None
        );
        let emptied = SurvivalVehicleState {
            cargo_grams: 0,
            ..state
        };
        assert_eq!(
            client.receive_vehicle(Some(emptied.clone())),
            Some(NpcLine::Info("Mechano-Hog cargo: 0.0/20 kg".into()))
        );
        let idling = SurvivalVehicleState {
            energy: 2.8,
            ..emptied
        };
        assert_eq!(
            client.receive_vehicle(Some(idling)),
            None,
            "fuel updates do not repeat the cargo line"
        );
        assert_eq!(client.receive_vehicle(None), None);
        assert!(
            client.loot_window().is_none(),
            "the cargo closes with the vehicle"
        );
    }
}
