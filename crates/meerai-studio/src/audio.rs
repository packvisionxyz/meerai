use std::collections::BTreeMap;
use std::fs;

use meerai_studio_core::audio::{
    AudioAnalysisReport, WavBuffer, analyze_audio, apply_transcript_ripple_cut, bounce_daw_stems,
    bounce_daw_to_wav, decode_wav, parse_daw_project,
};
use meerai_studio_core::kernel::sha256_hex;

use crate::engine::StudioEngine;
use crate::error::StudioError;
use crate::indexer::resolve_safe_path;
use crate::scaffold::write_file_atomic;

#[derive(Clone, Debug, PartialEq)]
pub struct StudioAudioBounceOutput {
    pub wav_size_bytes: usize,
    pub sha256: String,
    pub written_rel_path: Option<String>,
    pub stem_paths: Vec<String>,
    pub analysis: AudioAnalysisReport,
}

impl StudioEngine {
    pub fn analyze_audio_asset(
        &self,
        project_id: &str,
        asset_id: &str,
    ) -> Result<AudioAnalysisReport, StudioError> {
        let asset = self.get_asset(project_id, asset_id)?;
        let safe = self.resolve_safe_asset_file(project_id, asset_id)?;
        if !asset.rel_path.to_ascii_lowercase().ends_with(".wav") {
            return Err(StudioError::InvalidInput(
                "non-WAV decoding requires optional user-installed ffmpeg; convert to .wav or enable ffmpeg in settings".to_string(),
            ));
        }
        let bytes = fs::read(&safe.path)?;
        let wav = decode_wav(&bytes)?;
        Ok(analyze_audio(&wav))
    }

    pub fn bounce_daw_project(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        raw_daw: Option<&str>,
        output_rel_path: Option<&str>,
    ) -> Result<StudioAudioBounceOutput, StudioError> {
        self.bounce_daw_project_with_stems(project_id, asset_id, raw_daw, output_rel_path, false)
    }

    pub fn bounce_daw_project_with_stems(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        raw_daw: Option<&str>,
        output_rel_path: Option<&str>,
        export_stems: bool,
    ) -> Result<StudioAudioBounceOutput, StudioError> {
        let project = self.get_project(project_id)?;
        let daw_text = if let Some(id) = asset_id {
            self.read_asset_document(project_id, id)?.content
        } else if let Some(raw) = raw_daw {
            raw.to_string()
        } else {
            return Err(StudioError::InvalidInput(
                "missing asset_id or raw_daw for bounce".to_string(),
            ));
        };
        let daw = parse_daw_project(&daw_text)?;
        let mut clip_buffers: BTreeMap<String, WavBuffer> = BTreeMap::new();
        for track in &daw.tracks {
            for clip in &track.clips {
                if clip_buffers.contains_key(&clip.asset_rel_path) {
                    continue;
                }
                if !clip.asset_rel_path.to_ascii_lowercase().ends_with(".wav") {
                    continue;
                }
                if let Ok(safe) = resolve_safe_path(&project.root_path, &clip.asset_rel_path)
                    && let Ok(bytes) = fs::read(&safe.path)
                    && let Ok(wav) = decode_wav(&bytes)
                {
                    clip_buffers.insert(clip.asset_rel_path.clone(), wav);
                }
            }
        }
        let bounced = bounce_daw_to_wav(&daw, &clip_buffers)?;
        let sha256 = sha256_hex(&bounced.wav_bytes);
        let written_rel_path = if let Some(out_rel) = output_rel_path {
            validate_rel_audio_out(out_rel)?;
            let target = std::path::Path::new(&project.root_path).join(out_rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            write_file_atomic(&target, &bounced.wav_bytes)?;
            Some(out_rel.to_string())
        } else {
            None
        };
        let mut stem_paths = Vec::new();
        if export_stems {
            let safe_daw_id = sanitize_stem_segment(&daw.id);
            let stems_dir_rel = format!("assets/audio/stems/{safe_daw_id}");
            for stem in bounce_daw_stems(&daw, &clip_buffers)? {
                let safe_track = sanitize_stem_segment(&stem.track_id);
                let stem_rel = format!("{stems_dir_rel}/{safe_track}.wav");
                validate_rel_audio_out(&stem_rel)?;
                let target = std::path::Path::new(&project.root_path).join(&stem_rel);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                write_file_atomic(&target, &stem.wav_bytes)?;
                stem_paths.push(stem_rel);
            }
        }
        Ok(StudioAudioBounceOutput {
            wav_size_bytes: bounced.wav_bytes.len(),
            sha256,
            written_rel_path,
            stem_paths,
            analysis: bounced.analysis,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_daw_transcript_cut(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        raw_daw: Option<&str>,
        track_id: &str,
        clip_id: &str,
        cut_start_ms: u64,
        cut_end_ms: u64,
        crossfade_ms: u64,
    ) -> Result<String, StudioError> {
        let _ = self.get_project(project_id)?;
        let daw_text = if let Some(id) = asset_id {
            self.read_asset_document(project_id, id)?.content
        } else if let Some(raw) = raw_daw {
            raw.to_string()
        } else {
            return Err(StudioError::InvalidInput(
                "missing asset_id or raw_daw for transcript cut".to_string(),
            ));
        };
        let daw = parse_daw_project(&daw_text)?;
        let updated = apply_transcript_ripple_cut(
            &daw,
            track_id,
            clip_id,
            cut_start_ms,
            cut_end_ms,
            crossfade_ms,
        )?;
        serde_json::to_string_pretty(&updated).map_err(|e| StudioError::Internal(e.to_string()))
    }
}

fn validate_rel_audio_out(out_rel: &str) -> Result<(), StudioError> {
    if out_rel.trim().is_empty()
        || out_rel.contains("..")
        || out_rel.starts_with('/')
        || out_rel.starts_with('\\')
        || out_rel.contains('\0')
    {
        return Err(StudioError::Forbidden(
            "invalid bounce output path".to_string(),
        ));
    }
    Ok(())
}

fn sanitize_stem_segment(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "stem".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};
    use anyhow::Result;
    use async_trait::async_trait;
    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;
    use std::sync::Arc;

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> Result<bool> {
            Ok(false)
        }
    }

    #[test]
    fn bounces_wav_offline_and_applies_non_destructive_transcript_cut() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("audio_proj");
        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let project = engine
            .create_project(CreateStudioProjectInput {
                name: "Audio".to_string(),
                root_path: proj_dir.clone(),
                template_id: "audio".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let daw_json = r#"{
            "id": "ep1",
            "sample_rate": 16000,
            "duration_ms": 200,
            "tracks": [{
                "id": "lead",
                "name": "Lead",
                "dsp_nodes": [{ "type": "sine_synth", "freq_hz": 440.0, "amplitude": 0.4 }],
                "clips": [{
                    "id": "c1",
                    "asset_rel_path": "assets/audio/vo.wav",
                    "start_ms": 0,
                    "duration_ms": 200
                }]
            }]
        }"#;
        let out = engine
            .bounce_daw_project(
                &project.id,
                None,
                Some(daw_json),
                Some("assets/audio/master.wav"),
            )
            .unwrap();
        assert!(out.wav_size_bytes > 44);
        assert!(proj_dir.join("assets/audio/master.wav").is_file());

        let cut = engine
            .apply_daw_transcript_cut(&project.id, None, Some(daw_json), "lead", "c1", 20, 70, 10)
            .unwrap();
        assert!(cut.contains("ripple_cuts"));
        assert!(cut.contains("assets/audio/vo.wav"));
    }
}
