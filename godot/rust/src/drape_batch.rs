//! One spell batch's drape, independent of where its inputs come from: the vertex streams
//! read once per source mesh, and the drape over a floor and a surface query.

use std::collections::HashMap;
use std::sync::Arc;

use game_engine_core::ground_drape::{BatchMesh, DrapedBatch, GroundDrape};
use glam::Affine3A;
use godot::prelude::*;

/// A batch mesh's vertex streams, read from its Godot mesh.
pub(crate) struct BatchArrays {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub uvs2: Option<Vec<[f32; 2]>>,
    pub colors: Option<Vec<[f32; 4]>>,
    pub indices: Vec<u32>,
    pub normals: Option<Vec<[f32; 3]>>,
}

/// The result of draping one batch.
pub(crate) enum Drape {
    /// Qualifying batch with no surviving receiver triangles.
    NoSurface(DrapedBatch),
    /// Qualifying batch with invalid geometry or an exceeded resource budget.
    Invalid(String),
    /// The draped arrays and whether their winding normals must be negated.
    Draped(DrapedBatch, bool),
}

impl BatchArrays {
    pub fn mesh(&self) -> BatchMesh<'_> {
        BatchMesh {
            positions: &self.positions,
            normals: self.normals.as_deref().unwrap_or(&[]),
            uvs: &self.uvs,
            uvs2: self.uvs2.as_deref().filter(|stream| !stream.is_empty()),
            colors: self.colors.as_deref().filter(|stream| !stream.is_empty()),
            indices: &self.indices,
        }
    }

    /// Only previously classified ground batches reach this method.
    pub fn drape(
        &self,
        drape: &GroundDrape,
        placement: Affine3A,
        base_plane: f32,
        floor_at: &dyn Fn(f32, f32) -> Option<f32>,
        surface_at: &mut dyn FnMut(f32, f32, f32, f32) -> Option<f32>,
    ) -> Drape {
        let Some(draped) =
            drape.drape_batch(&self.mesh(), placement, base_plane, floor_at, surface_at)
        else {
            return Drape::Invalid(format!(
                "vertices={} uv={} uv2={:?} colors={:?} indices={} base_plane={} actual_plane={:?}",
                self.positions.len(),
                self.uvs.len(),
                self.uvs2.as_ref().map(Vec::len),
                self.colors.as_ref().map(Vec::len),
                self.indices.len(),
                base_plane,
                game_engine_core::ground_drape::ground_plane(&self.mesh(), placement),
            ));
        };
        if draped.indices.is_empty() {
            return Drape::NoSurface(draped);
        }
        let flip =
            winding_normals_are_inward(&self.positions, &self.indices, self.normals.as_deref());
        Drape::Draped(draped, flip)
    }
}

/// Whether the mesh's winding normals point into the surface. The drawn meshes carry
/// Godot's front-face winding, so a rebuilt mesh must negate them to keep the authored
/// lighting; the mesh's own normal stream decides, so a source that already agrees stays.
pub(crate) fn winding_normals_are_inward(
    positions: &[[f32; 3]],
    indices: &[u32],
    normals: Option<&[[f32; 3]]>,
) -> bool {
    let Some(normals) = normals else {
        return true;
    };
    let mut agreement = 0.0f32;
    for triangle in indices.as_chunks::<3>().0.iter().take(64) {
        let corners = [
            glam::Vec3::from_array(positions[triangle[0] as usize]),
            glam::Vec3::from_array(positions[triangle[1] as usize]),
            glam::Vec3::from_array(positions[triangle[2] as usize]),
        ];
        let winding = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
        let authored = triangle
            .iter()
            .map(|&index| glam::Vec3::from_array(normals[index as usize]))
            .sum::<glam::Vec3>();
        agreement += winding.dot(authored);
    }
    agreement < 0.0
}

/// Recover the exactly vertical directions from ArrayMesh's octahedral UNORM16 normals.
/// Godot's rendering_server.cpp ARRAY_NORMAL writer truncates each encoded component
/// to u16, then surface_get_arrays decodes the stored coordinates. Match only the two
/// encoded vertical directions (within float32 rounding), not a yard or angle threshold.
fn decode_authored_axis(normal: Vector3) -> [f32; 3] {
    let max = f32::from(u16::MAX);
    let middle = f32::from(u16::MAX / 2) / max;
    let axis = if normal.y >= 0.0 {
        Vector3::UP
    } else {
        Vector3::DOWN
    };
    let end = if normal.y >= 0.0 { 1.0 } else { 0.0 };
    let encoded_axis = Vector3::octahedron_decode(Vector2::new(middle, end));
    let delta = normal - encoded_axis;
    let normal = if delta.x.abs().max(delta.y.abs()).max(delta.z.abs()) <= f32::EPSILON {
        axis
    } else {
        normal
    };
    [normal.x, normal.y, normal.z]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packed_normal(normal: Vector3) -> Vector3 {
        let encoded = normal.octahedron_encode();
        let max = f32::from(u16::MAX);
        let component = |value: f32| f32::from((value * max) as u16) / max;
        Vector3::octahedron_decode(Vector2::new(component(encoded.x), component(encoded.y)))
    }

    #[test]
    fn empty_optional_godot_streams_do_not_hide_a_valid_batch() {
        let arrays = BatchArrays {
            positions: vec![[-1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [1.0, 0.0, 1.0]],
            normals: Some(vec![[0.0, 1.0, 0.0]; 3]),
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
            uvs2: Some(vec![]),
            colors: Some(vec![]),
            indices: vec![0, 1, 2],
        };
        let drape = GroundDrape::new(
            shared::ground::PLAYER_STEP_UP_HEIGHT,
            shared::movement::GROUND_SNAP_THRESHOLD,
            shared::ground::min_walkable_normal_y(),
        );
        let Drape::Draped(batch, _) = arrays.drape(
            &drape,
            Affine3A::IDENTITY,
            0.0,
            &|_, _| Some(0.0),
            &mut |_, _, _, _| Some(0.0),
        ) else {
            panic!("empty optional streams are absent, not invalid")
        };
        assert!(!batch.indices.is_empty());
        assert!(batch.uvs2.is_none() && batch.colors.is_none());
    }

    #[test]
    fn godot_packed_vertical_normals_still_classify_as_ground() {
        let positions = [[-1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [1.0, 0.0, 1.0]];
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        let indices = [0, 1, 2];
        for normal in [
            Vector3::UP,
            Vector3::DOWN,
            Vector3::RIGHT,
            Vector3::new(0.01, 1.0, 0.0).normalized(),
        ] {
            let stored = packed_normal(normal);
            let normals = [decode_authored_axis(stored); 3];
            let mesh = BatchMesh {
                positions: &positions,
                normals: &normals,
                uvs: &uvs,
                uvs2: None,
                colors: None,
                indices: &indices,
            };
            let actual = game_engine_core::ground_drape::ground_plane(&mesh, Affine3A::IDENTITY);
            let expected = if normal == Vector3::UP || normal == Vector3::DOWN {
                Some(0.0)
            } else {
                None
            };
            assert_eq!(actual, expected, "authored {normal:?}, stored {stored:?}");
        }
    }
}

/// The vertex streams of `mesh`'s single surface; `None` for any other mesh, or one
/// without positions or UVs, which is not a drapeable batch.
fn read_batch(mesh: &Gd<godot::classes::ArrayMesh>) -> Option<BatchArrays> {
    use godot::classes::mesh::ArrayType;
    if mesh.get_surface_count() != 1 {
        return None;
    }
    let arrays = mesh.surface_get_arrays(0);
    let array = |kind: ArrayType| {
        arrays
            .get(kind.ord() as usize)
            .filter(|value| !value.is_nil())
    };
    let positions = array(ArrayType::VERTEX)?
        .try_to::<PackedVector3Array>()
        .ok()?;
    let uvs = array(ArrayType::TEX_UV)?
        .try_to::<PackedVector2Array>()
        .ok()?;
    let positions: Vec<[f32; 3]> = positions
        .as_slice()
        .iter()
        .map(|point| [point.x, point.y, point.z])
        .collect();
    let uvs: Vec<[f32; 2]> = uvs.as_slice().iter().map(|uv| [uv.x, uv.y]).collect();
    let uvs2: Option<Vec<[f32; 2]>> = array(ArrayType::TEX_UV2)
        .and_then(|value| value.try_to::<PackedVector2Array>().ok())
        .map(|uvs| uvs.as_slice().iter().map(|uv| [uv.x, uv.y]).collect());
    let colors: Option<Vec<[f32; 4]>> = array(ArrayType::COLOR)
        .and_then(|value| value.try_to::<PackedColorArray>().ok())
        .map(|colors| {
            colors
                .as_slice()
                .iter()
                .map(|color| [color.r, color.g, color.b, color.a])
                .collect()
        });
    let indices: Vec<u32> = array(ArrayType::INDEX)
        .and_then(|value| value.try_to::<PackedInt32Array>().ok())
        .filter(|indices| !indices.is_empty())
        .map(|indices| {
            indices
                .as_slice()
                .iter()
                .filter_map(|index| (*index >= 0).then_some(*index as u32))
                .collect()
        })
        .unwrap_or_else(|| (0..positions.len() as u32).collect());
    let normals: Option<Vec<[f32; 3]>> = array(ArrayType::NORMAL)
        .and_then(|value| value.try_to::<PackedVector3Array>().ok())
        .map(|normals| {
            normals
                .as_slice()
                .iter()
                .copied()
                .map(decode_authored_axis)
                .collect()
        });
    Some(BatchArrays {
        positions,
        uvs,
        uvs2,
        colors,
        indices,
        normals,
    })
}

/// Most source meshes [`BatchArraysCache`] keeps; reached, it starts over.
const BATCH_ARRAYS_CAPACITY: usize = 512;

/// Vertex streams by source mesh. Kit batch meshes are shared and never change, so their
/// streams are read from Godot once instead of on every drape.
#[derive(Default)]
pub(crate) struct BatchArraysCache {
    arrays: HashMap<InstanceId, Option<Arc<BatchArrays>>>,
}

impl BatchArraysCache {
    /// `mesh`'s streams; `None` when it is not a drapeable batch.
    pub fn read(&mut self, mesh: &Gd<godot::classes::ArrayMesh>) -> Option<Arc<BatchArrays>> {
        let key = mesh.instance_id();
        if let Some(arrays) = self.arrays.get(&key) {
            return arrays.clone();
        }
        if self.arrays.len() >= BATCH_ARRAYS_CAPACITY {
            self.arrays.clear();
        }
        let arrays = read_batch(mesh).map(Arc::new);
        self.arrays.insert(key, arrays.clone());
        arrays
    }
}
