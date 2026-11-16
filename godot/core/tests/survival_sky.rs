use game_engine_core::retail_fog::FogResult;
use game_engine_core::retail_light_data::RetailLightData;
use game_engine_core::survival_sky::{
    LIGHTNING_LIGHT_SCALE, NIGHT_LIGHT_SCALE, SurvivalSky, SurvivalSkyClock, WeatherLook,
};
use game_engine_core::world_time::{half_minutes, light_half_minutes, light_half_minutes_by};

/// A survival clock message at `half_minutes` with `daylight` changing at `rate` per game
/// minute, its world running at 0.2 game minutes per real second.
fn clock(half_minutes: f32, daylight: f32, rate: f32) -> SurvivalSkyClock {
    SurvivalSkyClock {
        minutes_per_second: 0.2,
        half_minutes,
        daylight,
        daylight_per_minute: rate,
        weather: WeatherLook::default(),
        sight: 1.0,
    }
}

#[test]
fn the_survival_clock_runs_twelve_times_real_time_and_lights_once_a_real_second() {
    // A game minute per 5 real seconds: a real minute after 20:00 is 20:12.
    let later = half_minutes(20 * 3600, 0.2, 60.0);
    assert!((later - 2424.0).abs() < 1e-3, "{later}");
    // A lit step is 0.4 half-minutes, one real second; the realm's step is unchanged.
    let dusk = clock(2400.0, 1.0, -1.0 / 60.0);
    assert_eq!(dusk.light_step(), 0.4);
    let lit: Vec<f32> = (0..10)
        .map(|frame| {
            let minutes = half_minutes(20 * 3600, 0.2, f64::from(frame) / 12.0);
            light_half_minutes_by(minutes, dusk.light_step())
        })
        .collect();
    assert!(lit.iter().all(|&minutes| minutes == lit[0]), "{lit:?}");
    assert_eq!(light_half_minutes(1440.02), 1440.0);
    let held = SurvivalSkyClock {
        minutes_per_second: 0.0,
        ..clock(2640.0, 0.0, 0.0)
    };
    assert_eq!(held.light_step(), 1.0 / 32.0);
}

#[test]
fn survival_night_is_lit_at_a_third_and_dusk_fades_smoothly_into_it() {
    let noon = clock(1440.0, 1.0, 0.0);
    assert_eq!(noon.sky(1440.0, false).light_scale, 1.0);
    let dusk = clock(2400.0, 1.0, -1.0 / 60.0);
    // Half way through dusk (20:30) half the light is gone, by 21:00 all of it.
    let half_way = dusk.sky(2460.0, false).light_scale;
    assert!(
        (half_way - (NIGHT_LIGHT_SCALE + 0.65 * 0.5)).abs() <= 0.5 / 64.0,
        "{half_way}"
    );
    assert_eq!(
        dusk.sky(2520.0, false).light_scale,
        (NIGHT_LIGHT_SCALE * 64.0).round() / 64.0
    );
    assert_eq!(dusk.daylight_at(2700.0), 0.0);
    // A lit time floored just before the message is not a day later.
    assert_eq!(dusk.daylight_at(2399.9), 1.0);
    // Over the dusk hour the scale takes at most 65 values: a relight every few seconds.
    let mut scales: Vec<f32> = (0..=1200)
        .map(|step| dusk.sky(2400.0 + step as f32 * 0.1, false).light_scale)
        .collect();
    scales.dedup();
    assert!(
        scales.len() <= 65 && scales.len() > 30,
        "{} scales",
        scales.len()
    );
    assert_eq!(dusk.sky(2460.0, true).light_scale, LIGHTNING_LIGHT_SCALE);
    // The weather's storm weight and fog reach the sky.
    let foggy = SurvivalSkyClock {
        weather: WeatherLook {
            storm: 0.35,
            fog: 1.0,
            ..WeatherLook::default()
        },
        ..noon
    };
    let sky = foggy.sky(1440.0, false);
    assert_eq!((sky.storm, sky.fog), (0.35, 1.0));
}

fn light() -> RetailLightData {
    RetailLightData {
        ambient: [0.4, 0.4, 0.5],
        horizon_ambient: [0.3, 0.3, 0.4],
        ground_ambient: [0.2, 0.2, 0.2],
        direct: [0.8, 0.7, 0.6],
        sun_direction: [0.0, -1.0, 0.0],
        fog_color: [0.5, 0.5, 0.6],
        fog_start: 100.0,
        fog_end: 1000.0,
    }
}

#[test]
fn the_survival_sky_scales_light_fog_and_dome_and_thickens_fog() {
    let mut scene = light();
    let mut fog = FogResult {
        fog_scaler: 0.2,
        fog_density: 2.0,
        fog_color: [0.5, 0.5, 0.6],
        end_fog_color: [0.4, 0.4, 0.5],
        legacy_fog_scalar: 0.0,
        ..FogResult::default()
    };
    let mut dome = [[0.2, 0.3, 0.8], [1.0, 1.0, 1.0]];
    SurvivalSky {
        light_scale: 0.5,
        storm: 1.0,
        fog: 1.0,
        sight: 1.0,
    }
    .apply(&mut scene, &mut fog, &mut dome);
    assert_eq!(scene.ambient, [0.2, 0.2, 0.25]);
    assert_eq!(scene.direct, [0.4, 0.35, 0.3]);
    assert_eq!(scene.sun_direction, [0.0, -1.0, 0.0]);
    assert_eq!(fog.fog_color, [0.25, 0.25, 0.3]);
    assert_eq!(dome[1], [0.5, 0.5, 0.5]);
    // The fog weather starts at the camera, legacy exponential at density 40.
    assert_eq!(
        (fog.fog_scaler, fog.fog_density, fog.legacy_fog_scalar),
        (0.0, 40.0, 1.0)
    );

    // Clear daylight changes nothing.
    let mut scene = light();
    let authored = FogResult {
        fog_density: 2.0,
        ..FogResult::default()
    };
    let mut fog = authored;
    let mut dome = [[0.2, 0.3, 0.8]];
    SurvivalSky {
        light_scale: 1.0,
        storm: 0.0,
        fog: 0.0,
        sight: 1.0,
    }
    .apply(&mut scene, &mut fog, &mut dome);
    assert_eq!(scene, light());
    assert_eq!(fog, authored);
    assert_eq!(dome, [[0.2, 0.3, 0.8]]);
}

/// From a watchtower's deck the fog draws back by the lookout's sight factor (spec 12
/// "Roofs and heights"): half again as far.
#[test]
fn a_lookout_sees_half_again_as_far_through_the_fog() {
    let mut scene = light();
    let mut fog = FogResult {
        fog_density: 3.0,
        main_fog_start: 50.0,
        main_fog_end: 400.0,
        end_fog_color_distance: 600.0,
        ..FogResult::default()
    };
    let mut dome = [[0.2, 0.3, 0.8]];
    let lookout = clock(1440.0, 1.0, 0.0);
    let sky = SurvivalSkyClock {
        sight: 1.5,
        ..lookout
    }
    .sky(1440.0, false);
    assert_eq!(sky.sight, 1.5);
    sky.apply(&mut scene, &mut fog, &mut dome);
    assert_eq!(
        (
            fog.fog_density,
            fog.main_fog_start,
            fog.main_fog_end,
            fog.end_fog_color_distance
        ),
        (2.0, 75.0, 600.0, 900.0)
    );
    assert_eq!((scene.fog_start, scene.fog_end), (150.0, 1500.0));
    assert_eq!(scene.ambient, light().ambient, "no other change");
}
