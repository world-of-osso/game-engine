use std::{fs, path::Path};

use game_engine_core::{creature_display_data::query_display, m2};
use rusqlite::{Connection, OpenFlags};

#[test]
fn real_npc_displays_anchor_above_the_actor_at_the_authored_scale() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let catalog = Connection::open_with_flags(
        data.join("cache/creature_display.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    // Entry → display from content_creature_template_model; Z values from the
    // actual M2 id-18 records (zombies) or CMD model top (the taller Kobold bound).
    let cases = [
        ("Wretched Ghoul", 829, 1_574_421, 1.975_13),
        ("Rotting Dead", 1200, 1_888_300, 2.361_11),
        ("Stitched Horror", 1693, 1_598_184, 5.497_54),
        ("Kobold Vermin", 10913, 1_139_464, 1.400),
    ];
    for (name, id, fdid, expected_height) in cases {
        let display = query_display(&catalog, id).unwrap().unwrap();
        assert_eq!(display.model_fdid, fdid, "{name} display {id}");
        let model = read_model(&data.join("models"), fdid);
        // The client projects this model-space Z through the visual's display/model scale.
        let scale = display.scale_milli as f32 / 1000.0;
        let world_height = display.nameplate_anchor_model_z(&model) * scale;
        assert!(
            (world_height - expected_height).abs() < 0.001,
            "{name} display {id}: anchor {world_height} yd, expected {expected_height} yd"
        );
    }
}

fn read_model(models: &Path, fdid: u32) -> m2::Model {
    let bytes = fs::read(models.join(format!("{fdid}.m2"))).unwrap();
    let assets = m2::parse_asset_references(&bytes).unwrap();
    let skin = fs::read(models.join(format!("{}.skin", assets.skin_fdids[0]))).unwrap();
    m2::parse_model(&bytes, &skin).unwrap()
}
