use serde::{Deserialize, Serialize};

use crate::audio::daw::{DawProject, DawRippleCut};
use crate::kernel::KernelError;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptWord {
    pub word: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptDocument {
    pub asset_rel_path: String,
    #[serde(default)]
    pub words: Vec<TranscriptWord>,
}

pub fn apply_transcript_ripple_cut(
    daw: &DawProject,
    track_id: &str,
    clip_id: &str,
    cut_start_ms: u64,
    cut_end_ms: u64,
    crossfade_ms: u64,
) -> Result<DawProject, KernelError> {
    if cut_end_ms <= cut_start_ms {
        return Err(KernelError::Validation(
            "cut_end_ms must be greater than cut_start_ms".to_string(),
        ));
    }
    let mut next = daw.clone();
    let track = next
        .tracks
        .iter_mut()
        .find(|t| t.id == track_id)
        .ok_or_else(|| KernelError::Validation(format!("track '{track_id}' not found")))?;
    let clip = track
        .clips
        .iter_mut()
        .find(|c| c.id == clip_id)
        .ok_or_else(|| KernelError::Validation(format!("clip '{clip_id}' not found")))?;
    clip.ripple_cuts.push(DawRippleCut {
        cut_start_ms,
        cut_end_ms,
        crossfade_ms,
    });
    let removed = cut_end_ms - cut_start_ms;
    clip.duration_ms = clip.duration_ms.saturating_sub(removed);
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::daw::parse_daw_project;

    #[test]
    fn transcript_ripple_cut_records_non_destructive_marker() {
        let daw = parse_daw_project(
            r#"{
                "id": "podcast",
                "sample_rate": 48000,
                "duration_ms": 10000,
                "tracks": [{
                    "id": "vo",
                    "name": "Host",
                    "clips": [{
                        "id": "c1",
                        "asset_rel_path": "assets/audio/host.wav",
                        "start_ms": 0,
                        "duration_ms": 5000
                    }]
                }]
            }"#,
        )
        .unwrap();
        let updated = apply_transcript_ripple_cut(&daw, "vo", "c1", 1200, 1700, 20).unwrap();
        let clip = &updated.tracks[0].clips[0];
        assert_eq!(clip.asset_rel_path, "assets/audio/host.wav");
        assert_eq!(clip.duration_ms, 4500);
        assert_eq!(clip.ripple_cuts.len(), 1);
        assert_eq!(clip.ripple_cuts[0].crossfade_ms, 20);
    }
}
