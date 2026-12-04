use std::path::{Path, PathBuf};

/// Resolve an authored cache that does not derive from runtime DB2 CSVs.
pub fn cache_file(data_root: &Path, file_name: impl AsRef<Path>) -> PathBuf {
    cache_override()
        .unwrap_or_else(|| data_root.join("cache"))
        .join(file_name)
}

pub(crate) fn db2_cache_file(
    data_root: &Path,
    catalog: &Path,
    file_name: &str,
    sources: &[PathBuf],
) -> Result<PathBuf, String> {
    db2_cache_file_in(
        data_root,
        catalog,
        file_name,
        sources,
        cache_override().as_deref(),
    )
}

pub(crate) fn db2_cache_file_in(
    data_root: &Path,
    catalog: &Path,
    file_name: &str,
    sources: &[PathBuf],
    cache_root: Option<&Path>,
) -> Result<PathBuf, String> {
    let mut receipts = crate::db2_source::TableReceipts::for_catalog(catalog)?;
    let mut keys = Vec::with_capacity(sources.len());
    for source in sources {
        let table = source
            .strip_prefix(catalog)
            .map_err(|error| format!("{} is not a catalog source: {error}", source.display()))?;
        keys.push(receipts.key(table, "tables")?);
    }
    let directory = match cache_root {
        Some(root) => root.join(crate::db2_source::namespace(&keys)),
        None => data_root.join("cache"),
    };
    Ok(directory.join(file_name))
}

fn cache_override() -> Option<PathBuf> {
    std::env::var_os("GAME_ENGINE_CACHE_DIR").map(PathBuf::from)
}
