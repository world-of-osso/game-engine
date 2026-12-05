use glam::{Vec2, Vec3};

use super::*;

/// A closed eight-sided trunk of `radius` from y 0 to `height`, wound like an M2 batch
/// (clockwise seen from outside), with UVs and normals.
fn trunk(radius: f32, height: f32) -> Surface {
    let sides = 8;
    let mut surface = Surface::default();
    for side in 0..=sides {
        let angle = side as f32 / sides as f32 * std::f32::consts::TAU;
        let (sin, cos) = angle.sin_cos();
        for y in [0.0, height] {
            surface
                .positions
                .push(Vec3::new(cos * radius, y, sin * radius));
            surface.normals.push(Vec3::new(cos, 0.0, sin));
            surface
                .uv
                .push(Vec2::new(side as f32 / sides as f32, y / height));
        }
    }
    for side in 0..sides {
        let (a, b, c, d) = (side * 2, side * 2 + 1, side * 2 + 2, side * 2 + 3);
        surface.indices.extend([a, c, b, b, c, d]);
    }
    surface
}

fn area(surface: &Surface) -> f32 {
    surface
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|triangle| {
            let [a, b, c] = [0, 1, 2].map(|corner| surface.positions[triangle[corner] as usize]);
            (b - a).cross(c - a).length() / 2.0
        })
        .sum()
}

#[test]
fn a_trunk_cut_at_chop_height_splits_into_stump_and_falling_part() {
    let surface = trunk(0.5, 12.0);
    let split = split_at_height(&surface, CUT_HEIGHT, Vec2::ZERO);
    // Every side is cut once: the stump keeps 1 yd of bark, the fallen part 11 yd.
    assert_eq!(split.cut.len(), 16);
    assert!(
        split
            .below
            .positions
            .iter()
            .all(|p| p.y <= CUT_HEIGHT + 1e-5)
    );
    assert!(
        split
            .above
            .positions
            .iter()
            .all(|p| p.y >= CUT_HEIGHT - 1e-5)
    );
    let total = area(&surface);
    let (below, above) = (area(&split.below), area(&split.above));
    assert!(
        (below + above - total).abs() < 1e-3,
        "{below} + {above} != {total}"
    );
    assert!(
        (below / total - 1.0 / 12.0).abs() < 1e-3,
        "{}",
        below / total
    );
    // Interpolated streams follow the cut: the bark's V at the cut is 1/12.
    let cut_v = split
        .below
        .positions
        .iter()
        .zip(&split.below.uv)
        .filter(|(p, _)| (p.y - CUT_HEIGHT).abs() < 1e-5)
        .map(|(_, uv)| uv.y)
        .collect::<Vec<_>>();
    assert!(!cut_v.is_empty());
    assert!(
        cut_v.iter().all(|v| (v - 1.0 / 12.0).abs() < 1e-5),
        "{cut_v:?}"
    );
    assert_eq!(split.below.normals.len(), split.below.positions.len());
    assert!((split.above.top() - 12.0).abs() < 1e-5);
}

#[test]
fn the_cut_follows_an_offset_trunk_and_stays_below_the_lowest_branches() {
    // elwynntreemid01: its trunk stands 1 yd off the origin, its crown from 3 yd up.
    let mut offset = trunk(0.3, 9.0);
    for point in &mut offset.positions {
        point.x += 0.25;
        point.y -= 0.53;
        point.z += 1.0;
    }
    let crown = Surface {
        positions: vec![
            Vec3::new(-3.0, 3.0, 4.0),
            Vec3::new(2.0, 11.7, -3.0),
            Vec3::new(3.0, 3.0, 0.0),
        ],
        indices: vec![0, 1, 2],
        ..Surface::default()
    };
    let (axis, height) = trunk_cut(&[offset.clone(), crown], 0.84).unwrap();
    assert!(axis.distance(Vec2::new(0.25, 1.0)) < 0.05, "{axis}");
    assert!((height - 0.31).abs() < 0.01, "{height}");
    let split = split_at_height(&offset, height, axis);
    assert_eq!(split.cut.len(), 16, "every side of the offset trunk is cut");
    // elwynnpine01: branches from 0.86 yd up, 1.23 yd out: the cut drops below them.
    let pine = Surface {
        positions: vec![
            Vec3::new(0.6, -0.29, 0.0),
            Vec3::new(-0.6, -0.29, 0.0),
            Vec3::new(1.23, 0.86, 0.0),
        ],
        indices: vec![0, 1, 2],
        ..Surface::default()
    };
    let (_, height) = trunk_cut(&[pine], 1.0).unwrap();
    assert!(
        (height - (-0.29 + 1.15 * BELOW_FOLIAGE)).abs() < 1e-4,
        "{height}"
    );
}

#[test]
fn low_foliage_crossing_the_cut_goes_whole_to_its_side() {
    // A leaf card 3 yd out from the axis crossing chop height, mostly above it.
    let surface = Surface {
        positions: vec![
            Vec3::new(3.0, 0.8, 0.0),
            Vec3::new(3.0, 2.5, 0.5),
            Vec3::new(3.5, 2.5, -0.5),
        ],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    let split = split_at_height(&surface, CUT_HEIGHT, Vec2::ZERO);
    assert!(split.cut.is_empty());
    assert!(split.below.is_empty());
    assert_eq!(split.above.indices.len(), 3);
}

#[test]
fn the_cut_faces_cap_both_ends_with_the_stumps_end_grain() {
    let split = split_at_height(&trunk(0.5, 12.0), CUT_HEIGHT, Vec2::ZERO);
    let stump_top = cut_cap(&split.cut, true).unwrap();
    let butt = cut_cap(&split.cut, false).unwrap();
    for cap in [&stump_top, &butt] {
        assert!(
            cap.positions
                .iter()
                .all(|p| (p.y - CUT_HEIGHT).abs() < 1e-5)
        );
        // Close to the octagon's area (r 0.5): 2 √2 r².
        assert!(
            (area(cap) - 2.0 * 2f32.sqrt() * 0.25).abs() < 0.02,
            "{}",
            area(cap)
        );
        // Centre at the rings' middle, rim on the rings' edge.
        assert!(cap.uv.iter().any(|uv| uv.distance(END_GRAIN.centre) < 1e-4));
        for uv in &cap.uv {
            let off = (*uv - END_GRAIN.centre) / END_GRAIN.radii;
            assert!(
                off.length() <= 1.0 + 1e-4 && uv.y >= END_GRAIN.centre.y - 1e-6,
                "{uv:?}"
            );
        }
    }
    // Winding: the stump's top faces up, the butt end down (Godot front faces are
    // clockwise in world space with its right-handed y up: normal = (c − a) × (b − a)).
    let facing = |cap: &Surface| {
        let t = &cap.indices[0..3];
        let [a, b, c] = [0, 1, 2].map(|k| cap.positions[t[k] as usize]);
        (c - a).cross(b - a).y
    };
    assert!(facing(&stump_top) > 0.0);
    assert!(facing(&butt) < 0.0);
    assert!(stump_top.normals.iter().all(|n| *n == Vec3::Y));
    assert!(cut_cap(&[], true).is_none());
}

#[test]
fn end_grain_folds_the_second_half_turn_onto_the_first() {
    let quarter = END_GRAIN.uv(std::f32::consts::FRAC_PI_2, 1.0);
    let three_quarters = END_GRAIN.uv(3.0 * std::f32::consts::FRAC_PI_2, 1.0);
    assert!(quarter.distance(three_quarters) < 1e-5);
    assert!((quarter.y - (END_GRAIN.centre.y + END_GRAIN.radii.y)).abs() < 1e-5);
    assert_eq!(END_GRAIN.uv(1.0, 0.0), END_GRAIN.centre);
}

fn rod(height: f32) -> Vec<Vec2> {
    (1..=height as i32)
        .map(|y| Vec2::new(0.0, y as f32))
        .collect()
}

fn slope(degrees: f32, spacing: f32, count: usize) -> Vec<f32> {
    (0..count)
        .map(|i| -(i as f32) * spacing * degrees.to_radians().tan())
        .collect()
}

#[test]
fn a_falling_part_lands_where_its_own_vertices_first_touch_the_ground() {
    let flat = landing_angle(&rod(12.0), &slope(0.0, 0.5, 40), 0.5).to_degrees();
    assert!((flat - 90.0).abs() <= 0.5, "{flat}");
    let downhill = landing_angle(&rod(12.0), &slope(20.0, 0.5, 40), 0.5).to_degrees();
    assert!((downhill - 110.0).abs() <= 0.5, "{downhill}");
    let uphill = landing_angle(&rod(12.0), &slope(-20.0, 0.5, 40), 0.5).to_degrees();
    assert!((uphill - 70.0).abs() <= 0.5, "{uphill}");
    // A crown point 3 yd ahead of the trunk top props it on flat ground.
    let mut crowned = rod(12.0);
    crowned.push(Vec2::new(3.0, 12.0));
    let propped = landing_angle(&crowned, &slope(0.0, 0.5, 40), 0.5).to_degrees();
    let expected = 90.0 - (3.0_f32 / 12.0).atan().to_degrees();
    assert!((propped - expected).abs() <= 0.5, "{propped} vs {expected}");
}

#[test]
fn a_fall_chooses_level_open_ground_away_from_the_feller() {
    let candidate = |yaw: f32, rest: f32, buried: f32, blocked: bool| FallCandidate {
        yaw,
        rest_angle: rest.to_radians(),
        buried,
        blocked,
        turn: yaw.abs(),
    };
    // Straight ahead is downhill into a ravine (lands at 118°); 30° off lands level.
    let chosen = choose_fall(&[
        candidate(0.0, 118.0, 0.0, false),
        candidate(0.52, 92.0, 0.5, false),
        candidate(-0.52, 70.0, 6.0, false),
    ])
    .unwrap();
    assert_eq!(chosen.yaw, 0.52);
    // Nothing solid is ever crossed while an open way exists.
    let chosen = choose_fall(&[
        candidate(0.0, 90.0, 0.0, true),
        candidate(1.5, 60.0, 9.0, false),
    ])
    .unwrap();
    assert_eq!(chosen.yaw, 1.5);
    // Equal falls keep the one nearest away from the feller.
    let yaws = fall_yaw_candidates(0.3);
    assert_eq!(yaws.len(), 13);
    assert_eq!(yaws[0], 0.3);
    assert!(
        yaws.iter()
            .all(|yaw| (yaw - 0.3).abs() <= std::f32::consts::FRAC_PI_2 + 1e-5)
    );
}

#[test]
fn the_crown_is_pressed_onto_the_slope_instead_of_through_it() {
    let mut points = vec![
        Vec3::new(0.0, -1.0, 0.0),
        Vec3::new(5.0, 2.0, 0.0),
        Vec3::new(9.0, -3.0, 0.0),
    ];
    // Ground rising 0.1 yd per yard.
    press_onto_ground(&mut points, |x, _| Some(x * 0.1), 0.05);
    assert!((points[0].y - 0.05).abs() < 1e-6);
    assert_eq!(points[1].y, 2.0, "above the ground it stays");
    assert!((points[2].y - 0.95).abs() < 1e-6);
    let mut unsupported = vec![Vec3::new(0.0, -5.0, 0.0)];
    press_onto_ground(&mut unsupported, |_, _| None, 0.05);
    assert_eq!(unsupported[0].y, -5.0);
}

#[test]
fn a_fall_eases_in_bounces_rests_then_fades_and_sinks_once_emptied() {
    let curve = rod_fall_curve(90f32.to_radians());
    assert_eq!((curve[0], curve[curve.len() - 1]), (0.0, 1.0));
    assert!(curve.windows(2).all(|pair| pair[1] >= pair[0]));
    assert!(
        curve[curve.len() / 2] < 0.25,
        "ease-in: {}",
        curve[curve.len() / 2]
    );

    let rest = 85f32.to_radians();
    let mut motion = FellMotion::falling(rest, FallTiming::default());
    let step = 1.0 / 30.0;
    let mut events = Vec::new();
    let mut first = None;
    for frame in 0..200 {
        events.extend(motion.advance(step).map(|event| (frame, event)));
        first.get_or_insert(motion.angle());
        if motion.phase == FallPhase::Resting {
            break;
        }
    }
    assert!(
        first.unwrap() < 0.01,
        "leaves upright without a jump: {first:?}"
    );
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].1, FallEvent::Landed);
    assert!(
        (events[0].0 as f32 * step - 2.0).abs() <= step,
        "{events:?}"
    );
    assert_eq!(motion.angle(), rest);
    assert_eq!(motion.opacity(), 1.0);
    assert!(!motion.moving());
    for _ in 0..300 {
        assert_eq!(motion.advance(step), None, "it rests while it holds wood");
    }
    assert_eq!(motion.phase, FallPhase::Resting);
    motion.fade();
    assert!(motion.moving());
    let mut gone = None;
    for frame in 0..200 {
        if motion.advance(step) == Some(FallEvent::Gone) {
            gone = Some(frame);
            break;
        }
    }
    // Rested 2 s already: it fades over 1.5 s at once.
    assert!(
        (gone.unwrap() as f32 * step - 1.5).abs() <= 2.0 * step,
        "{gone:?}"
    );
    assert_eq!((motion.opacity(), motion.sunk()), (0.0, 1.5));
    assert!(!motion.moving());

    // Wood taken during the fall: it lands, rests 2 s, then fades.
    let mut early = FellMotion::falling(rest, FallTiming::default());
    early.fade();
    let mut frames = 0;
    while early.phase != FallPhase::Gone && frames < 400 {
        early.advance(step);
        frames += 1;
    }
    let expected = 2.0 + 0.55 + 2.0 + 1.5;
    assert!(
        (frames as f32 * step - expected).abs() <= 6.0 * step,
        "{frames}"
    );

    let lying = FellMotion::lying(rest, FallTiming::default());
    assert_eq!((lying.phase, lying.angle()), (FallPhase::Resting, rest));
    let gone = FellMotion::gone(rest, FallTiming::default());
    assert_eq!((gone.opacity(), gone.moving()), (0.0, false));
}

#[test]
fn a_strike_shakes_the_tree_briefly() {
    let peak = (0..30)
        .map(|frame| strike_shake(frame as f32 / 60.0).abs())
        .fold(0.0, f32::max);
    assert!(
        peak > 0.5f32.to_radians() && peak <= 1.5f32.to_radians(),
        "{peak}"
    );
    assert!(strike_shake(1.0).abs() < 0.01f32.to_radians());
    assert_eq!(strike_shake(-0.1), 0.0);
}

#[test]
fn wow_yaw_maps_onto_engine_axes() {
    // North (WoW +x) is engine +x; west (WoW +y, yaw π/2) is engine −z.
    assert!(yaw_direction(0.0).distance(Vec3::X) < 1e-6);
    assert!(yaw_direction(std::f32::consts::FRAC_PI_2).distance(Vec3::NEG_Z) < 1e-6);
}

#[test]
fn swing_impacts_land_once_per_loop_at_the_strike() {
    // A 1.333 s loop striking at 54% of it (0.72 s).
    assert_eq!(swing_impacts(1.333, 0.54, 0.0, 0.70), 0);
    assert_eq!(swing_impacts(1.333, 0.54, 0.70, 0.75), 1);
    assert_eq!(swing_impacts(1.333, 0.54, 0.0, 4.1), 3);
    assert_eq!(swing_impacts(1.333, 0.54, 4.1, 4.0), 0);
}
