//! Minimap equipment and connection summary, refreshed by the native host at 1 Hz.

use std::time::{Duration, Instant};

use crate::bag_data::InventoryState;

pub const INFO_BAR_REFRESH_INTERVAL: Duration = Duration::from_secs(1);

const LABEL_COLOR: [u8; 3] = [0xb0, 0xa8, 0x9f];
const NEUTRAL_COLOR: [u8; 3] = [0x91, 0x8b, 0x85];
const SEPARATOR: &str = " | ";
const EQUIPMENT_BLUE: [u8; 3] = [0x56, 0xa8, 0xff];
const WARNING_YELLOW: [u8; 3] = [0xff, 0xc8, 0x55];
const CRITICAL_RED: [u8; 3] = [0xf0, 0x5d, 0x61];
const BAGS_PINK: [u8; 3] = [0xf0, 0x66, 0x9b];
const HEALTHY_GREEN: [u8; 3] = [0x73, 0xd6, 0x8b];
const DURABILITY_BLUE_PERCENT: u8 = 80;
const DURABILITY_WARNING_PERCENT: u8 = 30;
const FPS_HEALTHY: u32 = 60;
const FPS_WARNING: u32 = 30;
const RTT_HEALTHY_MS: u32 = 100;
const RTT_WARNING_MS: u32 = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MinimapInfoBarLabels {
    pub equipment: String,
    pub bags: String,
    fps_prefix: String,
    fps_suffix: String,
    pub milliseconds: String,
}

impl MinimapInfoBarLabels {
    pub fn localized() -> Self {
        let fps_format = crate::global_strings::require("SETTINGS_FMT_FPS");
        let (fps_prefix, fps_suffix) = fps_format
            .split_once("%d")
            .unwrap_or_else(|| panic!("SETTINGS_FMT_FPS has no %d placeholder"));

        Self {
            // The HUD edit-mode name leaves no space for the explicit RTT label.
            equipment: crate::global_strings::require("DURABILITY").into(),
            bags: crate::global_strings::require("HUD_EDIT_MODE_BAGS_LABEL").into(),
            fps_prefix: fps_prefix.into(),
            fps_suffix: fps_suffix.into(),
            milliseconds: crate::global_strings::require("MILLISECONDS_ABBR").into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MinimapInfoBarState {
    pub text: String,
    pub equipment_percent: Option<u8>,
    pub free_bag_slots: usize,
    pub fps: Option<u32>,
    pub latency_ms: Option<u32>,
}

impl MinimapInfoBarState {
    pub fn from_sources(
        inventory: &InventoryState,
        fps: f64,
        round_trip_time: Option<Duration>,
        labels: &MinimapInfoBarLabels,
    ) -> Self {
        let equipment_percent = lowest_equipped_durability(inventory);
        let free_bag_slots = inventory.total_free_slots();
        let fps = measured_fps(fps);
        let latency_ms = measured_latency_ms(round_trip_time);
        let text = format_info_bar(labels, equipment_percent, free_bag_slots, fps, latency_ms);

        Self {
            text,
            equipment_percent,
            free_bag_slots,
            fps,
            latency_ms,
        }
    }
}

pub fn refresh_due(last_sample: Option<Instant>, now: Instant) -> bool {
    last_sample.is_none_or(|last| now.saturating_duration_since(last) >= INFO_BAR_REFRESH_INTERVAL)
}

fn lowest_equipped_durability(inventory: &InventoryState) -> Option<u8> {
    inventory
        .equipment
        .values()
        .filter_map(|item| item.durability.as_ref())
        .filter(|durability| durability.max > 0)
        .map(|durability| {
            (u64::from(durability.current) * 100 / u64::from(durability.max)).min(100) as u8
        })
        .min()
}

fn measured_fps(fps: f64) -> Option<u32> {
    (fps.is_finite() && fps > 0.0).then(|| fps.round().min(f64::from(u32::MAX)) as u32)
}

fn measured_latency_ms(round_trip_time: Option<Duration>) -> Option<u32> {
    round_trip_time
        .filter(|duration| !duration.is_zero())
        .map(|duration| duration.as_millis().min(u128::from(u32::MAX)) as u32)
}

fn format_info_bar(
    labels: &MinimapInfoBarLabels,
    equipment_percent: Option<u8>,
    free_bag_slots: usize,
    fps: Option<u32>,
    latency_ms: Option<u32>,
) -> String {
    let equipment_value =
        equipment_percent.map_or_else(|| "--%".to_owned(), |percent| format!("{percent}%"));
    let equipment_color = equipment_percent.map_or(NEUTRAL_COLOR, durability_color);
    let equipment = format!(
        "{} {}",
        colored(&labels.equipment, LABEL_COLOR),
        colored(&equipment_value, equipment_color),
    );

    let bags_color = if free_bag_slots == 0 {
        CRITICAL_RED
    } else {
        BAGS_PINK
    };
    let bags = format!(
        "{} {}",
        colored(&labels.bags, LABEL_COLOR),
        colored(&free_bag_slots.to_string(), bags_color),
    );

    let fps_value = fps.map_or_else(|| "--".to_owned(), |value| value.to_string());
    let fps_color = fps.map_or(NEUTRAL_COLOR, fps_color);
    let fps = format!(
        "{}{}{}",
        colored(&labels.fps_prefix, LABEL_COLOR),
        colored(&fps_value, fps_color),
        colored(&labels.fps_suffix, LABEL_COLOR),
    );

    let latency_value = latency_ms.map_or_else(|| "--".to_owned(), |value| value.to_string());
    let latency_color = latency_ms.map_or(NEUTRAL_COLOR, latency_color);
    let latency = format!(
        "{} {}",
        colored(&latency_value, latency_color),
        colored(&labels.milliseconds, LABEL_COLOR),
    );

    let rtt = colored("RTT", LABEL_COLOR);
    format!("{equipment}{SEPARATOR}{bags}{SEPARATOR}{fps}{SEPARATOR}{rtt} {latency}")
}

fn durability_color(percent: u8) -> [u8; 3] {
    match percent {
        DURABILITY_BLUE_PERCENT..=100 => EQUIPMENT_BLUE,
        DURABILITY_WARNING_PERCENT.. => WARNING_YELLOW,
        _ => CRITICAL_RED,
    }
}

fn fps_color(fps: u32) -> [u8; 3] {
    match fps {
        FPS_HEALTHY.. => HEALTHY_GREEN,
        FPS_WARNING.. => WARNING_YELLOW,
        _ => CRITICAL_RED,
    }
}

fn latency_color(milliseconds: u32) -> [u8; 3] {
    if milliseconds <= RTT_HEALTHY_MS {
        HEALTHY_GREEN
    } else if milliseconds <= RTT_WARNING_MS {
        WARNING_YELLOW
    } else {
        CRITICAL_RED
    }
}

fn colored(text: &str, [red, green, blue]: [u8; 3]) -> String {
    format!("|cFF{red:02X}{green:02X}{blue:02X}{text}|r")
}
