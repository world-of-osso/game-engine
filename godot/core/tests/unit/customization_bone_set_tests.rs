use super::*;
use crate::{
    asset::m2_bone_set::BoneSet,
    customization_data::{CustomizationDb, selected_bone_set},
    m2,
};
use glam::{Affine3A, Mat3, Vec3};

const RETAIL_MODELS: &str = "products/wow/88d5e8ef05ec5a8446cdec93d142d7c6/models";

fn retail_source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn retail_catalog() -> CustomizationDb {
    let data = retail_source();
    let csv_dir = data.join(crate::player_model_data::RETAIL_DB2_DIR);
    let mut sources = required_csv_paths(&csv_dir).to_vec();
    sources.push(csv_dir.join(BONE_SET_CSV));
    let conn = Connection::open_in_memory().unwrap();
    build_cache(&conn, &data, &csv_dir, &sources).unwrap();
    let raw = crate::customization_query_data::query_customization_raw_data(
        &conn,
        RaceModels::load(&csv_dir).unwrap(),
    )
    .unwrap();
    let mut catalog = CustomizationDb::from_raw(&raw);
    catalog.load_requirements(&csv_dir).unwrap();
    catalog
}

struct FaceFixture {
    race: u8,
    model: u32,
    skin: u32,
    skeleton: u32,
    joint: u8,
    choices: [(u32, u32, u32, usize, Vec3); 2],
}

#[test]
fn retail_faces_select_real_bfid_and_move_weighted_vertices() {
    let db = retail_catalog();
    verify_faces(
        &db,
        FaceFixture {
            race: 1,
            model: 1011653,
            skin: 1012983,
            skeleton: 2138400,
            joint: 52,
            choices: [
                (20, 582, 1054937, 28, Vec3::new(0.0, 0.0, -0.00606950)),
                (21, 583, 1054931, 31, Vec3::new(0.0, 0.0, 0.00309192)),
            ],
        },
    );
    verify_faces(
        &db,
        FaceFixture {
            race: 6,
            model: 968705,
            skin: 968755,
            skeleton: 1839011,
            joint: 65,
            choices: [
                (1074, 260, 1067023, 40, Vec3::new(0.0, 0.0, -0.01124536)),
                (
                    1075,
                    261,
                    1067017,
                    23,
                    Vec3::new(-0.00653052, -0.00826144, 0.01087242),
                ),
            ],
        },
    );
}

fn verify_faces(db: &CustomizationDb, fixture: FaceFixture) {
    let root = retail_source().join(RETAIL_MODELS);
    let read = |fdid, ext| std::fs::read(root.join(format!("{fdid}.{ext}"))).unwrap();
    let skeleton = read(fixture.skeleton, "skel");
    let model = m2::parse_model_with_skeleton(
        &read(fixture.model, "m2"),
        &read(fixture.skin, "skin"),
        Some(&skeleton),
        |_| None,
    )
    .unwrap();
    let joint = usize::from(fixture.joint);
    let weight_of_joint = |vertex: &m2::Vertex| {
        vertex
            .bone_indices
            .iter()
            .zip(vertex.bone_weights)
            .find_map(|(&bone, weight)| (bone == fixture.joint).then_some(weight))
            .unwrap_or(0)
    };
    let vertex = model
        .vertices
        .iter()
        .max_by_key(|vertex| weight_of_joint(vertex))
        .expect("real M2 contains vertices");
    let weight = f32::from(weight_of_joint(vertex)) / f32::from(u8::MAX);
    assert!(weight > 0.0, "no vertices weighted to face bone {joint}");
    let point = engine_axes(vertex.position);
    let pivot = engine_axes(model.bones[joint].pivot);
    let lower = Affine3A::from_translation(-pivot);
    let upper = Affine3A::from_translation(pivot);
    let positions = fixture.choices.map(|(choice, row, fdid, count, delta)| {
        let choice = db.choice_by_id(fixture.race, 0, choice).unwrap();
        assert!(!choice.has_unsupported_effects);
        let selection = selected_bone_set(&[choice], fixture.model).unwrap();
        assert_eq!((selection.id, selection.bone_fdid), (row, fdid));
        assert!(model.bone_file_ids.contains(&fdid));
        let set = BoneSet::parse(&read(fdid, "bone"), model.bones.len()).unwrap();
        assert_eq!(
            (0..model.bones.len())
                .filter(|&bone| set.affects(bone))
                .count(),
            count
        );
        let bind = lower.transform_point3(point);
        let moved = set.compose_local(joint, upper).transform_point3(bind);
        // Isolate this influence of the real vertex; the others stay in the bind pose.
        let skinned = point.lerp(moved, weight);
        assert!(
            (skinned - point).abs_diff_eq(delta * weight, 1e-6),
            "bone {joint}, FDID {fdid}"
        );
        skinned
    });
    assert!(!positions[0].abs_diff_eq(positions[1], 1e-3));
}

fn engine_axes([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x, z, -y)
}

#[test]
fn retail_orc_face_selects_only_the_related_pose_for_the_displayed_model() {
    let db = retail_catalog();
    let find = |id| db.choice_by_id(2, 0, id).unwrap();
    let face = find(384);
    let hunched = find(438);
    let upright = find(439);
    assert!(selected_bone_set(&[face], 917116).is_none());
    assert!(selected_bone_set(&[face, upright], 917116).is_none());
    assert!(selected_bone_set(&[face, hunched], 1968587).is_none());
    assert_eq!(
        selected_bone_set(&[face, hunched], 917116)
            .unwrap()
            .bone_fdid,
        1054841
    );
    assert_eq!(
        selected_bone_set(&[face, upright], 1968587)
            .unwrap()
            .bone_fdid,
        2016357
    );
}

#[test]
fn bone_set_affine_offset_does_not_rotate_the_pivot_or_animation_translation() {
    let source = retail_source().join(RETAIL_MODELS).join("1067017.bone");
    let bytes = std::fs::read(source).unwrap();
    let set = BoneSet::parse(&bytes, 256).unwrap();
    // Joint 72 in Tauren Face 1 turns in the X/Z plane and has a nonuniform basis.
    let source = retail_source().join(RETAIL_MODELS).join("1067023.bone");
    let scale_and_rotation = std::fs::read(source).unwrap();
    let rotated_set = BoneSet::parse(&scale_and_rotation, 256).unwrap();
    let bone = 72;
    let sample =
        Affine3A::from_mat3_translation(Mat3::from_rotation_x(1.1), Vec3::new(1.0, 2.0, 3.0));
    let offset = rotated_set.compose_local(bone, Affine3A::IDENTITY);
    assert!(
        Vec3::from(offset.matrix3.x_axis)
            .abs_diff_eq(Vec3::new(0.99877715, 0.04942029, 0.00002973), 1e-7)
    );
    let moved = rotated_set.compose_local(bone, sample);
    assert!((moved.translation - sample.translation).abs_diff_eq(offset.translation, 1e-6));
    assert_eq!(moved.matrix3, offset.matrix3 * sample.matrix3);
    assert!(
        (moved.matrix3 - sample.matrix3 * offset.matrix3)
            .x_axis
            .length()
            > 0.001
    );
    assert_eq!(set.compose_local(0, sample), sample);
    assert!(BoneSet::parse(&bytes, 60).is_err());
    assert!(BoneSet::parse(&bytes[..bytes.len() - 1], 256).is_err());
}
