//! Survival mode HUD and windows (game-server `docs/specs/survival-mode.md` section 19);
//! state lives in `game-engine-ui-model`, native rendering and input in the extension.

pub mod barter;
pub mod bases_component;
pub mod conditions_component;
pub mod needs_hud_component;
pub mod npc_client;
pub mod npc_dialogs;
pub mod sailing;
pub mod story_component;
pub mod vehicle_bar;
pub mod vehicle_bar_component;
pub mod zone_text;

/// The repository's data directory for tests, with the item catalog loaded.
#[cfg(test)]
pub(crate) fn test_data() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    game_engine_ui_model::paths::set_data_root(root).expect("data root");
    game_engine_ui_model::item_catalog::wait_for_item_catalog();
}
