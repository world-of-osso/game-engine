//! Cache key of the spell list; storage is [`crate::db2_cache`].

use std::path::Path;

use super::build::SOURCE_TABLES;
use crate::db2_cache::CacheKey;

/// Bump when `CatalogSpell` or the build rules change.
const CACHE_FORMAT: u32 = 14;

pub(super) fn cache_key(source_dir: &Path) -> Result<CacheKey, String> {
    let sources = crate::db2_source::read_table_sources(source_dir, SOURCE_TABLES)?;
    CacheKey::new(CACHE_FORMAT, sources)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::fs;

    #[test]
    fn spell_cache_refuses_a_different_routed_spell_receipt_at_unchanged_mtimes() {
        let data = std::env::temp_dir().join(format!("routed-spell-cache-{}", std::process::id()));
        let active = data.join("db2/active");
        let new_build = data.join("db2/12.1.5.70961");
        fs::create_dir_all(&active).unwrap();
        fs::create_dir_all(&new_build).unwrap();
        for table in SOURCE_TABLES {
            fs::write(active.join(format!("{table}.csv")), "ID\n133\n").unwrap();
        }
        fs::copy(active.join("Spell.csv"), new_build.join("Spell.csv")).unwrap();
        use crate::routed_db2_fixture::write_routes;
        write_routes(&data, &active, "wow", "12.1.5.70448");
        write_routes(&data, &new_build, "wow", "12.1.5.70961");
        let record = data.join("derived.bin");
        let before = cache_key(&active).unwrap();
        crate::db2_cache::write_cache(&record, &before, &133u32).unwrap();
        assert_eq!(
            crate::db2_cache::read_cache(&record, &before).unwrap(),
            Some(133u32)
        );

        let index = active.join("receipt-routes.json");
        let mut routes: Value = serde_json::from_slice(&fs::read(&index).unwrap()).unwrap();
        routes["tables"]["Spell.csv"]["receipt"] = "db2/12.1.5.70961/receipt.json".into();
        fs::write(index, routes.to_string()).unwrap();
        let after = cache_key(&active).unwrap();
        assert_eq!(
            crate::db2_cache::read_cache::<u32>(&record, &after).unwrap(),
            None
        );
        fs::remove_dir_all(&data).unwrap();
    }
}
