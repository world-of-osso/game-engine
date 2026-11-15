//! Survival mode sound kits against the local DB2 exports and CASC copies.

use std::path::Path;

use game_engine_core::survival_sounds::HORDE_MOAN;

fn data() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/data"))
}

/// The CSV row of `table` whose first column is `id`.
fn row(table: &str, id: u32) -> Vec<String> {
    let path = data().join("db2/active").join(table);
    let text = std::fs::read_to_string(&path).expect("DB2 export reads");
    text.lines()
        .map(|line| line.split(',').map(str::to_owned).collect::<Vec<_>>())
        .find(|fields| fields[0] == id.to_string())
        .unwrap_or_else(|| panic!("{table} has no row {id}"))
}

/// SoundKit 1472 (VolumeFloat 0.689999998) and its one SoundKitEntry 2164 (FileDataID
/// 565186, `zombiepreaggro.ogg`), copied from local CASC as an Ogg file.
#[test]
fn horde_moan_is_the_zombie_pre_aggro_kit() {
    let kit = row("SoundKit.csv", 1472);
    assert_eq!(kit[2], "0.689999998");
    assert_eq!(HORDE_MOAN.id, 1472);
    assert_eq!(HORDE_MOAN.volume, 0.689999998);
    let entry = row("SoundKitEntry.csv", 2164);
    assert_eq!((entry[1].as_str(), entry[2].as_str()), ("1472", "565186"));
    assert_eq!(HORDE_MOAN.files, [565186]);
    let ogg = std::fs::read(data().join("sounds/565186.ogg")).expect("moan copied");
    assert_eq!(&ogg[..4], b"OggS");
}
