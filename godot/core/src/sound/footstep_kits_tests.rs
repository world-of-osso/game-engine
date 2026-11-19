use super::*;
use std::sync::OnceLock;

fn data() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/db2/active")
}

fn catalog() -> &'static FootstepKits {
    static CATALOG: OnceLock<FootstepKits> = OnceLock::new();
    CATALOG.get_or_init(|| FootstepKits::read(&data()).expect("Retail DB2 footstep joins"))
}

#[test]
fn human_grass_dirt_and_splash_use_their_authored_kits() {
    let human = VoiceSource::Player { race: 1, sex: 0 };
    let catalog = catalog();
    let grass = catalog
        .select(human, 5, false)
        .expect("Human grass footstep");
    assert_eq!(
        (grass.id, grass.min_distance, grass.cutoff),
        (42567, 2.0, 30.0)
    );
    assert_eq!(grass.files.len(), 19);
    assert_eq!(grass.files[0].fdid, 1010927);
    let settings = SoundOptionsFile {
        master_volume: 0.25,
        effects_volume: 0.8,
        ..Default::default()
    };
    assert!((grass.gain(&grass.files[0], &settings) - 0.04).abs() < 1e-6);
    assert_eq!(grass.pitch(0.0), grass.pitch(1.0)); // kit has fields but no pitch variation flag
    assert_eq!(catalog.select(human, 5, true).unwrap().id, 42787);
    assert_eq!(catalog.select(human, 8, false).unwrap().id, 43088); // authored soggy, not rain
    assert_eq!(catalog.select(human, 255, false).unwrap().id, 42565); // TerrainType 0 retry
}

#[test]
fn kit_and_nonunity_entry_volume_and_mute_compose() {
    // Real SoundKit 42560 / SoundKitEntry 90498, chosen because the Human step entries are unity.
    let kits = read_kits(&data(), &HashSet::from([42560])).unwrap();
    let sound = &kits[&42560];
    let file = sound
        .files
        .iter()
        .find(|file| file.fdid == 1018940)
        .unwrap();
    let settings = SoundOptionsFile {
        master_volume: 0.5,
        effects_volume: 0.75,
        ..Default::default()
    };
    assert!((sound.gain(file, &settings) - 0.058125).abs() < 1e-6);
    assert_eq!(
        sound.gain(
            file,
            &SoundOptionsFile {
                muted: true,
                ..settings
            }
        ),
        0.0
    );
}
