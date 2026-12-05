//! Survival traders, missions, bot survivors and vehicles on the wire (game-server
//! docs/specs/survival-mode.md sections 15, 16): the server's dialogs, barter, mission
//! and vehicle messages, and the survivor's requests (`SurvivalChannel`).

type NpcDecoder =
    fn(ProtocolMessage) -> Result<Result<SurvivalNpcMessage, ProtocolMessage>, String>;

use game_engine_network::ProtocolMessage;
use shared::protocol::{
    SurvivalBarterAction, SurvivalBarterClosed, SurvivalBarterFailed, SurvivalBarterRequest,
    SurvivalBarterState, SurvivalChannel, SurvivalMissionAbandon, SurvivalMissionDetail,
    SurvivalMissionLog, SurvivalMissionRequest, SurvivalMissionResult, SurvivalNpcChoose,
    SurvivalNpcClosed, SurvivalNpcDialog, SurvivalNpcResult, SurvivalRescueAlert,
    SurvivalRescueEnded, SurvivalVehicleAction, SurvivalVehicleCargo, SurvivalVehicleFailed,
    SurvivalVehicleGone, SurvivalVehicleProgress, SurvivalVehicleRequest, SurvivalVehicleState,
};

use super::{Account, AccountEvent, SessionError, decode};

/// One server message about survival NPCs, missions or vehicles.
#[derive(Debug, PartialEq)]
pub(crate) enum SurvivalNpcMessage {
    Dialog(SurvivalNpcDialog),
    Result(SurvivalNpcResult),
    Closed(SurvivalNpcClosed),
    Barter(SurvivalBarterState),
    BarterFailed(SurvivalBarterFailed),
    BarterClosed(SurvivalBarterClosed),
    Mission(SurvivalMissionDetail),
    MissionLog(SurvivalMissionLog),
    MissionResult(SurvivalMissionResult),
    RescueAlert(SurvivalRescueAlert),
    RescueEnded(SurvivalRescueEnded),
    Vehicle(SurvivalVehicleState),
    VehicleGone(SurvivalVehicleGone),
    Cargo(SurvivalVehicleCargo),
    VehicleFailed(SurvivalVehicleFailed),
    VehicleWork(SurvivalVehicleProgress),
    Helm(shared::protocol::SurvivalHelm),
    BoatRepair(shared::protocol::SurvivalBoatRepair),
    BoatError(shared::protocol::SurvivalBoatError),
}

/// Decode `message` as `M` into its variant, or hand it back.
fn as_variant<M: game_engine_network::WireMessage>(
    message: ProtocolMessage,
    wrap: fn(M) -> SurvivalNpcMessage,
) -> Result<Result<SurvivalNpcMessage, ProtocolMessage>, String> {
    if message.is::<M>() {
        return Ok(Ok(wrap(decode(message)?)));
    }
    Ok(Err(message))
}

fn survival_npc_message(
    message: ProtocolMessage,
) -> Result<Result<SurvivalNpcMessage, ProtocolMessage>, String> {
    use SurvivalNpcMessage as M;
    let decoders: [NpcDecoder; 19] = [
        |m| as_variant(m, M::Dialog),
        |m| as_variant(m, M::Result),
        |m| as_variant(m, M::Closed),
        |m| as_variant(m, M::Barter),
        |m| as_variant(m, M::BarterFailed),
        |m| as_variant(m, M::BarterClosed),
        |m| as_variant(m, M::Mission),
        |m| as_variant(m, M::MissionLog),
        |m| as_variant(m, M::MissionResult),
        |m| as_variant(m, M::RescueAlert),
        |m| as_variant(m, M::RescueEnded),
        |m| as_variant(m, M::Vehicle),
        |m| as_variant(m, M::VehicleGone),
        |m| as_variant(m, M::Cargo),
        |m| as_variant(m, M::VehicleFailed),
        |m| as_variant(m, M::VehicleWork),
        |m| as_variant(m, M::Helm),
        |m| as_variant(m, M::BoatRepair),
        |m| as_variant(m, M::BoatError),
    ];
    let mut message = message;
    for decoder in decoders {
        match decoder(message)? {
            Ok(decoded) => return Ok(Ok(decoded)),
            Err(other) => message = other,
        }
    }
    Ok(Err(message))
}

impl Account {
    /// A survival NPC, mission or vehicle message becomes `AccountEvent::SurvivalNpc`;
    /// any other comes back.
    pub(super) fn dispatch_survival_npc_message(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<Option<ProtocolMessage>, String> {
        match survival_npc_message(message)? {
            Ok(decoded) => {
                output.push(AccountEvent::SurvivalNpc(Box::new(decoded)));
                Ok(None)
            }
            Err(other) => Ok(Some(other)),
        }
    }

    fn send_survival<M: game_engine_network::WireMessage>(
        &self,
        message: M,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(message)
            .map_err(SessionError)
    }

    /// A dialog option of a survival NPC (barter, recruit, supplies, dismiss, collect).
    pub fn send_survival_npc_choose(&self, choose: SurvivalNpcChoose) -> Result<(), SessionError> {
        self.send_survival(choose)
    }

    pub fn send_survival_barter(
        &self,
        npc: u64,
        action: SurvivalBarterAction,
    ) -> Result<(), SessionError> {
        self.send_survival(SurvivalBarterRequest { npc, action })
    }

    pub fn send_survival_mission(
        &self,
        request: SurvivalMissionRequest,
    ) -> Result<(), SessionError> {
        self.send_survival(request)
    }

    pub fn send_survival_mission_abandon(
        &self,
        abandon: SurvivalMissionAbandon,
    ) -> Result<(), SessionError> {
        self.send_survival(abandon)
    }

    pub fn send_survival_vehicle(
        &self,
        vehicle: u64,
        action: SurvivalVehicleAction,
    ) -> Result<(), SessionError> {
        self.send_survival(SurvivalVehicleRequest { vehicle, action })
    }

    pub fn send_survival_boat(
        &self,
        boat: u64,
        action: shared::protocol::SurvivalBoatAction,
    ) -> Result<(), SessionError> {
        self.send_survival(shared::protocol::SurvivalBoatRequest { boat, action })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use shared::protocol::{SurvivalMissionEvent, SurvivalVehicleError};

    use super::*;

    fn account() -> Account {
        Account::new(PathBuf::from("/unused-survival-npc-data"))
    }

    fn dispatch(account: &mut Account, message: ProtocolMessage) -> Vec<AccountEvent> {
        let mut events = vec![];
        account.dispatch_message(message, &mut events).unwrap();
        events
    }

    #[test]
    fn survival_npc_and_vehicle_messages_become_their_events() {
        let mut account = account();
        let result = SurvivalMissionResult {
            mission: 4,
            event: SurvivalMissionEvent::Accepted,
        };
        let events = dispatch(&mut account, ProtocolMessage::for_tests(result));
        assert!(matches!(
            events.as_slice(),
            [AccountEvent::SurvivalNpc(message)]
                if **message == SurvivalNpcMessage::MissionResult(result)
        ));
        let failed = SurvivalVehicleFailed {
            vehicle: 7,
            action: SurvivalVehicleAction::Mount,
            error: SurvivalVehicleError::NoFuel,
        };
        let events = dispatch(&mut account, ProtocolMessage::for_tests(failed));
        assert!(matches!(
            events.as_slice(),
            [AccountEvent::SurvivalNpc(message)]
                if **message == SurvivalNpcMessage::VehicleFailed(failed)
        ));
    }
}
