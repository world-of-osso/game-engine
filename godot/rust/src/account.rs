use std::{
    fs,
    net::ToSocketAddrs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[cfg(test)]
mod creature_sound_tests {
    use super::*;

    #[test]
    fn arena_cage_sound_delivery_reaches_native_playback() {
        let mut account = Account::new(PathBuf::new());
        account.session.screen = SessionScreen::InWorld;
        let mut events = Vec::new();
        account
            .dispatch_message(
                ProtocolMessage::for_tests(shared::protocol::CreatureTextSound {
                    speaker: 232750,
                    sound_kit: 269092,
                }),
                &mut events,
            )
            .unwrap();
        assert!(
            matches!(events.as_slice(), [AccountEvent::CreatureTextSound(sound)]
            if sound.speaker == 232750 && sound.sound_kit == 269092)
        );
    }
}

#[cfg(test)]
#[path = "account_calendar_tests.rs"]
mod calendar_snapshot_tests;
#[cfg(test)]
#[path = "currency_account_tests.rs"]
mod currency_snapshot_tests;
#[cfg(test)]
#[path = "professions_account_tests.rs"]
mod profession_snapshot_tests;
#[cfg(test)]
#[path = "renown_account_tests.rs"]
mod renown_snapshot_tests;
#[cfg(test)]
#[path = "talents_account_tests.rs"]
mod talents_account_tests;

use crate::frame_error::SessionError;
use crate::mirror_timers::MirrorTimerMessage;
use game_engine_network::{
    Event, HANDSHAKE_TIMEOUT_REASON, NetworkBridge, ProtocolMessage,
    replica::{ReplicationBatch, Schema},
};
use game_engine_session::{
    AuthRequest, ReconnectPhase, Session, SessionEffect, SessionOptions, SessionScreen,
    normalize_auth_token, token_path,
};
use game_engine_ui_model::bank_data::{BankRequest, GuildBankRequest};
use game_engine_ui_model::trade::TradeRequest;
use shared::components::StandState;
use shared::protocol::{
    AcceptTrade, CancelTrade, CancelTradeAccept, ClearTradeItem, ConfirmTrade, DeclineTrade,
    InitiateTrade, SetTradeMoney, TradeChannel, TradeStateUpdate,
};
use shared::protocol::{
    ActionBarSnapshot, AttackStart, AttackStop, AttackStopped, AttackSwing, AuthChannel,
    CastFailed, CharacterListUpdate, ChatChannel, ChatMessage, CombatChannel, CombatEvent,
    CombatLogEvent, CreateCharacter, CreateCharacterResponse, DamageMeterSnapshot, DeleteCharacter,
    DeleteCharacterResponse, DungeonDifficultySet, EmoteEvent, EmoteIntent, EnterWorldResponse,
    ForcedDisconnect, InputChannel, InstanceChannel, InstanceInfo, InstanceLockInfo,
    KnownSpellsSnapshot, LoadTerrain, LoginResponse, MirrorTimerPause, MirrorTimerStart,
    MirrorTimerStop, NewWorld, PlayerInput, QuestChannel, QuestFailed, QuestGiverStatusMultiple,
    QuestGiverStatusQuery, QuestLogSnapshot, QuestLogUpdate, RegisterResponse, RequestRaidInfo,
    RestStateUpdate, SetDungeonDifficulty, SetSpecialization, SetTarget, SpecializationChanged,
    SpellCastIntent, SpellChargesUpdate, SpellCooldownUpdate, SpellFailure, SpellGo, SpellsLearned,
    SpellsUnlearned, StandStateIntent, StopSpellCast, TalentChannel, TransferAborted,
    TransferChannel, WitnessRay, WorldPortAck,
};
use shared::protocol::{
    AppearanceCollectionUpdate, CreatureTooltip, CreatureTooltipQuery, TooltipChannel,
};
use shared::protocol::{
    BankAutoDeposit, BankChannel, BankContents, BankDeposit, BankFailed, BankMoneyTransfer,
    BankPurchaseTab, BankUpdateTabSettings, BankWithdraw, GuildBankBuyTab, GuildBankChannel,
    GuildBankContents, GuildBankDeposit, GuildBankFailed, GuildBankLog, GuildBankMoneyTransfer,
    GuildBankMove, GuildBankQueryLog, GuildBankSetTabInfo, GuildBankSetTabText, GuildBankWithdraw,
};
use shared::protocol::{
    BuyItem, BuybackItemRequest, BuybackList, CloseInteraction, DurabilityStateUpdate,
    EquipmentSnapshot, InteractNpc, InteractionChannel, InteractionClosed, InteractionFailed,
    InteractionOpened, InventoryDelta, InventoryError, InventorySnapshot, MerchantChannel,
    MerchantFailed, RepairItem, SellAllJunkItems, SellItem, VendorInventory,
};
use shared::protocol::{ControlUpdate, PetAction, PetClearSpells, PetSpellAutocast, PetSpells};
use shared::protocol::{
    GameModeCharacterList, GameModeList, GameModeListRequest, SurvivalChannel,
    SurvivalCreateCharacter, SurvivalCreateCharacterResponse, SurvivalRoster, SurvivalSession,
};
use shared::protocol::{
    MailChannel, MailFailed, MailRequest, MailSent, MailboxContents, PendingMail, SendMail,
    UseGameObject,
};
use shared::protocol::{PetStableChannel, PetStableContents, PetStableFailed, PetStableRequest};

use game_engine_ui_model::group_state::{GroupCommand, GroupState};
use game_engine_ui_model::merchant_data::MerchantRequest;
use game_engine_ui_model::quest_runtime::{NpcInteractionRequest, QuestNotice, QuestRuntime};
use shared::protocol::{
    AbandonQuest, QuestGiverAcceptQuest, QuestGiverChooseReward, QuestGiverCompleteQuest,
    QuestGiverHello, QuestGiverOfferReward, QuestGiverQueryQuest, QuestGiverQuestComplete,
    QuestGiverQuestDetails, QuestGiverQuestList, QuestGiverRequestItems, SetQuestWatched,
};
use shared::protocol::{
    ConvertGroupToParty, ConvertGroupToRaid, GroupAssistants, GroupChannel, GroupCommandResponse,
    GroupCountdownRequest, GroupCountdownUpdate, GroupInviteCancelled, GroupInviteIntent,
    GroupInvitePrompt, GroupMemberStates, GroupRosterSnapshot, GroupUninviteIntent, LeaveGroup,
    MinimapPing, MinimapPingRequest, PromoteGroupLeader, RaidTargetIcons, ReadyCheckUpdate,
    RespondGroupInvite, RespondReadyCheck, SetGroupAssistant, SetGroupRole, SetRaidSubgroup,
    SetRaidTarget, StartReadyCheck,
};

use shared::protocol::{
    CorpseLootable, LootChannel, LootClosed, LootFailed, LootRelease, LootResponse,
    LootSlotRemoved, LootSlotRequest, LootUnit,
};

use crate::player_spells::PlayerSpells;
use game_engine_ui_model::auction::{AuctionReply, AuctionRequest};
use shared::protocol::{
    AuctionBrowseResults, AuctionChannel, AuctionHouseOpened, AuctionInventorySnapshot,
    AuctionOperationResponse, AuctionSearchResults, BidAuctionListResponse, OpenAuctionHouse,
    OwnedAuctionListResponse, QueryAuctionBrowse, QueryAuctionInventory, QueryAuctions,
    QueryBidAuctions, QueryOwnedAuctions, SelectGossipOption,
};

/// Combat log lines kept for automation and the cast result readout.
// Shared by chat, meter and IPC captures; preserve the IPC's newest 200 events.
const COMBAT_LOG_KEEP: usize = 200;

#[derive(Default)]
pub(crate) struct StartupLoginOptions {
    pub preselected_name: Option<String>,
    pub auto_enter_world: bool,
    pub startup_screen: Option<SessionScreen>,
}

/// Godot host's account state. Only NetworkBridge owns the transport ECS world.
pub struct Account {
    pub session: Session,
    pub reply_received: bool,
    pub(crate) startup_options: StartupLoginOptions,
    bridge: Option<NetworkBridge>,
    /// The running bridge's endpoint and Netcode client, for `status network`.
    pub link: Option<NetworkLink>,
    data_root: PathBuf,
    token_root: PathBuf,
    hostname: String,
    layout_username: Option<String>,
    pending_layout_username: Option<String>,
    /// Server quest log, watch list, quest giver markers and the open quest dialog.
    pub quests: QuestRuntime,
    /// `GetDungeonDifficultyID`, from `DungeonDifficultySet` (login and every change).
    pub dungeon_difficulty: Option<u32>,
    /// Actual map-copy difficulty from the server; independent of saved selections.
    pub world_server_info: Option<shared::protocol::WorldServerInfo>,
    pub lfg: Option<shared::protocol::LfgStateUpdate>,
    pub raid_difficulty: Option<shared::protocol::RaidDifficultySet>,
    pub dungeon_objectives: game_engine_ui_model::dungeon_progress::DungeonObjectives,
    pub challenge: shared::protocol::ChallengeSnapshot,
    pub mythic_plus_page: Option<shared::protocol::MythicPlusPageSnapshot>,
    pub adventure_guide: Option<std::sync::Arc<shared::protocol::AdventureGuideSnapshot>>,
    pub trading_post: Option<std::sync::Arc<shared::protocol::TradingPostSnapshot>>,
    /// Actual completion results since the vendor view last drained an account update.
    trading_post_replies: Vec<game_engine_ui_collections::trading_post::Reply>,
    pub renown: Option<std::sync::Arc<shared::protocol::RenownSnapshot>>,
    /// Owner wallet from CurrencyStateUpdate; None until the realm sends it.
    pub currencies: Option<shared::protocol::CurrencySnapshot>,
    pub party_keystones: shared::protocol::PartyKeystoneSnapshot,
    pub scenario_objectives: game_engine_ui_model::scenario_progress::ScenarioObjectives,
    pub achievements: game_engine_ui_model::achievements::AchievementWindow,
    pub achievement_requests: Vec<shared::protocol::QueryAchievementCatalog>,
    /// Saved instances of the last `InstanceInfo`.
    pub instance_locks: Vec<InstanceLockInfo>,
    pub instance_info_at: std::time::Instant,
    /// Known spells, action bar and cooldowns from the server.
    pub spells: PlayerSpells,
    pub talents: game_engine_ui_model::talents::TalentEditor,
    /// Newest `CombatLogEvent`s, oldest first.
    pub combat_log: std::collections::VecDeque<CombatLogEvent>,
    /// Count of `CombatLogEvent`s received this connection.
    pub combat_log_seq: u64,
    /// Exact owner cast failures, retained independently of transient UI error text.
    pub cast_failures: std::collections::VecDeque<CastFailed>,
    pub cast_failure_seq: u64,
    /// The server's newest damage meter sessions.
    pub damage_meter: Option<DamageMeterSnapshot>,
    /// Threat changes awaiting the HUD; drained each frame, not historical sessions.
    pub threat_updates: Vec<shared::protocol::ThreatUpdate>,
    /// The newest `PlayerXpUpdate`: XP into the level and the level's requirement.
    pub xp: Option<shared::protocol::PlayerXpUpdate>,
    /// Survival item stats and the survivor's load (`SurvivalChannel`).
    pub survival_items: game_engine_ui_model::survival_items::SurvivalItemsState,
    /// The survivor's abilities on its action bar, ammunition and noise (`SurvivalChannel`).
    pub survival_combat: game_engine_ui_model::survival_combat::SurvivalCombatState,
    /// The survivor's searches and crafts, recipes and nearby stations (`SurvivalChannel`).
    pub survival_scavenging: game_engine_ui_model::survival_scavenging::SurvivalScavengingState,
    /// The survivor's build list, claims and structures in view, build mode, builds and
    /// repairs, base panel and storage (`SurvivalChannel`).
    pub survival_bases: game_engine_ui_model::survival_bases::SurvivalBasesState,
    /// The world-shared story's contribution collector and the survivor's prestige reset.
    pub survival_story: game_engine_ui_model::survival_story::SurvivalStoryState,
    stormwind_gate: Option<shared::protocol::SurvivalStormwindGate>,
    /// The survivor's field work, nearby farm plots and fishing (`SurvivalChannel`).
    pub survival_fields: game_engine_ui_model::survival_fields::SurvivalFieldsState,
    /// Party/raid roster, live member states, the ready check and the pending invite.
    pub group: GroupState,
    /// The pet action bar of the last `PetSpells`; `None` without a pet (`PetClearSpells`).
    pub pet_bar: Option<PetSpells>,
    /// The unit the server lets this client control (`ControlUpdate`), separate from the
    /// player's own body. `None` means the local player is controlled.
    pub controlled_unit: Option<u64>,
    /// The group's raid target icons, or the solo player's own.
    pub raid_targets: RaidTargetIcons,
    /// Friends list and latest server feedback (`FriendsChannel`).
    pub friends: Option<shared::protocol_snapshots::FriendsSnapshot>,
    pub friends_message: Option<String>,
    pub friends_error: Option<String>,
    /// Latest Who query results and server feedback (`WhoChannel`).
    pub who: Option<shared::protocol_snapshots::WhoSnapshot>,
    pub who_message: Option<String>,
    pub who_error: Option<String>,
}

pub struct NetworkLink {
    pub server: std::net::SocketAddr,
    pub client_id: u64,
    /// Whether the server's protocol fingerprint matched (`Event::Connected`).
    pub connected: bool,
}

pub enum AccountEvent {
    Screen(SessionScreen),
    /// The session feedback changed without a screen change.
    Feedback,
    WorldReset,
    Achievement(shared::protocol::AchievementStateUpdate),
    RestState(RestStateUpdate),
    /// `ReputationStateUpdate`: faction standings (`UPDATE_FACTION`) or a refusal.
    Reputation(shared::protocol::ReputationStateUpdate),
    Currency(shared::protocol::CurrencyStateUpdate),
    /// Authoritative scheduled events for the native CalendarFrame.
    Calendar(shared::protocol::CalendarStateUpdate),
    /// The realm's game time (`SMSG_LOGIN_SET_TIME_SPEED`).
    GameTime(shared::protocol::LoginSetTimeSpeed),
    /// A survival world's own clock and weather, instead of the realm's game time.
    SurvivalClock(shared::protocol::SurvivalClock),
    /// The survivor's carried lights, and why a light request was refused.
    SurvivalLights(shared::protocol::SurvivalLightStatus),
    /// Footprints in snow around the survivor.
    SurvivalFootprints(shared::protocol::SurvivalFootprints),
    /// The radio forecast of a world event.
    WorldEventForecast(shared::protocol::WorldEventForecast),
    /// The world events under way changed.
    WorldEventState(shared::protocol::WorldEventState),
    /// What shelters the survivor and the severe weather that reaches it.
    SurvivalShelter(shared::protocol::SurvivalShelter),
    /// Lightning struck nearby.
    SurvivalLightningStrike(shared::protocol::SurvivalLightningStrike),
    /// A radio or raid-warning report from an event under way.
    WorldEventNews(shared::protocol::WorldEventNews),
    /// Flood water levels and zones in the survival world.
    SurvivalFlood(shared::protocol::SurvivalFlood),
    /// The survivor could not put out a fire.
    SurvivalDouseRefused(shared::protocol::SurvivalDouseRefused),
    /// The survival world's felled and regrowing trees.
    SurvivalTrees(shared::protocol::SurvivalTrees),
    /// Crop field state and the MDDF doodads the client shows until the first harvest.
    SurvivalWorldFieldPlot(shared::protocol::SurvivalWorldFieldPlot),
    /// A previously growing crop now needs the one-shot ripening cue.
    SurvivalCropRipened(u64),
    LoadTerrain(LoadTerrain),
    NewWorld(NewWorld),
    TransferError(String),
    /// A connection started replicating; its entities replace the previous connection's.
    ReplicationStarted(std::sync::Arc<Schema>),
    Replication(ReplicationBatch),
    /// The connection ended: every replicated entity is gone.
    ReplicationEnded,
    /// The character roster changed through a server update or response.
    RosterChanged,
    /// The server listed its game modes (`session.game_modes.modes`).
    GameModesChanged,
    /// The entered survival world's display name for the ZoneText banner.
    SurvivalSessionEntered(String),
    /// The survivor's skills snapshot changed (`session.game_modes.skills`).
    SurvivalSkillsChanged,
    /// The server's answer to a survivor ability, or the end of its cast.
    SurvivalAbility(shared::protocol::SurvivalAbilityResult),
    /// A survival trader, mission giver, bot survivor or vehicle message.
    SurvivalNpc(Box<SurvivalNpcMessage>),
    /// The server held back a survivor's attack (out of ammunition, broken weapon, ...).
    SurvivalCombatError(shared::protocol::SurvivalCombatRefusal),
    /// The server answered a game mode switch: on success the roster is now `mode_id`'s
    /// character list; on failure the roster and current mode stay and `error` says why.
    GameModeCharacters {
        mode_id: u32,
        error: Option<String>,
    },
    /// A server breath, fatigue or feign-death bar change.
    MirrorTimer(crate::mirror_timers::MirrorTimerMessage),
    /// The survivor's condition for the needs HUD.
    SurvivalStatus(Box<shared::protocol::SurvivalStatus>),
    /// Whether the local survivor is indoors for weather and warmth presentation.
    SurvivalInteriorState(shared::protocol::SurvivalInteriorState),
    /// The survivor's group-mates' ring values.
    SurvivalPartyNeeds(shared::protocol::SurvivalPartyNeeds),
    /// The survivor's injuries, illness and infections.
    SurvivalHealth(Box<shared::protocol::SurvivalHealth>),
    /// A Medic's triage of a survivor.
    SurvivalTriage(Box<shared::protocol::SurvivalTriage>),
    /// The corpse stashes of the survivor and its group.
    SurvivalCorpseStashes(shared::protocol::SurvivalCorpseStashes),
    /// Server answer to the pending character-creation request.
    CharacterCreated {
        success: bool,
        error: Option<String>,
    },
    /// The server rejected a cast request.
    CastFailed(CastFailed),
    TalentError(String),
    /// A melee swing outcome or resolved cast of a replicated unit.
    Combat(CombatMessage),
    /// NPC interaction, vendor, bag and durability traffic.
    Npc(NpcMessage),
    TaxiMap(shared::protocol::TaxiMap),
    Auction(AuctionReply),
    Mail(MailMessage),
    /// `TradeStateUpdate`: the trade snapshot, its refusal and message.
    Trade(TradeStateUpdate),
    Death(shared::protocol::DeathStateUpdate),
    Resurrection(shared::protocol::ResurrectionOffer),
    Summon(shared::protocol::SummonRequest),
    Professions(shared::protocol::ProfessionSnapshot),
    RecipeLearned(shared::protocol::RecipeLearned),
    ProfessionSpecializations(shared::protocol::ProfessionSpecializationStateUpdate),
    CraftingOperation(shared::protocol::CraftingOperationStateUpdate),
    ProfessionConcentration(shared::protocol::ProfessionConcentrationUpdate),
    CraftingOrders(shared::protocol::CraftingOrderStateUpdate),
    Collections(shared::protocol::CollectionStateUpdate),
    WildPetBattle(shared::protocol::WildPetBattleUpdate),
    PetBattleQueue(shared::protocol::PetBattleQueueUpdate),
    PetJournalDetails(shared::protocol::PetJournalDetailsUpdate),
    Pvp(shared::protocol::PvpStateUpdate),
    FollowerDungeons(shared::protocol::FollowerDungeons),
    Lfg(shared::protocol::LfgStateUpdate),
    TrainerList(shared::protocol::TrainerList),
    TrainerFailed(shared::protocol::TrainerBuyFailed),
    TransmogState(shared::protocol::TransmogState),
    TransmogFailed(shared::protocol::TransmogFailed),
    TransmogOutfitFailed(shared::protocol::TransmogOutfitFailed),
    /// Bank and guild bank contents, logs and refusals.
    Bank(BankMessage),
    Stable(StableMessage),
    GuildRanks(shared::protocol::GuildRanksState),
    GuildEventLog(shared::protocol::GuildEventLog),
    GuildNews(shared::protocol::GuildNewsState),
    GuildInvitation(shared::protocol::GuildInvitation),
    GuildInviteResult(shared::protocol::GuildInviteResponse),
    GuildAccepted(shared::protocol::GuildAcceptInviteResponse),
    GuildProfile(shared::protocol::GuildStateUpdate),
    GuildCharter(shared::protocol::GuildCharterReply),
    GuildTabard(shared::protocol::GuildTabardReply),
    Loot(LootMessage),
    /// A chat line: players, creatures, the MOTD and server errors (`ChatChannel`).
    Chat(ChatMessage),
    ChatHistory(shared::protocol::ChatHistoryResponse),
    Encounter(crate::encounter::EncounterMessage),
    /// One owner-only experience gain (`CHAT_MSG_COMBAT_XP_GAIN`).
    XpGain(shared::protocol::LogXpGain),
    /// A player's social emote, played on its model.
    Emote(EmoteEvent),
    UnitEmote(shared::protocol::UnitEmoteEvent),
    CreatureTextSound(shared::protocol::CreatureTextSound),
    /// A survival world's radio report of a horde.
    HordeWarning(shared::protocol::HordeWarning),
    /// A survival story's radio line (the same Retail TalkingHead frame).
    SurvivalRadio(shared::protocol::SurvivalRadio),
    /// A prestige reset completed; return the client to character select.
    PrestigeResetCompleted(shared::protocol::SurvivalPrestigeResult),
    /// The moans of a horde within earshot.
    HordeNearby(shared::protocol::HordeNearby),
    /// A horde dispersed or died.
    HordeEnded(shared::protocol::HordeEnded),
    /// A group result or notice (`ERR_*`, `READY_CHECK_*`), shown as a system chat line.
    GroupNotice(String),
    /// `MINIMAP_PING`: another group member pinged the minimap.
    MinimapPing(MinimapPing),
    /// Quest giver dialog traffic and quest results.
    Quest(QuestMessage),
    /// A quest system line (`ERR_QUEST_ACCEPTED_S`, ...), shown as a system chat line.
    QuestNotice(QuestNotice),
    /// The server's tooltip data for one creature entry.
    CreatureTooltip(CreatureTooltip),
    /// The account's learned appearances.
    Appearances(AppearanceCollectionUpdate),
    MountJournal(shared::protocol::MountJournalUpdate),
    Toys(shared::protocol::ToyCollectionUpdate),
    ToyResult(shared::protocol::ToyResult),
    Housing(shared::protocol::HousingReply),
    ToyCooldown(SpellCooldownUpdate),
}

/// Quest giver dialog pages, turn-in results and rejections (`QuestChannel`).
pub(crate) enum QuestMessage {
    List(QuestGiverQuestList),
    Details(QuestGiverQuestDetails),
    Progress(QuestGiverRequestItems),
    Reward(QuestGiverOfferReward),
    Complete(QuestGiverQuestComplete),
    Failed(QuestFailed),
    ShareOffer(shared::protocol::QuestShareOffer),
    PushResult(shared::protocol::QuestPushResult),
}

pub(crate) enum StableMessage {
    Contents(PetStableContents),
    Failed(PetStableFailed),
}

pub(crate) enum BankMessage {
    Contents(BankContents),
    Failed(BankFailed),
    GuildContents(GuildBankContents),
    GuildLog(GuildBankLog),
    GuildFailed(GuildBankFailed),
}

pub(crate) enum MailMessage {
    Contents(MailboxContents),
    Failed(MailFailed),
    Sent(MailSent),
    Pending(PendingMail),
}

/// Authoritative loot traffic, retained in `LootChannel` send order.
#[derive(Debug, PartialEq)]
pub(crate) enum LootMessage {
    Lootable(CorpseLootable),
    Opened(LootResponse),
    Removed(LootSlotRemoved),
    Closed(LootClosed),
    Failed(LootFailed),
    GroupRoll(shared::protocol::GroupLootRoll),
    /// A searched survival container's shared contents, in the same LootFrame.
    ContainerOpened(shared::protocol::SurvivalContainerContents),
    ContainerRemoved(shared::protocol::SurvivalContainerSlotRemoved),
    ContainerClosed(shared::protocol::SurvivalContainerClosed),
    ContainerFailed(shared::protocol::SurvivalContainerFailed),
}

/// Combat traffic that animates units and spawns spell visuals.
pub enum CombatMessage {
    /// `CombatEvent`: melee swing results (attacker swing, victim reaction), deaths.
    Event(CombatEvent),
    /// `SpellGo`: a cast resolved.
    SpellGo(SpellGo),
    /// `SpellFailure` (`SMSG_SPELL_FAILURE`): a cast or channel was interrupted or failed.
    SpellFailure(SpellFailure),
    /// `AttackStart` (`SMSG_ATTACK_START`): a unit started auto-attacking.
    AttackStart(AttackStart),
    /// `AttackStopped` (`SMSG_ATTACK_STOP`): a unit stopped auto-attacking.
    AttackStopped(AttackStopped),
}

/// Server messages for the NPC interaction and merchant host.
pub enum NpcMessage {
    Opened(InteractionOpened),
    /// `InteractionClosed`: the server ended the interaction with this NPC.
    Closed(u64),
    Vendor(VendorInventory),
    Buyback(BuybackList),
    Inventory(InventorySnapshot),
    Equipment(EquipmentSnapshot),
    InventoryChanged(InventoryDelta),
    /// `DurabilityStateUpdate.total_repair_cost` (`GetRepairAllCost`).
    RepairCost(u32),
    InteractionError(InteractionFailed),
    /// Retail `UIErrorsFrame` text of a refused vendor or bag request.
    Error(String),
}

fn layout_accounts_path() -> PathBuf {
    game_engine_core::client_options_data::options_path().with_file_name("layout_accounts.ron")
}

const LAUNCHER_ACCOUNT_NAME_REQUIRED: &str =
    "Log in once to link this launcher account with the game client.";

impl Account {
    pub(crate) fn login_reply_pending(&self) -> bool {
        self.session.screen == SessionScreen::Login && self.bridge.is_some() && !self.reply_received
    }

    #[cfg(test)]
    pub(crate) fn new(data_root: PathBuf) -> Self {
        Self::new_with_token_root(data_root, PathBuf::from("/unused-auth-token-test-root"))
    }

    pub fn new_with_token_root(data_root: PathBuf, token_root: PathBuf) -> Self {
        Self {
            session: Session::default(),
            reply_received: false,
            startup_options: StartupLoginOptions::default(),
            bridge: None,
            link: None,
            data_root,
            token_root,
            hostname: String::new(),
            layout_username: None,
            pending_layout_username: None,
            quests: QuestRuntime::default(),
            dungeon_difficulty: None,
            world_server_info: None,
            lfg: None,
            raid_difficulty: None,
            dungeon_objectives: Default::default(),
            challenge: Default::default(),
            mythic_plus_page: None,
            adventure_guide: None,
            trading_post: None,
            trading_post_replies: Vec::new(),
            renown: None,
            currencies: None,
            party_keystones: Default::default(),
            scenario_objectives: Default::default(),
            achievements: Default::default(),
            achievement_requests: Vec::new(),
            instance_locks: Vec::new(),
            instance_info_at: std::time::Instant::now(),
            spells: PlayerSpells::default(),
            talents: Default::default(),
            combat_log: std::collections::VecDeque::new(),
            combat_log_seq: 0,
            cast_failures: std::collections::VecDeque::new(),
            cast_failure_seq: 0,
            damage_meter: None,
            threat_updates: Vec::new(),
            xp: None,
            survival_items: Default::default(),
            survival_combat: Default::default(),
            survival_scavenging: Default::default(),
            survival_bases: Default::default(),
            survival_story: Default::default(),
            stormwind_gate: None,
            survival_fields: Default::default(),
            group: GroupState::default(),
            pet_bar: None,
            controlled_unit: None,
            raid_targets: RaidTargetIcons::default(),
            friends: None,
            friends_message: None,
            friends_error: None,
            who: None,
            who_message: None,
            who_error: None,
        }
    }

    pub fn connect(
        &mut self,
        hostname: &str,
        username: &str,
        password: &str,
        register: bool,
    ) -> Result<(), SessionError> {
        self.prepare_connection(hostname).map_err(SessionError)?;
        let reconnect = !register && username.trim().is_empty() && password.trim().is_empty();
        if reconnect && self.session.token.is_none() {
            return Err(SessionError("No saved session to reconnect".into()));
        }
        self.start_transport(username, password, register)
            .map_err(SessionError)
    }

    /// Connects with a launcher token and its username, never a password.
    pub fn connect_launcher(
        &mut self,
        hostname: &str,
        token: &str,
        account_name: Option<&str>,
    ) -> Result<Option<String>, SessionError> {
        self.prepare_connection(hostname).map_err(SessionError)?;
        self.session.set_launcher_token(token);
        let Some(token) = self.session.token.as_deref() else {
            self.request_launcher_account_name();
            return Ok(None);
        };
        let username = match account_name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(username) => Some(username.to_owned()),
            None => game_engine_core::ui_layout_account::read_token_account_if_present(
                &layout_accounts_path(),
                hostname,
                token,
            )
            .map_err(SessionError)?,
        };
        let Some(username) = username else {
            self.request_launcher_account_name();
            return Ok(None);
        };
        self.pending_layout_username = Some(username.clone());
        self.start_startup_transport("", "")?;
        Ok(Some(username))
    }

    fn request_launcher_account_name(&mut self) {
        self.session.token = None;
        self.session.feedback = Some(LAUNCHER_ACCOUNT_NAME_REQUIRED.into());
        self.session.feedback_is_informational = true;
        self.session.screen = SessionScreen::Login;
    }

    pub fn connect_startup(
        &mut self,
        hostname: &str,
        credentials: Option<&game_engine_core::client_options_data::LoginCredentials>,
    ) -> Result<bool, SessionError> {
        self.prepare_connection(hostname).map_err(SessionError)?;
        if self.session.token.is_some() {
            self.start_startup_transport("", "")?;
        } else if let Some(credentials) = credentials {
            self.start_startup_transport(&credentials.username, &credentials.password)?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    fn start_startup_transport(
        &mut self,
        username: &str,
        password: &str,
    ) -> Result<(), SessionError> {
        self.session.begin_saved_token_startup();
        if let Err(error) = self.start_transport(username, password, false) {
            if self.session.saved_token_startup().is_none() {
                return Err(SessionError(error));
            }
            self.session.fail_saved_token_startup(error);
        }
        Ok(())
    }

    fn prepare_connection(&mut self, hostname: &str) -> Result<(), String> {
        self.stop_bridge()?;
        self.reply_received = false;
        self.hostname = hostname.to_owned();
        self.layout_username = None;
        self.pending_layout_username = None;
        self.dungeon_difficulty = None;
        self.world_server_info = None;
        self.lfg = None;
        self.raid_difficulty = None;
        self.dungeon_objectives = Default::default();
        self.scenario_objectives = Default::default();
        self.adventure_guide = None;
        self.trading_post = None;
        self.trading_post_replies.clear();
        self.renown = None;
        self.currencies = None;
        self.achievements = Default::default();
        self.achievement_requests.clear();
        self.instance_locks.clear();
        self.spells.clear();
        self.talents = Default::default();
        self.combat_log.clear();
        self.damage_meter = None;
        self.threat_updates.clear();
        self.xp = None;
        self.group = GroupState::default();
        self.pet_bar = None;
        self.raid_targets = RaidTargetIcons::default();
        self.friends = None;
        self.friends_message = None;
        self.friends_error = None;
        self.who = None;
        self.who_message = None;
        self.who_error = None;
        self.quests = QuestRuntime::default();
        self.session.token = self.read_token()?;
        Ok(())
    }

    fn start_transport(
        &mut self,
        username: &str,
        password: &str,
        register: bool,
    ) -> Result<(), String> {
        let address = self
            .hostname
            .to_socket_addrs()
            .map_err(|error| format!("Resolve realm {}: {error}", self.hostname))?
            .find(|address| address.is_ipv4())
            .ok_or_else(|| format!("Realm {} has no IPv4 address", self.hostname))?;
        self.reply_received = false;
        let client_id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| format!("Connection clock: {error}"))?
            .as_nanos() as u64;
        let request = self.session.auth_request(username, password, register);
        self.load_layout_username(&request)?;
        let bridge = NetworkBridge::connect(address, client_id)?;
        match request {
            AuthRequest::Login(request) => bridge.send::<_, AuthChannel>(request)?,
            AuthRequest::Register(request) => bridge.send::<_, AuthChannel>(request)?,
        }
        self.bridge = Some(bridge);
        self.link = Some(NetworkLink {
            server: address,
            client_id,
            connected: false,
        });
        Ok(())
    }

    pub fn send_enter_world(&mut self) -> Result<(), SessionError> {
        let Some(request) = self.session.select_character() else {
            return Ok(());
        };
        self.send_character_selection(request).map_err(SessionError)
    }

    fn send_character_selection(
        &mut self,
        request: shared::protocol::SelectCharacter,
    ) -> Result<(), String> {
        self.session.begin_enter_world();
        self.survival_story = Default::default();
        self.stormwind_gate = None;
        self.connected_bridge()?.send::<_, AuthChannel>(request)
    }

    pub fn send_create_character(&self, request: CreateCharacter) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, AuthChannel>(request)
            .map_err(SessionError)
    }

    /// A survival character: race and background, no class (`SurvivalCreateCharacter`).
    pub fn send_survival_create_character(
        &self,
        request: SurvivalCreateCharacter,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(request)
            .map_err(SessionError)
    }

    /// Fill a carried waterskin at open water (`FillWaterskin`).
    pub fn send_fill_waterskin(&self, item_guid: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(shared::protocol::FillWaterskin { item_guid })
            .map_err(SessionError)
    }

    /// Boil a carried waterskin at a lit Survival campfire.
    pub fn send_boil_waterskin(&self, item_guid: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(shared::protocol::BoilWaterskin { item_guid })
            .map_err(SessionError)
    }

    /// Whether the player plays a survival character: it was chosen from the survival
    /// mode's character list.
    pub fn is_survivor(&self) -> bool {
        self.session.game_modes.current == shared::protocol::GAME_MODE_SURVIVAL
    }

    /// Ask the server for the survival stats of the survivor's items not asked for yet.
    pub fn request_survival_items(
        &mut self,
        item_ids: impl IntoIterator<Item = u32>,
    ) -> Result<(), SessionError> {
        if !self.is_survivor() {
            return Ok(());
        }
        let bridge = self
            .bridge
            .as_ref()
            .ok_or_else(|| SessionError("No active account connection".into()))?;
        for request in self.survival_items.requests_for(item_ids) {
            bridge
                .send::<_, SurvivalChannel>(request)
                .map_err(SessionError)?;
        }
        Ok(())
    }

    /// Lights a carried survival light (`Some`) or puts it out (`SurvivalLightRequest`).
    pub fn send_survival_light(
        &self,
        kind: Option<shared::protocol::SurvivalLightKind>,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(shared::protocol::SurvivalLightRequest { kind })
            .map_err(SessionError)
    }

    /// Take a corpse stash's contents back into the bags (`RecoverCorpseStash`).
    pub fn send_recover_corpse_stash(&self, stash_id: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(shared::protocol::RecoverCorpseStash { stash_id })
            .map_err(SessionError)
    }

    /// Character select's game mode button (`AutoConnectToGameModeRealm`): asks the server
    /// for `mode_id`'s character list. Returns whether a request was sent; unknown,
    /// disabled or current modes and a switch in flight send nothing.
    pub fn select_game_mode(&mut self, mode_id: u32) -> Result<bool, SessionError> {
        self.bridge()?;
        let Some(request) = self.session.select_game_mode(mode_id) else {
            return Ok(false);
        };
        if let Err(error) = self.bridge()?.send::<_, AuthChannel>(request) {
            self.session.game_modes.pending = None;
            return Err(SessionError(error));
        }
        Ok(true)
    }

    pub fn send_delete_character(&self, character_id: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, AuthChannel>(DeleteCharacter { character_id })
            .map_err(SessionError)
    }

    pub fn send_player_input(&self, input: PlayerInput) -> Result<(), SessionError> {
        if self.session.screen != SessionScreen::InWorld || !self.session.gameplay_input_allowed() {
            return Ok(());
        }
        self.bridge()?
            .send::<_, InputChannel>(input)
            .map_err(SessionError)
    }

    pub fn send_transport_board_ack(&self, input: PlayerInput) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, AuthChannel>(input)
            .map_err(SessionError)
    }

    pub(crate) fn send_lfg<M: game_engine_network::WireMessage>(
        &self,
        request: M,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::LfgChannel>(request)
            .map_err(SessionError)
    }

    /// Bevy `send_target_to_server`: the selected unit's server entity bits, or None.
    pub fn send_set_target(&self, target: Option<u64>) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(SetTarget {
                target_entity: target,
            })
            .map_err(SessionError)
    }

    /// `CMSG_ATTACK_SWING`: start auto-attacking `target` (server entity bits).
    pub fn send_attack_swing(&self, target: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(AttackSwing { target })
            .map_err(SessionError)
    }

    /// `CMSG_PET_ACTION`: a pet bar button (`PetSpells.action_buttons` value) for `pet`,
    /// at `target` (Attack, spells) or the ground `position` (Move To, `Position` space).
    pub fn send_pet_action(&self, action: PetAction) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(action)
            .map_err(SessionError)
    }

    /// `CMSG_PET_SPELL_AUTOCAST` (`TogglePetAutocast`): autocast of the pet's `spell` on or
    /// off.
    pub fn send_pet_spell_autocast(&self, toggle: PetSpellAutocast) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(toggle)
            .map_err(SessionError)
    }

    /// `CMSG_ATTACK_STOP`.
    pub fn send_attack_stop(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(AttackStop)
            .map_err(SessionError)
    }

    /// `CastSpellByID`: the server validates the cast against `target` (server entity
    /// bits; `None` lets it use the replicated target) and its line of sight `witness`,
    /// and answers with `CastState`, cooldowns and combat log, or `CastFailed`.
    pub fn send_cast(
        &self,
        spell_id: u32,
        name: &str,
        target: Option<u64>,
        witness: Option<WitnessRay>,
    ) -> Result<(), SessionError> {
        if self.session.screen != SessionScreen::InWorld || !self.session.gameplay_input_allowed() {
            return Ok(());
        }
        self.bridge()?
            .send::<_, CombatChannel>(SpellCastIntent {
                target_item_guid: None,
                spell_id: Some(spell_id),
                destination: None,
                spell: name.to_owned(),
                target_entity: target,
                witness,
            })
            .map_err(SessionError)
    }

    /// Explicit ground/item-target intent; the server validates cast admission.
    pub fn send_spell_intent(&self, intent: SpellCastIntent) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(intent)
            .map_err(SessionError)
    }

    /// `CancelUnitBuff`: the server validates and removes a helpful player aura.
    pub fn send_cancel_aura(
        &self,
        request: shared::protocol::CancelAura,
    ) -> Result<(), SessionError> {
        if self.session.screen != SessionScreen::InWorld || !self.session.gameplay_input_allowed() {
            return Ok(());
        }
        self.bridge()?
            .send::<_, CombatChannel>(request)
            .map_err(SessionError)
    }

    /// Key-up requests release only; the server validates the matching active empower.
    pub fn send_empower_release(&self, spell_id: u32) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(shared::protocol::ReleaseEmpowerSpell { spell_id })
            .map_err(SessionError)
    }

    /// `SpellStopCasting`: cancel the current cast.
    pub fn send_stop_cast(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(StopSpellCast)
            .map_err(SessionError)
    }

    /// Retail `Dismount()` (`CMSG_CANCEL_MOUNT_AURA`): the server removes the mount aura.
    pub fn send_cancel_mount_aura(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(shared::protocol::CancelMountAura)
            .map_err(SessionError)
    }

    pub fn send_board_vehicle(&self, driver: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(shared::protocol::BoardVehicle { driver })
            .map_err(SessionError)
    }

    pub fn send_exit_vehicle(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(shared::protocol::ExitVehicle)
            .map_err(SessionError)
    }

    pub(crate) fn ready_check_difficulty_name(
        &self,
        catalog: &game_engine_ui_model::ready_check_difficulty::ReadyCheckDifficulties,
    ) -> Result<Option<String>, String> {
        let current = self.world_server_info.map(|info| info.difficulty_id);
        let selected = if self.group.is_raid {
            self.raid_difficulty
                .map(|selection| selection.difficulty_id)
        } else {
            self.dungeon_difficulty
        };
        catalog.listener_name(current, selected)
    }

    /// `SetDungeonDifficultyID`; the server validates it and answers `DungeonDifficultySet`.
    pub fn send_set_dungeon_difficulty(&self, difficulty_id: u32) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InstanceChannel>(SetDungeonDifficulty { difficulty_id })
            .map_err(SessionError)
    }

    pub fn send_leave_instance(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InstanceChannel>(shared::protocol::LeaveInstance)
            .map_err(SessionError)
    }

    pub fn send_housing(
        &self,
        request: shared::protocol::HousingRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::HousingChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_mount(&self, mount_id: u32, dismiss: bool) -> Result<(), SessionError> {
        if dismiss {
            self.bridge()?
                .send::<_, shared::protocol::CollectionChannel>(shared::protocol::DismissMount)
                .map_err(SessionError)
        } else {
            self.bridge()?
                .send::<_, shared::protocol::CollectionChannel>(shared::protocol::SummonMount {
                    mount_id,
                })
                .map_err(SessionError)
        }
    }

    pub fn send_mount_favourite(&self, mount_id: u32, favourite: bool) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::CollectionChannel>(shared::protocol::SetMountFavourite {
                mount_id,
                favourite,
            })
            .map_err(SessionError)
    }

    pub fn send_random_favourite_mount(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::CollectionChannel>(
                shared::protocol::SummonRandomFavouriteMount,
            )
            .map_err(SessionError)
    }

    pub fn send_use_toy(&self, request: shared::protocol::UseToy) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::CollectionChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_toy_favourite(&self, item_id: u32, favourite: bool) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::CollectionChannel>(shared::protocol::SetToyFavourite {
                item_id,
                favourite,
            })
            .map_err(SessionError)
    }

    /// Persist an action assignment; rejected requests return the unchanged snapshot.
    pub fn send_set_action_button(
        &self,
        request: shared::protocol::SetActionButton,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, TalentChannel>(request)
            .map_err(SessionError)
    }

    /// `SetSpecialization(spec_id)`; the server answers `SpecializationChanged` and the
    /// spec's spells.
    pub fn send_set_specialization(&self, spec_id: u32) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, TalentChannel>(SetSpecialization { spec_id })
            .map_err(SessionError)
    }

    pub fn send_commit_traits(
        &self,
        request: shared::protocol::CommitTraitConfig,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, TalentChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_trait_loadout(
        &self,
        request: shared::protocol::TraitLoadoutRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, TalentChannel>(request)
            .map_err(SessionError)
    }

    /// `CreatureTooltipQuery`; the server answers `CreatureTooltip` for the entry.
    pub fn send_creature_tooltip_query(&self, entry: u32) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, TooltipChannel>(CreatureTooltipQuery { entry })
            .map_err(SessionError)
    }

    pub fn send_raid_difficulty(
        &self,
        difficulty_id: u32,
        legacy: bool,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InstanceChannel>(shared::protocol::SetRaidDifficulty {
                difficulty_id,
                legacy,
            })
            .map_err(SessionError)
    }

    pub fn send_saved_instance_extend(
        &self,
        request: shared::protocol::SetSavedInstanceExtend,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InstanceChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_adventure_guide(
        &self,
        request: shared::protocol::AdventureGuideRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InstanceChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_renown(
        &self,
        request: shared::protocol::RenownRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InstanceChannel>(request)
            .map_err(SessionError)
    }

    pub fn take_trading_post_update(
        &mut self,
    ) -> Option<(
        std::sync::Arc<shared::protocol::TradingPostSnapshot>,
        Vec<game_engine_ui_collections::trading_post::Reply>,
    )> {
        if self.trading_post_replies.is_empty() {
            return None;
        }
        let snapshot = self.trading_post.clone()?;
        Some((snapshot, std::mem::take(&mut self.trading_post_replies)))
    }

    pub fn send_trading_post(
        &self,
        request: shared::protocol::TradingPostRequest,
    ) -> Result<(), SessionError> {
        eprintln!("TP_DELIVERY_HOST_SEND {request:?}");
        self.bridge()?
            .send::<_, InstanceChannel>(request)
            .map_err(SessionError)
    }

    /// `RequestRaidInfo()`; the server answers `InstanceInfo`.
    pub fn send_request_raid_info(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InstanceChannel>(RequestRaidInfo)
            .map_err(SessionError)
    }

    pub fn query_friends(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::FriendsChannel>(shared::protocol::QueryFriends)
            .map_err(SessionError)
    }

    pub fn add_friend(&self, name: String) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::FriendsChannel>(shared::protocol::AddFriend { name })
            .map_err(SessionError)
    }

    pub fn remove_friend(&self, name: String) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::FriendsChannel>(shared::protocol::RemoveFriend { name })
            .map_err(SessionError)
    }

    pub fn query_who(&self, query: String) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::WhoChannel>(shared::protocol::QueryWho { query })
            .map_err(SessionError)
    }

    /// Right-click on an NPC (`CMSG_GOSSIP_HELLO` and the role hellos).
    pub fn send_interact(&self, npc: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InteractionChannel>(InteractNpc { npc })
            .map_err(SessionError)
    }

    pub fn send_train(
        &self,
        request: shared::protocol::TrainerBuySpell,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::TrainerChannel>(request)
            .map_err(SessionError)
    }

    /// Paid Apply or an outfit/custom-set save (game_engine_ui_collections::transmog::TransmogSend).
    pub fn send_transmog(
        &self,
        request: game_engine_ui_collections::transmog::TransmogSend,
    ) -> Result<(), SessionError> {
        use game_engine_ui_collections::transmog::TransmogSend;
        let bridge = self.bridge()?;
        match request {
            TransmogSend::Apply(apply) => {
                bridge.send::<_, shared::protocol::TransmogChannel>(apply)
            }
            TransmogSend::SaveOutfit(save) => {
                bridge.send::<_, shared::protocol::TransmogChannel>(save)
            }
            TransmogSend::SaveCustomSet(save) => {
                bridge.send::<_, shared::protocol::TransmogChannel>(save)
            }
        }
        .map_err(SessionError)
    }

    pub fn send_transmog_query(&self, npc: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::TransmogChannel>(shared::protocol::RequestTransmog { npc })
            .map_err(SessionError)
    }

    pub fn send_pet_request(
        &self,
        request: game_engine_ui_collections::pet_journal::PetRequest,
    ) -> Result<(), SessionError> {
        use game_engine_ui_collections::pet_journal::PetRequest;
        use shared::protocol::{CollectionChannel, DismissPet, SummonPet};
        let bridge = self.bridge()?;
        match request {
            PetRequest::Summon(pet_id) => bridge.send::<_, CollectionChannel>(SummonPet { pet_id }),
            PetRequest::Dismiss => bridge.send::<_, CollectionChannel>(DismissPet),
        }
        .map_err(SessionError)
    }

    pub fn send_wild_battle_start(&self, creature: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::CollectionChannel>(shared::protocol::StartWildPetBattle {
                creature,
            })
            .map_err(SessionError)
    }
    pub fn send_wild_battle_action(
        &self,
        request: shared::protocol::WildPetBattleActionRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::CollectionChannel>(request)
            .map_err(SessionError)
    }
    pub fn send_pvp(
        &self,
        action: game_engine_ui_pvp::battleground::PvpAction,
    ) -> Result<(), SessionError> {
        use game_engine_ui_pvp::battleground::PvpAction;
        use shared::protocol::*;
        let bridge = self.bridge()?;
        let result = match action {
            PvpAction::Query => bridge.send::<_, PvpChannel>(QueryPvpStatus),
            PvpAction::SelectTalent { slot, talent_id } => {
                bridge.send::<_, PvpChannel>(SelectPvpTalent { slot, talent_id })
            }
            PvpAction::WarMode(enabled) => {
                bridge.send::<_, PvpChannel>(SetWarModeDesired { enabled })
            }
            PvpAction::Queue(battleground_id) => {
                bridge.send::<_, PvpChannel>(QueueForBattleground { battleground_id })
            }
            PvpAction::Arena(mode) => bridge.send::<_, PvpChannel>(QueueForArena { mode }),
            PvpAction::Rated(bracket) => bridge.send::<_, PvpChannel>(QueueForRatedPvp { bracket }),
            PvpAction::Target(entity) => bridge.send::<_, CombatChannel>(SetTarget {
                target_entity: Some(entity),
            }),
            PvpAction::Dequeue => bridge.send::<_, PvpChannel>(DequeueFromPvp),
            PvpAction::Respond { match_id, accepted } => {
                bridge.send::<_, PvpChannel>(RespondToBattlegroundInvite { match_id, accepted })
            }
            PvpAction::Leave(match_id) => {
                bridge.send::<_, PvpChannel>(LeaveBattleground { match_id })
            }
            PvpAction::RequeueSkirmish(match_id) => {
                bridge.send::<_, PvpChannel>(RequeueSkirmish { match_id })
            }
        };
        result.map_err(SessionError)
    }

    pub fn send_pet_queue(
        &self,
        request: shared::protocol::PetBattleQueueRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::CollectionChannel>(request)
            .map_err(SessionError)
    }
    pub fn send_pet_ability(
        &self,
        request: shared::protocol::SetBattlePetAbility,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::CollectionChannel>(request)
            .map_err(SessionError)
    }
    pub fn send_pet_loadout(
        &self,
        request: shared::protocol::SetBattlePetLoadout,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::CollectionChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_recipe_favorite(
        &self,
        request: shared::protocol::SetRecipeFavorite,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::ProfessionChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_profession_concentration(
        &self,
        request: shared::protocol::ProfessionConcentrationRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::ProfessionChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_crafting_operation(
        &self,
        request: shared::protocol::CraftingOperationRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::ProfessionChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_profession_specialization(
        &self,
        request: shared::protocol::ProfessionSpecializationRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::ProfessionChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_crafting_order(
        &self,
        request: shared::protocol::CraftingOrderRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::ProfessionChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_craft_recipe(
        &self,
        request: shared::protocol::CraftRecipe,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::ProfessionChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_summon_response(
        &self,
        response: shared::protocol::SummonResponse,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InteractionChannel>(response)
            .map_err(SessionError)
    }

    pub fn send_use_game_object(&self, object: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InteractionChannel>(UseGameObject { object })
            .map_err(SessionError)
    }

    pub fn send_challenge_request(
        &self,
        request: shared::protocol::ChallengeRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::InstanceChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_stable_request(&self, request: PetStableRequest) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, PetStableChannel>(request)
            .map_err(SessionError)
    }

    /// A BankFrame request to the open banker `npc`.
    pub fn send_bank_request(&self, npc: u64, request: &BankRequest) -> Result<(), SessionError> {
        let bridge = self.bridge()?;
        match request.clone() {
            BankRequest::Deposit {
                bank,
                tab,
                item_guid,
            } => bridge.send::<_, BankChannel>(BankDeposit {
                npc,
                bank,
                tab,
                item_guid,
            }),
            BankRequest::Withdraw { bank, tab, slot } => {
                bridge.send::<_, BankChannel>(BankWithdraw {
                    npc,
                    bank,
                    tab,
                    slot,
                })
            }
            BankRequest::PurchaseTab { bank } => {
                bridge.send::<_, BankChannel>(BankPurchaseTab { npc, bank })
            }
            BankRequest::Money {
                bank,
                copper,
                deposit,
            } => bridge.send::<_, BankChannel>(BankMoneyTransfer {
                npc,
                bank,
                copper,
                deposit,
            }),
            BankRequest::AutoDeposit {
                bank,
                include_reagents,
            } => bridge.send::<_, BankChannel>(BankAutoDeposit {
                npc,
                bank,
                include_reagents,
            }),
            BankRequest::UpdateTab {
                bank,
                tab,
                name,
                icon,
                deposit_flags,
            } => bridge.send::<_, BankChannel>(BankUpdateTabSettings {
                npc,
                bank,
                tab,
                name,
                icon,
                deposit_flags,
            }),
        }
        .map_err(SessionError)
    }

    /// A GuildBankFrame request to the open Guild Vault `object`.
    pub fn send_guild_bank_request(
        &self,
        object: u64,
        request: &GuildBankRequest,
    ) -> Result<(), SessionError> {
        let bridge = self.bridge()?;
        match request.clone() {
            GuildBankRequest::Deposit { tab, item_guid } => {
                bridge.send::<_, GuildBankChannel>(GuildBankDeposit {
                    object,
                    tab,
                    item_guid,
                })
            }
            GuildBankRequest::Withdraw { tab, slot } => {
                bridge.send::<_, GuildBankChannel>(GuildBankWithdraw { object, tab, slot })
            }
            GuildBankRequest::Move {
                from_tab,
                from_slot,
                to_tab,
                to_slot,
                count,
            } => bridge.send::<_, GuildBankChannel>(GuildBankMove {
                object,
                from_tab,
                from_slot,
                to_tab,
                to_slot,
                count,
            }),
            GuildBankRequest::Money { copper, deposit } => {
                bridge.send::<_, GuildBankChannel>(GuildBankMoneyTransfer {
                    object,
                    copper,
                    deposit,
                })
            }
            GuildBankRequest::BuyTab => {
                bridge.send::<_, GuildBankChannel>(GuildBankBuyTab { object })
            }
            GuildBankRequest::SetTabInfo { tab, name, icon } => {
                bridge.send::<_, GuildBankChannel>(GuildBankSetTabInfo {
                    object,
                    tab,
                    name,
                    icon,
                })
            }
            GuildBankRequest::SetTabText { tab, text } => {
                bridge.send::<_, GuildBankChannel>(GuildBankSetTabText { object, tab, text })
            }
            GuildBankRequest::QueryLog { tab } => {
                bridge.send::<_, GuildBankChannel>(GuildBankQueryLog { object, tab })
            }
        }
        .map_err(SessionError)
    }

    pub fn send_guild_rank_request(
        &self,
        request: shared::protocol::GuildRankRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::GuildChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_guild_tabard(
        &self,
        request: shared::protocol::GuildTabardRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::GuildChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_guild_charter(
        &self,
        request: shared::protocol::GuildCharterRequest,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::GuildChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_guild_command(
        &self,
        command: game_engine_ui_model::guild_ranks::GuildCommand,
    ) -> Result<(), SessionError> {
        use game_engine_ui_model::guild_ranks::GuildCommand;
        use shared::protocol::*;
        let bridge = self.bridge()?;
        match command {
            GuildCommand::Invite(target_character_name) => {
                bridge.send::<_, AuthChannel>(GuildInviteRequest {
                    target_character_name,
                })
            }
            GuildCommand::GroupInvite(name) => {
                bridge.send::<_, GroupChannel>(GroupInviteIntent { name })
            }
            GuildCommand::AcceptInvite => bridge.send::<_, AuthChannel>(GuildAcceptInviteRequest),
            GuildCommand::DeclineInvite => bridge.send::<_, AuthChannel>(GuildDeclineInviteRequest),
            GuildCommand::SetMotd(text) => bridge.send::<_, GuildChannel>(SetGuildMotd { text }),
            GuildCommand::SetInfo(text) => bridge.send::<_, GuildChannel>(SetGuildInfo { text }),
            GuildCommand::Query => bridge.send::<_, GuildChannel>(QueryGuild),
            GuildCommand::QueryEventLog => {
                bridge.send::<_, GuildChannel>(GuildRankRequest::QueryEventLog)
            }
            GuildCommand::News(request) => bridge.send::<_, GuildChannel>(request),
            GuildCommand::ChatHistory => {
                bridge.send::<_, AuthChannel>(ChatHistoryRequest { limit: 100 })
            }
            GuildCommand::Chat { officer, text } => {
                let sender = self
                    .session
                    .selected_character_name
                    .clone()
                    .ok_or_else(|| {
                        SessionError("Guild chat requires a selected character".into())
                    })?;
                bridge.send::<_, ChatChannel>(ChatMessage {
                    sender,
                    content: text,
                    channel: if officer {
                        ChatType::Officer
                    } else {
                        ChatType::Guild
                    },
                })
            }
        }
        .map_err(SessionError)
    }

    pub fn send_mail_request(&self, request: MailRequest) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, MailChannel>(request)
            .map_err(SessionError)
    }

    pub fn send_death(
        &self,
        request: game_engine_ui_model::death_flow::DeathRequest,
    ) -> Result<(), SessionError> {
        use game_engine_ui_model::death_flow::DeathRequest;
        use shared::protocol::{
            AcceptSpiritHealerResurrection, DeathChannel, ReleaseSpirit, ResurrectAtCorpse,
            UseStuckEscape,
        };
        let bridge = self.bridge()?;
        match request {
            DeathRequest::Resurrection {
                caster,
                spell_id,
                accept,
            } => bridge.send::<_, DeathChannel>(shared::protocol::ResurrectionResponse {
                caster,
                spell_id,
                accept,
            }),
            DeathRequest::Release => bridge.send::<_, DeathChannel>(ReleaseSpirit),
            DeathRequest::Corpse => bridge.send::<_, DeathChannel>(ResurrectAtCorpse),
            DeathRequest::Stuck => bridge.send::<_, DeathChannel>(UseStuckEscape),
            DeathRequest::SpiritHealer => {
                bridge.send::<_, DeathChannel>(AcceptSpiritHealerResurrection)
            }
        }
        .map_err(SessionError)
    }

    pub fn send_trade(&self, request: TradeRequest) -> Result<(), SessionError> {
        let bridge = self.bridge()?;
        match request {
            TradeRequest::Initiate(target_name) => {
                bridge.send::<_, TradeChannel>(InitiateTrade { target_name })
            }
            TradeRequest::Accept => bridge.send::<_, TradeChannel>(AcceptTrade),
            TradeRequest::Decline => bridge.send::<_, TradeChannel>(DeclineTrade),
            TradeRequest::Cancel => bridge.send::<_, TradeChannel>(CancelTrade),
            TradeRequest::SetItem(item) => bridge.send::<_, TradeChannel>(item),
            TradeRequest::ClearItem(slot) => {
                bridge.send::<_, TradeChannel>(ClearTradeItem { slot })
            }
            TradeRequest::SetMoney(copper) => {
                bridge.send::<_, TradeChannel>(SetTradeMoney { copper })
            }
            TradeRequest::Confirm => bridge.send::<_, TradeChannel>(ConfirmTrade),
            TradeRequest::CancelAccept => bridge.send::<_, TradeChannel>(CancelTradeAccept),
        }
        .map_err(SessionError)
    }

    pub fn send_mail(&self, mail: SendMail) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, MailChannel>(mail)
            .map_err(SessionError)
    }

    /// Original cursor requests; only server InventoryDelta changes local contents.
    pub fn send_inventory_request(
        &self,
        request: &game_engine_ui_model::bag_data::InventoryRequest,
    ) -> Result<(), SessionError> {
        use game_engine_ui_model::bag_data::InventoryRequest;
        use shared::protocol::InventoryChannel;
        let bridge = self.bridge()?;
        match request {
            InventoryRequest::Swap(request) => bridge.send::<_, InventoryChannel>(request.clone()),
            InventoryRequest::Equip(request) => bridge.send::<_, InventoryChannel>(request.clone()),
            InventoryRequest::Split(request) => bridge.send::<_, InventoryChannel>(request.clone()),
            InventoryRequest::Destroy(request) => {
                bridge.send::<_, InventoryChannel>(request.clone())
            }
            InventoryRequest::Use(request) => bridge.send::<_, InventoryChannel>(request.clone()),
        }
        .map_err(SessionError)
    }

    pub fn send_group_loot_choice(
        &self,
        choice: shared::protocol::GroupLootChoice,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, LootChannel>(choice)
            .map_err(SessionError)
    }

    pub fn request_group_loot_history(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, LootChannel>(shared::protocol::GroupLootHistoryRequest)
            .map_err(SessionError)
    }

    pub fn send_loot_unit(&self, corpse: u64, auto: bool) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, LootChannel>(LootUnit { corpse, auto })
            .map_err(SessionError)
    }

    pub fn send_loot_slot(&self, corpse: u64, slot: u8) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, LootChannel>(LootSlotRequest { corpse, slot })
            .map_err(SessionError)
    }

    pub fn send_loot_release(&self, corpse: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, LootChannel>(LootRelease { corpse })
            .map_err(SessionError)
    }

    /// Take a slot of the open survival container (`LootSlot(i)`).
    pub fn send_survival_container_take(&self, object: u64, slot: u8) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(shared::protocol::SurvivalContainerTake { object, slot })
            .map_err(SessionError)
    }

    /// Close the survival container window (`CloseLoot()`).
    pub fn send_survival_container_release(&self, object: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(shared::protocol::SurvivalContainerRelease { object })
            .map_err(SessionError)
    }

    /// A survival bases request (`survival_wp10_messages`): placing, repairing and taking
    /// down structures, stopping a build, locks, grants and storage.
    pub fn send_survival_base<M: game_engine_network::WireMessage>(
        &self,
        message: M,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(message)
            .map_err(SessionError)
    }

    /// A survival story delivery or prestige reset (`survival_wp15_messages`).
    pub fn send_survival_story<M: game_engine_network::WireMessage>(
        &self,
        message: M,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(message)
            .map_err(SessionError)
    }

    /// Stop the survivor's search or craft (`SpellStopCasting`).
    pub fn send_survival_cancel_action(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(shared::protocol::SurvivalCancelAction)
            .map_err(SessionError)
    }

    /// Stop the survivor's field work (`SpellStopCasting`).
    pub fn send_survival_cancel_field_work(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(shared::protocol::SurvivalCancelFieldWork)
            .map_err(SessionError)
    }

    /// Stop felling a tree (`SpellStopCasting` on Harvesting Timber).
    pub fn send_survival_cancel_woodcutting(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(shared::protocol::SurvivalCancelWoodcutting)
            .map_err(SessionError)
    }

    /// Stop fishing (`SpellStopCasting` on the Fishing channel).
    pub fn send_survival_stop_fishing(&self) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(shared::protocol::SurvivalStopFishing)
            .map_err(SessionError)
    }

    /// Hold or release the reel while a fish is on the line.
    pub fn send_survival_reel(
        &self,
        reel: shared::protocol::SurvivalReel,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(reel)
            .map_err(SessionError)
    }

    /// Craft a survival recipe (the ProfessionsFrame's Create / Create All).
    pub fn send_survival_craft(
        &self,
        craft: shared::protocol::SurvivalCraft,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, SurvivalChannel>(craft)
            .map_err(SessionError)
    }

    /// Ask for the quest markers of NPCs the client sees (`CMSG_QUEST_GIVER_STATUS_MULTIPLE_QUERY`).
    pub fn send_quest_giver_status_query(&self, npcs: Vec<u64>) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, QuestChannel>(QuestGiverStatusQuery { npcs })
            .map_err(SessionError)
    }

    /// A quest giver frame, quest log or gossip request (Bevy `networking/quests.rs`
    /// `send_request`).
    pub fn send_quest_request(&self, request: NpcInteractionRequest) -> Result<(), SessionError> {
        use NpcInteractionRequest as R;
        let bridge = self.bridge()?;
        match request {
            R::Hello { npc } => bridge.send::<_, QuestChannel>(QuestGiverHello { npc }),
            R::SelectGossip { npc, option_id } => {
                bridge.send::<_, InteractionChannel>(SelectGossipOption { npc, option_id })
            }
            R::QueryQuest { npc, quest_id } => {
                bridge.send::<_, QuestChannel>(QuestGiverQueryQuest { npc, quest_id })
            }
            R::Accept { npc, quest_id } => {
                bridge.send::<_, QuestChannel>(QuestGiverAcceptQuest { npc, quest_id })
            }
            R::Complete { npc, quest_id } => {
                bridge.send::<_, QuestChannel>(QuestGiverCompleteQuest { npc, quest_id })
            }
            R::ChooseReward {
                npc,
                quest_id,
                choice,
            } => bridge.send::<_, QuestChannel>(QuestGiverChooseReward {
                npc,
                quest_id,
                choice_index: choice,
            }),
            R::Abandon { quest_id } => bridge.send::<_, QuestChannel>(AbandonQuest { quest_id }),
            R::SetWatched { quest_id, watched } => {
                bridge.send::<_, QuestChannel>(SetQuestWatched { quest_id, watched })
            }
            R::Share { quest_id } => {
                bridge.send::<_, QuestChannel>(shared::protocol::PushQuestToParty { quest_id })
            }
            R::RespondShare { offer_id, accepted } => {
                bridge.send::<_, QuestChannel>(shared::protocol::QuestPushResponse {
                    offer_id,
                    accepted,
                })
            }
            R::Close { npc } => bridge.send::<_, InteractionChannel>(CloseInteraction { npc }),
        }
        .map_err(SessionError)
    }

    pub fn send_activate_taxi(
        &self,
        request: shared::protocol::ActivateTaxi,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::TaxiChannel>(request)
            .map_err(SessionError)
    }

    /// The player closed the NPC's frame (`CMSG_CLOSE_INTERACTION`).
    pub fn send_close_interaction(&self, npc: u64) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InteractionChannel>(CloseInteraction { npc })
            .map_err(SessionError)
    }

    pub fn send_gossip_option(&self, npc: u64, option_id: u32) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, InteractionChannel>(SelectGossipOption { npc, option_id })
            .map_err(SessionError)
    }
    pub fn send_auction_request(&self, request: AuctionRequest) -> Result<(), SessionError> {
        let bridge = self.bridge()?;
        match request {
            AuctionRequest::Open => bridge.send::<_, AuctionChannel>(OpenAuctionHouse),
            AuctionRequest::Browse(query) => {
                bridge.send::<_, AuctionChannel>(QueryAuctionBrowse { query })
            }
            AuctionRequest::Listings(query) => {
                bridge.send::<_, AuctionChannel>(QueryAuctions { query })
            }
            AuctionRequest::Owned => bridge.send::<_, AuctionChannel>(QueryOwnedAuctions),
            AuctionRequest::Bids => bridge.send::<_, AuctionChannel>(QueryBidAuctions),
            AuctionRequest::Inventory => bridge.send::<_, AuctionChannel>(QueryAuctionInventory),
            AuctionRequest::Create(request) => bridge.send::<_, AuctionChannel>(request),
            AuctionRequest::Bid(request) => bridge.send::<_, AuctionChannel>(request),
            AuctionRequest::Buyout(request) => bridge.send::<_, AuctionChannel>(request),
            AuctionRequest::Cancel(request) => bridge.send::<_, AuctionChannel>(request),
        }
        .map_err(SessionError)
    }

    /// A MerchantFrame request to the open vendor `npc` (Bevy `send_merchant_requests`).
    pub fn send_merchant_request(
        &self,
        npc: u64,
        request: &MerchantRequest,
    ) -> Result<(), SessionError> {
        let bridge = self.bridge()?;
        match *request {
            MerchantRequest::Buy {
                slot,
                item_id,
                count,
                destination,
            } => bridge.send::<_, MerchantChannel>(BuyItem {
                npc,
                slot,
                item_id,
                count,
                destination,
            }),
            MerchantRequest::SellAllJunk => {
                bridge.send::<_, MerchantChannel>(SellAllJunkItems { npc })
            }
            MerchantRequest::Sell { item_guid, count } => {
                bridge.send::<_, MerchantChannel>(SellItem {
                    npc,
                    item_guid,
                    count,
                })
            }
            MerchantRequest::Buyback { slot } => {
                bridge.send::<_, MerchantChannel>(BuybackItemRequest { npc, slot })
            }
            MerchantRequest::Repair { item_guid } => {
                bridge.send::<_, MerchantChannel>(RepairItem {
                    npc,
                    item_guid,
                    guild_bank: false,
                })
            }
            MerchantRequest::GuildRepairAll => bridge.send::<_, MerchantChannel>(RepairItem {
                npc,
                item_guid: None,
                guild_bank: true,
            }),
        }
        .map_err(SessionError)
    }

    pub fn send_achievement_request(
        &self,
        request: shared::protocol::QueryAchievementCatalog,
    ) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, shared::protocol::AchievementChannel>(request)
            .map_err(SessionError)
    }

    /// A chat edit box line (Bevy `send_chat_message`); the server echoes it to its hearers.
    pub fn send_chat(&self, message: ChatMessage) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, ChatChannel>(message)
            .map_err(SessionError)
    }

    /// `SetRaidTarget(unit, icon)`: icon 1–8 on the unit's server entity bits, 0 clears.
    pub fn send_raid_target(&self, target: u64, icon: u8) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, GroupChannel>(SetRaidTarget { target, icon })
            .map_err(SessionError)
    }

    /// `Minimap:PingLocation`: the server relays it to the other group members.
    pub fn send_minimap_ping(&self, request: MinimapPingRequest) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, GroupChannel>(request)
            .map_err(SessionError)
    }

    /// A group request from chat or the invite popup, on `GroupChannel` as the root
    /// client's `send_group_command` sends it.
    pub fn send_group(&self, command: GroupCommand) -> Result<(), SessionError> {
        let bridge = self.bridge()?;
        match command {
            GroupCommand::Invite(name) => {
                bridge.send::<_, GroupChannel>(GroupInviteIntent { name })
            }
            GroupCommand::Uninvite(name) => {
                bridge.send::<_, GroupChannel>(GroupUninviteIntent { name })
            }
            GroupCommand::SetAssistant { name, assistant } => {
                bridge.send::<_, GroupChannel>(SetGroupAssistant { name, assistant })
            }
            GroupCommand::Promote(name) => {
                bridge.send::<_, GroupChannel>(PromoteGroupLeader { name })
            }
            GroupCommand::Leave => bridge.send::<_, GroupChannel>(LeaveGroup),
            GroupCommand::ConvertToRaid => bridge.send::<_, GroupChannel>(ConvertGroupToRaid),
            GroupCommand::ConvertToParty => bridge.send::<_, GroupChannel>(ConvertGroupToParty),
            GroupCommand::SetSubgroup { name, subgroup } => {
                bridge.send::<_, GroupChannel>(SetRaidSubgroup { name, subgroup })
            }
            GroupCommand::SetRole { name, role } => {
                bridge.send::<_, GroupChannel>(SetGroupRole { name, role })
            }
            GroupCommand::SetLootMethod(method) => {
                bridge.send::<_, GroupChannel>(shared::protocol::SetGroupLootMethod { method })
            }
            GroupCommand::SetLootThreshold(quality) => {
                bridge.send::<_, GroupChannel>(shared::protocol::SetGroupLootThreshold { quality })
            }
            GroupCommand::StartReadyCheck => bridge.send::<_, GroupChannel>(StartReadyCheck),
            GroupCommand::Countdown(seconds) => {
                bridge.send::<_, GroupChannel>(GroupCountdownRequest { seconds })
            }
            GroupCommand::RespondReadyCheck(ready) => {
                bridge.send::<_, GroupChannel>(RespondReadyCheck { ready })
            }
            GroupCommand::RespondInvite(accept) => {
                bridge.send::<_, GroupChannel>(RespondGroupInvite { accept })
            }
        }
        .map_err(SessionError)
    }

    /// `/dance`, `/wave`, ...: the server plays the emote and sends its chat line.
    pub fn send_emote(&self, intent: EmoteIntent) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, ChatChannel>(intent)
            .map_err(SessionError)
    }

    /// `CMSG_STAND_STATE_CHANGE`: ask the server to stand, sit, sleep or kneel.
    pub fn send_stand_state(&self, state: StandState) -> Result<(), SessionError> {
        self.bridge()?
            .send::<_, CombatChannel>(StandStateIntent { state })
            .map_err(SessionError)
    }

    /// Called by the host only after the destination is ready for world entry.
    pub fn finish_world_port(&mut self) -> Result<(), SessionError> {
        self.session.finish_world_port();
        if self.session.loaded_world_port().is_some() {
            self.bridge()?
                .send::<_, TransferChannel>(WorldPortAck)
                .map_err(SessionError)?;
            self.session.take_world_port_ack();
        }
        Ok(())
    }

    fn load_layout_username(&mut self, request: &AuthRequest) -> Result<(), String> {
        if self.pending_layout_username.is_some() {
            return Ok(());
        }
        use game_engine_core::ui_layout_account::read_token_account;
        let username = match request {
            AuthRequest::Login(request) => match &request.token {
                Some(token) => read_token_account(&layout_accounts_path(), &self.hostname, token)?,
                None => request.username.clone(),
            },
            AuthRequest::Register(request) => request.username.clone(),
        };
        self.pending_layout_username = Some(username);
        Ok(())
    }

    fn persist_layout_username(&mut self, token: &str) -> Result<(), String> {
        let username = self
            .pending_layout_username
            .as_deref()
            .ok_or("Authenticated session has no HUD layout account")?;
        game_engine_core::ui_layout_account::persist_token_account(
            &layout_accounts_path(),
            &self.hostname,
            token,
            username,
        )?;
        self.layout_username = self.pending_layout_username.take();
        Ok(())
    }

    pub(crate) fn hud_layout_path(&self) -> Result<PathBuf, String> {
        self.signed_in_hud_layout_path()?
            .ok_or_else(|| "HUD layouts require an authenticated account".into())
    }

    pub(crate) fn signed_in_hud_layout_path(&self) -> Result<Option<PathBuf>, String> {
        let Some(username) = self.layout_username.as_deref() else {
            return Ok(None);
        };
        self.account_ui_layout_path(username).map(Some)
    }

    fn account_ui_layout_path(&self, username: &str) -> Result<PathBuf, String> {
        let base =
            game_engine_core::client_options_data::options_path().with_file_name("ui_layout.ron");
        game_engine_core::ui_layout_account::account_layout_path(&base, &self.hostname, username)
    }

    fn remembered_game_mode(&self) -> Result<Option<u32>, String> {
        let Some(username) = self.pending_layout_username.as_deref() else {
            return Ok(None);
        };
        game_engine_core::ui_layout_data::last_game_mode(&self.account_ui_layout_path(username)?)
    }

    fn remember_current_game_mode(&self) -> Result<(), String> {
        if let Some(path) = self.signed_in_hud_layout_path()? {
            game_engine_core::ui_layout_data::save_last_game_mode(
                &path,
                self.session.game_modes.current,
            )?;
        }
        Ok(())
    }

    fn saved_token_path(&self) -> PathBuf {
        token_path(&self.token_root, Some(&self.hostname))
    }

    fn read_token(&self) -> Result<Option<String>, String> {
        let path = self.saved_token_path();
        match fs::read_to_string(&path) {
            Ok(token) => Ok(normalize_auth_token(&token)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("Read saved session {}: {error}", path.display())),
        }
    }

    /// Drain transport events into account events. Every failure here (transport,
    /// protocol decode, auth, token persistence) is a session failure.
    pub fn poll(&mut self) -> Result<Vec<AccountEvent>, SessionError> {
        self.poll_events().map_err(SessionError)
    }

    fn poll_events(&mut self) -> Result<Vec<AccountEvent>, String> {
        let events = match self.bridge.as_mut() {
            Some(bridge) => bridge.drain_events()?,
            None => return Ok(Vec::new()),
        };
        let mut output = Vec::new();
        for event in events {
            match event {
                Event::Connected => {
                    self.set_link_connected(true);
                    self.session.receive_connected();
                }
                Event::ProtocolRejected(reason) => self.session.receive_protocol_rejected(reason),
                Event::Disconnected(reason) => {
                    self.adventure_guide = None;
                    self.trading_post = None;
                    self.trading_post_replies.clear();
                    self.renown = None;
                    self.currencies = None;
                    self.dungeon_objectives = Default::default();
                    self.scenario_objectives = Default::default();
                    self.achievements = Default::default();
                    self.achievement_requests.clear();
                    self.set_link_connected(false);
                    output.push(AccountEvent::ReplicationEnded);
                    let effects = match reason.as_deref() {
                        Some(reason @ HANDSHAKE_TIMEOUT_REASON) => {
                            self.session.receive_connect_failed(reason)
                        }
                        reason => self.session.receive_disconnected_with_reason(reason),
                    };
                    self.apply_effects(effects, &mut output)?;
                }
                Event::Message(message) => self.dispatch_message(message, &mut output)?,
                Event::ReplicationStarted(schema) => {
                    output.push(AccountEvent::ReplicationStarted(schema))
                }
                Event::Replication(batch) => output.push(AccountEvent::Replication(batch)),
            }
            if self.bridge.is_none() {
                break;
            }
        }
        // Finish the old event batch before creating a replacement worker. Reset effects stop
        // and join the old worker, and the loop above discards its remaining queued events.
        if self.bridge.is_none() && self.session.reconnect_phase == ReconnectPhase::PendingConnect {
            self.start_transport("", "", false)?;
        }
        Ok(output)
    }

    fn dispatch_message(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        if Self::is_account_state_message(&message) {
            return self.dispatch_account_state_message(message, output);
        }
        let message = match quest_message(message)? {
            Ok(quest) => {
                output.push(AccountEvent::Quest(quest));
                return Ok(());
            }
            Err(message) => message,
        };
        if Self::is_mirror_timer_message(&message) {
            return Self::dispatch_mirror_timer_message(message, output);
        }
        if message.is::<shared::protocol::SurvivalStatus>() {
            output.push(AccountEvent::SurvivalStatus(Box::new(decode(message)?)));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalInteriorState>() {
            output.push(AccountEvent::SurvivalInteriorState(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalPartyNeeds>() {
            output.push(AccountEvent::SurvivalPartyNeeds(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalHealth>() {
            output.push(AccountEvent::SurvivalHealth(Box::new(decode(message)?)));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalTriage>() {
            output.push(AccountEvent::SurvivalTriage(Box::new(decode(message)?)));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalCorpseStashes>() {
            output.push(AccountEvent::SurvivalCorpseStashes(decode(message)?));
            return Ok(());
        }
        if message.is::<MailboxContents>() {
            output.push(AccountEvent::Mail(MailMessage::Contents(decode(message)?)));
            return Ok(());
        }
        if message.is::<MailFailed>() {
            output.push(AccountEvent::Mail(MailMessage::Failed(decode(message)?)));
            return Ok(());
        }
        if message.is::<MailSent>() {
            output.push(AccountEvent::Mail(MailMessage::Sent(decode(message)?)));
            return Ok(());
        }
        if message.is::<PendingMail>() {
            output.push(AccountEvent::Mail(MailMessage::Pending(decode(message)?)));
            return Ok(());
        }
        if message.is::<shared::protocol::TransmogState>() {
            output.push(AccountEvent::TransmogState(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::TransmogFailed>() {
            output.push(AccountEvent::TransmogFailed(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::TransmogOutfitFailed>() {
            output.push(AccountEvent::TransmogOutfitFailed(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::TrainerList>() {
            output.push(AccountEvent::TrainerList(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::TrainerBuyFailed>() {
            output.push(AccountEvent::TrainerFailed(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::CurrencyStateUpdate>() {
            let update: shared::protocol::CurrencyStateUpdate = decode(message)?;
            if let Some(snapshot) = &update.snapshot {
                self.currencies = Some(snapshot.clone());
            }
            output.push(AccountEvent::Currency(update));
            return Ok(());
        }
        if message.is::<shared::protocol::CalendarStateUpdate>() {
            output.push(AccountEvent::Calendar(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::PvpStateUpdate>() {
            output.push(AccountEvent::Pvp(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::FriendsStateUpdate>() {
            let update: shared::protocol::FriendsStateUpdate = decode(message)?;
            if let Some(snapshot) = update.snapshot {
                self.friends = Some(snapshot);
            }
            self.friends_message = update.message;
            self.friends_error = update.error;
            return Ok(());
        }
        if message.is::<shared::protocol::WhoStateUpdate>() {
            let update: shared::protocol::WhoStateUpdate = decode(message)?;
            if let Some(snapshot) = update.snapshot {
                self.who = Some(snapshot);
            }
            self.who_message = update.message;
            self.who_error = update.error;
            return Ok(());
        }
        if message.is::<shared::protocol::PetJournalDetailsUpdate>() {
            output.push(AccountEvent::PetJournalDetails(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::PetBattleQueueUpdate>() {
            output.push(AccountEvent::PetBattleQueue(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::WildPetBattleUpdate>() {
            output.push(AccountEvent::WildPetBattle(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::CollectionStateUpdate>() {
            output.push(AccountEvent::Collections(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::ProfessionConcentrationUpdate>() {
            output.push(AccountEvent::ProfessionConcentration(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::CraftingOperationStateUpdate>() {
            output.push(AccountEvent::CraftingOperation(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::ProfessionSpecializationStateUpdate>() {
            output.push(AccountEvent::ProfessionSpecializations(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::CraftingOrderStateUpdate>() {
            output.push(AccountEvent::CraftingOrders(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::RecipeLearned>() {
            output.push(AccountEvent::RecipeLearned(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::ProfessionSnapshot>() {
            output.push(AccountEvent::Professions(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SummonRequest>() {
            output.push(AccountEvent::Summon(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::ResurrectionOffer>() {
            output.push(AccountEvent::Resurrection(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::DeathStateUpdate>() {
            output.push(AccountEvent::Death(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::FollowerDungeons>() {
            output.push(AccountEvent::FollowerDungeons(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::LfgStateUpdate>() {
            let update: shared::protocol::LfgStateUpdate = decode(message)?;
            if let Some(text) = update.error.as_ref().or(update.message.as_ref()) {
                output.push(AccountEvent::GroupNotice(text.clone()));
            }
            self.lfg = Some(update.clone());
            output.push(AccountEvent::Lfg(update));
            return Ok(());
        }
        if message.is::<TradeStateUpdate>() {
            output.push(AccountEvent::Trade(decode(message)?));
            return Ok(());
        }
        if is_loot_message(&message) {
            output.push(AccountEvent::Loot(receive_loot_message(message)?));
            return Ok(());
        }
        if message.is::<CombatEvent>() {
            output.push(AccountEvent::Combat(CombatMessage::Event(decode(message)?)));
            return Ok(());
        }
        if message.is::<PetSpells>() {
            self.pet_bar = Some(decode(message)?);
            return Ok(());
        }
        if message.is::<PetClearSpells>() {
            decode::<PetClearSpells>(message)?;
            self.pet_bar = None;
            return Ok(());
        }
        if message.is::<ControlUpdate>() {
            let update = decode::<ControlUpdate>(message)?;
            self.controlled_unit = if update.on {
                Some(update.unit)
            } else if self.controlled_unit == Some(update.unit) {
                None
            } else {
                self.controlled_unit
            };
            return Ok(());
        }
        if self.receive_spell_message(&message) {
            return self.dispatch_spell_message(message, output);
        }
        if message.is::<RestStateUpdate>() {
            output.push(AccountEvent::RestState(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::ReputationStateUpdate>() {
            output.push(AccountEvent::Reputation(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::LoginSetTimeSpeed>() {
            output.push(AccountEvent::GameTime(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalClock>() {
            output.push(AccountEvent::SurvivalClock(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalLightStatus>() {
            output.push(AccountEvent::SurvivalLights(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalFootprints>() {
            output.push(AccountEvent::SurvivalFootprints(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::WorldEventForecast>() {
            output.push(AccountEvent::WorldEventForecast(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::WorldEventState>() {
            output.push(AccountEvent::WorldEventState(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalShelter>() {
            output.push(AccountEvent::SurvivalShelter(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalLightningStrike>() {
            output.push(AccountEvent::SurvivalLightningStrike(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::WorldEventNews>() {
            output.push(AccountEvent::WorldEventNews(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalFlood>() {
            output.push(AccountEvent::SurvivalFlood(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalDouseRefused>() {
            output.push(AccountEvent::SurvivalDouseRefused(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalTrees>() {
            output.push(AccountEvent::SurvivalTrees(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::LogXpGain>() {
            output.push(AccountEvent::XpGain(decode(message)?));
            return Ok(());
        }
        if crate::encounter::is_encounter_message(&message) {
            output.push(AccountEvent::Encounter(crate::encounter::decode_message(
                message,
            )?));
            return Ok(());
        }
        if message.is::<ChatMessage>() {
            output.push(AccountEvent::Chat(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::ChatHistoryResponse>() {
            output.push(AccountEvent::ChatHistory(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::CreatureTextSound>() {
            output.push(AccountEvent::CreatureTextSound(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::HordeWarning>() {
            output.push(AccountEvent::HordeWarning(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalRadio>() {
            output.push(AccountEvent::SurvivalRadio(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::HordeNearby>() {
            output.push(AccountEvent::HordeNearby(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::HordeEnded>() {
            output.push(AccountEvent::HordeEnded(decode(message)?));
            return Ok(());
        }
        if message.is::<EmoteEvent>() {
            output.push(AccountEvent::Emote(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::UnitEmoteEvent>() {
            output.push(AccountEvent::UnitEmote(decode(message)?));
            return Ok(());
        }
        if message.is::<CreatureTooltip>() {
            output.push(AccountEvent::CreatureTooltip(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::HousingReply>() {
            output.push(AccountEvent::Housing(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::MountJournalUpdate>() {
            output.push(AccountEvent::MountJournal(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::ToyCollectionUpdate>() {
            output.push(AccountEvent::Toys(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::ToyResult>() {
            output.push(AccountEvent::ToyResult(decode(message)?));
            return Ok(());
        }
        if message.is::<AppearanceCollectionUpdate>() {
            output.push(AccountEvent::Appearances(decode(message)?));
            return Ok(());
        }
        if Self::is_group_message(&message) {
            return self.dispatch_group_message(message, output);
        }
        self.dispatch_world_message(message, output)
    }

    fn is_account_state_message(message: &ProtocolMessage) -> bool {
        message.is::<shared::protocol::WorldQuestAvailability>()
            || message.is::<QuestLogSnapshot>()
            || message.is::<QuestLogUpdate>()
            || message.is::<QuestGiverStatusMultiple>()
            || message.is::<DungeonDifficultySet>()
            || message.is::<shared::protocol::WorldServerInfo>()
            || message.is::<shared::protocol::RaidDifficultySet>()
            || message.is::<InstanceInfo>()
            || message.is::<shared::protocol::DungeonProgress>()
            || message.is::<shared::protocol::ChallengeSnapshot>()
            || message.is::<shared::protocol::MythicPlusPageSnapshot>()
            || message.is::<shared::protocol::AdventureGuideSnapshot>()
            || message.is::<shared::protocol::AdventureGuideClock>()
            || message.is::<shared::protocol::TradingPostSnapshot>()
            || message.is::<shared::protocol::RenownSnapshot>()
            || message.is::<shared::protocol::PartyKeystoneSnapshot>()
            || message.is::<shared::protocol::ScenarioProgress>()
            || message.is::<shared::protocol::AchievementCatalogPage>()
            || message.is::<shared::protocol::AchievementStateUpdate>()
            || message.is::<shared::protocol::AchievementDelta>()
            || message.is::<DamageMeterSnapshot>()
            || message.is::<shared::protocol::ThreatUpdate>()
            || message.is::<shared::protocol::PlayerXpUpdate>()
            || message.is::<shared::protocol::SurvivalItemInfo>()
            || message.is::<shared::protocol::SurvivalLoad>()
            || message.is::<shared::protocol::SurvivalActionProgress>()
            || message.is::<shared::protocol::SurvivalRecipeList>()
            || message.is::<shared::protocol::SurvivalStationsNearby>()
            || message.is::<shared::protocol::SurvivalCraftResult>()
            || is_survival_story_message(message)
            || is_survival_bases_message(message)
            || message.is::<shared::protocol::SurvivalFarmPlot>()
            || message.is::<shared::protocol::SurvivalWorldFieldPlot>()
            || message.is::<shared::protocol::SurvivalFieldWorkProgress>()
            || message.is::<shared::protocol::SurvivalFieldWorkFailed>()
            || message.is::<shared::protocol::SurvivalFishing>()
            || message.is::<shared::protocol::SurvivalReelTension>()
            || message.is::<shared::protocol::SurvivalWoodcuttingProgress>()
            || message.is::<shared::protocol::SurvivalWoodcuttingFailed>()
            || message.is::<shared::protocol::SurvivalTrees>()
    }

    fn receive_renown_reply(
        &mut self,
        reply: shared::protocol::RenownSnapshot,
        output: &mut Vec<AccountEvent>,
    ) {
        if let Some(error) = &reply.watch_error {
            output.push(AccountEvent::Reputation(
                shared::protocol::ReputationStateUpdate {
                    snapshot: None,
                    message: None,
                    error: Some(error.clone()),
                },
            ));
        }
        self.renown = Some(std::sync::Arc::new(reply));
    }

    /// Clock-only Guide update: the full Guide with only its realm time replaced.
    fn receive_adventure_guide_clock(
        &mut self,
        clock: shared::protocol::AdventureGuideClock,
    ) -> Result<(), String> {
        let guide = self
            .adventure_guide
            .as_mut()
            .ok_or("Adventure Guide clock before a full Adventure Guide on this connection")?;
        // Copy-on-write: a Guide the view still shows is replaced, never mutated in place.
        std::sync::Arc::make_mut(guide).month.now_unix = clock.now_unix;
        Ok(())
    }

    fn dispatch_account_state_message(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        if message.is::<shared::protocol::TradingPostSnapshot>() {
            let update: shared::protocol::TradingPostSnapshot = decode(message)?;
            eprintln!(
                "TP_DELIVERY_HOST_RECV full={} rows={} tender={} frozen={:?} error={:?}",
                update.catalog_complete,
                update.items.len(),
                update.tender,
                update.frozen_item_id,
                update.error
            );
            self.trading_post_replies
                .push(game_engine_ui_collections::trading_post::Reply {
                    kind: update.reply_kind,
                    error: update.error.clone(),
                });
            self.trading_post = Some(std::sync::Arc::new(
                shared::protocol::TradingPostSnapshot::merge(self.trading_post.as_deref(), update),
            ));
            return Ok(());
        }
        if message.is::<shared::protocol::AdventureGuideSnapshot>() {
            self.adventure_guide = Some(std::sync::Arc::new(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::AdventureGuideClock>() {
            return self.receive_adventure_guide_clock(decode(message)?);
        }
        if message.is::<shared::protocol::RenownSnapshot>() {
            self.receive_renown_reply(decode(message)?, output);
            return Ok(());
        }
        if message.is::<shared::protocol::PartyKeystoneSnapshot>() {
            self.party_keystones = decode(message)?;
            return Ok(());
        }
        if message.is::<shared::protocol::ChallengeSnapshot>() {
            self.challenge = decode(message)?;
            return Ok(());
        }
        if message.is::<shared::protocol::MythicPlusPageSnapshot>() {
            self.mythic_plus_page = Some(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::ScenarioProgress>() {
            self.scenario_objectives.apply(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::DungeonProgress>() {
            let progress: shared::protocol::DungeonProgress = decode(message)?;
            let name = if progress.encounters.is_empty() {
                String::new()
            } else {
                read_transfer_map_name(&self.data_root, progress.map_id)?
            };
            self.dungeon_objectives.apply(progress, name);
            return Ok(());
        }
        if message.is::<shared::protocol::AchievementCatalogPage>() {
            let requests = self.achievements.apply(decode(message)?);
            self.achievement_requests.extend(requests);
            return Ok(());
        }
        if message.is::<shared::protocol::AchievementStateUpdate>() {
            let update: shared::protocol::AchievementStateUpdate = decode(message)?;
            self.achievement_requests
                .extend(self.achievements.refresh(&update));
            output.push(AccountEvent::Achievement(update));
            return Ok(());
        }
        if message.is::<shared::protocol::AchievementDelta>() {
            let delta: shared::protocol::AchievementDelta = decode(message)?;
            let requests = self.achievements.apply_delta(&delta)?;
            self.achievement_requests.extend(requests);
            return Ok(());
        }
        if message.is::<shared::protocol::WorldQuestAvailability>() {
            self.quests
                .apply_availability(decode(message)?, quest_local_unix());
            return Ok(());
        }
        if message.is::<QuestLogSnapshot>() {
            let snapshot: QuestLogSnapshot = decode(message)?;
            // The ordinary quest channel is independent of the survival mission log.
            if self.is_survivor() {
                return Ok(());
            }
            self.quests
                .observe_timer_clock(&snapshot.entries, quest_local_unix());
            self.quests.apply_snapshot(snapshot);
            return Ok(());
        }
        if message.is::<QuestLogUpdate>() {
            let update: QuestLogUpdate = decode(message)?;
            if self.is_survivor() {
                return Ok(());
            }
            self.quests
                .observe_timer_clock(&update.changed, quest_local_unix());
            let notices = self.quests.apply_update(update);
            output.extend(notices.into_iter().map(AccountEvent::QuestNotice));
            return Ok(());
        }
        if message.is::<QuestGiverStatusMultiple>() {
            let statuses: QuestGiverStatusMultiple = decode(message)?;
            self.quests.apply_statuses(
                statuses
                    .statuses
                    .into_iter()
                    .map(|entry| (entry.npc, entry.status)),
            );
            return Ok(());
        }
        if message.is::<shared::protocol::PlayerXpUpdate>() {
            self.xp = Some(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalItemInfo>() {
            self.survival_items.receive_info(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalLoad>() {
            self.survival_items.receive_load(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalActionProgress>() {
            self.survival_scavenging.receive_progress(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalRecipeList>() {
            self.survival_scavenging.receive_recipes(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalStationsNearby>() {
            self.survival_scavenging.receive_stations(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalCraftResult>() {
            self.survival_scavenging
                .receive_craft_result(decode(message)?);
            return Ok(());
        }
        let message = match self.receive_survival_story(message, output)? {
            Ok(()) => return Ok(()),
            Err(message) => message,
        };
        let message = match self.receive_survival_bases(message)? {
            Ok(()) => return Ok(()),
            Err(message) => message,
        };
        if message.is::<shared::protocol::SurvivalWorldFieldPlot>() {
            let field: shared::protocol::SurvivalWorldFieldPlot = decode(message)?;
            self.receive_farm_plot(field.plot, output);
            output.push(AccountEvent::SurvivalWorldFieldPlot(field));
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalFarmPlot>() {
            self.receive_farm_plot(decode(message)?, output);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalFieldWorkProgress>() {
            self.survival_fields.receive_progress(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalFieldWorkFailed>() {
            self.survival_fields.receive_failed(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalFishing>() {
            self.survival_fields.receive_fishing(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalReelTension>() {
            self.survival_fields.receive_tension(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalWoodcuttingProgress>() {
            self.survival_fields.receive_felling(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalWoodcuttingFailed>() {
            self.survival_fields
                .receive_felling_failed(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalTrees>() {
            output.push(AccountEvent::SurvivalTrees(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::ThreatUpdate>() {
            self.threat_updates.push(decode(message)?);
            return Ok(());
        }
        if message.is::<DamageMeterSnapshot>() {
            self.damage_meter = Some(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::WorldServerInfo>() {
            self.world_server_info = Some(decode(message)?);
            return Ok(());
        }
        if message.is::<shared::protocol::RaidDifficultySet>() {
            self.raid_difficulty = Some(decode(message)?);
            return Ok(());
        }
        if message.is::<DungeonDifficultySet>() {
            let set: DungeonDifficultySet = decode(message)?;
            self.dungeon_difficulty = Some(set.difficulty_id);
            return Ok(());
        }
        let info: InstanceInfo = decode(message)?;
        self.instance_locks = info.locks;
        self.instance_info_at = std::time::Instant::now();
        Ok(())
    }

    fn is_group_message(message: &ProtocolMessage) -> bool {
        message.is::<GroupRosterSnapshot>()
            || message.is::<GroupMemberStates>()
            || message.is::<GroupInvitePrompt>()
            || message.is::<GroupInviteCancelled>()
            || message.is::<ReadyCheckUpdate>()
            || message.is::<GroupCountdownUpdate>()
            || message.is::<GroupAssistants>()
            || message.is::<GroupCommandResponse>()
            || message.is::<RaidTargetIcons>()
            || message.is::<MinimapPing>()
    }

    /// Fill [`GroupState`] as the root client's `receive_group` does; results go to chat.
    fn dispatch_group_message(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        if message.is::<GroupRosterSnapshot>() {
            self.group.apply_roster(decode(message)?);
        } else if message.is::<GroupAssistants>() {
            self.group.apply_assistants(decode(message)?);
        } else if message.is::<GroupMemberStates>() {
            let states: GroupMemberStates = decode(message)?;
            self.group.apply_member_states(states.members);
        } else if message.is::<GroupInvitePrompt>() {
            let prompt: GroupInvitePrompt = decode(message)?;
            self.group.pending_invite = Some(prompt.inviter_name);
        } else if message.is::<GroupInviteCancelled>() {
            let cancelled: GroupInviteCancelled = decode(message)?;
            if self.group.pending_invite.as_deref() == Some(cancelled.inviter_name.as_str()) {
                self.group.pending_invite = None;
            }
        } else if message.is::<ReadyCheckUpdate>() {
            let notices = self.group.apply_ready_check_notices(
                decode(message)?,
                self.session.selected_character_name.as_deref(),
            );
            output.extend(notices.into_iter().map(AccountEvent::GroupNotice));
        } else if message.is::<GroupCountdownUpdate>() {
            let update: GroupCountdownUpdate = decode(message)?;
            if update.time_remaining_secs > 0.0 || update.duration_secs == 0 {
                let verb = if update.duration_secs == 0 {
                    "canceled"
                } else {
                    "started"
                };
                output.push(AccountEvent::GroupNotice(format!(
                    "[{}] {verb} a countdown timer.",
                    update.initiator_name
                )));
            }
            let now_unix_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|error| format!("Cannot read countdown wall clock: {error}"))?
                .as_millis() as u64;
            self.group.apply_countdown_at(update, now_unix_ms);
        } else if message.is::<RaidTargetIcons>() {
            self.raid_targets = decode(message)?;
        } else if message.is::<MinimapPing>() {
            output.push(AccountEvent::MinimapPing(decode(message)?));
        } else {
            let response: GroupCommandResponse = decode(message)?;
            self.group.last_server_message = Some(response.message.clone());
            output.push(AccountEvent::GroupNotice(response.message));
        }
        Ok(())
    }

    fn is_mirror_timer_message(message: &ProtocolMessage) -> bool {
        message.is::<MirrorTimerStart>()
            || message.is::<MirrorTimerPause>()
            || message.is::<MirrorTimerStop>()
    }

    fn dispatch_mirror_timer_message(
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        if message.is::<MirrorTimerStart>() {
            output.push(AccountEvent::MirrorTimer(MirrorTimerMessage::Start(
                decode(message)?,
            )));
            return Ok(());
        }
        if message.is::<MirrorTimerPause>() {
            output.push(AccountEvent::MirrorTimer(MirrorTimerMessage::Pause(
                decode(message)?,
            )));
            return Ok(());
        }
        output.push(AccountEvent::MirrorTimer(MirrorTimerMessage::Stop(decode(
            message,
        )?)));
        Ok(())
    }

    fn dispatch_world_message(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        if message.is::<shared::protocol::TaxiMap>() {
            output.push(AccountEvent::TaxiMap(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::TaxiNodeDiscovered>() {
            decode::<shared::protocol::TaxiNodeDiscovered>(message)?;
            output.push(AccountEvent::Npc(NpcMessage::Error(
                "New location discovered!".into(),
            )));
            return Ok(());
        }
        if message.is::<shared::protocol::TaxiFailed>() {
            let failure: shared::protocol::TaxiFailed = decode(message)?;
            output.push(AccountEvent::Npc(NpcMessage::Error(
                failure.error.message().into(),
            )));
            return Ok(());
        }
        if Self::is_world_transition_message(&message) {
            return self.dispatch_world_transition_message(message, output);
        }
        if Self::is_roster_message(&message) {
            return self.dispatch_roster_message(message, output);
        }
        if Self::is_survival_skill_message(&message) {
            return self.dispatch_survival_skill_message(message, output);
        }
        if Self::is_survival_combat_message(&message) {
            return self.dispatch_survival_combat_message(message, output);
        }
        let Some(message) = self.dispatch_survival_npc_message(message, output)? else {
            return Ok(());
        };
        if message.is::<shared::protocol::GuildInvitation>() {
            output.push(AccountEvent::GuildInvitation(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::GuildInviteResponse>() {
            output.push(AccountEvent::GuildInviteResult(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::GuildAcceptInviteResponse>() {
            output.push(AccountEvent::GuildAccepted(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::GuildStateUpdate>() {
            output.push(AccountEvent::GuildProfile(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::GuildTabardReply>() {
            output.push(AccountEvent::GuildTabard(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::GuildCharterReply>() {
            output.push(AccountEvent::GuildCharter(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::GuildRanksState>() {
            output.push(AccountEvent::GuildRanks(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::GuildNewsState>() {
            output.push(AccountEvent::GuildNews(decode(message)?));
            return Ok(());
        }
        if message.is::<shared::protocol::GuildEventLog>() {
            output.push(AccountEvent::GuildEventLog(decode(message)?));
            return Ok(());
        }
        let message = match auction_message(message)? {
            Ok(reply) => {
                output.push(AccountEvent::Auction(reply));
                return Ok(());
            }
            Err(message) => message,
        };
        let message = match stable_message(message)? {
            Ok(stable) => {
                output.push(AccountEvent::Stable(stable));
                return Ok(());
            }
            Err(message) => message,
        };
        let message = match bank_message(message)? {
            Ok(bank) => {
                output.push(AccountEvent::Bank(bank));
                return Ok(());
            }
            Err(message) => message,
        };
        let message = match npc_message(message)? {
            Ok(npc) => {
                output.push(AccountEvent::Npc(npc));
                return Ok(());
            }
            Err(message) => message,
        };
        let effects = self.receive_message(message)?;
        self.apply_effects(effects, output)
    }

    fn is_world_transition_message(message: &ProtocolMessage) -> bool {
        message.is::<LoadTerrain>() || message.is::<NewWorld>() || message.is::<TransferAborted>()
    }

    fn dispatch_world_transition_message(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        if message.is::<LoadTerrain>() {
            let request = decode(message)?;
            self.session.receive_terrain_refresh();
            output.push(AccountEvent::LoadTerrain(request));
            return Ok(());
        }
        if message.is::<NewWorld>() {
            let new_world: NewWorld = decode(message)?;
            self.world_server_info = None;
            self.dungeon_objectives.begin_map(new_world.map_id);
            self.challenge = Default::default();
            self.scenario_objectives.begin_map(new_world.map_id);
            self.session.begin_world_port(new_world.map_id);
            output.push(AccountEvent::NewWorld(new_world));
            output.push(AccountEvent::Screen(SessionScreen::Loading));
            return Ok(());
        }
        let aborted: TransferAborted = decode(message)?;
        output.push(AccountEvent::TransferError(
            self.format_transfer_error(aborted)?,
        ));
        Ok(())
    }

    fn is_roster_message(message: &ProtocolMessage) -> bool {
        message.is::<CharacterListUpdate>()
            || message.is::<DeleteCharacterResponse>()
            || message.is::<CreateCharacterResponse>()
            || Self::is_game_mode_message(message)
    }

    fn is_game_mode_message(message: &ProtocolMessage) -> bool {
        message.is::<GameModeList>()
            || message.is::<GameModeCharacterList>()
            || message.is::<SurvivalRoster>()
            || message.is::<shared::protocol::SurvivalPrestigeRoster>()
            || message.is::<SurvivalCreateCharacterResponse>()
            || message.is::<SurvivalSession>()
    }

    /// Game modes and survival characters (game-server docs/specs/survival-mode.md).
    fn dispatch_game_mode_message(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        if message.is::<GameModeList>() {
            self.session.receive_game_mode_list(decode(message)?);
            output.push(AccountEvent::GameModesChanged);
            return Ok(());
        }
        if message.is::<GameModeCharacterList>() {
            let list: GameModeCharacterList = decode(message)?;
            let (mode_id, error) = (list.mode_id, list.error.clone());
            let previous_mode = self.session.game_modes.current;
            let effects = self.session.receive_game_mode_characters(list);
            if error.is_none() && self.session.game_modes.current != previous_mode {
                self.remember_current_game_mode()?;
            }
            output.push(AccountEvent::GameModeCharacters { mode_id, error });
            output.push(AccountEvent::RosterChanged);
            return self.apply_effects(effects, output);
        }
        if message.is::<SurvivalRoster>() {
            self.session.receive_survival_roster(decode(message)?);
            output.push(AccountEvent::RosterChanged);
            return Ok(());
        }
        if message.is::<shared::protocol::SurvivalPrestigeRoster>() {
            self.session
                .receive_survival_prestige_roster(decode(message)?);
            output.push(AccountEvent::RosterChanged);
            return Ok(());
        }
        if message.is::<SurvivalSession>() {
            let session: SurvivalSession = decode(message)?;
            output.push(AccountEvent::SurvivalSessionEntered(
                session.world_name.clone(),
            ));
            self.session.receive_survival_session(session);
            return Ok(());
        }
        let result = self
            .session
            .receive_survival_character_created(decode(message)?);
        output.push(AccountEvent::RosterChanged);
        output.push(AccountEvent::CharacterCreated {
            success: result.success,
            error: result.error,
        });
        Ok(())
    }

    fn dispatch_roster_message(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        if Self::is_game_mode_message(&message) {
            return self.dispatch_game_mode_message(message, output);
        }
        if message.is::<CharacterListUpdate>() {
            self.session.receive_character_update(decode(message)?);
            output.push(AccountEvent::RosterChanged);
            return Ok(());
        }
        if message.is::<DeleteCharacterResponse>() {
            self.session.receive_character_deleted(decode(message)?);
            output.push(AccountEvent::RosterChanged);
            return Ok(());
        }
        let result = self.session.receive_character_created(decode(message)?);
        output.push(AccountEvent::RosterChanged);
        output.push(AccountEvent::CharacterCreated {
            success: result.success,
            error: result.error,
        });
        Ok(())
    }

    fn receive_spell_message(&self, message: &ProtocolMessage) -> bool {
        message.is::<KnownSpellsSnapshot>()
            || message.is::<SpellsLearned>()
            || message.is::<SpellsUnlearned>()
            || message.is::<SpecializationChanged>()
            || message.is::<shared::protocol::TraitConfigSnapshot>()
            || message.is::<shared::protocol::TraitCommitResult>()
            || message.is::<shared::protocol::TraitLoadoutsSnapshot>()
            || message.is::<ActionBarSnapshot>()
            || message.is::<SpellCooldownUpdate>()
            || message.is::<SpellChargesUpdate>()
            || message.is::<shared::protocol::SpellCostSnapshot>()
            || message.is::<CastFailed>()
            || message.is::<CombatLogEvent>()
            || message.is::<SpellGo>()
            || message.is::<SpellFailure>()
            || message.is::<AttackStart>()
            || message.is::<AttackStopped>()
    }

    /// Spell state lives on the account (like the quest log); rejections reach the host.
    fn dispatch_spell_message(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        let spells = &mut self.spells;
        if message.is::<KnownSpellsSnapshot>() {
            spells.set_known(decode::<KnownSpellsSnapshot>(message)?.spells);
        } else if message.is::<SpellsLearned>() {
            spells.learn(&decode::<SpellsLearned>(message)?.spells);
        } else if message.is::<SpellsUnlearned>() {
            spells.unlearn(&decode::<SpellsUnlearned>(message)?.spells);
        } else if message.is::<SpecializationChanged>() {
            let spec_id = decode::<SpecializationChanged>(message)?.spec_id;
            spells.set_spec(spec_id);
            // A survival background tree's config is keyed by its tree, not a spec, and can
            // arrive before the survivor's initial-spec echo.
            if self.talents.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.spec_id != spec_id
                    && !game_engine_core::talent_data::survival::is_survival_tree(snapshot.tree_id)
            }) {
                self.talents = Default::default();
            }
        } else if message.is::<shared::protocol::TraitConfigSnapshot>() {
            self.talents.receive_snapshot(decode(message)?);
        } else if message.is::<shared::protocol::TraitLoadoutsSnapshot>() {
            self.talents.receive_loadouts(decode(message)?);
        } else if message.is::<shared::protocol::TraitCommitResult>() {
            self.talents.receive_result(decode(message)?);
            if let Some(reason) = &self.talents.error_text {
                output.push(AccountEvent::TalentError(reason.clone()));
            }
        } else if message.is::<ActionBarSnapshot>() {
            spells.set_bar(&decode::<ActionBarSnapshot>(message)?.slots);
        } else if message.is::<SpellCooldownUpdate>() {
            let update = decode(message)?;
            spells.apply_cooldown(&update);
            output.push(AccountEvent::ToyCooldown(update));
        } else if message.is::<SpellChargesUpdate>() {
            spells.apply_charges(&decode(message)?);
        } else if message.is::<shared::protocol::SpellCostSnapshot>() {
            spells.apply_costs(decode(message)?);
        } else if message.is::<CastFailed>() {
            let failed: CastFailed = decode(message)?;
            if self.cast_failures.len() == COMBAT_LOG_KEEP {
                self.cast_failures.pop_front();
            }
            self.cast_failures.push_back(failed.clone());
            self.cast_failure_seq += 1;
            output.push(AccountEvent::CastFailed(failed));
        } else if message.is::<SpellGo>() {
            output.push(AccountEvent::Combat(CombatMessage::SpellGo(decode(
                message,
            )?)));
        } else if message.is::<SpellFailure>() {
            output.push(AccountEvent::Combat(CombatMessage::SpellFailure(decode(
                message,
            )?)));
        } else if message.is::<AttackStart>() {
            output.push(AccountEvent::Combat(CombatMessage::AttackStart(decode(
                message,
            )?)));
        } else if message.is::<AttackStopped>() {
            output.push(AccountEvent::Combat(CombatMessage::AttackStopped(decode(
                message,
            )?)));
        } else {
            if self.combat_log.len() == COMBAT_LOG_KEEP {
                self.combat_log.pop_front();
            }
            self.combat_log.push_back(decode(message)?);
            self.combat_log_seq += 1;
        }
        Ok(())
    }

    fn receive_message(&mut self, message: ProtocolMessage) -> Result<Vec<SessionEffect>, String> {
        if message.is::<LoginResponse>() {
            let response = decode(message)?;
            self.reply_received = true;
            let startup = std::mem::take(&mut self.startup_options);
            if self.session.reconnect_phase == ReconnectPhase::Inactive {
                validate_startup_name(&response, startup.preselected_name.as_deref())?;
            }
            let last_game_mode = if response.success {
                self.remembered_game_mode()?
            } else {
                None
            };
            let options = SessionOptions {
                preselected_name: startup.preselected_name.as_deref(),
                auto_enter_world: startup.auto_enter_world,
                startup_screen: startup.startup_screen,
                last_game_mode,
            };
            return Ok(self.session.receive_login(response, options));
        }
        if message.is::<RegisterResponse>() {
            self.reply_received = true;
            return Ok(self.session.receive_registration(decode(message)?));
        }
        if message.is::<EnterWorldResponse>() {
            // The entering character's load, recipes and stations follow.
            self.survival_items.clear_load();
            self.survival_combat.clear();
            self.survival_scavenging = Default::default();
            self.survival_bases = Default::default();
            self.survival_fields = Default::default();
            let response: EnterWorldResponse = decode(message)?;
            if response.success {
                self.remember_current_game_mode()?;
            }
            return Ok(self.session.receive_enter_world(response));
        }
        if message.is::<ForcedDisconnect>() {
            return Ok(self.session.receive_forced_disconnect(decode(message)?));
        }
        Err("Unhandled account protocol message".into())
    }

    fn apply_effects(
        &mut self,
        effects: Vec<SessionEffect>,
        output: &mut Vec<AccountEvent>,
    ) -> Result<(), String> {
        for effect in effects {
            match effect {
                SessionEffect::PersistToken(token) => self.persist_token(&token)?,
                SessionEffect::RemoveSavedToken => self.remove_saved_token()?,
                SessionEffect::SelectCharacter(request) => {
                    self.send_character_selection(request)?
                }
                SessionEffect::RequestDisconnect => self.connected_bridge()?.disconnect()?,
                SessionEffect::ResetNetworkWorld => {
                    self.adventure_guide = None;
                    self.trading_post = None;
                    self.trading_post_replies.clear();
                    self.renown = None;
                    self.currencies = None;
                    self.dungeon_objectives = Default::default();
                    self.scenario_objectives = Default::default();
                    self.achievements = Default::default();
                    self.achievement_requests.clear();
                    self.stop_bridge()?;
                    output.push(AccountEvent::WorldReset);
                }
                SessionEffect::Transition(screen) => output.push(AccountEvent::Screen(screen)),
                SessionEffect::ShowFeedback => output.push(AccountEvent::Feedback),
                SessionEffect::RequestGameModes => self
                    .connected_bridge()?
                    .send::<_, AuthChannel>(GameModeListRequest)?,
                SessionEffect::SelectGameMode(request) => {
                    self.connected_bridge()?.send::<_, AuthChannel>(request)?
                }
            }
        }
        Ok(())
    }

    fn persist_token(&mut self, token: &str) -> Result<(), String> {
        self.persist_layout_username(token)?;
        fs::create_dir_all(&self.token_root).map_err(|error| {
            format!(
                "Create token directory {}: {error}",
                self.token_root.display()
            )
        })?;
        let path = self.saved_token_path();
        fs::write(&path, token).map_err(|error| format!("Save session {}: {error}", path.display()))
    }

    fn remove_saved_token(&self) -> Result<(), String> {
        let path = self.saved_token_path();
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("Remove saved session {}: {error}", path.display())),
        }
    }

    fn format_transfer_error(&self, aborted: TransferAborted) -> Result<String, String> {
        use shared::protocol::TransferAbortReason;

        let map_name = match aborted.reason {
            TransferAbortReason::Difficulty(_) | TransferAbortReason::LockedToDifferentInstance => {
                read_transfer_map_name(&self.data_root, aborted.map_id)?
            }
            _ => String::new(),
        };
        Ok(self.session.receive_transfer_aborted(aborted, &map_name))
    }

    pub fn is_connected(&self) -> bool {
        self.bridge.is_some()
    }

    fn bridge(&self) -> Result<&NetworkBridge, SessionError> {
        self.connected_bridge().map_err(SessionError)
    }

    fn connected_bridge(&self) -> Result<&NetworkBridge, String> {
        self.bridge
            .as_ref()
            .ok_or_else(|| "No active account connection".into())
    }

    pub(crate) fn measured_round_trip_time(&self) -> Option<Duration> {
        self.link.as_ref().filter(|link| link.connected)?;
        self.bridge.as_ref()?.round_trip_time()
    }

    /// Leave the character's transport, then request a fresh roster with the same account token.
    pub fn logout_to_character_select(&mut self) -> Result<(), SessionError> {
        if self.session.token.is_none() {
            return Err(SessionError(
                "Logout requires an authenticated session".into(),
            ));
        }
        self.stop_bridge().map_err(SessionError)?;
        self.dungeon_objectives = Default::default();
        self.scenario_objectives = Default::default();
        self.startup_options = StartupLoginOptions::default();
        self.session.selected_character_id = None;
        self.session.selected_character_name = None;
        self.session.screen = SessionScreen::Loading;
        self.start_transport("", "", false).map_err(SessionError)
    }

    pub fn logout_account(&mut self) -> Result<Vec<AccountEvent>, SessionError> {
        self.startup_options = StartupLoginOptions::default();
        self.layout_username = None;
        self.pending_layout_username = None;
        let effects = self.session.logout_account();
        let mut events = Vec::new();
        self.apply_effects(effects, &mut events)
            .map_err(SessionError)?;
        Ok(events)
    }

    pub fn stop(&mut self) -> Result<(), SessionError> {
        self.stop_bridge().map_err(SessionError)
    }

    fn set_link_connected(&mut self, connected: bool) {
        if let Some(link) = &mut self.link {
            link.connected = connected;
        }
    }

    fn stop_bridge(&mut self) -> Result<(), String> {
        self.party_keystones = Default::default();
        self.session.reset_world_port();
        self.link = None;
        if let Some(mut bridge) = self.bridge.take() {
            bridge.stop()?;
        }
        Ok(())
    }
}

fn stable_message(
    message: ProtocolMessage,
) -> Result<Result<StableMessage, ProtocolMessage>, String> {
    let stable = if message.is::<PetStableContents>() {
        StableMessage::Contents(decode(message)?)
    } else if message.is::<PetStableFailed>() {
        StableMessage::Failed(decode(message)?)
    } else {
        return Ok(Err(message));
    };
    Ok(Ok(stable))
}

/// The NPC interaction, vendor, bag or durability message, or the message back.
fn bank_message(message: ProtocolMessage) -> Result<Result<BankMessage, ProtocolMessage>, String> {
    let bank = if message.is::<BankContents>() {
        BankMessage::Contents(decode(message)?)
    } else if message.is::<BankFailed>() {
        BankMessage::Failed(decode(message)?)
    } else if message.is::<GuildBankContents>() {
        BankMessage::GuildContents(decode(message)?)
    } else if message.is::<GuildBankLog>() {
        BankMessage::GuildLog(decode(message)?)
    } else if message.is::<GuildBankFailed>() {
        BankMessage::GuildFailed(decode(message)?)
    } else {
        return Ok(Err(message));
    };
    Ok(Ok(bank))
}

fn npc_message(message: ProtocolMessage) -> Result<Result<NpcMessage, ProtocolMessage>, String> {
    let npc = if message.is::<InteractionOpened>() {
        NpcMessage::Opened(decode(message)?)
    } else if message.is::<InteractionClosed>() {
        NpcMessage::Closed(decode::<InteractionClosed>(message)?.npc)
    } else if message.is::<InteractionFailed>() {
        NpcMessage::InteractionError(decode(message)?)
    } else if message.is::<VendorInventory>() {
        NpcMessage::Vendor(decode(message)?)
    } else if message.is::<BuybackList>() {
        NpcMessage::Buyback(decode(message)?)
    } else if message.is::<MerchantFailed>() {
        NpcMessage::Error(decode::<MerchantFailed>(message)?.error.message().into())
    } else if message.is::<InventorySnapshot>() {
        NpcMessage::Inventory(decode(message)?)
    } else if message.is::<EquipmentSnapshot>() {
        NpcMessage::Equipment(decode(message)?)
    } else if message.is::<InventoryDelta>() {
        NpcMessage::InventoryChanged(decode(message)?)
    } else if message.is::<InventoryError>() {
        NpcMessage::Error(decode::<InventoryError>(message)?.reason.message())
    } else if message.is::<DurabilityStateUpdate>() {
        let update: DurabilityStateUpdate = decode(message)?;
        match update.snapshot {
            Some(snapshot) => NpcMessage::RepairCost(snapshot.total_repair_cost),
            None => NpcMessage::Error(
                update
                    .error
                    .unwrap_or_else(|| "Durability update without a snapshot".into()),
            ),
        }
    } else {
        return Ok(Err(message));
    };
    Ok(Ok(npc))
}

fn validate_startup_name(response: &LoginResponse, name: Option<&str>) -> Result<(), String> {
    if !response.success {
        return Ok(());
    }
    let Some(name) = name else {
        return Ok(());
    };
    if response
        .characters
        .iter()
        .any(|character| character.name.eq_ignore_ascii_case(name))
    {
        Ok(())
    } else {
        Err(format!(
            "Character '{name}' not found in authenticated roster"
        ))
    }
}

fn read_transfer_map_name(data_root: &Path, map_id: u32) -> Result<String, String> {
    let catalog = game_engine_core::map_catalog::MapCatalog::read(data_root)?;
    catalog
        .by_id(map_id)
        .map(|map| map.name.clone())
        .ok_or_else(|| format!("Map.csv: no map ID {map_id}"))
}

/// The `Map.db2` ID of the map whose `Directory` is `directory` (`stormwindjail` is 34).
pub(crate) fn read_map_id(data_root: &Path, directory: &str) -> Result<u32, String> {
    let catalog = game_engine_core::map_catalog::MapCatalog::read(data_root)?;
    catalog
        .by_directory(directory)
        .map(|map| map.id)
        .ok_or_else(|| format!("Map.csv: no Directory {directory}"))
}

/// The quest giver dialog message, or the message back (`QuestChannel`).
pub(crate) fn quest_local_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock after Unix epoch")
        .as_secs() as i64
}

fn quest_message(
    message: ProtocolMessage,
) -> Result<Result<QuestMessage, ProtocolMessage>, String> {
    Ok(Ok(if message.is::<QuestGiverQuestList>() {
        QuestMessage::List(decode(message)?)
    } else if message.is::<QuestGiverQuestDetails>() {
        QuestMessage::Details(decode(message)?)
    } else if message.is::<QuestGiverRequestItems>() {
        QuestMessage::Progress(decode(message)?)
    } else if message.is::<QuestGiverOfferReward>() {
        QuestMessage::Reward(decode(message)?)
    } else if message.is::<QuestGiverQuestComplete>() {
        QuestMessage::Complete(decode(message)?)
    } else if message.is::<shared::protocol::QuestShareOffer>() {
        QuestMessage::ShareOffer(decode(message)?)
    } else if message.is::<shared::protocol::QuestPushResult>() {
        QuestMessage::PushResult(decode(message)?)
    } else if message.is::<QuestFailed>() {
        QuestMessage::Failed(decode(message)?)
    } else {
        return Ok(Err(message));
    }))
}

#[cfg(test)]
#[path = "account_auth_stale_token_tests.rs"]
mod auth_stale_token_tests;

#[cfg(test)]
#[path = "account_toys_tests.rs"]
mod toys_tests;

#[cfg(test)]
#[path = "account_game_modes_tests.rs"]
mod game_modes_tests;

#[path = "account_survival_skills.rs"]
mod survival_skills;

#[path = "account_survival_npcs.rs"]
mod survival_npcs;
pub(crate) use survival_npcs::SurvivalNpcMessage;
#[path = "account_survival_combat.rs"]
mod survival_combat;

#[cfg(test)]
#[path = "account_survival_health_tests.rs"]
mod survival_health_tests;

#[cfg(test)]
#[path = "account_housing_tests.rs"]
mod housing_tests;

#[cfg(test)]
#[path = "account_mythic_mentor_tests.rs"]
mod mythic_mentor_tests;

#[cfg(test)]
#[path = "account_dungeonclient_tests.rs"]
mod dungeonclient_tests;
#[cfg(test)]
#[path = "account_guild_charter_tests.rs"]
mod guild_charter_tests;
#[cfg(test)]
#[path = "account_guild_tabard_tests.rs"]
mod guild_tabard_tests;
#[cfg(test)]
#[path = "account_netdelta_tests.rs"]
mod netdelta_tests;

#[cfg(test)]
#[path = "account_deathstate_tests.rs"]
mod deathstate_tests;

#[cfg(test)]
#[path = "account_meetingstones_tests.rs"]
mod meetingstones_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trading_post_account_coalesced_purchase_then_query_completes_pending_owner() {
        use game_engine_ui_collections::trading_post::View;
        use shared::protocol::{TradingPostReplyKind, TradingPostSnapshot};
        for purchase_error in [
            None,
            Some("Purchase item is no longer available".to_string()),
        ] {
            let mut account = Account::new(PathBuf::from("/unused-trading-post-data"));
            let mut output = Vec::new();
            let purchase = TradingPostSnapshot {
                npc_net_id: Some(185468),
                tender: 400,
                points: 0,
                now_unix: 100,
                month_end_unix: 200,
                frozen_item_id: None,
                categories: vec![],
                items: vec![],
                thresholds: vec![],
                source_gaps: vec![],
                error: None,
                catalog_complete: false,
                reply_kind: TradingPostReplyKind::Purchase,
            };
            let mut purchase = purchase;
            purchase.error = purchase_error.clone();
            let query = TradingPostSnapshot {
                tender: 425,
                now_unix: 101,
                catalog_complete: true,
                reply_kind: TradingPostReplyKind::Query,
                error: None,
                ..purchase.clone()
            };
            let mut view = View {
                visible: true,
                pending: true,
                confirm: Some("purchase".into()),
                ..Default::default()
            };
            // The host dispatches every drained message before the native view updates once.
            for reply in [purchase, query] {
                account
                    .dispatch_message(ProtocolMessage::for_tests(reply), &mut output)
                    .unwrap();
            }
            let (snapshot, replies) = account.take_trading_post_update().unwrap();
            view.receive_replies(snapshot, &replies);
            assert!(
                account.take_trading_post_update().is_none(),
                "Completed replies are not replayed on the next frame"
            );
            assert!(
                !view.pending,
                "Purchase completion must survive a later Query in one host poll"
            );
            assert!(view.confirm.is_none());
            assert_eq!(view.snapshot.as_ref().unwrap().tender, 425);
            assert_eq!(view.snapshot.as_ref().unwrap().now_unix, 101);
            assert_eq!(
                view.error,
                purchase_error.unwrap_or_default(),
                "Matching terminal error survives the later Query's empty error"
            );
            assert!(output.is_empty());
        }
    }

    #[test]
    fn inventory_max_count_error_dispatches_retail_ui_message() {
        let mut account = Account::new(PathBuf::from("/unused-inventory-data"));
        let mut events = Vec::new();
        account
            .dispatch_message(
                ProtocolMessage::for_tests(InventoryError {
                    reason: shared::protocol::InventoryErrorReason::ItemMaxCount,
                    detail: Some("ownership cap includes personal bank".into()),
                }),
                &mut events,
            )
            .unwrap();
        let [AccountEvent::Npc(NpcMessage::Error(message))] = events.as_slice() else {
            panic!("inventory cap rejection must reach the client error surface");
        };
        // Retail GlobalStrings10918, ERR_ITEM_MAX_COUNT; no native-pixel claim.
        assert_eq!(message, "You can't carry any more of those items.");
    }

    #[test]
    fn deathstate_account_dispatches_snapshot_and_error() {
        use shared::protocol::{DeathSnapshot, DeathStateSnapshot, DeathStateUpdate};
        let mut account = Account::new(PathBuf::from("/unused-death-data"));
        for state in [
            DeathStateSnapshot::Dead,
            DeathStateSnapshot::Ghost,
            DeathStateSnapshot::Alive,
        ] {
            let update = DeathStateUpdate {
                snapshot: Some(DeathSnapshot {
                    state,
                    corpse: None,
                    graveyard: None,
                    can_resurrect_at_corpse: false,
                    spirit_healer_available: false,
                }),
                error: None,
                message: Some("death state refreshed".into()),
            };
            let mut events = Vec::new();
            account
                .dispatch_message(ProtocolMessage::for_tests(update.clone()), &mut events)
                .unwrap();
            let [AccountEvent::Death(received)] = events.as_slice() else {
                panic!("death event");
            };
            assert_eq!(received, &update);
        }
        let update = DeathStateUpdate {
            snapshot: None,
            message: None,
            error: Some("too far from corpse".into()),
        };
        let mut events = Vec::new();
        account
            .dispatch_message(ProtocolMessage::for_tests(update.clone()), &mut events)
            .unwrap();
        let [AccountEvent::Death(received)] = events.as_slice() else {
            panic!("death refusal event");
        };
        assert_eq!(received, &update);
    }

    use shared::components::{CharacterAppearance, EquipmentAppearance};
    use shared::protocol::{CharacterListEntry, TransferAbortReason};

    #[test]
    fn flightmap_account_preserves_server_map_and_refusal_text() {
        use shared::protocol::{TaxiError, TaxiFailed, TaxiMap, TaxiNodeInfo, TaxiNodeState};
        let mut account = Account::new(PathBuf::new());
        let map = TaxiMap {
            npc: 352,
            continent: 0,
            nodes: vec![TaxiNodeInfo {
                node: 2,
                name: "Stormwind, Elwynn".into(),
                world_x: -8841.06,
                world_y: 489.656,
                state: TaxiNodeState::Current,
                cost: 0,
                route: vec![],
            }],
        };
        let mut output = Vec::new();
        account
            .dispatch_message(ProtocolMessage::for_tests(map.clone()), &mut output)
            .unwrap();
        let [AccountEvent::TaxiMap(received)] = output.as_slice() else {
            panic!("taxi map event");
        };
        assert_eq!(received, &map);
        output.clear();
        account
            .dispatch_message(
                ProtocolMessage::for_tests(TaxiFailed {
                    npc: 352,
                    error: TaxiError::NotEnoughMoney,
                }),
                &mut output,
            )
            .unwrap();
        let [AccountEvent::Npc(NpcMessage::Error(message))] = output.as_slice() else {
            panic!("taxi refusal");
        };
        assert_eq!(message, "You don't have enough money!");
    }

    #[test]
    fn xpchat_account_dispatches_gain_without_deriving_it_from_xp_state() {
        use shared::protocol::{LogXpGain, PlayerXpUpdate, XpGainReason};
        let mut account = Account::new(PathBuf::new());
        let mut output = Vec::new();
        let xp = PlayerXpUpdate {
            xp: 100,
            next_level_xp: 400,
            rested_xp: 200,
        };
        account
            .dispatch_message(ProtocolMessage::for_tests(xp), &mut output)
            .unwrap();
        assert!(output.is_empty());
        assert_eq!(account.xp, Some(xp));
        let gain = LogXpGain {
            victim: Some(99),
            original: 120,
            amount: 60,
            group_bonus: 1.0,
            reason: XpGainReason::Kill,
        };
        account
            .dispatch_message(ProtocolMessage::for_tests(gain), &mut output)
            .unwrap();
        assert!(matches!(output.as_slice(), [AccountEvent::XpGain(received)] if *received == gain));
        assert_eq!(account.xp, Some(xp));
    }

    #[test]
    fn guild_ranks_wire_state_reaches_native_event_with_refusal() {
        let mut account = Account::new(PathBuf::new());
        let mut output = Vec::new();
        let state = shared::protocol::GuildRanksState {
            ranks: vec![],
            members: vec![],
            own_rank: 1,
            tab_names: vec![],
            error: Some(shared::protocol::GuildRankError::Permissions),
        };
        account
            .dispatch_world_message(ProtocolMessage::for_tests(state.clone()), &mut output)
            .unwrap();
        assert!(matches!(&output[..], [AccountEvent::GuildRanks(received)] if received == &state));
    }

    #[test]
    fn threat_wire_update_fills_meter_and_combat_end_clears() {
        use game_engine_ui_model::damage_meter_data::DamageMeterWindow;
        use shared::protocol::{ThreatUnit, ThreatUpdate};
        let mut account = Account::new(PathBuf::new());
        let mut output = Vec::new();
        let update = ThreatUpdate {
            creature: 99,
            victim: Some(42),
            entries: vec![ThreatUnit {
                unit: 42,
                name: "Tank".into(),
                class_id: 2,
                raw_threat: 200.0,
                status: 3,
                raw_percent: 100.0,
                scaled_percent: 100.0,
            }],
        };
        account
            .dispatch_message(ProtocolMessage::for_tests(update), &mut output)
            .unwrap();
        let mut window = DamageMeterWindow::default();
        window.click("damage_meter:threat").unwrap();
        for update in std::mem::take(&mut account.threat_updates) {
            window.receive_threat(update);
        }
        // Threat message arrived before the next frame's combat-status replica.
        window.select_threat_target(Some(99), Some(42), false);
        assert!(window.rows().is_empty());
        window.select_threat_target(Some(99), Some(42), true);
        assert_eq!(window.rows()[0].value_text, "100.0%");
        assert_eq!(window.rows()[0].name_text, "1. Tank");
        assert_eq!(window.rows()[0].fraction, 1.0);
        assert!(window.rows()[0].is_local_player);
        window.select_threat_target(Some(99), Some(42), false);
        assert!(window.rows().is_empty());
        assert!(output.is_empty());
        assert!(account.threat_updates.is_empty());
    }

    #[test]
    fn damage_meter_wire_snapshot_reaches_all_categories_without_log_counts() {
        use game_engine_ui_model::damage_meter_data::{DamageMeterWindow, MeterType};
        use shared::protocol::{DamageMeterActionSpell, DamageMeterSession, DamageMeterSource};
        let mut account = Account::new(PathBuf::new());
        let mut output = Vec::new();
        let source = DamageMeterSource {
            unit: 77,
            name: "Remote Healer".into(),
            class_id: 5,
            is_local_player: false,
            total_amount: 120,
            amount_per_second: 12.0,
            spells: vec![],
            healing_done: 450,
            overhealing: 50,
            absorbs: 60,
            interrupts: 3,
            interrupt_spells: vec![DamageMeterActionSpell {
                spell_id: 2139,
                affected_spell_id: Some(116),
                total_amount: 3,
            }],
            dispels: 4,
            dispel_spells: vec![DamageMeterActionSpell {
                spell_id: 527,
                affected_spell_id: Some(589),
                total_amount: 4,
            }],
            deaths: 2,
            death_recaps: vec![],
        };
        let session = DamageMeterSession {
            session_id: 1,
            duration_secs: 10.0,
            active: false,
            total_amount: 120,
            sources: vec![source],
        };
        let snapshot = DamageMeterSnapshot {
            current: Some(session.clone()),
            overall: session,
        };
        account
            .dispatch_message(ProtocolMessage::for_tests(snapshot.clone()), &mut output)
            .unwrap();
        assert_eq!(account.damage_meter.as_ref(), Some(&snapshot));
        assert!(account.combat_log.is_empty());
        let mut window = DamageMeterWindow {
            snapshot: account.damage_meter.clone(),
            ..Default::default()
        };
        for (kind, expected) in [
            (MeterType::DamageDone, "120 (12)"),
            (MeterType::HealingDone, "450 (45)"),
            (MeterType::Interrupts, "3"),
            (MeterType::Dispels, "4"),
            (MeterType::Deaths, "2"),
        ] {
            window.click(kind.action()).unwrap();
            assert_eq!(window.rows().len(), 1);
            assert_eq!(window.rows()[0].value_text, expected);
            assert!(!window.rows()[0].is_local_player);
        }
        for (kind, name, count) in [
            (MeterType::Interrupts, "Spell 2139 → Spell 116", "3"),
            (MeterType::Dispels, "Spell 527 → Spell 589", "4"),
        ] {
            window.click(kind.action()).unwrap();
            window.click("damage_meter:row:0").unwrap();
            assert_eq!(window.rows()[0].name_text, name);
            assert_eq!(window.rows()[0].value_text, count);
            assert!(!window.rows()[0].is_local_player);
        }
        assert!(account.combat_log.is_empty());
    }

    #[test]
    fn bot_bm_identical_cast_failures_keep_distinct_owner_receipts() {
        let mut account = Account::new(PathBuf::new());
        let mut output = Vec::new();
        let failed = CastFailed {
            spell_id: 217200,
            reason: shared::spell_data::CastFailReason::NoChargesRemain,
            detail: None,
        };
        for _ in 0..2 {
            account
                .dispatch_message(ProtocolMessage::for_tests(failed.clone()), &mut output)
                .unwrap();
        }
        assert_eq!(account.cast_failure_seq, 2);
        assert_eq!(
            account.cast_failures,
            std::collections::VecDeque::from([failed.clone(), failed])
        );
        assert_eq!(output.len(), 2);
    }

    #[test]
    fn combatipc_receives_pet_and_owner_logs_without_observer_events() {
        use shared::protocol::CombatLogKind;

        let mut account = Account::new(PathBuf::new());
        let mut output = Vec::new();
        let pet = CombatLogEvent {
            source: Some(42),
            target: Some(99),
            spell_id: Some(3110),
            school_mask: 4,
            amount: 12,
            overflow: 0,
            absorbed: 0,
            resisted: 0,
            blocked: 0,
            crit: false,
            glancing: false,
            periodic: false,
            extra_spell_id: None,
            timestamp_unix_ms: 1791210000123,
            kind: CombatLogKind::Damage,
        };
        let owner = CombatLogEvent {
            source: Some(1),
            spell_id: Some(686),
            ..pet.clone()
        };
        for event in [&pet, &owner] {
            account
                .dispatch_message(ProtocolMessage::for_tests(event.clone()), &mut output)
                .unwrap();
        }
        assert_eq!(
            account.combat_log,
            std::collections::VecDeque::from([pet, owner])
        );
        assert_eq!(account.combat_log_seq, 2);
        assert!(output.is_empty());
    }

    #[test]
    fn startup_name_must_match_authenticated_roster_without_fallback() {
        let response = LoginResponse {
            success: true,
            token: "new-token".into(),
            characters: vec![CharacterListEntry {
                tabard: None,
                character_id: 42,
                name: "Alessio".into(),
                level: 10,
                race: 1,
                class: 2,
                appearance: CharacterAppearance::default(),
                equipment_appearance: EquipmentAppearance::default(),
            }],
            error: None,
        };
        assert!(validate_startup_name(&response, Some("aLeSsIo")).is_ok());
        assert!(validate_startup_name(&response, None).is_ok());
        assert_eq!(
            validate_startup_name(&response, Some("Missing")),
            Err("Character 'Missing' not found in authenticated roster".into())
        );
    }

    #[test]
    fn failed_login_does_not_validate_startup_name() {
        let response = LoginResponse {
            success: false,
            token: String::new(),
            characters: Vec::new(),
            error: Some("Invalid credentials".into()),
        };
        assert!(validate_startup_name(&response, Some("Missing")).is_ok());
    }

    #[test]
    fn full_instance_error_does_not_require_map_catalog() {
        let account = Account::new(PathBuf::from("/nonexistent-map-catalog"));
        let error = account
            .format_transfer_error(TransferAborted {
                map_id: 34,
                reason: TransferAbortReason::MaxPlayers,
            })
            .unwrap();
        assert_eq!(error, "Transfer Aborted: instance is full");
    }

    #[test]
    fn heroic_transfer_error_uses_aborted_map_name() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let account = Account::new(data_root);
        let error = account
            .format_transfer_error(TransferAborted {
                map_id: 34,
                reason: TransferAbortReason::Difficulty(2),
            })
            .unwrap();
        assert_eq!(
            error,
            "Heroic difficulty mode is not available for Stormwind Stockade."
        );
    }

    #[test]
    fn transfer_abort_map_name_comes_from_map_csv_id() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        assert_eq!(
            read_transfer_map_name(&data_root, 34).unwrap(),
            "Stormwind Stockade"
        );
        assert_eq!(
            read_transfer_map_name(&data_root, 33).unwrap(),
            "Shadowfang Keep"
        );
        assert!(read_transfer_map_name(&data_root, u32::MAX).is_err());
    }

    /// `SMSG_PET_SPELLS_MESSAGE` replaces the owner's pet bar; `SMSG_PET_CLEAR_SPELLS`
    /// removes it.
    #[test]
    fn bossframes_account_dispatches_each_encounter_message() {
        use shared::protocol::{
            EncounterDisengageUnit, EncounterEnd, EncounterEngageUnit, EncounterStart,
        };
        let mut account = Account::new(PathBuf::new());
        let mut output = Vec::new();
        account
            .dispatch_message(
                ProtocolMessage::for_tests(EncounterStart {
                    encounter_id: 1144,
                    difficulty_id: 1,
                    group_size: 1,
                }),
                &mut output,
            )
            .unwrap();
        account
            .dispatch_message(
                ProtocolMessage::for_tests(EncounterEngageUnit {
                    unit: 123,
                    target_frame_priority: 0,
                }),
                &mut output,
            )
            .unwrap();
        account
            .dispatch_message(
                ProtocolMessage::for_tests(EncounterDisengageUnit { unit: 123 }),
                &mut output,
            )
            .unwrap();
        account
            .dispatch_message(
                ProtocolMessage::for_tests(EncounterEnd {
                    encounter_id: 1144,
                    difficulty_id: 1,
                    group_size: 1,
                    success: false,
                }),
                &mut output,
            )
            .unwrap();
        assert_eq!(
            output.len(),
            4,
            "every encounter message must reach the native host"
        );
    }

    #[test]
    fn pet_spells_set_and_clear_the_pet_bar() {
        use shared::protocol::{
            ACT_COMMAND, ACT_REACTION, COMMAND_FOLLOW, PetClearSpells, PetSpells, REACT_ASSIST,
            pet_action_button,
        };
        let mut account = Account::new(PathBuf::from("/nonexistent-pet-data"));
        let mut buttons = [0; 10];
        buttons[1] = pet_action_button(COMMAND_FOLLOW, ACT_COMMAND);
        buttons[7] = pet_action_button(REACT_ASSIST, ACT_REACTION);
        let bar = PetSpells {
            pet: 0x0000_0002_0000_0031,
            command_state: COMMAND_FOLLOW,
            react_state: REACT_ASSIST,
            action_buttons: buttons,
        };
        let mut output = Vec::new();
        account
            .dispatch_message(ProtocolMessage::for_tests(bar), &mut output)
            .unwrap();
        assert_eq!(account.pet_bar, Some(bar));
        account
            .dispatch_message(ProtocolMessage::for_tests(PetClearSpells), &mut output)
            .unwrap();
        assert_eq!(account.pet_bar, None);
        assert!(output.is_empty());
    }

    #[test]
    fn control_update_sets_and_clears_the_controlled_unit() {
        use shared::protocol::ControlUpdate;
        let mut account = Account::new(PathBuf::from("/nonexistent-control-data"));
        let mut output = Vec::new();
        let unit = 0x0000_0002_0000_0031;
        account
            .dispatch_message(
                ProtocolMessage::for_tests(ControlUpdate { unit, on: true }),
                &mut output,
            )
            .unwrap();
        assert_eq!(account.controlled_unit, Some(unit));
        // A stale release for another unit must not clear the current control.
        account
            .dispatch_message(
                ProtocolMessage::for_tests(ControlUpdate {
                    unit: unit + 1,
                    on: false,
                }),
                &mut output,
            )
            .unwrap();
        assert_eq!(account.controlled_unit, Some(unit));
        account
            .dispatch_message(
                ProtocolMessage::for_tests(ControlUpdate { unit, on: false }),
                &mut output,
            )
            .unwrap();
        assert_eq!(account.controlled_unit, None);
        assert!(output.is_empty());
    }

    #[test]
    fn map_id_comes_from_the_map_directory() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        assert_eq!(read_map_id(&data_root, "stormwindjail").unwrap(), 34);
        assert_eq!(read_map_id(&data_root, "azeroth").unwrap(), 0);
        assert!(read_map_id(&data_root, "no_such_map").is_err());
    }
}

fn is_loot_message(message: &ProtocolMessage) -> bool {
    message.is::<CorpseLootable>()
        || message.is::<LootResponse>()
        || message.is::<LootSlotRemoved>()
        || message.is::<LootClosed>()
        || message.is::<LootFailed>()
        || message.is::<shared::protocol::GroupLootRoll>()
        || message.is::<shared::protocol::SurvivalContainerContents>()
        || message.is::<shared::protocol::SurvivalContainerSlotRemoved>()
        || message.is::<shared::protocol::SurvivalContainerClosed>()
        || message.is::<shared::protocol::SurvivalContainerFailed>()
}

fn receive_loot_message(message: ProtocolMessage) -> Result<LootMessage, String> {
    if message.is::<shared::protocol::SurvivalContainerContents>() {
        return Ok(LootMessage::ContainerOpened(decode(message)?));
    }
    if message.is::<shared::protocol::SurvivalContainerSlotRemoved>() {
        return Ok(LootMessage::ContainerRemoved(decode(message)?));
    }
    if message.is::<shared::protocol::SurvivalContainerClosed>() {
        return Ok(LootMessage::ContainerClosed(decode(message)?));
    }
    if message.is::<shared::protocol::SurvivalContainerFailed>() {
        return Ok(LootMessage::ContainerFailed(decode(message)?));
    }
    if message.is::<shared::protocol::GroupLootRoll>() {
        return Ok(LootMessage::GroupRoll(decode(message)?));
    }
    if message.is::<CorpseLootable>() {
        return Ok(LootMessage::Lootable(decode(message)?));
    }
    if message.is::<LootResponse>() {
        return Ok(LootMessage::Opened(decode(message)?));
    }
    if message.is::<LootSlotRemoved>() {
        return Ok(LootMessage::Removed(decode(message)?));
    }
    if message.is::<LootClosed>() {
        return Ok(LootMessage::Closed(decode(message)?));
    }
    Ok(LootMessage::Failed(decode(message)?))
}

/// The survival story and prestige messages (`survival_wp15_messages`) the server sends.
fn is_survival_story_message(message: &ProtocolMessage) -> bool {
    use shared::protocol as p;
    message.is::<p::SurvivalContributionCollector>()
        || message.is::<p::SurvivalContributionCollectorClosed>()
        || message.is::<p::SurvivalContributionResult>()
        || message.is::<p::SurvivalPrestigeOffer>()
        || message.is::<p::SurvivalPrestigeRefused>()
        || message.is::<p::SurvivalPrestigeResult>()
        || message.is::<p::SurvivalStoryChapterEnded>()
        || message.is::<p::SurvivalStoryPois>()
        || message.is::<p::SurvivalStormwindGate>()
        || message.is::<p::SurvivalLegacyJournal>()
}

/// The survival bases messages (`survival_wp10_messages`, roofs and heights
/// `survival_wp10b_messages`) the server sends.
fn is_survival_bases_message(message: &ProtocolMessage) -> bool {
    use shared::protocol as p;
    message.is::<p::SurvivalBuildList>()
        || message.is::<p::SurvivalClaims>()
        || message.is::<p::SurvivalStructures>()
        || message.is::<p::SurvivalBuildProgress>()
        || message.is::<p::SurvivalBuildResult>()
        || message.is::<p::SurvivalPlacementCheckResult>()
        || message.is::<p::SurvivalStructureRefused>()
        || message.is::<p::SurvivalStructureOpened>()
        || message.is::<p::SurvivalStorageContents>()
        || message.is::<p::SurvivalStorageClosed>()
        || message.is::<p::SurvivalStructureShapes>()
        || message.is::<p::SurvivalLookout>()
}

impl Account {
    /// Only the selected survivor in the Stormwind campaign sees this phase.
    pub(crate) fn stormwind_gate_pose(&self, map_id: Option<u32>) -> Option<bool> {
        use shared::{ground::stormwind_gate, protocol::GAME_MODE_SURVIVAL};
        let session = &self.session;
        if map_id != Some(stormwind_gate::MAP_ID)
            || session.game_modes.current != GAME_MODE_SURVIVAL
        {
            return None;
        }
        let character = session.selected_character_id?;
        let phase = self
            .stormwind_gate
            .filter(|phase| phase.character_id == character);
        let world = self.selected_survival_world(character);
        // Do not show the city open until the selected campaign and its phase are known.
        Some(phase.is_none_or(|phase| Some(phase.world_id) != world || phase.closed))
    }

    fn selected_survival_world(&self, character_id: u64) -> Option<u16> {
        let modes = &self.session.game_modes;
        modes
            .session
            .as_ref()
            .map(|state| state.world_id)
            .or_else(|| modes.survivor(character_id).map(|info| info.world_id))
    }

    /// Record the replicated plot and signal a ripe edge for an already observed crop.
    fn receive_farm_plot(
        &mut self,
        plot: shared::protocol::SurvivalFarmPlot,
        output: &mut Vec<AccountEvent>,
    ) {
        use shared::protocol::SurvivalPlotStage::{Growing, Planted, Ripe, Sprouting};
        if plot.stage == Ripe
            && let Some(crop) = plot.crop_object
            && let Some(previous) = self.survival_fields.plot(plot.object)
        {
            let same_crop = previous.crop_object == Some(crop);
            let was_growing = matches!(previous.stage, Planted | Sprouting | Growing);
            if same_crop && was_growing {
                output.push(AccountEvent::SurvivalCropRipened(crop));
            }
        }
        self.survival_fields.receive_plot(plot);
    }

    /// A survival story/prestige message into `survival_story`; any other message comes back.
    fn receive_survival_story(
        &mut self,
        message: ProtocolMessage,
        output: &mut Vec<AccountEvent>,
    ) -> Result<Result<(), ProtocolMessage>, String> {
        use shared::protocol as p;
        if message.is::<p::SurvivalContributionCollector>() {
            self.survival_story.receive_collector(decode(message)?);
        } else if message.is::<p::SurvivalContributionCollectorClosed>() {
            self.survival_story
                .receive_collector_closed(decode(message)?);
        } else if message.is::<p::SurvivalContributionResult>() {
            self.survival_story
                .receive_contribution_result(decode(message)?);
        } else if message.is::<p::SurvivalPrestigeOffer>() {
            self.survival_story.receive_prestige_offer(decode(message)?);
        } else if message.is::<p::SurvivalPrestigeRefused>() {
            let refused: p::SurvivalPrestigeRefused = decode(message)?;
            self.survival_story.receive_prestige_refusal(refused.reason);
        } else if message.is::<p::SurvivalPrestigeResult>() {
            let result: p::SurvivalPrestigeResult = decode(message)?;
            self.survival_story.receive_prestige_result(result.clone());
            output.push(AccountEvent::PrestigeResetCompleted(result));
        } else if message.is::<p::SurvivalStoryChapterEnded>() {
            let chapter: p::SurvivalStoryChapterEnded = decode(message)?;
            self.survival_story.receive_chapter_end(chapter);
        } else if message.is::<p::SurvivalStormwindGate>() {
            let phase: p::SurvivalStormwindGate = decode(message)?;
            // SurvivalChannel can arrive before the AuthChannel world-entry reply.
            let character = self.session.selected_character_id.or_else(|| {
                self.session
                    .select_character()
                    .map(|selection| selection.character_id)
            });
            let current_world = self.selected_survival_world(phase.character_id);
            if character == Some(phase.character_id)
                && current_world.is_none_or(|world| world == phase.world_id)
            {
                self.stormwind_gate = Some(phase);
            }
        } else if message.is::<p::SurvivalStoryPois>() {
            self.survival_story.receive_pois(decode(message)?);
        } else if message.is::<p::SurvivalLegacyJournal>() {
            self.survival_story.receive_legacy_journal(decode(message)?);
        } else {
            return Ok(Err(message));
        }
        Ok(Ok(()))
    }

    /// A survival bases message into `survival_bases`; any other message comes back.
    fn receive_survival_bases(
        &mut self,
        message: ProtocolMessage,
    ) -> Result<Result<(), ProtocolMessage>, String> {
        use shared::protocol as p;
        let bases = &mut self.survival_bases;
        if message.is::<p::SurvivalBuildList>() {
            bases.receive_build_list(decode(message)?);
        } else if message.is::<p::SurvivalClaims>() {
            bases.receive_claims(decode(message)?);
        } else if message.is::<p::SurvivalStructures>() {
            bases.receive_structures(decode(message)?);
        } else if message.is::<p::SurvivalBuildProgress>() {
            bases.receive_progress(decode(message)?);
        } else if message.is::<p::SurvivalBuildResult>() {
            bases.receive_result(decode(message)?);
        } else if message.is::<p::SurvivalPlacementCheckResult>() {
            bases.receive_placement_check(decode(message)?);
        } else if message.is::<p::SurvivalStructureRefused>() {
            bases.receive_refused(decode(message)?);
        } else if message.is::<p::SurvivalStructureOpened>() {
            bases.receive_opened(decode(message)?);
        } else if message.is::<p::SurvivalStorageContents>() {
            bases.receive_storage(decode(message)?);
        } else if message.is::<p::SurvivalStorageClosed>() {
            let closed: p::SurvivalStorageClosed = decode(message)?;
            bases.receive_storage_closed(closed.object);
        } else if message.is::<p::SurvivalStructureShapes>() {
            bases.receive_shapes(decode(message)?);
        } else if message.is::<p::SurvivalLookout>() {
            bases.receive_lookout(decode(message)?);
        } else {
            return Ok(Err(message));
        }
        Ok(Ok(()))
    }
}

pub(crate) fn decode<M: game_engine_network::WireMessage>(
    message: ProtocolMessage,
) -> Result<M, String> {
    message.downcast::<M>().map_err(|_| {
        format!(
            "Invalid protocol message type {}",
            std::any::type_name::<M>()
        )
    })
}

fn auction_message(
    message: ProtocolMessage,
) -> Result<Result<AuctionReply, ProtocolMessage>, String> {
    let reply = if message.is::<AuctionHouseOpened>() {
        AuctionReply::Opened(decode(message)?)
    } else if message.is::<AuctionBrowseResults>() {
        AuctionReply::Browse(decode(message)?)
    } else if message.is::<AuctionSearchResults>() {
        AuctionReply::Search(decode(message)?)
    } else if message.is::<AuctionInventorySnapshot>() {
        AuctionReply::Inventory(decode(message)?)
    } else if message.is::<OwnedAuctionListResponse>() {
        AuctionReply::Owned(decode(message)?)
    } else if message.is::<BidAuctionListResponse>() {
        AuctionReply::Bids(decode(message)?)
    } else if message.is::<AuctionOperationResponse>() {
        AuctionReply::Operation(decode(message)?)
    } else {
        return Ok(Err(message));
    };
    Ok(Ok(reply))
}

/// Terrain messages refresh tiles; NewWorld owns changing an initialized world map.
pub(crate) fn validate_terrain_refresh(
    current: Option<&str>,
    requested: &str,
) -> Result<(), String> {
    if let Some(current) = current
        && current != requested
    {
        return Err(format!(
            "Stale terrain refresh for {requested}; NewWorld selected {current}"
        ));
    }
    Ok(())
}
