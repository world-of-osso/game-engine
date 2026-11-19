use game_engine_core::movement_animation_data::{
    MovementAnimation, StrafeFacing, movement_animation,
};
use game_engine_core::movement_input_data::MovementIntent;
use shared::components::PlayerMotion;

#[test]
fn ordinary_player_clips_and_model_yaw_follow_the_retail_flag_matrix() {
    use PlayerMotion as Flag;
    let left = Flag::STRAFE_LEFT;
    let right = Flag::STRAFE_RIGHT;
    let forward = Flag::FORWARD;
    let backward = Flag::BACKWARD;
    for (flags, walk, run, swim, yaw_degrees) in [
        (0, 0, 0, 41, 0.0_f32),
        (forward, 4, 5, 42, 0.0),
        (backward, 13, 13, 45, 0.0),
        (left, 4, 5, 43, 90.0),
        (right, 4, 5, 44, -90.0),
        (forward | left, 4, 5, 43, 45.0),
        (forward | right, 4, 5, 44, -45.0),
        (backward | left, 13, 13, 45, -45.0),
        (backward | right, 13, 13, 45, 45.0),
    ] {
        let motion = PlayerMotion(flags);
        let intent = MovementIntent::from_axes(
            motion.contains(forward),
            motion.contains(backward),
            motion.contains(left),
            motion.contains(right),
        );
        for (running, swimming, animation_id, model_yaw) in [
            (false, false, walk, yaw_degrees.to_radians()),
            (true, false, run, yaw_degrees.to_radians()),
            (false, true, swim, 0.0),
            (true, true, swim, 0.0),
        ] {
            assert_eq!(
                movement_animation(intent, running, swimming, false),
                MovementAnimation {
                    animation_id,
                    model_yaw
                },
                "flags={flags:#x}, running={running}, swimming={swimming}"
            );
        }
    }
}

#[test]
fn strafe_facing_chases_at_the_retail_rate_and_reverses_without_snapping() {
    let mut body = StrafeFacing::default();
    let left = std::f32::consts::FRAC_PI_2;
    let frame = 1.0 / 60.0;
    body.advance(left, 0.0);
    assert_eq!(body.yaw, 0.0);
    body.advance(left, frame);
    // 70688: k = 20/60, initially stationary. First step is only 4.45% of the turn.
    assert!((body.yaw.to_degrees() - 4.001_327).abs() < 0.001);
    for _ in 0..30 {
        let previous = body.yaw;
        body.advance(left, frame);
        assert!(body.yaw >= previous - 0.001 && body.yaw <= left);
    }
    assert!((body.yaw - left).abs() < 0.001);
    body.advance(-left, frame);
    assert!(body.yaw > 0.0 && body.yaw < left);
    // Reversal covers twice the initial angle and takes a little longer to settle.
    for _ in 0..36 {
        body.advance(-left, frame);
    }
    assert!((body.yaw + left).abs() < 0.001);
    body.advance(0.0, frame);
    assert!((-left..0.0).contains(&body.yaw));
    for _ in 0..30 {
        let previous = body.yaw;
        body.advance(0.0, frame);
        assert!(body.yaw >= previous && body.yaw <= 0.0);
    }
    assert_eq!(body.yaw, 0.0);
}
