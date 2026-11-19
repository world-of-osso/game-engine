//! Presentation only: follow authoritative ring targets without projecting the HUD each frame.

use game_engine_ui_model::survival_needs_hud::NeedRing;
use shared::protocol::SurvivalStatus;

// Retail SmoothStatusBar.lua and MathUtil.lua: a 0.25 lerp at 60 Hz, ending within 1e-5 of the range.
pub(crate) const SMOOTH_REMAINING: f64 = 1.0 - 0.25;
pub(crate) const SMOOTH_FRAMES_PER_MS: f64 = 60.0 / 1000.0;
pub(crate) const SMOOTH_EPSILON: f64 = 0.00001;
// 41 reference frames put even a full-range change below the epsilon.
const MAX_FILL_MS: f64 = 41.0 / SMOOTH_FRAMES_PER_MS;

// Retail's player power FeedbackFrame highlights large resource gains, not ordinary drift.
const GAIN_THRESHOLD: f32 = 0.10;
pub(crate) const GAIN_MS: f64 = 500.0;
pub(crate) const GAIN_ALPHA: f64 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FillSpan {
    pub(crate) from: f32,
    pub(crate) target: f32,
    pub(crate) started_ms: f64,
}

impl FillSpan {
    fn sample(self, now_ms: f64) -> f32 {
        let frames = (now_ms - self.started_ms) * SMOOTH_FRAMES_PER_MS;
        let remaining = SMOOTH_REMAINING.powf(frames);
        let error = f64::from(self.from - self.target) * remaining;
        if error.abs() < SMOOTH_EPSILON {
            return self.target;
        }
        self.target + error as f32
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RingMotion {
    pub(crate) fill: FillSpan,
    pub(crate) gain: Option<FillSpan>,
}

impl RingMotion {
    pub(crate) fn steady(fill: f32) -> Self {
        Self {
            fill: FillSpan {
                from: fill,
                target: fill,
                started_ms: 0.0,
            },
            gain: None,
        }
    }

    fn retarget(&mut self, ring: NeedRing, target: f32, now_ms: f64) {
        let previous_target = self.fill.target;
        if target == previous_target {
            return;
        }
        // Continue from the sampled fill. The old exponential tail carries through a
        // small drain update; there is no easing phase to restart.
        self.fill = FillSpan {
            from: self.fill.sample(now_ms),
            target,
            started_ms: now_ms,
        };
        let resource = matches!(ring, NeedRing::Hunger | NeedRing::Thirst);
        if resource && target - previous_target > GAIN_THRESHOLD {
            self.gain = Some(FillSpan {
                from: previous_target,
                target,
                started_ms: now_ms,
            });
        }
    }

    /// Retire spans once, so the shared shader clock's next revolution cannot replay them.
    fn retire(&mut self, now_ms: f64) -> bool {
        let before = *self;
        if self.fill.from != self.fill.target && now_ms - self.fill.started_ms >= MAX_FILL_MS {
            self.fill = Self::steady(self.fill.target).fill;
        }
        if self
            .gain
            .is_some_and(|gain| now_ms - gain.started_ms >= GAIN_MS)
        {
            self.gain = None;
        }
        *self != before
    }
}

#[derive(Default)]
pub(crate) struct NeedsMotion {
    rings: Option<[RingMotion; NeedRing::ALL.len()]>,
}

impl NeedsMotion {
    pub(crate) fn retarget(&mut self, status: Option<&SurvivalStatus>, now_ms: f64) {
        let Some(status) = status else {
            self.rings = None;
            return;
        };
        let target =
            |ring: NeedRing| ring.fill(status.hunger, status.thirst, status.body_temperature_c);
        match &mut self.rings {
            Some(rings) => {
                for (motion, ring) in rings.iter_mut().zip(NeedRing::ALL) {
                    motion.retarget(ring, target(ring), now_ms);
                }
            }
            None => self.rings = Some(NeedRing::ALL.map(|ring| RingMotion::steady(target(ring)))),
        }
    }

    pub(crate) fn rings(&self) -> [RingMotion; NeedRing::ALL.len()] {
        self.rings
            .unwrap_or([RingMotion::steady(0.0); NeedRing::ALL.len()])
    }

    pub(crate) fn active(&self) -> bool {
        self.rings.is_some_and(|rings| {
            rings
                .iter()
                .any(|ring| ring.fill.from != ring.fill.target || ring.gain.is_some())
        })
    }

    pub(crate) fn retire(&mut self, now_ms: f64) -> bool {
        let mut changed = false;
        if let Some(rings) = &mut self.rings {
            for ring in rings {
                changed |= ring.retire(now_ms);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sip_matches_the_retail_steps_and_settles_at_its_derived_duration() {
        let mut ring = RingMotion::steady(0.5);
        ring.retarget(NeedRing::Thirst, 0.625, 1000.0);
        let sample_at = |frame: f64| ring.fill.sample(1000.0 + frame * 1000.0 / 60.0);
        assert_eq!(sample_at(0.0), 0.5);
        assert_eq!(sample_at(1.0), 0.53125);
        assert_eq!(sample_at(2.0), 0.5546875);
        assert!(sample_at(32.0) < 0.625);
        assert_eq!(sample_at(33.0), 0.625); // 550 ms at 60 Hz
        assert!(ring.gain.is_some());
        assert!(!ring.retire(1499.0));
        assert!(ring.retire(1500.0));
        assert_eq!(ring.gain, None);
        assert!(ring.retire(1700.0));
        assert!(!ring.retire(3_601_001.0));
    }

    #[test]
    fn drain_continues_from_the_visible_fill_without_restarting_gain_feedback() {
        let mut ring = RingMotion::steady(0.5);
        ring.retarget(NeedRing::Hunger, 0.75, 0.0);
        let original_gain = ring.gain;
        let halfway = ring.fill.sample(100.0);
        ring.retarget(NeedRing::Hunger, 0.749, 100.0);
        assert_eq!(ring.fill.sample(100.0), halfway);
        let visible = ring.fill.sample(100.0 + 1000.0 / 60.0);
        assert!((visible - (halfway + 0.25 * (0.749 - halfway))).abs() < 1e-6);
        let before_duplicate = ring;
        ring.retarget(NeedRing::Hunger, 0.749, 200.0);
        assert_eq!(ring, before_duplicate);
        assert_eq!(ring.gain, original_gain);
        assert!(ring.retire(500.0));
        // Later small drain steps also ease down, without any glow.
        ring.retarget(NeedRing::Hunger, 0.748, 1000.0);
        let after = ring.fill.sample(1016.0);
        assert!(after < 0.749 && after > 0.748);
        assert_eq!(ring.gain, None);
    }

    #[test]
    fn a_channel_tracks_each_server_fill_and_stops_at_the_last_target() {
        let mut ring = RingMotion::steady(0.5);
        ring.retarget(NeedRing::Hunger, 0.52, 500.0);
        let before_second_tick = ring.fill.sample(1000.0);
        assert!(before_second_tick > 0.5);
        ring.retarget(NeedRing::Hunger, 0.54, 1000.0);
        assert_eq!(ring.fill.sample(1000.0), before_second_tick);
        let during_second_tick = ring.fill.sample(1050.0);
        assert!(during_second_tick > before_second_tick && during_second_tick < 0.54);
        assert_eq!(ring.gain, None, "small channel steps do not flash");
        // No new target after an interrupt: the ring settles at the consumed portion.
        assert!(ring.retire(1800.0));
        assert_eq!(ring.fill.sample(2500.0), 0.54);
    }

    #[test]
    fn warmth_changes_in_both_directions_without_a_resource_gain_flash() {
        let mut ring = RingMotion::steady(0.2);
        ring.retarget(NeedRing::Warmth, 0.8, 0.0);
        let visible = ring.fill.sample(90.0);
        assert!(visible > 0.2 && visible < 0.8);
        ring.retarget(NeedRing::Warmth, 0.1, 90.0);
        assert!((ring.fill.sample(90.0) - visible).abs() < 1e-6);
        assert!(ring.fill.sample(106.0) < visible);
        assert_eq!(ring.gain, None);
    }
}
