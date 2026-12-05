use std::{
    fs,
    path::{Path, PathBuf},
};

use super::assets::LightingCatalog;

#[test]
fn db2_follow_install_light_skybox_named_columns_accept_current_export() {
    let root = std::env::temp_dir().join(format!("db2-follow-skybox-{}", std::process::id()));
    let catalog = root.join("db2/active");
    fs::create_dir_all(&catalog).unwrap();
    let path = catalog.join("LightSkybox.csv");
    fs::write(&path, "ID,Name,Flags,SkyboxFileDataID,CelestialSkyboxFileDataID\n683,\"sky, authored\",3,7345733,0\n").unwrap();
    crate::routed_db2_fixture::write_routes(&root, &catalog, "wow", "12.1.5.70448");
    let parameters = std::collections::HashMap::from([(12, 683)]);
    let skyboxes = super::assets::read_light_skyboxes(&path, &parameters).unwrap();
    assert_eq!(skyboxes[&12], (7345733, 3));
    fs::write(
        &path,
        "ID,Name,Flags,SkyboxFileDataID\n683,sky,invalid,7345733\n",
    )
    .unwrap();
    crate::routed_db2_fixture::write_routes(&root, &catalog, "wow", "12.1.5.70448");
    assert!(
        super::assets::read_light_skyboxes(&path, &parameters)
            .unwrap_err()
            .contains("invalid")
    );
    fs::remove_dir_all(root).unwrap();
}

struct LightingFixture(PathBuf);

impl LightingFixture {
    fn new(name: &str) -> Self {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let root =
            std::env::temp_dir().join(format!("zephras-lighting-{name}-{}", std::process::id()));
        copy_retail_fixture(&source, &root);
        write_forever_fixture(&source, &root.join("db2/forever"));
        use crate::routed_db2_fixture::{write_routes, write_routes_with_aliases};
        write_routes_with_aliases(
            &root,
            &root.join("db2/active"),
            "wow",
            "12.1.5.70448",
            &[
                "Light.csv",
                "LightData.csv",
                "ZoneLight.csv",
                "ZoneLightPoint.csv",
            ],
        );
        write_routes(&root, &root.join("db2/forever"), "wowf", "1.60.1.71139");
        Self(root)
    }
}

impl Drop for LightingFixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn copy_retail_fixture(source: &Path, root: &Path) {
    fs::create_dir_all(root.join("db2/active")).unwrap();
    fs::create_dir_all(root.join("db2/forever")).unwrap();
    for directory in ["models", "textures"] {
        std::os::unix::fs::symlink(source.join(directory), root.join(directory)).unwrap();
    }
    for table in ["Light", "LightData", "ZoneLight", "ZoneLightPoint"] {
        fs::copy(
            source.join(format!("{table}.csv")),
            root.join(format!("{table}.csv")),
        )
        .unwrap();
    }
    for table in ["LightParams", "LightSkybox", "Map"] {
        let relative = format!("db2/active/{table}.csv");
        fs::copy(source.join(&relative), root.join(&relative)).unwrap();
    }
}

fn write_forever_fixture(source: &Path, forever: &Path) {
    let maps = "ID,Directory,MapName_lang,WdtFileDataID,LoadingScreenID,AreaTableID\n\
        0,Azeroth,Forever Azeroth,1,4,0\n\
        2991,2991,Zephras Isle,7198644,687,0\n";
    fs::write(forever.join("Map.csv"), maps).unwrap();
    let light = fs::read_to_string(source.join("Light.csv")).unwrap();
    let header = light.lines().next().unwrap();
    // Same LightParams ID as retail deliberately tests product namespace isolation.
    fs::write(forever.join("Light.csv"), format!("{header}\n1,0,0,0,0,0,2991,12,12,12,12,12,12,0,0\n2,0,0,0,0,0,0,12,12,12,12,12,12,0,0\n")).unwrap();
    let data = fs::read_to_string(source.join("LightData.csv")).unwrap();
    fs::write(forever.join("LightData.csv"), encode_green_keyframes(&data)).unwrap();
    fs::write(forever.join("LightParams.csv"), "ID,WaterShallowAlpha,WaterDeepAlpha,OceanShallowAlpha,OceanDeepAlpha,Flags,LightSkyboxID\n12,0.5,1,0.75,1,4,683\n").unwrap();
    fs::write(
        forever.join("LightSkybox.csv"),
        "ID,Flags,SkyboxFileDataID,CelestialSkyboxFileDataID\n683,3,7345733,0\n",
    )
    .unwrap();
    for table in ["ZoneLight", "ZoneLightPoint"] {
        fs::copy(
            source.join(format!("{table}.csv")),
            forever.join(format!("{table}.csv")),
        )
        .unwrap();
    }
}

fn encode_green_keyframes(data: &str) -> String {
    let mut lines = data.lines();
    let header = lines.next().unwrap();
    let columns: Vec<_> = header.split(',').collect();
    let params = columns
        .iter()
        .position(|name| *name == "LightParamID")
        .unwrap();
    let top = columns
        .iter()
        .position(|name| *name == "SkyTopColor")
        .unwrap();
    let rows: Vec<_> = lines
        .filter_map(|line| {
            let mut row: Vec<_> = line.split(',').collect();
            if row[params] != "12" {
                return None;
            }
            row[top] = "4278255360"; // Authored ARGB green.
            Some(row.join(","))
        })
        .collect();
    format!("{header}\n{}\n", rows.join("\n"))
}

#[test]
fn forever_lighting_samples_zephras_without_changing_retail() {
    let fixture = LightingFixture::new("isolation");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let before = LightingCatalog::read(&source)
        .unwrap()
        .sample(0, [-8977.593, -179.765, 81.042], 1440.0)
        .unwrap();
    let catalog = LightingCatalog::read(&fixture.0).unwrap();
    let zephras = catalog
        .sample(2991, [2933.3333, 1333.3333, 746.1154], 1440.0)
        .unwrap();
    assert_eq!(zephras.sky.sky_top, [0.0, 1.0, 0.0]);
    assert_eq!(zephras.skyboxes.len(), 1);
    assert_eq!(zephras.skyboxes[0].fdid, 7345733);
    assert_eq!(zephras.skyboxes[0].flags, 3);
    let after = catalog
        .sample(0, [-8977.593, -179.765, 81.042], 1440.0)
        .unwrap();
    assert_eq!(format!("{:?}", before.sky), format!("{:?}", after.sky));
    assert_eq!(before.retail, after.retail);
    assert_eq!(before.fog, after.fog);
    assert_eq!(before.water, after.water);
    assert_eq!(before.skyboxes, after.skyboxes);
    assert_eq!(before.planets, after.planets);
    assert_eq!(before.stars_alpha, after.stars_alpha);
}

#[test]
fn forever_lighting_missing_keyframes_fails_without_retail_substitution() {
    let fixture = LightingFixture::new("missing");
    fs::remove_file(fixture.0.join("db2/forever/LightData.csv")).unwrap();
    let catalog = LightingCatalog::read(&fixture.0).unwrap();
    let sample = catalog.sample(2991, [2933.3333, 1333.3333, 746.1154], 1440.0);
    let error = match sample {
        Ok(_) => panic!("missing Forever keyframes silently took retail lighting"),
        Err(error) => error,
    };
    assert!(error.contains("db2/forever/LightData.csv"), "{error}");
    assert!(catalog.sample(0, [0.0; 3], 1440.0).is_ok());
}

#[test]
fn storm_weather_mixes_elwynns_storm_light_params_over_its_clear_ones() {
    // Goldshire, inside Elwynn's Light 12786: Clear LightParams 6080, Storm 5456 (six
    // authored LightData keyframes), at 12:00.
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let catalog = LightingCatalog::read(&source).unwrap();
    let goldshire = [-9465.52, 74.01, 56.78];
    let clear = catalog.sample(0, goldshire, 1440.0).unwrap();
    let calm = catalog.sample_weather(0, goldshire, 1440.0, 0.0).unwrap();
    assert_eq!(format!("{:?}", clear.sky), format!("{:?}", calm.sky));
    assert_eq!(clear.retail, calm.retail);
    assert_eq!(clear.fog, calm.fog);

    let storm = catalog.sample_weather(0, goldshire, 1440.0, 1.0).unwrap();
    let half = catalog.sample_weather(0, goldshire, 1440.0, 0.5).unwrap();
    assert_ne!(storm.sky.sky_top, clear.sky.sky_top);
    assert_ne!(storm.retail.direct, clear.retail.direct);
    for channel in 0..3 {
        let (low, high) = (
            clear.sky.sky_top[channel].min(storm.sky.sky_top[channel]),
            clear.sky.sky_top[channel].max(storm.sky.sky_top[channel]),
        );
        let mixed = half.sky.sky_top[channel];
        assert!(
            low - 1e-6 <= mixed && mixed <= high + 1e-6,
            "{mixed} not in {low}..{high}"
        );
    }
    // The storm keeps the clear sky's bodies; only colours and fog change.
    assert_eq!(storm.planets, clear.planets);
    assert_eq!(storm.skyboxes, clear.skyboxes);
}
