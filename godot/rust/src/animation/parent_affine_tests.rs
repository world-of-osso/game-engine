use super::{AnimationState, wow_vec3};
use game_engine_core::{asset::m2_format::m2_anim, m2, m2_inheritance};
use glam::{Affine3A, Quat, Vec3};
use std::{fs, path::PathBuf};

// Retail product-qualified model, primary SFID, SKID and SKPD.
const EXCEPTIONS: [(u32, u32, u32, u32, usize, usize); 7] = [
    (1738454, 1738507, 2175336, 1964411, 39, 1),
    (1029309, 1029519, 2182500, 1964411, 39, 2),
    (1699583, 1699637, 2183342, 2138400, 3, 0),
    (1786170, 1786226, 2199377, 2184855, 1, 0),
    (1786229, 1786279, 2199360, 2184754, 9, 0),
    (1934101, 1934266, 2404278, 2175552, 14, 0),
    (1968587, 1968878, 1969462, 1964411, 0, 1),
];

fn fixture(model: u32, skin: u32, child: u32, parent: u32) -> m2::Model {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/products/wow/88d5e8ef05ec5a8446cdec93d142d7c6/models");
    let read = |id, ext| fs::read(root.join(format!("{id}.{ext}"))).unwrap();
    let bytes = read(model, "m2");
    let skeleton = read(child, "skel");
    assert_eq!(
        m2::parse_asset_references(&bytes).unwrap().skeleton_fdid,
        Some(child)
    );
    assert_eq!(
        game_engine_core::asset::m2_format::parser::parent_skeleton_fdid(&skeleton).unwrap(),
        Some(parent)
    );
    // Both test clips (child Stand, parent Death) have embedded keys (flag 0x20).
    let mut model =
        m2::parse_model_with_skeleton(&bytes, &read(skin, "skin"), Some(&skeleton), |_| None)
            .unwrap();
    model.parent_animation =
        Some(m2::parse_parent_animation(&bytes, &read(parent, "skel"), |_| None).unwrap());
    model
}

fn point(p: [f32; 3]) -> Vec3 {
    let v = wow_vec3(p);
    Vec3::new(v.x, v.y, v.z)
}

// Independent oracle in M2 *skin-matrix* coordinates, not native pivoted joints.
// WebWowViewerCpp animationManager.cpp:392–494.
fn reference_matrix(
    parent: &m2::ParentAnimation,
    index: usize,
    seq: usize,
    time: u32,
    global: f64,
    cache: &mut [Option<Affine3A>],
) -> Affine3A {
    if let Some(matrix) = cache[index] {
        return matrix;
    }
    let bone = &parent.bones[index];
    let pivot = point(bone.pivot);
    let mut basis = Affine3A::IDENTITY;
    if bone.parent_bone_id >= 0 {
        let ancestor = reference_matrix(
            parent,
            bone.parent_bone_id as usize,
            seq,
            time,
            global,
            cache,
        );
        basis = m2_inheritance::select_parent(ancestor, Affine3A::IDENTITY, pivot, bone.flags);
    }
    if bone.flags & 0x280 != 0 {
        let track = &parent.bone_tracks[index];
        let at = m2::AnimTime {
            sequence: seq,
            time_ms: time,
            global_ms: global,
            global_sequences: &parent.global_sequences,
        };
        let (timeline, ms) = at.track_time(&track.translation);
        let t = m2_anim::evaluate_vec3_track(&track.translation, timeline, ms)
            .map(point)
            .unwrap_or(Vec3::ZERO);
        let (timeline, ms) = at.track_time(&track.rotation);
        let r = m2_anim::evaluate_rotation_track(&track.rotation, timeline, ms)
            .map(|q| Quat::from_array(q).normalize())
            .unwrap_or(Quat::IDENTITY);
        let (timeline, ms) = at.track_time(&track.scale);
        let s = m2_anim::evaluate_vec3_track(&track.scale, timeline, ms)
            .map(|s| Vec3::new(s[0], s[2], s[1]))
            .unwrap_or(Vec3::ONE);
        basis = basis
            * Affine3A::from_translation(pivot)
            * Affine3A::from_scale_rotation_translation(s, r, t)
            * Affine3A::from_translation(-pivot);
    }
    cache[index] = Some(basis);
    basis
}

fn close(a: Affine3A, b: Affine3A, context: impl std::fmt::Display) {
    // Compare the transformed origin and all unit basis points to catch shear as well as translation.
    for p in [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z] {
        assert!(
            a.transform_point3(p).distance(b.transform_point3(p)) < 0.0001,
            "{context}: {a:?} != {b:?}"
        );
    }
}

fn endpoint(model: &m2::Model, state: &AnimationState, source: usize, time: u32) -> Vec<Affine3A> {
    let parent = model.parent_animation.as_ref().unwrap();
    let mut cache = vec![None; parent.bones.len()];
    (0..parent.bones.len())
        .map(|i| reference_matrix(parent, i, source, time, state.global_ms, &mut cache))
        .collect()
}

fn palette(state: &AnimationState) -> Vec<Affine3A> {
    state.compose_frame(state.sampled_frame())
}

#[test]
fn retail_parent_death_composes_its_own_hierarchies_and_flags() {
    for (id, skin, child, parent, hierarchies, flags) in EXCEPTIONS {
        let model = fixture(id, skin, child, parent);
        let bank = model.parent_animation.as_ref().unwrap();
        assert_eq!(
            model
                .bones
                .iter()
                .zip(&bank.bones)
                .filter(|(a, b)| a.parent_bone_id != b.parent_bone_id)
                .count(),
            hierarchies,
            "{id}"
        );
        assert_eq!(
            model
                .bones
                .iter()
                .zip(&bank.bones)
                .filter(|(a, b)| (a.flags ^ b.flags) & 0x0400_007f != 0)
                .count(),
            flags,
            "{id}"
        );
        let source = bank
            .sequences
            .iter()
            .position(|s| s.id == 1 && s.variation_id == 0)
            .unwrap();
        assert_ne!(bank.sequences[source].flags & 0x20, 0);
        let mut state = AnimationState::new(&model).unwrap();
        assert!(state.select_animation_id(1, false).unwrap(), "{id}");
        assert!(state.current >= model.sequences.len());
        let mut endpoints = Vec::new();
        for time in [
            0,
            bank.sequences[source].duration / 2,
            bank.sequences[source].duration,
        ] {
            state.seek_fixed_time_ms(f64::from(time)).unwrap();
            let actual = palette(&state);
            let expected = endpoint(&model, &state, source, time);
            for (i, (&joint, &matrix)) in actual.iter().zip(&expected).enumerate() {
                close(
                    joint * Affine3A::from_translation(-point(model.bones[i].pivot)),
                    matrix,
                    format!("{id} t={time} bone={i}"),
                );
            }
            // Same native joint and child-bind-relative offset used by BoneAttachment3D.
            for (i, attachment) in model.attachments.iter().enumerate() {
                let bone = attachment.bone as usize;
                let position = point(attachment.position);
                let local = position - point(model.bones[bone].pivot);
                assert!(
                    actual[bone]
                        .transform_point3(local)
                        .distance(expected[bone].transform_point3(position))
                        < 0.0001,
                    "{id} attachment {i}"
                );
            }
            endpoints.push(expected);
        }
        assert!(
            endpoints[0]
                .iter()
                .zip(&endpoints[2])
                .any(|(a, b)| a.translation.distance(b.translation) > 0.01),
            "{id} Death has real motion"
        );
    }
}

#[test]
fn retail_cross_bank_transition_preserves_endpoints_and_interruption() {
    for (id, skin, child, parent, _, _) in EXCEPTIONS {
        let model = fixture(id, skin, child, parent);
        let mut state = AnimationState::new(&model).unwrap();
        state.advance(300.0).unwrap();
        let stand = palette(&state);
        state.select_animation_id(1, false).unwrap();
        for (a, b) in palette(&state).into_iter().zip(stand) {
            close(a, b, id);
        }
        let half = state.transition.as_ref().unwrap().duration_ms / 2.0;
        state.advance(f64::from(half)).unwrap();
        let transition = state.transition.as_ref().unwrap();
        let &super::Outgoing::Sequence { index, time_ms } = &transition.outgoing else {
            panic!("missing outgoing Stand")
        };
        let from = state.compose_frame(state.sample_frame(index, time_ms));
        let to = state.compose_frame(state.sample_frame(state.current, state.time_ms));
        let mixed = palette(&state);
        for ((actual, from), to) in mixed.iter().zip(from).zip(to) {
            for p in [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z] {
                assert!(
                    actual
                        .transform_point3(p)
                        .distance(from.transform_point3(p).lerp(to.transform_point3(p), 0.5))
                        < 0.0001,
                    "{id} half blend"
                );
            }
        }
        state.select_animation_id(0, true).unwrap();
        for (a, b) in palette(&state).into_iter().zip(mixed) {
            close(a, b, id);
        }
        state.advance(75.0).unwrap();
        let interrupted = palette(&state);
        state.select_animation_id(1, false).unwrap();
        for (a, b) in palette(&state).into_iter().zip(interrupted) {
            close(a, b, id);
        }
        state.advance(6000.0).unwrap();
        let child_id = state.sequences[state.current].id;
        assert!(
            child_id == 1 || child_id == 6,
            "{id} finished death: {child_id}"
        );
        state.select_animation_id(0, true).unwrap();
        state.advance(400.0).unwrap();
        assert_eq!(state.sequences[state.current].id, 0);
        assert!(matches!(state.sampled_frame(), super::PoseFrame::Child(_)));
    }
}
