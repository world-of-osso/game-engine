use game_engine_core::map_catalog::MapCatalog;

#[test]
fn zephras_map_identity_joins_forever_without_replacing_retail() {
    let catalog = MapCatalog::parse(
        "ID,Directory,MapName_lang,WdtFileDataID,LoadingScreenID,AreaTableID\n0,Azeroth,Retail,775971,4,0\n",
        "ID,Directory,MapName_lang,WdtFileDataID,LoadingScreenID,AreaTableID\n0,Azeroth,Forever conflict,1,8,0\n2991,2991,Zephras Isle,7198644,687,0\n",
    ).unwrap();
    let map = catalog.by_directory("2991").unwrap();
    assert_eq!(map.id, 2991);
    assert_eq!(map.wdt_fdid, 7198644);
    assert_eq!(map.name, "Zephras Isle");
    assert_eq!(catalog.by_directory("AZEROTH").unwrap().wdt_fdid, 775971);
    assert_eq!(catalog.by_id(0).unwrap().name, "Retail");
    assert!(catalog.by_directory("missing").is_none());
}

#[test]
fn zephras_map_identity_reads_real_exports() {
    let catalog = MapCatalog::read(std::path::Path::new("data")).unwrap();
    assert_eq!(catalog.by_directory("2991").unwrap().wdt_fdid, 7198644);
    let stockade = catalog.by_directory("stormwindjail").unwrap();
    assert_eq!((stockade.id, stockade.area_table_id), (34, 717));
    assert_eq!(stockade.loading_screen_id, 194);
}
