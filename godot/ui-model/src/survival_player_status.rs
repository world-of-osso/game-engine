//! §19: secondary Survival readouts from the owner-only condition and last-noise messages.

use shared::protocol::{SurvivalNoise, SurvivalStatus};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurvivalPlayerStatus {
    fatigue: u8,
    wetness: u8,
    noise_yd: Option<u16>,
}

impl SurvivalPlayerStatus {
    pub fn from_status(status: &SurvivalStatus, noise: Option<SurvivalNoise>) -> Self {
        Self {
            fatigue: status.fatigue.round() as u8,
            wetness: status.wetness.round() as u8,
            noise_yd: noise.map(|noise| noise.radius.round() as u16),
        }
    }

    pub fn stamina_label(self) -> &'static str {
        approved("stamina")
    }

    pub fn readouts(self) -> [String; 3] {
        let noise = match self.noise_yd {
            Some(yards) => approved("noise").replace("{distance}", &yards.to_string()),
            None => approved("no_noise").into(),
        };
        [
            approved("fatigue").replace("{percent}", &self.fatigue.to_string()),
            approved("wetness").replace("{percent}", &self.wetness.to_string()),
            noise,
        ]
    }
}

fn approved(id: &str) -> &'static str {
    for row in include_str!("survival_player_status_strings.tsv").lines() {
        let mut fields = row.split('\t');
        if fields.next() != Some(id) {
            continue;
        }
        let text = fields.nth(2).expect("Survival player-frame line has text");
        assert_eq!(fields.next(), Some("approved"), "player-frame line {id}");
        return text;
    }
    panic!("missing Survival player-frame line {id}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::SurvivalNoiseSource;

    #[test]
    fn player_status_formats_server_values_and_uses_only_approved_lines() {
        let status = SurvivalStatus {
            fatigue: 17.4,
            wetness: 31.7,
            ..Default::default()
        };
        let quiet = SurvivalPlayerStatus::from_status(&status, None);
        assert_eq!(quiet.stamina_label(), "Stamina");
        assert_eq!(quiet.readouts(), ["Fatigue 17%", "Wetness 32%", "Quiet"]);
        let noise = SurvivalNoise {
            radius: 15.0,
            source: SurvivalNoiseSource::Shot,
        };
        assert_eq!(
            SurvivalPlayerStatus::from_status(&status, Some(noise)).readouts()[2],
            "Noise 15 yd"
        );
    }
}
