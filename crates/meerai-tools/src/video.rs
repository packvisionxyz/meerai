use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use base64::Engine as _;
use meerai_core::ToolImage;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::process::Command;

pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "webm", "mov", "mkv", "m4v", "avi"];
pub const DEFAULT_VIDEO_MAX_FRAMES: usize = 6;
pub const MAX_VIDEO_FRAMES_CAP: usize = 8;
pub const DEFAULT_VIDEO_MAX_WIDTH: u32 = 960;
pub const MIN_VIDEO_MAX_WIDTH: u32 = 256;
pub const MAX_VIDEO_MAX_WIDTH: u32 = 1280;

const MAX_VIDEO_FRAME_BYTES: usize = 2 * 1024 * 1024;
const FFPROBE_TIMEOUT: Duration = Duration::from_secs(10);
const FFMPEG_FRAME_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct VideoInspectRequest {
    pub start_sec: Option<f64>,
    pub end_sec: Option<f64>,
    pub max_frames: Option<usize>,
    pub max_width: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInspectReport {
    pub path: String,
    pub file_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_codec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pixel_format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_codec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_sample_rate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_channels: Option<u32>,
    pub ffprobe_available: bool,
    pub frame_timestamps_sec: Vec<f64>,
    pub frames_extracted: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VideoInspectOutput {
    pub report: VideoInspectReport,
    pub images: Vec<ToolImage>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct FfprobeMetadata {
    format: Option<String>,
    duration_sec: Option<f64>,
    has_video_stream: bool,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f64>,
    video_codec: Option<String>,
    pixel_format: Option<String>,
    audio_codec: Option<String>,
    audio_sample_rate: Option<u32>,
    audio_channels: Option<u32>,
}

pub fn is_video_path(path: &Path) -> bool {
    path.extension().and_then(OsStr::to_str).is_some_and(|ext| {
        let lower = ext.to_ascii_lowercase();
        VIDEO_EXTENSIONS.contains(&lower.as_str())
    })
}

fn executable_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

fn find_exe_in_path_list(exe: &str, path_value: &OsStr) -> Option<PathBuf> {
    for dir in std::env::split_paths(path_value) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn resolve_media_binary(
    name: &str,
    workspace_root: &Path,
    injected_path_env: Option<&str>,
) -> Option<PathBuf> {
    let exe = executable_name(name);
    let local = workspace_root.join(".meerai").join("bin").join(&exe);
    if local.is_file() {
        return Some(local);
    }
    if let Some(injected) = injected_path_env
        && let Some(found) = find_exe_in_path_list(&exe, OsStr::new(injected))
    {
        return Some(found);
    }
    std::env::var_os("PATH").and_then(|path| find_exe_in_path_list(&exe, &path))
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

fn parse_rational_fps(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((num_s, den_s)) = trimmed.split_once('/') {
        let num: f64 = num_s.trim().parse().ok()?;
        let den: f64 = den_s.trim().parse().ok()?;
        if den <= 0.0 || !num.is_finite() || !den.is_finite() || num <= 0.0 {
            return None;
        }
        return Some(round3(num / den));
    }
    let val: f64 = trimmed.parse().ok()?;
    (val.is_finite() && val > 0.0).then(|| round3(val))
}

fn parse_f64_field(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(n)) => n.as_f64().filter(|v| v.is_finite()),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        _ => None,
    }
}

fn parse_u32_field(value: Option<&Value>) -> Option<u32> {
    match value {
        Some(Value::Number(n)) => n.as_u64().and_then(|v| u32::try_from(v).ok()),
        Some(Value::String(s)) => s.trim().parse::<u32>().ok(),
        _ => None,
    }
}

fn parse_ffprobe_json(raw: &[u8]) -> Result<FfprobeMetadata, String> {
    let value: Value =
        serde_json::from_slice(raw).map_err(|err| format!("invalid ffprobe JSON: {err}"))?;
    let mut meta = FfprobeMetadata::default();
    if let Some(fmt) = value.get("format") {
        meta.format = fmt
            .get("format_name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        meta.duration_sec = parse_f64_field(fmt.get("duration")).filter(|d| *d >= 0.0);
    }
    if let Some(streams) = value.get("streams").and_then(Value::as_array) {
        for stream in streams {
            let codec_type = stream
                .get("codec_type")
                .and_then(Value::as_str)
                .unwrap_or("");
            if codec_type == "video" && !meta.has_video_stream {
                meta.has_video_stream = true;
                meta.video_codec = stream
                    .get("codec_name")
                    .and_then(Value::as_str)
                    .map(String::from);
                meta.width = parse_u32_field(stream.get("width"));
                meta.height = parse_u32_field(stream.get("height"));
                meta.pixel_format = stream
                    .get("pix_fmt")
                    .and_then(Value::as_str)
                    .map(String::from);
                meta.fps = stream
                    .get("avg_frame_rate")
                    .and_then(Value::as_str)
                    .and_then(parse_rational_fps)
                    .or_else(|| {
                        stream
                            .get("r_frame_rate")
                            .and_then(Value::as_str)
                            .and_then(parse_rational_fps)
                    });
                if meta.duration_sec.is_none() {
                    meta.duration_sec =
                        parse_f64_field(stream.get("duration")).filter(|d| *d >= 0.0);
                }
            } else if codec_type == "audio" && meta.audio_codec.is_none() {
                meta.audio_codec = stream
                    .get("codec_name")
                    .and_then(Value::as_str)
                    .map(String::from);
                meta.audio_sample_rate = parse_u32_field(stream.get("sample_rate"));
                meta.audio_channels = parse_u32_field(stream.get("channels"));
            }
        }
    }
    Ok(meta)
}

pub fn compute_sample_timestamps(
    duration_sec: Option<f64>,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
    max_frames: usize,
) -> Result<Vec<f64>, String> {
    if let Some(s) = start_sec
        && (!s.is_finite() || s < 0.0)
    {
        return Err("start_sec must be a finite number >= 0".to_string());
    }
    if let Some(e) = end_sec
        && (!e.is_finite() || e < 0.0)
    {
        return Err("end_sec must be a finite number >= 0".to_string());
    }
    let count = max_frames.clamp(1, MAX_VIDEO_FRAMES_CAP);
    let start = start_sec.unwrap_or(0.0);
    if let Some(end) = end_sec
        && end <= start
    {
        return Err("end_sec must be greater than start_sec".to_string());
    }
    let known_duration = duration_sec.filter(|d| d.is_finite() && *d > 0.0);
    if let Some(dur) = known_duration
        && start > dur
    {
        return Err(format!(
            "start_sec ({start:.3}) exceeds video duration ({dur:.3}s)"
        ));
    }
    let effective_end = match (known_duration, end_sec) {
        (Some(dur), Some(end)) => Some(end.min(dur)),
        (Some(dur), None) => Some(dur),
        (None, Some(end)) => Some(end),
        (None, None) => None,
    };
    let Some(end) = effective_end else {
        return Ok(vec![round3(start)]);
    };
    if end <= start + 0.05 || count == 1 {
        return Ok(vec![round3(start)]);
    }
    let end_sample = if end - start > 0.25 {
        (end - 0.1).max(start)
    } else {
        end
    };
    let span = end_sample - start;
    if span <= 0.0 {
        return Ok(vec![round3(start)]);
    }
    let denom = (count - 1) as f64;
    Ok((0..count)
        .map(|idx| round3(start + span * (idx as f64 / denom)))
        .collect())
}

fn is_valid_jpeg(bytes: &[u8]) -> bool {
    bytes.len() >= 3 && bytes[..3] == [0xFF, 0xD8, 0xFF]
}

async fn run_ffprobe(ffprobe_bin: &Path, target: &Path) -> Result<FfprobeMetadata, String> {
    let mut cmd = Command::new(ffprobe_bin);
    cmd.args([
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
    ])
    .arg(target)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    crate::code::shell::scrub_command_env(&mut cmd, &[]);
    let output = tokio::time::timeout(FFPROBE_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "ffprobe timed out".to_string())?
        .map_err(|err| format!("failed to run ffprobe: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffprobe failed: {}", stderr.trim()));
    }
    parse_ffprobe_json(&output.stdout)
}

async fn extract_frame_jpeg(
    ffmpeg_bin: &Path,
    target: &Path,
    timestamp_sec: f64,
    max_width: u32,
) -> Result<Vec<u8>, String> {
    let ts_arg = format!("{timestamp_sec:.3}");
    let filter_arg = format!("scale='min({max_width},iw)':-2");
    let mut cmd = Command::new(ffmpeg_bin);
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-ss"])
        .arg(&ts_arg)
        .arg("-i")
        .arg(target)
        .args(["-frames:v", "1", "-vf"])
        .arg(&filter_arg)
        .args([
            "-q:v",
            "4",
            "-f",
            "image2pipe",
            "-vcodec",
            "mjpeg",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    crate::code::shell::scrub_command_env(&mut cmd, &[]);
    let output = tokio::time::timeout(FFMPEG_FRAME_TIMEOUT, cmd.output())
        .await
        .map_err(|_| format!("ffmpeg frame extraction timed out at {timestamp_sec:.3}s"))?
        .map_err(|err| format!("failed to run ffmpeg: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "ffmpeg failed at {timestamp_sec:.3}s: {}",
            stderr.trim()
        ));
    }
    if output.stdout.len() > MAX_VIDEO_FRAME_BYTES {
        return Err(format!(
            "extracted frame at {timestamp_sec:.3}s exceeded {MAX_VIDEO_FRAME_BYTES} bytes"
        ));
    }
    if !is_valid_jpeg(&output.stdout) {
        return Err(format!(
            "ffmpeg returned invalid JPEG output at {timestamp_sec:.3}s"
        ));
    }
    Ok(output.stdout)
}

pub async fn inspect_video_file(
    canonical_path: &Path,
    display_path: &str,
    workspace_root: &Path,
    injected_path_env: Option<&str>,
    req: VideoInspectRequest,
) -> Result<VideoInspectOutput, String> {
    let ffmpeg_bin = resolve_media_binary("ffmpeg", workspace_root, injected_path_env).ok_or_else(
        || {
            "ffmpeg is not installed in .meerai/bin or PATH. In Studio, request it via studio_request_permission(kind=\"binary\", target=\"ffmpeg\").".to_string()
        },
    )?;
    let file_bytes = tokio::fs::metadata(canonical_path)
        .await
        .map_err(|err| format!("cannot inspect {display_path}: {err}"))?
        .len();

    let ffprobe_bin = resolve_media_binary("ffprobe", workspace_root, injected_path_env);
    let (ffprobe_available, meta, mut note) = match ffprobe_bin {
        Some(bin) => match run_ffprobe(&bin, canonical_path).await {
            Ok(meta) => (true, meta, None),
            Err(err) => (
                true,
                FfprobeMetadata {
                    has_video_stream: true,
                    ..FfprobeMetadata::default()
                },
                Some(err),
            ),
        },
        None => (
            false,
            FfprobeMetadata {
                has_video_stream: true,
                ..FfprobeMetadata::default()
            },
            Some("ffprobe not installed; sampled first frame only when duration is unknown. In Studio, request it via studio_request_permission(kind=\"binary\", target=\"ffprobe\").".to_string()),
        ),
    };

    if ffprobe_available && !meta.has_video_stream && note.is_none() {
        return Ok(VideoInspectOutput {
            report: VideoInspectReport {
                path: display_path.to_string(),
                file_bytes,
                format: meta.format,
                duration_sec: meta.duration_sec,
                width: None,
                height: None,
                fps: None,
                video_codec: None,
                pixel_format: None,
                audio_codec: meta.audio_codec,
                audio_sample_rate: meta.audio_sample_rate,
                audio_channels: meta.audio_channels,
                ffprobe_available,
                frame_timestamps_sec: Vec::new(),
                frames_extracted: 0,
                note: Some("No video stream found; metadata only.".to_string()),
            },
            images: Vec::new(),
        });
    }

    let max_frames = req.max_frames.unwrap_or(DEFAULT_VIDEO_MAX_FRAMES);
    let timestamps =
        compute_sample_timestamps(meta.duration_sec, req.start_sec, req.end_sec, max_frames)?;
    let max_width = req
        .max_width
        .unwrap_or(DEFAULT_VIDEO_MAX_WIDTH)
        .clamp(MIN_VIDEO_MAX_WIDTH, MAX_VIDEO_MAX_WIDTH);
    let stem = canonical_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "frame".to_string());

    let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(4));
    let mut set = tokio::task::JoinSet::new();
    for (idx, ts) in timestamps.into_iter().enumerate() {
        let ffmpeg_bin = ffmpeg_bin.clone();
        let path = canonical_path.to_path_buf();
        let stem = stem.clone();
        let sem = std::sync::Arc::clone(&semaphore);
        set.spawn(async move {
            let Ok(_permit) = sem.acquire_owned().await else {
                return (idx, ts, Err("video frame extraction cancelled".to_string()));
            };
            let res = extract_frame_jpeg(&ffmpeg_bin, &path, ts, max_width)
                .await
                .map(|bytes| {
                    let data_base64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    ToolImage {
                        mime_type: "image/jpeg".to_string(),
                        data_base64,
                        name: Some(format!("{stem}@{ts:.2}s.jpg")),
                    }
                });
            (idx, ts, res)
        });
    }
    let mut frames = Vec::new();
    let mut last_err = None;
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((idx, ts, Ok(img))) => frames.push((idx, ts, img)),
            Ok((_, _, Err(err))) => last_err = Some(err),
            Err(err) => last_err = Some(format!("video frame task failed: {err}")),
        }
    }
    frames.sort_by_key(|(idx, _, _)| *idx);
    let mut images = Vec::with_capacity(frames.len());
    let mut extracted_timestamps = Vec::with_capacity(frames.len());
    for (_, ts, img) in frames {
        images.push(img);
        extracted_timestamps.push(ts);
    }

    if images.is_empty() {
        return Err(last_err.unwrap_or_else(|| "no frames could be extracted".to_string()));
    }
    if let Some(err) = last_err {
        note = Some(match note {
            Some(prev) => format!("{prev}; {err}"),
            None => err,
        });
    }

    let frames_extracted = images.len();
    Ok(VideoInspectOutput {
        report: VideoInspectReport {
            path: display_path.to_string(),
            file_bytes,
            format: meta.format,
            duration_sec: meta.duration_sec,
            width: meta.width,
            height: meta.height,
            fps: meta.fps,
            video_codec: meta.video_codec,
            pixel_format: meta.pixel_format,
            audio_codec: meta.audio_codec,
            audio_sample_rate: meta.audio_sample_rate,
            audio_channels: meta.audio_channels,
            ffprobe_available,
            frame_timestamps_sec: extracted_timestamps,
            frames_extracted,
            note,
        },
        images,
    })
}
