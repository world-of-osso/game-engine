//! Snow lying on a survival world (game-server `docs/specs/survival-mode.md` section 10:
//! snow in winter, footprints in it): falling snow covers the ground, the tops of buildings
//! outside and of world models, and buries the grass; in winter frost it stays after the
//! fall, otherwise it melts. The cover is one global shader parameter,
//! `survival_snow_cover` (0..1, `shaders/survival_snow.gdshaderinc`), written in 1/32 steps
//! only when the step changes. Standard play never writes it and its project default is 0,
//! where every covered shader skips the snow.

use godot::classes::RenderingServer;
use godot::prelude::*;
use shared::protocol::{SurvivalClock, SurvivalSeason, SurvivalWeather};

pub(crate) const PARAMETER: &str = "survival_snow_cover";
/// The cover is written in steps of 1/32.
const STEPS: f32 = 32.0;
/// Game minutes for falling snow to cover bare ground, and for lying snow to melt away
/// (chosen here, TUNABLE).
const SETTLE_MINUTES: f32 = 30.0;
const MELT_MINUTES: f32 = 120.0;
/// A blizzard (severe weather event) covers bare ground in this many game minutes (chosen
/// here, TUNABLE: heavy snow).
const BLIZZARD_SETTLE_MINUTES: f32 = 5.0;

/// Whether snow lies under `clock`: it is snowing, or it is winter at or below freezing.
pub(crate) fn lies(clock: &SurvivalClock) -> bool {
    clock.weather == SurvivalWeather::Snow
        || (clock.season == SurvivalSeason::Winter && clock.air_temperature <= 0.0)
}

#[derive(Debug, Default)]
pub(crate) struct SnowCover {
    /// The cover, 0..1; none before the first clock.
    cover: Option<f32>,
    /// The step last written to the shaders.
    written: f32,
    /// A blizzard drives the snow: it settles in `BLIZZARD_SETTLE_MINUTES`.
    blizzard: bool,
}

impl SnowCover {
    /// The ground under the first clock is as that clock has it: the client does not know
    /// how long it has snowed.
    pub fn receive(&mut self, clock: &SurvivalClock) {
        if self.cover.is_none() {
            self.cover = Some(if lies(clock) { 1.0 } else { 0.0 });
        }
    }

    /// A blizzard rages (or no longer does).
    pub fn drive(&mut self, blizzard: bool) {
        self.blizzard = blizzard;
    }

    /// `delta` real seconds under `clock`: the cover settles or melts at the world's clock
    /// speed, settling fast in a blizzard; a held clock shows its weather's ground at once.
    pub fn advance(&mut self, delta: f32, clock: &SurvivalClock) {
        let Some(cover) = self.cover.as_mut() else {
            return;
        };
        let target = if lies(clock) { 1.0 } else { 0.0 };
        let minutes = delta * clock.minutes_per_second;
        let settle_minutes = if self.blizzard {
            BLIZZARD_SETTLE_MINUTES
        } else {
            SETTLE_MINUTES
        };
        *cover = if clock.minutes_per_second <= 0.0 {
            target
        } else if target > *cover {
            (*cover + minutes / settle_minutes).min(target)
        } else {
            (*cover - minutes / MELT_MINUTES).max(target)
        };
    }

    /// The cover's step when it differs from the one written.
    pub fn change(&mut self) -> Option<f32> {
        let step = (self.cover.unwrap_or(0.0) * STEPS).round() / STEPS;
        (step != self.written).then(|| {
            self.written = step;
            step
        })
    }

    /// No survival world: the cover goes, and is written bare if it was not.
    pub fn reset(&mut self) -> Option<f32> {
        self.cover = None;
        self.change()
    }
}

/// Writes `cover` to every covered shader.
pub(crate) fn write(cover: f32) {
    let mut server = RenderingServer::singleton();
    crate::rebuild_guard::set_global_shader_parameter(&mut server, PARAMETER, &cover.to_variant());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(
        weather: SurvivalWeather,
        season: SurvivalSeason,
        air: f32,
        speed: f32,
    ) -> SurvivalClock {
        SurvivalClock {
            world_id: 1,
            game_minutes: 13.0 * 60.0,
            minutes_per_second: speed,
            day: 22,
            season,
            weather,
            daylight: 1.0,
            daylight_per_minute: 0.0,
            air_temperature: air,
        }
    }

    #[test]
    fn a_blizzard_covers_bare_ground_in_five_game_minutes() {
        // 0.2 game minutes a real second: five game minutes are 25 real seconds.
        let snowing = clock(SurvivalWeather::Snow, SurvivalSeason::Winter, -8.0, 0.2);
        let clear = clock(SurvivalWeather::Clear, SurvivalSeason::Winter, 4.0, 0.2);
        let mut snow = SnowCover::default();
        snow.receive(&clear);
        snow.drive(true);
        snow.advance(12.5, &snowing);
        assert_eq!(snow.change(), Some(0.5));
        snow.advance(12.5, &snowing);
        assert_eq!(snow.change(), Some(1.0));
    }

    #[test]
    fn falling_snow_covers_the_ground_in_half_a_game_hour_and_it_melts_in_two() {
        // 0.2 game minutes a real second: half a game hour is 150 real seconds.
        let snowing = clock(SurvivalWeather::Snow, SurvivalSeason::Autumn, 1.0, 0.2);
        let clear = clock(SurvivalWeather::Clear, SurvivalSeason::Autumn, 4.0, 0.2);
        let mut snow = SnowCover::default();
        assert_eq!(snow.change(), None, "nothing is written before a clock");
        snow.receive(&clear);
        assert_eq!(snow.change(), None, "bare ground is the project default");
        snow.advance(1.0, &snowing);
        // 1/150 of the cover rounds to the first step's half: still bare.
        assert_eq!(snow.change(), None);
        snow.advance(74.0, &snowing);
        assert_eq!(snow.change(), Some(0.5));
        assert_eq!(snow.change(), None, "unchanged steps are not rewritten");
        snow.advance(75.0, &snowing);
        assert_eq!(snow.change(), Some(1.0));
        snow.advance(10.0, &snowing);
        assert_eq!(snow.change(), None);
        // A later clock does not reset the ground.
        snow.receive(&clear);
        snow.advance(300.0, &clear);
        assert_eq!(snow.change(), Some(0.5), "an hour melts half");
        snow.advance(300.0, &clear);
        assert_eq!(snow.change(), Some(0.0));
    }

    #[test]
    fn winter_frost_keeps_the_snow_and_a_held_clock_shows_its_ground_at_once() {
        let frost = clock(SurvivalWeather::Clear, SurvivalSeason::Winter, -4.0, 0.2);
        let thaw = clock(SurvivalWeather::Clear, SurvivalSeason::Winter, 2.0, 0.0);
        let mut snow = SnowCover::default();
        snow.receive(&frost);
        assert_eq!(
            snow.change(),
            Some(1.0),
            "a frosty winter day enters on snow"
        );
        snow.advance(600.0, &frost);
        assert_eq!(snow.change(), None);
        snow.advance(0.016, &thaw);
        assert_eq!(snow.change(), Some(0.0));
        assert!(lies(&clock(
            SurvivalWeather::Snow,
            SurvivalSeason::Spring,
            3.0,
            0.2
        )));
    }

    #[test]
    fn standard_play_skips_the_snow_in_every_covered_shader() {
        let godot = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let read = |path: &str| std::fs::read_to_string(godot.join(path)).unwrap();
        assert!(
            read("project.godot")
                .contains("survival_snow_cover={\n\"type\": \"float\",\n\"value\": 0.0\n}"),
            "the project default is bare ground"
        );
        for shader in ["terrain", "wmo", "m2"] {
            let text = read(&format!("shaders/{shader}.gdshader"));
            assert!(text.contains("#include \"res://shaders/survival_snow.gdshaderinc\""));
            // The one snowy write sits inside the one cover guard.
            assert_eq!(
                text.matches("if (survival_snow_cover > 0.0").count(),
                1,
                "{shader}"
            );
            assert_eq!(text.matches("survival_snowy(").count(), 1, "{shader}");
            let guard = text.find("if (survival_snow_cover > 0.0").unwrap();
            let write = text.find("survival_snowy(").unwrap();
            assert!(
                write > guard && !text[guard..write].contains('}'),
                "{shader}"
            );
        }
        // Grass keeps its visibility at a bare 0: the snow is behind the cover guard, and
        // under a base's roof no snow buries it (`survival_snow_open`).
        let detail = read("shaders/ground_detail.gdshader");
        let guard = detail.find("if (survival_snow_cover > 0.0)").unwrap();
        let bury = detail
            .find("detail_visibility *= 1.0 - 0.85 * survival_snow_cover * survival_snow_open(")
            .unwrap();
        assert!(bury > guard && !detail[guard..bury].contains('}'));
        // The roof map is read only inside the snow weight, which only snowy writes use.
        let include = read("shaders/survival_snow.gdshaderinc");
        assert!(include.contains("if (survival_snow_roof_area.z <= 0.0) {\n\t\treturn 1.0;"));
    }

    #[test]
    fn leaving_writes_bare_ground_only_after_snow_was_written() {
        let mut standard = SnowCover::default();
        assert_eq!(
            standard.reset(),
            None,
            "standard play never writes the cover"
        );
        let mut snow = SnowCover::default();
        snow.receive(&clock(
            SurvivalWeather::Snow,
            SurvivalSeason::Winter,
            -6.0,
            0.2,
        ));
        assert_eq!(snow.change(), Some(1.0));
        assert_eq!(snow.reset(), Some(0.0));
        assert_eq!(snow.reset(), None);
    }
}
