#[path = "routed_db2_fixture.rs"]
mod routed_db2_fixture;

use game_engine_core::cooldown_assist::CooldownAssistCatalog;
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

/// Materialize a test-only catalog for the captured reduced CSV set. Do not write
/// receipts into the committed capture directory or change production selection.
pub fn load_captured(directory: &Path) -> CooldownAssistCatalog {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "cooldown-capture-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let active = root.join("db2/active");
    fs::create_dir_all(&active).unwrap();
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "csv") {
            fs::copy(&path, active.join(path.file_name().unwrap())).unwrap();
        }
    }
    routed_db2_fixture::write_routes(&root, &active, "wow", "12.1.5.70448");
    let result = CooldownAssistCatalog::load(&active);
    fs::remove_dir_all(root).unwrap();
    result.unwrap()
}
