//! World events of a survival world (game-server docs/specs/survival-mode.md section 10
//! "World events", section 19): the radio forecast before an event and a radio arrival
//! play in the TalkingHead frame, spoken by their speaker; a raid warning arrival is a
//! `RaidWarningFrame` line and a chat line; an event's end is a system line; a lightning
//! strike on the survivor is a raid warning; the needs HUD's warmth tooltip says whether
//! the survivor is sheltered. The server writes every line, so a new kind needs no client
//! change.

use shared::protocol::{
    SurvivalEventNotice, SurvivalShelter, SurvivalWorldEvent, WorldEventForecast, WorldEventNews,
};

use crate::survival_horde::{RADIO_TEXTURE_KIT, radio_read_secs};
use crate::talking_head::TalkingHeadLine;

/// `GREEN_FONT_COLOR`, `RED_FONT_COLOR` and `HIGHLIGHT_FONT_COLOR` as FontString colour
/// codes.
const GREEN_CODE: &str = "|cff20ff20";
const RED_CODE: &str = "|cffff2020";
const HIGHLIGHT_CODE: &str = "|cffffffff";

pub const STRUCK_BY_LIGHTNING_TEXT: &str = "You are struck by lightning!";

/// A radio report as a talking head line, on the radio's Neutral parchment like a horde
/// report and up as long.
pub fn radio_report(text: &str, speaker_name: &str, speaker_display_id: u32) -> TalkingHeadLine {
    TalkingHeadLine {
        name: speaker_name.to_string(),
        text: text.to_string(),
        display_id: speaker_display_id,
        duration: radio_read_secs(text),
        texture_kit: RADIO_TEXTURE_KIT,
    }
}

/// The radio forecast of an event.
pub fn forecast_line(forecast: &WorldEventForecast) -> TalkingHeadLine {
    radio_report(
        &forecast.text,
        &forecast.speaker_name,
        forecast.speaker_display_id,
    )
}

/// What the client shows of the events under way when it learns them.
#[derive(Clone, Debug, PartialEq)]
pub enum EventShow {
    RaidWarning(String),
    Radio(TalkingHeadLine),
    SystemLine(String),
}

/// The same event: its kind and start.
fn same_event(a: &SurvivalWorldEvent, b: &SurvivalWorldEvent) -> bool {
    a.kind == b.kind && a.starts_at == b.starts_at
}

/// A report from an event under way, shown as the radio or raid warning the server sent.
pub fn report(news: &WorldEventNews) -> EventShow {
    match &news.notice {
        SurvivalEventNotice::RaidWarning { text } => EventShow::RaidWarning(text.clone()),
        SurvivalEventNotice::Radio {
            text,
            speaker_name,
            speaker_display_id,
        } => EventShow::Radio(radio_report(text, speaker_name, *speaker_display_id)),
    }
}

/// What to show when the events under way change from `before` to `now`: each new
/// event's arrival notice, each gone event's end line, in that order.
pub fn changes(before: &[SurvivalWorldEvent], now: &[SurvivalWorldEvent]) -> Vec<EventShow> {
    let arrivals = now
        .iter()
        .filter(|event| !before.iter().any(|known| same_event(known, event)))
        .map(|event| match &event.arrival {
            shared::protocol::SurvivalEventNotice::RaidWarning { text } => {
                EventShow::RaidWarning(text.clone())
            }
            shared::protocol::SurvivalEventNotice::Radio {
                text,
                speaker_name,
                speaker_display_id,
            } => EventShow::Radio(radio_report(text, speaker_name, *speaker_display_id)),
        });
    let ends = before
        .iter()
        .filter(|event| !now.iter().any(|still| same_event(still, event)))
        .filter_map(|event| event.end_text.clone())
        .map(EventShow::SystemLine);
    arrivals.chain(ends).collect()
}

/// The warmth tooltip's shelter line: `Sheltered` in green with what shelters the
/// survivor, or `Exposed`, in red with the event that reaches it.
pub fn shelter_line(shelter: &SurvivalShelter) -> String {
    if let Some(name) = &shelter.exposed_to {
        return format!("{RED_CODE}Exposed to the {name}|r");
    }
    let places: Vec<&str> = [
        (shelter.indoors, "indoors"),
        (shelter.under_roof, "under a roof"),
        (shelter.near_heat, "by a fire"),
    ]
    .into_iter()
    .filter_map(|(holds, place)| holds.then_some(place))
    .collect();
    if places.is_empty() {
        format!("{HIGHLIGHT_CODE}Exposed|r")
    } else {
        format!("{GREEN_CODE}Sheltered: {}|r", places.join(", "))
    }
}
