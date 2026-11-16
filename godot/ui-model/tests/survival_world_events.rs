use game_engine_ui_model::survival_needs_hud::{NeedRing, SurvivalNeedsHud};
use game_engine_ui_model::survival_world_events::{
    EventShow, STRUCK_BY_LIGHTNING_TEXT, changes, forecast_line, radio_report, report, shelter_line,
};
use game_engine_ui_model::talking_head::TextureKit;
use game_engine_ui_model::ui::widgets::font_string::GameFont;
use shared::protocol::{
    SurvivalContribution, SurvivalContributor, SurvivalEventNotice, SurvivalShelter,
    SurvivalStatus, SurvivalWarmth, SurvivalWorldEvent, WORLD_EVENT_BLIZZARD, WorldEventForecast,
    WorldEventNews,
};
use ui_toolkit::text_measure::measure_text;

const FORECAST: &str = "Blizzard coming in on day 85 at 14:00, blowing till day 85 at 18:30. Get \
                        indoors or by a fire before then. Anyone caught out in it will freeze.";

fn blizzard() -> SurvivalWorldEvent {
    SurvivalWorldEvent {
        kind: WORLD_EVENT_BLIZZARD,
        name: "blizzard".into(),
        starts_at: 84.0 * 1440.0 + 14.0 * 60.0,
        ends_at: 84.0 * 1440.0 + 18.5 * 60.0,
        arrival: SurvivalEventNotice::RaidWarning {
            text: "Blizzard! Get indoors or by a fire.".into(),
        },
        end_text: Some("The blizzard has blown itself out.".into()),
    }
}

fn supply_cart() -> SurvivalWorldEvent {
    SurvivalWorldEvent {
        kind: 200,
        name: "supply cart".into(),
        starts_at: 84.0 * 1440.0 + 15.0 * 60.0,
        ends_at: 85.0 * 1440.0,
        arrival: SurvivalEventNotice::Radio {
            text: "A supply wagon went off the Westfall road by the Jansen Stead and nobody's come for it. Prying those crates open makes a racket, so watch your back.".into(),
            speaker_name: "Marshal Dughan".into(),
            speaker_display_id: 1985,
        },
        end_text: None,
    }
}

#[test]
fn the_radio_forecast_is_the_servers_line_in_the_speakers_voice() {
    let line = forecast_line(&WorldEventForecast {
        world_id: 1,
        event: blizzard(),
        sent_at: 84.0 * 1440.0 + 13.0 * 60.0,
        text: FORECAST.into(),
        speaker_name: "Marshal Dughan".into(),
        speaker_display_id: 1985,
    });
    assert_eq!(line.name, "Marshal Dughan");
    assert_eq!(line.display_id, 1985);
    assert_eq!(line.texture_kit, TextureKit::Neutral);
    assert_eq!(line.text, FORECAST);
    // 33 words: 3 s + 33 / 3.5 s, like a horde report.
    let words = line.text.split_whitespace().count() as f32;
    assert!((line.duration - (3.0 + words / 3.5)).abs() < 1e-4);
}

#[test]
fn an_event_report_uses_the_servers_radio_or_raid_warning_line() {
    let radio = WorldEventNews {
        world_id: 1,
        kind: 100,
        sent_at: 84.0 * 1440.0 + 15.0 * 60.0,
        notice: SurvivalEventNotice::Radio {
            text: "Moon's coming up red. Bar the doors.".into(),
            speaker_name: "Marshal Dughan".into(),
            speaker_display_id: 1985,
        },
    };
    assert_eq!(
        report(&radio),
        EventShow::Radio(radio_report(
            "Moon's coming up red. Bar the doors.",
            "Marshal Dughan",
            1985
        ))
    );
    let warning = WorldEventNews {
        kind: 500,
        notice: SurvivalEventNotice::RaidWarning {
            text: "Fire near Sentinel Hill! Put it out with water.".into(),
        },
        ..radio
    };
    assert_eq!(
        report(&warning),
        EventShow::RaidWarning("Fire near Sentinel Hill! Put it out with water.".into())
    );
}

#[test]
fn arrivals_show_their_notice_once_and_ends_their_line() {
    let arrived = changes(&[], &[blizzard()]);
    assert_eq!(
        arrived,
        vec![EventShow::RaidWarning(
            "Blizzard! Get indoors or by a fire.".into()
        )]
    );
    // The same events again (an hourly repeat) show nothing.
    assert!(changes(&[blizzard()], &[blizzard()]).is_empty());
    // A radio arrival beside one under way; then the blizzard passes.
    assert_eq!(
        changes(&[blizzard()], &[blizzard(), supply_cart()]),
        vec![EventShow::Radio(radio_report(
            "A supply wagon went off the Westfall road by the Jansen Stead and nobody's come for it. Prying those crates open makes a racket, so watch your back.",
            "Marshal Dughan",
            1985
        ))]
    );
    assert_eq!(
        changes(&[blizzard(), supply_cart()], &[supply_cart()]),
        vec![EventShow::SystemLine(
            "The blizzard has blown itself out.".into()
        )]
    );
    // An event without an end line ends quietly.
    assert!(changes(&[supply_cart()], &[]).is_empty());
}

#[test]
fn arrivals_and_strikes_fit_one_raid_warning_line() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    // RaidWarningFrame lines: Friz Quadrata 30 in 800 (raid_warning.rs).
    for text in [
        "Blizzard! Get indoors or by a fire.",
        "Thunderstorm! Get under a roof.",
        "Heat wave! Keep to the shade and drink.",
        "The rivers are flooding! Get to high ground.",
        STRUCK_BY_LIGHTNING_TEXT,
    ] {
        let (width, _) = measure_text(text, GameFont::FrizQuadrata, 30.0).expect("font");
        assert!(width < 800.0, "{text}: {width}");
    }
}

#[test]
fn the_shelter_line_says_sheltered_and_by_what_or_exposed_and_to_what() {
    assert_eq!(
        shelter_line(&SurvivalShelter {
            indoors: true,
            near_heat: true,
            ..Default::default()
        }),
        "|cff20ff20Sheltered: indoors, by a fire|r"
    );
    assert_eq!(
        shelter_line(&SurvivalShelter {
            under_roof: true,
            ..Default::default()
        }),
        "|cff20ff20Sheltered: under a roof|r"
    );
    assert_eq!(
        shelter_line(&SurvivalShelter::default()),
        "|cffffffffExposed|r"
    );
    assert_eq!(
        shelter_line(&SurvivalShelter {
            exposed_to: Some("blizzard".into()),
            ..Default::default()
        }),
        "|cffff2020Exposed to the blizzard|r"
    );
    // By a fire a heat wave's sun still reaches the survivor.
    assert_eq!(
        shelter_line(&SurvivalShelter {
            near_heat: true,
            exposed_to: Some("heat wave".into()),
            ..Default::default()
        }),
        "|cffff2020Exposed to the heat wave|r"
    );
}

fn blizzard_status() -> SurvivalStatus {
    let share = |contributor, amount| SurvivalContribution {
        contributor,
        amount,
    };
    SurvivalStatus {
        body_temperature_c: 35.4,
        warmth: SurvivalWarmth {
            felt_temperature_c: -22.0,
            contributors: vec![
                share(SurvivalContributor::AirTemperature, -5.0),
                share(SurvivalContributor::Wind, -2.0),
                share(SurvivalContributor::Blizzard, -15.0),
            ],
            target_body_temperature_c: 31.0,
            fever_c: 0.0,
            per_game_hour: -3.0,
        },
        ..Default::default()
    }
}

#[test]
fn the_warmth_tooltip_shows_the_shelter_and_the_blizzards_chill() {
    let exposed = SurvivalNeedsHud {
        status: Some(blizzard_status()),
        shelter: Some(SurvivalShelter {
            exposed_to: Some("blizzard".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let tooltip = exposed.ring(NeedRing::Warmth).unwrap().tooltip_text;
    let lines: Vec<&str> = tooltip.lines().collect();
    assert_eq!(lines[0], "Body 35.4 °C");
    assert_eq!(lines[1], "|cffff2020Exposed to the blizzard|r");
    assert_eq!(
        lines[2],
        "Feels like -22.0 °C, falling 3.0 °C per game hour"
    );
    assert!(lines.contains(&"Blizzard: -15.0 °C"), "{tooltip}");

    let sheltered = SurvivalNeedsHud {
        shelter: Some(SurvivalShelter {
            indoors: true,
            ..Default::default()
        }),
        ..exposed.clone()
    };
    let tooltip = sheltered.ring(NeedRing::Warmth).unwrap().tooltip_text;
    assert_eq!(
        tooltip.lines().nth(1),
        Some("|cff20ff20Sheltered: indoors|r")
    );
    // No shelter status yet: no line for it.
    let unknown = SurvivalNeedsHud {
        shelter: None,
        ..exposed
    };
    let tooltip = unknown.ring(NeedRing::Warmth).unwrap().tooltip_text;
    assert!(tooltip.lines().nth(1).unwrap().starts_with("Feels like"));
}
