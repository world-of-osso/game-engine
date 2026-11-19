//! Offline layout proof of the same native follower screen.
use super::RegistryUi;
use game_engine_ui_model::follower_dungeons::View;
use godot::prelude::*;
use shared::protocol::{FollowerDungeonEntry, FollowerDungeons};
use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};

#[godot_api(secondary)]
impl RegistryUi {
    #[func]
    fn show_follower_layout_preview(&mut self, forever: bool, type_open: bool) -> GString {
        let result = super::party_preview::load_data_root().and_then(|()| {
            set_thread_skin(if forever {
                ActiveSkin::Forever
            } else {
                ActiveSkin::Modern
            });
            self.set_ui_scale(1.0)?;
            self.show_follower_dungeons(layout_view(type_open))
        });
        GString::from(result.err().unwrap_or_default().as_str())
    }
}

#[cfg(debug_assertions)]
#[godot_api(secondary)]
impl RegistryUi {
    /// Submit the offline preview's selected dungeon without sending the queue request.
    #[func]
    fn queue_follower_layout_preview(&mut self) -> GString {
        let mut view = layout_view(false);
        if view.action("follower:queue").is_none() {
            return "Cannot queue the preview dungeon".into();
        }
        GString::from(self.set_state(view).err().unwrap_or_default().as_str())
    }
}

fn layout_view(type_open: bool) -> View {
    const RUBY_LIFE_POOLS: u32 = 2436;
    let mut view = View {
        visible: true,
        type_open,
        ..Default::default()
    };
    view.receive_catalog(FollowerDungeons {
        entries: vec![FollowerDungeonEntry {
            id: RUBY_LIFE_POOLS,
            name: "Ruby Life Pools".into(),
            map_id: 2521,
            min_level: 10,
            max_level: 70,
        }],
    });
    view.selected = Some(RUBY_LIFE_POOLS);
    view
}
