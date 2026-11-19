use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Resolve a client cache file; overrides namespace files by data-root basename.
pub fn cache_file(data_root: &Path, file_name: impl AsRef<Path>) -> PathBuf {
    let file_name = file_name.as_ref();
    std::env::var_os("GAME_ENGINE_CACHE_DIR")
        .map(PathBuf::from)
        .map(|cache_root| cache_file_in(&cache_root, data_root, file_name))
        .unwrap_or_else(|| data_root.join("cache").join(file_name))
}

fn cache_file_in(cache_root: &Path, data_root: &Path, file_name: &Path) -> PathBuf {
    let namespace = data_root.file_name().unwrap_or_else(|| OsStr::new("root"));
    cache_root.join(namespace).join(file_name)
}

#[cfg(test)]
mod tests {
    use super::cache_file_in;
    use std::path::Path;

    #[test]
    fn private_override_keeps_same_named_retail_and_forever_caches_separate() {
        let cache_root = Path::new("/private/cache");
        let retail_root = Path::new("/private/data");
        let forever_root = retail_root.join("db2/1.60.1.70205");
        let cache_name = Path::new("customization-v6.sqlite");

        let retail_cache = cache_file_in(cache_root, retail_root, cache_name);
        let forever_cache = cache_file_in(cache_root, &forever_root, cache_name);

        assert_ne!(retail_cache, forever_cache);
        assert_eq!(
            retail_cache,
            cache_root.join("data").join("customization-v6.sqlite")
        );
        assert_eq!(
            forever_cache,
            cache_root
                .join("1.60.1.70205")
                .join("customization-v6.sqlite")
        );
    }
}
