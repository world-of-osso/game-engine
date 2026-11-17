//! A survival flood's water surface (game-server spec section 10 "World events", flood).

use game_engine_core::survival_flood::flood_geometry;

/// Crystal Lake's zone (game-server `data/flood_zones.tsv`): 272 × 552 yd, sampled at
/// half a terrain quad, textured once per map chunk, and facing up in WMO liquid winding.
#[test]
fn a_flood_zone_tracks_sampled_ground_and_keeps_liquid_winding() {
    let water = flood_geometry([-9612.0, -548.0], [-9340.0, 4.0], 61.0, |_, _| Some(60.0));
    let cell: f32 = 1600.0 / 3.0 / 16.0 / 16.0;
    let (columns, rows) = (
        (272.0 / cell).ceil() as usize,
        (552.0 / cell).ceil() as usize,
    );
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

/// The surface stops where the sampled ground rises above the maximum flood level.
#[test]
fn a_flood_shoreline_clips_the_surface_at_the_terrain_contour() {
    let water = flood_geometry([0.0, 0.0], [8.0, 4.0], 5.0, |x, _| {
        Some(if x <= 4.0 { 2.0 } else { 8.0 })
    });
    assert_eq!(water.indices.len() % 3, 0);
    assert!(!water.indices.is_empty());
    assert!(water.indices.len() < 4 * 2 * 6);
    assert!(
        water
            .indices
            .iter()
            .all(|&index| { water.positions[index as usize][0] <= 5.001 })
    );
}

/// A zone narrower than a chunk still gets a sampled grid.
#[test]
fn a_small_zone_builds_water_when_its_ground_is_below_the_flood_level() {
    let water = flood_geometry([-10820.0, 1292.0], [-10800.0, 1300.0], 31.0, |_, _| {
        Some(30.0)
    });
    let cell: f32 = 1600.0 / 3.0 / 16.0 / 16.0;
    let columns = (20.0 / cell).ceil() as usize;
    let rows = (8.0 / cell).ceil() as usize;
    assert_eq!(water.positions.len(), (columns + 1) * (rows + 1));
    assert_eq!(water.indices.len(), columns * rows * 6);
}

/// A one-yard flood has the same depth channel as a one-yard MH2O river: nine units,
/// not the constant full-depth value that made the flood an opaque deep-water sheet.
#[test]
fn shallow_floods_use_river_depth_units_and_the_river_material_curve() {
    use game_engine_core::liquid_data::{curved_depth_channel, liquid_depth_curve};

    let water = flood_geometry([0.0, 0.0], [4.0, 4.0], 5.0, |_, _| Some(4.0));
    let curve = liquid_depth_curve(0, 0, [0.0; 4]);
    let river_depth = 9.0 / 255.0;
    for color in water.colors {
        assert!((color[3] - river_depth).abs() < f32::EPSILON);
        let shaded_depth = curved_depth_channel(curve, color[3]);
        assert!((shaded_depth - 9.0 / 42.0).abs() < 0.0001);
    }
}

/// The newly clipped shoreline is depth zero, like authored river shore vertices.
#[test]
fn clipped_flood_shores_are_transparent_and_deeper_ground_is_not() {
    let water = flood_geometry([0.0, 0.0], [8.0, 4.0], 5.0, |x, _| Some(x));
    let used = water.indices.iter().map(|&index| index as usize);
    let mut shore_vertices = 0;
    let mut wet_vertices = 0;
    for index in used {
        let x = water.positions[index][0];
        let depth = water.colors[index][3];
        if (x - 5.0).abs() < 0.0001 {
            assert_eq!(depth, 0.0);
            shore_vertices += 1;
        } else {
            assert!(depth > 0.0);
            assert!((depth - (5.0 - x) * 9.0 / 255.0).abs() < 0.0001);
            wet_vertices += 1;
        }
    }
    assert!(shore_vertices > 0);
    assert!(wet_vertices > 0);
}

/// The client does not build water for a zone outside its loaded terrain.
#[test]
fn a_flood_zone_without_terrain_samples_has_no_surface_triangles() {
    let water = flood_geometry([0.0, 0.0], [8.0, 4.0], 5.0, |_, _| None);
    assert!(water.indices.is_empty());
}
