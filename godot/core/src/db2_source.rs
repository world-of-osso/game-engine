//! Identity of an exported DB2 snapshot, independent of the client installation.
use std::io::ErrorKind;
use std::path::{Component, Path};

use serde_json::Value;

use crate::player_model_data::RETAIL_DB2_DIR;

/// Read the actual source build from the export receipt. Missing receipts fail.
pub fn read_build(directory: &Path) -> Result<String, String> {
    read_receipt_build(&directory.join("receipt.json"))
}

fn read_receipt_build(path: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("read DB2 receipt {}: {error}", path.display()))?;
    let receipt: Value = serde_json::from_str(&text)
        .map_err(|error| format!("parse DB2 receipt {}: {error}", path.display()))?;
    receipt["identity"]["build"]
        .as_str()
        .filter(|build| !build.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("DB2 receipt {} has no build", path.display()))
}

/// Read the export identity for a table in the active Retail catalog.
pub(crate) fn read_active_table_build(data_dir: &Path, table: &Path) -> Result<String, String> {
    let active = data_dir.join(RETAIL_DB2_DIR);
    let index = active.join("receipt-routes.json");
    let text = match std::fs::read_to_string(&index) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return read_build(&active),
        Err(error) => {
            return Err(format!(
                "read DB2 receipt routes {}: {error}",
                index.display()
            ));
        }
    };
    let document: Value = serde_json::from_str(&text)
        .map_err(|error| format!("parse DB2 receipt routes {}: {error}", index.display()))?;
    let tables = document["tables"]
        .as_object()
        .ok_or_else(|| format!("DB2 receipt routes {} has no tables", index.display()))?;
    let Some(route) = tables.get(table.to_string_lossy().as_ref()) else {
        return read_build(&active);
    };
    let relative = route["receipt"]
        .as_str()
        .filter(|_| route["product"] == "wow")
        .map(Path::new)
        .filter(|path| is_build_receipt(path))
        .ok_or_else(|| {
            format!(
                "invalid DB2 receipt route for {} in {}",
                table.display(),
                index.display()
            )
        })?;
    read_receipt_build(&data_dir.join(relative))
}

fn is_build_receipt(path: &Path) -> bool {
    let mut parts = path.components();
    matches!(parts.next(), Some(Component::Normal(name)) if name == "db2")
        && matches!(parts.next(), Some(Component::Normal(_)))
        && matches!(parts.next(), Some(Component::Normal(name)) if name == "receipt.json")
        && parts.next().is_none()
}
