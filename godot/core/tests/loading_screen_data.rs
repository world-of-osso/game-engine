use std::path::Path;

use game_engine_core::{loading_screen_data::LoadingScreens, map_catalog::MapCatalog};

fn catalogs() -> (MapCatalog, LoadingScreens) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    (
        MapCatalog::read(&data).unwrap(),
        LoadingScreens::read(&data).unwrap(),
    )
}

#[test]
fn loading_screen_data_resolves_authored_map_and_coordinate_override() {
    let (maps, screens) = catalogs();
    let eastern_kingdoms = maps.by_directory("azeroth").unwrap();
    let stockade = maps.by_id(34).unwrap();
    let cases = [
        (eastern_kingdoms, [-8833.38, -671.83], 1498773),
        (eastern_kingdoms, [5000.0, -7000.0], 8195041),
        (stockade, [0.0, 0.0], 131870),
    ];
    for (map, point, fdid) in cases {
        let art = screens.for_destination(map, Some(point)).unwrap().unwrap();
        assert_eq!(art.file_data_id(1920.0 / 1080.0), Some(fdid));
        assert_eq!(art.file_data_id(2560.0 / 1080.0), Some(fdid));
    }
}

#[test]
fn loading_screen_data_uses_legacy_aspect_variants_and_modern_main_image() {
    let (maps, screens) = catalogs();
    let aspect = [4.0 / 3.0, 16.0 / 10.0, 16.0 / 9.0];
    // The active table has narrow-only, wide-16:9-only and modern MainImage rows.
    for (map_id, fdid) in [(34, 131870), (1669, 1719332), (2444, 4669853)] {
        let art = screens
            .for_destination(maps.by_id(map_id).unwrap(), None)
            .unwrap()
            .unwrap();
        assert_eq!(aspect.map(|a| art.file_data_id(a)), [Some(fdid); 3]);
    }
}
