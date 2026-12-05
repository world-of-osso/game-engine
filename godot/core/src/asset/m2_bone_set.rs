//! A model's BFID table and the sparse affine offsets of its `.bone` companion.

use glam::{Affine3A, Mat3, Vec3};
use wow_chunk::{ChunkIter, read_f32, read_u16, read_u32};

/// BFID belongs to the M2 when it has no external skeleton, or to the SKEL otherwise.
/// Parent skeletons can supply animation tracks, but do not own the body's bone indices.
pub fn bone_file_ids(model: &[u8], skeleton: Option<&[u8]>) -> Result<Vec<u32>, String> {
    let bytes = match skeleton {
        Some(skeleton) => skeleton,
        None if model.starts_with(b"MD21") => model,
        None => return Ok(Vec::new()), // A legacy MD20 file is not chunked.
    };
    let Some(payload) = find_chunk(bytes, b"BFID")? else {
        return Ok(Vec::new());
    };
    if payload.len() % 4 != 0 {
        return Err("BFID is not a u32 array".into());
    }
    (0..payload.len())
        .step_by(4)
        .map(|offset| read_u32(payload, offset))
        .collect()
}

fn find_chunk<'a>(bytes: &'a [u8], tag: &[u8; 4]) -> Result<Option<&'a [u8]>, String> {
    for chunk in ChunkIter::new(bytes) {
        let (kind, payload) = chunk?;
        if kind == tag {
            return Ok(Some(payload));
        }
    }
    Ok(None)
}

pub struct BoneSet(Box<[Option<Affine3A>]>);

impl BoneSet {
    /// Pair the u16 skeletal indices in BIDA with the 4×4 matrices in BOMT.
    pub fn parse(bytes: &[u8], bone_count: usize) -> Result<Self, String> {
        if read_u32(bytes, 0)? != 1 {
            return Err("Unsupported .bone version".into());
        }
        let chunks = &bytes[4..];
        let ids = find_chunk(chunks, b"BIDA")?.ok_or("Missing .bone BIDA")?;
        let matrices = find_chunk(chunks, b"BOMT")?.ok_or("Missing .bone BOMT")?;
        if ids.len() % 2 != 0 || matrices.len() % 64 != 0 || ids.len() / 2 != matrices.len() / 64 {
            return Err("Mismatched .bone BIDA and BOMT arrays".into());
        }
        let mut offsets = vec![None; bone_count].into_boxed_slice();
        for (index, matrix) in matrices.as_chunks::<64>().0.iter().enumerate() {
            let joint = usize::from(read_u16(ids, index * 2)?);
            let offset = offsets.get_mut(joint).ok_or_else(|| {
                format!(".bone bone {joint} is outside a {bone_count}-bone skeleton")
            })?;
            *offset = Some(parse_offset(matrix)?);
        }
        Ok(Self(offsets))
    }

    pub fn affects(&self, bone: usize) -> bool {
        self.0[bone].is_some()
    }

    /// The native client applies BOMT to the animated linear transform, then adds
    /// the original pivot and sampled translation. `local` already contains both.
    pub fn compose_local(&self, bone: usize, mut local: Affine3A) -> Affine3A {
        if let Some(offset) = self.0[bone] {
            local.matrix3 = offset.matrix3 * local.matrix3;
            local.translation += offset.translation;
        }
        local
    }
}

fn parse_offset(bytes: &[u8]) -> Result<Affine3A, String> {
    let mut m = [0.0; 16];
    for (index, value) in m.iter_mut().enumerate() {
        *value = read_f32(bytes, index * 4)?;
    }
    if !m.iter().all(|value| value.is_finite())
        || [m[3], m[7], m[11], m[15]] != [0.0, 0.0, 0.0, 1.0]
    {
        return Err(".bone BOMT matrix is not finite affine data".into());
    }
    // Retail's row-vector storage is the transpose of the column-vector matrix.
    // Conjugate the linear part by the same WoW → Godot axes as the skeleton.
    const AXES: Mat3 = Mat3::from_cols(Vec3::X, Vec3::NEG_Z, Vec3::Y);
    let basis = Mat3::from_cols(
        Vec3::new(m[0], m[1], m[2]),
        Vec3::new(m[4], m[5], m[6]),
        Vec3::new(m[8], m[9], m[10]),
    );
    let translation = AXES * Vec3::new(m[12], m[13], m[14]);
    Ok(Affine3A::from_mat3_translation(
        AXES * basis * AXES.transpose(),
        translation,
    ))
}
