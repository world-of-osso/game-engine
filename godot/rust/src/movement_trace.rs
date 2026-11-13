//! Opt-in bounded per-frame player movement diagnostics.

use std::collections::VecDeque;

use crate::foot_ik::FootSnapshot;
use glam::Quat;
use serde::Serialize;

const TRACE_CAPACITY: usize = 2048;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Support {
    pub height: f32,
    pub source: &'static str,
    pub wmo_placement: Option<u32>,
    pub wmo_group: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct BoneAngularDeviation {
    pub bone_index: usize,
    pub bone_name: String,
    pub degrees: Option<f32>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct PoseDiagnostics {
    /// Animation ID selected by locomotion or the active action.
    pub animation_id: u16,
    /// ID of the M2 sequence currently sampled after replacement resolution.
    pub sequence_id: u16,
    pub sequence_index: usize,
    pub animation_sampling: bool,
    pub animation_pose_varies: bool,
    pub animation_pose_stale: bool,
    pub animation_pose_written_this_frame: bool,
    pub animation_pose_write_count: u64,
    pub bone_deviations: Vec<BoneAngularDeviation>,
    pub max_deviation_bone: Option<String>,
    pub max_deviation_degrees: Option<f32>,
    pub foot_ik: FootSnapshot,
}

#[derive(Debug)]
pub(crate) enum PoseDiagnosticOutcome {
    Available(PoseDiagnostics),
    Missing(&'static str),
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Frame {
    pub sequence: u64,
    pub timestamp_ms: u128,
    pub before: [f32; 3],
    pub after: [f32; 3],
    pub input_direction: [f32; 3],
    pub input_speed: f32,
    pub unmodified_speed: f32,
    pub speed_modifier: f32,
    pub server_speed: Option<f32>,
    pub reported_speed: f32,
    pub input_vertical: f32,
    pub input_jump: bool,
    pub input_yaw: f32,
    pub delta_seconds: f32,
    pub ground_rejection: Option<&'static str>,
    pub support_before: Option<Support>,
    pub support_after: Option<Support>,
    pub vertical_velocity: f32,
    pub grounded: bool,
    pub falling: bool,
    pub pose_diagnostics: Option<PoseDiagnostics>,
    pub pose_diagnostics_missing: Option<&'static str>,
}

#[derive(Default)]
pub(crate) struct MovementTrace {
    enabled: bool,
    sequence: u64,
    frames: VecDeque<Frame>,
}

impl MovementTrace {
    pub fn start(&mut self) {
        self.enabled = true;
        self.sequence = 0;
        self.frames.clear();
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn annotate_latest(&mut self, outcome: PoseDiagnosticOutcome) {
        let Some(frame) = self.frames.back_mut() else {
            return;
        };
        match outcome {
            PoseDiagnosticOutcome::Available(diagnostics) => {
                frame.pose_diagnostics = Some(diagnostics);
                frame.pose_diagnostics_missing = None;
            }
            PoseDiagnosticOutcome::Missing(reason) => {
                frame.pose_diagnostics = None;
                frame.pose_diagnostics_missing = Some(reason);
            }
        }
    }

    pub fn push(&mut self, mut frame: Frame) {
        frame.sequence = self.sequence;
        self.sequence += 1;
        if self.frames.len() == TRACE_CAPACITY {
            self.frames.pop_front();
        }
        self.frames.push_back(frame);
    }

    pub fn json(&self) -> Result<String, String> {
        serde_json::to_string(&self.frames).map_err(|error| format!("movement trace: {error}"))
    }
}

pub(crate) fn quaternion_angular_deviation_degrees(
    sampled: [f32; 4],
    final_pose: [f32; 4],
) -> Option<f32> {
    let sampled = Quat::from_xyzw(sampled[0], sampled[1], sampled[2], sampled[3]);
    let final_pose = Quat::from_xyzw(final_pose[0], final_pose[1], final_pose[2], final_pose[3]);
    if !sampled.is_finite()
        || !final_pose.is_finite()
        || sampled.length_squared() <= f32::EPSILON
        || final_pose.length_squared() <= f32::EPSILON
    {
        return None;
    }
    let cosine = sampled
        .normalize()
        .dot(final_pose.normalize())
        .abs()
        .clamp(0.0, 1.0);
    Some((2.0 * cosine.acos()).to_degrees())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movement_frame(timestamp_ms: u128) -> Frame {
        Frame {
            sequence: 0,
            timestamp_ms,
            before: [1.0, 2.0, 3.0],
            after: [1.0, 1.0, 3.0],
            input_direction: [1.0, 0.0, 0.0],
            input_speed: 7.0,
            unmodified_speed: 7.0,
            speed_modifier: 1.0,
            server_speed: Some(7.0),
            reported_speed: 7.0,
            input_vertical: 0.0,
            input_jump: false,
            input_yaw: 1.5,
            delta_seconds: 0.016,
            ground_rejection: Some("wall_clamp"),
            support_before: Some(Support {
                height: 2.0,
                source: "wmo",
                wmo_placement: Some(7),
                wmo_group: Some(8),
            }),
            support_after: None,
            vertical_velocity: -3.0,
            grounded: false,
            falling: true,
            pose_diagnostics: None,
            pose_diagnostics_missing: None,
        }
    }

    #[test]
    fn movement_trace_keeps_the_latest_frames_and_resets() {
        let mut trace = MovementTrace::default();
        assert!(!trace.enabled());
        trace.start();
        for index in 0..TRACE_CAPACITY + 1 {
            trace.push(movement_frame(index as u128));
        }
        let frames: serde_json::Value = serde_json::from_str(&trace.json().unwrap()).unwrap();
        assert_eq!(frames.as_array().unwrap().len(), TRACE_CAPACITY);
        assert_eq!(frames[0]["sequence"], 1);
        assert_eq!(frames[0]["support_before"]["wmo_group"], 8);
        assert_eq!(frames[0]["falling"], true);
        assert_eq!(
            frames[0]["input_direction"],
            serde_json::json!([1.0, 0.0, 0.0])
        );
        assert_eq!(frames[0]["ground_rejection"], "wall_clamp");
        trace.start();
        assert_eq!(trace.json().unwrap(), "[]");
    }

    #[test]
    fn trace_records_per_bone_pose_deviation_and_foot_ik_state() {
        let mut trace = MovementTrace::default();
        trace.start();
        trace.push(movement_frame(10));
        trace.annotate_latest(PoseDiagnosticOutcome::Available(PoseDiagnostics {
            animation_id: 5,
            sequence_id: 7,
            sequence_index: 2,
            animation_sampling: true,
            animation_pose_varies: false,
            animation_pose_stale: false,
            animation_pose_written_this_frame: false,
            animation_pose_write_count: 99,
            bone_deviations: vec![
                BoneAngularDeviation {
                    bone_index: 3,
                    bone_name: "Pelvis".into(),
                    degrees: Some(0.0),
                },
                BoneAngularDeviation {
                    bone_index: 8,
                    bone_name: "LeftLowerLeg".into(),
                    degrees: Some(42.5),
                },
            ],
            max_deviation_bone: Some("LeftLowerLeg".into()),
            max_deviation_degrees: Some(42.5),
            foot_ik: FootSnapshot {
                weights: [0.8, 0.4],
                targets: [1.2, 1.0],
                animated: [0.9, 1.1],
                floors: [0.8, 0.7],
                root_offset: 0.2,
                solved: [1.2, 1.0],
                knee_bend: [0.6, 0.2],
                knee_rest: [0.1, 0.1],
            },
        }));

        let frames: serde_json::Value = serde_json::from_str(&trace.json().unwrap()).unwrap();
        let pose = &frames[0]["pose_diagnostics"];
        assert_eq!(pose["animation_id"], 5);
        assert_eq!(pose["sequence_id"], 7);
        assert_eq!(pose["sequence_index"], 2);
        assert_eq!(pose["animation_sampling"], true);
        assert_eq!(pose["animation_pose_varies"], false);
        assert_eq!(pose["animation_pose_stale"], false);
        assert_eq!(pose["animation_pose_written_this_frame"], false);
        assert_eq!(pose["animation_pose_write_count"], 99);
        assert_eq!(pose["max_deviation_bone"], "LeftLowerLeg");
        assert_eq!(pose["max_deviation_degrees"], 42.5);
        assert_eq!(pose["bone_deviations"][1]["bone_name"], "LeftLowerLeg");
        assert_eq!(pose["bone_deviations"][1]["degrees"], 42.5);
        assert_eq!(pose["foot_ik"]["weights"], serde_json::json!([0.8, 0.4]));
        assert_eq!(pose["foot_ik"]["root_offset"], 0.2);
        assert_eq!(pose["foot_ik"]["targets"], serde_json::json!([1.2, 1.0]));
        assert_eq!(pose["foot_ik"]["floors"], serde_json::json!([0.8, 0.7]));
        assert_eq!(
            frames[0]["pose_diagnostics_missing"],
            serde_json::Value::Null
        );
    }

    #[test]
    fn trace_reports_why_live_pose_diagnostics_are_missing() {
        let mut trace = MovementTrace::default();
        trace.start();
        trace.push(movement_frame(10));
        trace.annotate_latest(PoseDiagnosticOutcome::Missing(
            "local_animation_player_missing",
        ));

        let frames: serde_json::Value = serde_json::from_str(&trace.json().unwrap()).unwrap();
        assert_eq!(frames[0]["pose_diagnostics"], serde_json::Value::Null);
        assert_eq!(
            frames[0]["pose_diagnostics_missing"],
            "local_animation_player_missing"
        );
    }

    #[test]
    fn quaternion_deviation_uses_the_shortest_rotation_and_rejects_invalid_values() {
        let identity = [0.0, 0.0, 0.0, 1.0];
        let quarter_turn = [
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
        ];
        assert!(
            (quaternion_angular_deviation_degrees(identity, quarter_turn).unwrap() - 90.0).abs()
                < 0.001
        );
        assert_eq!(
            quaternion_angular_deviation_degrees(identity, [0.0, 0.0, 0.0, -1.0]),
            Some(0.0)
        );
        assert!(
            quaternion_angular_deviation_degrees([f32::NAN, 0.0, 0.0, 1.0], identity).is_none()
        );
    }
}
