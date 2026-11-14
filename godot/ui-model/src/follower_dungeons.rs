//! Retail Mainline PVEFrame / LFDQueueFrame follower mode.
//! Source: Blizzard_GroupFinder/Mainline/{PVEFrame,LFDFrame,LFGFrame}.xml/.lua.
pub use crate::follower_dungeons_component::{FOLLOWER_LIST, ROW_HEIGHT};
use shared::protocol::{
    ChallengeSnapshot, FollowerDungeons, GroupRoleSnapshot, LfgStateUpdate, MythicPlusPageSnapshot,
    QueueForLfg,
};
use ui_toolkit::{
    atlas::{ActiveSkin, thread_skin},
    screen::SharedContext,
    widget_def::Element,
};

/// Retail `PVEFrame.lua` opens `ChallengesFrame` at the character level cap.
pub const RETAIL_MAX_PLAYER_LEVEL: u16 = 90;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupFinderPage {
    #[default]
    Finder,
    MythicPlus,
}

/// Apply native layering and Retail's disabled-state icon desaturation.
pub fn apply_follower_postsetup(registry: &mut ui_toolkit::registry::FrameRegistry, view: &View) {
    use ui_toolkit::frame::WidgetData;
    apply_follower_background_layers(registry);
    apply_follower_tab_layers(registry);
    for index in 2..=3 {
        for part in ["Icon", "Ring"] {
            let name = format!("GroupFinderFrameGroupButton{index}{part}");
            if let Some(id) = registry.get_by_name(&name)
                && let Some(frame) = registry.get_mut(id)
                && let Some(WidgetData::Texture(texture)) = &mut frame.widget_data
            {
                texture.desaturated = true;
            }
        }
    }
    apply_challenges_postsetup(registry, view);
}

fn apply_challenges_postsetup(registry: &mut ui_toolkit::registry::FrameRegistry, view: &View) {
    use ui_toolkit::frame::WidgetData;
    let Some(snapshot) = &view.mythic_plus else {
        return;
    };
    for (index, dungeon) in snapshot.dungeons.iter().enumerate() {
        let name = format!("ChallengesDungeonIcon{}Icon", index + 1);
        let Some(id) = registry.get_by_name(&name) else {
            continue;
        };
        let Some(frame) = registry.get_mut(id) else {
            continue;
        };
        if let Some(WidgetData::Texture(texture)) = &mut frame.widget_data {
            texture.desaturated = dungeon.best.is_none();
        }
    }
}

/// PanelTabButtonTemplate places caps in BACKGROUND, below every overlapping tab label.
fn apply_follower_tab_layers(registry: &mut ui_toolkit::registry::FrameRegistry) {
    for index in 1..=3 {
        for part in ["Left", "Middle", "Right"] {
            let name = format!("PVEFrameTab{index}{part}");
            if let Some(id) = registry.get_by_name(&name)
                && let Some(frame) = registry.get_mut(id)
            {
                frame.draw_layer = ui_toolkit::strata::DrawLayer::Background;
            }
        }
    }
}
/// XML useParentLevel prevents nested native-size background textures covering queue labels.
fn apply_follower_background_layers(registry: &mut ui_toolkit::registry::FrameRegistry) {
    use ui_toolkit::strata::DrawLayer;
    let Some(parent) = registry
        .get_by_name("LFDParentFrame")
        .and_then(|id| registry.get(id))
    else {
        return;
    };
    let level = parent.frame_level;
    let layers = [
        ("LFDParentFrameInset", DrawLayer::Background),
        ("LFDParentFrameInsetBg", DrawLayer::Background),
        ("LFDParentFrameTopTileStreaks", DrawLayer::Border),
        ("LFDQueueFrameBackground", DrawLayer::Border),
        ("LFDParentFrameRoleBackground", DrawLayer::Background),
    ];
    for (name, layer) in layers {
        if let Some(id) = registry.get_by_name(name)
            && let Some(frame) = registry.get_mut(id)
        {
            frame.frame_level = level;
            frame.draw_layer = layer;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Queue(QueueForLfg),
    Pvp,
    MythicPlus,
}

pub fn localize_error(error: &str) -> String {
    let tag = match error {
        "FOLLOWER_GEAR_SOURCE_UNAVAILABLE" => "INSTANCE_UNAVAILABLE_SELF_TEMPORARILY_DISABLED",
        "LFG_LOCKSTATUS_TOO_LOW_LEVEL" => "INSTANCE_UNAVAILABLE_SELF_LEVEL_TOO_LOW",
        "LFG_LOCKSTATUS_TOO_HIGH_LEVEL" => "INSTANCE_UNAVAILABLE_SELF_LEVEL_TOO_HIGH",
        _ => return error.to_owned(),
    };
    crate::auction_mail::text(tag).to_owned()
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub visible: bool,
    pub viewport: [f32; 2],
    pub page: GroupFinderPage,
    pub challenge: ChallengeSnapshot,
    pub mythic_plus: Option<MythicPlusPageSnapshot>,
    pub catalog: Option<FollowerDungeons>,
    pub player_level: Option<u16>,
    pub role: GroupRoleSnapshot,
    pub selected: Option<u32>,
    pub pending: bool,
    pub state: Option<LfgStateUpdate>,
    pub type_open: bool,
    /// Retail allows a solo player or the current group leader to volunteer as guide.
    pub leader_available: bool,
    pub volunteer_leader: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            visible: false,
            viewport: [1280.0, 720.0],
            page: GroupFinderPage::Finder,
            challenge: ChallengeSnapshot::default(),
            mythic_plus: None,
            catalog: None,
            player_level: None,
            role: GroupRoleSnapshot::Damage,
            selected: None,
            pending: false,
            state: None,
            type_open: false,
            leader_available: true,
            volunteer_leader: false,
        }
    }
}
impl View {
    pub fn action(&mut self, action: &str) -> Option<Action> {
        if action == "follower:pvp" {
            self.visible = false;
            return Some(Action::Pvp);
        }
        if matches!(action, "follower:main" | "follower:mythic-plus") {
            return self.select_page(action);
        }
        if self.update_window_controls(action) || self.pending || self.matched() {
            return None;
        }
        if action == "follower:leader" && self.leader_available {
            self.volunteer_leader = !self.volunteer_leader;
        }
        self.select_role_and_dungeon(action);
        if action != "follower:queue" || !self.can_queue() {
            return None;
        }
        let dungeon = self.selected?;
        self.pending = true;
        Some(Action::Queue(QueueForLfg {
            role: self.role,
            dungeon_ids: vec![dungeon],
        }))
    }
    fn select_page(&mut self, action: &str) -> Option<Action> {
        match action {
            "follower:main" => {
                self.page = GroupFinderPage::Finder;
                None
            }
            "follower:mythic-plus" if self.can_open_mythic_plus() => {
                self.page = GroupFinderPage::MythicPlus;
                Some(Action::MythicPlus)
            }
            _ => None,
        }
    }

    pub(crate) fn can_open_mythic_plus(&self) -> bool {
        thread_skin() == ActiveSkin::Forever
            && self
                .player_level
                .is_some_and(|level| level >= RETAIL_MAX_PLAYER_LEVEL)
    }

    fn update_window_controls(&mut self, action: &str) -> bool {
        match action {
            "follower:close" => self.visible = false,
            "follower:type" => self.type_open = !self.type_open,
            "follower:type:follower" => self.type_open = false,
            _ => return false,
        }
        true
    }
    fn select_role_and_dungeon(&mut self, action: &str) {
        if let Some(role) = role_for_action(action) {
            self.role = role;
        }
        let selected_id = action
            .strip_prefix("follower:select:")
            .and_then(|id| id.parse().ok());
        if let Some(id) = selected_id.filter(|id| self.can_select(*id)) {
            self.selected = (self.selected != Some(id)).then_some(id);
        }
    }
    pub fn receive(&mut self, mut update: LfgStateUpdate) {
        if let Some(error) = &mut update.error {
            *error = localize_error(error);
        }
        let refused = update.error.is_some();
        let matched = update
            .snapshot
            .as_ref()
            .is_some_and(|state| state.match_found.is_some());
        if refused || matched {
            self.pending = false;
        }
        self.state = Some(update);
    }
    pub fn receive_catalog(&mut self, catalog: FollowerDungeons) {
        if self
            .selected
            .is_some_and(|id| !catalog.entries.iter().any(|entry| entry.id == id))
        {
            self.selected = None;
        }
        self.catalog = Some(catalog);
    }
    pub fn can_select(&self, id: u32) -> bool {
        if self.pending || self.matched() {
            return false;
        }
        self.contains(id) && self.level_lock_key(id).is_none()
    }
    pub fn can_queue(&self) -> bool {
        self.selected.is_some_and(|id| self.can_select(id))
    }
    pub fn level_lock_key(&self, id: u32) -> Option<&'static str> {
        let level = u32::from(self.player_level?);
        let entry = self
            .catalog
            .as_ref()?
            .entries
            .iter()
            .find(|entry| entry.id == id)?;
        if level < entry.min_level {
            return Some("LFG_LOCKSTATUS_TOO_LOW_LEVEL");
        }
        if level > entry.max_level {
            return Some("LFG_LOCKSTATUS_TOO_HIGH_LEVEL");
        }
        None
    }
    pub fn matched(&self) -> bool {
        self.state
            .as_ref()
            .and_then(|update| update.snapshot.as_ref())
            .is_some_and(|state| state.match_found.is_some())
    }
    fn contains(&self, id: u32) -> bool {
        self.catalog
            .as_ref()
            .is_some_and(|catalog| catalog.entries.iter().any(|entry| entry.id == id))
    }
}
fn role_for_action(action: &str) -> Option<GroupRoleSnapshot> {
    match action {
        "follower:role:tank" => Some(GroupRoleSnapshot::Tank),
        "follower:role:healer" => Some(GroupRoleSnapshot::Healer),
        "follower:role:damage" => Some(GroupRoleSnapshot::Damage),
        _ => None,
    }
}

pub fn follower_screen(shared: &SharedContext) -> Element {
    crate::follower_dungeons_component::screen(shared)
}
