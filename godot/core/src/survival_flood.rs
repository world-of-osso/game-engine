//! A survival flood's water (game-server `docs/specs/survival-mode.md` section 10 "World
//! events", flood): the flat surface over a flood zone, in Godot axes at height 0 (the
//! extension raises it to the water's level as the flood rises and falls). It is a grid of
//! map-chunk-sized quads textured as terrain water is, one texture repeat per chunk, and
//! wound as WMO liquid (`wmo_liquid`) is, so the liquid materials draw it unchanged. Ground
//! above the water's level hides it.

use crate::adt::WaterGeometry;

/// Yards on a side of a map chunk (`1600 / 3 / 16`): MH2O's texture repeat.
const CHUNK_SIZE: f32 = 1600.0 / 3.0 / 16.0;

/// Retail LiquidType 5 "Slow Water": the inland water of every flood zone (the server's
/// survey of map 0's MH2O).
pub const FLOOD_LIQUID_TYPE: u16 = 5;

/// The water over the WoW rectangle `min`..`max` (x, y), at height 0.
pub fn flood_geometry(min: [f32; 2], max: [f32; 2]) -> WaterGeometry {
    let spans = [0, 1].map(|axis| (max[axis] - min[axis]).max(0.0));
    let cells = spans.map(|span| ((span / CHUNK_SIZE).ceil() as usize).max(1));
    let (positions, uvs) = grid_vertices(min, spans, cells);
    let indices = grid_indices(cells);
    let count = positions.len();
    WaterGeometry {
        positions,
        normals: vec![[0.0, 1.0, 0.0]; count],
        uvs,
        colors: vec![[1.0; 4]; count],
        indices,
    }
}

fn grid_vertices(
    min: [f32; 2],
    spans: [f32; 2],
    cells: [usize; 2],
) -> (Vec<[f32; 3]>, Vec<[f32; 2]>) {
    let [columns, rows] = cells;
    let vertex_count = (columns + 1) * (rows + 1);
    let mut positions = Vec::with_capacity(vertex_count);
    let mut uvs = Vec::with_capacity(vertex_count);
    for j in 0..=rows {
        for i in 0..=columns {
            let x = min[0] + spans[0] * i as f32 / columns as f32;
            let y = min[1] + spans[1] * j as f32 / rows as f32;
            positions.push([x, 0.0, -y]);
            uvs.push([x / CHUNK_SIZE, y / CHUNK_SIZE]);
        }
    }
    (positions, uvs)
}

fn grid_indices([columns, rows]: [usize; 2]) -> Vec<u32> {
    let corner = |i: usize, j: usize| (j * (columns + 1) + i) as u32;
    let mut indices = Vec::with_capacity(columns * rows * 6);
    for j in 0..rows {
        for i in 0..columns {
            let quad = [
                corner(i, j),
                corner(i + 1, j),
                corner(i + 1, j + 1),
                corner(i, j + 1),
            ];
            indices.extend([quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]]);
        }
    }
    indices
}
