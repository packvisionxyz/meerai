use serde_json::json;

use crate::kernel::KernelError;
use crate::timeline::{TimelineClip, TimelineDocument, TimelineTrack, TimelineTrackKind};

pub fn timeline_to_otio_json(doc: &TimelineDocument) -> Result<String, KernelError> {
    let rate = doc.fps;
    let tracks: Vec<serde_json::Value> = doc
        .tracks
        .iter()
        .map(|track| {
            let kind = match track.kind {
                TimelineTrackKind::Video => "Video",
                TimelineTrackKind::Audio => "Audio",
                TimelineTrackKind::Caption => "Caption",
                TimelineTrackKind::Motion => "Motion",
                TimelineTrackKind::Event => "Event",
            };
            let children: Vec<serde_json::Value> = track
                .clips
                .iter()
                .map(|clip| {
                    json!({
                        "OTIO_SCHEMA": "Clip.2",
                        "name": clip.id,
                        "media_reference": {
                            "OTIO_SCHEMA": "ExternalReference.1",
                            "target_url": clip.asset_rel_path,
                        },
                        "source_range": {
                            "OTIO_SCHEMA": "TimeRange.1",
                            "start_time": {
                                "OTIO_SCHEMA": "RationalTime.1",
                                "value": (clip.in_ms as f64 / 1000.0) * rate,
                                "rate": rate,
                            },
                            "duration": {
                                "OTIO_SCHEMA": "RationalTime.1",
                                "value": (clip.duration_ms as f64 / 1000.0) * rate,
                                "rate": rate,
                            }
                        },
                        "metadata": {
                            "meerai": {
                                "start_ms": clip.start_ms,
                                "out_ms": clip.out_ms,
                                "speed": clip.speed,
                                "opacity": clip.opacity,
                                "gain_db": clip.gain_db,
                                "transition_in": clip.transition_in,
                            }
                        }
                    })
                })
                .collect();
            json!({
                "OTIO_SCHEMA": "Track.1",
                "name": track.name,
                "kind": kind,
                "metadata": {
                    "meerai": {
                        "id": track.id,
                        "muted": track.muted,
                        "solo": track.solo,
                        "locked": track.locked,
                    }
                },
                "children": children,
            })
        })
        .collect();

    let otio = json!({
        "OTIO_SCHEMA": "Timeline.1",
        "name": doc.id,
        "global_start_time": {
            "OTIO_SCHEMA": "RationalTime.1",
            "value": 0.0,
            "rate": rate,
        },
        "metadata": {
            "meerai": {
                "duration_ms": doc.duration_ms,
                "width": doc.resolution.width,
                "height": doc.resolution.height,
            }
        },
        "tracks": {
            "OTIO_SCHEMA": "Stack.1",
            "name": "tracks",
            "children": tracks,
        }
    });
    serde_json::to_string_pretty(&otio).map_err(|err| KernelError::Parse(err.to_string()))
}

pub fn otio_json_to_timeline(raw: &str) -> Result<TimelineDocument, KernelError> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|err| KernelError::Parse(err.to_string()))?;
    if val.get("OTIO_SCHEMA").and_then(|v| v.as_str()) != Some("Timeline.1") {
        return Err(KernelError::Validation(
            "expected OTIO_SCHEMA Timeline.1".to_string(),
        ));
    }
    let id = val
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("timeline")
        .to_string();
    let fps = val
        .get("global_start_time")
        .and_then(|v| v.get("rate"))
        .and_then(|v| v.as_f64())
        .unwrap_or(30.0);
    let duration_ms = val
        .get("metadata")
        .and_then(|m| m.get("meerai"))
        .and_then(|m| m.get("duration_ms"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let width = val
        .get("metadata")
        .and_then(|m| m.get("meerai"))
        .and_then(|m| m.get("width"))
        .and_then(|v| v.as_u64())
        .unwrap_or(1920) as u32;
    let height = val
        .get("metadata")
        .and_then(|m| m.get("meerai"))
        .and_then(|m| m.get("height"))
        .and_then(|v| v.as_u64())
        .unwrap_or(1080) as u32;

    let mut tracks = Vec::new();
    let mut max_end_ms = duration_ms;
    if let Some(track_arr) = val
        .get("tracks")
        .and_then(|t| t.get("children"))
        .and_then(|c| c.as_array())
    {
        for (ti, tval) in track_arr.iter().enumerate() {
            let meta = tval.get("metadata").and_then(|m| m.get("meerai"));
            let track_id = meta
                .and_then(|m| m.get("id"))
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("track_{ti}"));
            let name = tval
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(&track_id)
                .to_string();
            let kind = match tval.get("kind").and_then(|v| v.as_str()).unwrap_or("Video") {
                "Audio" => TimelineTrackKind::Audio,
                "Caption" => TimelineTrackKind::Caption,
                "Motion" => TimelineTrackKind::Motion,
                "Event" => TimelineTrackKind::Event,
                _ => TimelineTrackKind::Video,
            };
            let muted = meta
                .and_then(|m| m.get("muted"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let solo = meta
                .and_then(|m| m.get("solo"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let locked = meta
                .and_then(|m| m.get("locked"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut clips = Vec::new();
            let mut cursor_ms = 0u64;
            if let Some(clip_arr) = tval.get("children").and_then(|c| c.as_array()) {
                for (ci, cval) in clip_arr.iter().enumerate() {
                    let cmeta = cval.get("metadata").and_then(|m| m.get("meerai"));
                    let clip_id = cval
                        .get("name")
                        .and_then(|v| v.as_str())
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| format!("clip_{ci}"));
                    let asset_rel_path = cval
                        .get("media_reference")
                        .and_then(|m| m.get("target_url"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let sr = cval.get("source_range");
                    let in_ms = sr
                        .and_then(|s| s.get("start_time"))
                        .map(|rt| rational_to_ms(rt, fps))
                        .unwrap_or(0);
                    let dur_ms = sr
                        .and_then(|s| s.get("duration"))
                        .map(|rt| rational_to_ms(rt, fps))
                        .unwrap_or(0);
                    let start_ms = cmeta
                        .and_then(|m| m.get("start_ms"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(cursor_ms);
                    cursor_ms = start_ms.saturating_add(dur_ms);
                    max_end_ms = max_end_ms.max(cursor_ms);
                    clips.push(TimelineClip {
                        id: clip_id,
                        asset_rel_path,
                        start_ms,
                        duration_ms: dur_ms,
                        in_ms,
                        out_ms: cmeta.and_then(|m| m.get("out_ms")).and_then(|v| v.as_u64()),
                        speed: cmeta
                            .and_then(|m| m.get("speed"))
                            .and_then(|v| v.as_f64())
                            .unwrap_or(1.0),
                        opacity: cmeta
                            .and_then(|m| m.get("opacity"))
                            .and_then(|v| v.as_f64())
                            .unwrap_or(1.0),
                        gain_db: cmeta
                            .and_then(|m| m.get("gain_db"))
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0),
                        transition_in: cmeta
                            .and_then(|m| m.get("transition_in"))
                            .and_then(|v| v.as_str())
                            .map(ToOwned::to_owned),
                        keyframes: Vec::new(),
                    });
                }
            }
            tracks.push(TimelineTrack {
                id: track_id,
                kind,
                name,
                muted,
                solo,
                locked,
                clips,
            });
        }
    }

    Ok(TimelineDocument {
        id,
        fps,
        duration_ms: max_end_ms,
        resolution: crate::timeline::TimelineResolution { width, height },
        tracks,
    })
}

fn rational_to_ms(rt: &serde_json::Value, fallback_rate: f64) -> u64 {
    let val = rt.get("value").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let rate = rt
        .get("rate")
        .and_then(|v| v.as_f64())
        .unwrap_or(fallback_rate)
        .max(1.0);
    ((val / rate) * 1000.0).round().max(0.0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::parse_timeline;

    #[test]
    fn round_trips_timeline_through_otio_1() {
        let doc = parse_timeline(
            r#"{
                "id": "trailer",
                "fps": 24,
                "duration_ms": 4000,
                "tracks": [{
                    "id": "v1",
                    "kind": "video",
                    "name": "Main",
                    "clips": [
                        {
                            "id": "shot_1",
                            "asset_rel_path": "assets/video/s1.mp4",
                            "start_ms": 0,
                            "duration_ms": 2000,
                            "in_ms": 500,
                            "transition_in": "cross_dissolve"
                        },
                        {
                            "id": "shot_2",
                            "asset_rel_path": "assets/video/s2.mp4",
                            "start_ms": 2000,
                            "duration_ms": 2000
                        }
                    ]
                }]
            }"#,
        )
        .unwrap();
        let otio = timeline_to_otio_json(&doc).unwrap();
        assert!(otio.contains("\"Timeline.1\""));
        let back = otio_json_to_timeline(&otio).unwrap();
        assert_eq!(back.id, "trailer");
        assert_eq!(back.tracks.len(), 1);
        assert_eq!(back.tracks[0].clips.len(), 2);
        assert_eq!(back.tracks[0].clips[0].in_ms, 500);
        assert_eq!(
            back.tracks[0].clips[0].transition_in.as_deref(),
            Some("cross_dissolve")
        );
    }
}
