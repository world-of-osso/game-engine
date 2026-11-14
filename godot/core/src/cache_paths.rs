use std::path::{Path, PathBuf};

/// Resolve a client cache file, with an explicit directory override for isolated runs.
pub fn cache_file(data_root: &Path, file_name: impl AsRef<Path>) -> PathBuf {
    let cache_root = std::env::var_os("GAME_ENGINE_CACHE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| data_root.join("cache"));
    cache_root.join(file_name)
}
