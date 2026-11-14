use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Name data-root sources relatively and override cache sources by their cache-root path.
pub fn source_key(data_dir: &Path, path: &Path) -> Result<String, String> {
    let cache_root = std::env::var_os("GAME_ENGINE_CACHE_DIR").map(PathBuf::from);
    source_key_from_roots(data_dir, path, cache_root.as_deref())
}

fn source_key_from_roots(
    data_dir: &Path,
    path: &Path,
    cache_root: Option<&Path>,
) -> Result<String, String> {
    let relative = cache_root
        .and_then(|root| path.strip_prefix(root).ok())
        .map(|cache_path| Path::new("cache").join(cache_path))
        .or_else(|| path.strip_prefix(data_dir).ok().map(Path::to_path_buf))
        .ok_or_else(|| {
            format!(
                "cache source {} is outside {}",
                path.display(),
                data_dir.display()
            )
        })?;
    if let Ok(table) = relative.strip_prefix("db2/active") {
        let active = data_dir
            .join("db2/active")
            .canonicalize()
            .map_err(|err| format!("read active DB2 directory {}: {err}", data_dir.display()))?;
        let build = active
            .file_name()
            .ok_or_else(|| format!("active DB2 path has no build: {}", active.display()))?;
        return Ok(Path::new("db2")
            .join(build)
            .join(table)
            .to_string_lossy()
            .into_owned());
    }
    Ok(relative.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::source_key_from_roots;
    use std::path::Path;

    #[test]
    fn external_cache_sources_have_stable_relative_keys() {
        let data_root = Path::new("/private/data");
        let relative_cache_path = Path::new("1.60.1.70205/customization-v5.sqlite");
        let expected = "cache/1.60.1.70205/customization-v5.sqlite";
        let target_cache_root = Path::new("/slot/target/cache");
        let data_cache_root = data_root.join("cache");

        let target_path = target_cache_root.join(relative_cache_path);
        let data_path = data_cache_root.join(relative_cache_path);

        assert_eq!(
            source_key_from_roots(data_root, &target_path, Some(target_cache_root)).unwrap(),
            expected
        );
        assert_eq!(
            source_key_from_roots(data_root, &data_path, Some(&data_cache_root)).unwrap(),
            expected
        );
    }
}

pub fn csv_mtime(path: &Path) -> Result<i64, String> {
    let modified = std::fs::metadata(path)
        .map_err(|err| format!("stat {}: {err}", path.display()))?
        .modified()
        .map_err(|err| format!("mtime {}: {err}", path.display()))?;
    Ok(modified
        .duration_since(UNIX_EPOCH)
        .map_err(|err| format!("mtime epoch {}: {err}", path.display()))?
        .as_secs() as i64)
}
