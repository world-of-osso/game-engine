//! The RaidWarningFrame's sound (`SOUNDKIT.RAID_WARNING`) against the local DB2 exports and
//! its CASC copy.

use std::path::Path;

use game_engine_core::ui_sound_kits::{RAID_WARNING, ui_sound_kit};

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

/// SoundKit 8959 (VolumeFloat 0.699999988) and its one SoundKitEntry 9400 (FileDataID
/// 567397, `sound/interface/raidwarning.ogg`), copied from local CASC as an Ogg file.
#[test]
fn raid_warnings_play_the_raid_warning_kit() {
    let kit = row("SoundKit.csv", 8959);
    assert_eq!(kit[2], "0.699999988");
    let entry = row("SoundKitEntry.csv", 9400);
    assert_eq!((entry[1].as_str(), entry[2].as_str()), ("8959", "567397"));
    let sound = ui_sound_kit(RAID_WARNING).expect("RaidWarning SoundKit 8959");
    assert_eq!(sound.volume, 0.699_999_99);
    assert_eq!(sound.files, [567_397]);
    let ogg = std::fs::read(data().join("sounds/ui/567397.ogg")).expect("raid warning copied");
    assert_eq!(&ogg[..4], b"OggS");
}
