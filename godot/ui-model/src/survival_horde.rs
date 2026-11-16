//! Horde warnings of a survival world (game-server docs/specs/survival-mode.md section 9
//! "Hordes", section 19 "horde warnings"): the radio report a game day before a horde sets
//! out plays in the TalkingHead frame, spoken by the report's speaker; the moans of a horde
//! within earshot are a RaidBossEmote line and a chat line; a horde's end is a system line.

use shared::protocol::{HordeNearby, HordeWarning};

use crate::talking_head::{TalkingHeadLine, TextureKit};

/// The radio's frame art: the Neutral parchment (a survival world holds survivors of every
/// race, and this kit carries no faction crest).
pub const RADIO_TEXTURE_KIT: TextureKit = TextureKit::Neutral;

/// Game minutes in a game day.
const MINUTES_PER_DAY: f64 = 1440.0;
/// A report stays up 3 s plus 1 s per 3.5 words, from 8 to 20 s (chosen here: a radio report
/// has no voice line to time it).
const READ_BASE_SECS: f32 = 3.0;
const READ_WORDS_PER_SEC: f32 = 3.5;
const READ_MIN_SECS: f32 = 8.0;
const READ_MAX_SECS: f32 = 20.0;
/// The report rounds the horde's size to tens, the moans' distance to tens of yards.
const ROUNDING: f32 = 10.0;

pub const HORDE_ENDED_TEXT: &str = "The radio goes quiet: the horde has dispersed.";

/// The radio report of `warning` as a talking head line: a horde gathering, or one that
/// set out before the report went out (a survivor entering its world meanwhile).
pub fn radio_line(warning: &HordeWarning) -> TalkingHeadLine {
    let size = (f32::from(warning.size) / ROUNDING).round() * ROUNDING;
    let (from, depart) = (&warning.from, world_time(warning.departs_at));
    let (route, to) = (&warning.route, &warning.to);
    let arrive = world_time(warning.arrives_at);
    let text = if warning.sent_at >= warning.departs_at {
        format!(
            "A horde of some {size} left {from} on day {depart}. It moves along {route}, \
             and reaches {to} on day {arrive}. Stay clear of its path."
        )
    } else {
        format!(
            "A horde of some {size} is gathering at {from}. It moves out on day {depart}, \
             along {route}, and reaches {to} on day {arrive}. Stay clear of its path."
        )
    };
    TalkingHeadLine {
        name: warning.speaker_name.clone(),
        duration: radio_read_secs(&text),
        text,
        display_id: warning.speaker_display_id,
        texture_kit: RADIO_TEXTURE_KIT,
    }
}

/// How long a radio report of `text` stays up: 3 s plus 1 s per 3.5 words, 8 to 20 s.
pub fn radio_read_secs(text: &str) -> f32 {
    let words = text.split_whitespace().count() as f32;
    (READ_BASE_SECS + words / READ_WORDS_PER_SEC).clamp(READ_MIN_SECS, READ_MAX_SECS)
}

/// A survival world's clock (game minutes since 00:00 of its day 1) as `day N at HH:MM`.
pub fn world_time(game_minutes: f64) -> String {
    let minutes = game_minutes.max(0.0).floor() as u64;
    let day = minutes / MINUTES_PER_DAY as u64 + 1;
    let minute_of_day = minutes % MINUTES_PER_DAY as u64;
    format!(
        "{day} at {:02}:{:02}",
        minute_of_day / 60,
        minute_of_day % 60
    )
}

/// The moans of a horde within earshot, as a raid boss emote.
/// Short enough for one `RaidWarningFrame` line.
pub fn nearby_emote(nearby: &HordeNearby) -> String {
    let yards = (nearby.distance / ROUNDING).round() * ROUNDING;
    format!(
        "A horde moans {yards} yards to the {}.",
        compass(nearby.bearing)
    )
}

/// The compass point of a WoW orientation (0 north, counter-clockwise).
pub fn compass(bearing: f32) -> &'static str {
    const POINTS: [&str; 8] = [
        "north",
        "north-west",
        "west",
        "south-west",
        "south",
        "south-east",
        "east",
        "north-east",
    ];
    let eighth = std::f32::consts::FRAC_PI_4;
    let index = (bearing.rem_euclid(std::f32::consts::TAU) / eighth).round() as usize;
    POINTS[index % POINTS.len()]
}
