//! A survivor's environment (game-server `docs/specs/survival-mode.md` section 10
//! "Day/night, weather and seasons", section 19): the world's own clock replaces the
//! realm's game time, its night is darker so light sources matter, its weather draws the
//! storm sky, fog, rain or snow and lightning, snow lies on the ground with footprints in
//! it, and lit light sources light the units that carry them. Standard characters never receive `SurvivalClock`, so none of this runs
//! for them.

pub(crate) mod flood;
pub(crate) mod footprints;
pub(crate) mod precipitation;
pub(crate) mod roof_snow;
pub(crate) mod snow_cover;
pub(crate) mod unit_lights;
pub(crate) mod world_events;

use std::time::Instant;

use game_engine_core::survival_sky::{Precipitation, SurvivalSkyClock, WeatherLook};
use game_engine_core::world_time::light_half_minutes_by;
use game_engine_ui_model::survival_world_events::EventShow;
use godot::prelude::*;
use shared::protocol::{
    SurvivalClock, SurvivalLightKind, SurvivalLightStatus, SurvivalWeather, SurvivalWorldEvent,
    WORLD_EVENT_BLIZZARD, WORLD_EVENT_BLOOD_MOON,
};

/// `SurvivalInteriorState` is the survivor's authoritative indoor flag, distinct
/// from roof-only shelter. A camera inside an authored WMO also hides the particles.
fn precipitation_is_hidden(camera_in_wmo: bool, survivor_indoors: bool) -> bool {
    camera_in_wmo || survivor_indoors
}

/// How each weather looks (chosen here, TUNABLE): the Storm LightParams weight, extra fog,
/// precipitation and lightning (spec section 10: fog, rain, a storm is rain with lightning,
/// snow in winter).
pub(crate) fn weather_look(weather: SurvivalWeather) -> WeatherLook {
    let look = |storm, fog, precipitation, lightning| WeatherLook {
        storm,
        fog,
        whiteout: 0.0,
        blood_moon: 0.0,
        precipitation,
        lightning,
    };
    match weather {
        SurvivalWeather::Clear => look(0.0, 0.0, None, false),
        SurvivalWeather::Overcast => look(0.5, 0.0, None, false),
        SurvivalWeather::Fog => look(0.35, 1.0, None, false),
        SurvivalWeather::Rain => look(0.8, 0.15, Some(Precipitation::Rain { drops: 3000 }), false),
        SurvivalWeather::Storm => look(1.0, 0.25, Some(Precipitation::Rain { drops: 6000 }), true),
        SurvivalWeather::Snow => look(0.6, 0.2, Some(Precipitation::Snow { flakes: 2500 }), false),
    }
}

/// How the world events under way change the weather's look (chosen here, TUNABLE): a
/// blizzard (`WORLD_EVENT_BLIZZARD`) whites the fog out outdoors and drives 9000 flakes on
/// its wind; a blood moon (`WORLD_EVENT_BLOOD_MOON`) reddens the night. The other events
/// look like their weather (a thunderstorm storm, a heat wave clear) or not at all.
pub(crate) fn event_look(look: WeatherLook, events: &[SurvivalWorldEvent]) -> WeatherLook {
    let under_way = |kind| events.iter().any(|event| event.kind == kind);
    let mut look = look;
    if under_way(WORLD_EVENT_BLIZZARD) {
        look = WeatherLook {
            storm: 0.75,
            whiteout: 1.0,
            precipitation: Some(Precipitation::Blizzard { flakes: 9000 }),
            ..look
        };
    }
    if under_way(WORLD_EVENT_BLOOD_MOON) {
        look.blood_moon = 1.0;
    }
    look
}

/// The sky clock of a `SurvivalClock` message under the world events under way.
pub(crate) fn sky_clock(clock: &SurvivalClock, events: &[SurvivalWorldEvent]) -> SurvivalSkyClock {
    SurvivalSkyClock {
        minutes_per_second: clock.minutes_per_second,
        half_minutes: clock.second_of_day() as f32 / 30.0,
        daylight: clock.daylight,
        daylight_per_minute: clock.daylight_per_minute,
        weather: event_look(weather_look(clock.weather), events),
        sight: 1.0,
    }
}

/// Real seconds between lightning flashes in a storm, and a flash's length (chosen here,
/// TUNABLE).
const LIGHTNING_INTERVAL: (f32, f32) = (6.0, 20.0);
const LIGHTNING_FLASH: f32 = 0.15;

/// Storm flashes: a seeded stream of waits and short flashes.
#[derive(Debug)]
struct Lightning {
    rng: u64,
    /// Seconds to the next flash, or left of the current one.
    timer: f32,
    flashing: bool,
}

impl Default for Lightning {
    fn default() -> Self {
        Self {
            rng: 0x2545_f491_4f6c_dd1d,
            timer: LIGHTNING_INTERVAL.0,
            flashing: false,
        }
    }
}

impl Lightning {
    fn next_wait(&mut self) -> f32 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let unit =
            (self.rng.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40) as f32 / (1u64 << 24) as f32;
        LIGHTNING_INTERVAL.0 + (LIGHTNING_INTERVAL.1 - LIGHTNING_INTERVAL.0) * unit
    }

    /// Lightning struck nearby: a flash now.
    fn strike(&mut self) {
        self.flashing = true;
        self.timer = LIGHTNING_FLASH;
    }

    fn advance(&mut self, delta: f32, storming: bool) {
        if !storming {
            self.flashing = false;
            return;
        }
        self.timer -= delta;
        if self.timer > 0.0 {
            return;
        }
        self.flashing = !self.flashing;
        self.timer = if self.flashing {
            LIGHTNING_FLASH
        } else {
            self.next_wait()
        };
    }
}

/// What the client knows of its survival world's environment.
#[derive(Default)]
pub(crate) struct SurvivalEnvironment {
    /// The last `SurvivalClock` and the sky it lights.
    clock: Option<(SurvivalClock, SurvivalSkyClock)>,
    /// Carried lights (`SurvivalLightStatus`).
    pub lights: Option<SurvivalLightStatus>,
    lightning: Lightning,
    pub precipitation: precipitation::Precipitation,
    /// Footprints in snow around the survivor (`SurvivalFootprints`).
    pub footprints: footprints::Footprints,
    /// Snow lying on the ground and the tops of the world.
    snow: snow_cover::SnowCover,
    /// The world events under way (`WorldEventState`).
    events: Vec<SurvivalWorldEvent>,
    /// Water surfaces for the low ground under a flood (`SurvivalFlood`).
    pub flood: flood::FloodWater,
    /// Warnings and reports waiting for the world to show.
    pub pending_shows: Vec<EventShow>,
    /// Rain and snow kept off the ground under the base's roofs.
    pub roof_snow: roof_snow::RoofSnow,
    /// The survivor's sight factor from a watchtower's deck; `None` on the ground.
    sight: Option<f32>,
}

impl SurvivalEnvironment {
    /// A clock message; the realm-clock values (`second of day`, `speed`) the client's
    /// world time runs on.
    pub fn receive_clock(&mut self, clock: SurvivalClock) -> (u32, f32) {
        self.snow.receive(&clock);
        let sky = SurvivalSkyClock {
            sight: self.sight.unwrap_or(1.0),
            ..sky_clock(&clock, &self.events)
        };
        self.clock = Some((clock, sky));
        (clock.second_of_day(), clock.minutes_per_second)
    }

    /// The survivor's sight factor (spec 12 "Roofs and heights": a watchtower's lookout
    /// sees farther through the fog); the sky relights when it changes.
    pub fn set_sight(&mut self, sight: f32) {
        self.sight = (sight != 1.0).then_some(sight);
        if let Some((_, sky)) = &mut self.clock {
            sky.sight = sight;
        }
    }

    /// A blizzard is under way.
    pub fn blizzard(&self) -> bool {
        self.events
            .iter()
            .any(|event| event.kind == WORLD_EVENT_BLIZZARD)
    }

    pub fn events(&self) -> &[SurvivalWorldEvent] {
        &self.events
    }

    /// The world's events under way now: a blizzard's look replaces its snow's and piles
    /// the snow fast, a blood moon reddens the night. Returns the events they replaced.
    pub fn receive_events(&mut self, events: Vec<SurvivalWorldEvent>) -> Vec<SurvivalWorldEvent> {
        let before = std::mem::replace(&mut self.events, events);
        self.snow.drive(self.blizzard());
        if let Some((clock, sky)) = self.clock.as_mut() {
            *sky = SurvivalSkyClock {
                sight: sky.sight,
                ..sky_clock(clock, &self.events)
            };
        }
        before
    }

    /// Lightning struck nearby: the sky flashes now.
    pub fn strike_lightning(&mut self) {
        self.lightning.strike();
    }

    pub fn clock(&self) -> Option<&SurvivalClock> {
        self.clock.as_ref().map(|(clock, _)| clock)
    }

    /// The sky clock and whether lightning flashes, for the world light.
    pub fn sky(&self) -> Option<(&SurvivalSkyClock, bool)> {
        self.clock
            .as_ref()
            .map(|(_, sky)| (sky, self.lightning.flashing))
    }

    /// The scene light scale at world time `minutes`, for tinting what the scene light
    /// does not reach.
    pub fn light_scale(&self, minutes: f32) -> f32 {
        self.sky().map_or(1.0, |(sky, flashing)| {
            sky.sky(light_half_minutes_by(minutes, sky.light_step()), flashing)
                .light_scale
        })
    }

    /// `delta` real seconds: lightning, and the snow cover's step when it changed.
    pub fn advance(&mut self, delta: f32) -> Option<f32> {
        let storming = self
            .clock
            .as_ref()
            .is_some_and(|(_, sky)| sky.weather.lightning);
        self.lightning.advance(delta, storming);
        let (clock, _) = self.clock.as_ref()?;
        self.snow.advance(delta, clock);
        self.snow.change()
    }

    /// Back to the realm's game time: leaving the world or a standard character.
    pub fn reset(&mut self) {
        self.clock = None;
        self.lights = None;
        self.events.clear();
        self.flood.reset();
        self.pending_shows.clear();
        self.snow.drive(false);
        self.lightning = Lightning::default();
        self.precipitation.reset();
        self.footprints.reset();
        if let Some(bare) = self.snow.reset() {
            snow_cover::write(bare);
        }
        self.roof_snow.reset();
    }
}

/// The clock tooltip's survival lines: the world's day and season, its weather and air
/// temperature (spec section 19: a clock with day number, season and weather).
pub(crate) fn clock_lines(clock: &SurvivalClock) -> [(String, String); 2] {
    [
        ("Day:".into(), format!("{} ({:?})", clock.day, clock.season)),
        (
            "Weather:".into(),
            format!("{:?}, {:.0}°C", clock.weather, clock.air_temperature),
        ),
    ]
}

/// The hour and minute of world time `half_minutes` (LightData half-minutes).
fn time_of_day(half_minutes: f32) -> (u32, u32) {
    let minute_of_day = (half_minutes / 2.0).floor() as u32 % 1440;
    (minute_of_day / 60, minute_of_day % 60)
}

/// `/light torch|flashlight|lantern|off`: light a carried light or put it out. `None` when
/// `line` is not that command, `Some(Err)` for an unknown light.
pub(crate) fn light_command(line: &str) -> Option<Result<Option<SurvivalLightKind>, String>> {
    let mut words = line.trim().split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("/light") {
        return None;
    }
    Some(match words.next().map(str::to_ascii_lowercase).as_deref() {
        Some("torch") => Ok(Some(SurvivalLightKind::Torch)),
        Some("flashlight") => Ok(Some(SurvivalLightKind::Flashlight)),
        Some("lantern") => Ok(Some(SurvivalLightKind::Lantern)),
        Some("off") | None => Ok(None),
        Some(other) => Err(format!(
            "Unknown light '{other}'. Use /light torch, flashlight, lantern or off."
        )),
    })
}

impl crate::GameClient {
    pub(super) fn receive_survival_clock(&mut self, clock: SurvivalClock) {
        let (second, speed) = self.survival.receive_clock(clock);
        self.world_clock = Some((second, speed, Instant::now()));
    }

    /// A survival world's hour and minute, from the client's world time.
    pub(super) fn survival_time_of_day(&self) -> Option<(u32, u32)> {
        self.survival.clock()?;
        Some(time_of_day(self.world_minutes))
    }

    /// Lightning before the world light samples this frame, and the lying snow.
    pub(super) fn update_survival_weather(&mut self, delta: f32) {
        if let Some(cover) = self.survival.advance(delta) {
            snow_cover::write(cover);
        }
        self.show_world_event_news();
        let sight = self.account.survival_bases.sight_factor();
        self.survival.set_sight(sight);
    }

    /// Footprints the server sent, fading on the world's clock.
    pub(super) fn receive_survival_footprints(
        &mut self,
        message: shared::protocol::SurvivalFootprints,
    ) {
        let minutes_per_second = self
            .survival
            .clock()
            .map_or(0.0, |clock| clock.minutes_per_second);
        self.survival
            .footprints
            .receive(message, minutes_per_second, Instant::now());
    }

    /// Rain or snow over the camera, after the camera moved, and footprints in snow.
    pub(super) fn place_precipitation(&mut self) -> Result<(), String> {
        let mut parent = self.to_gd().upcast::<Node3D>();
        if self.survival.footprints.count() > 0 {
            let ground = crate::ground::TerrainGround {
                terrain: &self.terrain,
                walls: &|_, _, _| None,
                step_wall_blocked: &|_, _, _| false,
                game_object_floor: &|_, _| None,
            };
            let floor =
                |point: Vector3| ground.collision_floor(glam::Vec3::new(point.x, point.y, point.z));
            self.survival
                .footprints
                .sync(&mut parent, &self.data_root, Instant::now(), &floor)?;
        }
        let fall = self
            .survival
            .sky()
            .and_then(|(sky, _)| sky.weather.precipitation);
        if fall.is_none() && self.survival.precipitation.falling().is_none() {
            return Ok(());
        }
        let light_scale = self.survival.light_scale(self.world_minutes);
        self.survival
            .precipitation
            .sync(&mut parent, &self.data_root, fall, light_scale)?;
        if let Some(camera) = self.world_camera.position() {
            let camera_in_wmo = self.world_objects.camera_fog(camera).is_some();
            let indoors = precipitation_is_hidden(camera_in_wmo, self.survival_hud.hud.indoors);
            self.survival.precipitation.place(camera, indoors);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wmo_or_survival_indoor_state_hides_rain_and_snow() {
        let rain = weather_look(SurvivalWeather::Rain).precipitation;
        let snow = weather_look(SurvivalWeather::Snow).precipitation;
        assert!(rain.is_some());
        assert!(snow.is_some());
        assert!(precipitation_is_hidden(true, false));
        assert!(precipitation_is_hidden(false, true));
        let under_roof_only = shared::protocol::SurvivalShelter {
            under_roof: true,
            ..Default::default()
        };
        assert!(!precipitation_is_hidden(false, under_roof_only.indoors));
        assert!(
            !precipitation_is_hidden(false, false),
            "the flat deck is outdoors"
        );
    }

    #[test]
    fn rain_and_storm_fall_snow_falls_as_snow_and_storms_flash() {
        assert_eq!(weather_look(SurvivalWeather::Clear), WeatherLook::default());
        assert_eq!(
            weather_look(SurvivalWeather::Rain).precipitation,
            Some(Precipitation::Rain { drops: 3000 })
        );
        let storm = weather_look(SurvivalWeather::Storm);
        assert_eq!((storm.storm, storm.lightning), (1.0, true));
        assert!(matches!(storm.precipitation, Some(Precipitation::Rain { drops }) if drops > 3000));
        assert!(matches!(
            weather_look(SurvivalWeather::Snow).precipitation,
            Some(Precipitation::Snow { .. })
        ));
        assert_eq!(weather_look(SurvivalWeather::Fog).fog, 1.0);
        // Day 2 at 12:00 in rain: the storm sky at 0.8, full daylight.
        let rainy = sky_clock(
            &SurvivalClock {
                world_id: 1,
                game_minutes: 1440.0 + 720.0,
                minutes_per_second: 0.2,
                day: 2,
                season: shared::protocol::SurvivalSeason::Spring,
                weather: SurvivalWeather::Rain,
                daylight: 1.0,
                daylight_per_minute: 0.0,
                air_temperature: 12.0,
            },
            &[],
        );
        assert_eq!(rainy.half_minutes, 1440.0);
        let sky = rainy.sky(1440.0, false);
        assert_eq!((sky.storm, sky.light_scale), (0.8, 1.0));
    }

    #[test]
    fn a_storm_clock_drives_a_brief_sky_flash_and_clear_weather_cancels_it() {
        let mut environment = SurvivalEnvironment::default();
        let storm = SurvivalClock {
            weather: SurvivalWeather::Storm,
            ..snowy_noon()
        };
        environment.receive_clock(storm.clone());
        environment.advance(5.99);
        assert!(!environment.sky().unwrap().1);
        environment.advance(0.02);
        let (sky, flashing) = environment.sky().unwrap();
        assert!(flashing);
        let sky_at_noon = sky.half_minutes;
        assert!(
            sky.sky(sky_at_noon, flashing).light_scale > sky.sky(sky_at_noon, false).light_scale
        );
        environment.advance(0.16);
        assert!(!environment.sky().unwrap().1);

        environment.strike_lightning();
        assert!(environment.sky().unwrap().1);
        environment.receive_clock(SurvivalClock {
            weather: SurvivalWeather::Clear,
            ..storm
        });
        environment.advance(0.01);
        assert!(!environment.sky().unwrap().1);
    }

    fn snowy_noon() -> SurvivalClock {
        SurvivalClock {
            world_id: 1,
            game_minutes: 84.0 * 3.0 * 1440.0 + 720.0,
            minutes_per_second: 0.2,
            day: 253,
            season: shared::protocol::SurvivalSeason::Winter,
            weather: SurvivalWeather::Snow,
            daylight: 1.0,
            daylight_per_minute: 0.0,
            air_temperature: -11.0,
        }
    }

    fn blizzard() -> SurvivalWorldEvent {
        SurvivalWorldEvent {
            kind: WORLD_EVENT_BLIZZARD,
            name: "blizzard".into(),
            starts_at: 84.0 * 3.0 * 1440.0 + 700.0,
            ends_at: 84.0 * 3.0 * 1440.0 + 940.0,
            arrival: shared::protocol::SurvivalEventNotice::RaidWarning {
                text: "Blizzard! Get indoors or by a fire.".into(),
            },
            end_text: Some("The blizzard has blown itself out.".into()),
        }
    }

    fn supply_cart() -> SurvivalWorldEvent {
        SurvivalWorldEvent {
            kind: 200,
            name: "supply cart".into(),
            ..blizzard()
        }
    }

    #[test]
    fn a_blizzard_whites_the_snow_out_a_blood_moon_reddens_the_night_others_change_nothing() {
        let snow = weather_look(SurvivalWeather::Snow);
        let blizzard = event_look(snow, &[blizzard()]);
        assert_eq!(blizzard.whiteout, 1.0);
        assert_eq!(blizzard.storm, 0.75);
        assert_eq!(blizzard.blood_moon, 0.0);
        assert_eq!(
            blizzard.precipitation,
            Some(Precipitation::Blizzard { flakes: 9000 })
        );
        assert_eq!(event_look(snow, &[]), snow);
        assert_eq!(event_look(snow, &[supply_cart()]), snow);
        let clear = weather_look(SurvivalWeather::Clear);
        let blood_moon = SurvivalWorldEvent {
            kind: WORLD_EVENT_BLOOD_MOON,
            ..supply_cart()
        };
        let red = event_look(clear, &[blood_moon]);
        assert_eq!(
            red,
            WeatherLook {
                blood_moon: 1.0,
                ..clear
            }
        );
    }

    #[test]
    fn the_events_relook_the_sky_until_the_blizzard_passes_or_the_world_is_left() {
        let mut environment = SurvivalEnvironment::default();
        environment.receive_clock(snowy_noon());
        let whiteout = |environment: &SurvivalEnvironment| {
            environment.sky().map(|(sky, _)| sky.weather.whiteout)
        };
        assert_eq!(whiteout(&environment), Some(0.0));
        // Another kind changes nothing of the sky.
        assert!(environment.receive_events(vec![supply_cart()]).is_empty());
        assert_eq!(whiteout(&environment), Some(0.0));
        environment.receive_events(vec![supply_cart(), blizzard()]);
        assert_eq!(whiteout(&environment), Some(1.0));
        // The next hourly clock keeps the blizzard's look.
        environment.receive_clock(snowy_noon());
        assert_eq!(whiteout(&environment), Some(1.0));
        assert_eq!(
            environment.receive_events(Vec::new()),
            vec![supply_cart(), blizzard()]
        );
        assert_eq!(whiteout(&environment), Some(0.0));
        environment.receive_events(vec![blizzard()]);
        environment.reset();
        assert!(!environment.blizzard());
        assert!(environment.sky().is_none());
    }

    #[test]
    fn the_clock_tooltip_names_day_season_weather_and_temperature() {
        let clock = SurvivalClock {
            world_id: 1,
            game_minutes: 3.0 * 1440.0 + 600.0,
            minutes_per_second: 0.2,
            day: 4,
            season: shared::protocol::SurvivalSeason::Winter,
            weather: SurvivalWeather::Snow,
            daylight: 1.0,
            daylight_per_minute: 0.0,
            air_temperature: -7.4,
        };
        assert_eq!(
            clock_lines(&clock),
            [
                ("Day:".to_owned(), "4 (Winter)".to_owned()),
                ("Weather:".to_owned(), "Snow, -7°C".to_owned()),
            ]
        );
    }

    #[test]
    fn world_time_reads_as_hours_and_minutes() {
        assert_eq!(time_of_day(0.0), (0, 0));
        assert_eq!(time_of_day(2700.9), (22, 30));
        assert_eq!(time_of_day(2879.99), (23, 59));
    }

    #[test]
    fn light_commands_name_a_carried_light_or_off() {
        assert_eq!(light_command("/say hi"), None);
        assert_eq!(light_command("/lightning"), None);
        assert_eq!(
            light_command("/light torch"),
            Some(Ok(Some(SurvivalLightKind::Torch)))
        );
        assert_eq!(
            light_command(" /LIGHT Flashlight "),
            Some(Ok(Some(SurvivalLightKind::Flashlight)))
        );
        assert_eq!(
            light_command("/light lantern"),
            Some(Ok(Some(SurvivalLightKind::Lantern)))
        );
        assert_eq!(light_command("/light off"), Some(Ok(None)));
        assert_eq!(light_command("/light"), Some(Ok(None)));
        assert!(matches!(light_command("/light campfire"), Some(Err(_))));
    }

    #[test]
    fn storms_flash_briefly_between_long_waits_and_calm_ends_a_flash() {
        let mut lightning = Lightning::default();
        let mut flashes = 0;
        let mut lit_frames = 0;
        let mut was = false;
        // Ten minutes of 60 fps storm.
        for _ in 0..36_000 {
            lightning.advance(1.0 / 60.0, true);
            if lightning.flashing {
                lit_frames += 1;
                if !was {
                    flashes += 1;
                }
            }
            was = lightning.flashing;
        }
        // One flash every 6-20 s: 30-100 in ten minutes, each 9-10 frames.
        assert!((30..=100).contains(&flashes), "{flashes} flashes");
        assert!(
            lit_frames >= flashes * 9 && lit_frames <= flashes * 10,
            "{lit_frames}"
        );
        lightning.flashing = true;
        lightning.advance(1.0 / 60.0, false);
        assert!(!lightning.flashing);
    }

    #[test]
    fn a_strike_nearby_flashes_at_once_for_a_flash_then_waits_again() {
        let mut lightning = Lightning::default();
        lightning.advance(1.0, true);
        assert!(!lightning.flashing);
        lightning.strike();
        assert!(lightning.flashing);
        lightning.advance(0.1, true);
        assert!(lightning.flashing);
        lightning.advance(0.1, true);
        assert!(!lightning.flashing);
        assert!(lightning.timer >= LIGHTNING_INTERVAL.0);
    }
}
