use std::fs;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use meerai_studio_core::kernel::sha256_hex;
use meerai_studio_core::qa::render_contact_sheet_rgba8;
use meerai_studio_core::timeline::{
    TimelineDocument, TimelineStructureAudit, TimelineTrackKind, audit_timeline_structure,
    parse_timeline,
};
use meerai_studio_core::video::{
    AspectRatio, PoseGuideAuditReport, ReframeReport, audit_pose_guide, otio_json_to_timeline,
    parse_dotlottie_sm, parse_motion_comp, parse_pose_guide, parse_srt, pose_frame_count,
    reframe_motion_comp, render_ass, render_pose_guide_frame_rgba8,
    render_protective_mask_frame_rgba8, render_srt, render_vtt, scaffold_motion_canvas_ts,
    scaffold_remotion_tsx, step_dotlottie_sm, timeline_to_otio_json,
};
use meerai_studio_render::encode_rgba8_png;

use crate::binaries::{find_binary_spec, resolve_binary_status, studio_project_tmp_dir};
use crate::engine::StudioEngine;
use crate::error::StudioError;
use crate::indexer::resolve_safe_path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleFormat {
    Srt,
    Vtt,
    Ass,
}

impl SubtitleFormat {
    pub fn parse(raw: &str) -> Result<Self, StudioError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "srt" => Ok(Self::Srt),
            "vtt" => Ok(Self::Vtt),
            "ass" => Ok(Self::Ass),
            other => Err(StudioError::InvalidInput(format!(
                "unsupported subtitle format: {other}"
            ))),
        }
    }
}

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineProjectAuditReport {
    pub pass: bool,
    pub structure: TimelineStructureAudit,
    pub missing_assets: Vec<String>,
    pub caption_warnings: Vec<String>,
    pub ffmpeg_available: bool,
    pub ffmpeg_command_args: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoseGuideRenderOutput {
    pub audit: PoseGuideAuditReport,
    pub spec_rel_path: String,
    pub contact_sheet_rel_path: String,
    pub mask_preview_rel_paths: Vec<String>,
    pub pose_mp4_rel_path: Option<String>,
    pub mask_mp4_rel_paths: Vec<String>,
    pub ffmpeg_available: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PoseGuideRenderResult {
    pub output: PoseGuideRenderOutput,
    pub contact_sheet_png: Option<Vec<u8>>,
    pub mask_preview_pngs: Vec<Vec<u8>>,
}

impl StudioEngine {
    pub fn audit_project_timeline(
        &self,
        project_id: &str,
        workspace_root: Option<&Path>,
        raw_timeline: &str,
        output_format: &str,
    ) -> Result<TimelineProjectAuditReport, StudioError> {
        let project = self.get_project(project_id)?;
        let doc = parse_timeline(raw_timeline)?;
        let fmt = normalize_video_format(output_format)?;
        let root = workspace_root
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(&project.root_path));
        let root_str = root.to_string_lossy();
        let structure = audit_timeline_structure(&doc);
        let mut missing_assets = Vec::new();
        let mut caption_warnings = Vec::new();

        for rel in &structure.referenced_assets {
            match resolve_safe_path(&root_str, rel) {
                Ok(safe) if safe.path.is_file() => {
                    if rel.to_ascii_lowercase().ends_with(".srt")
                        && let Ok(srt_raw) = fs::read_to_string(&safe.path)
                        && let Ok(cues) = parse_srt(&srt_raw)
                    {
                        for pair in cues.windows(2) {
                            if pair[0].end_ms > pair[1].start_ms {
                                caption_warnings.push(format!(
                                    "overlapping SRT cues: {}ms > {}ms",
                                    pair[0].end_ms, pair[1].start_ms
                                ));
                            }
                        }
                        for cue in &cues {
                            let dur_s = (cue.end_ms.saturating_sub(cue.start_ms) as f64) / 1000.0;
                            if dur_s > 0.05 {
                                let cps = cue.text.chars().count() as f64 / dur_s;
                                if cps > 22.0 {
                                    caption_warnings.push(format!(
                                        "SRT cue reading speed {cps:.1} chars/s (> 22.0)"
                                    ));
                                }
                            }
                        }
                    }
                }
                _ => missing_assets.push(rel.clone()),
            }
        }
        let default_out = format!("studio/renders/{}.{fmt}", sanitize_render_stem(&doc.id));
        let ffmpeg_command_args = build_ffmpeg_timeline_args(root, &doc, &default_out, &fmt)?;
        let ffmpeg_available = resolve_ffmpeg_executable(root, self.data_dir()).is_some();
        let pass = structure.pass && missing_assets.is_empty();
        Ok(TimelineProjectAuditReport {
            pass,
            structure,
            missing_assets,
            caption_warnings,
            ffmpeg_available,
            ffmpeg_command_args,
        })
    }

    pub fn render_pose_guide_assets(
        &self,
        project_id: &str,
        workspace_root: Option<&Path>,
        raw_spec: &str,
        output_dir: Option<&str>,
        sample_frames: u32,
        encode_mp4: bool,
    ) -> Result<PoseGuideRenderResult, StudioError> {
        let project = self.get_project(project_id)?;
        let spec = parse_pose_guide(raw_spec)?;
        let audit = audit_pose_guide(&spec);
        let root = workspace_root
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(&project.root_path));
        let root_str = root.to_string_lossy();
        let stem = sanitize_render_stem(&spec.id);
        let out_dir_rel = output_dir
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.trim_end_matches('/').to_string())
            .unwrap_or_else(|| format!("assets/video/guides/{stem}"));
        validate_output_rel_path(&out_dir_rel)?;
        let full_out_dir = root.join(&out_dir_rel);
        fs::create_dir_all(&full_out_dir)?;

        let spec_rel_path = format!("{out_dir_rel}/pose_guide.json");
        let spec_json = serde_json::to_string_pretty(&spec)
            .map_err(|e| StudioError::Internal(e.to_string()))?;
        let spec_full = root.join(&spec_rel_path);
        fs::write(&spec_full, spec_json.as_bytes())?;

        let frame_count = pose_frame_count(&spec);
        let samples = sample_frames.clamp(4, 8).min(frame_count.max(1));
        let cell_h = 288u32;
        let cell_w = ((cell_h as f64 * (spec.width as f64 / spec.height.max(1) as f64)).round()
            as u32)
            .clamp(96, 320);

        let mut sheet_frames = Vec::with_capacity(samples as usize);
        for i in 0..samples {
            let f_idx = if samples <= 1 {
                0
            } else {
                (((i as f64 / (samples - 1) as f64) * (frame_count.saturating_sub(1) as f64))
                    .round() as u32)
                    .min(frame_count.saturating_sub(1))
            };
            let (fw, fh, rgba) = render_pose_guide_frame_rgba8(&spec, f_idx, cell_w, cell_h);
            sheet_frames.push((format!("F{f_idx}"), fw, fh, rgba));
        }
        let cols = if samples <= 4 { samples } else { 4 };
        let banner = format!(
            "POSE {}  {}X{}  {}FPS  RATIO {:.2}",
            stem.to_ascii_uppercase(),
            spec.width,
            spec.height,
            spec.fps.round() as u32,
            audit.head_to_shoulder_ratio
        );
        let (sw, sh, sheet_rgba) =
            render_contact_sheet_rgba8(&sheet_frames, cols, cell_w, cell_h, Some(&banner))?;
        let contact_sheet_png = encode_rgba8_png(sw, sh, &sheet_rgba);
        let contact_sheet_rel_path = format!("{out_dir_rel}/pose_contact_sheet.png");
        fs::write(root.join(&contact_sheet_rel_path), &contact_sheet_png)?;

        let mut mask_preview_rel_paths = Vec::new();
        let mut mask_preview_pngs = Vec::new();
        for mw in &spec.mask_windows {
            let mw_stem = sanitize_render_stem(&mw.id);
            let mid_f = mw
                .start_frame
                .saturating_add(mw.end_frame)
                .saturating_div(2)
                .min(frame_count.saturating_sub(1));
            let (mw_w, mw_h, mask_rgba) =
                render_protective_mask_frame_rgba8(&spec, mw, mid_f, cell_w, cell_h);
            let mask_png = encode_rgba8_png(mw_w, mw_h, &mask_rgba);
            let rel = format!("{out_dir_rel}/{mw_stem}_mask_preview.png");
            fs::write(root.join(&rel), &mask_png)?;
            mask_preview_rel_paths.push(rel);
            mask_preview_pngs.push(mask_png);
        }

        let ffmpeg_bin = resolve_ffmpeg_executable(root, self.data_dir());
        let ffmpeg_available = ffmpeg_bin.is_some();
        let mut pose_mp4_rel_path = None;
        let mut mask_mp4_rel_paths = Vec::new();

        if encode_mp4 && let Some(ffmpeg) = ffmpeg_bin.as_deref() {
            let tmp_root = studio_project_tmp_dir(root).join(format!("pose_{stem}"));
            let _ = fs::remove_dir_all(&tmp_root);
            let pose_dir = tmp_root.join("pose");
            fs::create_dir_all(&pose_dir)?;
            let enc_w = ((spec.width.min(896)) / 2) * 2;
            let enc_h = ((spec.height.min(1024)) / 2) * 2;
            for f in 0..frame_count {
                let (fw, fh, rgba) = render_pose_guide_frame_rgba8(&spec, f, enc_w, enc_h);
                let png = encode_rgba8_png(fw, fh, &rgba);
                fs::write(pose_dir.join(format!("f_{f:04}.png")), png)?;
            }
            let pose_rel = format!("{out_dir_rel}/pose.mp4");
            if let Ok(safe_pose) = resolve_safe_path(&root_str, &pose_rel) {
                let fps_arg = format!("{:.3}", spec.fps);
                let status = Command::new(ffmpeg)
                    .args(["-nostdin", "-y", "-framerate", &fps_arg, "-i"])
                    .arg(pose_dir.join("f_%04d.png"))
                    .args([
                        "-c:v",
                        "libx264",
                        "-pix_fmt",
                        "yuv420p",
                        "-movflags",
                        "+faststart",
                    ])
                    .arg(&safe_pose.path)
                    .current_dir(root)
                    .output();
                if status.is_ok_and(|o| o.status.success()) {
                    pose_mp4_rel_path = Some(pose_rel);
                }
            }
            for mw in &spec.mask_windows {
                let mw_stem = sanitize_render_stem(&mw.id);
                let m_dir = tmp_root.join(format!("mask_{mw_stem}"));
                fs::create_dir_all(&m_dir)?;
                for f in 0..frame_count {
                    let (fw, fh, rgba) =
                        render_protective_mask_frame_rgba8(&spec, mw, f, enc_w, enc_h);
                    let png = encode_rgba8_png(fw, fh, &rgba);
                    fs::write(m_dir.join(format!("f_{f:04}.png")), png)?;
                }
                let m_rel = format!("{out_dir_rel}/{mw_stem}_mask.mp4");
                if let Ok(safe_m) = resolve_safe_path(&root_str, &m_rel) {
                    let fps_arg = format!("{:.3}", spec.fps);
                    let status = Command::new(ffmpeg)
                        .args(["-nostdin", "-y", "-framerate", &fps_arg, "-i"])
                        .arg(m_dir.join("f_%04d.png"))
                        .args([
                            "-c:v",
                            "libx264",
                            "-pix_fmt",
                            "yuv420p",
                            "-movflags",
                            "+faststart",
                        ])
                        .arg(&safe_m.path)
                        .current_dir(root)
                        .output();
                    if status.is_ok_and(|o| o.status.success()) {
                        mask_mp4_rel_paths.push(m_rel);
                    }
                }
            }
            let _ = fs::remove_dir_all(&tmp_root);
        }

        let _ = self.reindex_project(project_id);
        Ok(PoseGuideRenderResult {
            output: PoseGuideRenderOutput {
                audit,
                spec_rel_path,
                contact_sheet_rel_path,
                mask_preview_rel_paths,
                pose_mp4_rel_path,
                mask_mp4_rel_paths,
                ffmpeg_available,
            },
            contact_sheet_png: Some(contact_sheet_png),
            mask_preview_pngs,
        })
    }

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
        match SubtitleFormat::parse(format)? {
            SubtitleFormat::Srt => Ok(render_srt(&cues)),
            SubtitleFormat::Vtt => Ok(render_vtt(&cues)),
            SubtitleFormat::Ass => Ok(render_ass(&cues)),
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

    let mut args = vec!["-nostdin".to_string(), "-y".to_string()];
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
        args.push(format!(
            "color=c=#0c0e13:s={width}x{height}:d={dur_s:.3}:r={fps:.3}"
        ));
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
                filter_parts.push(format!("{next}setpts=PTS+{offset_s:.3}/TB{shifted}"));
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
                "-colorspace".to_string(),
                "bt709".to_string(),
                "-color_primaries".to_string(),
                "bt709".to_string(),
                "-color_trc".to_string(),
                "bt709".to_string(),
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
