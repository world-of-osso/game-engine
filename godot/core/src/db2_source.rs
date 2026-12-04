//! Read source identity from table export receipts, not the runtime directory name.
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Seek};
use std::path::{Component, Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::player_model_data::{FOREVER_DB2_DIR, RETAIL_DB2_DIR};

/// A runtime DB2 catalog, when present, must declare its table routes before use.
pub fn require_retail_routes(root: &Path) -> Result<(), String> {
    let catalog = root.join(RETAIL_DB2_DIR);
    match std::fs::symlink_metadata(&catalog) {
        Ok(_) => TableReceipts::retail(root).map(|_| ()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("stat DB2 catalog {}: {error}", catalog.display())),
    }
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("read DB2 receipt {}: {error}", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|error| format!("parse DB2 receipt {}: {error}", path.display()))
}

pub(crate) struct TableReceipts<'a> {
    root: &'a Path,
    index: PathBuf,
    routes: Value,
    allowed_products: &'static [&'static str],
    receipts: HashMap<PathBuf, Value>,
}

impl<'a> TableReceipts<'a> {
    pub(crate) fn retail(root: &'a Path) -> Result<Self, String> {
        Self::open(root, RETAIL_DB2_DIR, &["wow"])
    }

    pub(crate) fn for_catalog(catalog: &'a Path) -> Result<Self, String> {
        let (directory, products): (&str, &[_]) = if catalog.ends_with(FOREVER_DB2_DIR) {
            (FOREVER_DB2_DIR, &["wowf", "wow_classic_beta"])
        } else {
            (RETAIL_DB2_DIR, &["wow"])
        };
        let parent = catalog.parent().and_then(Path::parent);
        let root = parent
            .filter(|root| root.join(directory) == catalog)
            .ok_or_else(|| format!("invalid routed DB2 catalog {}", catalog.display()))?;
        Self::open(root, directory, products)
    }

    fn open(
        root: &'a Path,
        directory: &str,
        allowed_products: &'static [&str],
    ) -> Result<Self, String> {
        let index = root.join(directory).join("receipt-routes.json");
        let routes = read_json(&index)?;
        if !routes["tables"].is_object() {
            return Err(format!(
                "DB2 receipt index {} has no table map",
                index.display()
            ));
        }
        Ok(Self {
            root,
            index,
            routes,
            allowed_products,
            receipts: HashMap::new(),
        })
    }

    pub(crate) fn key(&mut self, table: &Path, section: &str) -> Result<String, String> {
        self.stamp(table, section).map(|stamp| stamp.key)
    }

    fn stamp(&mut self, table: &Path, section: &str) -> Result<TableStamp, String> {
        let name = table
            .to_str()
            .ok_or_else(|| format!("invalid DB2 table {}", table.display()))?;
        let route = self.routes[section].get(name).ok_or_else(|| {
            format!(
                "DB2 receipt index {} has no {section} route for {name}",
                self.index.display()
            )
        })?;
        let (product, relative) =
            validate_route(route, self.allowed_products).ok_or_else(|| {
                format!(
                    "invalid DB2 receipt route for {name} in {}",
                    self.index.display()
                )
            })?;
        let path = self.root.join(relative);
        if !self.receipts.contains_key(&path) {
            let receipt = read_json(&path)?;
            self.receipts.insert(path.clone(), receipt);
        }
        stamp(&self.receipts[&path], product, table)
            .ok_or_else(|| format!("invalid DB2 table receipt for {name} in {}", path.display()))
    }
}

fn validate_route<'a>(route: &'a Value, allowed: &[&str]) -> Option<(&'a str, &'a Path)> {
    let product = route["product"]
        .as_str()
        .filter(|product| allowed.contains(product))?;
    let path = Path::new(route["receipt"].as_str()?);
    let allowed_location = path.starts_with("db2") || path.starts_with("provenance/db2-migration");
    (allowed_location
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        && path.file_name()? == "receipt.json")
        .then_some((product, path))
}

struct TableStamp {
    key: String,
    csv_sha256: String,
}

fn stamp(receipt: &Value, product: &str, table: &Path) -> Option<TableStamp> {
    let identity = &receipt["identity"];
    if identity["product"].as_str()? != product {
        return None;
    }
    let build = identity["build"]
        .as_str()
        .filter(|build| valid_build(build))?;
    let build_key = identity["build_key"]
        .as_str()
        .filter(|key| is_hex(key, 32))?;
    let table_name = table.file_stem()?.to_str()?;
    let sha = receipt["tables"][table_name]["csv_sha256"]
        .as_str()
        .filter(|sha| is_hex(sha, 64))?;
    Some(TableStamp {
        key: format!("db2/{product}/{build}/{build_key}/{sha}/{table_name}.csv"),
        csv_sha256: sha.to_owned(),
    })
}

/// Open the exact CSV and authenticate it before giving the reader access to bytes.
pub(crate) fn open_routed_csv(path: &Path) -> io::Result<File> {
    if let Some(catalog) = runtime_catalog(path) {
        let table = path.strip_prefix(catalog).expect("ancestor of the CSV");
        let receipts = TableReceipts::for_catalog(catalog).map_err(io::Error::other)?;
        return open_verified_csv(path, receipts, table, "tables");
    }
    File::open(path)
}

/// Open a root-level Retail projection using the index's alias map.
pub(crate) fn open_retail_alias(path: &Path) -> io::Result<File> {
    let (Some(root), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a DB2 CSV alias path",
        ));
    };
    let receipts = TableReceipts::retail(root).map_err(io::Error::other)?;
    open_verified_csv(path, receipts, Path::new(name), "aliases")
}

fn open_verified_csv(
    path: &Path,
    mut receipts: TableReceipts<'_>,
    table: &Path,
    section: &str,
) -> io::Result<File> {
    let stamp = receipts.stamp(table, section).map_err(io::Error::other)?;
    let mut file = File::open(path)?;
    verify_csv_sha256(&mut file, path, &stamp.csv_sha256)?;
    Ok(file)
}

fn runtime_catalog(path: &Path) -> Option<&Path> {
    if path.extension().is_none_or(|ext| ext != "csv") {
        return None;
    }
    path.ancestors()
        .skip(1)
        .find(|dir| dir.ends_with(RETAIL_DB2_DIR) || dir.ends_with(FOREVER_DB2_DIR))
}

fn verify_csv_sha256(file: &mut File, path: &Path, expected: &str) -> io::Result<()> {
    let mut digest = Sha256::new();
    io::copy(file, &mut digest)?;
    let actual = format!("{:x}", digest.finalize());
    if !actual.eq_ignore_ascii_case(expected) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "DB2 CSV {}: SHA-256 differs from routed receipt (expected {expected}, got {actual})",
                path.display(),
            ),
        ));
    }
    file.rewind()
}

fn valid_build(build: &str) -> bool {
    let parts = build.split('.');
    parts.clone().count() == 4
        && parts
            .into_iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn is_hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Pair each routed receipt key with the runtime CSV path.
pub(crate) fn read_table_sources(
    catalog: &Path,
    tables: &[&str],
) -> Result<Vec<(String, PathBuf)>, String> {
    let mut receipts = TableReceipts::for_catalog(catalog)?;
    tables
        .iter()
        .map(|table| {
            let name = format!("{table}.csv");
            Ok((
                receipts.key(Path::new(&name), "tables")?,
                catalog.join(name),
            ))
        })
        .collect()
}

pub(crate) fn namespace(keys: &[String]) -> String {
    let mut hash = Sha256::new();
    for key in keys {
        hash.update(key.as_bytes());
        hash.update([0]);
    }
    format!("{:x}", hash.finalize())
}
