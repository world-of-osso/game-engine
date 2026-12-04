use std::collections::HashMap;
use std::path::Path;

use crate::helmet_geoset_data::{HelmetGeosetRule, load_helmet_geoset_rules};

/// FNV-1a over every visibility ID and its rules in authored row order.
fn fingerprint(rules: &HashMap<u32, Vec<HelmetGeosetRule>>) -> u64 {
    let mut ids: Vec<_> = rules.keys().copied().collect();
    ids.sort_unstable();
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |value: u32| {
        for byte in value.to_le_bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    };
    for id in ids {
        mix(id);
        for rule in &rules[&id] {
            mix(rule.race_id.into());
            mix(rule.race_bit_selection);
            mix(rule.hide_geoset_group.into());
        }
    }
    hash
}

#[test]
fn forever_npc_gear_helmet_rules_preserve_retail_visibility_groups() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("forever-helmet-{}", std::process::id()));
    if fixture.exists() {
        std::fs::remove_dir_all(&fixture).unwrap();
    }
    std::fs::create_dir_all(fixture.join("db2/forever")).unwrap();
    std::fs::create_dir_all(fixture.join("db2/active")).unwrap();
    let active_csv = fixture.join("db2/active/HelmetGeosetData.csv");
    std::os::unix::fs::symlink(
        source
            .join("db2/active/HelmetGeosetData.csv")
            .canonicalize()
            .unwrap(),
        &active_csv,
    )
    .unwrap();
    std::fs::write(fixture.join("db2/HelmetGeosetData.db2"), b"stale raw table").unwrap();
    std::fs::write(fixture.join("db2/forever/HelmetGeosetData.csv"), "ID,RaceID,HideGeosetGroup,RaceBitSelection,HelmetGeosetVisDataID\n1,95,2,0,2000000000\n2,95,44,0,2000000000\n3,95,99,0,245\n").unwrap();
    use crate::routed_db2_fixture::write_routes;
    write_routes(&fixture, &fixture.join("db2/active"), "wow", "12.1.5.70448");
    write_routes(
        &fixture,
        &fixture.join("db2/forever"),
        "wowf",
        "1.60.1.71139",
    );
    let rules = load_helmet_geoset_rules(&fixture).unwrap();
    let retail_rules = crate::helmet_geoset_data::load_helmet_rules_csv(&active_csv).unwrap();
    assert_eq!(rules[&245], retail_rules[&245]);
    assert_eq!(
        rules.get(&2000000000),
        Some(&vec![
            HelmetGeosetRule {
                race_id: 95,
                hide_geoset_group: 2,
                race_bit_selection: 0
            },
            HelmetGeosetRule {
                race_id: 95,
                hide_geoset_group: 44,
                race_bit_selection: 0
            },
        ])
    );
    std::fs::remove_file(&active_csv).unwrap();
    let error = load_helmet_geoset_rules(&fixture).unwrap_err();
    assert!(error.contains(&active_csv.display().to_string()), "{error}");
    std::fs::remove_dir_all(fixture).unwrap();
}

#[test]
fn authored_helmet_rules_group_every_row_by_visibility_id() {
    let data_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let started = std::time::Instant::now();
    let rules = load_helmet_geoset_rules(&data_root).unwrap();
    // Loaded for character previews; keep a bounded linear read of the complete active export.
    let elapsed = started.elapsed();
    assert!(elapsed.as_millis() < 2000, "helmet rules took {elapsed:?}");
    assert_eq!(rules.len(), 129);
    assert_eq!(rules.values().map(Vec::len).sum::<usize>(), 19336);
    assert_eq!(
        rules[&245],
        [
            HelmetGeosetRule {
                race_id: 75,
                race_bit_selection: 0,
                hide_geoset_group: 2
            },
            HelmetGeosetRule {
                race_id: 75,
                race_bit_selection: 0,
                hide_geoset_group: 44
            },
        ]
    );
    assert_eq!(fingerprint(&rules), 0x9efa_fee2_3206_2ee8);
}
