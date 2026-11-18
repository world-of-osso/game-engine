//! Survival needs HUD state (game-server `docs/specs/survival-mode.md` section 19 "Needs
//! HUD"): the server's `SurvivalStatus` and the group's `SurvivalPartyNeeds`, and what the
//! HUD shows of them — ring fills, labels, breakdown tooltips, the screen edge. The frame
//! itself is `game-engine-ui-survival`.

use shared::protocol::{
    SurvivalConditionState, SurvivalContribution, SurvivalContributor, SurvivalPartyNeeds,
    SurvivalRate, SurvivalShelter, SurvivalStatus,
};

use crate::survival_world_events::shelter_line;

/// Element sizes at UI scale 1 (spec 19, TUNABLE).
pub const RING_PX: f32 = 64.0;
pub const HEART_PX: f32 = 48.0;
pub const WATERSKIN_PX: f32 = 48.0;
pub const COMFORT_PX: f32 = 44.0;

/// The warmth ring is empty at 34 °C and full at 37 °C (spec 19, TUNABLE).
pub const WARMTH_EMPTY_C: f32 = 34.0;
pub const WARMTH_FULL_C: f32 = 37.0;
/// Body temperature thresholds (spec 5): Cold, Hypothermia, Hot, Heatstroke.
pub const COLD_C: f32 = 36.0;
pub const HYPOTHERMIA_C: f32 = 35.0;
pub const HOT_C: f32 = 38.5;
pub const HEATSTROKE_C: f32 = 39.5;
/// Blur radius and blend while Thirsty or Parched (spec 5, client presentation).
pub const THIRST_BLUR_RADIUS_PX: f32 = 4.0;
pub const THIRST_BLUR_AMOUNT: f32 = 0.75;
/// Body water shown per Thirst point: 2000 ml at 0 Thirst (spec 19, TUNABLE display
/// factor).
pub const ML_PER_THIRST: f32 = 20.0;

/// The rings, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NeedRing {
    Hunger,
    Thirst,
    Warmth,
}

impl NeedRing {
    pub const ALL: [Self; 3] = [Self::Hunger, Self::Thirst, Self::Warmth];

    pub fn title(self) -> &'static str {
        match self {
            Self::Hunger => "Hunger",
            Self::Thirst => "Thirst",
            Self::Warmth => "Warmth",
        }
    }

    /// The fill colour (spec 19: hunger tan, thirst blue, warmth orange), RGB.
    pub fn color(self) -> [f32; 3] {
        match self {
            Self::Hunger => [0.82, 0.66, 0.43],
            Self::Thirst => [0.36, 0.66, 0.95],
            Self::Warmth => [0.96, 0.52, 0.18],
        }
    }

    /// The fill of a survivor at `hunger`, `thirst` and `body_c`, 0..1.
    pub fn fill(self, hunger: f32, thirst: f32, body_c: f32) -> f32 {
        let fill = match self {
            Self::Hunger => (100.0 - hunger) / 100.0,
            Self::Thirst => (100.0 - thirst) / 100.0,
            Self::Warmth => (body_c - WARMTH_EMPTY_C) / (WARMTH_FULL_C - WARMTH_EMPTY_C),
        };
        fill.clamp(0.0, 1.0)
    }
}

/// A timed comfort (candidate C3, not in the design yet: nothing adds one).
#[derive(Clone, Debug, PartialEq)]
pub struct SurvivalComfort {
    pub name: String,
    pub icon_fdid: u32,
    pub effect: String,
    pub remaining_secs: f32,
    pub duration_secs: f32,
}

/// What the needs HUD shows; no status hides it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalNeedsHud {
    pub status: Option<SurvivalStatus>,
    pub indoors: bool,
    pub comforts: Vec<SurvivalComfort>,
    /// What shelters the survivor (`SurvivalShelter`), for the warmth tooltip.
    pub shelter: Option<SurvivalShelter>,
}

/// The change-driven screen effects for the current survival status and client setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurvivalScreenEffects {
    pub thirst_blur: bool,
    pub edge: ScreenEdge,
}

impl SurvivalScreenEffects {
    pub fn visible(self) -> bool {
        self.thirst_blur || self.edge != ScreenEdge::None
    }
}

/// One ring as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct RingView {
    pub fill: f32,
    pub label: String,
    /// Label colour, RGBA.
    pub label_color: [f32; 4],
    pub tooltip_title: String,
    pub tooltip_text: String,
}

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
/// `RED_FONT_COLOR` (1, 0.125, 0.125).
const RED: [f32; 4] = [1.0, 0.125, 0.125, 1.0];

pub fn state_name(state: SurvivalConditionState) -> &'static str {
    use SurvivalConditionState::*;
    match state {
        Hungry => "Hungry",
        Starving => "Starving",
        Thirsty => "Thirsty",
        Parched => "Parched",
        Tired => "Tired",
        Exhausted => "Exhausted",
        Cold => "Cold",
        Hypothermia => "Hypothermia",
        Hot => "Hot",
        Heatstroke => "Heatstroke",
    }
}

pub fn contributor_name(contributor: SurvivalContributor) -> &'static str {
    use SurvivalContributor::*;
    match contributor {
        Awake => "Awake",
        Asleep => "Asleep",
        AsleepInBed => "Asleep in bed",
        Season => "Summer heat",
        Sprinting => "Sprinting",
        BodyHeat => "Body heat",
        AirTemperature => "Air temperature",
        Wind => "Wind",
        Clothing => "Clothing",
        Wetness => "Wetness",
        Fire => "Fire",
        Shelter => "Shelter",
        Talents => "Talents",
        Blizzard => "Blizzard",
        HeatWave => "Heat wave",
    }
}

fn ring_state(ring: NeedRing, states: &[SurvivalConditionState]) -> Option<&'static str> {
    use SurvivalConditionState::*;
    states
        .iter()
        .find(|state| match ring {
            NeedRing::Hunger => matches!(state, Hungry | Starving),
            NeedRing::Thirst => matches!(state, Thirsty | Parched),
            NeedRing::Warmth => matches!(state, Cold | Hypothermia | Hot | Heatstroke),
        })
        .map(|&state| state_name(state))
}

fn contribution_lines(contributors: &[SurvivalContribution], unit: &str) -> Vec<String> {
    contributors
        .iter()
        .map(|share| {
            format!(
                "{}: {:+.1}{unit}",
                contributor_name(share.contributor),
                share.amount
            )
        })
        .collect()
}

fn rate_lines(rate: &SurvivalRate) -> Vec<String> {
    let mut lines = vec![format!("{:+.1} per game hour", rate.per_game_hour)];
    lines.extend(contribution_lines(&rate.contributors, ""));
    lines
}

/// Body water in ml (spec 19 thirst label).
pub fn body_water_ml(thirst: f32) -> u32 {
    ((100.0 - thirst) * ML_PER_THIRST).round().max(0.0) as u32
}

impl SurvivalNeedsHud {
    pub fn visible(&self) -> bool {
        self.status.is_some()
    }

    pub fn ring(&self, ring: NeedRing) -> Option<RingView> {
        let status = self.status.as_ref()?;
        let fill = ring.fill(status.hunger, status.thirst, status.body_temperature_c);
        let state = ring_state(ring, &status.states);
        let mut text = Vec::new();
        let (label, label_color, value) = match ring {
            NeedRing::Hunger => {
                // Satiety until body weight (candidate C1) is in the design.
                let satiety = (100.0 - status.hunger).round();
                (
                    format!("{satiety:.0}%"),
                    WHITE,
                    format!("Satiety {satiety:.0}%"),
                )
            }
            NeedRing::Thirst => {
                let ml = body_water_ml(status.thirst);
                (format!("{ml}"), WHITE, format!("Body water {ml} ml"))
            }
            NeedRing::Warmth => {
                let body = status.body_temperature_c;
                let color = if body > HOT_C { RED } else { WHITE };
                (format!("{body:.1}°"), color, format!("Body {body:.1} °C"))
            }
        };
        text.push(match state {
            Some(state) => format!("{value} ({state})"),
            None => value,
        });
        if ring == NeedRing::Warmth && self.indoors {
            text.push("Indoors".into());
        }
        match ring {
            NeedRing::Hunger => text.extend(rate_lines(&status.hunger_rate)),
            NeedRing::Thirst => text.extend(rate_lines(&status.thirst_rate)),
            NeedRing::Warmth => {
                if let Some(shelter) = &self.shelter {
                    text.push(shelter_line(shelter));
                }
                let warmth = &status.warmth;
                // FRIZQT__.TTF has no arrow glyphs (U+2190-2193): the trend is a word.
                let trend = if warmth.per_game_hour > 0.0 {
                    "rising"
                } else if warmth.per_game_hour < 0.0 {
                    "falling"
                } else {
                    "steady"
                };
                text.push(format!(
                    "Feels like {:.1} °C, {trend} {:.1} °C per game hour",
                    warmth.felt_temperature_c,
                    warmth.per_game_hour.abs()
                ));
                text.extend(contribution_lines(&warmth.contributors, " °C"));
                if warmth.fever_c > 0.0 {
                    text.push(format!("Fever: {:+.1} °C", warmth.fever_c));
                }
                text.push(format!(
                    "Body moves toward {:.1} °C",
                    warmth.target_body_temperature_c
                ));
            }
        }
        Some(RingView {
            fill,
            label,
            label_color,
            tooltip_title: ring.title().into(),
            tooltip_text: text.join("\n"),
        })
    }

    /// The heart rate shown and beaten, bpm.
    pub fn heart_bpm(&self) -> Option<u32> {
        self.status
            .as_ref()
            .map(|status| status.heart_rate_bpm.round().max(0.0) as u32)
    }

    /// The waterskin's fill, 0..1, and whether it is shown desaturated (empty or none).
    pub fn waterskin(&self) -> (f32, bool) {
        match self.status.as_ref().and_then(|status| status.waterskin) {
            Some(skin) if skin.capacity_ml > 0 => {
                let fill = skin.ml as f32 / skin.capacity_ml as f32;
                (fill.clamp(0.0, 1.0), skin.ml == 0)
            }
            _ => (0.0, true),
        }
    }

    pub fn waterskin_tooltip(&self) -> (String, String) {
        let Some(status) = &self.status else {
            return ("Waterskin".into(), String::new());
        };
        let Some(skin) = status.waterskin else {
            return ("Waterskin".into(), "No waterskin in your bags".into());
        };
        let water = if skin.boiled { "boiled" } else { "unboiled" };
        let action = if status.at_open_water {
            "Click to fill it here"
        } else {
            "Click to drink 250 ml"
        };
        let mut tooltip = format!("{} / {} ml, {water}\n{action}", skin.ml, skin.capacity_ml);
        if skin.ml > 0 && !skin.boiled {
            tooltip.push('\n');
            tooltip.push_str(shared::protocol::CampCraftingText::BoilHint.approved());
        }
        ("Waterskin".into(), tooltip)
    }

    pub fn screen_edge(&self) -> ScreenEdge {
        let Some(status) = &self.status else {
            return ScreenEdge::None;
        };
        let body = status.body_temperature_c;
        if body < HYPOTHERMIA_C {
            ScreenEdge::Frost { severe: true }
        } else if body < COLD_C {
            ScreenEdge::Frost { severe: false }
        } else if body > HEATSTROKE_C {
            ScreenEdge::Warm { severe: true }
        } else if body > HOT_C {
            ScreenEdge::Warm { severe: false }
        } else {
            ScreenEdge::None
        }
    }

    pub fn thirst_blur(&self) -> bool {
        self.status.as_ref().is_some_and(|status| {
            status.states.iter().any(|state| {
                matches!(
                    *state,
                    SurvivalConditionState::Thirsty | SurvivalConditionState::Parched
                )
            })
        })
    }

    pub fn screen_effects(&self, edge_enabled: bool) -> SurvivalScreenEffects {
        let edge = if edge_enabled {
            self.screen_edge()
        } else {
            ScreenEdge::None
        };
        SurvivalScreenEffects {
            thirst_blur: self.thirst_blur(),
            edge,
        }
    }
}

/// The screen-edge tint (spec 19 "Screen edge").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenEdge {
    None,
    Frost { severe: bool },
    Warm { severe: bool },
}

impl ScreenEdge {
    /// Tint RGB and edge strength 0..1.
    pub fn tint(self) -> Option<([f32; 3], f32)> {
        match self {
            Self::None => None,
            Self::Frost { severe } => Some(([0.62, 0.84, 1.0], if severe { 0.85 } else { 0.5 })),
            Self::Warm { severe } => Some(([1.0, 0.45, 0.12], if severe { 0.8 } else { 0.45 })),
        }
    }
}

/// A comfort's countdown label: whole minutes, seconds under one minute.
pub fn comfort_label(remaining_secs: f32) -> String {
    let secs = remaining_secs.max(0.0).ceil() as u32;
    if secs >= 60 {
        format!("{}m", secs / 60)
    } else {
        format!("{secs}s")
    }
}

/// The group members' ring fills by character (spec 19 "Party").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalPartyRings {
    pub members: Vec<(u64, [f32; 3])>,
}

impl SurvivalPartyRings {
    pub fn from_needs(needs: &SurvivalPartyNeeds) -> Self {
        Self {
            members: needs
                .members
                .iter()
                .map(|member| {
                    let fills = NeedRing::ALL.map(|ring| {
                        ring.fill(member.hunger, member.thirst, member.body_temperature_c)
                    });
                    (member.character_id, fills)
                })
                .collect(),
        }
    }

    pub fn fills(&self, character_id: u64) -> Option<[f32; 3]> {
        self.members
            .iter()
            .find(|(id, _)| *id == character_id)
            .map(|(_, fills)| *fills)
    }
}

#[cfg(test)]
#[path = "survival_needs_hud_tests.rs"]
mod tests;
