use serde::{Deserialize, Serialize};

use meerai_studio_core::timeline::parse_timeline;
use meerai_studio_core::video::{
    AspectRatio, ReframeReport, otio_json_to_timeline, parse_dotlottie_sm, parse_motion_comp,
    parse_srt, reframe_motion_comp, render_ass, render_srt, render_vtt, scaffold_motion_canvas_ts,
    scaffold_remotion_tsx, step_dotlottie_sm, timeline_to_otio_json,
};

use crate::engine::StudioEngine;
use crate::error::StudioError;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfmpegRenderPlan {
    pub ffmpeg_available: bool,
    pub output_format: String,
    pub notice: String,
    pub command_args: Vec<String>,
}

impl StudioEngine {
    pub fn export_timeline_otio(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        raw_timeline: Option<&str>,
    ) -> Result<String, StudioError> {
        let _ = self.get_project(project_id)?;
        let raw = self.load_video_source(project_id, asset_id, raw_timeline, "timeline")?;
        let doc = parse_timeline(&raw)?;
        Ok(timeline_to_otio_json(&doc)?)
    }

    pub fn import_otio_to_timeline(
        &self,
        project_id: &str,
        raw_otio: &str,
    ) -> Result<String, StudioError> {
        let _ = self.get_project(project_id)?;
        let doc = otio_json_to_timeline(raw_otio)?;
        serde_json::to_string_pretty(&doc).map_err(|e| StudioError::Internal(e.to_string()))
    }

    pub fn convert_subtitles(
        &self,
        project_id: &str,
        raw_srt: &str,
        format: &str,
    ) -> Result<String, StudioError> {
        let _ = self.get_project(project_id)?;
        let cues = parse_srt(raw_srt)?;
        match format.trim().to_ascii_lowercase().as_str() {
            "srt" => Ok(render_srt(&cues)),
            "vtt" => Ok(render_vtt(&cues)),
            "ass" => Ok(render_ass(&cues)),
            other => Err(StudioError::InvalidInput(format!(
                "unsupported subtitle format: {other}"
            ))),
        }
    }

    pub fn reframe_motion_project(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        raw_motion: Option<&str>,
        aspect: &str,
    ) -> Result<ReframeReport, StudioError> {
        let _ = self.get_project(project_id)?;
        let raw = self.load_video_source(project_id, asset_id, raw_motion, "motion comp")?;
        let comp = parse_motion_comp(&raw)?;
        let ratio = AspectRatio::parse(aspect)?;
        Ok(reframe_motion_comp(&comp, ratio))
    }

    pub fn step_dotlottie_state(
        &self,
        project_id: &str,
        raw_sm: &str,
        current_state: &str,
        event: &str,
    ) -> Result<String, StudioError> {
        let _ = self.get_project(project_id)?;
        let sm = parse_dotlottie_sm(raw_sm)?;
        Ok(step_dotlottie_sm(&sm, current_state, event)?)
    }

    pub fn scaffold_motion_code(
        &self,
        project_id: &str,
        target: &str,
        raw_motion: &str,
    ) -> Result<String, StudioError> {
        let _ = self.get_project(project_id)?;
        let comp = parse_motion_comp(raw_motion)?;
        match target.trim().to_ascii_lowercase().as_str() {
            "motion_canvas" => Ok(scaffold_motion_canvas_ts(&comp)),
            "remotion" => Ok(scaffold_remotion_tsx(&comp)),
            other => Err(StudioError::InvalidInput(format!(
                "unsupported motion code target: {other}"
            ))),
        }
    }

    pub fn check_ffmpeg_render_plan(
        &self,
        project_id: &str,
        raw_timeline: &str,
        output_format: &str,
    ) -> Result<FfmpegRenderPlan, StudioError> {
        let _ = self.get_project(project_id)?;
        let doc = parse_timeline(raw_timeline)?;
        let ffmpeg_available = is_ffmpeg_on_path();
        let fmt = output_format.trim().to_ascii_lowercase();
        let notice = if ffmpeg_available {
            "Opt-in user-installed ffmpeg detected; ready to render offline inside ExecutionWorld."
                .to_string()
        } else {
            "ffmpeg is not installed (zero GPL linking). Timeline, caption, and .otio editing stay fully functional; install ffmpeg to render MP4/WebM/ProRes."
                .to_string()
        };
        let command_args = vec![
            "-y".to_string(),
            "-r".to_string(),
            format!("{}", doc.fps),
            "-s".to_string(),
            format!("{}x{}", doc.resolution.width, doc.resolution.height),
            format!("{}.{fmt}", doc.id),
        ];
        Ok(FfmpegRenderPlan {
            ffmpeg_available,
            output_format: fmt,
            notice,
            command_args,
        })
    }

    fn load_video_source(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        raw: Option<&str>,
        label: &str,
    ) -> Result<String, StudioError> {
        if let Some(id) = asset_id {
            return Ok(self.read_asset_document(project_id, id)?.content);
        }
        if let Some(content) = raw {
            return Ok(content.to_string());
        }
        Err(StudioError::InvalidInput(format!(
            "missing asset_id or raw content for {label}"
        )))
    }
}

fn is_ffmpeg_on_path() -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    let bin = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    std::env::split_paths(&path_var).any(|dir| dir.join(bin).is_file())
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
    fn exports_otio_converts_captions_reframes_and_plans_ffmpeg() {
        let tmp = tempfile::tempdir().unwrap();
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
                name: "Video Test".to_string(),
                root_path: tmp.path().join("video"),
                template_id: "video".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let tl = r#"{"id":"cut1","fps":30,"duration_ms":2000,"tracks":[]}"#;
        let otio = engine
            .export_timeline_otio(&project.id, None, Some(tl))
            .unwrap();
        assert!(otio.contains("Timeline.1"));
        let back = engine.import_otio_to_timeline(&project.id, &otio).unwrap();
        assert!(back.contains("cut1"));

        let vtt = engine
            .convert_subtitles(
                &project.id,
                "1\n00:00:00,000 --> 00:00:01,000\nHello\n",
                "vtt",
            )
            .unwrap();
        assert!(vtt.starts_with("WEBVTT"));

        let plan = engine
            .check_ffmpeg_render_plan(&project.id, tl, "mp4")
            .unwrap();
        assert!(!plan.command_args.is_empty());
    }
}
