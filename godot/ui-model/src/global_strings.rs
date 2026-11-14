//! Values localized through the active client-data `GlobalStrings.csv`.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::spell_catalog::csv_records::CsvTable;

static STRINGS: OnceLock<HashMap<String, String>> = OnceLock::new();

/// Return a localized GlobalStrings value when the active table contains `tag`.
pub fn text(tag: &str) -> Option<&'static str> {
    STRINGS
        .get_or_init(read_active_global_strings)
        .get(tag)
        .map(String::as_str)
}

/// Return a required GlobalStrings value or fail with its missing tag.
pub fn require(tag: &str) -> &'static str {
    text(tag).unwrap_or_else(|| panic!("Active GlobalStrings missing {tag}"))
}

fn read_active_global_strings() -> HashMap<String, String> {
    let path = crate::paths::resolve_data_path("db2/active/GlobalStrings.csv");
    let table = CsvTable::read(&path).expect("read active GlobalStrings.csv");
    let tag = table
        .column("BaseTag")
        .expect("GlobalStrings BaseTag column");
    let value = table
        .column("TagText_lang")
        .expect("GlobalStrings TagText_lang column");

    table
        .records()
        // GlobalStrings stores quotation marks as backslash-quote display text.
        .map(|row| (row[tag].to_string(), row[value].replace("\\\"", "\"")))
        .collect()
}
