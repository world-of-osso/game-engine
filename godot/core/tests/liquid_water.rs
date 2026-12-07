//! Retail ADT water inputs: MH2O LVF 0 vertex depths and the DB2 water material chain.
use std::path::PathBuf;

use game_engine_core::adt::{build_water_geometry, parse_root};
use game_engine_core::asset::adt_format::adt_tex::parse_mh2o;
use game_engine_core::liquid_data::{
    LiquidCatalog, LiquidMaterial, LiquidShader, WaterColorSource,
};

fn data_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn catalog() -> LiquidCatalog {
    LiquidCatalog::read(&data_root().join("db2/active")).expect("liquid DB2 CSVs")
}

#[test]
fn scene_reflection_selects_authored_water_materials_not_the_ocean_name_or_type_flags() {
    let catalog = catalog();
    for (liquid_type, reflects_scene) in [
        (2, true),    // Ocean, material 1
        (14, true),   // WMO Ocean, material 1
        (947, true),  // Kul Tiras Ocean, material 1
        (5, true),    // Slow Water, material 1; lacks Ocean's type flag 0x400
        (100, true),  // Basic Procedural Water, material 3
        (3, false),   // Magma
        (8, false),   // Slow Slime
        (350, false), // Mercury keeps its own reflection shader
        (406, false), // Grid: debug material falls back to Water, but must not reflect
    ] {
        let material = catalog.liquid_material(liquid_type, 42).unwrap();
        assert_eq!(
            material.scene_reflection, reflects_scene,
            "LiquidType {liquid_type}"
        );
    }
}

/// One chunk-0 SLiquidInstance of 1x1 cells with `liquid_object_or_lvf` and vertex bytes.
fn mh2o_payload(liquid_object: u16, vertex_data: &[u8]) -> Vec<u8> {
    let header_size = 256 * 12;
    let mut payload = vec![0u8; header_size];
    payload[0..4].copy_from_slice(&(header_size as u32).to_le_bytes());
    payload[4..8].copy_from_slice(&1u32.to_le_bytes());
    let vertex_offset = header_size as u32 + 24;
    payload.extend_from_slice(&5u16.to_le_bytes());
    payload.extend_from_slice(&liquid_object.to_le_bytes());
    payload.extend_from_slice(&10.0f32.to_le_bytes());
    payload.extend_from_slice(&11.0f32.to_le_bytes());
    payload.extend_from_slice(&[0, 0, 1, 1]);
    payload.extend_from_slice(&0u32.to_le_bytes());
    payload.extend_from_slice(&vertex_offset.to_le_bytes());
    payload.extend_from_slice(vertex_data);
    payload
}

/// A chunk-0 layer of `width` x `height` cells (no vertex data) with an exists bitmap.
fn mh2o_masked_payload(width: u8, height: u8, exists: &[u8]) -> Vec<u8> {
    let header_size = 256 * 12;
    let mut payload = vec![0u8; header_size];
    payload[0..4].copy_from_slice(&(header_size as u32).to_le_bytes());
    payload[4..8].copy_from_slice(&1u32.to_le_bytes());
    let exists_offset = header_size as u32 + 24;
    payload.extend_from_slice(&5u16.to_le_bytes());
    payload.extend_from_slice(&0u16.to_le_bytes());
    payload.extend_from_slice(&10.0f32.to_le_bytes());
    payload.extend_from_slice(&10.0f32.to_le_bytes());
    payload.extend_from_slice(&[2, 1, width, height]);
    payload.extend_from_slice(&exists_offset.to_le_bytes());
    payload.extend_from_slice(&0u32.to_le_bytes());
    payload.extend_from_slice(exists);
    payload
}

/// wowdev MH2O: the exists bitmap is one bit stream, bit y * width + x. A 3 x 2 layer with
/// cells (0,0), (2,0) and (1,1) packs them as bits 0, 2 and 4 of a single byte; the byte
/// after it belongs to the next payload.
#[test]
fn narrow_layer_exists_bits_run_across_rows() {
    let water = parse_mh2o(&mh2o_masked_payload(3, 2, &[0b1_0101, 0xFF])).expect("masked MH2O");
    let layer = &water.chunks[0].layers[0];
    assert_eq!(layer.exists[..2], [0b101, 0b010]);
    assert!(layer.exists[2..].iter().all(|row| *row == 0));
}

/// A layer whose mask offset is zero uses the engine's default bitmap: every tile of the
/// layer rectangle is present, and the tiles outside it are not. The coverage is binary, so
/// the unmeshed layer is exactly `width * height` quads.
#[test]
fn a_layer_without_a_mask_marks_every_rectangle_tile_present() {
    for (width, height) in [(1, 1), (3, 2), (8, 8)] {
        let mut payload = mh2o_masked_payload(width, height, &[]);
        // The mask offset is the fifth dword of the 24-byte layer record.
        let header_size = 256 * 12;
        payload[header_size + 16..header_size + 20].copy_from_slice(&0u32.to_le_bytes());
        let water = parse_mh2o(&payload).expect("maskless MH2O");
        let layer = &water.chunks[0].layers[0];
        let present = ((1u16 << width) - 1) as u8;
        assert!(
            layer.exists[..height as usize]
                .iter()
                .all(|row| *row == present)
        );
        assert!(layer.exists[height as usize..].iter().all(|row| *row == 0));
        let geometry = game_engine_core::adt::build_water_geometry([0.0; 3], layer);
        assert_eq!(
            geometry.indices.len(),
            usize::from(width) * usize::from(height) * 6
        );
        assert!(geometry.colors.iter().all(|color| color[3] == 1.0));
    }
}

const HEIGHTS: [f32; 4] = [10.0, 10.25, 10.5, 11.0];

fn heights() -> Vec<u8> {
    HEIGHTS
        .iter()
        .flat_map(|height| height.to_le_bytes())
        .collect()
}

/// wowdev MH2O uvmap entries (u16 u, u16 v) for the four vertices.
fn uvs() -> Vec<u8> {
    [(0u16, 255u16), (51, 102), (255, 0), (128, 64)]
        .iter()
        .flat_map(|(u, v)| [u.to_le_bytes(), v.to_le_bytes()].concat())
        .collect()
}

const DEPTHS: [u8; 4] = [0, 40, 128, 255];

#[test]
fn lvf0_layer_keeps_authored_depths_after_heights() {
    let water =
        parse_mh2o(&mh2o_payload(427, &[heights(), DEPTHS.to_vec()].concat())).expect("LVF 0 MH2O");
    let layer = &water.chunks[0].layers[0];
    assert_eq!(layer.vertex_heights, HEIGHTS);
    assert_eq!(layer.vertex_depths, DEPTHS);
}

const PARSED_UVS: [[f32; 2]; 4] = [
    [0.0, 1.0],
    [0.2, 0.4],
    [1.0, 0.0],
    [128.0 / 255.0, 64.0 / 255.0],
];

#[test]
fn lvf1_layer_reads_height_array_then_uv_array() {
    let water = parse_mh2o(&mh2o_payload(1, &[heights(), uvs()].concat())).expect("LVF 1 MH2O");
    let layer = &water.chunks[0].layers[0];
    assert_eq!(layer.vertex_heights, HEIGHTS);
    assert_eq!(layer.vertex_uvs, PARSED_UVS);
    assert!(layer.vertex_depths.is_empty());
}

#[test]
fn lvf3_layer_reads_height_uv_and_depth_arrays() {
    let bytes = [heights(), uvs(), DEPTHS.to_vec()].concat();
    let water = parse_mh2o(&mh2o_payload(3, &bytes)).expect("LVF 3 MH2O");
    let layer = &water.chunks[0].layers[0];
    assert_eq!(layer.vertex_heights, HEIGHTS);
    assert_eq!(layer.vertex_uvs, PARSED_UVS);
    assert_eq!(layer.vertex_depths, DEPTHS);
}

#[test]
fn northshire_stream_layers_carry_varying_vertex_depth() {
    let bytes = std::fs::read(data_root().join("terrain/azeroth_32_48.adt")).expect("cached ADT");
    let water = parse_root(&bytes).expect("parse ADT").water.expect("MH2O");
    let layers: Vec<_> = water
        .chunks
        .iter()
        .flat_map(|chunk| &chunk.layers)
        .collect();
    assert!(!layers.is_empty());
    for layer in &layers {
        assert_eq!((layer.liquid_type, layer.liquid_object), (5, 427));
        let vertices = (layer.width as usize + 1) * (layer.height as usize + 1);
        assert_eq!(layer.vertex_depths.len(), vertices);
    }
    let depths: Vec<u8> = layers
        .iter()
        .flat_map(|layer| layer.vertex_depths.clone())
        .collect();
    assert_eq!(
        depths.iter().min(),
        Some(&0),
        "shore vertices are authored at depth 0"
    );
    assert!(
        depths.iter().any(|&depth| depth > 64),
        "stream centre is deeper"
    );
}

/// G7 ocean coast: azeroth_31_58 (FDID 777877) carries both type 2 ocean layers on object
/// 42 and type 5/1 water layers. The ocean layers use the sentinel format field 42, store
/// surface and minimum height 0.0, and resolve to vertex format 2 (depths only), so the
/// emitted surface sits at world y = 0. The water layers keep their material's LVF 0 and
/// authored heights.
#[test]
fn ocean_coast_tile_places_type_two_layers_at_sea_level() {
    let catalog = catalog();
    let bytes = std::fs::read(data_root().join("terrain/777877.adt")).expect("cached ADT");
    let root = parse_root(&bytes).expect("parse ADT");
    let mut water = parse_mh2o(mh2o_chunk(&bytes)).expect("MH2O");
    let mut ocean_layers = 0;
    let mut water_layers = 0;
    for (index, chunk) in water.chunks.iter_mut().enumerate() {
        let position = root.chunk_positions[index];
        for layer in &mut chunk.layers {
            if layer.liquid_type == 2 {
                ocean_layers += 1;
                assert_eq!(layer.liquid_object, 42, "ocean object");
                assert_eq!(layer.min_height, 0.0, "ocean surface height");
                assert_eq!(layer.max_height, 0.0, "ocean minimum height");
                let material = catalog
                    .liquid_material(layer.liquid_type, layer.liquid_object)
                    .expect("ocean material");
                assert_eq!((material.material_id, material.lvf), (1, 2));
                layer
                    .decode_object_vertices(material.lvf)
                    .expect("LVF 2 depths");
                assert!(layer.vertex_heights.is_empty(), "LVF 2 has no heights");
                assert_eq!(layer.vertex_depths.len(), 81);
                let geometry = build_water_geometry(position, layer);
                assert!(!geometry.indices.is_empty(), "ocean layer draws");
                assert!(
                    geometry.positions.iter().all(|vertex| vertex[1] == 0.0),
                    "ocean surface is at world y = 0"
                );
            } else {
                water_layers += 1;
                let material = catalog
                    .liquid_material(layer.liquid_type, layer.liquid_object)
                    .expect("water material");
                assert_eq!(material.lvf, 0, "water keeps its material LVF");
                assert!(
                    !layer.vertex_heights.is_empty(),
                    "water layer has authored heights"
                );
            }
        }
    }
    assert!(ocean_layers >= 30, "only {ocean_layers} ocean layers");
    assert!(water_layers >= 20, "only {water_layers} water layers");
}

#[test]
fn liquid_object_427_is_slow_river_water_with_bump_and_foam_slots() {
    let material = catalog().liquid_material(5, 427).expect("LiquidObject 427");
    assert_eq!(material.liquid_type, 5);
    assert_eq!((material.material_id, material.lvf), (1, 0));
    assert_eq!(material.color_source, WaterColorSource::River);
    assert_eq!(material.shader, LiquidShader::Water);
    assert_eq!(material.texture_slots[1], [0]);
    assert_eq!(material.texture_slots[2], [463_849]);
    assert_eq!(material.texture_slots[3], [317_230]);
    assert_eq!((material.flow_direction, material.flow_speed), (0.0, 0.0));
    assert_eq!(
        material.floats[..16],
        [
            1.0, 0.0, 1.0, 1.0, 2.5, 90.0, 0.7, 0.5, 0.5, 0.2, 0.5, 0.2, 0.1, 1.0, 0.7, 2.5
        ]
    );
    assert_eq!(
        material.depth_coefficients,
        [-0.003_213_882_4, 1.011_566_2, 0.002_624_511_7, 0.009_704_59]
    );
    assert_eq!(material.wave_periods, [0.0, 0.0]);
}

#[test]
fn liquid_type_below_object_range_resolves_directly_and_ocean_uses_ocean_colours() {
    let catalog = catalog();
    let ocean = catalog.liquid_material(2, 2).expect("Ocean");
    assert_eq!(ocean.liquid_type, 2);
    assert_eq!(ocean.color_source, WaterColorSource::Ocean);
    let shallow = catalog.liquid_material(301, 0).expect("Shallow Water");
    assert_eq!(shallow.wave_periods, [1.0, 0.4]);
}

/// MH2O `(liquid_type, liquid_object)` pairs whose LiquidObject has no row in the active
/// 12.1.0.69933 DB2 or its hotfix caches: ocean 42 on every open-sea tile, and the five
/// Adventurer's Rest objects of tiles 2703_31_36 (FDID 5493433) and 2703_31_37 (5493438).
const OBJECTLESS_PAIRS: [(u16, u16); 6] = [
    (2, 42),
    (5, 13134),
    (5, 13136),
    (5, 13137),
    (81, 13138),
    (5, 13139),
];

/// WebWowViewerCpp `CSqliteDB::getLiquidObjectData`: without a LiquidObject row the layer's
/// own MH2O liquid_type is the LiquidType, with no flow. Ocean 42 stores LVF 2 depth-only
/// vertices; the others their material's LVF 0.
#[test]
fn objectless_liquid_layers_use_their_mh2o_liquid_type() {
    let catalog = catalog();
    for (liquid_type, liquid_object) in OBJECTLESS_PAIRS {
        let material = catalog
            .liquid_material(liquid_type, liquid_object)
            .unwrap_or_else(|error| panic!("({liquid_type}, {liquid_object}): {error}"));
        let direct = catalog.liquid_material(liquid_type, 0).expect("LiquidType");
        let lvf = if liquid_object == 42 { 2 } else { 0 };
        assert_eq!(
            material,
            LiquidMaterial { lvf, ..direct },
            "({liquid_type}, {liquid_object})"
        );
        assert_eq!(u32::from(liquid_type), material.liquid_type);
        assert_eq!(material.material_id, 1);
        assert_eq!(material.shader, LiquidShader::Water);
        assert_eq!((material.flow_direction, material.flow_speed), (0.0, 0.0));
    }
    assert_eq!(
        catalog.liquid_material(2, 42).expect("ocean").color_source,
        WaterColorSource::Ocean
    );
}

/// The MH2O payload of a root ADT (chunk tags are stored byte-reversed). These roots shadow
/// from `_tex0`, so a root-only `parse_root` cannot load them.
fn mh2o_chunk(adt: &[u8]) -> &[u8] {
    let mut offset = 0;
    while offset + 8 <= adt.len() {
        let size = u32::from_le_bytes(adt[offset + 4..offset + 8].try_into().unwrap()) as usize;
        if &adt[offset..offset + 4] == b"O2HM" {
            return &adt[offset + 8..offset + 8 + size];
        }
        offset += 8 + size;
    }
    panic!("root ADT has no MH2O");
}

#[test]
fn terrain_depth_bytes_are_preserved_verbatim_for_the_asset_side_nine_per_yard_unit() {
    // G7 measures the MH2O depth byte at 9 units per yard and clamped at 28.3 yd; the
    // client never converts it. The engine must hand the authored bytes through unchanged,
    // so any 1/9-yd scaling stays a shader/consumer decision.
    let catalog = catalog();
    let bytes = std::fs::read(data_root().join("terrain/5493433.adt")).expect("cached ADT");
    let mut water = parse_mh2o(mh2o_chunk(&bytes)).expect("MH2O");
    let mut depths = 0;
    let mut saturated = 0;
    for chunk in water.chunks.iter_mut() {
        for layer in &mut chunk.layers {
            let material = catalog
                .liquid_material(layer.liquid_type, layer.liquid_object)
                .expect("terrain material");
            layer
                .decode_object_vertices(material.lvf)
                .expect("LVF depths");
            for &byte in &layer.vertex_depths {
                depths += 1;
                saturated += usize::from(byte == 255);
            }
        }
    }
    assert!(depths > 2000, "only {depths} authored depth bytes");
    // A river tile mixes shallow and deep columns; a normalised or grey-ramp port would
    // spread values over the whole range instead of the authored clamped ones.
    assert!(
        saturated < depths,
        "no unsaturated depth byte: {saturated}/{depths}"
    );
    // The material is the only source of units, and it exposes none.
    let material = catalog.liquid_material(5, 0).unwrap();
    assert_eq!(material.material_id, 1);
    assert_eq!(material.lvf, 0);
}

/// Every Adventurer's Rest layer, 133 of them on objectless LiquidObjects, has a material
/// whose LVF reads its whole vertex block: ocean depths at sea level, river heights and
/// depths.
#[test]
fn adventurers_rest_tiles_resolve_every_liquid_layer() {
    let catalog = catalog();
    let mut objectless = 0;
    for fdid in [5_493_433, 5_493_438] {
        let bytes =
            std::fs::read(data_root().join(format!("terrain/{fdid}.adt"))).expect("cached ADT");
        let mut water = parse_mh2o(mh2o_chunk(&bytes)).expect("MH2O");
        for layer in water.chunks.iter_mut().flat_map(|chunk| &mut chunk.layers) {
            let key = (layer.liquid_type, layer.liquid_object);
            let material = catalog
                .liquid_material(key.0, key.1)
                .unwrap_or_else(|error| panic!("{fdid} {key:?}: {error}"));
            layer
                .decode_object_vertices(material.lvf)
                .unwrap_or_else(|error| panic!("{fdid} {key:?}: {error}"));
            if !layer.object_vertex_bytes.is_empty() {
                assert_eq!(layer.vertex_depths.len(), 81, "{fdid} {key:?}");
                let heights = if key == (2, 42) { 0 } else { 81 };
                assert_eq!(layer.vertex_heights.len(), heights, "{fdid} {key:?}");
            }
            objectless += usize::from(OBJECTLESS_PAIRS.contains(&key));
        }
    }
    assert_eq!(objectless, 133);
}

/// Kul Tiras Ocean (LiquidType 947) also uses ocean object 42, but stores its material's
/// LVF 0 heights and depths: kultiras_20_17 (FDID 1422588), all 256 layers at sea level
/// with depth 255.
#[test]
fn kul_tiras_ocean_object_42_layers_read_material_lvf0() {
    let catalog = catalog();
    let bytes = std::fs::read(data_root().join("terrain/1422588.adt")).expect("cached ADT");
    let mut water = parse_mh2o(mh2o_chunk(&bytes)).expect("MH2O");
    let layers: Vec<_> = water
        .chunks
        .iter_mut()
        .flat_map(|chunk| &mut chunk.layers)
        .collect();
    assert_eq!(layers.len(), 256);
    for layer in layers {
        assert_eq!((layer.liquid_type, layer.liquid_object), (947, 42));
        let material = catalog.liquid_material(947, 42).expect("Kul Tiras Ocean");
        assert_eq!((material.liquid_type, material.lvf), (947, 0));
        layer.decode_object_vertices(material.lvf).expect("LVF 0");
        assert_eq!(layer.vertex_heights, [0.0; 81]);
        assert_eq!(layer.vertex_depths, [255; 81]);
    }
}

#[test]
fn forge_fel_constant_block_comes_from_the_row() {
    let material = catalog().liquid_material(1192, 0).unwrap();
    let (block_0, block_1) = material.fel_params(0.0);
    // Float_11 is the shore width in yards; the shader receives its reciprocal.
    let width = material.floats[11];
    assert_eq!(width, 2.6);
    assert_eq!(block_0[1], 1.0 / width);
    assert!((block_0[1] - 0.384_615_4).abs() < 1e-6, "{:?}", block_0);
    assert_eq!(block_0, [1.0, 1.0 / width, 4.5, 1.0]);
    assert_eq!(block_1, [0.0, 0.7, 10.0, 0.0]);
    // A row without a positive width still yields a usable block, not an infinity.
    let mut widthless = material.clone();
    widthless.floats[11] = 0.0;
    assert_eq!(widthless.fel_params(0.0).0[1], 1.0);
}

#[test]
fn terrain_water_resolves_its_type_verbatim_without_a_wmo_rewrite_or_type_eight_retry() {
    let catalog = catalog();
    // G7: classic ids 3 (magma) and 5 (water) keep their own rows on the terrain path;
    // the WMO id set (19 magma, 13 water) is a chunk-header rewrite and must not appear.
    for (kind, material) in [(3, 2), (5, 1)] {
        assert_eq!(
            catalog.liquid_material(kind, 0).unwrap().material_id,
            material
        );
    }
    // G7: a miss draws nothing and never borrows type 8's Slime/Magma material.
    let error = catalog.liquid_material(65_000, 0).unwrap_err();
    assert_eq!(error, "LiquidType 65000 has no DB2 row");
    // E6: the same miss on the WMO path retries the shared type 8.
    assert_eq!(
        catalog.wmo_material(65_000, 0).unwrap(),
        catalog.liquid_material(8, 0).unwrap()
    );
}

/// HellfireRaid62 tile 32_37 carries type 876, but object 4013 names type 869.
/// The terrain type controls the material, vertex format, textures and shore width;
/// the LiquidObject supplies the authored flow. The WMO resolver is unchanged.
#[test]
fn hellfire_terrain_uses_authored_type_despite_conflicting_liquid_object() {
    let bytes = std::fs::read(data_root().join("terrain/1097023.adt")).expect("cached ADT");
    let water = parse_mh2o(mh2o_chunk(&bytes)).expect("Hellfire MH2O");
    let layer = &water.chunks[12].layers[0];
    assert_eq!((layer.liquid_type, layer.liquid_object), (876, 4013));

    let catalog = catalog();
    let material = catalog
        .liquid_material(layer.liquid_type, layer.liquid_object)
        .expect("authored Hellfire terrain liquid");
    let direct = catalog.liquid_material(876, 42).unwrap();
    assert_eq!(material.liquid_type, 876);
    assert_eq!((material.material_id, material.lvf), (13, 3));
    assert_eq!(material.floats[11], 5.0);
    assert_eq!(
        material,
        LiquidMaterial {
            flow_speed: 1.0,
            ..direct
        }
    );

    let wmo = catalog.wmo_material(876, 4013).unwrap();
    assert_eq!(wmo.liquid_type, 869);
    assert_eq!(wmo.floats[11], 0.5);
    assert_eq!((wmo.flow_direction, wmo.flow_speed), (0.0, 1.0));
}

#[test]
fn terrain_draw_skips_the_fog_material_column_only() {
    let catalog = catalog();
    assert!(game_engine_core::liquid_data::terrain_draws_surface(1));
    assert!(game_engine_core::liquid_data::terrain_draws_surface(13));
    assert!(!game_engine_core::liquid_data::terrain_draws_surface(10));
    // The rule is live: shipped rows use the Fog material column.
    let fog = catalog.liquid_material(733, 0).unwrap();
    assert_eq!(fog.material_id, 10);
    assert_eq!(fog.shader, LiquidShader::Fog);
}

#[test]
fn unknown_and_zero_liquid_types_retry_type_eight_not_material_eight() {
    let catalog = catalog();
    let slow_slime = catalog.liquid_material(8, 0).unwrap();
    assert_eq!(slow_slime.material_id, 2);
    assert_eq!(slow_slime.shader, LiquidShader::Magma);
    for id in [0, 65_000] {
        assert_eq!(catalog.wmo_material(id, 0).unwrap(), slow_slime);
    }
}

#[test]
fn forge_molten_lava_selects_fel_from_db2_and_keeps_all_six_layer_groups() {
    // G7: 42 is the sentinel format field, so the material's LVF 3 applies. A value below
    // 42 is the vertex format itself and would override the material.
    let material = catalog().liquid_material(1192, 42).unwrap();
    assert_eq!((material.material_id, material.lvf), (13, 3));
    assert_eq!(material.shader, LiquidShader::Fel);
    assert_eq!(
        material.texture_slots[..5],
        [
            vec![3920543],
            vec![3888632],
            vec![3887333],
            vec![3920233],
            vec![3920224],
        ]
    );
    assert_eq!(material.texture_slots[5].len(), 30);
    assert_eq!(material.texture_slots[5][0], 5186474);
    assert_eq!((material.flow_speed, material.flow_direction), (0.0, 0.0));
    let catalog = catalog();
    let moving = catalog.liquid_material(1192, 10949).unwrap();
    let static_row = catalog.liquid_material(1192, 11187).unwrap();
    let missing_row = catalog.liquid_material(1192, 65000).unwrap();
    assert_eq!((moving.flow_speed, moving.flow_direction), (2.0, 10.0));
    assert_eq!(
        (static_row.flow_speed, static_row.flow_direction),
        (0.0, 0.0)
    );
    assert_eq!(
        (missing_row.flow_speed, missing_row.flow_direction),
        (0.0, 0.0)
    );
    // The definition changes only flow. Each row preserves all18 LiquidType floats.
    assert_eq!(moving.floats.len(), 18);
    assert_eq!(moving.floats, material.floats);
    assert_eq!(static_row.floats, material.floats);
    assert_eq!(missing_row.floats, material.floats);
}

#[test]
fn magma_and_slime_use_the_magma_shader_with_lvf1_layers_and_int2_base_colour() {
    let catalog = catalog();
    let magma = catalog.liquid_material(3, 42).expect("Magma");
    assert_eq!(magma.shader, LiquidShader::Magma);
    assert_eq!((magma.material_id, magma.lvf), (2, 1));
    assert_eq!(magma.texture_slots[0].len(), 30);
    assert_eq!(
        magma.texture_slots[1..4],
        [vec![340_156], vec![340_157], vec![340_158]]
    );
    assert_eq!(magma.ints[2], 0x00ff_6600);
    let slime = catalog.liquid_material(4, 42).expect("Slime");
    assert_eq!(slime.shader, LiquidShader::Magma);
    assert_eq!(slime.texture_slots[1], [374_986]);
}

/// Searing Gorge tile azeroth_34_46 (FDID 778417): its magma LiquidObjects are LVF 1, so
/// each layer re-reads its vertices as a height array followed by a UV array.
#[test]
fn searing_gorge_magma_layers_reread_as_lvf1() {
    let catalog = catalog();
    let bytes = std::fs::read(data_root().join("terrain/778417.adt")).expect("cached ADT");
    let mut water = parse_root(&bytes).expect("parse ADT").water.expect("MH2O");
    let layers: Vec<_> = water
        .chunks
        .iter_mut()
        .flat_map(|chunk| &mut chunk.layers)
        .collect();
    assert_eq!(layers.len(), 53);
    for layer in layers {
        let material = catalog
            .liquid_material(layer.liquid_type, layer.liquid_object)
            .expect("magma material");
        assert_eq!((material.shader, material.lvf), (LiquidShader::Magma, 1));
        layer.decode_object_vertices(material.lvf).expect("LVF 1");
        let vertices = (layer.width as usize + 1) * (layer.height as usize + 1);
        assert_eq!(layer.vertex_heights.len(), vertices);
        assert_eq!(layer.vertex_uvs.len(), vertices);
        assert!(layer.vertex_depths.is_empty());
    }
}

/// G13: retail applies the depth curve once on the CPU at vertex write. `Int_0` selects two
/// hard-coded curves for the water formats, `Int_0 >= 2` uses the row coefficients, and the
/// level-1 magma format uses `(0, 1, 0, 1)`. Only the upper side is clamped.
#[test]
fn depth_curve_follows_the_g13_branch_table() {
    let catalog = catalog();
    let slow = catalog.liquid_material(5, 0).unwrap();
    // The shipped constant is 255/42 to five significant digits (`min(1, byte/42)`).
    assert_eq!(slow.depth_curve, [0.0, 6.071_4, 0.0, 0.0]);
    assert!((slow.depth_curve[1] / (255.0 / 42.0) - 1.0).abs() < 5e-6);
    assert_eq!(slow.curved_depth(0.0), 0.0);
    assert!((slow.curved_depth(20.0 / 255.0) - 20.0 / 42.0).abs() < 1e-5);
    assert!(slow.curved_depth(42.0 / 255.0) > 0.9999);
    assert_eq!(slow.curved_depth(43.0 / 255.0), 1.0);
    assert_eq!(slow.curved_depth(1.0), 1.0);

    let ocean = catalog.liquid_material(2, 42).unwrap();
    assert_eq!(ocean.depth_curve, [0.0, 1.0, 0.0, 0.0]);
    assert!((ocean.curved_depth(0.25) - 0.25).abs() < 1e-6);

    // Forge molten lava selects `Int_0 = 1`, so its draw channel stays linear.
    assert_eq!(
        catalog.liquid_material(1192, 0).unwrap().depth_curve,
        [0.0, 1.0, 0.0, 0.0]
    );
    // Solid lava selects `Int_0 >= 2`, the only branch that reads Coefficient_0..3.
    let solid = catalog.liquid_material(1174, 0).unwrap();
    assert_eq!(solid.depth_curve, solid.depth_coefficients);

    let magma = catalog.liquid_material(3, 3).unwrap();
    assert_eq!(magma.depth_curve, [0.0, 1.0, 0.0, 1.0]);
    assert!((magma.curved_depth(0.5) - 0.625).abs() < 1e-6);
}
