use super::{AnimationState, MIN_MOVEMENT_BLEND_MS, MaterialSnapshot, MaterialTracks};
use game_engine_core::{asset::m2_format::m2_anim, m2};

fn sequence(id: u16, duration: u32, blend_time: u16) -> m2::Sequence {
    m2::Sequence {
        id,
        variation_id: 0,
        duration,
        movespeed: 0.0,
        flags: 0,
        blend_time,
        frequency: 1,
        replay: [0, 0],
        variation_next: -1,
        alias_next: 0,
        bounds: [[0.0; 3]; 2],
    }
}

fn track<T>(values: Vec<T>) -> m2::AnimTrack<T> {
    m2_anim::AnimTrack {
        interpolation_type: 1,
        global_sequence: -1,
        sequences: values
            .into_iter()
            .map(|value| (vec![0], vec![value]))
            .collect(),
    }
}

pub(super) fn player(with_running_landing: bool) -> AnimationState {
    let mut sequences = vec![
        sequence(0, 500, 100),
        sequence(5, 500, 200),
        sequence(37, 200, 80),
        sequence(38, 300, 80),
        sequence(39, 250, 80),
    ];
    if with_running_landing {
        sequences.push(sequence(187, 250, 80));
    }
    let translation = track(
        (0..sequences.len())
            .map(|index| [index as f32 * 2.0, 0.0, 0.0])
            .collect(),
    );
    let material_tracks = MaterialTracks {
        global_sequences: Vec::new(),
        stand_ms: 0,
        colors: Vec::new(),
        weights: Vec::new(),
        transforms: Vec::new(),
    };
    let tracks: std::sync::Arc<Vec<m2::BoneAnimTracks>> = vec![m2::BoneAnimTracks {
        translation,
        rotation: track(vec![
            [0, 0, 0, 32767];
            if with_running_landing { 6 } else { 5 }
        ]),
        scale: track(vec![
            [1.0, 1.0, 1.0];
            if with_running_landing { 6 } else { 5 }
        ]),
    }]
    .into();
    AnimationState {
        plans: super::sequence_plan::SequencePlans::shared(&tracks, sequences.len()),
        material_snapshot: MaterialSnapshot::new(&material_tracks),
        material_tracks,
        sequence_animated: vec![false; sequences.len()],
        release_ms: vec![None; sequences.len()],
        action_events: vec![Vec::new(); sequences.len()],
        footfall_tracks: Vec::new(),
        fired_events: Vec::new(),
        sequences,
        global_sequences: Vec::new(),
        global_ms: 0.0,
        parent: None,
        affine_banks: None,
        pose_context: Default::default(),
        tracks,
        local_pivots: vec![godot::builtin::Vector3::ZERO],
        current: 0,
        replacements: Default::default(),
        source_id: 0,
        completion_id: None,
        time_ms: 0.0,
        looping: true,
        vary_loops: true,
        transition: None,
        random_state: 0,
        action: None,
        mount_special_end: None,
        rider_kits: None,
        kit_bones: Default::default(),
        upper_body: vec![false],
        legs_free: true,
        locomotion_speed: None,
        work_period_ms: None,
        pose_transition: false,
        momentum: Default::default(),
    }
}

fn fluid_player() -> AnimationState {
    let mut player = player(true);
    for id in [40, 41, 42, 43, 44, 45, 11, 12] {
        player.sequences.push(sequence(id, 500, 80));
        player.sequence_animated.push(false);
        player.release_ms.push(None);
        player.action_events.push(Vec::new());
        let tracks = std::sync::Arc::make_mut(&mut player.tracks);
        tracks[0]
            .translation
            .sequences
            .push((vec![0], vec![[id as f32, 0.0, 0.0]]));
        tracks[0]
            .rotation
            .sequences
            .push((vec![0], vec![[0, 0, 0, 32767]]));
        tracks[0].scale.sequences.push((vec![0], vec![[1.0; 3]]));
    }
    player
}

fn current_id(player: &AnimationState) -> u16 {
    player.sequences[player.current].id
}

fn assert_pose_continuous(
    player: &mut AnimationState,
    movement: u16,
    jumping: bool,
    forward: bool,
) {
    let before = player.poses()[0].origin;
    assert!(
        player
            .update_locomotion(movement, jumping, forward)
            .unwrap()
    );
    assert!(before.distance_to(player.poses()[0].origin) < 0.0001);
    assert!(player.transition.as_ref().unwrap().duration_ms >= MIN_MOVEMENT_BLEND_MS);
}

#[test]
fn early_landing_interrupts_jump_start_without_a_pose_snap() {
    for (movement, forward, landing) in [(0, false, 39), (5, true, 187)] {
        let mut player = player(true);
        assert_pose_continuous(&mut player, movement, true, forward);
        assert_eq!(current_id(&player), 37);
        player.advance(75.0).unwrap();
        assert_pose_continuous(&mut player, movement, false, forward);
        assert_eq!(current_id(&player), landing);
        assert!(!player.looping);
    }
}

#[test]
fn airborne_jump_start_enters_loop_without_restarting_it() {
    let mut player = player(true);
    assert_pose_continuous(&mut player, 0, true, false);
    player.advance(200.0).unwrap();
    assert_pose_continuous(&mut player, 0, true, false);
    assert_eq!(current_id(&player), 38);
    assert!(player.looping);
    player.advance(650.0).unwrap();
    let loop_time = player.time_ms;
    assert!(!player.update_locomotion(0, true, false).unwrap());
    assert_eq!(current_id(&player), 38);
    assert_eq!(player.time_ms, loop_time);
    assert_pose_continuous(&mut player, 0, false, false);
    assert_eq!(current_id(&player), 39);
    assert!(!player.looping);
}

#[test]
fn landing_holds_until_complete_then_resumes_latest_movement() {
    let mut player = player(true);
    player.update_locomotion(0, true, false).unwrap();
    player.advance(200.0).unwrap();
    player.update_locomotion(0, true, false).unwrap();
    player.advance(40.0).unwrap();
    assert_pose_continuous(&mut player, 0, false, false);
    assert_eq!(current_id(&player), 39);
    player.advance(125.0).unwrap();
    let landing_time = player.time_ms;
    let blend_elapsed = player.transition.as_ref().unwrap().elapsed_ms;
    assert!(!player.update_locomotion(5, true, true).unwrap());
    assert_eq!(current_id(&player), 39);
    assert_eq!(player.time_ms, landing_time);
    assert_eq!(
        player.transition.as_ref().unwrap().elapsed_ms,
        blend_elapsed
    );
    player.advance(125.0).unwrap();
    assert_pose_continuous(&mut player, 5, false, true);
    assert_eq!(current_id(&player), 5);
    assert!(player.looping);
    let resumed = player.time_ms;
    assert!(!player.update_locomotion(5, false, true).unwrap());
    assert_eq!(player.time_ms, resumed);
}

#[test]
fn running_landing_requires_forward_run_and_available_clip() {
    for (available, forward, expected) in [(true, true, 187), (true, false, 39), (false, true, 39)]
    {
        let mut player = player(available);
        player.update_locomotion(0, true, false).unwrap();
        player.advance(200.0).unwrap();
        player.update_locomotion(0, true, false).unwrap();
        assert_pose_continuous(&mut player, 5, false, forward);
        assert_eq!(current_id(&player), expected);
        player.advance(75.0).unwrap();
        let time = player.time_ms;
        assert!(!player.update_locomotion(0, false, false).unwrap());
        assert_eq!(player.time_ms, time);
        assert_eq!(current_id(&player), expected);
        player.advance(175.0).unwrap();
        assert_pose_continuous(&mut player, 0, false, false);
        assert_eq!(current_id(&player), 0);
    }
}

#[test]
fn locomotion_crossfade_minimum_uses_wall_time_not_paced_clip_time() {
    let mut player = fluid_player();
    player.sequences[1].movespeed = 7.0;
    player.set_locomotion_speed(Some(14.0));
    assert_pose_continuous(&mut player, 5, false, true);
    player.advance(75.0).unwrap();
    assert_eq!(player.time_ms, 150.0);
    assert_eq!(player.transition.as_ref().unwrap().elapsed_ms, 75.0);
    assert!((player.poses()[0].origin.x - 0.75).abs() < 1e-4);
    player.advance(75.0).unwrap();
    assert!(
        player.transition.is_some(),
        "200 ms authored blend must last 200 real ms"
    );
    player.advance(50.0).unwrap();
    assert!(player.transition.is_none());
}

#[test]
fn locomotion_water_entry_interrupts_each_jump_phase_without_a_pose_pop() {
    for phase in [37, 38, 39, 187] {
        let mut player = fluid_player();
        player.select_animation_id(phase, phase == 38).unwrap();
        player.advance(75.0).unwrap();
        assert_pose_continuous(&mut player, 42, false, true);
        assert_eq!(current_id(&player), 42, "water entry from {phase}");
        player.advance(75.0).unwrap();
        assert_eq!(player.transition.as_ref().unwrap().elapsed_ms, 75.0);
        assert!(!player.update_locomotion(42, false, true).unwrap());
        player.advance(75.0).unwrap();
        assert!(player.transition.is_none());
    }
}

#[test]
fn locomotion_fall_water_directions_exit_and_turn_preserve_time_and_weights() {
    let mut player = fluid_player();
    for id in [40, 5, 42, 41, 45, 43, 44, 40, 0, 11, 12, 0] {
        assert_pose_continuous(&mut player, id, false, id == 5);
        assert_eq!(current_id(&player), id);
        let from = player.poses()[0].origin.x;
        let target = player.sample_sequence(player.current, 0.0)[0].position.x;
        let duration = player.transition.as_ref().unwrap().duration_ms;
        player.advance(f64::from(duration) / 2.0).unwrap();
        assert!((player.poses()[0].origin.x - (from + target) / 2.0).abs() < 1e-4);
        let time = player.time_ms;
        assert!(!player.update_locomotion(id, false, id == 5).unwrap());
        assert_eq!(player.time_ms, time);
        // Reverse direction before the fade finishes; the sampled outgoing weight
        // must survive the switch, not return to either raw clip.
    }
    player.advance(150.0).unwrap();
    assert!(player.transition.is_none());
}

#[test]
fn missing_required_jump_clip_reports_error_without_changing_pose() {
    let mut player = player(true);
    player.sequences.retain(|sequence| sequence.id != 37);
    let pose = player.poses();
    let error = player.update_locomotion(0, true, false).unwrap_err();
    assert!(error.contains("37"));
    assert_eq!(current_id(&player), 0);
    assert_eq!(player.poses(), pose);
}
