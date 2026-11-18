use shared::protocol::{
    SurvivalPartyMemberNeeds, SurvivalSleep, SurvivalWarmth, SurvivalWaterskin,
};

use super::*;

fn share(contributor: SurvivalContributor, amount: f32) -> SurvivalContribution {
    SurvivalContribution {
        contributor,
        amount,
    }
}

/// A thirsty, cold survivor: 61.5 Hunger, 68.1 Thirst, 35.8 °C, felt 9 °C and falling.
fn status() -> SurvivalStatus {
    SurvivalStatus {
        hunger: 61.5,
        thirst: 68.1,
        fatigue: 20.0,
        body_temperature_c: 35.8,
        wetness: 40.0,
        stamina: 80.0,
        max_stamina: 80.0,
        stamina_locked: false,
        heart_rate_bpm: 92.4,
        sleep: SurvivalSleep::Awake,
        states: vec![
            SurvivalConditionState::Hungry,
            SurvivalConditionState::Thirsty,
            SurvivalConditionState::Cold,
        ],
        hunger_rate: SurvivalRate {
            per_game_hour: 4.0,
            contributors: vec![share(SurvivalContributor::Awake, 4.0)],
        },
        thirst_rate: SurvivalRate {
            per_game_hour: 9.0,
            contributors: vec![
                share(SurvivalContributor::Awake, 6.0),
                share(SurvivalContributor::Sprinting, 3.0),
            ],
        },
        fatigue_rate: SurvivalRate::default(),
        warmth: SurvivalWarmth {
            felt_temperature_c: 9.0,
            contributors: vec![
                share(SurvivalContributor::AirTemperature, 12.0),
                share(SurvivalContributor::Wind, -1.0),
                share(SurvivalContributor::Wetness, -2.0),
            ],
            target_body_temperature_c: 35.6,
            fever_c: 0.0,
            per_game_hour: -0.5,
        },
        waterskin: Some(SurvivalWaterskin {
            item_guid: 9,
            ml: 750,
            capacity_ml: 1000,
            boiled: false,
        }),
        ..Default::default()
    }
}

fn hud() -> SurvivalNeedsHud {
    SurvivalNeedsHud {
        status: Some(status()),
        ..Default::default()
    }
}

#[test]
fn rings_fill_from_the_needs_and_label_satiety_body_water_and_temperature() {
    let hud = hud();
    let hunger = hud.ring(NeedRing::Hunger).unwrap();
    assert!((hunger.fill - 0.385).abs() < 1e-6);
    assert_eq!(hunger.label, "39%");
    let thirst = hud.ring(NeedRing::Thirst).unwrap();
    assert!((thirst.fill - 0.319).abs() < 1e-6);
    // (100 − 68.1) × 20 ml.
    assert_eq!(thirst.label, "638");
    let warmth = hud.ring(NeedRing::Warmth).unwrap();
    assert!((warmth.fill - 0.6).abs() < 1e-5, "{}", warmth.fill);
    assert_eq!(warmth.label, "35.8°");
    assert_eq!(warmth.label_color, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(NeedRing::Warmth.fill(0.0, 0.0, 33.0), 0.0);
    assert_eq!(NeedRing::Warmth.fill(0.0, 0.0, 38.0), 1.0);
}

#[test]
fn a_hot_body_shows_its_temperature_in_red() {
    let mut hot = hud();
    hot.status.as_mut().unwrap().body_temperature_c = 38.6;
    let warmth = hot.ring(NeedRing::Warmth).unwrap();
    assert_eq!(warmth.label, "38.6°");
    assert_eq!(warmth.label_color, [1.0, 0.125, 0.125, 1.0]);
}

/// The breakdown repeats the server's contributors, so it cannot drift.
#[test]
fn ring_tooltips_list_the_state_rate_and_each_contributor() {
    let hud = hud();
    let thirst = hud.ring(NeedRing::Thirst).unwrap();
    assert_eq!(thirst.tooltip_title, "Thirst");
    assert_eq!(
        thirst.tooltip_text,
        "Body water 638 ml (Thirsty)\n+9.0 per game hour\nAwake: +6.0\nSprinting: +3.0"
    );
    let warmth = hud.ring(NeedRing::Warmth).unwrap();
    assert_eq!(
        warmth.tooltip_text,
        "Body 35.8 °C (Cold)\nFeels like 9.0 °C, falling 0.5 °C per game hour\n\
         Air temperature: +12.0 °C\nWind: -1.0 °C\nWetness: -2.0 °C\nBody moves toward 35.6 °C"
    );
}

#[test]
fn the_warmth_tooltip_names_an_indoor_room_but_not_a_roof_with_a_wall_gap() {
    let mut indoors = hud();
    indoors.indoors = true;
    assert_eq!(
        indoors.ring(NeedRing::Warmth).unwrap().tooltip_text,
        "Body 35.8 °C (Cold)\nIndoors\n\
         Feels like 9.0 °C, falling 0.5 °C per game hour\n\
         Air temperature: +12.0 °C\nWind: -1.0 °C\nWetness: -2.0 °C\nBody moves toward 35.6 °C"
    );
    assert!(
        !hud()
            .ring(NeedRing::Warmth)
            .unwrap()
            .tooltip_text
            .contains("Indoors")
    );
}

#[test]
fn severe_weather_contributors_have_tooltip_labels() {
    let mut status = status();
    status
        .warmth
        .contributors
        .push(share(SurvivalContributor::Blizzard, -2.0));
    status
        .thirst_rate
        .contributors
        .push(share(SurvivalContributor::HeatWave, 2.5));
    let hud = SurvivalNeedsHud {
        status: Some(status),
        comforts: Vec::new(),
        shelter: None,
        indoors: false,
    };

    assert!(
        hud.ring(NeedRing::Warmth)
            .unwrap()
            .tooltip_text
            .contains("Blizzard: -2.0 °C")
    );
    assert!(
        hud.ring(NeedRing::Thirst)
            .unwrap()
            .tooltip_text
            .ends_with("Heat wave: +2.5")
    );
}

#[test]
fn severe_weather_heat_wave_appears_in_the_warmth_tooltip() {
    let mut heat_wave = hud();
    let warmth = &mut heat_wave.status.as_mut().unwrap().warmth;
    warmth.felt_temperature_c = 13.0;
    warmth.contributors = vec![
        share(SurvivalContributor::AirTemperature, 10.0),
        share(SurvivalContributor::HeatWave, 3.0),
    ];
    let tooltip = heat_wave.ring(NeedRing::Warmth).unwrap().tooltip_text;
    assert!(tooltip.contains("Heat wave: +3.0 °C"));
}

#[test]
fn camp_crafting_the_waterskin_shows_its_water_and_greys_out_empty_or_missing() {
    let mut hud = hud();
    assert_eq!(hud.waterskin(), (0.75, false));
    assert_eq!(
        hud.waterskin_tooltip().1,
        "750 / 1000 ml, unboiled\nClick to drink 250 ml\nRight-click to boil at a campfire."
    );
    hud.status.as_mut().unwrap().at_open_water = true;
    assert!(hud.waterskin_tooltip().1.contains("Click to fill it here"));
    hud.status
        .as_mut()
        .unwrap()
        .waterskin
        .as_mut()
        .unwrap()
        .boiled = true;
    assert_eq!(
        hud.waterskin_tooltip().1,
        "750 / 1000 ml, boiled\nClick to fill it here"
    );
    hud.status.as_mut().unwrap().waterskin.as_mut().unwrap().ml = 0;
    assert_eq!(hud.waterskin(), (0.0, true));
    hud.status.as_mut().unwrap().waterskin = None;
    assert_eq!(hud.waterskin(), (0.0, true));
}

#[test]
fn thirst_blur_follows_thirsty_and_parched_states() {
    let mut hud = hud();
    assert!(hud.thirst_blur());
    assert!(hud.screen_effects(true).visible());

    hud.status.as_mut().unwrap().states = vec![SurvivalConditionState::Parched];
    assert!(hud.thirst_blur());
    assert_eq!(
        hud.screen_effects(false),
        SurvivalScreenEffects {
            thirst_blur: true,
            edge: ScreenEdge::None,
        }
    );

    hud.status.as_mut().unwrap().states.clear();
    assert!(!hud.thirst_blur());
    assert!(!hud.screen_effects(false).visible());
}

#[test]
fn the_screen_edge_follows_cold_and_heat_states() {
    let at = |body_c| {
        let mut hud = hud();
        hud.status.as_mut().unwrap().body_temperature_c = body_c;
        hud.screen_edge()
    };
    assert_eq!(at(36.5), ScreenEdge::None);
    assert_eq!(at(35.9), ScreenEdge::Frost { severe: false });
    assert_eq!(at(34.9), ScreenEdge::Frost { severe: true });
    assert_eq!(at(38.6), ScreenEdge::Warm { severe: false });
    assert_eq!(at(39.6), ScreenEdge::Warm { severe: true });
    assert_eq!(SurvivalNeedsHud::default().screen_edge(), ScreenEdge::None);
}

#[test]
fn heart_and_comfort_labels() {
    assert_eq!(hud().heart_bpm(), Some(92));
    assert_eq!(comfort_label(14.0 * 60.0 + 30.0), "14m");
    assert_eq!(comfort_label(45.0), "45s");
    assert_eq!(comfort_label(0.2), "1s");
    assert!(!SurvivalNeedsHud::default().visible());
}

#[test]
fn party_rings_hold_each_members_three_fills() {
    let rings = SurvivalPartyRings::from_needs(&SurvivalPartyNeeds {
        members: vec![SurvivalPartyMemberNeeds {
            character_id: 42,
            hunger: 25.0,
            thirst: 50.0,
            body_temperature_c: 35.5,
        }],
    });
    assert_eq!(rings.fills(42), Some([0.75, 0.5, 0.5]));
    assert_eq!(rings.fills(7), None);
}
