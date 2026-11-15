use game_engine_ui_model::survival_horde::{compass, nearby_emote, radio_line, world_time};
use game_engine_ui_model::ui::widgets::font_string::GameFont;
use shared::protocol::{HordeNearby, HordeWarning};
use ui_toolkit::text_measure::measure_text;

fn warning() -> HordeWarning {
    HordeWarning {
        horde_id: 2,
        route: "the Northshire road, the Westbrook road and the Moonbrook road".into(),
        from: "Northshire Valley".into(),
        to: "Moonbrook".into(),
        size: 47,
        // Day 3 at 20:00 and day 4 at 04:00 (and 58 seconds).
        departs_at: 4080.0,
        arrives_at: 4560.976,
        // The evening before.
        sent_at: 2650.0,
        speaker_name: "Marshal Dughan".into(),
        speaker_display_id: 1985,
    }
}

#[test]
fn the_radio_report_names_the_horde_its_route_and_its_times() {
    let line = radio_line(&warning());
    assert_eq!(line.name, "Marshal Dughan");
    assert_eq!(line.display_id, 1985);
    assert_eq!(
        line.texture_kit,
        game_engine_ui_model::talking_head::TextureKit::Neutral
    );
    assert_eq!(
        line.text,
        "A horde of some 50 is gathering at Northshire Valley. It moves out on day 3 at \
         20:00, along the Northshire road, the Westbrook road and the Moonbrook road, and \
         reaches Moonbrook on day 4 at 04:00. Stay clear of its path."
    );
    // 42 words: 3 s + 42 / 3.5 s.
    let words = line.text.split_whitespace().count() as f32;
    assert_eq!(words, 42.0);
    assert!((line.duration - (3.0 + words / 3.5)).abs() < 1e-4);
    // Short reports stay up 8 s, long ones at most 20 s.
    let short = radio_line(&HordeWarning {
        route: "the road".into(),
        ..warning()
    });
    assert!(short.duration >= 8.0);
    let long = radio_line(&HordeWarning {
        route: "the road, ".repeat(40),
        ..warning()
    });
    assert_eq!(long.duration, 20.0);
}

#[test]
fn a_report_of_a_horde_already_on_its_way_says_when_it_left() {
    for sent_at in [4080.0, 4200.5] {
        let line = radio_line(&HordeWarning {
            sent_at,
            ..warning()
        });
        assert_eq!(
            line.text,
            "A horde of some 50 left Northshire Valley on day 3 at 20:00. It moves along the \
             Northshire road, the Westbrook road and the Moonbrook road, and reaches \
             Moonbrook on day 4 at 04:00. Stay clear of its path."
        );
    }
}

#[test]
fn world_times_count_days_from_one_at_midnight() {
    assert_eq!(world_time(360.0), "1 at 06:00");
    assert_eq!(world_time(1439.9), "1 at 23:59");
    assert_eq!(world_time(1440.0), "2 at 00:00");
    assert_eq!(world_time(-5.0), "1 at 00:00");
}

#[test]
fn moans_name_the_compass_point_and_rounded_distance() {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    for (bearing, point) in [
        (0.0, "north"),
        (FRAC_PI_4, "north-west"),
        (FRAC_PI_2, "west"),
        (PI, "south"),
        (3.0 * FRAC_PI_2, "east"),
        (7.0 * FRAC_PI_4, "north-east"),
        (-0.1, "north"),
        (6.2, "north"),
        // The boundary is π/8 (0.3927).
        (0.39, "north"),
        (0.40, "north-west"),
    ] {
        assert_eq!(compass(bearing), point, "{bearing}");
    }
    let emote = nearby_emote(&HordeNearby {
        horde_id: 2,
        distance: 284.5,
        bearing: 5.5,
    });
    assert_eq!(emote, "A horde moans 280 yards to the north-east.");
}

#[test]
fn every_moan_fits_one_raid_warning_line() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    // RaidWarningFrame lines: Friz Quadrata 30 in 800 (raid_warning.rs).
    for eighth in 0..8 {
        let emote = nearby_emote(&HordeNearby {
            horde_id: 2,
            distance: 300.0,
            bearing: eighth as f32 * std::f32::consts::FRAC_PI_4,
        });
        let (width, _) = measure_text(&emote, GameFont::FrizQuadrata, 30.0).expect("font");
        assert!(width < 800.0, "{emote}: {width}");
    }
}
