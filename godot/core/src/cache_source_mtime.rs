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
    use crate::db2_source::TableReceipts;
    use crate::player_model_data::{FOREVER_DB2_DIR, RETAIL_DB2_DIR};
    if let Ok(table) = relative.strip_prefix(RETAIL_DB2_DIR) {
        return TableReceipts::retail(data_dir)?.key(table, "tables");
    }
    if let Ok(table) = relative.strip_prefix(FOREVER_DB2_DIR) {
        return TableReceipts::for_catalog(&data_dir.join(FOREVER_DB2_DIR))?.key(table, "tables");
    }
    if data_dir.ends_with(FOREVER_DB2_DIR) && relative.extension().is_some_and(|ext| ext == "csv") {
        return TableReceipts::for_catalog(data_dir)?.key(&relative, "tables");
    }
    if matches!(
        relative.to_str(),
        Some("ItemAppearance.csv" | "ItemDisplayInfoModelMatRes.csv")
    ) {
        return TableReceipts::retail(data_dir)?.key(&relative, "aliases");
    }
    Ok(relative.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::source_key_from_roots;
    use std::path::Path;

    use crate::cache_paths::db2_cache_file_in;
    use serde_json::json;
    use std::fs;

    fn write_receipt(root: &Path, product: &str, build: &str, hash_byte: &str) -> String {
        let directory = root.join("db2").join(build);
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join("receipt.json"),
            json!({
                "identity": {"product":product,"build":build,"build_key":"a".repeat(32)},
                "tables":{"ChrModel":{"csv_sha256":hash_byte.repeat(64)}},
            })
            .to_string(),
        )
        .unwrap();
        format!("db2/{build}/receipt.json")
    }

    #[test]
    fn routed_sources_and_override_caches_follow_table_receipts() {
        let root = std::env::temp_dir().join(format!("active-db2-receipt-{}", std::process::id()));
        let neutral = root.join("db2/retail-runtime-p3");
        let active = root.join("db2/active");
        let forever = root.join("db2/forever");
        fs::create_dir_all(&neutral).unwrap();
        fs::create_dir_all(&forever).unwrap();
        std::os::unix::fs::symlink("retail-runtime-p3", &active).unwrap();
        let retail_receipt = write_receipt(&root, "wow", "12.1.5.70448", "b");
        let forever_receipt = write_receipt(&root, "wowf", "1.60.1.71139", "c");
        let catalog_index = |catalog: &Path, product: &str, receipt: &str| {
            fs::write(
                catalog.join("receipt-routes.json"),
                json!({
                    "tables":{"ChrModel.csv":{"product":product,"receipt":receipt}},
                })
                .to_string(),
            )
            .unwrap();
        };
        let table = "ChrModel.csv";
        let key = |catalog: &Path| source_key_from_roots(&root, &catalog.join(table), None);
        let cache = |catalog: &Path| {
            db2_cache_file_in(
                &root,
                catalog,
                "customization-v6.sqlite",
                &[catalog.join(table)],
                Some(&root.join("private-cache")),
            )
        };
        fs::copy(root.join(&retail_receipt), active.join("receipt.json")).unwrap();
        assert!(
            crate::db2_source::require_retail_routes(&root)
                .unwrap_err()
                .contains("db2/active/receipt-routes.json")
        );
        assert!(
            key(&active)
                .unwrap_err()
                .contains("db2/active/receipt-routes.json")
        );
        catalog_index(&active, "wow", &retail_receipt);
        catalog_index(&forever, "wowf", &forever_receipt);
        assert!(key(&active).unwrap().starts_with("db2/wow/12.1.5.70448/"));
        assert!(key(&forever).unwrap().starts_with("db2/wowf/1.60.1.71139/"));
        assert_eq!(
            key(&forever),
            source_key_from_roots(&forever, &forever.join(table), None)
        );
        let before = cache(&forever).unwrap();
        assert_ne!(cache(&active).unwrap(), before);
        write_receipt(&root, "wowf", "1.60.1.71139", "d");
        assert_ne!(cache(&forever).unwrap(), before);
        catalog_index(&forever, "wow", &retail_receipt);
        assert!(
            key(&forever)
                .unwrap_err()
                .contains("invalid DB2 receipt route")
        );
        fs::write(active.join("receipt-routes.json"), r#"{"tables":{}}"#).unwrap();
        assert!(
            key(&active)
                .unwrap_err()
                .contains("no tables route for ChrModel.csv")
        );
        fs::remove_dir_all(root).unwrap();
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
