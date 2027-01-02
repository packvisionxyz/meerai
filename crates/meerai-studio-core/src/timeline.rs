use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, MAX_VIDEO_DURATION_SECS, parse_jsonc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineTrackKind {
    Video,
    Audio,
    Caption,
    Motion,
    Event,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineEasing {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Step,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineResolution {
    pub width: u32,
    pub height: u32,
}

impl Default for TimelineResolution {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineKeyframe {
    pub time_ms: u64,
    pub property: String,
    pub value: f64,
    #[serde(default)]
    pub easing: TimelineEasing,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineClip {
    pub id: String,
    pub asset_rel_path: String,
    pub start_ms: u64,
    pub duration_ms: u64,
    #[serde(default)]
    pub in_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_ms: Option<u64>,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(default)]
    pub gain_db: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition_in: Option<String>,
    #[serde(default)]
    pub keyframes: Vec<TimelineKeyframe>,
}

fn default_speed() -> f64 {
    1.0
}

fn default_opacity() -> f64 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineTrack {
    pub id: String,
    pub kind: TimelineTrackKind,
    pub name: String,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub clips: Vec<TimelineClip>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineDocument {
    pub id: String,
    #[serde(default = "default_fps")]
    pub fps: f64,
    pub duration_ms: u64,
    #[serde(default)]
    pub resolution: TimelineResolution,
    #[serde(default)]
    pub tracks: Vec<TimelineTrack>,
}

fn default_fps() -> f64 {
    30.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvaluatedClip {
    pub track_id: String,
    pub track_kind: TimelineTrackKind,
    pub clip_id: String,
    pub asset_rel_path: String,
    pub local_time_ms: u64,
    pub source_time_ms: f64,
    pub opacity: f64,
    pub gain_db: f64,
    pub audible: bool,
    pub visible: bool,
    pub properties: Vec<(String, f64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineEvaluation {
    pub timeline_id: String,
    pub time_ms: u64,
    pub frame: u64,
    pub active_clips: Vec<EvaluatedClip>,
}

pub fn parse_timeline(raw: &str) -> Result<TimelineDocument, KernelError> {
    let doc: TimelineDocument = parse_jsonc(raw)?;
    let max_ms = (MAX_VIDEO_DURATION_SECS as u64).saturating_mul(1000);
    if doc.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "timeline id must not be empty".to_string(),
        ));
    }
    if !(1.0..=240.0).contains(&doc.fps) {
        return Err(KernelError::Validation(
            "timeline fps must be between 1 and 240".to_string(),
        ));
    }
    if doc.duration_ms > max_ms {
        return Err(KernelError::Validation(format!(
            "timeline duration_ms exceeds maximum of {max_ms}"
        )));
    }
    for track in &doc.tracks {
        for clip in &track.clips {
            if !(0.01..=100.0).contains(&clip.speed) {
                return Err(KernelError::Validation(format!(
                    "clip '{}' speed must be between 0.01 and 100.0",
                    clip.id
                )));
            }
            if clip.start_ms.saturating_add(clip.duration_ms) > max_ms {
                return Err(KernelError::Validation(format!(
                    "clip '{}' exceeds max timeline duration",
                    clip.id
                )));
            }
        }
    }
    Ok(doc)
}

pub fn evaluate_timeline(doc: &TimelineDocument, time_ms: u64) -> TimelineEvaluation {
    let any_solo = doc.tracks.iter().any(|t| t.solo);
    let mut active_clips = Vec::new();
    for track in &doc.tracks {
        let enabled = if any_solo { track.solo } else { !track.muted };
        for clip in &track.clips {
            let end_ms = clip.start_ms.saturating_add(clip.duration_ms);
            if time_ms < clip.start_ms || time_ms >= end_ms {
                continue;
            }
            let local_time_ms = time_ms - clip.start_ms;
            let raw_source = clip.in_ms as f64 + (local_time_ms as f64 * clip.speed);
            let source_time_ms = match clip.out_ms {
                Some(out_ms) => raw_source.min(out_ms as f64),
                None => raw_source,
            };
            let properties = evaluate_keyframes(&clip.keyframes, local_time_ms);
            let opacity = properties
                .iter()
                .find(|(k, _)| k == "opacity")
                .map(|(_, v)| v.clamp(0.0, 1.0))
                .unwrap_or_else(|| clip.opacity.clamp(0.0, 1.0));
            let gain_db = properties
                .iter()
                .find(|(k, _)| k == "gain_db")
                .map(|(_, v)| *v)
                .unwrap_or(clip.gain_db);
            let is_audio = matches!(track.kind, TimelineTrackKind::Audio);
            let is_visual = !is_audio;
            active_clips.push(EvaluatedClip {
                track_id: track.id.clone(),
                track_kind: track.kind,
                clip_id: clip.id.clone(),
                asset_rel_path: clip.asset_rel_path.clone(),
                local_time_ms,
                source_time_ms,
                opacity,
                gain_db,
                audible: enabled && (is_audio || matches!(track.kind, TimelineTrackKind::Video)),
                visible: enabled && is_visual && opacity > 0.0,
                properties,
            });
        }
    }
    let frame = ((time_ms as f64 / 1000.0) * doc.fps).floor() as u64;
    TimelineEvaluation {
        timeline_id: doc.id.clone(),
        time_ms,
        frame,
        active_clips,
    }
}

fn evaluate_keyframes(keyframes: &[TimelineKeyframe], local_time_ms: u64) -> Vec<(String, f64)> {
    let mut keys: Vec<String> = keyframes.iter().map(|k| k.property.clone()).collect();
    keys.sort();
    keys.dedup();
    let mut out = Vec::with_capacity(keys.len());
    for prop in keys {
        let mut samples: Vec<&TimelineKeyframe> =
            keyframes.iter().filter(|k| k.property == prop).collect();
        samples.sort_by_key(|k| k.time_ms);
        let value = interpolate_property(&samples, local_time_ms);
        out.push((prop, value));
    }
    out
}

fn interpolate_property(samples: &[&TimelineKeyframe], t: u64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    if t <= samples[0].time_ms {
        return samples[0].value;
    }
    for window in samples.windows(2) {
        let a = window[0];
        let b = window[1];
        if t <= b.time_ms {
            let span = b.time_ms.saturating_sub(a.time_ms);
            if span == 0 || a.easing == TimelineEasing::Step {
                return a.value;
            }
            let u = (t - a.time_ms) as f64 / span as f64;
            let eased = apply_easing(a.easing, u);
            return a.value + (b.value - a.value) * eased;
        }
    }
    samples[samples.len() - 1].value
}

fn apply_easing(easing: TimelineEasing, u: f64) -> f64 {
    let x = u.clamp(0.0, 1.0);
    match easing {
        TimelineEasing::Linear => x,
        TimelineEasing::EaseIn => x * x,
        TimelineEasing::EaseOut => 1.0 - (1.0 - x) * (1.0 - x),
        TimelineEasing::EaseInOut => {
            if x < 0.5 {
                2.0 * x * x
            } else {
                1.0 - (-2.0 * x + 2.0).powi(2) / 2.0
            }
        }
        TimelineEasing::Step => 0.0,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineStructureAudit {
    pub timeline_id: String,
    pub pass: bool,
    pub fps: f64,
    pub duration_ms: u64,
    pub referenced_assets: Vec<String>,
    pub uncovered_video_gaps_ms: Vec<[u64; 2]>,
    pub av_duration_delta_ms: u64,
    pub max_event_cut_offset_frames: f64,
    pub warnings: Vec<String>,
}

pub fn audit_timeline_structure(doc: &TimelineDocument) -> TimelineStructureAudit {
    let any_solo = doc.tracks.iter().any(|t| t.solo);
    let mut referenced_assets = Vec::new();
    let mut video_intervals: Vec<(u64, u64)> = Vec::new();
    let mut cut_points: Vec<u64> = Vec::new();
    let mut event_points: Vec<u64> = Vec::new();
    let mut max_video_end = 0u64;
    let mut max_audio_end = 0u64;

    for track in &doc.tracks {
        let active = if any_solo { track.solo } else { !track.muted };
        for clip in &track.clips {
            let trimmed = clip.asset_rel_path.trim();
            if !trimmed.is_empty() && !referenced_assets.iter().any(|p| p == trimmed) {
                referenced_assets.push(trimmed.to_string());
            }
            if !active {
                continue;
            }
            let end_ms = clip.start_ms.saturating_add(clip.duration_ms);
            match track.kind {
                TimelineTrackKind::Video | TimelineTrackKind::Motion => {
                    video_intervals.push((clip.start_ms, end_ms));
                    cut_points.push(clip.start_ms);
                    max_video_end = max_video_end.max(end_ms);
                }
                TimelineTrackKind::Audio => {
                    max_audio_end = max_audio_end.max(end_ms);
                }
                TimelineTrackKind::Event => {
                    event_points.push(clip.start_ms);
                }
                TimelineTrackKind::Caption => {}
            }
        }
    }
    referenced_assets.sort();

    let mut uncovered_video_gaps_ms = Vec::new();
    if !video_intervals.is_empty() {
        video_intervals.sort_by_key(|&(s, e)| (s, e));
        let mut cursor = 0u64;
        for (s, e) in video_intervals {
            if s > cursor + 16 {
                uncovered_video_gaps_ms.push([cursor, s]);
            }
            cursor = cursor.max(e);
        }
        if doc.duration_ms > cursor + 16 {
            uncovered_video_gaps_ms.push([cursor, doc.duration_ms]);
        }
    } else if doc.duration_ms > 0 {
        uncovered_video_gaps_ms.push([0, doc.duration_ms]);
    }

    let av_duration_delta_ms = if max_video_end > 0 && max_audio_end > 0 {
        max_video_end.abs_diff(max_audio_end)
    } else {
        0
    };

    let mut max_event_cut_offset_frames = 0.0f64;
    if !event_points.is_empty() && !cut_points.is_empty() {
        for ev_t in event_points {
            let nearest_ms = cut_points
                .iter()
                .map(|&ct| ev_t.abs_diff(ct))
                .min()
                .unwrap_or(0);
            let frames = (nearest_ms as f64 / 1000.0) * doc.fps;
            if frames > max_event_cut_offset_frames {
                max_event_cut_offset_frames = frames;
            }
        }
    }

    let mut warnings = Vec::new();
    if !uncovered_video_gaps_ms.is_empty() {
        warnings.push(format!(
            "{} uncovered visual gap(s) detected on video/motion tracks",
            uncovered_video_gaps_ms.len()
        ));
    }
    if av_duration_delta_ms > 100 {
        warnings.push(format!(
            "audio/video duration delta is {av_duration_delta_ms} ms (> 100 ms)"
        ));
    }
    if max_event_cut_offset_frames > 2.0 {
        warnings.push(format!(
            "max event/beat marker offset from nearest cut is {max_event_cut_offset_frames:.2} frames"
        ));
    }

    TimelineStructureAudit {
        timeline_id: doc.id.clone(),
        pass: uncovered_video_gaps_ms.is_empty(),
        fps: doc.fps,
        duration_ms: doc.duration_ms,
        referenced_assets,
        uncovered_video_gaps_ms,
        av_duration_delta_ms,
        max_event_cut_offset_frames: (max_event_cut_offset_frames * 100.0).round() / 100.0,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_clips_solo_speed_and_keyframes_deterministically() {
        let raw = r#"{
            "id": "launch-trailer",
            "fps": 30,
            "duration_ms": 10000,
            "tracks": [
                {
                    "id": "v1",
                    "kind": "video",
                    "name": "Main",
                    "muted": false,
                    "solo": true,
                    "clips": [
                        {
                            "id": "c1",
                            "asset_rel_path": "assets/video/intro.mp4",
                            "start_ms": 1000,
                            "duration_ms": 4000,
                            "in_ms": 500,
                            "speed": 2.0,
                            "keyframes": [
                                { "time_ms": 0, "property": "opacity", "value": 0.0, "easing": "linear" },
                                { "time_ms": 2000, "property": "opacity", "value": 1.0, "easing": "linear" }
                            ]
                        }
                    ]
                },
                {
                    "id": "a1",
                    "kind": "audio",
                    "name": "Music",
                    "muted": false,
                    "solo": false,
                    "clips": [
                        {
                            "id": "m1",
                            "asset_rel_path": "assets/audio/theme.wav",
                            "start_ms": 0,
                            "duration_ms": 10000
                        }
                    ]
                }
            ]
        }"#;
        let doc = parse_timeline(raw).unwrap();
        let eval_a = evaluate_timeline(&doc, 2000);
        let eval_b = evaluate_timeline(&doc, 2000);
        assert_eq!(eval_a, eval_b);
        assert_eq!(eval_a.frame, 60);
        assert_eq!(eval_a.active_clips.len(), 2);

        let v = eval_a
            .active_clips
            .iter()
            .find(|c| c.clip_id == "c1")
            .unwrap();
        assert_eq!(v.local_time_ms, 1000);
        assert!((v.source_time_ms - 2500.0).abs() < 1e-6);
        assert!((v.opacity - 0.5).abs() < 1e-6);
        assert!(v.visible);
        assert!(v.audible);

        let a = eval_a
            .active_clips
            .iter()
            .find(|c| c.clip_id == "m1")
            .unwrap();
        assert!(!a.audible);
    }
}
