use super::*;

#[test]
fn defined_items_copy_their_template_entries_with_their_own_fields() {
    let items = defined_items().unwrap();
    let names: Vec<&str> = items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, ["Spinach Seeds", "Spinach", "Spinach Soufflé"]);
    assert!(items.iter().all(|item| item.id > 287_078));

    let mut catalog = ItemCatalog::default();
    // Herb Baked Egg 6888 (ItemSparse 12.1.5.70448): the soufflé's template.
    for (id, name) in [
        (79102, "Green Cabbage Seeds"),
        (74840, "Green Cabbage"),
        (6888, "Herb Baked Egg"),
    ] {
        catalog.insert(
            id,
            ItemCatalogEntry {
                name: name.into(),
                item_level: 1,
                required_level: 1,
                expansion_id: 0,
                ..Default::default()
            },
        );
    }
    add_defined_items(&mut catalog).unwrap();
    let souffle = catalog.get(9_000_003).unwrap();
    assert_eq!(souffle.name, "Spinach Soufflé");
    assert_eq!((souffle.class_id, souffle.subclass_id), (0, 5));
    assert_eq!(
        (souffle.quality, souffle.stackable, souffle.sell_price),
        (1, 20, 60)
    );
    assert_eq!(catalog.icon_fdid(9_000_003), Some(3_671_897));
    assert_eq!(
        souffle.description,
        "Light and fluffy, baked from eggs, milk and spinach."
    );
    assert_eq!((souffle.item_level, souffle.required_level), (1, 1));
    assert_eq!(catalog.icon_fdid(9_000_002), Some(237_424));
    assert_eq!(catalog.get(9_000_001).unwrap().stackable, 50);

    // Added twice, the defined IDs are taken.
    assert!(add_defined_items(&mut catalog).is_err());
    assert!(add_defined_items(&mut ItemCatalog::default()).is_err());
}
