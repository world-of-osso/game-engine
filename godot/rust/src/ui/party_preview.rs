//! Offline portrait party capture data; never connected to GroupState.
use godot::prelude::*;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};

use super::{RegistryModel, RegistryUi, ScreenPostsetup, party_preview};
use std::path::PathBuf;

use game_engine_ui_model::portrait_party_frame_component::{
    PortraitPartyFrameState, PortraitPartyMemberView,
};
use godot::classes::ProjectSettings;
use godot::obj::Singleton;

pub(super) fn load_data_root() -> Result<(), String> {
    let path = ProjectSettings::singleton().globalize_path("res://../data");
    game_engine_ui_model::paths::set_data_root(PathBuf::from(path.to_string()))
}

pub(super) fn state() -> PortraitPartyFrameState {
    let members = ["Theron", "Jaina", "Valeera", "Uther"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| PortraitPartyMemberView {
            health_fraction: [0.75, 0.5, 0.25, 0.0][index],
            power_fraction: [0.5, 0.25, 1.0, 0.0][index],
            class_rgb: [
                [0.96, 0.55, 0.73],
                [0.25, 0.78, 0.92],
                [1.0, 0.96, 0.41],
                [0.96, 0.55, 0.73],
            ][index],
            leader: index == 1,
            offline: index == 2,
            dead: index == 3,
            ..PortraitPartyMemberView::named(name)
        })
        .collect();
    PortraitPartyFrameState {
        members,
        show_pets: false,
    }
}

/// Offline capture of the production party, meter and chat screens; no network state.
fn party_meter_layout_screen(_ctx: &SharedContext) -> ui_toolkit::widget_def::Element {
    use game_engine_ui_model::chat_frame_component::{ChatFrameView, chat_frame_screen};
    use game_engine_ui_model::compact_unit_frame_component::{CompactUnitView, UnitStatus};
    use game_engine_ui_model::damage_meter_component::damage_meter_screen;
    use game_engine_ui_model::damage_meter_data::{DamageMeterRow, DamageMeterView};
    use game_engine_ui_model::group_frames_component::{GroupFramesState, group_frames_screen};
    use shared::protocol::GroupRoleSnapshot;
    use ui_toolkit::atlas::ActiveSkin;

    let mut shared = SharedContext::new();
    shared.insert(ActiveSkin::Forever);
    shared.insert(GroupFramesState {
        party: (0..5)
            .map(|index| CompactUnitView {
                name: if index == 0 {
                    "Player".into()
                } else {
                    format!("Follower{index}")
                },
                class_rgb: [0.25, 0.78, 0.92],
                health_fraction: Some(1.0 - index as f32 * 0.1),
                power: None,
                role: GroupRoleSnapshot::None,
                status: UnitStatus::Online,
                in_range: true,
                selected: index == 0,
                ready: None,
                debuffs: Vec::new(),
            })
            .collect(),
        ..Default::default()
    });
    shared.insert(DamageMeterView {
        rows: (0..5)
            .map(|index| DamageMeterRow {
                name_text: if index == 0 {
                    "1. Player".into()
                } else {
                    format!("{}. Follower{index}", index + 1)
                },
                value_text: format!("{}K (40.0)", 5 - index),
                fraction: 1.0 - index as f32 * 0.15,
                color: [0.25, 0.78, 0.92],
                class_id: 8,
                spec_icon_fdid: None,
                is_local_player: index == 0,
            })
            .collect(),
        ..Default::default()
    });
    shared.insert(ChatFrameView::default());

    let mut elements = group_frames_screen(&shared);
    elements.extend(damage_meter_screen(&shared));
    elements.extend(chat_frame_screen(&shared));
    elements
}

/// Production player and group screens with a concrete two-member raid; no editor overlay.
fn raid_overlap_screen(ctx: &SharedContext) -> ui_toolkit::widget_def::Element {
    use game_engine_ui_model::compact_unit_frame_component::{CompactUnitView, UnitStatus};
    use game_engine_ui_model::group_frames_component::{GroupFramesState, group_frames_screen};
    use game_engine_ui_model::inworld_unit_frames_component::{
        InWorldUnitFramesState, UnitFrameState, inworld_unit_frames_screen,
    };
    let mut shared = SharedContext::new();
    shared.insert(
        *ctx.get::<ui_toolkit::atlas::ActiveSkin>()
            .expect("preview skin"),
    );
    shared.insert(InWorldUnitFramesState {
        show_player_frame: true,
        show_target_frame: false,
        player: UnitFrameState::named("Mailalpha"),
        target: None,
        target_of_target: None,
        focus: None,
        target_cast: None,
        pet: None,
        bosses: Vec::new(),
        menu: Default::default(),
        personal_resource: None,
    });
    let members = ["Mailalpha", "Mailbeta"]
        .into_iter()
        .map(|name| CompactUnitView {
            name: name.into(),
            class_rgb: [0.96, 0.55, 0.73],
            health_fraction: Some(1.0),
            power: None,
            role: shared::protocol::GroupRoleSnapshot::None,
            status: UnitStatus::Online,
            in_range: true,
            selected: false,
            ready: None,
            debuffs: Vec::new(),
        })
        .collect();
    shared.insert(GroupFramesState {
        raid: vec![members],
        ..Default::default()
    });
    let mut elements = inworld_unit_frames_screen(&shared);
    elements.extend(group_frames_screen(&shared));
    elements
}

#[godot_api(secondary)]
impl RegistryUi {
    #[func]
    pub fn show_raidoverlap_preview(&mut self) -> GString {
        self.show_raidoverlap_skin(ui_toolkit::atlas::ActiveSkin::Modern)
    }

    #[func]
    pub fn show_forever_raidoverlap_preview(&mut self) -> GString {
        self.show_raidoverlap_skin(ui_toolkit::atlas::ActiveSkin::Forever)
    }

    fn show_raidoverlap_skin(&mut self, skin: ui_toolkit::atlas::ActiveSkin) -> GString {
        let result = (|| {
            load_data_root()?;
            ui_toolkit::atlas::set_thread_skin(skin);
            self.set_ui_scale(1.0)?;
            self.show_viewport_screen((), raid_overlap_screen, ScreenPostsetup::None)
        })();
        GString::from(result.err().unwrap_or_default().as_str())
    }

    /// Render party, meter and chat roots with a five-member fixture for layout captures.
    #[func]
    pub fn show_forever_party_meter_layout_preview(&mut self) -> GString {
        let result = (|| {
            party_preview::load_data_root()?;
            ui_toolkit::atlas::set_thread_skin(ui_toolkit::atlas::ActiveSkin::Forever);
            self.set_ui_scale(1.0)?;
            self.show_viewport_screen((), party_meter_layout_screen, ScreenPostsetup::None)
        })();
        GString::from(result.err().unwrap_or_default().as_str())
    }

    /// Offline authored party preview for capture_ui_screen.gd; no group/network state.
    #[func]
    pub fn show_portrait_party(&mut self) -> GString {
        self.show_portrait_party_skin(ui_toolkit::atlas::ActiveSkin::Modern)
    }

    #[func]
    pub fn show_forever_portrait_party(&mut self) -> GString {
        self.show_portrait_party_skin(ui_toolkit::atlas::ActiveSkin::Forever)
    }

    fn show_portrait_party_skin(&mut self, skin: ui_toolkit::atlas::ActiveSkin) -> GString {
        use game_engine_ui_model::portrait_party_frame_component::portrait_party_frame_screen;
        if self.model.is_some() {
            return "RegistryUi already has a screen".into();
        }
        let Some(viewport) = self.base().get_viewport() else {
            return "RegistryUi has no viewport".into();
        };
        let size = viewport.get_visible_rect().size;
        if let Err(error) = party_preview::load_data_root() {
            return GString::from(error.as_str());
        }
        ui_toolkit::atlas::set_thread_skin(skin);
        let mut shared = SharedContext::new();
        shared.insert(party_preview::state());
        let mut model = RegistryModel {
            screen: Screen::new(portrait_party_frame_screen),
            shared,
            registry: FrameRegistry::new(size.x, size.y),
            icon_masks: Default::default(),
            postsetup: ScreenPostsetup::PortraitParty,
        };
        model.sync();
        GString::from(
            self.initialize_model(model, size.x, size.y)
                .err()
                .unwrap_or_default()
                .as_str(),
        )
    }
}
