use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

/// Give the test CSVs explicit source receipts without requiring an installed client.
pub(crate) fn write_routes(root: &Path, catalog: &Path, product: &str, build: &str) {
    write_routes_with_aliases(root, catalog, product, build, &[]);
}

pub(crate) fn write_routes_with_aliases(
    root: &Path,
    catalog: &Path,
    product: &str,
    build: &str,
    alias_names: &[&str],
) {
    let mut tables = Map::new();
    let mut routes = Map::new();
    let receipt = catalog.join("receipt.json");
    let relative = receipt.strip_prefix(root).unwrap();
    for entry in fs::read_dir(catalog).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "csv") {
            continue;
        }
        let checksum = format!("{:x}", Sha256::digest(fs::read(&path).unwrap()));
        tables.insert(
            path.file_stem().unwrap().to_str().unwrap().to_owned(),
            json!({"csv_sha256":checksum}),
        );
        routes.insert(
            path.file_name().unwrap().to_str().unwrap().to_owned(),
            json!({"product":product,"receipt":relative}),
        );
    }
    let mut aliases = Map::new();
    for name in alias_names {
        let path = root.join(name);
        let checksum = format!("{:x}", Sha256::digest(fs::read(&path).unwrap()));
        tables.insert(
            path.file_stem().unwrap().to_str().unwrap().to_owned(),
            json!({"csv_sha256":checksum}),
        );
        aliases.insert(
            (*name).to_owned(),
            json!({"product":product,"receipt":relative}),
        );
    }
    let document = json!({"identity":{"product":product,"build":build,"build_key":"a".repeat(32)},"tables":tables});
    fs::write(receipt, document.to_string()).unwrap();
    fs::write(
        catalog.join("receipt-routes.json"),
        json!({"tables":Value::Object(routes),"aliases":Value::Object(aliases)}).to_string(),
    )
    .unwrap();
}
