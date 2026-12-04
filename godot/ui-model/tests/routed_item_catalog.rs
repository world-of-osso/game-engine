#[path = "../../core/tests/support/routed_db2_fixture.rs"]
mod routed_db2_fixture;

use game_engine_ui_model::item_catalog::load_item_catalog;
use std::fs;

#[test]
fn item_catalog_refuses_changed_sparse_rows_before_decoding() {
    let root = std::env::temp_dir().join(format!("routed-item-catalog-{}", std::process::id()));
    let active = root.join("db2/active");
    fs::create_dir_all(&active).unwrap();
    fs::write(
        active.join("Item.csv"),
        "ID,ClassID,SubclassID,IconFileDataID,SheatheType\n6948,15,0,134414,0\n",
    )
    .unwrap();
    let sparse = active.join("ItemSparse.csv");
    fs::write(&sparse, "ID,Display_lang\n6948,Hearthstone\n").unwrap();
    routed_db2_fixture::write_routes(&root, &active, "wow", "12.1.5.70961");
    fs::write(sparse, "ID,Display_lang\n6948,Wrongstone!\n").unwrap();

    let error = load_item_catalog(&active).unwrap_err();
    assert!(
        error.contains("db2/active/ItemSparse.csv") && error.contains("SHA-256"),
        "{error}"
    );
    fs::remove_dir_all(root).unwrap();
}
