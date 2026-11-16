//! How a survival world's environment changes the client's sky and light (game-server
//! `docs/specs/survival-mode.md` section 10 "Day/night, weather and seasons", section 19).
//!
//! A survivor's sky follows its world's own clock (`SurvivalClock`) instead of the realm's
//! game time. Its night is darker than standard night so that light sources matter: the
//! scene light, fog and sky dome scale toward [`NIGHT_LIGHT_SCALE`] as daylight goes. Its
//! weather draws the Light's Storm LightParams (Light.db2 `LightParamsID[2]`, wowdev
//! Light: "storm weather") over the Clear ones, thickens the fog and brings rain or snow.
//! A blizzard (a severe weather event, spec section 10 "World events") whites the fog
//! out outdoors. The extension maps the protocol's weather to a [`WeatherLook`]. A survivor
//! on a watchtower's deck sees farther: its fog draws back by the lookout's sight factor
//! (spec section 12 "Roofs and heights"); a whiteout still closes in on it.

use crate::retail_fog::FogResult;
use crate::retail_light_data::RetailLightData;
use crate::world_time::{HALF_MINUTES_PER_DAY, LIGHT_STEP_HALF_MINUTES};

/// Scene light at full night: survival night is darker than standard night (spec section
/// 10, "ambient light ×0.35", TUNABLE).
pub const NIGHT_LIGHT_SCALE: f32 = 0.35;
/// The light scale moves in these steps, so dawn and dusk relight the scene a few times a
/// minute rather than every lit step.
const LIGHT_SCALE_STEPS: f32 = 64.0;
/// Light scale during a lightning flash (chosen here).
pub const LIGHTNING_LIGHT_SCALE: f32 = 2.5;
/// Fog weather's density, LightData FogDensity units (×0.0005 per yard): half the scene
/// is fogged at about 35 yd (chosen here; zombies see half as far, spec section 10).
const WEATHER_FOG_DENSITY: f32 = 40.0;
/// A blizzard's whiteout density: half the scene is fogged at about 12 yd (chosen here;
/// zombies see 30% as far, spec section 10 "Severe weather events").
const WHITEOUT_FOG_DENSITY: f32 = 120.0;
/// The whiteout's fog colour in daylight, a cold grey-white (chosen here, TUNABLE).
pub const WHITEOUT_FOG_COLOR: [f32; 3] = [0.78, 0.81, 0.85];
/// A blood moon's sky and fog glow, a deep red the night does not darken, and its share of
/// them (chosen here, TUNABLE).
pub const BLOOD_MOON_GLOW: [f32; 3] = [0.42, 0.06, 0.05];
const BLOOD_MOON_GLOW_SHARE: f32 = 0.6;
/// Factor on the scene's ambient light under a blood moon: reddened (chosen here).
pub const BLOOD_MOON_AMBIENT: [f32; 3] = [1.0, 0.55, 0.5];

/// Falling rain or snow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Precipitation {
    Rain {
        /// Drops in the box around the camera.
        drops: u32,
    },
    Snow {
        flakes: u32,
    },
    /// Snow driven by a blizzard's wind.
    Blizzard {
        flakes: u32,
    },
}

/// How a weather looks: the Storm LightParams weight, extra fog, precipitation and
/// lightning.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeatherLook {
    pub storm: f32,
    pub fog: f32,
    /// A blizzard's whiteout: 0 none, 1 full.
    pub whiteout: f32,
    /// A blood moon (a world event) reddens the night: 0 none, 1 full.
    pub blood_moon: f32,
    pub precipitation: Option<Precipitation>,
    pub lightning: bool,
}

/// The survival sky of one lit time: what the scene light sampling changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurvivalSky {
    /// Factor on the scene light, fog and sky colours.
    pub light_scale: f32,
    /// Weight of the Storm LightParams over the Clear ones.
    pub storm: f32,
    /// Extra fog: 0 none, 1 the fog weather.
    pub fog: f32,
    /// A blizzard's whiteout outdoors: 0 none, 1 full.
    pub whiteout: f32,
    /// A blood moon's red night: 0 none, 1 full.
    pub blood_moon: f32,
    /// Factor on how far the survivor sees: 1 on the ground, the lookout's from a
    /// watchtower's deck.
    pub sight: f32,
}

impl SurvivalSky {
    /// The sky seen from inside a building: no whiteout.
    pub fn indoors(self) -> Self {
        Self {
            whiteout: 0.0,
            ..self
        }
    }

    /// Scales the scene light, fog and sky colours and thickens the fog.
    pub fn apply(&self, light: &mut RetailLightData, fog: &mut FogResult, sky: &mut [[f32; 3]]) {
        let scale = |color: &mut [f32; 3]| *color = color.map(|channel| channel * self.light_scale);
        for color in [
            &mut light.ambient,
            &mut light.horizon_ambient,
            &mut light.ground_ambient,
            &mut light.direct,
            &mut light.fog_color,
            &mut fog.fog_color,
            &mut fog.end_fog_color,
            &mut fog.sun_fog_color,
            &mut fog.fog_height_color,
            &mut fog.height_end_fog_color,
        ] {
            scale(color);
        }
        sky.iter_mut().for_each(scale);
        if self.fog > 0.0 {
            let mix = |from: f32, to: f32| from + (to - from) * self.fog;
            fog.fog_scaler = mix(fog.fog_scaler, 0.0);
            fog.fog_density = mix(fog.fog_density, WEATHER_FOG_DENSITY.max(fog.fog_density));
            fog.legacy_fog_scalar = mix(fog.legacy_fog_scalar, 1.0);
        }
        if self.sight != 1.0 {
            fog.fog_density /= self.sight;
            fog.main_fog_start *= self.sight;
            fog.main_fog_end *= self.sight;
            fog.end_fog_color_distance *= self.sight;
            light.fog_start *= self.sight;
            light.fog_end *= self.sight;
        }
        if self.whiteout > 0.0 {
            self.white_out(light, fog, sky);
        }
        if self.blood_moon > 0.0 {
            self.redden(light, fog, sky);
        }
    }

    /// Turns the sky and the fog toward the blood moon's glow and reddens the ambient
    /// light.
    fn redden(&self, light: &mut RetailLightData, fog: &mut FogResult, sky: &mut [[f32; 3]]) {
        let share = BLOOD_MOON_GLOW_SHARE * self.blood_moon.clamp(0.0, 1.0);
        let glow = |color: &mut [f32; 3]| {
            for (channel, target) in color.iter_mut().zip(BLOOD_MOON_GLOW) {
                *channel += (target - *channel) * share;
            }
        };
        for color in [
            &mut light.fog_color,
            &mut fog.fog_color,
            &mut fog.end_fog_color,
            &mut fog.sun_fog_color,
            &mut fog.fog_height_color,
            &mut fog.height_end_fog_color,
        ] {
            glow(color);
        }
        sky.iter_mut().for_each(glow);
        let tint = |color: &mut [f32; 3]| {
            for (channel, factor) in color.iter_mut().zip(BLOOD_MOON_AMBIENT) {
                *channel *= 1.0 + (factor - 1.0) * self.blood_moon;
            }
        };
        for color in [
            &mut light.ambient,
            &mut light.horizon_ambient,
            &mut light.ground_ambient,
        ] {
            tint(color);
        }
    }

    /// Thickens the fog to the whiteout's and turns the fog and the sky its colour, under
    /// the scene light.
    fn white_out(&self, light: &mut RetailLightData, fog: &mut FogResult, sky: &mut [[f32; 3]]) {
        let amount = self.whiteout.clamp(0.0, 1.0);
        let mix = |from: f32, to: f32| from + (to - from) * amount;
        fog.fog_scaler = mix(fog.fog_scaler, 0.0);
        fog.fog_density = mix(fog.fog_density, WHITEOUT_FOG_DENSITY.max(fog.fog_density));
        fog.legacy_fog_scalar = mix(fog.legacy_fog_scalar, 1.0);
        let white = WHITEOUT_FOG_COLOR.map(|channel| channel * self.light_scale);
        let whiten = |color: &mut [f32; 3]| {
            for (channel, target) in color.iter_mut().zip(white) {
                *channel = mix(*channel, target);
            }
        };
        for color in [
            &mut light.fog_color,
            &mut fog.fog_color,
            &mut fog.end_fog_color,
            &mut fog.sun_fog_color,
            &mut fog.fog_height_color,
            &mut fog.height_end_fog_color,
        ] {
            whiten(color);
        }
        sky.iter_mut().for_each(whiten);
    }
}

/// The survival clock as the client's sky reads it: the last `SurvivalClock` and its
/// weather's look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurvivalSkyClock {
    /// Game minutes per real second; 0 while the server holds the time.
    pub minutes_per_second: f32,
    /// The message's time of day, in LightData half-minutes.
    pub half_minutes: f32,
    pub daylight: f32,
    pub daylight_per_minute: f32,
    pub weather: WeatherLook,
    /// The survivor's sight factor (its lookout's, else 1).
    pub sight: f32,
}

impl SurvivalSkyClock {
    /// The lit-time step: one real second of the world's clock, as the standard step is
    /// one real second of the realm's (`LIGHT_STEP_HALF_MINUTES`).
    pub fn light_step(&self) -> f32 {
        (self.minutes_per_second * 2.0).max(LIGHT_STEP_HALF_MINUTES)
    }

    /// Daylight at time of day `half_minutes`, run on from the message at its rate. A lit
    /// time floored just before the message counts back, not a day on.
    pub fn daylight_at(&self, half_minutes: f32) -> f32 {
        let half_day = HALF_MINUTES_PER_DAY as f32 / 2.0;
        let elapsed = (half_minutes - self.half_minutes + half_day)
            .rem_euclid(HALF_MINUTES_PER_DAY as f32)
            - half_day;
        (self.daylight + self.daylight_per_minute * elapsed / 2.0).clamp(0.0, 1.0)
    }

    /// The sky at lit time `half_minutes`; `lightning` while a flash lasts.
    pub fn sky(&self, half_minutes: f32, lightning: bool) -> SurvivalSky {
        let night = NIGHT_LIGHT_SCALE + (1.0 - NIGHT_LIGHT_SCALE) * self.daylight_at(half_minutes);
        let light_scale = if lightning {
            LIGHTNING_LIGHT_SCALE
        } else {
            (night * LIGHT_SCALE_STEPS).round() / LIGHT_SCALE_STEPS
        };
        SurvivalSky {
            light_scale,
            storm: self.weather.storm,
            fog: self.weather.fog,
            whiteout: self.weather.whiteout,
            blood_moon: self.weather.blood_moon,
            sight: self.sight,
        }
    }
}
