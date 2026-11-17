//! A survival flood's water (game-server `docs/specs/survival-mode.md` section 10 "World
//! events", flood): the surface over a flood zone, in Godot axes at height 0 (the extension
//! raises it to the water's level as the flood rises and falls). Its grid is sampled at half
//! a terrain quad, carries the terrain liquid's chunk-scaled UVs, and is clipped to the
//! maximum flood contour. It keeps WMO liquid winding so the shared liquid material draws it.

use crate::adt::WaterGeometry;

/// Yards on a side of a map chunk (`1600 / 3 / 16`): MH2O's texture repeat.
const CHUNK_SIZE: f32 = 1600.0 / 3.0 / 16.0;

/// Retail LiquidType 5 "Slow Water": the inland water in flood zones surveyed from MH2O
/// and WMO liquid surfaces.
pub const FLOOD_LIQUID_TYPE: u16 = 5;

/// MH2O encodes one depth unit per ninth of a yard (see `liquid-rendering.md`).
const DEPTH_UNITS_PER_YARD: f32 = 9.0;

/// Samples half a terrain quad per cell. This gives the shoreline enough resolution to
/// follow the terrain instead of drawing the full zone as one rectangular pond.
const FLOOD_CELL_SIZE: f32 = CHUNK_SIZE / 16.0;

#[derive(Clone, Copy)]
struct FloodVertex {
    x: f32,
    y: f32,
    ground_level: f32,
    grid_index: Option<u32>,
}

/// The water surface inside the WoW rectangle `min`..`max` (x, y), clipped where terrain
/// rises above the maximum flood level. `ground_height` returns `None` where no streamed
/// terrain or water is available.
pub fn flood_geometry(
    min: [f32; 2],
    max: [f32; 2],
    max_water_level: f32,
    mut ground_height: impl FnMut(f32, f32) -> Option<f32>,
) -> WaterGeometry {
    let spans = [0, 1].map(|axis| (max[axis] - min[axis]).max(0.0));
    let cells = spans.map(|span| ((span / FLOOD_CELL_SIZE).ceil() as usize).max(1));
    let (mut geometry, grid) =
        sample_flood_grid(min, spans, cells, max_water_level, &mut ground_height);
    let [columns, rows] = cells;
    let mut polygon = Vec::with_capacity(4);
    for row in 0..rows {
        for column in 0..columns {
            let quad = [
                row * (columns + 1) + column,
                row * (columns + 1) + column + 1,
                (row + 1) * (columns + 1) + column + 1,
                (row + 1) * (columns + 1) + column,
            ];
            append_clipped_cell(quad, &grid, max_water_level, &mut polygon, &mut geometry);
        }
    }
    geometry
}

fn append_clipped_cell(
    quad: [usize; 4],
    grid: &[Option<FloodVertex>],
    max_water_level: f32,
    polygon: &mut Vec<FloodVertex>,
    geometry: &mut WaterGeometry,
) {
    for corners in [[0, 1, 2], [0, 2, 3]] {
        let [Some(a), Some(b), Some(c)] = corners.map(|corner| grid[quad[corner]]) else {
            continue;
        };
        clip_triangle([a, b, c], max_water_level, polygon);
        append_clipped_polygon(polygon, max_water_level, geometry);
    }
}

fn sample_flood_grid(
    min: [f32; 2],
    spans: [f32; 2],
    [columns, rows]: [usize; 2],
    max_water_level: f32,
    ground_height: &mut impl FnMut(f32, f32) -> Option<f32>,
) -> (WaterGeometry, Vec<Option<FloodVertex>>) {
    let vertex_count = (columns + 1) * (rows + 1);
    let mut geometry = WaterGeometry {
        positions: Vec::with_capacity(vertex_count),
        normals: Vec::with_capacity(vertex_count),
        uvs: Vec::with_capacity(vertex_count),
        colors: Vec::with_capacity(vertex_count),
        indices: Vec::with_capacity(columns * rows * 6),
    };
    let mut grid = Vec::with_capacity(vertex_count);
    for row in 0..=rows {
        for column in 0..=columns {
            let x = min[0] + spans[0] * column as f32 / columns as f32;
            let y = min[1] + spans[1] * row as f32 / rows as f32;
            let grid_index = geometry.positions.len() as u32;
            geometry.positions.push([x, 0.0, -y]);
            geometry.normals.push([0.0, 1.0, 0.0]);
            geometry.uvs.push([x / CHUNK_SIZE, y / CHUNK_SIZE]);
            let ground = ground_height(x, y);
            let depth = ground.map_or(0.0, |level| normalized_depth(max_water_level - level));
            geometry.colors.push([1.0, 1.0, 1.0, depth]);
            grid.push(ground.map(|ground_level| FloodVertex {
                x,
                y,
                ground_level,
                grid_index: Some(grid_index),
            }));
        }
    }
    (geometry, grid)
}

fn clip_triangle(triangle: [FloodVertex; 3], max_water_level: f32, polygon: &mut Vec<FloodVertex>) {
    polygon.clear();
    let mut previous = triangle[2];
    let mut previous_is_wet = previous.ground_level < max_water_level;
    for current in triangle {
        let current_is_wet = current.ground_level < max_water_level;
        if previous_is_wet != current_is_wet {
            polygon.push(intersect_flood_level(previous, current, max_water_level));
        }
        if current_is_wet {
            polygon.push(current);
        }
        previous = current;
        previous_is_wet = current_is_wet;
    }
}

fn intersect_flood_level(from: FloodVertex, to: FloodVertex, level: f32) -> FloodVertex {
    let fraction = (level - from.ground_level) / (to.ground_level - from.ground_level);
    FloodVertex {
        x: from.x + (to.x - from.x) * fraction,
        y: from.y + (to.y - from.y) * fraction,
        ground_level: level,
        grid_index: None,
    }
}

fn append_clipped_polygon(
    vertices: &[FloodVertex],
    max_water_level: f32,
    geometry: &mut WaterGeometry,
) {
    if vertices.len() < 3 {
        return;
    }
    let first = append_clipped_vertex(vertices[0], max_water_level, geometry);
    let mut previous = append_clipped_vertex(vertices[1], max_water_level, geometry);
    for vertex in &vertices[2..] {
        let current = append_clipped_vertex(*vertex, max_water_level, geometry);
        geometry.indices.extend([first, previous, current]);
        previous = current;
    }
}

fn append_clipped_vertex(
    vertex: FloodVertex,
    max_water_level: f32,
    geometry: &mut WaterGeometry,
) -> u32 {
    if let Some(index) = vertex.grid_index {
        return index;
    }
    let index = geometry.positions.len() as u32;
    geometry.positions.push([vertex.x, 0.0, -vertex.y]);
    geometry.normals.push([0.0, 1.0, 0.0]);
    geometry
        .uvs
        .push([vertex.x / CHUNK_SIZE, vertex.y / CHUNK_SIZE]);
    let depth = normalized_depth(max_water_level - vertex.ground_level);
    geometry.colors.push([1.0, 1.0, 1.0, depth]);
    index
}

fn normalized_depth(yards: f32) -> f32 {
    (yards * DEPTH_UNITS_PER_YARD / f32::from(u8::MAX)).clamp(0.0, 1.0)
}
