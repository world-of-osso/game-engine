#[path = "support/routed_db2_fixture.rs"]
mod routed_db2_fixture;

use std::{
    fs,
    path::{Path, PathBuf},
};

use game_engine_core::{
    creature_display_cache::import_creature_display_cache,
    creature_display_data::{NpcNameplateAnchor, query_display},
    m2,
};
use rusqlite::{Connection, OpenFlags};

#[test]
fn real_npc_nameplate_heights_use_player_name_before_the_box() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let private = PrivateCatalog::new(&data);
    let catalog = private.open();
    // Entry → display comes from content_creature_template_model. These are the
    // bind-pose heights at instance scale 1; the live anchor follows the posed bone.
    let cases = [
        ("Wretched Ghoul", 829, 1_574_421, 1.975_13),
        ("Rotting Dead", 1200, 1_888_300, 2.361_11),
        ("Stitched Horror", 1693, 1_598_184, 5.497_55),
        ("Kobold Vermin", 10913, 1_139_464, 1.224_10),
    ];
    for (name, id, fdid, expected_height) in cases {
        let display = query_display(&catalog, id).unwrap().unwrap();
        assert_eq!(display.model_fdid, fdid, "{name} display {id}");
        let model = read_model(&data.join("models"), fdid);
        assert_eq!(
            display.nameplate_anchor(&model),
            NpcNameplateAnchor::PlayerName,
            "{name}"
        );
        let [_, _, bind_z] = m2::above_character_position(&model).unwrap();
        let display_scale = display.scale_milli as f32 / 1000.0;
        let world_height = bind_z * display_scale;
        assert_height(world_height, expected_height, name);
        println!("{name} display {id}: PlayerName (18), {world_height:.5} yd in bind pose");
    }
}

#[test]
fn real_npc_nameplate_fallback_uses_the_box_or_object_scale() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let private = PrivateCatalog::new(&data);
    let catalog = private.open();
    let boxed = query_display(&catalog, 16990).unwrap().unwrap();
    let no_box = query_display(&catalog, 17010).unwrap().unwrap();
    let boxed_model = read_model(&data.join("models"), boxed.model_fdid);
    let no_box_model = read_model(&data.join("models"), no_box.model_fdid);
    assert!(m2::above_character_position(&boxed_model).is_none());
    assert!(m2::above_character_position(&no_box_model).is_none());

    // Display 16990: scale 1.5; CMD 2306 has min Z -0.448078 and max Z 2.109535.
    let NpcNameplateAnchor::ModelHeight(height) = boxed.nameplate_anchor(&boxed_model) else {
        panic!("Display 16990 has attachment 18 absent and a valid DB2 box");
    };
    let world_height = height * boxed.scale_milli as f32 / 1000.0;
    assert_height(world_height, 4.028_24, "display 16990");
    println!("Display 16990: DB2 box height, {world_height:.5} yd");

    // Display 17010: scale 0.1; CMD 2307 has an inverted box. Ignore the display scale.
    let NpcNameplateAnchor::ObjectHeight(height) = no_box.nameplate_anchor(&no_box_model) else {
        panic!("Display 17010 has attachment 18 absent and an inverted DB2 box");
    };
    assert_height(height, 1.05, "display 17010");
    println!("Display 17010: object height, {height:.5} yd at instance scale 1");
}

fn assert_height(actual: f32, expected: f32, label: &str) {
    assert!(
        (actual - expected).abs() < 0.000_01,
        "{label}: anchor at {actual} yd, expected {expected} yd"
    );
}

fn read_model(models: &Path, fdid: u32) -> m2::Model {
    let bytes = fs::read(models.join(format!("{fdid}.m2"))).unwrap();
    let assets = m2::parse_asset_references(&bytes).unwrap();
    let skin = fs::read(models.join(format!("{}.skin", assets.skin_fdids[0]))).unwrap();
    m2::parse_model(&bytes, &skin).unwrap()
}

/// Import the real display/model CSV pair without writing to the shared data tree.
struct PrivateCatalog(PathBuf);

impl PrivateCatalog {
    fn new(data: &Path) -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let private =
            Self(std::env::temp_dir().join(format!("npc-anchor-{}-{id}", std::process::id())));
        let retail = private.0.join("db2/active");
        fs::create_dir_all(&retail).unwrap();
        for name in ["CreatureDisplayInfo.csv", "CreatureModelData.csv"] {
            fs::copy(data.join("db2/active").join(name), retail.join(name)).unwrap();
        }
        fs::write(
            retail.join("SpellShapeshiftForm.csv"),
            "ID,CreatureDisplayID\n",
        )
        .unwrap();
        fs::write(retail.join("ChrModel.csv"), "ID,DisplayID\n").unwrap();
        routed_db2_fixture::write_routes(&private.0, &retail, "wow", "12.1.5.70448");
        private
    }

    fn open(&self) -> Connection {
        let path = import_creature_display_cache(&self.0).unwrap();
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
    }
}

impl Drop for PrivateCatalog {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
