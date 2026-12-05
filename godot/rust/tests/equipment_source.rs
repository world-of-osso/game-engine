#[path = "../../core/tests/support/routed_db2_fixture.rs"]
mod routed_db2_fixture;

use game_engine_core::outfit_data::OutfitData;
use game_engine_godot::equipment_appearance_data::*;
use shared::components::{EquipmentAppearance, EquipmentVisualSlot, EquippedAppearanceEntry};
use std::path::{Path, PathBuf};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn entry(slot: EquipmentVisualSlot, item_id: u32) -> EquippedAppearanceEntry {
    EquippedAppearanceEntry {
        definition_source: Some(shared::item_data::ItemDefinitionSource::Retail),
        slot,
        item_id: Some(item_id),
        display_info_id: None,
        inventory_type: 0,
        hidden: false,
    }
}

fn source_fixture(name: &str) -> PathBuf {
    let root = data_dir()
        .parent()
        .unwrap()
        .join("target")
        .join(format!("equipment-source-{}-{name}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    let forever = root.join("db2/forever");
    let retail = root.join("db2/active");
    std::fs::create_dir_all(forever.join("items")).unwrap();
    std::fs::create_dir_all(&retail).unwrap();
    let write = |dir: &Path, name: &str, text: &str| {
        std::fs::write(dir.join(format!("{name}.csv")), text).unwrap();
    };
    let display_header = "ID,ModelResourcesID_0,ModelResourcesID_1,ModelMaterialResourcesID_0,ModelMaterialResourcesID_1,GeosetGroup_0,GeosetGroup_1,GeosetGroup_2,GeosetGroup_3,GeosetGroup_4,GeosetGroup_5,HelmetGeosetVis_0,HelmetGeosetVis_1,GeosetGroupOverride,AttachmentGeosetGroup_0,AttachmentGeosetGroup_1,AttachmentGeosetGroup_2,AttachmentGeosetGroup_3,AttachmentGeosetGroup_4,AttachmentGeosetGroup_5,ModelType_0,ModelType_1\n";
    write(
        &root,
        "ItemModifiedAppearance",
        "ItemID,ItemAppearanceID\n25,10\n",
    );
    write(&root, "ItemAppearance", "ID,ItemDisplayInfoID\n10,1542\n");
    write(
        &root,
        "ItemDisplayInfoModelMatRes",
        "ID,MaterialResourcesID,TextureType,ModelIndex,ItemDisplayInfoID\n",
    );
    write(
        &root,
        "ItemDisplayInfo",
        &format!("{display_header}1542,7,0,8,0,1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0\n"),
    );
    write(
        &root,
        "ModelFileData",
        "FileDataID,ModelResourcesID\n111,7\n",
    );
    write(
        &root,
        "TextureFileData",
        "FileDataID,UsageType,MaterialResourcesID\n112,0,8\n",
    );
    write(
        &root,
        "ItemDisplayInfoMaterialRes",
        "ItemDisplayInfoID,ComponentSection,MaterialResourcesID\n1542,5,8\n",
    );
    // Owned and NPC Retail equipment read the active export.
    for name in [
        "ItemModifiedAppearance",
        "ItemAppearance",
        "ItemDisplayInfoModelMatRes",
        "ItemDisplayInfo",
        "ModelFileData",
        "TextureFileData",
        "ItemDisplayInfoMaterialRes",
    ] {
        let file = format!("{name}.csv");
        std::fs::copy(root.join(&file), retail.join(&file)).unwrap();
    }
    write(
        &forever.join("items"),
        "ItemModifiedAppearance",
        "ItemID,ItemAppearanceID,OrderIndex\n25,10,0\n",
    );
    write(
        &forever.join("items"),
        "ItemAppearance",
        "ID,ItemDisplayInfoID,DefaultIconFileDataID\n10,99,1\n",
    );
    write(
        &forever,
        "ItemDisplayInfo",
        &format!(
            "{display_header}99,7,0,8,0,4,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0\n1542,7,0,8,0,4,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0\n"
        ),
    );
    write(
        &forever,
        "ModelFileData",
        "FileDataID,ModelResourcesID\n211,7\n",
    );
    write(
        &forever,
        "TextureFileData",
        "FileDataID,UsageType,MaterialResourcesID\n212,0,8\n",
    );
    write(
        &forever,
        "ItemDisplayInfoMaterialRes",
        "ItemDisplayInfoID,ComponentSection,MaterialResourcesID\n99,5,8\n1542,5,8\n",
    );
    write(
        &forever,
        "HelmetGeosetData",
        "HelmetGeosetVisDataID,RaceID,HideGeosetGroup,RaceBitSelection\n",
    );
    for dir in [&retail, &forever] {
        write(
            dir,
            "ComponentModelFileData",
            "ID,GenderIndex,ClassID,RaceID,PositionIndex\n",
        );
        write(
            dir,
            "ComponentTextureFileData",
            "ID,GenderIndex,ClassID,RaceID\n",
        );
        write(
            dir,
            "ChrRaces",
            "ID,MaleTextureFallbackRaceID,MaleTextureFallbackSex,FemaleTextureFallbackRaceID,FemaleTextureFallbackSex,MaleModelFallbackRaceID,MaleModelFallbackSex,FemaleModelFallbackRaceID,FemaleModelFallbackSex\n",
        );
    }
    write(
        &retail,
        "ComponentModelFileData",
        "ID,GenderIndex,ClassID,RaceID,PositionIndex\n211,1,0,1,-1\n",
    );
    write(
        &retail,
        "ComponentTextureFileData",
        "ID,GenderIndex,ClassID,RaceID\n212,1,0,1\n",
    );
    write(
        &forever,
        "ComponentModelFileData",
        "ID,GenderIndex,ClassID,RaceID,PositionIndex\n211,0,0,1,-1\n",
    );
    write(
        &forever,
        "ComponentTextureFileData",
        "ID,GenderIndex,ClassID,RaceID\n212,0,0,1\n",
    );
    write(
        &retail,
        "HelmetGeosetData",
        "HelmetGeosetVisDataID,RaceID,HideGeosetGroup,RaceBitSelection\n",
    );
    write_retail_routes(&root);
    write_forever_routes(&root);
    root
}

fn write_retail_routes(root: &Path) {
    routed_db2_fixture::write_routes_with_aliases(
        root,
        &root.join("db2/active"),
        "wow",
        "12.1.5.70448",
        &["ItemDisplayInfoModelMatRes.csv"],
    );
}

fn write_forever_routes(root: &Path) {
    routed_db2_fixture::write_routes(root, &root.join("db2/forever"), "wowf", "1.60.1.71139");
}

fn forever_entry(slot: EquipmentVisualSlot) -> EquippedAppearanceEntry {
    EquippedAppearanceEntry {
        definition_source: Some(shared::item_data::ItemDefinitionSource::Forever70205),
        ..entry(slot, 25)
    }
}

#[test]
fn published_30_item_kit_has_exact_source_local_display_links_and_resource_closure() {
    let catalog = OutfitData::load(&data_dir());
    let forever = catalog.load_owned_forever_70205().unwrap();
    for (item, display) in [
        (35, 472),
        (876, 1680),
        (2092, 2704),
        (2101, 21328),
        (2504, 8104),
        (2512, 737993),
        (2947, 16754),
        (3661, 5010),
        (271655, 746654),
        (271658, 735341),
        (271659, 735343),
        (271661, 735345),
        (271662, 735348),
        (271663, 741962),
        (271665, 736800),
        (271666, 735350),
        (271668, 741946),
        (271669, 747883),
        (271671, 735353),
        (271672, 748219),
        (271673, 735355),
        (271674, 748124),
        (271675, 741960),
        (280399, 745574),
        (280400, 1839),
    ] {
        assert_eq!(
            forever.resolve_item_display_id(item).unwrap(),
            display,
            "item {item}"
        );
        for race in [95, 96] {
            for sex in [0, 1] {
                assert!(
                    forever
                        .try_resolve_display_info(display, race, sex)
                        .unwrap()
                        .is_some(),
                    "item {item}"
                );
            }
        }
    }
    for item in [117, 159, 4536, 4540, 6948] {
        assert!(
            forever.resolve_item_display_id(item).is_err(),
            "item {item} invented a display"
        );
    }
    let retail = catalog.load_owned_retail().unwrap();
    for (item, display) in [
        (25, 1542),
        (38, 5729),
        (39, 6050),
        (40, 6051),
        (2362, 18730),
    ] {
        assert_eq!(retail.resolve_item_display_id(item).unwrap(), display);
    }
    assert_eq!(
        retail.try_resolve_runtime_model(1542, 1, 0).unwrap(),
        Some((148132, [148134, 0, 0]))
    );
    assert_eq!(
        retail
            .try_resolve_display_info(6050, 1, 0)
            .unwrap()
            .unwrap()
            .item_textures,
        [(5, 157713), (6, 155104)]
    );
    assert_eq!(
        retail
            .try_resolve_display_info(6050, 1, 1)
            .unwrap()
            .unwrap()
            .item_textures,
        [(5, 157712), (6, 155103)]
    );
}

#[test]
fn owned_sources_resolve_distinct_displays_and_colliding_resource_groups() {
    let root = source_fixture("collision");
    let catalog = OutfitData::load(&root);
    let resolve = |entry| {
        resolve_equipment_appearance(
            &EquipmentAppearance {
                entries: vec![entry],
            },
            &catalog,
            1,
            0,
        )
        .unwrap()
    };
    let retail = resolve(entry(EquipmentVisualSlot::Legs, 25));
    let forever = resolve(forever_entry(EquipmentVisualSlot::Legs));
    assert_eq!(retail.runtime_models[0].fdid, 111);
    assert_eq!(retail.runtime_models[0].skin_fdids, [112, 0, 0]);
    assert_eq!(retail.outfit.item_textures, [(5, 112)]);
    assert!(retail.outfit.geoset_overrides.contains(&(11, 2)));
    assert_eq!(forever.runtime_models[0].fdid, 211);
    assert_eq!(forever.runtime_models[0].skin_fdids, [212, 0, 0]);
    assert_eq!(forever.outfit.item_textures, [(5, 212)]);
    assert!(forever.outfit.geoset_overrides.contains(&(11, 5)));
    let explicit = resolve(EquippedAppearanceEntry {
        display_info_id: Some(1542),
        ..forever_entry(EquipmentVisualSlot::Legs)
    });
    assert_eq!(explicit.runtime_models, forever.runtime_models);
    assert_eq!(explicit.outfit.item_textures, forever.outfit.item_textures);
    assert!(
        !root.join("cache").exists(),
        "owned lookup wrote the NPC cache"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn owned_mixed_sources_keep_body_geosets_in_each_display_namespace() {
    let root = source_fixture("mixed-body");
    let entries = vec![
        EquippedAppearanceEntry {
            display_info_id: Some(1542),
            ..forever_entry(EquipmentVisualSlot::Shirt)
        },
        entry(EquipmentVisualSlot::Legs, 25),
    ];
    let result = resolve_equipment_appearance(
        &EquipmentAppearance { entries },
        &OutfitData::load(&root),
        1,
        0,
    )
    .unwrap();
    assert!(result.outfit.geoset_overrides.contains(&(8, 5)));
    assert!(result.outfit.geoset_overrides.contains(&(11, 2)));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn owned_forever_missing_source_never_substitutes_retail() {
    let root = source_fixture("missing-source");
    std::fs::remove_dir_all(root.join("db2/forever")).unwrap();
    let result = resolve_equipment_appearance(
        &EquipmentAppearance {
            entries: vec![forever_entry(EquipmentVisualSlot::MainHand)],
        },
        &OutfitData::load(&root),
        1,
        0,
    );
    let error = result.unwrap_err();
    assert!(error.contains("forever"), "{error}");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn owned_item_requires_paired_definition_source_but_display_only_remains_legacy() {
    let root = source_fixture("pairing");
    game_engine_core::outfit_catalog_db::import_outfit_links_cache(&root).unwrap();
    let catalog = OutfitData::load(&root);
    let unpaired = EquippedAppearanceEntry {
        definition_source: None,
        ..entry(EquipmentVisualSlot::Legs, 25)
    };
    let error = resolve_equipment_appearance(
        &EquipmentAppearance {
            entries: vec![unpaired],
        },
        &catalog,
        1,
        0,
    )
    .unwrap_err();
    assert!(error.contains("definition source"), "{error}");
    let display_only = EquippedAppearanceEntry {
        definition_source: None,
        item_id: None,
        display_info_id: Some(1542),
        ..entry(EquipmentVisualSlot::Legs, 25)
    };
    let result = resolve_equipment_appearance(
        &EquipmentAppearance {
            entries: vec![display_only],
        },
        &catalog,
        1,
        0,
    )
    .unwrap();
    assert_eq!(result.runtime_models[0].fdid, 111);
    assert_eq!(result.outfit.item_textures, [(5, 112)]);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn owned_retail_missing_material_never_borrows_forever_group() {
    let root = source_fixture("missing-retail-material");
    std::fs::write(
        root.join("db2/active/TextureFileData.csv"),
        "FileDataID,UsageType,MaterialResourcesID\n",
    )
    .unwrap();
    write_retail_routes(&root);
    let result = resolve_equipment_appearance(
        &EquipmentAppearance {
            entries: vec![entry(EquipmentVisualSlot::Legs, 25)],
        },
        &OutfitData::load(&root),
        1,
        0,
    );
    let error = result.unwrap_err();
    assert!(error.contains("material resource 8"), "{error}");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn owned_forever_missing_item_never_substitutes_retail() {
    let root = source_fixture("missing-item");
    std::fs::write(
        root.join("db2/forever/items/ItemModifiedAppearance.csv"),
        "ItemID,ItemAppearanceID,OrderIndex\n",
    )
    .unwrap();
    write_forever_routes(&root);
    let result = resolve_equipment_appearance(
        &EquipmentAppearance {
            entries: vec![forever_entry(EquipmentVisualSlot::MainHand)],
        },
        &OutfitData::load(&root),
        1,
        0,
    );
    let error = result.unwrap_err();
    assert!(error.contains("resolve item 25 display"), "{error}");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn owned_forever_missing_material_never_substitutes_retail_group() {
    let root = source_fixture("missing-material");
    std::fs::write(
        root.join("db2/forever/TextureFileData.csv"),
        "FileDataID,UsageType,MaterialResourcesID\n",
    )
    .unwrap();
    write_forever_routes(&root);
    let result = resolve_equipment_appearance(
        &EquipmentAppearance {
            entries: vec![forever_entry(EquipmentVisualSlot::Legs)],
        },
        &OutfitData::load(&root),
        1,
        0,
    );
    let error = result.unwrap_err();
    assert!(error.contains("material resource 8"), "{error}");
    std::fs::remove_dir_all(root).unwrap();
}
