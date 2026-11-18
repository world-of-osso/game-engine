//! Timing for the survival entry banner. Retail `Mainline/ZoneText.lua:2-4`.

const FADE_IN: f32 = 0.5;
const HOLD: f32 = 1.0;
const FADE_OUT: f32 = 2.0;

#[derive(Default)]
pub struct ZoneTextFade {
    elapsed: f32,
}

impl ZoneTextFade {
    /// Advance by visible world time. `None` means the banner has expired.
    pub fn advance(&mut self, seconds: f32) -> Option<f32> {
        self.elapsed += seconds;
        let remaining = FADE_IN + HOLD + FADE_OUT - self.elapsed;
        if remaining <= 0.0 {
            return None;
        }
        Some((self.elapsed / FADE_IN).min(remaining / FADE_OUT).min(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::ZoneTextFade;

    #[test]
    fn zone_text_fades_in_holds_and_fades_out_at_retail_times() {
        let mut fade = ZoneTextFade::default();
        assert_eq!(fade.advance(0.0), Some(0.0));
        assert_eq!(fade.advance(0.25), Some(0.5));
        assert_eq!(fade.advance(0.25), Some(1.0));
        assert_eq!(fade.advance(1.0), Some(1.0));
        assert_eq!(fade.advance(1.0), Some(0.5));
        assert_eq!(fade.advance(1.0), None);
    }
}
