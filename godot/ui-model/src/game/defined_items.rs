//! Survival server-defined items (game-server `crates/server-survival/data/
//! defined_items.tsv`, design survival-architecture "Item additions"): items the survival
//! mode has that Retail does not, such as Spinach and Spinach Soufflé. `defined_items.tsv`
//! here is an identical copy of the server's table. Each item is its template Retail
//! item's catalog entry with the table's name, class, quality, stack, sell price, icon and
//! description, as world.db serves it after `sql/defined_items.sql`.

use crate::item_catalog::{ItemCatalog, ItemCatalogEntry};

const TABLE: &str = include_str!("defined_items.tsv");
const HEADER: &str =
    "id\tname\ttemplate\tclass\tsubclass\tquality\tstack\tsell\tbuy\ticon\tdescription";

/// One row of the table: the item, its template and the fields it replaces.
#[derive(Clone, Debug, PartialEq)]
pub struct DefinedItem {
    pub id: u32,
    pub template: u32,
    pub name: String,
    pub class_id: u8,
    pub subclass_id: u8,
    pub quality: u8,
    pub stackable: u32,
    pub sell_price: u32,
    pub icon_fdid: u32,
    pub description: String,
}

fn number<T: std::str::FromStr>(field: &str, what: &str) -> Result<T, String>
where
    T::Err: std::fmt::Display,
{
    field
        .parse()
        .map_err(|error| format!("defined_items.tsv: {what} {field:?}: {error}"))
}

fn parse_row(line: &str) -> Result<DefinedItem, String> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [
        id,
        name,
        template,
        class,
        subclass,
        quality,
        stack,
        sell,
        _buy,
        icon,
        description,
    ] = fields[..]
    else {
        return Err(format!(
            "defined_items.tsv: {} fields, not 11: {line:?}",
            fields.len()
        ));
    };
    Ok(DefinedItem {
        id: number(id, "id")?,
        template: number(template, "template")?,
        name: name.to_string(),
        class_id: number(class, "class")?,
        subclass_id: number(subclass, "subclass")?,
        quality: number(quality, "quality")?,
        stackable: number(stack, "stack")?,
        sell_price: number(sell, "sell")?,
        icon_fdid: number(icon, "icon")?,
        description: description.to_string(),
    })
}

/// The table's items.
pub fn defined_items() -> Result<Vec<DefinedItem>, String> {
    let mut lines = TABLE
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'));
    if lines.next() != Some(HEADER) {
        return Err("defined_items.tsv: unexpected header".into());
    }
    lines.map(parse_row).collect()
}

/// Add the defined items to the Retail catalog, each from its template's entry. A Retail
/// item with a defined ID, or a missing template, is an error.
pub fn add_defined_items(catalog: &mut ItemCatalog) -> Result<(), String> {
    for item in defined_items()? {
        if catalog.get(item.id).is_some() {
            return Err(format!(
                "defined item {} {} is a Retail item",
                item.id, item.name
            ));
        }
        let template = catalog.get(item.template).cloned().ok_or_else(|| {
            format!(
                "defined item {} {}: template item {} is not in the catalog",
                item.id, item.name, item.template
            )
        })?;
        catalog.insert(
            item.id,
            ItemCatalogEntry {
                name: item.name,
                class_id: item.class_id,
                subclass_id: item.subclass_id,
                quality: item.quality,
                stackable: item.stackable,
                sell_price: item.sell_price,
                icon_fdid: item.icon_fdid,
                description: item.description,
                ..template
            },
        );
    }
    Ok(())
}

#[cfg(test)]
#[path = "defined_items_tests.rs"]
mod tests;
