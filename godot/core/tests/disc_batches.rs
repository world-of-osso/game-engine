//! Disc batches of the area-trigger ground models: textures, wrap, transforms and alpha
//! coverage, next to what our shader does with the same binding.
use game_engine_core::blp;
use game_engine_core::m2;
use game_engine_core::m2_material::{
    self, BatchBinding, MaterialTracks, batch_binding, sample_material,
};

fn model(fdid: u32) -> m2::Model {
    let read = |name: String| {
        let path = format!("{}/../../data/models/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
    };
    m2::parse_model(&read(format!("{fdid}.m2")), &read(format!("{fdid}00.skin"))).unwrap()
}

fn texture(fdid: u32) -> Option<blp::RgbaImage> {
    let path = format!(
        "{}/../../data/textures/{fdid}.blp",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).ok()?;
    blp::decode_rgba(&bytes).ok()
}

/// Alpha coverage of a texture: the share of texels above 0.5 and the alpha at the centre and
/// at the four edge midpoints, which is what separates a round disc from a square.
fn alpha_report(fdid: u32) -> Option<String> {
    let image = texture(fdid)?;
    let (width, height) = (image.width as usize, image.height as usize);
    let alpha = |x: usize, y: usize| image.pixels[(y * width + x) * 4 + 3];
    let opaque = (0..width * height)
        .filter(|&index| image.pixels[index * 4 + 3] > 127)
        .count();
    let corner = alpha(0, 0);
    let edges = [
        alpha(width / 2, 0),
        alpha(width - 1, height / 2),
        alpha(width / 2, height - 1),
        alpha(0, height / 2),
    ];
    let centre = alpha(width / 2, height / 2);
    Some(format!(
        "{fdid} {width}x{height} opaque={:.2} centre={centre} edge_mid={edges:?} corner={corner}",
        opaque as f32 / (width * height) as f32
    ))
}

/// Mean luminance and alpha in eight rings from the texture centre (0) to its corner (7).
fn radial_profile(fdid: u32) -> Option<String> {
    let image = texture(fdid)?;
    let (width, height) = (image.width as usize, image.height as usize);
    let mut sums = [(0.0f64, 0.0f64, 0usize); 8];
    let half = ((width * width + height * height) as f64).sqrt() / 2.0;
    for y in 0..height {
        for x in 0..width {
            let dx = x as f64 + 0.5 - width as f64 / 2.0;
            let dy = y as f64 + 0.5 - height as f64 / 2.0;
            let ring = (((dx * dx + dy * dy).sqrt() / half) * 8.0).min(7.0) as usize;
            let texel = &image.pixels[(y * width + x) * 4..(y * width + x) * 4 + 4];
            let luminance =
                0.299 * texel[0] as f64 + 0.587 * texel[1] as f64 + 0.114 * texel[2] as f64;
            sums[ring].0 += luminance;
            sums[ring].1 += texel[3] as f64;
            sums[ring].2 += 1;
        }
    }
    let rings: Vec<String> = sums
        .iter()
        .map(|(l, a, n)| {
            let n = (*n).max(1) as f64;
            format!("{:.0}/{:.0}", l / n, a / n)
        })
        .collect();
    Some(format!(
        "{fdid} lum/alpha rings centre->corner: {}",
        rings.join(" ")
    ))
}

#[test]
fn quad_batch_textures_report_radial_profiles() {
    for fdid in [1522961u32, 1248077, 1387771] {
        let model = model(fdid);
        for (index, unit) in model.batches.iter().enumerate() {
            let start = usize::from(unit.texture_coord_index);
            let count = usize::from(unit.texture_count);
            let coords: Vec<i32> = (start..start + count)
                .map(|slot| {
                    model
                        .texture_unit_lookup
                        .get(slot)
                        .map_or(-99, |value| i32::from(*value))
                })
                .collect();
            let tex_start = usize::from(unit.texture_id);
            let combos: Vec<i32> = (tex_start..tex_start + count)
                .map(|slot| {
                    model
                        .texture_lookup
                        .get(slot)
                        .map_or(-99, |value| i32::from(*value))
                })
                .collect();
            println!(
                "RAW {fdid} unit {index} texture_id {} texture_coord_index {} texture_unit_lookup {:?}",
                unit.texture_id, unit.texture_coord_index, model.texture_unit_lookup,
            );
            println!(
                "PROFILE {fdid} unit {index} shader {:#06x} tex_count {count} texture_combo {combos:?} texcoord_combo {coords:?} uv_anim_lookup {:?}",
                unit.shader_id,
                (usize::from(unit.texture_animation_id)
                    ..usize::from(unit.texture_animation_id) + count)
                    .map(|slot| {
                        model
                            .uv_animation_lookup
                            .get(slot)
                            .map_or(-99, |value| i32::from(*value))
                    })
                    .collect::<Vec<_>>(),
            );
            for combo in &combos {
                let Some(fdid) = usize::try_from(*combo)
                    .ok()
                    .and_then(|slot| model.texture_fdids.get(slot))
                else {
                    continue;
                };
                match radial_profile(*fdid) {
                    Some(profile) => println!("    {profile}"),
                    None => println!("    {fdid}: not local"),
                }
            }
        }
    }
}

#[test]
fn quad_batches_report_positions_and_uvs() {
    for fdid in [1522961u32, 1248077, 1387771] {
        let model = model(fdid);
        for (index, unit) in model.batches.iter().enumerate() {
            let submesh = &model.submeshes[usize::from(unit.submesh_index)];
            if submesh.vertex_count > 8 {
                continue;
            }
            let start = usize::from(submesh.vertex_start);
            let end = start + usize::from(submesh.vertex_count);
            println!(
                "QUAD {fdid} unit {index} shader {:#06x} verts:",
                unit.shader_id
            );
            for vertex in &model.vertices[start..end] {
                println!(
                    "    pos {:?} uv1 {:?} uv2 {:?}",
                    vertex.position, vertex.tex_coords, vertex.tex_coords_2
                );
            }
        }
    }
}

#[test]
fn disc_batches_report_texture_alpha_and_wrap() {
    for fdid in [1522961u32, 1248077, 1387770, 1387771] {
        let model = model(fdid);
        let tracks = MaterialTracks::of(&model);
        println!(
            "MODEL {fdid} batches={} textures={:?} texture_types={:?} anim={} trans={} colors={}",
            model.batches.len(),
            model.texture_fdids,
            model.texture_types,
            model.texture_animations.len(),
            model.transparency_tracks.len(),
            model.color_tracks.len()
        );
        let resolved =
            m2::resolve_render_batches(&model, &[], true, |fdid| Some(format!("/x/{fdid}.blp")))
                .unwrap();
        for batch in &resolved {
            let binding: BatchBinding =
                batch_binding(&model, &model.batches[batch.source_unit_index], &[])
                    .expect("binding");
            println!(
                "  unit {} submesh {} shader {:#06x} blend {} flags {:#04x} pixel {} vertex {} wrap {:#06x} transforms {:?} weights {:?} color {:?} weight0 {}",
                batch.source_unit_index,
                batch.submesh_index,
                batch.shader_id,
                batch.blend_mode,
                model.batches[batch.source_unit_index].flags,
                binding.pixel_shader,
                binding.vertex_shader,
                binding.texture_address,
                binding.texture_transforms,
                binding.texture_weights,
                binding.color,
                binding.apply_weight,
            );
            if let Some(submesh) = model.submeshes.get(batch.submesh_index) {
                let start = usize::from(submesh.vertex_start);
                let count = usize::from(submesh.vertex_count);
                let positions: Vec<[f32; 3]> = model.vertices[start..start + count]
                    .iter()
                    .map(|vertex| vertex.position)
                    .collect();
                let centre = positions.iter().fold([0.0f32; 3], |mut acc, p| {
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                    acc
                });
                let n = positions.len() as f32;
                let centre = [centre[0] / n, centre[1] / n, centre[2] / n];
                let radii: Vec<f32> = positions
                    .iter()
                    .map(|p| {
                        ((p[0] - centre[0]).powi(2)
                            + (p[1] - centre[1]).powi(2)
                            + (p[2] - centre[2]).powi(2))
                        .sqrt()
                    })
                    .collect();
                let max = radii.iter().copied().fold(0.0f32, f32::max);
                let min = radii.iter().copied().fold(f32::MAX, f32::min);
                let ring = radii.iter().filter(|&&r| r > max * 0.95).count();
                println!(
                    "    mesh verts={count} tris={} radius {min:.2}..{max:.2} outer_ring={ring}/{count}",
                    submesh.triangle_count
                );
            }
            for slot in &binding.textures {
                match slot.and_then(|fdid| alpha_report(fdid)) {
                    Some(report) => println!("    t{slot:?}: {report}"),
                    None => println!("    slot {slot:?}: texture not local"),
                }
            }
        }
        drop(tracks);
    }
}

/// Retail's three projected ground quads select slot 2 as their round alpha mask.
#[test]
fn projected_ground_batches_bind_the_authored_round_masks() {
    let cases = [
        (1248077, 0, 1248079),
        (1522961, 0, 1603903),
        (1522961, 1, 1612964),
    ];
    for (fdid, unit_index, mask_fdid) in cases {
        let model = model(fdid);
        let unit = &model.batches[unit_index];
        assert_eq!(
            unit.texture_count, 3,
            "{fdid} batch {unit_index} has three slots"
        );
        let binding = batch_binding(&model, unit, &[]).unwrap();
        assert!(
            binding.projected_batch,
            "{fdid} batch {unit_index} selects projected rendering"
        );
        if fdid == 1248077 && unit_index == 0 {
            let consecration_address = 0b100 | (0b011 << 3) | (0b100 << 6);
            assert_eq!(binding.texture_address, consecration_address);
        }
        assert_eq!(binding.textures[2], Some(mask_fdid));
        let resolved =
            m2::resolve_render_batches(&model, &[], true, |fdid| Some(format!("/x/{fdid}.blp")))
                .unwrap();
        let batch = resolved
            .iter()
            .find(|batch| batch.source_unit_index == unit_index)
            .unwrap();
        assert_ne!(
            batch.render_flags & m2_material::MATERIAL_FLAG_UNLIT,
            0,
            "{fdid} batch {unit_index} selects unlit material"
        );
        if fdid == 1248077 && unit_index == 0 {
            assert_eq!((batch.blend_mode, batch.render_flags), (7, 17));
            assert_eq!(m2_material::gx_blend(batch.blend_mode), Ok(13));
        }
        let mask = binding.textures[2]
            .and_then(sample_alpha)
            .expect("local slot-2 mask");
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            assert!(
                mask(u, v) <= 0.08,
                "{fdid} batch {unit_index}: corner mask alpha {:.2} is not transparent",
                mask(u, v)
            );
        }
        assert!(
            mask(0.5, 0.5) > 0.0 || mask(0.86, 0.5) > 0.0,
            "{fdid} batch {unit_index}: slot-2 mask has no visible interior or rim"
        );
    }
    let consecration = model(1248077);
    assert!(
        !batch_binding(&consecration, &consecration.batches[1], &[])
            .unwrap()
            .projected_batch,
        "Consecration's two-texture disc batch is not selected by the projected flag"
    );
}

fn map_projected_uv(rows: [[f32; 4]; 2], position: [f32; 3]) -> [f32; 2] {
    rows.map(|row| row[0] * position[0] + row[1] * position[1] + row[2] * position[2] + row[3])
}

#[test]
fn consecration_ground_opacity_uses_full_weight_track_zero() {
    let model = model(1248077);
    let mut binding = batch_binding(&model, &model.batches[0], &[]).unwrap();
    assert_eq!(binding.texture_weights[0], Some(0));
    assert_eq!(binding.texture_weights[1], Some(1));
    binding.color = None;

    let tracks = MaterialTracks::of(&model);
    let sample = sample_material(&tracks, &binding, tracks.stand_time(5_000));
    assert_eq!(sample.texture_weights[0], 1.0);
    assert!((sample.texture_weights[1] - 0.400_006_1).abs() < 1.0e-6);
    assert_eq!(sample.opacity, sample.texture_weights[0]);
}

const CONSECRATION_ZERO_ALPHA_MS: u32 = 333;
const CONSECRATION_FULL_ALPHA_MS: u32 = 367;

#[test]
fn consecration_ground_opacity_uses_animated_colour_alpha() {
    let model = model(1248077);
    let binding = batch_binding(&model, &model.batches[0], &[]).unwrap();
    assert_eq!(binding.color, Some(0));
    assert_eq!(binding.texture_weights[0], Some(0));

    let tracks = MaterialTracks::of(&model);
    let sample = |time_ms| {
        sample_material(
            &tracks,
            &binding,
            m2_material::MaterialTime {
                sequence: 0,
                time_ms,
                global_ms: 0,
            },
        )
    };
    let transparent = sample(CONSECRATION_ZERO_ALPHA_MS);
    assert_eq!(transparent.mesh_color, [0.0; 3]);
    assert_eq!(transparent.texture_weights[0], 1.0);
    assert_eq!(transparent.opacity, 0.0);

    let visible = sample(CONSECRATION_FULL_ALPHA_MS);
    assert_eq!(visible.mesh_color, [1.0; 3]);
    assert_eq!(visible.texture_weights[0], 1.0);
    assert_eq!(visible.opacity, 1.0);
}

#[test]
fn projected_uv_rows_reconstruct_rotated_section_uvs() {
    let positions = [
        [10.0, -4.0, 2.0],
        [14.0, -3.0, 2.0],
        [8.0, -3.0, 5.0],
        [12.0, -2.0, 5.0],
    ];
    let uvs = [[0.2, 0.7], [1.2, 0.5], [-0.1, 1.7], [0.9, 1.5]];
    let rows = m2::projected_uv_rows(&positions, &uvs).unwrap();

    for (position, expected) in positions.iter().zip(uvs) {
        let actual = map_projected_uv(rows, *position);
        for axis in 0..2 {
            assert!((actual[axis] - expected[axis]).abs() < 1.0e-5);
        }
    }
    assert!(m2::projected_uv_rows(&positions[..2], &uvs[..2]).is_err());

    let bent_positions = [positions[0], positions[1], positions[2], [12.0, -2.5, 5.0]];
    let non_affine_uvs = [[0.2, 0.7], [1.2, 0.5], [-0.1, 1.7], [3.0, -1.0]];
    let rows = m2::projected_uv_rows(&bent_positions, &non_affine_uvs).unwrap();
    for index in 0..3 {
        let actual = map_projected_uv(rows, bent_positions[index]);
        assert!((actual[0] - non_affine_uvs[index][0]).abs() < 1.0e-5);
        assert!((actual[1] - non_affine_uvs[index][1]).abs() < 1.0e-5);
    }
    assert_ne!(map_projected_uv(rows, bent_positions[3]), non_affine_uvs[3]);
}

#[test]
fn projected_uv_rows_survive_ground_drape_with_a_one_axis_first_triangle() {
    let source_positions = [
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        [1.0, 0.0, 1.0],
        [0.5, 0.0, 0.0],
    ];
    let source_uvs = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.0, 0.5]];
    let projected_rows = m2::projected_uv_rows(&source_positions, &source_uvs).unwrap();
    let draped_positions = [
        [0.0, 0.0, 0.0],
        [1.0, 0.4, 0.0],
        [0.5, -0.2, 0.0],
        [0.0, 0.1, 1.0],
        [1.0, -0.1, 1.0],
    ];
    let draped_uvs = [
        source_uvs[0],
        source_uvs[2],
        source_uvs[4],
        source_uvs[1],
        source_uvs[3],
    ];

    for (position, expected) in draped_positions.iter().zip(draped_uvs) {
        let actual = map_projected_uv(projected_rows, *position);
        for axis in 0..2 {
            assert!((actual[axis] - expected[axis]).abs() < 1.0e-5);
        }
    }

    let first_draped_triangle = m2::projected_uv_rows(&draped_positions[..3], &draped_uvs[..3])
        .expect("the draped first triangle is not collinear in 3D");
    let remapped = map_projected_uv(first_draped_triangle, draped_positions[3]);
    assert!((remapped[0] - draped_uvs[3][0]).abs() > 0.5);
}

#[test]
fn projected_uv_rows_cover_each_retail_ground_mask_section() {
    for (fdid, unit_index) in [(1248077, 0), (1522961, 0), (1522961, 1)] {
        let model = model(fdid);
        let unit = &model.batches[unit_index];
        let submesh = &model.submeshes[usize::from(unit.submesh_index)];
        let arrays = m2::submesh_arrays(&model, submesh).unwrap();
        let rows = m2::projected_uv_rows(&arrays.positions, &arrays.uv)
            .unwrap_or_else(|error| panic!("model {fdid} batch {unit_index}: {error}"));

        for (position, expected) in arrays.positions.iter().zip(&arrays.uv) {
            let actual = map_projected_uv(rows, *position);
            for axis in 0..2 {
                assert!(
                    (actual[axis] - expected[axis]).abs() < 1.0e-3,
                    "model {fdid} batch {unit_index} vertex {position:?}: {actual:?} != {expected:?}"
                );
            }
        }
    }
}

/// Alpha lookup over a texture's texel grid, by normalised texture coordinate.
fn sample_alpha(fdid: u32) -> Option<Box<dyn Fn(f32, f32) -> f32>> {
    let image = texture(fdid)?;
    let (width, height) = (image.width as usize, image.height as usize);
    Some(Box::new(move |u: f32, v: f32| {
        let x = ((u.rem_euclid(1.0) * width as f32) as usize).min(width - 1);
        let y = ((v.rem_euclid(1.0) * height as f32) as usize).min(height - 1);
        f32::from(image.pixels[(y * width + x) * 4 + 3]) / 255.0
    }))
}
