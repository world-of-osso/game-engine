//! Product-local authored helmet visibility rules from qualified DB2 exports.
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HelmetGeosetRule {
    pub(crate) race_id: u8,
    pub(crate) race_bit_selection: u32,
    pub(crate) hide_geoset_group: u16,
}

pub(crate) fn load_helmet_geoset_rules(
    data_dir: &Path,
) -> Result<HashMap<u32, Vec<HelmetGeosetRule>>, String> {
    let retail = data_dir
        .join(crate::player_model_data::RETAIL_DB2_DIR)
        .join("HelmetGeosetData.csv");
    let mut rules = load_helmet_rules_csv(&retail)?;
    let forever = data_dir.join("db2/1.60.1.70205/HelmetGeosetData.csv");
    if forever.is_file() {
        let overlay = load_helmet_rules_csv(&forever)?;
        for (id, group) in overlay {
            rules.entry(id).or_insert(group);
        }
    }
    Ok(rules)
}

pub(crate) fn load_helmet_rules_csv(
    path: &Path,
) -> Result<HashMap<u32, Vec<HelmetGeosetRule>>, String> {
    let mut rules: HashMap<u32, Vec<HelmetGeosetRule>> = HashMap::new();
    crate::csv_util::read_numeric_rows(
        path,
        [
            "HelmetGeosetVisDataID",
            "RaceID",
            "HideGeosetGroup",
            "RaceBitSelection",
        ],
        |[id, race, group, bits]| {
            rules.entry(id as u32).or_default().push(HelmetGeosetRule {
                race_id: race as u8,
                hide_geoset_group: group as u16,
                race_bit_selection: bits as u32,
            });
        },
    )?;
    Ok(rules)
}
