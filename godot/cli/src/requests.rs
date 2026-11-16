use game_engine_network::ipc_wire::{BarberOption, GroupRole, ItemInfoQuery, Request};
use shared::protocol::{
    AuctionDuration, AuctionSearchQuery, AuctionSortDir, AuctionSortField, BuyoutAuction,
    CalendarSignupStatusSnapshot, CancelAuction, CreateAuction, EmoteKind, MailAction, PlaceBid,
    PvpBracketSnapshot,
};

use crate::{
    AuctionCmd, BarberCmd, CalendarCmd, CameraCmd, CollectionCmd, CombatCmd, CurrencyCmd, DeathCmd,
    DuelCmd, EmoteCmd, EquipmentCmd, FriendCmd, GroupCmd, GuildCmd, IgnoreCmd, InspectCmd,
    InventoryCmd, ItemCmd, LfgCmd, MailCmd, MapCmd, MovementCmd, PresenceCmd, ProfessionCmd,
    PvpCmd, QuestCmd, ReputationCmd, SpellCmd, StatusCmd, TradeCmd, WaypointCmd, WhoCmd,
};

pub fn mail_request(command: MailCmd) -> Result<Request, String> {
    let act = |mail_id, action| Request::MailAct { mail_id, action };
    let request = match command {
        MailCmd::Status => Request::MailStatus,
        MailCmd::Send {
            to,
            subject,
            body,
            items,
            money,
            cod,
        } => Request::MailSend {
            recipient: to,
            subject,
            body,
            attachments: items,
            money,
            cod,
        },
        MailCmd::Read { mail_id } => act(mail_id, MailAction::MarkRead),
        MailCmd::TakeItem { mail_id, slot } => act(mail_id, MailAction::TakeAttachment { slot }),
        MailCmd::TakeMoney { mail_id } => act(mail_id, MailAction::TakeMoney),
        MailCmd::Return { mail_id } => act(mail_id, MailAction::Return),
        MailCmd::Delete { mail_id } => act(mail_id, MailAction::Delete),
    };
    Ok(request)
}

pub fn item_request(command: ItemCmd) -> Result<Request, String> {
    let request = match command {
        ItemCmd::Info { item_id, source } => {
            let definition_source = match source.as_str() {
                "retail" => shared::item_data::ItemDefinitionSource::Retail,
                "forever70205" => shared::item_data::ItemDefinitionSource::Forever70205,
                _ => return Err(format!("unknown item definition source {source:?}")),
            };
            Request::ItemInfo {
                query: ItemInfoQuery {
                    item_id,
                    definition_source,
                },
            }
        }
    };
    Ok(request)
}

pub fn barber_request(command: BarberCmd) -> Result<Request, String> {
    let request = match command {
        BarberCmd::Status => Request::BarberStatus,
        BarberCmd::Set { option, value } => Request::BarberSet {
            option: parse_barber_option(&option)?,
            value,
        },
        BarberCmd::Reset => Request::BarberReset,
        BarberCmd::Apply => Request::BarberApply,
    };
    Ok(request)
}

pub fn death_request(command: DeathCmd) -> Result<Request, String> {
    let request = match command {
        DeathCmd::Status => Request::DeathStatus,
        DeathCmd::ReleaseSpirit => Request::DeathReleaseSpirit,
        DeathCmd::ResurrectAtCorpse => Request::DeathResurrectAtCorpse,
        DeathCmd::AcceptSpiritHealer => Request::DeathAcceptSpiritHealer,
        DeathCmd::Stuck => Request::DeathStuckEscape,
    };
    Ok(request)
}

pub fn inventory_request(command: InventoryCmd) -> Result<Request, String> {
    let request = match command {
        InventoryCmd::List => Request::InventoryList,
        InventoryCmd::Search { text } => Request::InventorySearch { text },
        InventoryCmd::Whereis { item_id } => Request::InventoryWhereis { item_id },
        InventoryCmd::Use { item_id } => Request::InventoryUse { item_id },
    };
    Ok(request)
}

pub fn quest_request(command: QuestCmd) -> Result<Request, String> {
    let request = match command {
        QuestCmd::List => Request::QuestList,
        QuestCmd::Watch => Request::QuestWatch,
        QuestCmd::Show { id } => Request::QuestShow { quest_id: id },
        QuestCmd::Interact { npc, gameobject } => match (npc, gameobject) {
            (Some(npc), None) => Request::QuestInteract { npc },
            (None, Some(entry)) => Request::QuestInteractGameObject { entry },
            _ => return Err("choose exactly one of --npc or --gameobject".into()),
        },
        QuestCmd::TakeLoot => Request::LootTakeAll,
    };
    Ok(request)
}

pub fn group_request(command: GroupCmd) -> Result<Request, String> {
    let request = match command {
        GroupCmd::Roster => Request::GroupRoster,
        GroupCmd::Status => Request::GroupStatus,
        GroupCmd::Subgroup { name, subgroup } => Request::GroupSubgroup { name, subgroup },
        GroupCmd::Invite { name } => Request::GroupInvite { name },
        GroupCmd::Uninvite { name } => Request::GroupUninvite { name },
    };
    Ok(request)
}

pub fn friend_request(command: FriendCmd) -> Result<Request, String> {
    let request = match command {
        FriendCmd::Status => Request::FriendsStatus,
        FriendCmd::Add { name } => Request::FriendAdd { name },
        FriendCmd::Remove { name } => Request::FriendRemove { name },
    };
    Ok(request)
}

pub fn guild_request(command: GuildCmd) -> Result<Request, String> {
    let request = match command {
        GuildCmd::Query => Request::GuildQuery,
        GuildCmd::Status => Request::GuildStatus,
        GuildCmd::Motd { text } => Request::GuildSetMotd { text },
        GuildCmd::Info { text } => Request::GuildSetInfo { text },
        GuildCmd::OfficerNote { name, note } => Request::GuildSetOfficerNote { name, note },
    };
    Ok(request)
}

pub fn calendar_request(command: CalendarCmd) -> Result<Request, String> {
    let request = match command {
        CalendarCmd::Query => Request::CalendarQuery,
        CalendarCmd::Schedule {
            title,
            in_minutes,
            max_signups,
            raid,
        } => Request::CalendarSchedule {
            title,
            starts_in_minutes: in_minutes,
            max_signups,
            is_raid: raid,
        },
        CalendarCmd::Confirm { event_id } => Request::CalendarSignup {
            event_id,
            status: CalendarSignupStatusSnapshot::Confirmed,
        },
        CalendarCmd::Tentative { event_id } => Request::CalendarSignup {
            event_id,
            status: CalendarSignupStatusSnapshot::Tentative,
        },
        CalendarCmd::Decline { event_id } => Request::CalendarSignup {
            event_id,
            status: CalendarSignupStatusSnapshot::Declined,
        },
    };
    Ok(request)
}

pub fn who_request(command: WhoCmd) -> Result<Request, String> {
    let request = match command {
        WhoCmd::Query { text } => Request::WhoQuery { query: text },
    };
    Ok(request)
}

pub fn presence_request(command: PresenceCmd) -> Result<Request, String> {
    let request = match command {
        PresenceCmd::Status => Request::PresenceStatus,
        PresenceCmd::Afk => Request::PresenceAfk,
        PresenceCmd::Dnd => Request::PresenceDnd,
        PresenceCmd::Online => Request::PresenceOnline,
    };
    Ok(request)
}

pub fn ignore_request(command: IgnoreCmd) -> Result<Request, String> {
    let request = match command {
        IgnoreCmd::Status => Request::IgnoreStatus,
        IgnoreCmd::Add { name } => Request::IgnoreAdd { name },
        IgnoreCmd::Remove { name } => Request::IgnoreRemove { name },
    };
    Ok(request)
}

pub fn lfg_request(command: LfgCmd) -> Result<Request, String> {
    let request = match command {
        LfgCmd::Status => Request::LfgStatus,
        LfgCmd::Queue { role, dungeon_ids } => Request::LfgQueue {
            role: parse_group_role(&role)?,
            dungeon_ids,
        },
        LfgCmd::Dequeue => Request::LfgDequeue,
        LfgCmd::Accept => Request::LfgAccept,
        LfgCmd::Decline => Request::LfgDecline,
    };
    Ok(request)
}

pub fn pvp_request(command: PvpCmd) -> Result<Request, String> {
    let request = match command {
        PvpCmd::Status => Request::PvpStatus,
        PvpCmd::Open => Request::PvpOpen,
        PvpCmd::Accept { match_id } => Request::PvpRespond {
            match_id,
            accepted: true,
        },
        PvpCmd::Decline { match_id } => Request::PvpRespond {
            match_id,
            accepted: false,
        },
        PvpCmd::Leave { match_id } => Request::PvpLeave { match_id },
        PvpCmd::QueueBattleground { battleground_id } => {
            Request::PvpQueueBattleground { battleground_id }
        }
        PvpCmd::QueueRated { bracket } => Request::PvpQueueRated {
            bracket: parse_pvp_bracket(&bracket)?,
        },
        PvpCmd::Dequeue => Request::PvpDequeue,
    };
    Ok(request)
}

pub fn trade_request(command: TradeCmd) -> Result<Request, String> {
    let request = match command {
        TradeCmd::Status => Request::TradeStatus,
        TradeCmd::Initiate { name } => Request::TradeInitiate { name },
        TradeCmd::Accept => Request::TradeAccept,
        TradeCmd::Decline => Request::TradeDecline,
        TradeCmd::Cancel => Request::TradeCancel,
        TradeCmd::SetItem {
            slot,
            item_guid,
            stack,
        } => Request::TradeSetItem {
            slot,
            item_guid,
            stack_count: stack,
        },
        TradeCmd::ClearItem { slot } => Request::TradeClearItem { slot },
        TradeCmd::SetMoney { copper } => Request::TradeSetMoney { copper },
        TradeCmd::Confirm => Request::TradeConfirm,
        TradeCmd::CancelAccept => Request::TradeCancelAccept,
    };
    Ok(request)
}

pub fn duel_request(command: DuelCmd) -> Result<Request, String> {
    let request = match command {
        DuelCmd::Status => Request::DuelStatus,
        DuelCmd::Challenge => Request::DuelChallenge,
        DuelCmd::Accept => Request::DuelAccept,
        DuelCmd::Decline => Request::DuelDecline,
    };
    Ok(request)
}

pub fn inspect_request(command: InspectCmd) -> Result<Request, String> {
    let request = match command {
        InspectCmd::Status => Request::InspectStatus,
        InspectCmd::Query => Request::InspectQuery,
    };
    Ok(request)
}

pub fn spell_request(command: SpellCmd) -> Result<Request, String> {
    let request = match command {
        SpellCmd::Cast { spell, target } => Request::SpellCast { spell, target },
        SpellCmd::Stop => Request::SpellStop,
    };
    Ok(request)
}

pub fn emote_request(command: EmoteCmd) -> Result<Request, String> {
    let emote = match command {
        EmoteCmd::Dance => EmoteKind::Dance,
        EmoteCmd::Wave => EmoteKind::Wave,
        EmoteCmd::Sit => EmoteKind::Sit,
        EmoteCmd::Sleep => EmoteKind::Sleep,
        EmoteCmd::Kneel => EmoteKind::Kneel,
    };
    Ok(Request::Emote { emote })
}

pub fn combat_request(command: CombatCmd) -> Result<Request, String> {
    let request = match command {
        CombatCmd::Log { lines } => Request::CombatLog { lines },
        CombatCmd::Recap { target } => Request::CombatRecap { target },
    };
    Ok(request)
}

pub fn reputation_request(command: ReputationCmd) -> Result<Request, String> {
    let request = match command {
        ReputationCmd::List => Request::ReputationList,
    };
    Ok(request)
}

pub fn currency_request(command: CurrencyCmd) -> Result<Request, String> {
    let request = match command {
        CurrencyCmd::Status => Request::CurrenciesStatus,
        CurrencyCmd::Earn {
            currency_id,
            amount,
        } => Request::CurrencyEarn {
            currency_id,
            amount,
        },
        CurrencyCmd::Spend {
            currency_id,
            amount,
        } => Request::CurrencySpend {
            currency_id,
            amount,
        },
    };
    Ok(request)
}

pub fn collection_request(command: CollectionCmd) -> Result<Request, String> {
    let request = match command {
        CollectionCmd::Mounts { missing } => Request::CollectionMounts { missing },
        CollectionCmd::Pets { missing } => Request::CollectionPets { missing },
        CollectionCmd::SummonMount { mount_id } => Request::CollectionSummonMount { mount_id },
        CollectionCmd::DismissMount => Request::CollectionDismissMount,
        CollectionCmd::SummonPet { pet_id } => Request::CollectionSummonPet { pet_id },
        CollectionCmd::DismissPet => Request::CollectionDismissPet,
    };
    Ok(request)
}

pub fn profession_request(command: ProfessionCmd) -> Result<Request, String> {
    let request = match command {
        ProfessionCmd::Status => Request::ProfessionStatus,
        ProfessionCmd::Recipes { text } => Request::ProfessionRecipes { text },
        ProfessionCmd::Craft { recipe_id, casts } => Request::ProfessionCraft { recipe_id, casts },
    };
    Ok(request)
}

pub fn map_request(command: MapCmd) -> Result<Request, String> {
    let request = match command {
        MapCmd::Position => Request::MapPosition,
        MapCmd::Target => Request::MapTarget,
        MapCmd::Waypoint { command } => match command {
            WaypointCmd::Add { x, y } => Request::MapWaypointAdd { x, y },
            WaypointCmd::Clear => Request::MapWaypointClear,
        },
    };
    Ok(request)
}

pub fn hover_request(
    npc: Option<String>,
    gameobject: Option<u32>,
    x: Option<f32>,
    y: Option<f32>,
) -> Request {
    match (npc, gameobject, x, y) {
        (Some(name), _, _, _) => Request::HoverNpc { name },
        (None, Some(entry), _, _) => Request::HoverGameObject { entry },
        (None, None, Some(x), Some(y)) => Request::HoverAt { x, y },
        _ => unreachable!("clap requires --npc, --gameobject or both --x and --y"),
    }
}

pub fn camera_request(command: CameraCmd) -> Request {
    match command {
        CameraCmd::Set {
            yaw_degrees,
            pitch_degrees,
        } => Request::SetCameraDirection {
            yaw_degrees,
            pitch_degrees,
        },
    }
}

pub fn movement_request(command: MovementCmd) -> Result<Request, String> {
    let request = match command {
        MovementCmd::Forward {
            seconds,
            yaw_degrees,
        } => Request::ScriptedMovementForward {
            duration_secs: seconds,
            heading_degrees: yaw_degrees,
        },
        MovementCmd::Stop => Request::ScriptedMovementStop,
        MovementCmd::TraceStart => Request::MovementTraceStart,
        MovementCmd::Trace => Request::MovementTrace,
    };
    Ok(request)
}

pub fn equipment_request(command: EquipmentCmd) -> Result<Request, String> {
    let request = match command {
        EquipmentCmd::Set { slot, model } => Request::EquipmentSet {
            slot: parse_equipment_slot(&slot)?.to_string(),
            model_path: model.display().to_string(),
        },
        EquipmentCmd::Clear { slot } => Request::EquipmentClear {
            slot: parse_equipment_slot(&slot)?.to_string(),
        },
    };
    Ok(request)
}

pub fn export_character_request(
    output: std::path::PathBuf,
    character_name: Option<String>,
    character_id: Option<u64>,
) -> Request {
    Request::ExportCharacter {
        output_path: output.display().to_string(),
        character_name,
        character_id,
    }
}

pub fn export_scene_request(output: std::path::PathBuf) -> Request {
    Request::ExportScene {
        output_path: output.display().to_string(),
    }
}

pub fn parse_equipment_slot(value: &str) -> Result<&'static str, String> {
    match value.to_ascii_lowercase().as_str() {
        "mainhand" | "main-hand" | "main" | "mh" => Ok("mainhand"),
        "offhand" | "off-hand" | "off" | "oh" => Ok("offhand"),
        _ => Err(format!(
            "invalid slot '{value}', expected mainhand or offhand"
        )),
    }
}

pub fn status_request(command: StatusCmd) -> Result<Request, String> {
    for mapper in [
        map_status_social as fn(&StatusCmd) -> Option<Request>,
        map_status_world,
        map_status_character,
    ] {
        if let Some(request) = mapper(&command) {
            return Ok(request);
        }
    }
    Err("unsupported status command".into())
}

fn map_status_social(command: &StatusCmd) -> Option<Request> {
    match command {
        StatusCmd::Friends => Some(Request::FriendsStatus),
        StatusCmd::Guild => Some(Request::GuildStatus),
        StatusCmd::Who => Some(Request::WhoStatus),
        StatusCmd::Ignore => Some(Request::IgnoreStatus),
        StatusCmd::Lfg => Some(Request::LfgStatus),
        StatusCmd::Pvp => Some(Request::PvpStatus),
        StatusCmd::Calendar => Some(Request::CalendarStatus),
        _ => None,
    }
}

fn map_status_world(command: &StatusCmd) -> Option<Request> {
    match command {
        StatusCmd::Network => Some(Request::NetworkStatus),
        StatusCmd::Terrain => Some(Request::TerrainStatus),
        StatusCmd::Sound => Some(Request::SoundStatus),
        StatusCmd::EncounterJournal => Some(Request::EncounterJournalStatus),
        StatusCmd::Achievements => Some(Request::AchievementsStatus),
        StatusCmd::Reputations => Some(Request::ReputationsStatus),
        _ => None,
    }
}

fn map_status_character(command: &StatusCmd) -> Option<Request> {
    match command {
        StatusCmd::Barber => Some(Request::BarberStatus),
        StatusCmd::Death => Some(Request::DeathStatus),
        StatusCmd::Currencies => Some(Request::CurrenciesStatus),
        StatusCmd::CharacterStats => Some(Request::CharacterStatsStatus),
        StatusCmd::Bags => Some(Request::BagsStatus),
        StatusCmd::GuildVault => Some(Request::GuildVaultStatus),
        StatusCmd::Warbank => Some(Request::WarbankStatus),
        StatusCmd::EquippedGear => Some(Request::EquippedGearStatus),
        _ => None,
    }
}

fn parse_pvp_bracket(value: &str) -> Result<PvpBracketSnapshot, String> {
    match value.to_ascii_lowercase().as_str() {
        "2v2" | "arena2v2" => Ok(PvpBracketSnapshot::Arena2v2),
        "3v3" | "arena3v3" => Ok(PvpBracketSnapshot::Arena3v3),
        "rbg" | "ratedbg" | "rated-battleground" => Ok(PvpBracketSnapshot::RatedBattleground),
        "solo" | "solo-shuffle" | "soloshuffle" => Ok(PvpBracketSnapshot::SoloShuffle),
        _ => Err(format!("unknown pvp bracket '{value}'")),
    }
}

fn parse_group_role(value: &str) -> Result<GroupRole, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "tank" => Ok(GroupRole::Tank),
        "healer" | "heal" => Ok(GroupRole::Healer),
        "damage" | "dps" => Ok(GroupRole::Damage),
        "none" => Ok(GroupRole::None),
        _ => Err(format!("unknown role: {value}")),
    }
}

fn parse_barber_option(value: &str) -> Result<BarberOption, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "hair-style" | "hairstyle" | "hair_style" => Ok(BarberOption::HairStyle),
        "hair-color" | "haircolor" | "hair_color" => Ok(BarberOption::HairColor),
        "facial-hair" | "facialhair" | "facial_hair" => Ok(BarberOption::FacialHair),
        "skin-color" | "skincolor" | "skin_color" => Ok(BarberOption::SkinColor),
        "face" => Ok(BarberOption::Face),
        _ => Err(format!("unknown barber option: {value}")),
    }
}

pub struct AuctionBrowseRequestArgs {
    pub text: String,
    pub page: u32,
    pub page_size: u32,
    pub min_level: Option<u16>,
    pub max_level: Option<u16>,
    pub quality: Option<u8>,
    pub sort: String,
    pub dir: String,
}

struct AuctionBrowseCommand {
    text: String,
    page: u32,
    page_size: u32,
    min_level: Option<u16>,
    max_level: Option<u16>,
    quality: Option<u8>,
    sort: String,
    dir: String,
}

enum AuctionActionCommand {
    Bid { id: u64, amount: u64 },
    Buyout { id: u64 },
    Cancel { id: u64 },
}

enum AuctionNonSimpleCommand {
    Browse(AuctionBrowseCommand),
    Create {
        item_guid: u64,
        stack: u32,
        bid: u64,
        buyout: Option<u64>,
        duration: String,
    },
    Action(AuctionActionCommand),
}

pub fn auction_browse_request(args: AuctionBrowseRequestArgs) -> Result<Request, String> {
    Ok(Request::AuctionBrowse {
        query: AuctionSearchQuery {
            item_id: None,
            class_id: None,
            subcategory_filters: Vec::new(),
            text: args.text,
            page: args.page,
            page_size: args.page_size,
            min_level: args.min_level,
            max_level: args.max_level,
            quality: args.quality,
            usable_only: false,
            sort_field: parse_sort_field(&args.sort)?,
            sort_dir: parse_sort_dir(&args.dir)?,
            faction: 0,
        },
    })
}

pub fn auction_create_request(
    item_guid: u64,
    stack: u32,
    bid: u64,
    buyout: Option<u64>,
    duration: String,
) -> Result<Request, String> {
    Ok(Request::AuctionCreate {
        create: CreateAuction {
            item_guid,
            stack_count: stack,
            min_bid: bid,
            buyout_price: buyout,
            duration: parse_duration(&duration)?,
        },
    })
}

pub fn auction_request(command: AuctionCmd) -> Result<Request, String> {
    if let Some(request) = simple_auction_request(&command) {
        return Ok(request);
    }
    auction_non_simple_request(to_non_simple_auction_command(command))
}

fn simple_auction_request(command: &AuctionCmd) -> Option<Request> {
    match command {
        AuctionCmd::Open => Some(Request::AuctionOpen),
        AuctionCmd::Status => Some(Request::AuctionStatus),
        AuctionCmd::Owned => Some(Request::AuctionOwned),
        AuctionCmd::Bids => Some(Request::AuctionBids),
        AuctionCmd::Inventory => Some(Request::AuctionInventory),
        _ => None,
    }
}

fn to_non_simple_auction_command(command: AuctionCmd) -> AuctionNonSimpleCommand {
    match command {
        AuctionCmd::Browse { .. } => browse_non_simple_auction_command(command),
        AuctionCmd::Create { .. } => create_non_simple_auction_command(command),
        AuctionCmd::Bid { .. } | AuctionCmd::Buyout { .. } | AuctionCmd::Cancel { .. } => {
            action_non_simple_auction_command(command)
        }
        AuctionCmd::Open
        | AuctionCmd::Status
        | AuctionCmd::Owned
        | AuctionCmd::Bids
        | AuctionCmd::Inventory => unreachable!("simple auction commands returned above"),
    }
}

fn browse_non_simple_auction_command(command: AuctionCmd) -> AuctionNonSimpleCommand {
    let AuctionCmd::Browse {
        text,
        page,
        page_size,
        min_level,
        max_level,
        quality,
        sort,
        dir,
    } = command
    else {
        unreachable!("browse helper must only receive browse command");
    };
    AuctionNonSimpleCommand::Browse(AuctionBrowseCommand {
        text,
        page,
        page_size,
        min_level,
        max_level,
        quality,
        sort,
        dir,
    })
}

fn create_non_simple_auction_command(command: AuctionCmd) -> AuctionNonSimpleCommand {
    let AuctionCmd::Create {
        item_guid,
        stack,
        bid,
        buyout,
        duration,
    } = command
    else {
        unreachable!("create helper must only receive create command");
    };
    AuctionNonSimpleCommand::Create {
        item_guid,
        stack,
        bid,
        buyout,
        duration,
    }
}

fn action_non_simple_auction_command(command: AuctionCmd) -> AuctionNonSimpleCommand {
    AuctionNonSimpleCommand::Action(match command {
        AuctionCmd::Bid { id, amount } => AuctionActionCommand::Bid { id, amount },
        AuctionCmd::Buyout { id } => AuctionActionCommand::Buyout { id },
        AuctionCmd::Cancel { id } => AuctionActionCommand::Cancel { id },
        _ => unreachable!("action helper must only receive action command"),
    })
}

fn auction_non_simple_request(command: AuctionNonSimpleCommand) -> Result<Request, String> {
    match command {
        AuctionNonSimpleCommand::Browse(command) => auction_browse_command_request(command),
        AuctionNonSimpleCommand::Create { .. } => auction_create_command_request(command),
        AuctionNonSimpleCommand::Action(command) => Ok(auction_action_request(command)),
    }
}

fn auction_create_command_request(command: AuctionNonSimpleCommand) -> Result<Request, String> {
    let AuctionNonSimpleCommand::Create {
        item_guid,
        stack,
        bid,
        buyout,
        duration,
    } = command
    else {
        unreachable!("create helper must only receive create command");
    };
    auction_create_request(item_guid, stack, bid, buyout, duration)
}

fn auction_browse_command_request(command: AuctionBrowseCommand) -> Result<Request, String> {
    auction_browse_request(AuctionBrowseRequestArgs {
        text: command.text,
        page: command.page,
        page_size: command.page_size,
        min_level: command.min_level,
        max_level: command.max_level,
        quality: command.quality,
        sort: command.sort,
        dir: command.dir,
    })
}

fn auction_action_request(command: AuctionActionCommand) -> Request {
    match command {
        AuctionActionCommand::Bid { id, amount } => Request::AuctionBid {
            bid: PlaceBid {
                auction_id: id,
                amount,
            },
        },
        AuctionActionCommand::Buyout { id } => Request::AuctionBuyout {
            buyout: BuyoutAuction { auction_id: id },
        },
        AuctionActionCommand::Cancel { id } => Request::AuctionCancel {
            cancel: CancelAuction { auction_id: id },
        },
    }
}

pub fn parse_duration(value: &str) -> Result<AuctionDuration, String> {
    match value.to_ascii_lowercase().as_str() {
        "short" => Ok(AuctionDuration::Short),
        "medium" => Ok(AuctionDuration::Medium),
        "long" => Ok(AuctionDuration::Long),
        _ => Err(format!("invalid duration '{value}'")),
    }
}

pub fn parse_sort_field(value: &str) -> Result<AuctionSortField, String> {
    match value.to_ascii_lowercase().as_str() {
        "name" => Ok(AuctionSortField::Name),
        "bid" | "min_bid" => Ok(AuctionSortField::MinBid),
        "buyout" => Ok(AuctionSortField::Buyout),
        "time" | "time_left" => Ok(AuctionSortField::TimeLeft),
        "quality" => Ok(AuctionSortField::Quality),
        "level" | "required_level" => Ok(AuctionSortField::RequiredLevel),
        _ => Err(format!("invalid sort field '{value}'")),
    }
}

pub fn parse_sort_dir(value: &str) -> Result<AuctionSortDir, String> {
    match value.to_ascii_lowercase().as_str() {
        "asc" => Ok(AuctionSortDir::Asc),
        "desc" => Ok(AuctionSortDir::Desc),
        _ => Err(format!("invalid sort direction '{value}'")),
    }
}
