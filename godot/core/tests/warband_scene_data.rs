#[path = "support/routed_db2_fixture.rs"]
pub mod routed_db2_fixture;

use std::path::Path;

use game_engine_core::warband_scene_data::{
    AtlasArt, read_atlas_art, read_authored_catalog, read_texture_kit_art,
};

#[test]
fn authored_adventurers_rest_records_preserve_camera_focus_and_primary_tile() {
    let data_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let catalog = read_authored_catalog(&data_root).expect("read authored Warband CSVs");
    let scene = catalog
        .scenes
        .iter()
        .find(|scene| scene.id == 1)
        .expect("Adventurer's Rest");

    assert_eq!(scene.name, "Adventurer's Rest");
    assert_eq!(scene.map_id, 2703);
    assert_eq!(scene.position, [-2982.99, 468.057, 455.523]);
    assert_eq!(scene.look_at, [-2985.54, 456.018, 454.399]);
    assert_eq!(scene.fov, 65.0);
    assert_eq!(scene.texture_kit, 5671);
    assert_eq!(scene.tile_coords(), (31, 37));
    assert_eq!(scene.map_name(), "2703");
    assert!(!catalog.scenes.iter().any(|scene| scene.id == 29));

    let first_slot = catalog
        .placements
        .iter()
        .find(|placement| {
            placement.scene_id == 1 && placement.slot_id == 0 && placement.is_character_slot()
        })
        .expect("authored character slot zero");
    assert_eq!(first_slot.id, 1);
    assert_eq!(first_slot.position, [-2981.82, 457.35, 452.826]);
    assert_eq!(first_slot.rotation, 108.0);
    let csv = std::fs::read_to_string(data_root.join("WarbandScenePlacementOption.csv")).unwrap();
    assert_eq!(catalog.placement_options.len(), csv.lines().count() - 1);
    let option = catalog
        .placement_options
        .iter()
        .find(|option| option.placement_id == 1 && option.layout_key == 4)
        .unwrap();
    assert_eq!(option.position, [-2982.40991, 458.520996, 452.890991]);
    assert_eq!(option.orientation, 108.0);
    assert_eq!(option.scale, 1.0);
}

#[test]
fn malformed_authored_option_reports_file_and_line() {
    let data_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let fixture = std::env::temp_dir().join(format!("warband-db2-{}", std::process::id()));
    std::fs::create_dir_all(&fixture).unwrap();
    for table in [
        "WarbandScene",
        "WarbandScenePlacement",
        "WarbandScenePlacementOption",
    ] {
        std::fs::copy(
            data_root.join(format!("{table}.csv")),
            fixture.join(format!("{table}.csv")),
        )
        .unwrap();
    }
    let path = fixture.join("WarbandScenePlacementOption.csv");
    let csv = std::fs::read_to_string(&path).unwrap();
    let mut lines: Vec<String> = csv.lines().map(str::to_string).collect();
    let index = lines[0]
        .split(',')
        .position(|name| name == "WarbandScenePlacementID")
        .unwrap();
    let mut fields: Vec<String> = lines[1].split(',').map(str::to_string).collect();
    fields[index] = "invalid".into();
    lines[1] = fields.join(",");
    std::fs::write(&path, lines.join("\n")).unwrap();
    let active = fixture.join("db2/active");
    std::fs::create_dir_all(&active).unwrap();
    routed_db2_fixture::write_routes_with_aliases(
        &fixture,
        &active,
        "wow",
        "12.1.5.70448",
        &[
            "WarbandScene.csv",
            "WarbandScenePlacement.csv",
            "WarbandScenePlacementOption.csv",
        ],
    );
    let error = read_authored_catalog(&fixture).unwrap_err();
    std::fs::remove_dir_all(&fixture).unwrap();
    assert!(
        error.contains("WarbandScenePlacementOption.csv:2:"),
        "{error}"
    );
    assert!(error.contains("WarbandScenePlacementID"), "{error}");
}

#[test]
fn missing_authored_catalog_is_an_error_not_an_empty_selection() {
    let absent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nonexistent-warband-fixture");
    let error = read_authored_catalog(&absent).expect_err("missing CSV must fail");
    assert!(error.contains("WarbandScene.csv"), "{error}");
}

/// Retail `CampSiteTemplate` calls `Icon:SetAtlas(warbandSceneInfo.textureKit)`: the scene's
/// `UiTextureKit.KitPrefix` is the atlas element drawn on its campsite card.
#[test]
fn every_listed_campsite_resolves_its_texture_kit_atlas_art() {
    let data_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let catalog = read_authored_catalog(&data_root).expect("read authored Warband CSVs");
    let kits: Vec<u32> = catalog
        .scenes
        .iter()
        .map(|scene| scene.texture_kit)
        .collect();
    let art = read_texture_kit_art(&data_root, &kits).expect("read texture kit atlas tables");

    for scene in &catalog.scenes {
        let art = art
            .get(&scene.texture_kit)
            .unwrap_or_else(|| panic!("scene {} ({}) has no kit art", scene.id, scene.name));
        let texture = data_root.join(format!("textures/{}.blp", art.fdid));
        assert!(
            texture.is_file(),
            "{} missing for {}",
            texture.display(),
            scene.name
        );
        let [left, right, top, bottom] = art.tex_coords;
        assert!(
            (0.0..right).contains(&left) && right <= 1.0,
            "{}: {art:?}",
            scene.name
        );
        assert!(
            (0.0..bottom).contains(&top) && bottom <= 1.0,
            "{}: {art:?}",
            scene.name
        );
    }

    // campcollection-bg-image5..8 members on UiTextureAtlas 3086 (FDID 6375814, 1024x1024).
    for (scene_id, name, [left, right, top, bottom]) in [
        (25, "Gallagio Grand Gallery", [1.0, 215.0, 176.0, 349.0]),
        (
            119,
            "The Fate of the Devoured",
            [217.0, 431.0, 176.0, 349.0],
        ),
        (145, "Razorwind Shores", [433.0, 647.0, 176.0, 349.0]),
        (146, "Founder's Point", [649.0, 863.0, 176.0, 349.0]),
    ] {
        let scene = catalog
            .scenes
            .iter()
            .find(|scene| scene.id == scene_id)
            .unwrap_or_else(|| panic!("listed campsite {name}"));
        assert_eq!(scene.name, name);
        let expected = AtlasArt {
            fdid: 6_375_814,
            tex_coords: [left / 1024.0, right / 1024.0, top / 1024.0, bottom / 1024.0],
        };
        assert_eq!(art.get(&scene.texture_kit), Some(&expected), "{name}");
    }
}

#[test]
fn missing_texture_kit_table_is_an_error() {
    let absent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nonexistent-warband-fixture");
    let error = read_texture_kit_art(&absent, &[5743]).expect_err("missing CSV must fail");
    assert!(error.contains("UiTextureKit.csv"), "{error}");
}

#[test]
fn atlas_names_resolve_to_their_scale_one_members() {
    let data_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let art = read_atlas_art(
        &data_root,
        &[
            "UI-CastingBar-Pip",
            "ui-castingbar-pip-red",
            "nameplates-InterruptShield",
        ],
    )
    .expect("read atlas tables");
    // Member of the same name in UiTextureAtlas 1942 (512x256).
    assert_eq!(
        art["ui-castingbar-pip"],
        AtlasArt {
            fdid: 4505182,
            tex_coords: [1.0 / 512.0, 7.0 / 512.0, 151.0 / 256.0, 181.0 / 256.0],
        }
    );
    // No member named after the element: its 6x30 `-1x_red`, not the 10x60 `-2x_red`.
    assert_eq!(
        art["ui-castingbar-pip-red"],
        AtlasArt {
            fdid: 4549775,
            tex_coords: [1009.0 / 1024.0, 1015.0 / 1024.0, 69.0 / 512.0, 99.0 / 512.0],
        }
    );
    assert_eq!(art["nameplates-interruptshield"].fdid, 1300837);
    assert!(read_atlas_art(&data_root, &["no-such-atlas"]).is_err());
}
