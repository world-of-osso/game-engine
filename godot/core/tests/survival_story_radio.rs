use game_engine_core::npc_appearance_data::query_authored_npc_appearance;
use rusqlite::{Connection, OpenFlags};
use std::path::PathBuf;

#[test]
fn argent_healer_radio_display_has_its_authored_profile_and_baked_body() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let cache = Connection::open_with_flags(
        data.join("cache/npc_appearance.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let healer = query_authored_npc_appearance(&cache, 24936)
        .unwrap()
        .expect("Argent Healer 27305 requires its authored appearance");
    assert_eq!((healer.race, healer.sex, healer.class), (1, 1, 0));
    assert_eq!(healer.baked_texture_fdid, Some(1009630));
    assert_eq!(
        healer.choice_ids,
        [86, 103, 134, 159, 4153, 4753, 4908, 4963, 5059, 15673]
    );
    let bytes = std::fs::read(data.join("textures/1009630.blp")).unwrap();
    let bake = game_engine_core::blp::decode_rgba(&bytes).unwrap();
    assert_eq!((bake.width, bake.height), (512, 256));
    assert_eq!(bake.pixels.len(), 512 * 256 * 4);
}
