//! Contacts on the selected locomotion track only; neither the outgoing blend nor IK markers emit sound.
use std::sync::Arc;

use game_engine_core::{footstep_data::movement_from_anim, m2};
use godot::obj::InstanceId;

use super::AnimationState;

#[cfg(test)]
#[path = "footfall_tests.rs"]
mod tests;

pub(crate) fn tracks(model: &m2::Model) -> Vec<Arc<[u32]>> {
    let mut tracks = vec![Vec::new(); model.sequences.len()];
    for event in model
        .events
        .iter()
        .filter(|event| event.identifier == *b"$FSD")
    {
        for (track, times) in tracks.iter_mut().zip(&event.timestamps) {
            track.extend(times);
        }
    }
    tracks
        .into_iter()
        .map(|mut track| {
            track.sort_unstable();
            Arc::from(track)
        })
        .collect()
}

pub(crate) struct FootfallClock {
    model: InstanceId,
    sequence: usize,
    time: f64,
    enabled: bool,
    contacts: Arc<[u32]>,
}

impl FootfallClock {
    pub(super) fn sample(animation: &AnimationState, model: InstanceId) -> Self {
        Self {
            model,
            sequence: animation.current,
            time: animation.time_ms,
            enabled: movement_from_anim(animation.source_id).is_some(),
            contacts: animation
                .footfall_tracks
                .get(animation.current)
                .cloned()
                .unwrap_or_default(),
        }
    }

    pub(crate) fn steps_since(&self, previous: Option<&Self>) -> usize {
        if !self.enabled {
            return 0;
        }
        let at = self
            .contacts
            .partition_point(|&contact| f64::from(contact) <= self.time);
        let Some(previous) = previous.filter(|prev| prev.model == self.model) else {
            // A rebuilt model may inherit the old pose clock. Do not replay old contacts.
            return 0;
        };
        if !previous.enabled || previous.sequence != self.sequence {
            return at;
        }
        let last = self
            .contacts
            .partition_point(|&contact| f64::from(contact) <= previous.time);
        if self.time >= previous.time {
            at - last
        } else {
            self.contacts.len() - last + at
        }
    }
}
