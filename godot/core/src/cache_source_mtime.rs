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
        let build = crate::db2_source::read_active_table_build(data_dir, table)?;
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
    fn active_source_keys_follow_the_receipt_not_the_catalog_directory_name() {
        let root = std::env::temp_dir().join(format!("active-db2-receipt-{}", std::process::id()));
        let neutral = root.join("db2/retail-runtime-p3");
        let new_build = root.join("db2/12.1.5.70961");
        std::fs::create_dir_all(&neutral).unwrap();
        std::fs::create_dir_all(&new_build).unwrap();
        let active = root.join("db2/active");
        std::os::unix::fs::symlink("retail-runtime-p3", &active).unwrap();
        std::fs::write(
            neutral.join("receipt.json"),
            r#"{"identity":{"build":"12.1.5.70448"}}"#,
        )
        .unwrap();
        std::fs::write(
            new_build.join("receipt.json"),
            r#"{"identity":{"build":"12.1.5.70961"}}"#,
        )
        .unwrap();
        std::fs::write(neutral.join("receipt-routes.json"), r#"{"tables":{"ItemAppearance.csv":{"product":"wow","receipt":"db2/12.1.5.70961/receipt.json"}}}"#).unwrap();

        let key = |name| source_key_from_roots(&root, &active.join(name), None);
        assert_eq!(
            key("ChrModel.csv").unwrap(),
            "db2/12.1.5.70448/ChrModel.csv"
        );
        assert_eq!(
            key("ItemAppearance.csv").unwrap(),
            "db2/12.1.5.70961/ItemAppearance.csv"
        );
        std::fs::remove_file(new_build.join("receipt.json")).unwrap();
        assert!(
            key("ItemAppearance.csv")
                .unwrap_err()
                .contains("db2/12.1.5.70961/receipt.json")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn external_cache_sources_have_stable_relative_keys() {
        let data_root = Path::new("/private/data");
        let relative_cache_path = Path::new("1.60.1.70205/customization-v6.sqlite");
        let expected = "cache/1.60.1.70205/customization-v6.sqlite";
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
