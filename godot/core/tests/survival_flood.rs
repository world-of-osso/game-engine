//! A survival flood's water surface (game-server spec section 10 "World events", flood).

use game_engine_core::survival_flood::flood_geometry;

/// Crystal Lake's zone (game-server `data/flood_zones.tsv`): 272 × 552 yd, 9 × 17
/// chunk-sized quads spanning its corners at height 0, textured once per map chunk and
/// facing up in the WMO liquid winding.
#[test]
fn a_flood_zone_is_a_flat_grid_of_chunk_quads_facing_up() {
    let water = flood_geometry([-9612.0, -548.0], [-9340.0, 4.0]);
    let (columns, rows) = (9, 17);
    assert_eq!(water.positions.len(), (columns + 1) * (rows + 1));
    assert_eq!(water.indices.len(), columns * rows * 6);
    assert_eq!(water.positions[0], [-9612.0, 0.0, 548.0]);
    assert_eq!(*water.positions.last().unwrap(), [-9340.0, 0.0, -4.0]);
    assert!(water.positions.iter().all(|position| position[1] == 0.0));
    assert!(
        water
            .normals
            .iter()
            .all(|normal| *normal == [0.0, 1.0, 0.0])
    );
    let chunk = 1600.0 / 3.0 / 16.0;
    assert_eq!(water.uvs[0], [-9612.0 / chunk, -548.0 / chunk]);
    // Every triangle winds the same way: Y of its face normal, (b - a) × (c - a).
    let up = |triangle: &[u32]| {
        let [a, b, c] = [0, 1, 2].map(|corner| water.positions[triangle[corner] as usize]);
        let (u, v) = ([b[0] - a[0], b[2] - a[2]], [c[0] - a[0], c[2] - a[2]]);
        u[1] * v[0] - u[0] * v[1]
    };
    let first = up(&water.indices[..3]).signum();
    assert!(first != 0.0);
    assert!(
        water
            .indices
            .chunks(3)
            .all(|triangle| up(triangle).signum() == first)
    );
}

/// A zone narrower than a chunk is one quad.
#[test]
fn a_small_zone_is_one_quad() {
    let water = flood_geometry([-10820.0, 1292.0], [-10800.0, 1300.0]);
    assert_eq!(water.positions.len(), 4);
    assert_eq!(water.indices, vec![0, 1, 3, 0, 3, 2]);
}
