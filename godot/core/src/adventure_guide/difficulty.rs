//! Group sizes backing DifficultyUtil.GetMaxPlayers, separate from DB2 display names.
use crate::csv_util::read_db2_rows;
use std::{collections::BTreeMap, path::Path};

pub(super) fn read_max_players(data: &Path) -> Result<BTreeMap<u32, u32>, String> {
    let mut sizes = BTreeMap::new();
    read_db2_rows(&data.join("db2/active/Difficulty.csv"), |row| {
        sizes.insert(row.parse("ID")?, row.parse("MaxPlayers")?);
        Ok(())
    })?;
    Ok(sizes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn difficulty_requires_the_route_even_with_a_base_receipt() {
        let root = std::env::temp_dir().join(format!("routed-difficulty-{}", std::process::id()));
        let active = root.join("db2/active");
        fs::create_dir_all(&active).unwrap();
        let table = active.join("Difficulty.csv");
        fs::write(&table, "ID,MaxPlayers\n14,30\n").unwrap();
        crate::routed_db2_fixture::write_routes(&root, &active, "wow", "12.1.5.70448");
        assert_eq!(read_max_players(&root).unwrap(), BTreeMap::from([(14, 30)]));
        let index = active.join("receipt-routes.json");
        fs::write(&index, r#"{"tables":{}}"#).unwrap();
        let missing_route = read_max_players(&root).unwrap_err();
        assert!(
            missing_route.contains("no tables route for Difficulty.csv"),
            "{missing_route}"
        );
        fs::remove_file(&index).unwrap();
        let missing_index = read_max_players(&root).unwrap_err();
        assert!(
            missing_index.contains("db2/active/receipt-routes.json"),
            "{missing_index}"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
