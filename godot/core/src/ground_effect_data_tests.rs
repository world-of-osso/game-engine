use crate::footstep_data::FootstepSurface;
use crate::ground_effect_data::{
    GroundEffectEntry, classify_surface_from_terrain_sound_name, parse_ground_effect_entries,
    parse_terrain_type_sounds,
};

fn wdc5(layout: u32, record_size: u32, records: &[u8], strings: &[u8], ids: &[u32]) -> Vec<u8> {
    let header = 136usize;
    let section = header + 68;
    let file = section + 40;
    let mut bytes = vec![0; file + records.len() + strings.len() + ids.len() * 4];
    bytes[..4].copy_from_slice(b"WDC5");
    bytes[header..header + 4].copy_from_slice(&(ids.len() as u32).to_le_bytes());
    bytes[header + 8..header + 12].copy_from_slice(&record_size.to_le_bytes());
    bytes[header + 12..header + 16].copy_from_slice(&(strings.len() as u32).to_le_bytes());
    bytes[header + 20..header + 24].copy_from_slice(&layout.to_le_bytes());
    bytes[header + 64..header + 68].copy_from_slice(&1u32.to_le_bytes());
    bytes[section + 8..section + 12].copy_from_slice(&(file as u32).to_le_bytes());
    bytes[section + 12..section + 16].copy_from_slice(&(ids.len() as u32).to_le_bytes());
    bytes[section + 16..section + 20].copy_from_slice(&(strings.len() as u32).to_le_bytes());
    bytes[section + 24..section + 28].copy_from_slice(&((ids.len() * 4) as u32).to_le_bytes());
    bytes[file..file + records.len()].copy_from_slice(records);
    bytes[file + records.len()..file + records.len() + strings.len()].copy_from_slice(strings);
    for (index, id) in ids.iter().enumerate() {
        let offset = file + records.len() + strings.len() + index * 4;
        bytes[offset..offset + 4].copy_from_slice(&id.to_le_bytes());
    }
    bytes
}

#[test]
fn ground_effect_accepts_both_layouts_and_reads_rows_by_id() {
    for layout in [0xD93D_5678, 0x3DEC_72D8] {
        let bytes = wdc5(layout, 5, &[7, 0, 0, 0, 3, 9, 0, 0, 0, 6], &[], &[42, 100]);
        let rows = parse_ground_effect_entries(&bytes).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[&42],
            GroundEffectEntry {
                effect_id: 42,
                density: 7,
                terrain_sound_id: 3
            }
        );
        assert_eq!(rows[&100].density, 9);
        assert_eq!(rows[&100].terrain_sound_id, 6);
    }
}

#[test]
fn terrain_sounds_accepts_all_layouts_and_skips_empty_strings() {
    for layout in [0xB99F_5777, 0x5462_668A, 0x3AF6_B1EA] {
        let bytes = wdc5(layout, 4, &[0; 8], b"Stone\0\0Mud / Lava\0", &[2, 5]);
        let names = parse_terrain_type_sounds(&bytes).unwrap();
        assert_eq!(names[&2], "Stone");
        assert_eq!(names[&5], "Mud / Lava");
    }
}

#[test]
fn raw_ground_and_terrain_tables_reject_tact_keys_without_a_census() {
    const SECTION_HEADER: usize = 204;
    let key = 0xd105_5199_767f_b373u64.to_le_bytes();
    let mut ground = wdc5(0xD93D_5678, 5, &[7, 0, 0, 0, 3], &[], &[42]);
    let mut terrain = wdc5(0xB99F_5777, 4, &[0; 4], b"Stone\0", &[2]);
    ground[SECTION_HEADER..SECTION_HEADER + key.len()].copy_from_slice(&key);
    terrain[SECTION_HEADER..SECTION_HEADER + key.len()].copy_from_slice(&key);
    let expected = "WDC5 section TACT key D1055199767FB373 requires an explicit key census";
    assert_eq!(parse_ground_effect_entries(&ground).unwrap_err(), expected);
    assert_eq!(parse_terrain_type_sounds(&terrain).unwrap_err(), expected);
}

// Add a second unkeyed section containing the same row bytes at its own offset.
fn with_second_section(mut bytes: Vec<u8>) -> Vec<u8> {
    const SECTION_COUNT: usize = 200;
    const FIRST_HEADER: usize = 204;
    const HEADER_SIZE: usize = 40;
    let first_payload = FIRST_HEADER + HEADER_SIZE;
    let second_payload = bytes.len() + HEADER_SIZE;
    let mut second = bytes[FIRST_HEADER..first_payload].to_vec();
    let mut row = bytes[first_payload..].to_vec();
    let id_start = row.len() - 4;
    row[id_start..].copy_from_slice(&77u32.to_le_bytes());
    bytes[SECTION_COUNT..SECTION_COUNT + 4].copy_from_slice(&2u32.to_le_bytes());
    bytes[136..140].copy_from_slice(&2u32.to_le_bytes());
    bytes[FIRST_HEADER + 8..FIRST_HEADER + 12]
        .copy_from_slice(&((first_payload + HEADER_SIZE) as u32).to_le_bytes());
    second[8..12].copy_from_slice(&(second_payload as u32).to_le_bytes());
    bytes.splice(first_payload..first_payload, second);
    bytes.extend(row);
    bytes
}

#[test]
fn ground_effect_reader_rejects_more_than_one_section() {
    let source = wdc5(0xD93D_5678, 5, &[7, 0, 0, 0, 3], &[], &[42]);
    let error = parse_ground_effect_entries(&with_second_section(source)).unwrap_err();
    assert_eq!(error, "expected one WDC5 section, found 2");
}

#[test]
fn terrain_sound_reader_rejects_more_than_one_section() {
    let source = wdc5(0xB99F_5777, 4, &[0; 4], b"Stone\0", &[2]);
    let error = parse_terrain_type_sounds(&with_second_section(source)).unwrap_err();
    assert_eq!(error, "expected one WDC5 section, found 2");
}

#[test]
fn parser_rejects_invalid_layout_record_size_and_string_data() {
    let wrong_layout = wdc5(0, 5, &[7, 0, 0, 0, 3], &[], &[42]);
    assert!(
        parse_ground_effect_entries(&wrong_layout)
            .unwrap_err()
            .contains("layout hash")
    );
    let wrong_size = wdc5(0xD93D_5678, 4, &[0; 4], &[], &[42]);
    assert!(
        parse_ground_effect_entries(&wrong_size)
            .unwrap_err()
            .contains("record size")
    );
    let bad_utf8 = wdc5(0xB99F_5777, 4, &[0; 4], &[0xff, 0], &[2]);
    assert!(
        parse_terrain_type_sounds(&bad_utf8)
            .unwrap_err()
            .contains("invalid UTF-8")
    );
    let missing_name = wdc5(0xB99F_5777, 4, &[0; 4], b"\0", &[2]);
    assert!(
        parse_terrain_type_sounds(&missing_name)
            .unwrap_err()
            .contains("string count")
    );
    let large_id = wdc5(0xB99F_5777, 4, &[0; 4], b"Stone\0", &[256]);
    assert!(
        parse_terrain_type_sounds(&large_id)
            .unwrap_err()
            .contains("does not fit in u8")
    );
}

#[test]
fn classifier_uses_ordered_case_insensitive_keywords() {
    assert_eq!(
        classify_surface_from_terrain_sound_name("METAL wood"),
        Some(FootstepSurface::Metal)
    );
    assert_eq!(
        classify_surface_from_terrain_sound_name("Stone sand"),
        Some(FootstepSurface::Stone)
    );
    assert_eq!(
        classify_surface_from_terrain_sound_name("Twiggy"),
        Some(FootstepSurface::Grass)
    );
    assert_eq!(
        classify_surface_from_terrain_sound_name("Mud / Lava"),
        Some(FootstepSurface::Mud)
    );
    assert_eq!(classify_surface_from_terrain_sound_name("Unknown"), None);
}
