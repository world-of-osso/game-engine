//! Headless Lightyear transport for a native Godot host. No render/UI Bevy plugins.
//! Wire schemas and channel registration come exclusively from `shared::ProtocolPlugin`.

#[cfg(test)]
mod adventure_guide_wire_tests;
#[path = "ui/automation_data.rs"]
pub mod automation_data;
mod battleground_trace;
pub mod fixture_completion;
#[path = "game/state/game_state_enum.rs"]
pub mod game_state_enum;
#[cfg(test)]
mod group_loot_wire_tests;
#[path = "input_bindings_bevy_data.rs"]
pub mod input_bindings_bevy_data;
#[path = "../../core/src/input_bindings_data.rs"]
pub mod input_bindings_data;
#[path = "ipc/wire.rs"]
pub mod ipc_wire;
#[path = "ui/js_automation.rs"]
pub mod js_automation;
#[cfg(test)]
mod link_rtt_tests;
#[cfg(feature = "test-util")]
pub mod meetingstones_fixture;
#[path = "movement_control.rs"]
pub mod movement_control;
#[cfg(test)]
mod professions_wire_tests;
#[cfg(test)]
mod professions_workflow_wire_tests;
#[cfg(test)]
mod renown_wire_tests;
pub mod replica;
#[path = "../../core/src/screen_arg_data.rs"]
pub mod screen_arg_data;
#[cfg(test)]
mod trading_post_delivery_tests;
#[cfg(test)]
mod trading_post_wire_tests;

use std::{
    any::{Any, TypeId},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    prelude::*,
    state::app::StatesPlugin,
};
use lightyear::prelude::{
    self as network, Client, MessageReceiver, MessageSender, Transport, client as client_network,
};
use lightyear_replication::{LightyearRepliconClientBackend, channels::RepliconChannelMap};
use lightyear_transport::plugin::TransportSystems;
use replica::{ReplicationBatch, Schema};
use shared::protocol::{
    self, ActionBarSnapshot, AttackStart, AttackStopped, BuybackList, CastFailed,
    CharacterListUpdate, ChatMessage, CombatEvent, CombatLogEvent, CreateCharacterResponse,
    DamageMeterSnapshot, DeleteCharacterResponse, DungeonDifficultySet, DurabilityStateUpdate,
    EnterWorldResponse, EquipmentSnapshot, ForcedDisconnect, InstanceInfo, InteractionClosed,
    InteractionFailed, InteractionOpened, InventoryDelta, InventoryError, InventorySnapshot,
    KnownSpellsSnapshot, LoadTerrain, LoginResponse, MerchantFailed, MirrorTimerPause,
    MirrorTimerStart, MirrorTimerStop, NewWorld, QuestFailed, QuestGiverStatusMultiple,
    QuestLogSnapshot, QuestLogUpdate, RegisterResponse, RestStateUpdate, SpecializationChanged,
    SpellCooldownUpdate, SpellFailure, SpellGo, SpellsLearned, SpellsUnlearned, ThreatUpdate,
    TransferAborted, VendorInventory,
};

/// Trait bound for decoding messages carried by this transport boundary.
pub use lightyear::prelude::Message as WireMessage;

/// Seconds without a packet from the server before Netcode drops the link, in both
/// directions: the server reads this timeout from the client's connect token. The
/// vendored Netcode server issues its own tokens with 10 s (`CLIENT_TIMEOUT_SECS`,
/// vendor/lightyear_netcode/src/server.rs:34).
const CLIENT_TIMEOUT_SECS: i32 = 10;
/// User-facing reason when Netcode times out during its handshake.
pub const HANDSHAKE_TIMEOUT_REASON: &str = "Failed to connect: the server did not answer.";
const NETWORK_HZ: u128 = 60;
const NANOS_PER_SECOND: u128 = 1_000_000_000;
const LINK_RTT_SAMPLE_INTERVAL: Duration = Duration::from_secs(1);
const SIMULATION_INTERVAL: Duration = Duration::from_millis(50);
type WorkerCommand = Box<dyn FnOnce(&mut World) + Send>;

enum Command {
    Apply(WorkerCommand),
    Stop,
}

/// Owned decoded protocol message. Downcast to the original `shared::protocol` type.
pub struct ProtocolMessage(Box<dyn Any + Send>);

impl ProtocolMessage {
    pub fn downcast<M: network::Message>(self) -> Result<M, Self> {
        self.0.downcast::<M>().map(|message| *message).map_err(Self)
    }

    pub fn is<M: network::Message>(&self) -> bool {
        self.0.is::<M>()
    }

    /// A message as the bridge would deliver it, for host dispatch tests.
    #[cfg(feature = "test-util")]
    pub fn for_tests<M: network::Message>(message: M) -> Self {
        Self(Box::new(message))
    }
}

pub enum Event {
    /// The server's protocol fingerprint matched; the connection is usable.
    Connected,
    /// Client and server protocols differ; `Disconnected` follows once the link drops.
    ProtocolRejected(String),
    Disconnected(Option<String>),
    Message(ProtocolMessage),
    /// Sent once per connection before any `Replication`: start a new `Replica`.
    ReplicationStarted(Arc<Schema>),
    /// Replicon payloads of one worker frame, for `Replica::apply`.
    Replication(ReplicationBatch),
}

/// Register any server-to-client type already registered by `shared::ProtocolPlugin`.
/// A new connection owns an independent FIFO and replication schema event.
#[derive(Default)]
pub struct BridgeConfig {
    relays: Vec<fn(&mut App, Sender<Event>)>,
    /// The types `receive` relays, for `receives`.
    received: Vec<TypeId>,
}

impl BridgeConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn receive<M: network::Message>(mut self) -> Self {
        self.relays.push(install_relay::<M>);
        self.received.push(TypeId::of::<M>());
        self
    }

    /// Whether `receive::<M>()` subscribed `M`.
    pub fn receives<M: network::Message>(&self) -> bool {
        self.received.contains(&TypeId::of::<M>())
    }

    /// Preserve history replacement and live-message order on ChatChannel.
    pub fn receive_chat(mut self) -> Self {
        self.relays.push(install_chat_relay);
        self
    }

    /// Preserve specialization, commit result and snapshot order on TalentChannel.
    pub fn receive_talents(mut self) -> Self {
        self.relays.push(install_talent_relay);
        self
    }

    /// `MirrorTimerStart`, `MirrorTimerPause` and `MirrorTimerStop` in the order the server
    /// sent them on `MirrorTimerChannel`.
    pub fn receive_mirror_timers(mut self) -> Self {
        self.relays.push(install_mirror_timer_relay);
        self
    }

    /// The six group messages in their reliable ordered `GroupChannel` send order: the
    /// roster must arrive before the member states that follow it, or the states of new
    /// members are dropped and, sent only on change, never repeated.
    pub fn receive_group(mut self) -> Self {
        self.relays.push(install_group_relay);
        self
    }

    /// All five loot messages in their reliable ordered `LootChannel` send order.
    pub fn receive_loot(mut self) -> Self {
        self.relays.push(install_loot_relay);
        self
    }

    /// All three merchant replies in their reliable ordered `MerchantChannel` send order.
    pub fn receive_merchant(mut self) -> Self {
        self.relays.push(install_merchant_relay);
        self
    }

    /// `PetSpells` and `PetClearSpells` in their `CombatChannel` send order: a dismiss and
    /// call in one frame must leave the new bar, not the clear.
    pub fn receive_pet_bar(mut self) -> Self {
        self.relays.push(install_pet_bar_relay);
        self
    }

    /// Receiving mailbox traffic in its reliable ordered channel order.
    pub fn receive_mail(mut self) -> Self {
        self.relays.push(install_mail_relay);
        self
    }

    /// Preserve lifecycle order across all four types on EncounterChannel.
    pub fn receive_encounters(mut self) -> Self {
        self.relays.push(install_encounter_relay);
        self
    }

    /// Full Guides and clock-only updates in their InstanceChannel send order.
    pub fn receive_adventure_guide(mut self) -> Self {
        self.relays.push(install_adventure_guide_relay);
        self
    }

    /// Catalog pages, full snapshots, earned alerts and deltas retain their shared
    /// AchievementChannel order.
    pub fn receive_achievements(mut self) -> Self {
        self.relays.push(install_achievement_relay);
        self
    }

    pub fn connect(self, server_addr: SocketAddr, client_id: u64) -> Result<NetworkBridge, String> {
        NetworkBridge::start(server_addr, client_id, self.relays)
    }
}

/// Joinable network worker; the caller polls owned events without owning a Bevy world.
pub struct NetworkBridge {
    commands: Sender<Command>,
    wake: network::UdpWake,
    events: Receiver<Event>,
    worker: Option<JoinHandle<Result<(), String>>>,
    round_trip_time_nanos: Arc<AtomicU64>,
}

impl NetworkBridge {
    /// Account/roster flow. Use `BridgeConfig` to subscribe to additional protocol types.
    pub fn connect(server_addr: SocketAddr, client_id: u64) -> Result<Self, String> {
        Self::account_config().connect(server_addr, client_id)
    }

    /// The types the account/roster flow subscribes to.
    pub fn account_config() -> BridgeConfig {
        BridgeConfig::new()
            .receive::<LoginResponse>()
            .receive::<RegisterResponse>()
            .receive::<ForcedDisconnect>()
            .receive::<CharacterListUpdate>()
            .receive::<CreateCharacterResponse>()
            .receive::<DeleteCharacterResponse>()
            .receive::<EnterWorldResponse>()
            // Character select game modes and survival characters.
            .receive::<protocol::GameModeList>()
            .receive::<protocol::GameModeCharacterList>()
            .receive::<protocol::SurvivalCreateCharacterResponse>()
            .receive::<protocol::SurvivalRoster>()
            .receive::<protocol::SurvivalPrestigeRoster>()
            .receive::<protocol::SurvivalSession>()
            // Survival skills and ability outcomes of the survivor in its world.
            .receive::<protocol::SurvivalSkills>()
            .receive::<protocol::SurvivalAbilityResult>()
            // Survival combat: the survivor's action bar, ammunition, noise, held attacks.
            .receive::<protocol::SurvivalActionBar>()
            .receive::<protocol::SurvivalAmmo>()
            .receive::<protocol::SurvivalNoise>()
            .receive::<protocol::SurvivalCombatError>()
            // Survival condition, local interior state and group members' ring values.
            .receive::<protocol::SurvivalStatus>()
            .receive::<protocol::SurvivalInteriorState>()
            .receive::<protocol::SurvivalPartyNeeds>()
            // Survival item weights and the survivor's load.
            .receive::<protocol::SurvivalItemInfo>()
            .receive::<protocol::SurvivalLoad>()
            // A survival world's own clock and weather, and the survivor's carried lights.
            .receive::<protocol::SurvivalClock>()
            .receive::<protocol::SurvivalLightStatus>()
            .receive::<protocol::SurvivalFootprints>()
            // Survival world events: the radio forecast, the events under way, the
            // survivor's shelter, lightning strikes nearby.
            .receive::<protocol::WorldEventForecast>()
            .receive::<protocol::WorldEventState>()
            .receive::<protocol::SurvivalShelter>()
            .receive::<protocol::SurvivalLightningStrike>()
            .receive::<protocol::WorldEventNews>()
            .receive::<protocol::SurvivalFlood>()
            .receive::<protocol::SurvivalDouseRefused>()
            // Survival injuries and infections, a Medic's triage, corpse stashes.
            .receive::<protocol::SurvivalHealth>()
            .receive::<protocol::SurvivalTriage>()
            .receive::<protocol::SurvivalCorpseStashes>()
            // Survival horde warnings: the radio report, moans within earshot, its end.
            .receive::<protocol::HordeWarning>()
            .receive::<protocol::HordeNearby>()
            .receive::<protocol::HordeEnded>()
            // Survival story radio, ContributionCollectionFrame, chapter toast and prestige.
            .receive::<protocol::SurvivalRadio>()
            .receive::<protocol::SurvivalContributionCollector>()
            .receive::<protocol::SurvivalContributionCollectorClosed>()
            .receive::<protocol::SurvivalContributionResult>()
            .receive::<protocol::SurvivalPrestigeOffer>()
            .receive::<protocol::SurvivalPrestigeRefused>()
            .receive::<protocol::SurvivalPrestigeResult>()
            .receive::<protocol::SurvivalStoryChapterEnded>()
            .receive::<protocol::SurvivalStoryPois>()
            .receive::<protocol::SurvivalStormwindGate>()
            .receive::<protocol::SurvivalLegacyJournal>()
            // Survival searches and crafts, container contents, recipes and stations.
            .receive::<protocol::SurvivalActionProgress>()
            .receive::<protocol::SurvivalContainerContents>()
            .receive::<protocol::SurvivalContainerSlotRemoved>()
            .receive::<protocol::SurvivalContainerClosed>()
            .receive::<protocol::SurvivalContainerFailed>()
            .receive::<protocol::SurvivalRecipeList>()
            .receive::<protocol::SurvivalStationsNearby>()
            .receive::<protocol::SurvivalCraftResult>()
            // Survival bases: build list, claims and structures in view, builds and repairs,
            // refusals, the base panel and its storage.
            .receive::<protocol::SurvivalBuildList>()
            .receive::<protocol::SurvivalClaims>()
            .receive::<protocol::SurvivalStructures>()
            .receive::<protocol::SurvivalBuildProgress>()
            .receive::<protocol::SurvivalBuildResult>()
            .receive::<protocol::SurvivalPlacementCheckResult>()
            .receive::<protocol::SurvivalStructureRefused>()
            .receive::<protocol::SurvivalStructureOpened>()
            .receive::<protocol::SurvivalStorageContents>()
            .receive::<protocol::SurvivalStorageClosed>()
            // Roofs and heights: the structure shapes and the survivor's lookout.
            .receive::<protocol::SurvivalStructureShapes>()
            .receive::<protocol::SurvivalLookout>()
            // Survival farming and fishing: plots, field work, the fishing cast and its reel.
            .receive::<protocol::SurvivalFarmPlot>()
            .receive::<protocol::SurvivalWorldFieldPlot>()
            .receive::<protocol::SurvivalFieldWorkProgress>()
            .receive::<protocol::SurvivalFieldWorkFailed>()
            .receive::<protocol::SurvivalFishing>()
            .receive::<protocol::SurvivalReelTension>()
            // Survival traders, mission givers and bot survivors; barter, missions and
            // rescues; the survivor's vehicle, its cargo and its repairs.
            .receive::<protocol::SurvivalNpcDialog>()
            .receive::<protocol::SurvivalNpcResult>()
            .receive::<protocol::SurvivalNpcClosed>()
            .receive::<protocol::SurvivalBarterState>()
            .receive::<protocol::SurvivalBarterFailed>()
            .receive::<protocol::SurvivalBarterClosed>()
            .receive::<protocol::SurvivalMissionDetail>()
            .receive::<protocol::SurvivalMissionLog>()
            .receive::<protocol::SurvivalMissionResult>()
            .receive::<protocol::SurvivalRescueAlert>()
            .receive::<protocol::SurvivalRescueEnded>()
            .receive::<protocol::SurvivalVehicleState>()
            .receive::<protocol::SurvivalVehicleGone>()
            .receive::<protocol::SurvivalVehicleCargo>()
            .receive::<protocol::SurvivalVehicleFailed>()
            .receive::<protocol::SurvivalVehicleProgress>()
            .receive::<protocol::SurvivalHelm>()
            .receive::<protocol::SurvivalBoatRepair>()
            .receive::<protocol::SurvivalBoatError>()
            // Survival wood gathering: felling a tree on the cast bar and its refusals.
            .receive::<protocol::SurvivalWoodcuttingProgress>()
            .receive::<protocol::SurvivalWoodcuttingFailed>()
            .receive::<protocol::SurvivalTrees>()
            .receive::<LoadTerrain>()
            .receive::<NewWorld>()
            // The realm's game time for the sky's time of day.
            .receive::<protocol::LoginSetTimeSpeed>()
            .receive::<TransferAborted>()
            // Quest log for the quest log, the objective tracker and the map quest areas;
            // quest giver markers; the quest giver dialog pages and turn-in results.
            .receive::<QuestLogSnapshot>()
            .receive::<protocol::WorldQuestAvailability>()
            .receive::<QuestLogUpdate>()
            .receive::<QuestGiverStatusMultiple>()
            .receive::<QuestFailed>()
            .receive::<protocol::QuestGiverQuestList>()
            .receive::<protocol::QuestGiverQuestDetails>()
            .receive::<protocol::QuestGiverRequestItems>()
            .receive::<protocol::QuestGiverOfferReward>()
            .receive::<protocol::QuestGiverQuestComplete>()
            .receive::<protocol::QuestShareOffer>()
            .receive::<protocol::QuestPushResult>()
            // Dungeon difficulty and saved instances for the entrance difficulty bar.
            .receive::<DungeonDifficultySet>()
            .receive::<shared::protocol::WorldServerInfo>()
            .receive::<shared::protocol::RaidDifficultySet>()
            .receive::<InstanceInfo>()
            .receive::<protocol::DungeonProgress>()
            .receive::<protocol::ChallengeSnapshot>()
            .receive::<protocol::MythicPlusPageSnapshot>()
            .receive_adventure_guide()
            .receive::<protocol::RenownSnapshot>()
            .receive::<protocol::TradingPostSnapshot>()
            .receive::<protocol::PartyKeystoneSnapshot>()
            .receive::<protocol::ScenarioProgress>()
            .receive_encounters()
            .receive_achievements()
            // Server-driven breath, fatigue and feign-death bars.
            .receive_mirror_timers()
            .receive_loot()
            .receive_mail()
            // Player trade: one message type, so channel order is kept.
            .receive::<protocol::TradeStateUpdate>()
            .receive::<protocol::FollowerDungeons>()
            .receive::<protocol::LfgStateUpdate>()
            // Owner-only death state, corpse and graveyard coordinates.
            .receive::<protocol::DeathStateUpdate>()
            .receive::<protocol::ResurrectionOffer>()
            .receive::<protocol::SummonRequest>()
            .receive::<protocol::ProfessionSnapshot>()
            .receive::<protocol::RecipeLearned>()
            .receive::<protocol::CraftingOperationStateUpdate>()
            .receive::<protocol::ProfessionConcentrationUpdate>()
            .receive::<protocol::ProfessionSpecializationStateUpdate>()
            .receive::<protocol::CraftingOrderStateUpdate>()
            .receive::<protocol::CollectionStateUpdate>()
            .receive::<protocol::PetJournalDetailsUpdate>()
            .receive::<protocol::WildPetBattleUpdate>()
            .receive::<protocol::PetBattleQueueUpdate>()
            .receive::<protocol::PvpStateUpdate>()
            .receive::<protocol::FriendsStateUpdate>()
            .receive::<protocol::WhoStateUpdate>()
            .receive::<protocol::CurrencyStateUpdate>()
            // CalendarFrame displays the authoritative event snapshot.
            .receive::<protocol::CalendarStateUpdate>()
            .receive::<protocol::TrainerList>()
            .receive::<protocol::TrainerBuyFailed>()
            // Spellbook, action bar and casting.
            .receive_talents()
            .receive::<ActionBarSnapshot>()
            .receive::<SpellCooldownUpdate>()
            .receive::<protocol::SpellChargesUpdate>()
            .receive::<protocol::SpellCostSnapshot>()
            .receive::<CastFailed>()
            .receive::<CombatLogEvent>()
            // Server-computed damage meter sessions.
            .receive::<DamageMeterSnapshot>()
            .receive::<ThreatUpdate>()
            // The XP bar values after enter world, every gain and every level-up.
            .receive::<protocol::PlayerXpUpdate>()
            .receive::<protocol::LogXpGain>()
            // Melee swing outcomes and resolved casts of every replicated unit, for
            // combat animations and spell visuals.
            .receive::<CombatEvent>()
            .receive::<SpellGo>()
            .receive::<SpellFailure>()
            // Auto-attack starts and stops of every replicated unit.
            .receive::<AttackStart>()
            .receive::<AttackStopped>()
            // NPC interaction, the merchant frame and the bags it sells from.
            .receive::<InteractionOpened>()
            .receive::<InteractionFailed>()
            .receive::<InteractionClosed>()
            .receive::<protocol::TaxiMap>()
            .receive::<protocol::TaxiNodeDiscovered>()
            .receive::<protocol::TaxiFailed>()
            .receive::<protocol::AuctionHouseOpened>()
            .receive::<protocol::AuctionBrowseResults>()
            .receive::<protocol::AuctionSearchResults>()
            .receive::<protocol::AuctionInventorySnapshot>()
            .receive::<protocol::OwnedAuctionListResponse>()
            .receive::<protocol::BidAuctionListResponse>()
            .receive::<protocol::AuctionOperationResponse>()
            .receive_merchant()
            .receive::<InventorySnapshot>()
            .receive::<EquipmentSnapshot>()
            .receive::<InventoryDelta>()
            .receive::<InventoryError>()
            .receive::<DurabilityStateUpdate>()
            .receive::<RestStateUpdate>()
            // Faction standings for the Reputation pane, after enter world and every change.
            .receive::<protocol::ReputationStateUpdate>()
            // Unit tooltip data and the account's appearance collection (unit-tooltip.md).
            .receive::<protocol::CreatureTooltip>()
            .receive::<protocol::AppearanceCollectionUpdate>()
            .receive::<protocol::TransmogState>()
            .receive::<protocol::TransmogFailed>()
            .receive::<protocol::TransmogOutfitFailed>()
            .receive::<protocol::MountJournalUpdate>()
            .receive::<protocol::ToyCollectionUpdate>()
            .receive::<protocol::ToyResult>()
            .receive::<protocol::HousingReply>()
            // Bank and guild bank contents, logs and refusals (bank-frame.md).
            .receive::<protocol::PetStableContents>()
            .receive::<protocol::PetStableFailed>()
            .receive::<protocol::BankContents>()
            .receive::<protocol::BankFailed>()
            .receive::<protocol::GuildBankContents>()
            .receive::<protocol::GuildBankLog>()
            .receive::<protocol::GuildBankFailed>()
            .receive::<protocol::GuildRanksState>()
            .receive::<protocol::GuildEventLog>()
            .receive::<protocol::GuildNewsState>()
            .receive::<protocol::GuildInvitation>()
            .receive::<protocol::GuildInviteResponse>()
            .receive::<protocol::GuildAcceptInviteResponse>()
            .receive::<protocol::GuildStateUpdate>()
            .receive::<protocol::GuildCharterReply>()
            .receive::<protocol::GuildTabardReply>()
            // Chat lines for the chat frame.
            .receive_chat()
            .receive::<protocol::CreatureTextSound>()
            // Players' social emotes, played on their models.
            .receive::<protocol::EmoteEvent>()
            .receive::<protocol::UnitEmoteEvent>()
            // Party/raid roster, member states, invites and results (group-frames.md).
            .receive_group()
            // The owner's pet action bar and its removal.
            .receive_pet_bar()
    }

    fn start(
        server_addr: SocketAddr,
        client_id: u64,
        relays: Vec<fn(&mut App, Sender<Event>)>,
    ) -> Result<Self, String> {
        let readiness = network::UdpReadiness::new()
            .map_err(|error| format!("create network wake source: {error}"))?;
        let wake = readiness.waker();
        let (commands, incoming) = mpsc::channel();
        let (outgoing, events) = mpsc::channel();
        let round_trip_time_nanos = Arc::new(AtomicU64::new(0));
        let worker_rtt = Arc::clone(&round_trip_time_nanos);
        let worker = thread::Builder::new()
            .name("godot-network".into())
            .spawn(move || {
                run_worker(
                    incoming,
                    outgoing,
                    server_addr,
                    client_id,
                    relays,
                    worker_rtt,
                    readiness,
                )
            })
            .map_err(|error| format!("failed to spawn network worker: {error}"))?;
        Ok(Self {
            commands,
            wake,
            events,
            worker: Some(worker),
            round_trip_time_nanos,
        })
    }

    /// Lightyear's measured ping estimate, or `None` until a nonzero RTT sample exists.
    pub fn round_trip_time(&self) -> Option<Duration> {
        let nanos = self.round_trip_time_nanos.load(Ordering::Relaxed);
        (nanos > 0).then(|| Duration::from_nanos(nanos))
    }

    /// Sends an owned registered `shared` message on its registered protocol channel.
    /// The worker buffers outgoing messages until Netcode establishes a connection.
    pub fn send<M: network::Message, C: network::Channel>(&self, message: M) -> Result<(), String> {
        self.enqueue(move |world| {
            let mut sender = world
                .query::<&mut MessageSender<M>>()
                .single_mut(world)
                .unwrap_or_else(|error| {
                    panic!("missing sender for {}: {error}", std::any::type_name::<M>())
                });
            if std::any::TypeId::of::<M>() == std::any::TypeId::of::<protocol::TradingPostRequest>()
            {
                eprintln!("TP_DELIVERY_WORKER_SEND");
            }
            sender.send::<C>(message);
        })
    }

    fn enqueue(&self, command: impl FnOnce(&mut World) + Send + 'static) -> Result<(), String> {
        if self.worker.is_none() {
            return Err("network worker already stopped".into());
        }
        self.commands
            .send(Command::Apply(Box::new(command)))
            .map_err(|_| "network worker command queue disconnected")?;
        self.notify_worker()
    }

    /// Request Netcode disconnect; keep polling to observe the server/transport outcome.
    pub fn disconnect(&self) -> Result<(), String> {
        self.enqueue(|world| {
            let entity = world
                .query_filtered::<Entity, With<client_network::NetcodeClient>>()
                .single(world)
                .unwrap_or_else(|error| panic!("expected one Netcode client: {error}"));
            world.trigger(client_network::Disconnect { entity });
        })
    }

    /// Drain all currently delivered events in FIFO order; never synthesizes auth success.
    pub fn drain_events(&mut self) -> Result<Vec<Event>, String> {
        let mut events = Vec::new();
        loop {
            match self.events.try_recv() {
                Ok(event) => events.push(event),
                Err(TryRecvError::Empty) => return Ok(events),
                Err(TryRecvError::Disconnected) if self.worker.is_none() => return Ok(events),
                Err(TryRecvError::Disconnected) => {
                    self.join_worker()?;
                    return Ok(events);
                }
            }
        }
    }

    fn join_worker(&mut self) -> Result<(), String> {
        let Some(worker) = self.worker.take() else {
            return Ok(());
        };
        worker.join().map_err(describe_panic)?
    }

    /// Stop and join; dropping queued old connection events/identities is host responsibility.
    pub fn stop(&mut self) -> Result<(), String> {
        if self.worker.is_none() {
            return Ok(());
        }
        let wake = if self.commands.send(Command::Stop).is_ok() {
            self.notify_worker()
        } else {
            Ok(())
        };
        let result = self.join_worker();
        while self.events.try_recv().is_ok() {}
        result.and(wake)
    }

    fn notify_worker(&self) -> Result<(), String> {
        self.wake
            .notify()
            .map_err(|error| format!("wake network worker: {error}"))
    }
}

impl Drop for NetworkBridge {
    fn drop(&mut self) {
        if let Err(error) = self.stop() {
            eprintln!("network worker shutdown failed: {error}");
        }
    }
}

fn run_worker(
    commands: Receiver<Command>,
    events: Sender<Event>,
    server_addr: SocketAddr,
    client_id: u64,
    relays: Vec<fn(&mut App, Sender<Event>)>,
    round_trip_time_nanos: Arc<AtomicU64>,
    mut readiness: network::UdpReadiness,
) -> Result<(), String> {
    battleground_trace::configure()?;
    let mut app = client_app();
    for relay in relays {
        relay(&mut app, events.clone());
    }
    install_lifecycle(&mut app, events.clone());
    install_replication(&mut app, events.clone());
    let connection = connect_transport(app.world_mut(), server_addr, client_id)?;
    app.finish();
    app.cleanup();
    let schema = Schema::from_world(app.world())?;
    events
        .send(Event::ReplicationStarted(schema))
        .map_err(|_| "host event receiver closed")?;
    let started = Instant::now();
    let mut last_rtt_sample = started;
    while apply_commands(app.world_mut(), &commands)? {
        app.update();
        let now = Instant::now();
        if now.saturating_duration_since(last_rtt_sample) >= LINK_RTT_SAMPLE_INTERVAL {
            let nanos = read_link_rtt(app.world_mut())
                .map_or(0, |rtt| rtt.as_nanos().min(u128::from(u64::MAX)) as u64);
            round_trip_time_nanos.store(nanos, Ordering::Relaxed);
            last_rtt_sample = now;
        }
        if let Some(exit) = app.should_exit() {
            return match exit {
                AppExit::Success => Ok(()),
                AppExit::Error(code) => Err(format!("network application exited with {code}")),
            };
        }
        // Retransmits, pings and Netcode's handshake still need a maintenance deadline
        // even if the host does not enqueue and the socket is quiet.
        let timeout = next_tick_delay(started.elapsed());
        let socket = app
            .world()
            .get::<network::UdpIo>(connection)
            .and_then(network::UdpIo::socket);
        readiness
            .wait(socket, timeout)
            .map_err(|error| format!("wait for network I/O: {error}"))?;
    }
    Ok(())
}

/// Lightyear's PingPlugin updates `Link.stats.rtt` from measured pongs and packet ACKs.
fn read_link_rtt(world: &mut World) -> Option<Duration> {
    let mut links = world.query::<&network::Link>();
    links
        .iter(world)
        .next()
        .map(|link| link.stats.rtt)
        .filter(|rtt| !rtt.is_zero())
}

/// Lightyear client with replicon's receive side replaced by `replica`: lightyear's backend
/// adds replicon's `ClientPlugin` and applies replication into this world, which the host
/// never reads. Lightyear prediction rolls back that world and needs replicon's client; the
/// host predicts the local player itself. Replication rules, channels and the protocol hash
/// are unchanged: they come from lightyear's shared plugins and `shared::ProtocolPlugin`.
fn client_app() -> App {
    let mut app = App::new();
    app.set_error_handler(protocol::defer_lightyear_protocol_check);
    app.add_plugins(MinimalPlugins.build().disable::<ScheduleRunnerPlugin>());
    app.add_plugins(StatesPlugin);
    app.add_plugins(
        client_network::ClientPlugins {
            tick_duration: SIMULATION_INTERVAL,
        }
        .build()
        .disable::<LightyearRepliconClientBackend>()
        .disable::<lightyear::prediction::plugin::PredictionPlugin>(),
    );
    app.add_plugins(shared::ProtocolPlugin);
    app.add_systems(
        PreUpdate,
        battleground_trace::record_socket_receive
            .after(lightyear::link::LinkReceiveSystems::BufferToLink)
            .before(lightyear::prelude::ConnectionSystems::Receive)
            .run_if(battleground_trace::enabled),
    );
    app
}

fn connect_transport(
    world: &mut World,
    server_addr: SocketAddr,
    client_id: u64,
) -> Result<Entity, String> {
    let timeout = network_timeout(std::env::var_os("GAME_ENGINE_TEST_TIMEOUT_SECS"))?;
    let auth = network::Authentication::Manual {
        server_addr,
        client_id,
        private_key: [0; 32],
        protocol_id: 0,
    };
    let netcode = client_network::NetcodeClient::new(
        auth,
        client_network::NetcodeConfig {
            client_timeout_secs: timeout.map_or(CLIENT_TIMEOUT_SECS, |seconds| seconds as i32),
            ..default()
        },
    )
    .map_err(|error| format!("failed to construct Netcode client: {error}"))?;
    let entity = world
        .spawn((
            network::LocalAddr(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0)),
            network::PeerAddr(server_addr),
            network::UdpIo::default(),
            netcode,
        ))
        .id();
    world.trigger(client_network::Connect { entity });
    Ok(entity)
}

/// An explicit private-test timeout applies to the connect token.
fn network_timeout(value: Option<std::ffi::OsString>) -> Result<Option<u64>, String> {
    let Some(value) = value else { return Ok(None) };
    let seconds = value
        .into_string()
        .map_err(|_| "network test timeout is not UTF-8")?
        .parse::<u64>()
        .map_err(|error| format!("invalid network test timeout: {error}"))?;
    if seconds == 0 || seconds > i32::MAX as u64 {
        return Err("network test timeout must be between 1 and 2147483647 seconds".into());
    }
    Ok(Some(seconds))
}

fn install_lifecycle(app: &mut App, events: Sender<Event>) {
    app.add_systems(
        PostUpdate,
        move |verified: Query<(), Added<protocol::ProtocolVerified>>,
              rejected: Query<&protocol::ProtocolRejected, Added<protocol::ProtocolRejected>>,
              disconnected: Query<
            (
                &client_network::Disconnected,
                &client_network::NetcodeClient,
            ),
            Added<client_network::Disconnected>,
        >| {
            for () in &verified {
                events
                    .send(Event::Connected)
                    .expect("host event receiver closed");
            }
            for protocol::ProtocolRejected(reason) in &rejected {
                events
                    .send(Event::ProtocolRejected(reason.clone()))
                    .expect("host event receiver closed");
            }
            for (state, client) in &disconnected {
                use lightyear::netcode::client::ClientState;
                let timed_out = matches!(
                    client.inner.state(),
                    ClientState::ConnectionRequestTimedOut | ClientState::ChallengeResponseTimedOut
                );
                let reason = if timed_out {
                    Some(HANDSHAKE_TIMEOUT_REASON.to_owned())
                } else {
                    state.reason.clone()
                };
                battleground_trace::record_disconnect(reason.as_deref(), timed_out);
                events
                    .send(Event::Disconnected(reason))
                    .expect("host event receiver closed");
            }
        },
    );
}

/// Nothing reaches the host from a connection whose protocol was rejected, during the
/// grace before the link drops.
fn protocol_not_rejected(rejected: Query<(), With<protocol::ProtocolRejected>>) -> bool {
    rejected.is_empty()
}

fn install_relay<M: network::Message>(app: &mut App, events: Sender<Event>) {
    app.add_systems(
        Update,
        (move |mut receivers: Query<&mut MessageReceiver<M>>| {
            for mut receiver in &mut receivers {
                for message in receiver.receive() {
                    if let Some(snapshot) = (&message as &dyn std::any::Any)
                        .downcast_ref::<protocol::TradingPostSnapshot>()
                    {
                        eprintln!(
                            "TP_DELIVERY_WORKER_RECV full={} rows={} tender={}",
                            snapshot.catalog_complete,
                            snapshot.items.len(),
                            snapshot.tender
                        );
                    }
                    battleground_trace::record_relay(&message);
                    events
                        .send(Event::Message(ProtocolMessage(Box::new(message))))
                        .expect("host event receiver closed");
                }
            }
        })
        .run_if(protocol_not_rejected),
    );
}

fn install_chat_relay(app: &mut App, events: Sender<Event>) {
    app.add_systems(
        Update,
        (move |mut lines: Query<&mut MessageReceiver<ChatMessage>>,
               mut history: Query<&mut MessageReceiver<protocol::ChatHistoryResponse>>| {
            let mut received = Vec::new();
            for mut receiver in &mut lines {
                received.extend(receiver.receive_with_tick().map(|message| {
                    #[cfg(debug_assertions)]
                    if matches!(
                        message.data.channel,
                        protocol::ChatType::Guild | protocol::ChatType::Officer
                    ) {
                        eprintln!(
                            "GUILD_CHAT_WORKER_RECEIVE id={:?} message={:?}",
                            message.message_id, message.data
                        );
                    }
                    (message.message_id, ProtocolMessage(Box::new(message.data)))
                }));
            }
            for mut receiver in &mut history {
                received.extend(
                    receiver.receive_with_tick().map(|message| {
                        (message.message_id, ProtocolMessage(Box::new(message.data)))
                    }),
                );
            }
            received.sort_by_key(|(id, _)| *id);
            for (_, message) in received {
                events
                    .send(Event::Message(message))
                    .expect("host event receiver closed");
            }
        })
        .run_if(protocol_not_rejected),
    );
}

/// One relay preserves the server's config lifecycle across typed receiver buffers.
fn install_talent_relay(app: &mut App, events: Sender<Event>) {
    use protocol::{TraitCommitResult, TraitConfigSnapshot, TraitLoadoutsSnapshot};
    app.add_systems(
        Update,
        (move |mut known: Query<&mut MessageReceiver<KnownSpellsSnapshot>>,
               mut learned: Query<&mut MessageReceiver<SpellsLearned>>,
               mut unlearned: Query<&mut MessageReceiver<SpellsUnlearned>>,
               mut specs: Query<&mut MessageReceiver<SpecializationChanged>>,
               mut snapshots: Query<&mut MessageReceiver<TraitConfigSnapshot>>,
               mut results: Query<&mut MessageReceiver<TraitCommitResult>>,
               mut loadouts: Query<&mut MessageReceiver<TraitLoadoutsSnapshot>>| {
            let mut received = Vec::new();
            macro_rules! drain {
                ($receivers:ident) => {
                    for mut receiver in &mut $receivers {
                        received.extend(receiver.receive_with_tick().map(|message| {
                            (message.message_id, ProtocolMessage(Box::new(message.data)))
                        }));
                    }
                };
            }
            drain!(known);
            drain!(learned);
            drain!(unlearned);
            drain!(specs);
            drain!(snapshots);
            drain!(results);
            drain!(loadouts);
            received.sort_by_key(|(id, _)| *id);
            for (_, message) in received {
                events
                    .send(Event::Message(message))
                    .expect("host event receiver closed");
            }
        })
        .run_if(protocol_not_rejected),
    );
}

fn install_achievement_relay(app: &mut App, events: Sender<Event>) {
    app.add_systems(
        Update,
        (move |mut pages: Query<&mut MessageReceiver<protocol::AchievementCatalogPage>>,
               mut updates: Query<&mut MessageReceiver<protocol::AchievementStateUpdate>>,
               mut deltas: Query<&mut MessageReceiver<protocol::AchievementDelta>>| {
            let mut received = Vec::new();
            for mut receiver in &mut pages {
                received.extend(
                    receiver.receive_with_tick().map(|message| {
                        (message.message_id, ProtocolMessage(Box::new(message.data)))
                    }),
                );
            }
            for mut receiver in &mut updates {
                received.extend(
                    receiver.receive_with_tick().map(|message| {
                        (message.message_id, ProtocolMessage(Box::new(message.data)))
                    }),
                );
            }
            for mut receiver in &mut deltas {
                received.extend(
                    receiver.receive_with_tick().map(|message| {
                        (message.message_id, ProtocolMessage(Box::new(message.data)))
                    }),
                );
            }
            received.sort_by_key(|(id, _)| *id);
            for (_, message) in received {
                events
                    .send(Event::Message(message))
                    .expect("host event receiver closed");
            }
        })
        .run_if(protocol_not_rejected),
    );
}

/// A full Guide and its clock-only updates in `InstanceChannel` send order: a clock
/// overtaking the snapshot sent before it would be overwritten by the older time.
fn install_adventure_guide_relay(app: &mut App, events: Sender<Event>) {
    app.add_systems(
        Update,
        (move |mut snapshots: Query<&mut MessageReceiver<protocol::AdventureGuideSnapshot>>,
               mut clocks: Query<&mut MessageReceiver<protocol::AdventureGuideClock>>| {
            let mut received = Vec::new();
            for mut receiver in &mut snapshots {
                received.extend(
                    receiver.receive_with_tick().map(|message| {
                        (message.message_id, ProtocolMessage(Box::new(message.data)))
                    }),
                );
            }
            for mut receiver in &mut clocks {
                received.extend(
                    receiver.receive_with_tick().map(|message| {
                        (message.message_id, ProtocolMessage(Box::new(message.data)))
                    }),
                );
            }
            received.sort_by_key(|(id, _)| *id);
            for (_, message) in received {
                events
                    .send(Event::Message(message))
                    .expect("host event receiver closed");
            }
        })
        .run_if(protocol_not_rejected),
    );
}

/// One relay for the three mirror timer types, sorted by their `MirrorTimerChannel` message
/// id: a receiver per type would hand one frame's messages over in system order, so a stop
/// could overtake the start sent before it.
fn install_mirror_timer_relay(app: &mut App, events: Sender<Event>) {
    app.add_systems(
        Update,
        (move |mut starts: Query<&mut MessageReceiver<MirrorTimerStart>>,
               mut pauses: Query<&mut MessageReceiver<MirrorTimerPause>>,
               mut stops: Query<&mut MessageReceiver<MirrorTimerStop>>| {
            let mut received = Vec::new();
            for mut receiver in &mut starts {
                received.extend(
                    receiver.receive_with_tick().map(|message| {
                        (message.message_id, ProtocolMessage(Box::new(message.data)))
                    }),
                );
            }
            for mut receiver in &mut pauses {
                received.extend(
                    receiver.receive_with_tick().map(|message| {
                        (message.message_id, ProtocolMessage(Box::new(message.data)))
                    }),
                );
            }
            for mut receiver in &mut stops {
                received.extend(
                    receiver.receive_with_tick().map(|message| {
                        (message.message_id, ProtocolMessage(Box::new(message.data)))
                    }),
                );
            }
            received.sort_by_key(|(id, _)| *id);
            for (_, message) in received {
                events
                    .send(Event::Message(message))
                    .expect("host event receiver closed");
            }
        })
        .run_if(protocol_not_rejected),
    );
}

/// A single relay preserves order across message types sharing `GroupChannel`.
fn install_group_relay(app: &mut App, events: Sender<Event>) {
    use protocol::{
        GroupAssistants, GroupCommandResponse, GroupCountdownUpdate, GroupInviteCancelled,
        GroupInvitePrompt, GroupMemberStates, GroupRosterSnapshot, MinimapPing, RaidTargetIcons,
        ReadyCheckUpdate,
    };
    app.add_systems(
        Update,
        (move |mut rosters: Query<&mut MessageReceiver<GroupRosterSnapshot>>,
               mut states: Query<&mut MessageReceiver<GroupMemberStates>>,
               mut prompts: Query<&mut MessageReceiver<GroupInvitePrompt>>,
               mut cancels: Query<&mut MessageReceiver<GroupInviteCancelled>>,
               mut checks: Query<&mut MessageReceiver<ReadyCheckUpdate>>,
               mut responses: Query<&mut MessageReceiver<GroupCommandResponse>>,
               mut raid_targets: Query<&mut MessageReceiver<RaidTargetIcons>>,
               mut pings: Query<&mut MessageReceiver<MinimapPing>>,
               mut countdowns: Query<&mut MessageReceiver<GroupCountdownUpdate>>,
               mut assistants: Query<&mut MessageReceiver<GroupAssistants>>| {
            let mut received = Vec::new();
            macro_rules! drain {
                ($receivers:ident) => {
                    for mut receiver in &mut $receivers {
                        received.extend(receiver.receive_with_tick().map(|message| {
                            (message.message_id, ProtocolMessage(Box::new(message.data)))
                        }));
                    }
                };
            }
            drain!(rosters);
            drain!(states);
            drain!(prompts);
            drain!(cancels);
            drain!(checks);
            drain!(responses);
            drain!(raid_targets);
            drain!(pings);
            drain!(countdowns);
            drain!(assistants);
            received.sort_by_key(|(id, _)| *id);
            for (_, message) in received {
                events
                    .send(Event::Message(message))
                    .expect("host event receiver closed");
            }
        })
        .run_if(protocol_not_rejected),
    );
}

/// A single relay preserves order across message types sharing `LootChannel`.
fn install_loot_relay(app: &mut App, events: Sender<Event>) {
    use protocol::{
        CorpseLootable, GroupLootRoll, LootClosed, LootFailed, LootResponse, LootSlotRemoved,
    };
    app.add_systems(
        Update,
        (move |mut lootable: Query<&mut MessageReceiver<CorpseLootable>>,
               mut opened: Query<&mut MessageReceiver<LootResponse>>,
               mut removed: Query<&mut MessageReceiver<LootSlotRemoved>>,
               mut closed: Query<&mut MessageReceiver<LootClosed>>,
               mut failed: Query<&mut MessageReceiver<LootFailed>>,
               mut group_rolls: Query<&mut MessageReceiver<GroupLootRoll>>| {
            let mut received = Vec::new();
            macro_rules! drain {
                ($receivers:ident) => {
                    for mut receiver in &mut $receivers {
                        received.extend(receiver.receive_with_tick().map(|message| {
                            (message.message_id, ProtocolMessage(Box::new(message.data)))
                        }));
                    }
                };
            }
            drain!(lootable);
            drain!(opened);
            drain!(removed);
            drain!(closed);
            drain!(failed);
            drain!(group_rolls);
            received.sort_by_key(|(id, _)| *id);
            for (_, message) in received {
                events
                    .send(Event::Message(message))
                    .expect("host event receiver closed");
            }
        })
        .run_if(protocol_not_rejected),
    );
}

/// A single relay preserves order across message types sharing `MerchantChannel`.
fn install_merchant_relay(app: &mut App, events: Sender<Event>) {
    app.add_systems(
        Update,
        (move |mut inventories: Query<&mut MessageReceiver<VendorInventory>>,
               mut buybacks: Query<&mut MessageReceiver<BuybackList>>,
               mut failures: Query<&mut MessageReceiver<MerchantFailed>>| {
            let mut received = Vec::new();
            macro_rules! drain {
                ($receivers:ident) => {
                    for mut receiver in &mut $receivers {
                        received.extend(receiver.receive_with_tick().map(|message| {
                            (message.message_id, ProtocolMessage(Box::new(message.data)))
                        }));
                    }
                };
            }
            drain!(inventories);
            drain!(buybacks);
            drain!(failures);
            received.sort_by_key(|(id, _)| *id);
            for (_, message) in received {
                events
                    .send(Event::Message(message))
                    .expect("host event receiver closed");
            }
        })
        .run_if(protocol_not_rejected),
    );
}

fn install_encounter_relay(app: &mut App, events: Sender<Event>) {
    use protocol::{
        EncounterDisengageUnit, EncounterEnd, EncounterEngageUnit, EncounterStart,
        EncounterTimelineEvent,
    };
    app.add_systems(
        Update,
        (move |mut starts: Query<&mut MessageReceiver<EncounterStart>>,
               mut ends: Query<&mut MessageReceiver<EncounterEnd>>,
               mut engages: Query<&mut MessageReceiver<EncounterEngageUnit>>,
               mut disengages: Query<&mut MessageReceiver<EncounterDisengageUnit>>,
               mut timeline: Query<&mut MessageReceiver<EncounterTimelineEvent>>| {
            let mut received = Vec::new();
            macro_rules! drain {
                ($receivers:ident) => {
                    for mut receiver in &mut $receivers {
                        received.extend(receiver.receive_with_tick().map(|message| {
                            (message.message_id, ProtocolMessage(Box::new(message.data)))
                        }));
                    }
                };
            }
            drain!(starts);
            drain!(ends);
            drain!(engages);
            drain!(disengages);
            drain!(timeline);
            received.sort_by_key(|(id, _)| *id);
            for (_, message) in received {
                events
                    .send(Event::Message(message))
                    .expect("host event receiver closed");
            }
        })
        .run_if(protocol_not_rejected),
    );
}

fn install_mail_relay(app: &mut App, events: Sender<Event>) {
    use protocol::{MailFailed, MailSent, MailboxContents, PendingMail};
    app.add_systems(
        Update,
        (move |mut contents: Query<&mut MessageReceiver<MailboxContents>>,
               mut failed: Query<&mut MessageReceiver<MailFailed>>,
               mut sent: Query<&mut MessageReceiver<MailSent>>,
               mut pending: Query<&mut MessageReceiver<PendingMail>>| {
            let mut received = Vec::new();
            macro_rules! drain {
                ($receivers:ident) => {
                    for mut receiver in &mut $receivers {
                        received.extend(receiver.receive_with_tick().map(|message| {
                            (message.message_id, ProtocolMessage(Box::new(message.data)))
                        }));
                    }
                };
            }
            drain!(contents);
            drain!(failed);
            drain!(sent);
            drain!(pending);
            received.sort_by_key(|(id, _)| *id);
            for (_, message) in received {
                events
                    .send(Event::Message(message))
                    .expect("host event receiver closed");
            }
        })
        .run_if(protocol_not_rejected),
    );
}

/// A single relay preserves order between the pet bar messages sharing `CombatChannel`.
fn install_pet_bar_relay(app: &mut App, events: Sender<Event>) {
    use protocol::{PetClearSpells, PetSpells};
    app.add_systems(
        Update,
        (move |mut bars: Query<&mut MessageReceiver<PetSpells>>,
               mut clears: Query<&mut MessageReceiver<PetClearSpells>>| {
            let mut received = Vec::new();
            macro_rules! drain {
                ($receivers:ident) => {
                    for mut receiver in &mut $receivers {
                        received.extend(receiver.receive_with_tick().map(|message| {
                            (message.message_id, ProtocolMessage(Box::new(message.data)))
                        }));
                    }
                };
            }
            drain!(bars);
            drain!(clears);
            received.sort_by_key(|(id, _)| *id);
            for (_, message) in received {
                events
                    .send(Event::Message(message))
                    .expect("host event receiver closed");
            }
        })
        .run_if(protocol_not_rejected),
    );
}

/// Forward replicon payloads; nothing from a rejected connection reaches the host.
fn install_replication(app: &mut App, events: Sender<Event>) {
    app.add_systems(
        PreUpdate,
        (move |channels: Res<RepliconChannelMap>,
               mut transports: Query<&mut Transport, With<Client>>,
               rejected: Query<(), With<protocol::ProtocolRejected>>|
              -> Result {
            let batches = replica::receive::receive_batches(&channels, &mut transports)?;
            if !rejected.is_empty() {
                return Ok(());
            }
            for batch in batches {
                events
                    .send(Event::Replication(batch))
                    .expect("host event receiver closed");
            }
            Ok(())
        })
        // Message receive drains every channel receiver, replicon's included.
        .after(TransportSystems::Receive)
        .before(network::MessageSystems::Receive),
    );
}

fn apply_commands(world: &mut World, commands: &Receiver<Command>) -> Result<bool, String> {
    loop {
        match commands.try_recv() {
            Ok(Command::Apply(command)) => command(world),
            Ok(Command::Stop) => return Ok(false),
            Err(TryRecvError::Empty) => return Ok(true),
            Err(TryRecvError::Disconnected) => {
                return Err("network command queue disconnected without stop".into());
            }
        }
    }
}

fn next_tick_delay(elapsed: Duration) -> Duration {
    let elapsed_nanos = elapsed.as_nanos();
    let next_tick = elapsed_nanos * NETWORK_HZ / NANOS_PER_SECOND + 1;
    let deadline = (next_tick * NANOS_PER_SECOND).div_ceil(NETWORK_HZ);
    Duration::from_nanos((deadline - elapsed_nanos) as u64)
}

fn describe_panic(payload: Box<dyn Any + Send>) -> String {
    let message = if let Some(message) = payload.downcast_ref::<String>() {
        message.as_str()
    } else if let Some(message) = payload.downcast_ref::<&str>() {
        message
    } else {
        "non-string panic payload"
    };
    format!("network worker panicked: {message}")
}

#[cfg(feature = "test-util")]
pub mod deathstate_fixture;

#[cfg(test)]
mod wire_tests;

#[cfg(test)]
mod calendar_wire_tests;
#[cfg(test)]
mod currency_wire_tests;
#[cfg(test)]
mod dungeonclient_wire_tests;
#[cfg(test)]
mod follower_wire_tests;
#[cfg(test)]
mod friends_who_wire_tests;
#[cfg(test)]
mod guild_rank_wire_tests;
#[cfg(test)]
mod merchant_wire_tests;
#[cfg(test)]
mod netdelta_wire_tests;

#[cfg(test)]
mod pet_wire_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::{AuthChannel, LoginRequest};
    use std::{
        net::UdpSocket,
        time::{Duration, Instant},
    };

    #[test]
    fn private_test_network_timeout_validates_explicit_values() {
        assert_eq!(network_timeout(None).unwrap(), None);
        assert_eq!(network_timeout(Some("90".into())).unwrap(), Some(90));
        assert!(network_timeout(Some("0".into())).is_err());
        assert!(network_timeout(Some("invalid".into())).is_err());
        assert!(network_timeout(Some("2147483648".into())).is_err());
    }

    #[test]
    fn protocol_event_downcasts_to_authoritative_type() {
        let message = ProtocolMessage(Box::new(LoginResponse {
            success: false,
            token: String::new(),
            characters: vec![],
            error: Some("invalid credentials".into()),
        }));
        assert!(message.is::<LoginResponse>());
        let reply = message.downcast::<LoginResponse>().ok().unwrap();
        assert_eq!(reply.error.as_deref(), Some("invalid credentials"));
    }

    /// The fingerprint `shared::protocol_check` compares (lightyear message and channel
    /// hashes, replicon `ProtocolHash`) is the stock lightyear client's.
    #[test]
    fn replacing_replicon_client_keeps_the_protocol_fingerprint() {
        fn fingerprint(mut app: App) -> (u64, u64, bevy_replicon::shared::protocol::ProtocolHash) {
            app.finish();
            app.cleanup();
            let world = app.world_mut();
            (
                world.resource_mut::<network::MessageRegistry>().finish(),
                world.resource_mut::<network::ChannelRegistry>().finish(),
                *world.resource::<bevy_replicon::shared::protocol::ProtocolHash>(),
            )
        }
        let mut stock = App::new();
        stock.add_plugins(MinimalPlugins.build().disable::<ScheduleRunnerPlugin>());
        stock.add_plugins(StatesPlugin);
        stock.add_plugins(client_network::ClientPlugins {
            tick_duration: SIMULATION_INTERVAL,
        });
        stock.add_plugins(shared::ProtocolPlugin);
        assert!(stock.is_plugin_added::<LightyearRepliconClientBackend>());
        let replaced = client_app();
        assert!(!replaced.is_plugin_added::<bevy_replicon::client::ClientPlugin>());
        assert_eq!(fingerprint(replaced), fingerprint(stock));
    }

    #[test]
    fn worker_sends_udp_while_host_does_not_poll_and_restarts_with_new_connection() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut bridge = NetworkBridge::connect(server.local_addr().unwrap(), 123).unwrap();
        let mut packet = [0; 2048];
        let (size, first_peer) = server.recv_from(&mut packet).unwrap();
        assert!(size > 0);
        let (_, second_peer) = server.recv_from(&mut packet).unwrap();
        assert_eq!(first_peer, second_peer);
        bridge.stop().unwrap();
        assert!(
            bridge
                .send::<LoginRequest, AuthChannel>(LoginRequest {
                    token: None,
                    username: "x".into(),
                    password: "y".into()
                })
                .is_err()
        );
        let mut bridge = NetworkBridge::connect(server.local_addr().unwrap(), 124).unwrap();
        let (_, _) = server.recv_from(&mut packet).unwrap();
        bridge.stop().unwrap();
    }

    #[test]
    fn worker_commands_keep_fifo_without_polling_host_and_no_fake_auth_reply() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut bridge = NetworkBridge::connect(server.local_addr().unwrap(), 789).unwrap();
        let (sent, received) = mpsc::channel();
        for number in [3, 1, 4] {
            let sent = sent.clone();
            bridge.enqueue(move |_| sent.send(number).unwrap()).unwrap();
        }
        let values: Vec<_> = (0..3)
            .map(|_| received.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect();
        assert_eq!(values, [3, 1, 4]);
        bridge
            .send::<LoginRequest, AuthChannel>(LoginRequest {
                token: None,
                username: "first".into(),
                password: "one".into(),
            })
            .unwrap();
        // Only a real server reply may produce an auth event.
        let deadline = Instant::now() + Duration::from_millis(200);
        while Instant::now() < deadline {
            assert!(
                !bridge
                    .drain_events()
                    .unwrap()
                    .iter()
                    .any(|event| matches!(event, Event::Message(_)))
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        bridge.stop().unwrap();
    }
}
