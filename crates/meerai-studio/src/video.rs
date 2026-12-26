use std::fs;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use meerai_studio_core::kernel::sha256_hex;
use meerai_studio_core::timeline::{TimelineDocument, TimelineTrackKind, parse_timeline};
use meerai_studio_core::video::{
    AspectRatio, ReframeReport, otio_json_to_timeline, parse_dotlottie_sm, parse_motion_comp,
    parse_srt, reframe_motion_comp, render_ass, render_srt, render_vtt, scaffold_motion_canvas_ts,
    scaffold_remotion_tsx, step_dotlottie_sm, timeline_to_otio_json,
};

use crate::binaries::{find_binary_spec, resolve_binary_status, studio_project_tmp_dir};
use crate::engine::StudioEngine;
use crate::error::StudioError;
use crate::indexer::resolve_safe_path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfmpegRenderPlan {
    pub ffmpeg_available: bool,
    pub output_format: String,
    pub notice: String,
    pub command_args: Vec<String>,
    #[serde(default)]
    pub executed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_rel_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_written: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_binary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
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
        let project = self.get_project(project_id)?;
        let doc = parse_timeline(raw_timeline)?;
        let fmt = normalize_video_format(output_format)?;
        let resolved_binary =
            resolve_ffmpeg_executable(Path::new(&project.root_path), self.data_dir());
        let ffmpeg_available = resolved_binary.is_some();
        let default_out = format!("studio/renders/{}.{fmt}", sanitize_render_stem(&doc.id));
        let command_args =
            build_ffmpeg_timeline_args(Path::new(&project.root_path), &doc, &default_out, &fmt)?;
        let notice = if ffmpeg_available {
            format!(
                "Opt-in ffmpeg detected ({}); ready to render {default_out}.",
                resolved_binary.as_deref().unwrap_or("ffmpeg")
            )
        } else {
            "ffmpeg is not installed (zero GPL linking). Timeline, caption, and .otio editing stay fully functional; install ffmpeg in Project Settings -> Network & Binaries to render MP4/WebM/ProRes.".to_string()
        };
        Ok(FfmpegRenderPlan {
            ffmpeg_available,
            output_format: fmt,
            notice,
            command_args,
            executed: false,
            output_rel_path: None,
            bytes_written: None,
            resolved_binary,
            sha256: None,
        })
    }

    pub fn execute_ffmpeg_timeline_render(
        &self,
        project_id: &str,
        raw_timeline: &str,
        output_format: &str,
        output_rel_path: Option<&str>,
    ) -> Result<FfmpegRenderPlan, StudioError> {
        let project = self.get_project(project_id)?;
        let doc = parse_timeline(raw_timeline)?;
        let fmt = normalize_video_format(output_format)?;
        let root = Path::new(&project.root_path);
        let Some(ffmpeg_bin) = resolve_ffmpeg_executable(root, self.data_dir()) else {
            return Err(StudioError::InvalidInput(
                "ffmpeg is not installed; install opt-in ffmpeg via Project Settings -> Network & Binaries first".to_string(),
            ));
        };
        let out_rel = match output_rel_path.map(str::trim).filter(|s| !s.is_empty()) {
            Some(custom) => custom.to_string(),
            None => format!("studio/renders/{}.{fmt}", sanitize_render_stem(&doc.id)),
        };
        validate_output_rel_path(&out_rel)?;
        let out_full = root.join(&out_rel);
        if let Some(parent) = out_full.parent() {
            fs::create_dir_all(parent)?;
        }
        let command_args = build_ffmpeg_timeline_args(root, &doc, &out_rel, &fmt)?;
        let tmp_dir = studio_project_tmp_dir(root);
        let _ = fs::create_dir_all(&tmp_dir);
        let output = Command::new(&ffmpeg_bin)
            .args(&command_args)
            .current_dir(root)
            .env("TMPDIR", &tmp_dir)
            .env("TEMP", &tmp_dir)
            .env("TMP", &tmp_dir)
            .output()
            .map_err(|err| StudioError::Internal(format!("failed to invoke ffmpeg: {err}")))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let tail: String = stderr
                .lines()
                .rev()
                .take(12)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n");
            return Err(StudioError::Internal(format!(
                "ffmpeg exited with {}: {tail}",
                output.status
            )));
        }
        let bytes = fs::read(&out_full)?;
        let bytes_written = bytes.len() as u64;
        let sha256 = sha256_hex(&bytes);
        let _ = self.reindex_project(project_id);
        Ok(FfmpegRenderPlan {
            ffmpeg_available: true,
            output_format: fmt,
            notice: format!("Rendered {out_rel} ({bytes_written} bytes)."),
            command_args,
            executed: true,
            output_rel_path: Some(out_rel),
            bytes_written: Some(bytes_written),
            resolved_binary: Some(ffmpeg_bin),
            sha256: Some(sha256),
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

fn normalize_video_format(raw: &str) -> Result<String, StudioError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "mp4" | "h264" => Ok("mp4".to_string()),
        "webm" | "vp9" => Ok("webm".to_string()),
        "mov" | "prores" => Ok("mov".to_string()),
        other => Err(StudioError::InvalidInput(format!(
            "unsupported video output format '{other}'; choose mp4, webm, or mov"
        ))),
    }
}

fn validate_output_rel_path(out_rel: &str) -> Result<(), StudioError> {
    if out_rel.trim().is_empty()
        || out_rel.contains("..")
        || out_rel.starts_with('/')
        || out_rel.starts_with('\\')
        || out_rel.contains('\0')
    {
        return Err(StudioError::Forbidden(
            "invalid render output path".to_string(),
        ));
    }
    Ok(())
}

fn sanitize_render_stem(raw: &str) -> String {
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
        "render".to_string()
    } else {
        trimmed.to_string()
    }
}

fn resolve_ffmpeg_executable(project_root: &Path, data_dir: Option<&Path>) -> Option<String> {
    if let Some(spec) = find_binary_spec("ffmpeg") {
        let status = resolve_binary_status(project_root, data_dir, spec);
        if status.resolved_path.is_some() {
            return status.resolved_path;
        }
    }
    None
}

pub fn build_ffmpeg_timeline_args(
    project_root: &Path,
    doc: &TimelineDocument,
    output_rel_path: &str,
    output_format: &str,
) -> Result<Vec<String>, StudioError> {
    validate_output_rel_path(output_rel_path)?;
    let width = (doc.resolution.width.max(16) / 2) * 2;
    let height = (doc.resolution.height.max(16) / 2) * 2;
    let fps = doc.fps.clamp(1.0, 240.0);
    let dur_s = (doc.duration_ms.max(100) as f64) / 1000.0;
    let any_solo = doc.tracks.iter().any(|t| t.solo);

    let mut args = vec!["-y".to_string()];
    let mut video_clips = Vec::new();
    let mut audio_clips = Vec::new();
    let mut caption_path: Option<String> = None;
    let mut lut_path: Option<String> = None;

    let root_str = project_root.to_string_lossy();
    for track in &doc.tracks {
        let active = if any_solo { track.solo } else { !track.muted };
        if !active {
            continue;
        }
        for clip in &track.clips {
            let lower = clip.asset_rel_path.to_ascii_lowercase();
            if lower.ends_with(".cube") && lut_path.is_none() {
                if resolve_safe_path(&root_str, &clip.asset_rel_path).is_ok() {
                    lut_path = Some(clip.asset_rel_path.clone());
                }
                continue;
            }
            if matches!(track.kind, TimelineTrackKind::Caption)
                || lower.ends_with(".srt")
                || lower.ends_with(".ass")
            {
                if caption_path.is_none()
                    && resolve_safe_path(&root_str, &clip.asset_rel_path).is_ok()
                {
                    caption_path = Some(clip.asset_rel_path.clone());
                }
                continue;
            }
            let input_ok = !clip.asset_rel_path.trim().is_empty()
                && !clip.asset_rel_path.contains("..")
                && !clip.asset_rel_path.starts_with('/')
                && !clip.asset_rel_path.contains('\0');
            if !input_ok {
                continue;
            }
            match track.kind {
                TimelineTrackKind::Video | TimelineTrackKind::Motion => {
                    video_clips.push(clip);
                }
                TimelineTrackKind::Audio => {
                    audio_clips.push(clip);
                }
                TimelineTrackKind::Caption | TimelineTrackKind::Event => {}
            }
        }
    }

    let mut filter_parts = Vec::new();
    let mut input_idx = 0usize;
    let mut video_labels = Vec::new();
    let mut audio_labels = Vec::new();

    if video_clips.is_empty() {
        args.push("-f".to_string());
        args.push("lavfi".to_string());
        args.push("-i".to_string());
        args.push(format!("color=c=#0c0e13:s={width}x{height}:d={dur_s:.3}:r={fps:.3}"));
        filter_parts.push(format!("[{input_idx}:v]format=yuv420p[vbase]"));
        video_labels.push("[vbase]".to_string());
        input_idx += 1;
    } else {
        for (idx, clip) in video_clips.iter().enumerate() {
            let safe_rel = &clip.asset_rel_path;
            args.push("-i".to_string());
            args.push(safe_rel.clone());
            let in_s = (clip.in_ms as f64) / 1000.0;
            let clip_d = (clip.duration_ms.max(100) as f64) / 1000.0;
            let speed = clip.speed.clamp(0.01, 100.0);
            let opacity = clip.opacity.clamp(0.0, 1.0);
            let lbl = format!("v{idx}");
            filter_parts.push(format!(
                "[{input_idx}:v]trim=start={in_s:.3}:duration={:.3},setpts=(PTS-STARTPTS)/{speed:.4},fps={fps:.3},scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,format=rgba,colorchannelmixer=aa={opacity:.3}[{lbl}]",
                clip_d * speed
            ));
            video_labels.push(format!("[{lbl}]"));
            input_idx += 1;
        }
    }

    let mut current_v = if video_labels.len() == 1 {
        video_labels[0].clone()
    } else {
        let mut prev = video_labels[0].clone();
        for (i, next) in video_labels.iter().enumerate().skip(1) {
            let clip = video_clips[i];
            let offset_s = (clip.start_ms as f64) / 1000.0;
            let out_lbl = format!("[vmix{i}]");
            if clip.transition_in.as_deref() == Some("cross_dissolve") && offset_s > 0.25 {
                let fade_d = 0.5_f64.min(offset_s);
                filter_parts.push(format!(
                    "{prev}{next}xfade=transition=fade:duration={fade_d:.3}:offset={:.3}{out_lbl}",
                    offset_s - fade_d
                ));
            } else {
                let shifted = format!("[vshift{i}]");
                filter_parts.push(format!(
                    "{next}setpts=PTS+{offset_s:.3}/TB{shifted}"
                ));
                filter_parts.push(format!(
                    "{prev}{shifted}overlay=eof_action=pass:shortest=0{out_lbl}"
                ));
            }
            prev = out_lbl;
        }
        prev
    };

    if let Some(lut) = lut_path {
        let esc = escape_ffmpeg_filter_path(&lut);
        filter_parts.push(format!("{current_v}lut3d=file='{esc}'[vlut]"));
        current_v = "[vlut]".to_string();
    }
    if let Some(sub) = caption_path {
        let esc = escape_ffmpeg_filter_path(&sub);
        let filter_name = if sub.to_ascii_lowercase().ends_with(".ass") {
            "ass"
        } else {
            "subtitles"
        };
        filter_parts.push(format!("{current_v}{filter_name}='{esc}'[vsub]"));
        current_v = "[vsub]".to_string();
    }
    filter_parts.push(format!("{current_v}format=yuv420p[vout]"));

    for (idx, clip) in audio_clips.iter().enumerate() {
        args.push("-i".to_string());
        args.push(clip.asset_rel_path.clone());
        let in_s = (clip.in_ms as f64) / 1000.0;
        let clip_d = (clip.duration_ms.max(50) as f64) / 1000.0;
        let delay_ms = clip.start_ms;
        let gain_db = clip.gain_db.clamp(-60.0, 24.0);
        let lbl = format!("a{idx}");
        filter_parts.push(format!(
            "[{input_idx}:a]atrim=start={in_s:.3}:duration={clip_d:.3},asetpts=PTS-STARTPTS,volume={gain_db:.2}dB,adelay={delay_ms}|{delay_ms}[{lbl}]"
        ));
        audio_labels.push(format!("[{lbl}]"));
        input_idx += 1;
    }

    let has_audio = !audio_labels.is_empty();
    if has_audio {
        let inputs = audio_labels.join("");
        filter_parts.push(format!(
            "{inputs}amix=inputs={}:normalize=0,loudnorm=I=-14:TP=-1.0:LRA=11[aout]",
            audio_labels.len()
        ));
    }

    args.push("-filter_complex".to_string());
    args.push(filter_parts.join(";"));
    args.push("-map".to_string());
    args.push("[vout]".to_string());
    if has_audio {
        args.push("-map".to_string());
        args.push("[aout]".to_string());
    }

    args.push("-r".to_string());
    args.push(format!("{fps:.3}"));
    match output_format {
        "webm" => {
            args.extend([
                "-c:v".to_string(),
                "libvpx-vp9".to_string(),
                "-crf".to_string(),
                "30".to_string(),
                "-b:v".to_string(),
                "0".to_string(),
            ]);
            if has_audio {
                args.extend([
                    "-c:a".to_string(),
                    "libopus".to_string(),
                    "-b:a".to_string(),
                    "128k".to_string(),
                ]);
            }
        }
        "mov" => {
            args.extend([
                "-c:v".to_string(),
                "prores_ks".to_string(),
                "-profile:v".to_string(),
                "3".to_string(),
                "-pix_fmt".to_string(),
                "yuv422p10le".to_string(),
            ]);
            if has_audio {
                args.extend(["-c:a".to_string(), "pcm_s16le".to_string()]);
            }
        }
        _ => {
            args.extend([
                "-c:v".to_string(),
                "libx264".to_string(),
                "-preset".to_string(),
                "medium".to_string(),
                "-crf".to_string(),
                "18".to_string(),
                "-pix_fmt".to_string(),
                "yuv420p".to_string(),
                "-movflags".to_string(),
                "+faststart".to_string(),
            ]);
            if has_audio {
                args.extend([
                    "-c:a".to_string(),
                    "aac".to_string(),
                    "-b:a".to_string(),
                    "192k".to_string(),
                    "-ar".to_string(),
                    "48000".to_string(),
                ]);
            }
        }
    }
    args.push("-t".to_string());
    args.push(format!("{dur_s:.3}"));
    args.push(output_rel_path.to_string());
    Ok(args)
}

fn escape_ffmpeg_filter_path(path: &str) -> String {
    path.replace('\\', "\\\\")
        .replace(':', "\\:")
        .replace('\'', "\\'")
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
        assert!(plan.command_args.iter().any(|a| a == "-filter_complex"));

        let rich_tl = r#"{
            "id": "trailer",
            "fps": 30,
            "duration_ms": 5000,
            "tracks": [
                {
                    "id": "v1",
                    "kind": "video",
                    "name": "Main",
                    "clips": [
                        { "id": "c1", "asset_rel_path": "assets/video/a.mp4", "start_ms": 0, "duration_ms": 2500 },
                        { "id": "c2", "asset_rel_path": "assets/video/b.mp4", "start_ms": 2500, "duration_ms": 2500, "transition_in": "cross_dissolve" }
                    ]
                },
                {
                    "id": "a1",
                    "kind": "audio",
                    "name": "VO",
                    "clips": [
                        { "id": "vo1", "asset_rel_path": "assets/audio/vo.wav", "start_ms": 500, "duration_ms": 3000, "gain_db": -1.5 }
                    ]
                }
            ]
        }"#;
        let rich_plan = engine
            .check_ffmpeg_render_plan(&project.id, rich_tl, "mp4")
            .unwrap();
        let joined = rich_plan.command_args.join(" ");
        assert!(joined.contains("xfade=transition=fade"));
        assert!(joined.contains("loudnorm=I=-14:TP=-1.0:LRA=11"));
        assert!(joined.contains("-c:v libx264"));
    }
}
