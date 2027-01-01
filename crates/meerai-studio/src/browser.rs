use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use meerai_store::{NewStudioSnapshot, StudioSnapshotSource};
use meerai_studio_core::kernel::{STUDIO_RENDERS_DIR, sha256_hex};
use meerai_studio_core::sprite::inspect_png_header;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, Command};
use tokio::task::JoinHandle;

use crate::engine::StudioEngine;
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

const CFT_VERSIONS_URL: &str = "https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json";
const MAX_WS_MESSAGE_BYTES: usize = 32 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_CAMERAS: usize = 8;
const MAX_STEP_TICKS: u32 = 600;
const MAX_ACTIONS: usize = 32;
const MAX_EVAL_EXPRESSION_BYTES: usize = 8 * 1024;
const MAX_EVAL_RESULT_BYTES: usize = 16 * 1024;
const MAX_DIAGNOSTIC_ITEMS: usize = 100;
const STATIC_REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const EPHEMERAL_PROBE_REL_DIR: &str = ".meerai/tmp/qa_probe";
const STDERR_READY_TIMEOUT: Duration = Duration::from_secs(15);
const CDP_CMD_TIMEOUT: Duration = Duration::from_secs(15);
const LOAD_EVENT_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioBrowserSource {
    Env,
    Managed,
    System,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioBrowserStatus {
    pub available: bool,
    pub source: StudioBrowserSource,
    pub binary_path: Option<String>,
    pub platform: String,
    pub managed_dir: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StudioBrowserCaptureStorage {
    None,
    EphemeralTmp,
    ProjectRenders,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioPointerButton {
    #[default]
    Left,
    Middle,
    Right,
}

impl StudioPointerButton {
    fn as_cdp(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Middle => "middle",
            Self::Right => "right",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StudioBrowserAction {
    Click {
        #[serde(default)]
        selector: Option<String>,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
        #[serde(default)]
        button: StudioPointerButton,
    },
    Tap {
        #[serde(default)]
        selector: Option<String>,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
    },
    Key {
        key: String,
        #[serde(default)]
        code: Option<String>,
        #[serde(default)]
        hold_ms: Option<u64>,
    },
    Wait {
        ms: u64,
    },
    SetCamera {
        camera: String,
    },
    Step {
        ticks: u32,
        #[serde(default)]
        dt_sec: Option<f64>,
    },
    Eval {
        expression: String,
    },
}

impl StudioBrowserAction {
    fn kind_name(&self) -> &'static str {
        match self {
            Self::Click { .. } => "click",
            Self::Tap { .. } => "tap",
            Self::Key { .. } => "key",
            Self::Wait { .. } => "wait",
            Self::SetCamera { .. } => "set_camera",
            Self::Step { .. } => "step",
            Self::Eval { .. } => "eval",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioBrowserActionResult {
    pub index: usize,
    pub action: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioBrowserProbeRequest {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub static_dir: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_wait_ms")]
    pub wait_ms: u64,
    #[serde(default)]
    pub cameras: Vec<String>,
    #[serde(default)]
    pub step_ticks: u32,
    #[serde(default = "default_step_dt")]
    pub step_dt_sec: f64,
    #[serde(default)]
    pub actions: Vec<StudioBrowserAction>,
    #[serde(default)]
    pub save_snapshots: bool,
    #[serde(default)]
    pub save_ephemeral: bool,
    #[serde(default)]
    pub asset_id: Option<String>,
    #[serde(default)]
    pub device_scale_factor: Option<f64>,
    #[serde(default)]
    pub mobile: bool,
    #[serde(default)]
    pub burst_frames: u32,
    #[serde(default)]
    pub measure_frame_times_ms: u32,
    #[serde(default)]
    pub target_fps: Option<f64>,
    #[serde(default)]
    pub attach_images: Option<bool>,
    #[serde(default)]
    pub contact_sheet: Option<bool>,
    #[serde(default)]
    pub filmstrip_frames: u32,
    #[serde(default)]
    pub filmstrip_step_ticks: u32,
    #[serde(default)]
    pub onion_skin: Option<bool>,
    #[serde(default)]
    pub grid_overlay: bool,
    #[serde(default)]
    pub capture_audio_ms: u32,
}

fn default_width() -> u32 {
    1280
}
fn default_height() -> u32 {
    720
}
fn default_wait_ms() -> u64 {
    1000
}
fn default_step_dt() -> f64 {
    1.0 / 60.0
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioBrowserDomMetrics {
    pub text_length: u64,
    pub broken_images: u64,
    pub missing_alt_count: u64,
    pub small_touch_targets: u64,
    pub overflow_x: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioBrowserCapture {
    pub camera: String,
    pub width_px: u32,
    pub height_px: u32,
    pub png_bytes: usize,
    pub content_sha256: String,
    pub snapshot_id: Option<String>,
    pub image_rel_path: Option<String>,
    pub title: String,
    pub ready_state: String,
    pub canvas_count: u64,
    pub canvas_width: u64,
    pub canvas_height: u64,
    pub studio_state: Option<Value>,
    pub dom_metrics: StudioBrowserDomMetrics,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_health: Option<meerai_studio_core::qa::PixelHealthReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_audit: Option<meerai_studio_core::qa::SpatialSceneReport>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioBrowserFilmstripReport {
    pub frame_count: usize,
    pub step_ticks: u32,
    pub loop_seam_delta: f64,
    pub static_frame_ratio: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_sheet_rel_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onion_skin_rel_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioBrowserProbeReport {
    pub url: String,
    pub browser_path: String,
    pub browser_source: StudioBrowserSource,
    pub console_errors: Vec<String>,
    pub console_warnings: Vec<String>,
    pub page_exceptions: Vec<String>,
    pub captures: Vec<StudioBrowserCapture>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_results: Vec<StudioBrowserActionResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flicker_analysis: Option<meerai_studio_core::qa::FlickerAnalysisReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_time_report: Option<meerai_studio_core::qa::FrameTimeReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filmstrip: Option<StudioBrowserFilmstripReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_analysis: Option<meerai_studio_core::audio::AudioAnalysisReport>,
}

#[derive(Clone, Debug)]
pub struct StudioBrowserProbeOutput {
    pub report: StudioBrowserProbeReport,
    pub inline_images: Vec<meerai_core::ToolImage>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioShaderProbeRequest {
    #[serde(default)]
    pub rel_path: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub stage: Option<String>,
    #[serde(default)]
    pub times: Vec<f64>,
    #[serde(default = "default_shader_probe_width")]
    pub width: u32,
    #[serde(default = "default_shader_probe_height")]
    pub height: u32,
    #[serde(default)]
    pub attach_image: Option<bool>,
}

fn default_shader_probe_width() -> u32 {
    512
}

fn default_shader_probe_height() -> u32 {
    512
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioShaderProbeReport {
    pub validation: meerai_studio_render::ShaderValidationReport,
    pub visual_probe_status: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub console_errors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_health: Option<meerai_studio_core::qa::PixelHealthReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporal_delta: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct StudioShaderProbeOutput {
    pub report: StudioShaderProbeReport,
    pub inline_images: Vec<meerai_core::ToolImage>,
}

pub fn current_cft_platform() -> &'static str {
    match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => "mac-arm64",
        ("macos", "x86_64") => "mac-x64",
        ("linux", "x86_64") => "linux64",
        ("windows", "x86_64") => "win64",
        _ => "unsupported",
    }
}

pub fn validate_loopback_probe_url(raw: &str) -> Result<String, StudioError> {
    if raw.chars().any(char::is_control) {
        return Err(StudioError::InvalidInput(
            "url must not contain control characters".to_string(),
        ));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(StudioError::InvalidInput(
            "url must not be empty".to_string(),
        ));
    }
    let Some(rest) = trimmed.strip_prefix("http://") else {
        return Err(StudioError::InvalidInput(
            "browser probe only permits http:// loopback URLs".to_string(),
        ));
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(StudioError::InvalidInput(
            "invalid loopback URL authority".to_string(),
        ));
    }
    let (host, port_str) = if let Some(after_bracket) = authority.strip_prefix('[') {
        let Some((ipv6, tail)) = after_bracket.split_once(']') else {
            return Err(StudioError::InvalidInput("invalid IPv6 host".to_string()));
        };
        if ipv6 != "::1" {
            return Err(StudioError::InvalidInput(
                "browser probe host must be 127.0.0.1, localhost, or [::1]".to_string(),
            ));
        }
        let Some(p) = tail.strip_prefix(':') else {
            return Err(StudioError::InvalidInput(
                "loopback URL requires an explicit port".to_string(),
            ));
        };
        (ipv6, p)
    } else {
        let Some((h, p)) = authority.rsplit_once(':') else {
            return Err(StudioError::InvalidInput(
                "loopback URL requires an explicit port".to_string(),
            ));
        };
        if h != "127.0.0.1" && h != "localhost" {
            return Err(StudioError::InvalidInput(
                "browser probe host must be 127.0.0.1, localhost, or [::1]".to_string(),
            ));
        }
        (h, p)
    };
    let port: u16 = port_str
        .parse()
        .map_err(|_| StudioError::InvalidInput("invalid port in loopback URL".to_string()))?;
    if port == 0 {
        return Err(StudioError::InvalidInput(
            "loopback URL port must be between 1 and 65535".to_string(),
        ));
    }
    let _ = host;
    Ok(trimmed.to_string())
}

fn managed_shell_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("browsers").join("chrome-headless-shell")
}

fn find_binary_recursive(dir: &Path, names: &[&str], depth: usize) -> Option<PathBuf> {
    if depth > 4 || !dir.is_dir() {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && names.contains(&name)
            {
                return Some(path);
            }
        } else if file_type.is_dir()
            && let Some(found) = find_binary_recursive(&path, names, depth + 1)
        {
            return Some(found);
        }
    }
    None
}

fn find_in_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn detect_system_browser() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let candidates = [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary",
        ];
        for c in candidates {
            let p = PathBuf::from(c);
            if p.is_file() {
                return Some(p);
            }
        }
        find_in_path(&["google-chrome", "chromium", "chromium-browser"])
    } else if cfg!(target_os = "windows") {
        let mut roots = Vec::new();
        for var in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
            if let Ok(val) = env::var(var) {
                roots.push(PathBuf::from(val));
            }
        }
        let rels = [
            "Google/Chrome/Application/chrome.exe",
            "Microsoft/Edge/Application/msedge.exe",
            "BraveSoftware/Brave-Browser/Application/brave.exe",
            "Chromium/Application/chrome.exe",
        ];
        for root in roots {
            for rel in rels {
                let p = root.join(rel);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        find_in_path(&["chrome.exe", "msedge.exe", "chromium.exe"])
    } else {
        for c in [
            "/usr/bin/google-chrome",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/brave-browser",
            "/usr/bin/microsoft-edge",
            "/snap/bin/chromium",
        ] {
            let p = PathBuf::from(c);
            if p.is_file() {
                return Some(p);
            }
        }
        find_in_path(&[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "brave-browser",
            "microsoft-edge",
        ])
    }
}

pub fn detect_browser_status(data_dir: &Path) -> StudioBrowserStatus {
    let managed = managed_shell_dir(data_dir);
    let platform = current_cft_platform().to_string();
    let managed_str = managed.display().to_string();

    if let Ok(env_path) = env::var("MEERAI_STUDIO_BROWSER_PATH") {
        let p = PathBuf::from(env_path.trim());
        if p.is_file() {
            return StudioBrowserStatus {
                available: true,
                source: StudioBrowserSource::Env,
                binary_path: Some(p.display().to_string()),
                platform,
                managed_dir: managed_str,
            };
        }
    }

    let managed_names = if cfg!(target_os = "windows") {
        &["chrome-headless-shell.exe"][..]
    } else {
        &["chrome-headless-shell"][..]
    };
    if let Some(found) = find_binary_recursive(&managed, managed_names, 0) {
        return StudioBrowserStatus {
            available: true,
            source: StudioBrowserSource::Managed,
            binary_path: Some(found.display().to_string()),
            platform,
            managed_dir: managed_str,
        };
    }

    if let Some(found) = detect_system_browser() {
        return StudioBrowserStatus {
            available: true,
            source: StudioBrowserSource::System,
            binary_path: Some(found.display().to_string()),
            platform,
            managed_dir: managed_str,
        };
    }

    StudioBrowserStatus {
        available: false,
        source: StudioBrowserSource::None,
        binary_path: None,
        platform,
        managed_dir: managed_str,
    }
}

fn validate_archive_entry_path(entry: &str) -> Result<(), StudioError> {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') || trimmed.contains(':') {
        return Err(StudioError::InvalidInput(format!(
            "unsafe archive entry path '{trimmed}'"
        )));
    }
    if trimmed
        .split(['/', '\\'])
        .any(|seg| seg == ".." || seg.is_empty() && trimmed.contains(".."))
    {
        return Err(StudioError::InvalidInput(format!(
            "archive entry escapes destination '{trimmed}'"
        )));
    }
    Ok(())
}

struct LoopbackWs<S> {
    stream: S,
    read_buf: Vec<u8>,
}

impl LoopbackWs<TcpStream> {
    async fn connect(port: u16, path: &str) -> Result<Self, StudioError> {
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .map_err(|e| StudioError::Io(format!("CDP connect failed: {e}")))?;
        let mut key_bytes = [0u8; 16];
        getrandom::fill(&mut key_bytes).map_err(|e| StudioError::Internal(e.to_string()))?;
        let ws_key = BASE64.encode(key_bytes);
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {ws_key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream
            .write_all(req.as_bytes())
            .await
            .map_err(|e| StudioError::Io(format!("CDP handshake write failed: {e}")))?;
        let mut buf = Vec::with_capacity(1024);
        let mut tmp = [0u8; 1024];
        let header_end = loop {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
            if buf.len() >= MAX_HEADER_BYTES {
                return Err(StudioError::Internal(
                    "CDP handshake response header too large".to_string(),
                ));
            }
            let n = stream
                .read(&mut tmp)
                .await
                .map_err(|e| StudioError::Io(format!("CDP handshake read failed: {e}")))?;
            if n == 0 {
                return Err(StudioError::Internal(
                    "CDP closed during WebSocket handshake".to_string(),
                ));
            }
            buf.extend_from_slice(&tmp[..n]);
        };
        let header_text = String::from_utf8_lossy(&buf[..header_end]);
        let status_line = header_text.lines().next().unwrap_or("");
        if !status_line.contains(" 101 ") {
            return Err(StudioError::Internal(format!(
                "CDP WebSocket upgrade rejected: {status_line}"
            )));
        }
        let leftover = buf.split_off(header_end);
        Ok(Self {
            stream,
            read_buf: leftover,
        })
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> LoopbackWs<S> {
    async fn read_exact_buf(&mut self, len: usize) -> Result<Vec<u8>, StudioError> {
        while self.read_buf.len() < len {
            let mut chunk = vec![0u8; (len - self.read_buf.len()).min(16384)];
            let n = self
                .stream
                .read(&mut chunk)
                .await
                .map_err(|e| StudioError::Io(format!("WS read failed: {e}")))?;
            if n == 0 {
                return Err(StudioError::Io(
                    "WS connection closed unexpectedly".to_string(),
                ));
            }
            self.read_buf.extend_from_slice(&chunk[..n]);
        }
        let tail = self.read_buf.split_off(len);
        let out = std::mem::replace(&mut self.read_buf, tail);
        Ok(out)
    }

    async fn write_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), StudioError> {
        let mut frame = Vec::with_capacity(payload.len() + 14);
        frame.push(0x80 | (opcode & 0x0F));
        let len = payload.len();
        if len <= 125 {
            frame.push(0x80 | len as u8);
        } else if len <= u16::MAX as usize {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(len as u64).to_be_bytes());
        }
        let mut mask = [0u8; 4];
        getrandom::fill(&mut mask).map_err(|e| StudioError::Internal(e.to_string()))?;
        frame.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            frame.push(*b ^ mask[i & 3]);
        }
        self.stream
            .write_all(&frame)
            .await
            .map_err(|e| StudioError::Io(format!("WS write failed: {e}")))?;
        Ok(())
    }

    async fn send_text(&mut self, text: &str) -> Result<(), StudioError> {
        self.write_frame(0x1, text.as_bytes()).await
    }

    async fn read_message(&mut self) -> Result<String, StudioError> {
        let mut message = Vec::new();
        let mut in_text = false;
        loop {
            let hdr = self.read_exact_buf(2).await?;
            let fin = (hdr[0] & 0x80) != 0;
            let opcode = hdr[0] & 0x0F;
            let masked = (hdr[1] & 0x80) != 0;
            let mut len = (hdr[1] & 0x7F) as u64;
            if len == 126 {
                let ext = self.read_exact_buf(2).await?;
                len = u16::from_be_bytes([ext[0], ext[1]]) as u64;
            } else if len == 127 {
                let ext = self.read_exact_buf(8).await?;
                len = u64::from_be_bytes([
                    ext[0], ext[1], ext[2], ext[3], ext[4], ext[5], ext[6], ext[7],
                ]);
            }
            if len > MAX_WS_MESSAGE_BYTES as u64 {
                return Err(StudioError::InvalidInput(
                    "WS message exceeds maximum size limit".to_string(),
                ));
            }
            let mask = if masked {
                let m = self.read_exact_buf(4).await?;
                Some([m[0], m[1], m[2], m[3]])
            } else {
                None
            };
            let mut payload = self.read_exact_buf(len as usize).await?;
            if let Some(m) = mask {
                for (i, b) in payload.iter_mut().enumerate() {
                    *b ^= m[i & 3];
                }
            }
            match opcode {
                0x8 => {
                    return Err(StudioError::Io(
                        "CDP WebSocket closed by browser".to_string(),
                    ));
                }
                0x9 => {
                    self.write_frame(0xA, &payload).await?;
                }
                0xA => {}
                0x1 => {
                    if message.len() + payload.len() > MAX_WS_MESSAGE_BYTES {
                        return Err(StudioError::InvalidInput(
                            "WS fragmented message exceeds maximum size limit".to_string(),
                        ));
                    }
                    message.extend_from_slice(&payload);
                    if fin {
                        return String::from_utf8(message)
                            .map_err(|e| StudioError::Internal(format!("invalid WS UTF-8: {e}")));
                    }
                    in_text = true;
                }
                0x0 if in_text => {
                    if message.len() + payload.len() > MAX_WS_MESSAGE_BYTES {
                        return Err(StudioError::InvalidInput(
                            "WS fragmented message exceeds maximum size limit".to_string(),
                        ));
                    }
                    message.extend_from_slice(&payload);
                    if fin {
                        return String::from_utf8(message)
                            .map_err(|e| StudioError::Internal(format!("invalid WS UTF-8: {e}")));
                    }
                }
                _ => {}
            }
        }
    }
}

struct HeadlessBrowserGuard {
    child: Child,
    profile_dir: PathBuf,
}

impl HeadlessBrowserGuard {
    async fn launch(binary: &Path, width: u32, height: u32) -> Result<(Self, u16), StudioError> {
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| StudioError::Internal(e.to_string()))?;
        let hex: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
        let profile_dir = env::temp_dir().join(format!("meerai-studio-cdp-{hex}"));
        fs::create_dir_all(&profile_dir)?;

        let is_shell = binary
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.contains("headless-shell"));
        let mut cmd = Command::new(binary);
        cmd.kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .arg(if is_shell {
                "--headless"
            } else {
                "--headless=new"
            })
            .arg("--remote-debugging-port=0")
            .arg("--remote-debugging-address=127.0.0.1")
            .arg(format!("--user-data-dir={}", profile_dir.display()))
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-background-networking")
            .arg("--disable-sync")
            .arg("--mute-audio")
            .arg("--enable-unsafe-swiftshader")
            .arg(format!("--window-size={width},{height}"))
            .arg("about:blank");

        let mut child = cmd
            .spawn()
            .map_err(|e| StudioError::Io(format!("failed to spawn browser: {e}")))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| StudioError::Internal("browser stderr unavailable".to_string()))?;

        let port = tokio::time::timeout(STDERR_READY_TIMEOUT, async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(idx) = line.find("ws://127.0.0.1:") {
                    let tail = &line[idx + "ws://127.0.0.1:".len()..];
                    let port_part = tail.split('/').next().unwrap_or("");
                    if let Ok(port) = port_part.parse::<u16>() {
                        return Ok(port);
                    }
                }
            }
            Err(StudioError::Internal(
                "browser exited before emitting DevTools port".to_string(),
            ))
        })
        .await
        .map_err(|_| {
            StudioError::Internal("timed out waiting for browser DevTools port".to_string())
        })??;

        Ok((Self { child, profile_dir }, port))
    }

    async fn shutdown(mut self) {
        let _ = self.child.kill().await;
        let _ = self.child.wait().await;
        let _ = fs::remove_dir_all(&self.profile_dir);
    }
}

impl Drop for HeadlessBrowserGuard {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
        let _ = fs::remove_dir_all(&self.profile_dir);
    }
}

fn parse_loopback_ws_url(raw: &str) -> Result<(u16, String), StudioError> {
    let rest = raw
        .strip_prefix("ws://127.0.0.1:")
        .or_else(|| raw.strip_prefix("ws://localhost:"))
        .ok_or_else(|| StudioError::Internal(format!("non-loopback debugger URL '{raw}'")))?;
    let Some((port_str, path)) = rest.split_once('/') else {
        return Err(StudioError::Internal(format!(
            "malformed debugger URL '{raw}'"
        )));
    };
    let port: u16 = port_str
        .parse()
        .map_err(|_| StudioError::Internal(format!("invalid debugger port in '{raw}'")))?;
    Ok((port, format!("/{path}")))
}

struct CdpClient {
    ws: LoopbackWs<TcpStream>,
    next_id: u64,
    console_errors: Vec<String>,
    console_warnings: Vec<String>,
    page_exceptions: Vec<String>,
    load_fired: bool,
}

impl CdpClient {
    async fn connect_page(debug_port: u16) -> Result<Self, StudioError> {
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| StudioError::Internal(e.to_string()))?;
        let targets: Vec<Value> = http
            .get(format!("http://127.0.0.1:{debug_port}/json/list"))
            .send()
            .await
            .map_err(|e| StudioError::Io(format!("CDP target discovery failed: {e}")))?
            .json()
            .await
            .map_err(|e| StudioError::Internal(format!("invalid CDP target list: {e}")))?;

        let mut ws_url = targets
            .iter()
            .find(|t| t.get("type").and_then(Value::as_str) == Some("page"))
            .and_then(|t| t.get("webSocketDebuggerUrl").and_then(Value::as_str))
            .map(ToOwned::to_owned);

        if ws_url.is_none() {
            let created: Value = http
                .put(format!(
                    "http://127.0.0.1:{debug_port}/json/new?about:blank"
                ))
                .send()
                .await
                .map_err(|e| StudioError::Io(format!("CDP page creation failed: {e}")))?
                .json()
                .await
                .map_err(|e| {
                    StudioError::Internal(format!("invalid CDP new page response: {e}"))
                })?;
            ws_url = created
                .get("webSocketDebuggerUrl")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
        }

        let ws_url = ws_url
            .ok_or_else(|| StudioError::Internal("no CDP page WebSocket URL found".to_string()))?;
        let (ws_port, ws_path) = parse_loopback_ws_url(&ws_url)?;
        let ws = LoopbackWs::connect(ws_port, &ws_path).await?;
        Ok(Self {
            ws,
            next_id: 1,
            console_errors: Vec::new(),
            console_warnings: Vec::new(),
            page_exceptions: Vec::new(),
            load_fired: false,
        })
    }

    fn record_event(&mut self, msg: &Value) {
        let Some(method) = msg.get("method").and_then(Value::as_str) else {
            return;
        };
        let params = msg.get("params").unwrap_or(&Value::Null);
        match method {
            "Page.loadEventFired" => self.load_fired = true,
            "Runtime.consoleAPICalled" => {
                let kind = params.get("type").and_then(Value::as_str).unwrap_or("");
                let text = params
                    .get("args")
                    .and_then(Value::as_array)
                    .map(|args| {
                        args.iter()
                            .filter_map(|a| {
                                a.get("value")
                                    .map(|v| {
                                        v.as_str()
                                            .map(ToOwned::to_owned)
                                            .unwrap_or_else(|| v.to_string())
                                    })
                                    .or_else(|| {
                                        a.get("description")
                                            .and_then(Value::as_str)
                                            .map(ToOwned::to_owned)
                                    })
                            })
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();
                if kind == "error" && self.console_errors.len() < MAX_DIAGNOSTIC_ITEMS {
                    self.console_errors.push(text);
                } else if kind == "warning" && self.console_warnings.len() < MAX_DIAGNOSTIC_ITEMS {
                    self.console_warnings.push(text);
                }
            }
            "Runtime.exceptionThrown" => {
                let details = params.get("exceptionDetails").unwrap_or(&Value::Null);
                let msg = details
                    .get("exception")
                    .and_then(|e| e.get("description"))
                    .and_then(Value::as_str)
                    .or_else(|| details.get("text").and_then(Value::as_str))
                    .unwrap_or("uncaught exception");
                if self.page_exceptions.len() < MAX_DIAGNOSTIC_ITEMS {
                    self.page_exceptions.push(msg.to_string());
                }
            }
            "Log.entryAdded" => {
                let entry = params.get("entry").unwrap_or(&Value::Null);
                let level = entry.get("level").and_then(Value::as_str).unwrap_or("");
                let text = entry
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if level == "error"
                    && !text.is_empty()
                    && self.console_errors.len() < MAX_DIAGNOSTIC_ITEMS
                {
                    self.console_errors.push(text);
                } else if level == "warning"
                    && !text.is_empty()
                    && self.console_warnings.len() < MAX_DIAGNOSTIC_ITEMS
                {
                    self.console_warnings.push(text);
                }
            }
            _ => {}
        }
    }

    async fn call(&mut self, method: &str, params: Value) -> Result<Value, StudioError> {
        let id = self.next_id;
        self.next_id += 1;
        let payload = json!({
            "id": id,
            "method": method,
            "params": params,
        });
        self.ws.send_text(&payload.to_string()).await?;
        tokio::time::timeout(CDP_CMD_TIMEOUT, async {
            loop {
                let raw = self.ws.read_message().await?;
                let val: Value = serde_json::from_str(&raw)
                    .map_err(|e| StudioError::Internal(format!("invalid CDP JSON: {e}")))?;
                if val.get("id").and_then(Value::as_u64) == Some(id) {
                    if let Some(err) = val.get("error") {
                        return Err(StudioError::Internal(format!(
                            "CDP error for {method}: {err}"
                        )));
                    }
                    return Ok(val.get("result").cloned().unwrap_or(Value::Null));
                }
                self.record_event(&val);
            }
        })
        .await
        .map_err(|_| StudioError::Internal(format!("CDP command '{method}' timed out")))?
    }

    async fn pump_until_load_or_timeout(&mut self, timeout: Duration) {
        let deadline = tokio::time::Instant::now() + timeout;
        while !self.load_fired {
            let now = tokio::time::Instant::now();
            if now >= deadline {
                break;
            }
            match tokio::time::timeout(deadline - now, self.ws.read_message()).await {
                Ok(Ok(raw)) => {
                    if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                        self.record_event(&val);
                    }
                }
                _ => break,
            }
        }
    }

    async fn drain_events_for(&mut self, duration: Duration) {
        let deadline = tokio::time::Instant::now() + duration;
        loop {
            let now = tokio::time::Instant::now();
            if now >= deadline {
                break;
            }
            match tokio::time::timeout(deadline - now, self.ws.read_message()).await {
                Ok(Ok(raw)) => {
                    if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                        self.record_event(&val);
                    }
                }
                Err(_) => break,
                Ok(Err(_)) => break,
            }
        }
    }
}

fn sanitize_camera_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "default".to_string()
    } else {
        cleaned
    }
}

fn resolve_safe_static_dir(base_root: &Path, rel_dir: &str) -> Result<PathBuf, StudioError> {
    let trimmed = rel_dir.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(StudioError::InvalidInput(
            "static_dir must be a non-empty relative path".to_string(),
        ));
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return Err(StudioError::InvalidInput(
            "static_dir must be relative to the project root".to_string(),
        ));
    }
    let rel_path = Path::new(trimmed);
    if rel_path.is_absolute()
        || rel_path.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::Prefix(_)
            )
        })
    {
        return Err(StudioError::InvalidInput(
            "static_dir must not contain parent traversal or absolute prefixes".to_string(),
        ));
    }
    let canonical_root = fs::canonicalize(base_root)
        .map_err(|e| StudioError::Io(format!("failed to resolve workspace root: {e}")))?;
    let candidate = canonical_root.join(rel_path);
    let canonical_dir = fs::canonicalize(&candidate)
        .map_err(|e| StudioError::InvalidInput(format!("static_dir '{trimmed}' not found: {e}")))?;
    if !canonical_dir.starts_with(&canonical_root) {
        return Err(StudioError::InvalidInput(
            "static_dir escapes workspace root".to_string(),
        ));
    }
    if !canonical_dir.is_dir() {
        return Err(StudioError::InvalidInput(format!(
            "static_dir '{trimmed}' is not a directory"
        )));
    }
    Ok(canonical_dir)
}

fn normalize_static_probe_path(raw: Option<&str>) -> Result<String, StudioError> {
    let trimmed = raw.unwrap_or("/").trim();
    if trimmed.is_empty() {
        return Ok("/".to_string());
    }
    if trimmed.chars().any(char::is_control) {
        return Err(StudioError::InvalidInput(
            "path must not contain control characters".to_string(),
        ));
    }
    if trimmed.contains("://") {
        return Err(StudioError::InvalidInput(
            "path must be a relative URL path, not a full URL".to_string(),
        ));
    }
    if trimmed.starts_with('/') {
        Ok(trimmed.to_string())
    } else {
        Ok(format!("/{trimmed}"))
    }
}

fn percent_decode_path(raw: &str) -> Result<String, ()> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(());
            }
            let hi = (bytes[i + 1] as char).to_digit(16).ok_or(())?;
            let lo = (bytes[i + 2] as char).to_digit(16).ok_or(())?;
            let byte = ((hi << 4) | lo) as u8;
            if byte == 0 || byte < 0x20 || byte == 0x7f {
                return Err(());
            }
            out.push(byte);
            i += 3;
        } else {
            if bytes[i] < 0x20 || bytes[i] == 0x7f {
                return Err(());
            }
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| ())
}

fn content_type_for_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") | Some("cjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") | Some("map") | Some("gltf") => "application/json; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("glb") => "model/gltf-binary",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("txt") | Some("glsl") | Some("wgsl") | Some("vert") | Some("frag") => {
            "text/plain; charset=utf-8"
        }
        Some("xml") => "application/xml; charset=utf-8",
        _ => "application/octet-stream",
    }
}

async fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    send_body: bool,
) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes()).await;
    if send_body && !body.is_empty() {
        let _ = stream.write_all(body).await;
    }
    let _ = stream.flush().await;
}

async fn handle_static_connection(mut stream: TcpStream, serve_root: PathBuf) {
    let (read_half, _) = stream.split();
    let mut reader = BufReader::new(read_half);
    let mut request_line = String::new();
    let read_res =
        tokio::time::timeout(STATIC_REQUEST_TIMEOUT, reader.read_line(&mut request_line)).await;
    let Ok(Ok(n)) = read_res else {
        return;
    };
    if n == 0 {
        return;
    }
    let mut headers_read = 0usize;
    loop {
        let mut line = String::new();
        let Ok(Ok(hn)) =
            tokio::time::timeout(STATIC_REQUEST_TIMEOUT, reader.read_line(&mut line)).await
        else {
            return;
        };
        if hn == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        headers_read += hn;
        if headers_read > MAX_HEADER_BYTES {
            write_http_response(
                &mut stream,
                "431 Request Header Fields Too Large",
                "text/plain; charset=utf-8",
                b"headers too large",
                true,
            )
            .await;
            return;
        }
    }
    drop(reader);

    let mut parts = request_line.split_whitespace();
    let Some(method) = parts.next() else {
        write_http_response(
            &mut stream,
            "400 Bad Request",
            "text/plain; charset=utf-8",
            b"bad request",
            true,
        )
        .await;
        return;
    };
    let Some(raw_target) = parts.next() else {
        write_http_response(
            &mut stream,
            "400 Bad Request",
            "text/plain; charset=utf-8",
            b"bad request",
            true,
        )
        .await;
        return;
    };
    let send_body = match method {
        "GET" => true,
        "HEAD" => false,
        _ => {
            write_http_response(
                &mut stream,
                "405 Method Not Allowed",
                "text/plain; charset=utf-8",
                b"method not allowed",
                true,
            )
            .await;
            return;
        }
    };

    let target_no_frag = raw_target.split('#').next().unwrap_or("/");
    let target_path = target_no_frag.split('?').next().unwrap_or("/");
    let Ok(decoded) = percent_decode_path(target_path) else {
        write_http_response(
            &mut stream,
            "400 Bad Request",
            "text/plain; charset=utf-8",
            b"invalid path encoding",
            send_body,
        )
        .await;
        return;
    };
    if decoded.contains('\\') {
        write_http_response(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            b"forbidden",
            send_body,
        )
        .await;
        return;
    }
    let rel = decoded.trim_start_matches('/');
    let rel_path = Path::new(rel);
    if rel_path.components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir | std::path::Component::Prefix(_)
        )
    }) {
        write_http_response(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            b"forbidden",
            send_body,
        )
        .await;
        return;
    }

    let mut candidate = if rel.is_empty() {
        serve_root.join("index.html")
    } else {
        serve_root.join(rel_path)
    };
    if candidate.is_dir() {
        candidate = candidate.join("index.html");
    }
    let Ok(canonical_file) = fs::canonicalize(&candidate) else {
        write_http_response(
            &mut stream,
            "404 Not Found",
            "text/plain; charset=utf-8",
            b"not found",
            send_body,
        )
        .await;
        return;
    };
    if !canonical_file.starts_with(&serve_root) {
        write_http_response(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            b"forbidden",
            send_body,
        )
        .await;
        return;
    }
    if !canonical_file.is_file() {
        write_http_response(
            &mut stream,
            "404 Not Found",
            "text/plain; charset=utf-8",
            b"not found",
            send_body,
        )
        .await;
        return;
    }
    match tokio::fs::read(&canonical_file).await {
        Ok(bytes) => {
            write_http_response(
                &mut stream,
                "200 OK",
                content_type_for_path(&canonical_file),
                &bytes,
                send_body,
            )
            .await;
        }
        Err(_) => {
            write_http_response(
                &mut stream,
                "404 Not Found",
                "text/plain; charset=utf-8",
                b"not found",
                send_body,
            )
            .await;
        }
    }
}

pub(crate) const PREVIEW_DIR_CANDIDATES: [&str; 5] = ["dist", "build", "out", "public", "."];

pub(crate) fn available_preview_dirs(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for rel in PREVIEW_DIR_CANDIDATES {
        let dir = if rel == "." {
            root.to_path_buf()
        } else {
            root.join(rel)
        };
        if dir.join("index.html").is_file() {
            found.push(rel.to_string());
        }
    }
    found
}

pub(crate) fn resolve_preview_dir(
    root: &Path,
    requested: Option<&str>,
) -> Result<(PathBuf, String), StudioError> {
    let canonical_root = fs::canonicalize(root)
        .map_err(|e| StudioError::InvalidInput(format!("invalid project root: {e}")))?;
    let rel = match requested.map(str::trim).filter(|s| !s.is_empty()) {
        Some(explicit) => explicit.trim_end_matches('/').to_string(),
        None => available_preview_dirs(&canonical_root)
            .into_iter()
            .next()
            .ok_or_else(|| {
                StudioError::InvalidInput(
                    "No built preview found (expected index.html in dist/, build/, out/, public/, or project root). Build the project first.".to_string(),
                )
            })?,
    };
    let candidate = if rel == "." {
        canonical_root.clone()
    } else {
        if rel.contains('\\')
            || Path::new(&rel).is_absolute()
            || Path::new(&rel).components().any(|c| {
                matches!(
                    c,
                    std::path::Component::ParentDir | std::path::Component::Prefix(_)
                )
            })
        {
            return Err(StudioError::InvalidInput(
                "preview directory must be a relative path inside the project".to_string(),
            ));
        }
        canonical_root.join(&rel)
    };
    let canonical_dir = fs::canonicalize(&candidate).map_err(|_| {
        StudioError::InvalidInput(format!("preview directory '{rel}' does not exist"))
    })?;
    if !canonical_dir.starts_with(&canonical_root) {
        return Err(StudioError::InvalidInput(
            "preview directory must stay inside the project root".to_string(),
        ));
    }
    if !canonical_dir.join("index.html").is_file() {
        return Err(StudioError::InvalidInput(format!(
            "preview directory '{rel}' does not contain index.html"
        )));
    }
    Ok((canonical_dir, rel))
}

pub(crate) struct LoopbackStaticServer {
    pub(crate) port: u16,
    task: Option<JoinHandle<()>>,
}

impl LoopbackStaticServer {
    pub(crate) async fn start(serve_root: PathBuf) -> Result<Self, StudioError> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| StudioError::Io(format!("failed to bind static probe server: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| StudioError::Io(format!("failed to read static probe port: {e}")))?
            .port();
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let root = serve_root.clone();
                tokio::spawn(async move {
                    handle_static_connection(stream, root).await;
                });
            }
        });
        Ok(Self {
            port,
            task: Some(task),
        })
    }

    fn shutdown(mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

impl Drop for LoopbackStaticServer {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

async fn resolve_action_coords(
    cdp: &mut CdpClient,
    selector: Option<&str>,
    x: Option<f64>,
    y: Option<f64>,
) -> Result<(f64, f64), String> {
    if let Some(sel) = selector.map(str::trim).filter(|s| !s.is_empty()) {
        let sel_json = serde_json::to_string(sel).map_err(|e| e.to_string())?;
        let expr = format!(
            "(() => {{\
                const el = document.querySelector({sel_json});\
                if (!el) return null;\
                if (typeof el.scrollIntoView === 'function') el.scrollIntoView({{ block: 'center', inline: 'center' }});\
                const r = el.getBoundingClientRect();\
                return {{ x: r.left + r.width / 2, y: r.top + r.height / 2 }};\
            }})()"
        );
        let res = cdp
            .call(
                "Runtime.evaluate",
                json!({ "expression": expr, "returnByValue": true }),
            )
            .await
            .map_err(|e| e.to_string())?;
        let val = res.pointer("/result/value").cloned().unwrap_or(Value::Null);
        let rx = val.get("x").and_then(Value::as_f64);
        let ry = val.get("y").and_then(Value::as_f64);
        match (rx, ry) {
            (Some(px), Some(py)) if px.is_finite() && py.is_finite() => Ok((px, py)),
            _ => Err(format!("selector '{sel}' not found")),
        }
    } else if let (Some(px), Some(py)) = (x, y) {
        if !px.is_finite() || !py.is_finite() || px < 0.0 || py < 0.0 {
            Err("coordinates x and y must be finite non-negative numbers".to_string())
        } else {
            Ok((px, py))
        }
    } else {
        Err("provide either selector or finite x/y coordinates".to_string())
    }
}

async fn wait_one_raf(cdp: &mut CdpClient) {
    let _ = cdp
        .call(
            "Runtime.evaluate",
            json!({
                "expression": "new Promise(r => requestAnimationFrame(() => r(true)))",
                "awaitPromise": true,
                "returnByValue": true
            }),
        )
        .await;
}

fn cap_json_value(value: Value, max_bytes: usize) -> Value {
    let serialized = serde_json::to_string(&value).unwrap_or_default();
    if serialized.len() <= max_bytes {
        return value;
    }
    let mut end = max_bytes;
    while end > 0 && !serialized.is_char_boundary(end) {
        end -= 1;
    }
    json!({
        "truncated": true,
        "preview": &serialized[..end],
    })
}

async fn execute_browser_actions(
    cdp: &mut CdpClient,
    actions: &[StudioBrowserAction],
    default_step_dt: f64,
) -> Vec<StudioBrowserActionResult> {
    let mut results = Vec::with_capacity(actions.len().min(MAX_ACTIONS));
    for (index, action) in actions.iter().take(MAX_ACTIONS).enumerate() {
        let kind = action.kind_name().to_string();
        let outcome: Result<Option<Value>, String> = match action {
            StudioBrowserAction::Click {
                selector,
                x,
                y,
                button,
            } => match resolve_action_coords(cdp, selector.as_deref(), *x, *y).await {
                Err(err) => Err(err),
                Ok((px, py)) => {
                    let btn = button.as_cdp();
                    let moved = cdp
                        .call(
                            "Input.dispatchMouseEvent",
                            json!({ "type": "mouseMoved", "x": px, "y": py }),
                        )
                        .await;
                    let pressed = if moved.is_ok() {
                        cdp.call(
                            "Input.dispatchMouseEvent",
                            json!({
                                "type": "mousePressed",
                                "x": px,
                                "y": py,
                                "button": btn,
                                "clickCount": 1
                            }),
                        )
                        .await
                    } else {
                        moved
                    };
                    let released = if pressed.is_ok() {
                        cdp.call(
                            "Input.dispatchMouseEvent",
                            json!({
                                "type": "mouseReleased",
                                "x": px,
                                "y": py,
                                "button": btn,
                                "clickCount": 1
                            }),
                        )
                        .await
                    } else {
                        pressed
                    };
                    match released {
                        Ok(_) => {
                            wait_one_raf(cdp).await;
                            Ok(Some(json!({ "x": px, "y": py, "button": btn })))
                        }
                        Err(err) => Err(err.to_string()),
                    }
                }
            },
            StudioBrowserAction::Tap { selector, x, y } => {
                match resolve_action_coords(cdp, selector.as_deref(), *x, *y).await {
                    Err(err) => Err(err),
                    Ok((px, py)) => {
                        let start = cdp
                            .call(
                                "Input.dispatchTouchEvent",
                                json!({
                                    "type": "touchStart",
                                    "touchPoints": [{ "x": px, "y": py }]
                                }),
                            )
                            .await;
                        if let Err(err) = start {
                            Err(err.to_string())
                        } else {
                            cdp.drain_events_for(Duration::from_millis(30)).await;
                            match cdp
                                .call(
                                    "Input.dispatchTouchEvent",
                                    json!({
                                        "type": "touchEnd",
                                        "touchPoints": []
                                    }),
                                )
                                .await
                            {
                                Ok(_) => {
                                    wait_one_raf(cdp).await;
                                    Ok(Some(json!({ "x": px, "y": py })))
                                }
                                Err(err) => Err(err.to_string()),
                            }
                        }
                    }
                }
            }
            StudioBrowserAction::Key { key, code, hold_ms } => {
                let trimmed = key.trim();
                if trimmed.is_empty() || trimmed.len() > 64 {
                    Err("key must be non-empty and at most 64 bytes".to_string())
                } else {
                    let mut down = json!({ "type": "keyDown", "key": trimmed });
                    let mut up = json!({ "type": "keyUp", "key": trimmed });
                    if let Some(c) = code.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        down["code"] = json!(c);
                        up["code"] = json!(c);
                    }
                    if trimmed.chars().count() == 1 && trimmed.chars().all(|ch| !ch.is_control()) {
                        down["text"] = json!(trimmed);
                    }
                    match cdp.call("Input.dispatchKeyEvent", down).await {
                        Err(err) => Err(err.to_string()),
                        Ok(_) => {
                            let hold = hold_ms.unwrap_or(50).min(2000);
                            if hold > 0 {
                                cdp.drain_events_for(Duration::from_millis(hold)).await;
                            }
                            match cdp.call("Input.dispatchKeyEvent", up).await {
                                Ok(_) => Ok(Some(json!({ "key": trimmed, "hold_ms": hold }))),
                                Err(err) => Err(err.to_string()),
                            }
                        }
                    }
                }
            }
            StudioBrowserAction::Wait { ms } => {
                let clamped = (*ms).clamp(10, 10_000);
                cdp.drain_events_for(Duration::from_millis(clamped)).await;
                Ok(Some(json!({ "ms": clamped })))
            }
            StudioBrowserAction::SetCamera { camera } => {
                let cam_json =
                    serde_json::to_string(camera).unwrap_or_else(|_| "\"hero\"".to_string());
                let expr = format!(
                    "(async () => {{\
                        if (window.__MEERAI_STUDIO__?.setCamera) window.__MEERAI_STUDIO__.setCamera({cam_json});\
                        else if (window.__MEERAI_PREVIEW__?.setCamera) window.__MEERAI_PREVIEW__.setCamera({cam_json});\
                        await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));\
                        return true;\
                    }})()"
                );
                match cdp
                    .call(
                        "Runtime.evaluate",
                        json!({ "expression": expr, "awaitPromise": true, "returnByValue": true }),
                    )
                    .await
                {
                    Ok(_) => Ok(Some(json!({ "camera": camera }))),
                    Err(err) => Err(err.to_string()),
                }
            }
            StudioBrowserAction::Step { ticks, dt_sec } => {
                let clamped_ticks = (*ticks).min(MAX_STEP_TICKS);
                let dt = dt_sec
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(default_step_dt)
                    .min(0.1);
                let expr = format!(
                    "(async () => {{\
                        if (window.__MEERAI_STUDIO__?.step) {{\
                            for (let i = 0; i < {clamped_ticks}; i++) window.__MEERAI_STUDIO__.step({dt});\
                        }}\
                        await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));\
                        return true;\
                    }})()"
                );
                match cdp
                    .call(
                        "Runtime.evaluate",
                        json!({ "expression": expr, "awaitPromise": true, "returnByValue": true }),
                    )
                    .await
                {
                    Ok(_) => Ok(Some(json!({ "ticks": clamped_ticks, "dt_sec": dt }))),
                    Err(err) => Err(err.to_string()),
                }
            }
            StudioBrowserAction::Eval { expression } => {
                if expression.len() > MAX_EVAL_EXPRESSION_BYTES {
                    Err(format!(
                        "eval expression exceeds {MAX_EVAL_EXPRESSION_BYTES} bytes"
                    ))
                } else {
                    match cdp
                        .call(
                            "Runtime.evaluate",
                            json!({
                                "expression": expression,
                                "awaitPromise": true,
                                "returnByValue": true,
                                "timeout": 5000.0
                            }),
                        )
                        .await
                    {
                        Err(err) => Err(err.to_string()),
                        Ok(res) => {
                            if let Some(exc) = res.get("exceptionDetails") {
                                let msg = exc
                                    .pointer("/exception/description")
                                    .and_then(Value::as_str)
                                    .or_else(|| exc.get("text").and_then(Value::as_str))
                                    .unwrap_or("evaluation threw an exception");
                                Err(msg.to_string())
                            } else {
                                let val =
                                    res.pointer("/result/value").cloned().unwrap_or(Value::Null);
                                Ok(Some(cap_json_value(val, MAX_EVAL_RESULT_BYTES)))
                            }
                        }
                    }
                }
            }
        };
        match outcome {
            Ok(value) => results.push(StudioBrowserActionResult {
                index,
                action: kind,
                ok: true,
                value,
                error: None,
            }),
            Err(error) => results.push(StudioBrowserActionResult {
                index,
                action: kind,
                ok: false,
                value: None,
                error: Some(error),
            }),
        }
    }
    results
}

impl StudioEngine {
    pub fn browser_status(&self) -> StudioBrowserStatus {
        let dir = self
            .data_dir()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| env::temp_dir().join("meerai-studio"));
        detect_browser_status(&dir)
    }

    pub async fn install_managed_headless_shell(&self) -> Result<StudioBrowserStatus, StudioError> {
        let data_dir = self.data_dir().ok_or_else(|| {
            StudioError::InvalidInput("studio data_dir is not configured".to_string())
        })?;
        let platform = current_cft_platform();
        if platform == "unsupported" {
            return Err(StudioError::InvalidInput(format!(
                "unsupported platform ({}/{}) for managed chrome-headless-shell download",
                env::consts::OS,
                env::consts::ARCH
            )));
        }
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| StudioError::Internal(e.to_string()))?;
        let manifest: Value = client
            .get(CFT_VERSIONS_URL)
            .send()
            .await
            .map_err(|e| StudioError::Io(format!("CfT metadata fetch failed: {e}")))?
            .error_for_status()
            .map_err(|e| StudioError::Io(format!("CfT metadata HTTP error: {e}")))?
            .json()
            .await
            .map_err(|e| StudioError::Internal(format!("invalid CfT metadata JSON: {e}")))?;

        let download_url = manifest
            .pointer("/channels/Stable/downloads/chrome-headless-shell")
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter()
                    .find(|item| item.get("platform").and_then(Value::as_str) == Some(platform))
            })
            .and_then(|item| item.get("url").and_then(Value::as_str))
            .ok_or_else(|| {
                StudioError::Internal(format!(
                    "no chrome-headless-shell download found for platform '{platform}'"
                ))
            })?;
        if !download_url.starts_with("https://") {
            return Err(StudioError::InvalidInput(
                "refusing non-HTTPS browser download URL".to_string(),
            ));
        }

        let browsers_root = data_dir.join("browsers");
        let dest_dir = managed_shell_dir(data_dir);
        fs::create_dir_all(&browsers_root)?;
        if dest_dir.exists() {
            let _ = fs::remove_dir_all(&dest_dir);
        }
        fs::create_dir_all(&dest_dir)?;

        let zip_bytes = client
            .get(download_url)
            .send()
            .await
            .map_err(|e| StudioError::Io(format!("browser download failed: {e}")))?
            .error_for_status()
            .map_err(|e| StudioError::Io(format!("browser download HTTP error: {e}")))?
            .bytes()
            .await
            .map_err(|e| StudioError::Io(format!("browser download read failed: {e}")))?;

        let zip_path = browsers_root.join("chrome-headless-shell.zip");
        write_file_atomic(&zip_path, &zip_bytes)?;

        if cfg!(target_os = "windows") {
            let out = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    &format!(
                        "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                        zip_path.display(),
                        dest_dir.display()
                    ),
                ])
                .output()
                .await
                .map_err(|e| StudioError::Io(format!("failed to extract browser archive: {e}")))?;
            let _ = fs::remove_file(&zip_path);
            if !out.status.success() {
                return Err(StudioError::Internal(format!(
                    "browser archive extract failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                )));
            }
        } else {
            let list_out = Command::new("unzip")
                .arg("-Z1")
                .arg(&zip_path)
                .output()
                .await
                .map_err(|e| StudioError::Io(format!("failed to inspect zip archive: {e}")))?;
            if !list_out.status.success() {
                let _ = fs::remove_file(&zip_path);
                return Err(StudioError::Internal(
                    "invalid browser zip archive".to_string(),
                ));
            }
            for entry in String::from_utf8_lossy(&list_out.stdout).lines() {
                if let Err(err) = validate_archive_entry_path(entry) {
                    let _ = fs::remove_file(&zip_path);
                    return Err(err);
                }
            }
            let out = Command::new("unzip")
                .args(["-qo"])
                .arg(&zip_path)
                .arg("-d")
                .arg(&dest_dir)
                .output()
                .await
                .map_err(|e| StudioError::Io(format!("failed to unzip browser archive: {e}")))?;
            let _ = fs::remove_file(&zip_path);
            if !out.status.success() {
                return Err(StudioError::Internal(format!(
                    "browser unzip failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                )));
            }
        }

        let status = self.browser_status();
        if !status.available {
            return Err(StudioError::Internal(
                "downloaded chrome-headless-shell binary was not found after extraction"
                    .to_string(),
            ));
        }
        #[cfg(unix)]
        if let Some(bin) = &status.binary_path {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = fs::metadata(bin) {
                let mut perms = meta.permissions();
                perms.set_mode(perms.mode() | 0o111);
                let _ = fs::set_permissions(bin, perms);
            }
        }
        Ok(status)
    }

    pub async fn probe_browser_url(
        &self,
        project_id: &str,
        req: StudioBrowserProbeRequest,
    ) -> Result<StudioBrowserProbeReport, StudioError> {
        self.probe_browser_url_with_root(project_id, req, None, false)
            .await
    }

    pub async fn probe_browser_url_with_root(
        &self,
        project_id: &str,
        req: StudioBrowserProbeRequest,
        workspace_root: Option<&Path>,
        read_only: bool,
    ) -> Result<StudioBrowserProbeReport, StudioError> {
        let mut req_no_img = req;
        req_no_img.attach_images = Some(false);
        Ok(self
            .probe_browser_url_with_images(project_id, req_no_img, workspace_root, read_only)
            .await?
            .report)
    }

    pub async fn probe_browser_url_with_images(
        &self,
        project_id: &str,
        req: StudioBrowserProbeRequest,
        workspace_root: Option<&Path>,
        read_only: bool,
    ) -> Result<StudioBrowserProbeOutput, StudioError> {
        let project = self.get_project(project_id)?;
        if read_only && req.save_snapshots {
            return Err(StudioError::InvalidInput(
                "save_snapshots=true writes to studio/renders/ and is not allowed in readonly studio profile; pass save_ephemeral=true to write disposable QA PNGs under .meerai/tmp/qa_probe/ or omit both for metrics-only QA".to_string(),
            ));
        }
        let base_root = workspace_root.unwrap_or_else(|| Path::new(&project.root_path));
        let explicit_url = req.url.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let static_dir = req
            .static_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let (url, static_server) = match (explicit_url, static_dir) {
            (Some(u), None) => (validate_loopback_probe_url(u)?, None),
            (None, Some(rel_dir)) => {
                let serve_root = resolve_safe_static_dir(base_root, rel_dir)?;
                let req_path = normalize_static_probe_path(req.path.as_deref())?;
                let server = LoopbackStaticServer::start(serve_root).await?;
                let target = format!("http://127.0.0.1:{}{req_path}", server.port);
                (target, Some(server))
            }
            (Some(_), Some(_)) => {
                return Err(StudioError::InvalidInput(
                    "provide either url or static_dir, not both".to_string(),
                ));
            }
            (None, None) => {
                return Err(StudioError::InvalidInput(
                    "provide either url or static_dir".to_string(),
                ));
            }
        };
        let storage = if req.save_snapshots {
            StudioBrowserCaptureStorage::ProjectRenders
        } else if req.save_ephemeral {
            StudioBrowserCaptureStorage::EphemeralTmp
        } else {
            StudioBrowserCaptureStorage::None
        };
        let status = self.browser_status();
        let Some(binary_path) = status.binary_path.clone() else {
            if let Some(server) = static_server {
                server.shutdown();
            }
            return Err(StudioError::InvalidInput(
                "no Chromium-based browser found; install Chrome/Edge/Chromium, set MEERAI_STUDIO_BROWSER_PATH, or call POST /api/studio/browser/install".to_string(),
            ));
        };

        let width = req.width.clamp(64, 3840);
        let height = req.height.clamp(64, 2160);
        let wait_ms = req.wait_ms.clamp(100, 15_000);
        let step_ticks = req.step_ticks.min(MAX_STEP_TICKS);
        let step_dt = if req.step_dt_sec.is_finite() && req.step_dt_sec > 0.0 {
            req.step_dt_sec.min(0.1)
        } else {
            1.0 / 60.0
        };
        let dpr = req
            .device_scale_factor
            .filter(|v| v.is_finite())
            .unwrap_or(1.0)
            .clamp(1.0, 3.0);
        let attach_images = req.attach_images.unwrap_or(true);
        let use_contact_sheet = req.contact_sheet.unwrap_or(true);
        let filmstrip_frames = if req.filmstrip_frames >= 2 {
            req.filmstrip_frames.clamp(2, 12)
        } else {
            0
        };
        let filmstrip_step_ticks = req
            .filmstrip_step_ticks
            .clamp(1, 120)
            .max(if req.filmstrip_step_ticks == 0 { 6 } else { 1 });
        let use_onion_skin = req.onion_skin.unwrap_or(filmstrip_frames >= 2);
        let grid_overlay = req.grid_overlay;
        let capture_audio_ms = if req.capture_audio_ms > 0 {
            req.capture_audio_ms.clamp(100, 5000)
        } else {
            0
        };
        let burst_frames = if req.burst_frames >= 4 {
            req.burst_frames.clamp(4, 30)
        } else {
            0
        };
        let measure_frame_times_ms = if req.measure_frame_times_ms > 0 {
            req.measure_frame_times_ms.clamp(100, 5000)
        } else {
            0
        };
        let target_fps = req
            .target_fps
            .filter(|v| v.is_finite())
            .unwrap_or(60.0)
            .clamp(15.0, 240.0);
        let cameras: Vec<String> = if req.cameras.is_empty() {
            vec!["default".to_string()]
        } else {
            req.cameras.into_iter().take(MAX_CAMERAS).collect()
        };
        let actions = req.actions;

        let guard = match HeadlessBrowserGuard::launch(Path::new(&binary_path), width, height).await
        {
            Ok(res) => res,
            Err(err) => {
                if let Some(server) = static_server {
                    server.shutdown();
                }
                return Err(err);
            }
        };
        let (guard, debug_port) = guard;
        let probe_res = async {
            let mut cdp = CdpClient::connect_page(debug_port).await?;
            let _ = cdp.call("Page.enable", json!({})).await?;
            let _ = cdp.call("Runtime.enable", json!({})).await?;
            let _ = cdp.call("Log.enable", json!({})).await?;
            if capture_audio_ms > 0 {
                let _ = cdp
                    .call(
                        "Page.addScriptToEvaluateOnNewDocument",
                        json!({ "source": WEBAUDIO_TAP_INIT_SCRIPT }),
                    )
                    .await;
            }
            let _ = cdp
                .call(
                    "Emulation.setDeviceMetricsOverride",
                    json!({
                        "width": width,
                        "height": height,
                        "deviceScaleFactor": dpr,
                        "mobile": req.mobile
                    }),
                )
                .await?;

            let _ = cdp.call("Page.navigate", json!({ "url": url })).await?;
            cdp.pump_until_load_or_timeout(LOAD_EVENT_TIMEOUT).await;
            cdp.drain_events_for(Duration::from_millis(wait_ms)).await;

            let action_results = if actions.is_empty() {
                Vec::new()
            } else {
                execute_browser_actions(&mut cdp, &actions, step_dt).await
            };

            let mut captures = Vec::with_capacity(cameras.len());
            let mut captured_pngs: Vec<(String, Vec<u8>)> = Vec::with_capacity(cameras.len());
            for (idx, cam) in cameras.iter().enumerate() {
                let safe_cam = sanitize_camera_name(cam);
                if safe_cam != "default" {
                    let cam_json = serde_json::to_string(cam)
                        .unwrap_or_else(|_| "\"hero\"".to_string());
                    let expr = format!(
                        "(async () => {{ \
                            if (window.__MEERAI_STUDIO__?.setCamera) window.__MEERAI_STUDIO__.setCamera({cam_json}); \
                            else if (window.__MEERAI_PREVIEW__?.setCamera) window.__MEERAI_PREVIEW__.setCamera({cam_json}); \
                            await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))); \
                            return true; \
                        }})()"
                    );
                    let _ = cdp
                        .call(
                            "Runtime.evaluate",
                            json!({ "expression": expr, "awaitPromise": true, "returnByValue": true }),
                        )
                        .await?;
                }
                if idx == 0 && step_ticks > 0 {
                    let expr = format!(
                        "(async () => {{ \
                            if (window.__MEERAI_STUDIO__?.step) {{ \
                                for (let i = 0; i < {step_ticks}; i++) window.__MEERAI_STUDIO__.step({step_dt}); \
                            }} \
                            await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))); \
                            return true; \
                        }})()"
                    );
                    let _ = cdp
                        .call(
                            "Runtime.evaluate",
                            json!({ "expression": expr, "awaitPromise": true, "returnByValue": true }),
                        )
                        .await?;
                }

                let diag_expr = "(() => {\
                    const c = document.querySelector('canvas');\
                    const imgs = Array.from(document.querySelectorAll('img'));\
                    const broken = imgs.filter(i => i.complete && i.naturalWidth === 0).length;\
                    const noAlt = imgs.filter(i => !i.hasAttribute('alt')).length;\
                    const interactive = Array.from(document.querySelectorAll('button,a,input,select'));\
                    const small = interactive.filter(e => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && (r.width < 44 || r.height < 44); }).length;\
                    let studioState = null;\
                    let sceneInspect = null;\
                    try {\
                        if (window.__MEERAI_STUDIO__?.getState) studioState = window.__MEERAI_STUDIO__.getState();\
                        else if (window.__MEERAI_PREVIEW__?.getState) studioState = window.__MEERAI_PREVIEW__.getState();\
                        if (window.__MEERAI_STUDIO__?.inspectScene) sceneInspect = window.__MEERAI_STUDIO__.inspectScene();\
                    } catch (_) {}\
                    return {\
                        title: document.title || '',\
                        readyState: document.readyState || '',\
                        canvasCount: document.querySelectorAll('canvas').length,\
                        canvasWidth: c ? c.width : 0,\
                        canvasHeight: c ? c.height : 0,\
                        studioState,\
                        sceneInspect,\
                        domMetrics: {\
                            text_length: (document.body?.innerText || '').trim().length,\
                            broken_images: broken,\
                            missing_alt_count: noAlt,\
                            small_touch_targets: small,\
                            overflow_x: document.documentElement.scrollWidth > window.innerWidth + 1\
                        }\
                    };\
                })()";
                let eval_res = cdp
                    .call(
                        "Runtime.evaluate",
                        json!({ "expression": diag_expr, "returnByValue": true }),
                    )
                    .await?;
                let diag = eval_res
                    .pointer("/result/value")
                    .cloned()
                    .unwrap_or(Value::Null);

                let shot = cdp
                    .call(
                        "Page.captureScreenshot",
                        json!({ "format": "png", "fromSurface": true }),
                    )
                    .await?;
                let b64 = shot
                    .get("data")
                    .and_then(Value::as_str)
                    .ok_or_else(|| StudioError::Internal("missing screenshot data".to_string()))?;
                let png_bytes = BASE64
                    .decode(b64)
                    .map_err(|e| StudioError::Internal(format!("invalid screenshot base64: {e}")))?;
                let info = inspect_png_header(&png_bytes)
                    .map_err(|e| StudioError::Internal(format!("invalid PNG capture: {e}")))?;
                let sha = sha256_hex(&png_bytes);

                let (snapshot_id, image_rel_path) = match storage {
                    StudioBrowserCaptureStorage::ProjectRenders => {
                        let rel = format!(
                            "{STUDIO_RENDERS_DIR}/probe_{safe_cam}_{}.png",
                            &sha[..12]
                        );
                        let project_root = Path::new(&project.root_path);
                        let base_full = base_root.join(&rel);
                        write_file_atomic(&base_full, &png_bytes)?;
                        let canon_base =
                            fs::canonicalize(base_root).unwrap_or_else(|_| base_root.to_path_buf());
                        let canon_project = fs::canonicalize(project_root)
                            .unwrap_or_else(|_| project_root.to_path_buf());
                        if canon_base != canon_project {
                            let project_full = project_root.join(&rel);
                            write_file_atomic(&project_full, &png_bytes)?;
                        }
                        let sid = format!("ssnap_probe_{safe_cam}_{}", &sha[..12]);
                        let _ = self.store().studio().create_snapshot(NewStudioSnapshot {
                            id: sid.clone(),
                            project_id: project_id.to_string(),
                            asset_id: req.asset_id.clone(),
                            source_kind: StudioSnapshotSource::Capture,
                            source_ref: Some(format!("cdp:{safe_cam}")),
                            image_rel_path: rel.clone(),
                            width_px: info.width as i64,
                            height_px: info.height as i64,
                            camera_json: Some(json!({ "preset": cam }).to_string()),
                            anim_state_json: diag
                                .get("studioState")
                                .map(|s| s.to_string()),
                            content_sha256: sha.clone(),
                        })?;
                        (Some(sid), Some(rel))
                    }
                    StudioBrowserCaptureStorage::EphemeralTmp => {
                        let rel = format!(
                            "{EPHEMERAL_PROBE_REL_DIR}/probe_{safe_cam}_{}.png",
                            &sha[..12]
                        );
                        let full = base_root.join(&rel);
                        write_file_atomic(&full, &png_bytes)?;
                        (None, Some(rel))
                    }
                    StudioBrowserCaptureStorage::None => (None, None),
                };

                let dom_metrics = diag
                    .get("domMetrics")
                    .cloned()
                    .and_then(|v| serde_json::from_value::<StudioBrowserDomMetrics>(v).ok())
                    .unwrap_or_default();

                let pixel_health = crate::sprite_png::decode_png_rgba8(&png_bytes)
                    .ok()
                    .and_then(|(pw, ph, rgba)| {
                        meerai_studio_core::qa::analyze_rgba8_pixel_health(pw, ph, &rgba).ok()
                    });
                let spatial_audit = diag
                    .get("sceneInspect")
                    .filter(|v| v.is_object())
                    .map(|val| {
                        meerai_studio_core::qa::audit_spatial_scene(
                            f64::from(width),
                            f64::from(height),
                            val,
                        )
                    });
                captured_pngs.push((cam.clone(), png_bytes.clone()));

                captures.push(StudioBrowserCapture {
                    camera: cam.clone(),
                    width_px: info.width,
                    height_px: info.height,
                    png_bytes: png_bytes.len(),
                    content_sha256: sha,
                    snapshot_id,
                    image_rel_path,
                    title: diag
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    ready_state: diag
                        .get("readyState")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    canvas_count: diag.get("canvasCount").and_then(Value::as_u64).unwrap_or(0),
                    canvas_width: diag.get("canvasWidth").and_then(Value::as_u64).unwrap_or(0),
                    canvas_height: diag.get("canvasHeight").and_then(Value::as_u64).unwrap_or(0),
                    studio_state: diag
                        .get("studioState")
                        .filter(|v| !v.is_null())
                        .cloned(),
                    dom_metrics,
                    pixel_health,
                    spatial_audit,
                });
            }

            if storage == StudioBrowserCaptureStorage::ProjectRenders
                && captures.iter().any(|c| c.snapshot_id.is_some())
            {
                let _ = self.reindex_project(project_id);
            }

            let flicker_analysis = if burst_frames >= 4 {
                let burst_expr = format!(
                    "(async () => {{\
                        const src = document.querySelector('canvas');\
                        if (!src || src.width === 0 || src.height === 0) return null;\
                        const tw = Math.max(16, Math.min(320, src.width));\
                        const th = Math.max(16, Math.round(src.height * (tw / src.width)));\
                        const off = document.createElement('canvas');\
                        off.width = tw; off.height = th;\
                        const ctx = off.getContext('2d', {{ willReadFrequently: true }});\
                        if (!ctx) return null;\
                        const frames = [];\
                        const count = {burst_frames};\
                        const stepDt = {step_dt};\
                        for (let i = 0; i < count; i++) {{\
                            if (i > 0) {{\
                                if (window.__MEERAI_STUDIO__?.step) window.__MEERAI_STUDIO__.step(stepDt);\
                                await new Promise(r => requestAnimationFrame(() => r()));\
                            }}\
                            ctx.drawImage(src, 0, 0, tw, th);\
                            const img = ctx.getImageData(0, 0, tw, th).data;\
                            const luma = new Uint8Array(tw * th);\
                            for (let p = 0, q = 0; p < img.length; p += 4, q++) {{\
                                luma[q] = Math.round(0.299 * img[p] + 0.587 * img[p + 1] + 0.114 * img[p + 2]);\
                            }}\
                            let bin = '';\
                            const chunk = 8192;\
                            for (let j = 0; j < luma.length; j += chunk) {{\
                                bin += String.fromCharCode.apply(null, luma.subarray(j, j + chunk));\
                            }}\
                            frames.push(btoa(bin));\
                        }}\
                        return {{ width: tw, height: th, frames }};\
                    }})()"
                );
                let burst_val = cdp
                    .call(
                        "Runtime.evaluate",
                        json!({ "expression": burst_expr, "awaitPromise": true, "returnByValue": true }),
                    )
                    .await
                    .ok()
                    .and_then(|res| res.pointer("/result/value").cloned())
                    .filter(|v| !v.is_null());
                if let Some(val) = burst_val {
                    let bw = val.get("width").and_then(Value::as_u64).unwrap_or(0) as u32;
                    let bh = val.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
                    let decoded: Vec<Vec<u8>> = val
                        .get("frames")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .filter_map(|s| BASE64.decode(s).ok())
                                .collect()
                        })
                        .unwrap_or_default();
                    meerai_studio_core::qa::analyze_luma_frame_burst(bw, bh, &decoded, 12.0).ok()
                } else {
                    None
                }
            } else {
                None
            };

            let frame_time_report = if measure_frame_times_ms > 0 {
                let ft_expr = format!(
                    "(async () => {{\
                        const durationMs = {measure_frame_times_ms};\
                        const deltas = [];\
                        await new Promise(resolve => {{\
                            const start = performance.now();\
                            let prev = start;\
                            function tick(now) {{\
                                const dt = now - prev;\
                                prev = now;\
                                if (deltas.length > 0 || dt > 0) deltas.push(dt);\
                                if (now - start >= durationMs) return resolve();\
                                requestAnimationFrame(tick);\
                            }}\
                            requestAnimationFrame(tick);\
                        }});\
                        return deltas;\
                    }})()"
                );
                let deltas: Vec<f64> = cdp
                    .call(
                        "Runtime.evaluate",
                        json!({ "expression": ft_expr, "awaitPromise": true, "returnByValue": true }),
                    )
                    .await
                    .ok()
                    .and_then(|res| res.pointer("/result/value").cloned())
                    .and_then(|v| serde_json::from_value::<Vec<f64>>(v).ok())
                    .unwrap_or_default();
                meerai_studio_core::qa::grade_frame_times(&deltas, target_fps, 0.0).ok()
            } else {
                None
            };

            let mut inline_images: Vec<meerai_core::ToolImage> = Vec::new();
            if attach_images {
                if captured_pngs.len() > 1 && use_contact_sheet {
                    let mut decoded_frames = Vec::with_capacity(captured_pngs.len());
                    for (cam_label, bytes) in &captured_pngs {
                        if let Ok((fw, fh, rgba)) = crate::sprite_png::decode_png_rgba8(bytes) {
                            decoded_frames.push((cam_label.clone(), fw, fh, rgba));
                        }
                    }
                    if !decoded_frames.is_empty() {
                        let cols = if decoded_frames.len() <= 2 { 2 } else { 3 };
                        let (cw, ch) = if height > width { (180, 320) } else { (320, 180) };
                        let banner = format!("BROWSER PROBE {width}X{height}  FRAMES {}", decoded_frames.len());
                        if let Ok((sw, sh, mut sheet_rgba)) =
                            meerai_studio_core::qa::render_contact_sheet_rgba8(
                                &decoded_frames,
                                cols,
                                cw,
                                ch,
                                Some(&banner),
                            )
                        {
                            if grid_overlay {
                                meerai_studio_core::qa::draw_coordinate_grid_overlay_rgba8(
                                    sw,
                                    sh,
                                    &mut sheet_rgba,
                                );
                            }
                            let sheet_png =
                                meerai_studio_render::encode_rgba8_png(sw, sh, &sheet_rgba);
                            if let Some(img) = crate::visual_qa::make_tool_image_from_png(
                                &sheet_png,
                                Some("browser_contact_sheet.png".to_string()),
                            ) {
                                inline_images.push(img);
                            }
                        }
                    }
                } else {
                    for (cam_label, bytes) in captured_pngs.iter().take(4) {
                        let png_for_inline = if grid_overlay
                            && let Ok((pw, ph, mut rgba)) =
                                crate::sprite_png::decode_png_rgba8(bytes)
                        {
                            meerai_studio_core::qa::draw_coordinate_grid_overlay_rgba8(
                                pw, ph, &mut rgba,
                            );
                            meerai_studio_render::encode_rgba8_png(pw, ph, &rgba)
                        } else {
                            bytes.clone()
                        };
                        if let Some(img) = crate::visual_qa::make_tool_image_from_png(
                            &png_for_inline,
                            Some(format!("probe_{}.png", sanitize_camera_name(cam_label))),
                        ) {
                            inline_images.push(img);
                        }
                    }
                }
            }

            let filmstrip = if filmstrip_frames >= 2 {
                let mut frames_rgba: Vec<(String, u32, u32, Vec<u8>)> =
                    Vec::with_capacity(filmstrip_frames as usize);
                for f_idx in 0..filmstrip_frames {
                    if f_idx > 0 {
                        let step_expr = format!(
                            "(async () => {{\
                                if (window.__MEERAI_STUDIO__?.step) {{\
                                    for (let i = 0; i < {filmstrip_step_ticks}; i++) window.__MEERAI_STUDIO__.step({step_dt});\
                                }}\
                                await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));\
                                return true;\
                            }})()"
                        );
                        let _ = cdp
                            .call(
                                "Runtime.evaluate",
                                json!({ "expression": step_expr, "awaitPromise": true, "returnByValue": true }),
                            )
                            .await;
                    }
                    if let Ok(shot) = cdp
                        .call(
                            "Page.captureScreenshot",
                            json!({ "format": "png", "fromSurface": true }),
                        )
                        .await
                        && let Some(b64) = shot.get("data").and_then(Value::as_str)
                        && let Ok(bytes) = BASE64.decode(b64)
                        && let Ok((fw, fh, rgba)) = crate::sprite_png::decode_png_rgba8(&bytes)
                    {
                        frames_rgba.push((
                            format!("F{} T{}", f_idx, f_idx * filmstrip_step_ticks),
                            fw,
                            fh,
                            rgba,
                        ));
                    }
                }
                if frames_rgba.len() >= 2 {
                    let first = &frames_rgba[0];
                    let last = &frames_rgba[frames_rgba.len() - 1];
                    let loop_seam_delta = meerai_studio_core::qa::compute_loop_seam_delta(
                        first.1,
                        first.2,
                        &first.3,
                        last.1,
                        last.2,
                        &last.3,
                    )
                    .unwrap_or(0.0);
                    let mut static_pairs = 0usize;
                    for pair in frames_rgba.windows(2) {
                        let d = meerai_studio_core::qa::compute_loop_seam_delta(
                            pair[0].1,
                            pair[0].2,
                            &pair[0].3,
                            pair[1].1,
                            pair[1].2,
                            &pair[1].3,
                        )
                        .unwrap_or(0.0);
                        if d < 0.002 {
                            static_pairs += 1;
                        }
                    }
                    let static_frame_ratio = ((static_pairs as f64 / (frames_rgba.len() - 1) as f64)
                        * 10000.0)
                        .round()
                        / 10000.0;
                    let cols = if frames_rgba.len() <= 4 { 2 } else { 4 };
                    let (cw, ch) = if height > width { (135, 240) } else { (240, 135) };
                    let banner = format!(
                        "FILMSTRIP {}F  SEAM {:.3}  STATIC {:.0}%",
                        frames_rgba.len(),
                        loop_seam_delta,
                        static_frame_ratio * 100.0
                    );
                    let mut contact_sheet_rel_path = None;
                    if let Ok((sw, sh, sheet_rgba)) =
                        meerai_studio_core::qa::render_contact_sheet_rgba8(
                            &frames_rgba,
                            cols,
                            cw,
                            ch,
                            Some(&banner),
                        )
                    {
                        let sheet_png = meerai_studio_render::encode_rgba8_png(sw, sh, &sheet_rgba);
                        let sha = sha256_hex(&sheet_png);
                        match storage {
                            StudioBrowserCaptureStorage::ProjectRenders => {
                                let rel = format!("{STUDIO_RENDERS_DIR}/filmstrip_{}.png", &sha[..12]);
                                let _ = write_file_atomic(&base_root.join(&rel), &sheet_png);
                                contact_sheet_rel_path = Some(rel);
                            }
                            StudioBrowserCaptureStorage::EphemeralTmp => {
                                let rel = format!("{EPHEMERAL_PROBE_REL_DIR}/filmstrip_{}.png", &sha[..12]);
                                let _ = write_file_atomic(&base_root.join(&rel), &sheet_png);
                                contact_sheet_rel_path = Some(rel);
                            }
                            StudioBrowserCaptureStorage::None => {}
                        }
                        if attach_images
                            && inline_images.len() < 4
                            && let Some(img) = crate::visual_qa::make_tool_image_from_png(
                                &sheet_png,
                                Some("filmstrip.png".to_string()),
                            )
                        {
                            inline_images.push(img);
                        }
                    }
                    let mut onion_skin_rel_path = None;
                    if use_onion_skin {
                        let onion_inputs: Vec<(u32, u32, Vec<u8>)> = frames_rgba
                            .iter()
                            .map(|(_, fw, fh, rgba)| (*fw, *fh, rgba.clone()))
                            .collect();
                        if let Ok((ow, oh, onion_rgba)) =
                            meerai_studio_core::qa::render_onion_skin_rgba8(&onion_inputs)
                        {
                            let onion_png =
                                meerai_studio_render::encode_rgba8_png(ow, oh, &onion_rgba);
                            let sha = sha256_hex(&onion_png);
                            match storage {
                                StudioBrowserCaptureStorage::ProjectRenders => {
                                    let rel = format!("{STUDIO_RENDERS_DIR}/onion_{}.png", &sha[..12]);
                                    let _ = write_file_atomic(&base_root.join(&rel), &onion_png);
                                    onion_skin_rel_path = Some(rel);
                                }
                                StudioBrowserCaptureStorage::EphemeralTmp => {
                                    let rel = format!("{EPHEMERAL_PROBE_REL_DIR}/onion_{}.png", &sha[..12]);
                                    let _ = write_file_atomic(&base_root.join(&rel), &onion_png);
                                    onion_skin_rel_path = Some(rel);
                                }
                                StudioBrowserCaptureStorage::None => {}
                            }
                            if attach_images
                                && inline_images.len() < 4
                                && let Some(img) = crate::visual_qa::make_tool_image_from_png(
                                    &onion_png,
                                    Some("onion_skin.png".to_string()),
                                )
                            {
                                inline_images.push(img);
                            }
                        }
                    }
                    Some(StudioBrowserFilmstripReport {
                        frame_count: frames_rgba.len(),
                        step_ticks: filmstrip_step_ticks,
                        loop_seam_delta,
                        static_frame_ratio,
                        contact_sheet_rel_path,
                        onion_skin_rel_path,
                    })
                } else {
                    None
                }
            } else {
                None
            };

            let audio_analysis = if capture_audio_ms > 0 {
                let wait_expr = format!(
                    "(async () => {{\
                        if (!window.__MEERAI_AUDIO_TAP__) return null;\
                        const snap = window.__MEERAI_AUDIO_TAP__.frameCount();\
                        if (snap === 0) await new Promise(r => setTimeout(r, {capture_audio_ms}));\
                        return window.__MEERAI_AUDIO_TAP__.drain();\
                    }})()"
                );
                let val = cdp
                    .call(
                        "Runtime.evaluate",
                        json!({ "expression": wait_expr, "awaitPromise": true, "returnByValue": true }),
                    )
                    .await
                    .ok()
                    .and_then(|res| res.pointer("/result/value").cloned())
                    .filter(|v| v.is_object());
                if let Some(obj) = val
                    && let Some(b64) = obj.get("pcm16Base64").and_then(Value::as_str)
                    && !b64.is_empty()
                    && let Ok(pcm_bytes) = BASE64.decode(b64)
                    && pcm_bytes.len() >= 4
                {
                    let sample_rate = obj
                        .get("sampleRate")
                        .and_then(Value::as_u64)
                        .unwrap_or(44100) as u32;
                    let channels = obj
                        .get("channels")
                        .and_then(Value::as_u64)
                        .unwrap_or(2)
                        .clamp(1, 2) as u16;
                    let samples: Vec<f32> = pcm_bytes
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
                        .collect();
                    let wav = meerai_studio_core::audio::WavBuffer {
                        sample_rate,
                        channels,
                        samples,
                    };
                    let report = meerai_studio_core::audio::analyze_audio(&wav);
                    if attach_images && inline_images.len() < 4 {
                        let (aw, ah, rgba) =
                            meerai_studio_core::audio::render_audio_diagnostic_rgba8(
                                &wav, &report, 640, 420,
                            );
                        let png = meerai_studio_render::encode_rgba8_png(aw, ah, &rgba);
                        if let Some(img) = crate::visual_qa::make_tool_image_from_png(
                            &png,
                            Some("live_webaudio_diagnostic.png".to_string()),
                        ) {
                            inline_images.push(img);
                        }
                    }
                    Some(report)
                } else {
                    None
                }
            } else {
                None
            };

            Ok(StudioBrowserProbeOutput {
                report: StudioBrowserProbeReport {
                    url,
                    browser_path: binary_path,
                    browser_source: status.source,
                    console_errors: cdp.console_errors,
                    console_warnings: cdp.console_warnings,
                    page_exceptions: cdp.page_exceptions,
                    captures,
                    action_results,
                    flicker_analysis,
                    frame_time_report,
                    filmstrip,
                    audio_analysis,
                },
                inline_images,
            })
        }
        .await;

        guard.shutdown().await;
        if let Some(server) = static_server {
            server.shutdown();
        }
        probe_res
    }

    pub async fn probe_shader_with_images(
        &self,
        project_id: &str,
        req: StudioShaderProbeRequest,
        workspace_root: Option<&Path>,
    ) -> Result<StudioShaderProbeOutput, StudioError> {
        let project = self.get_project(project_id)?;
        let base_root = workspace_root.unwrap_or_else(|| Path::new(&project.root_path));
        let rel_path = req
            .rel_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let source = if let Some(src) = req.source.as_deref() {
            src.to_string()
        } else if let Some(rel) = rel_path {
            let full = crate::indexer::resolve_safe_path(&base_root.to_string_lossy(), rel)?;
            fs::read_to_string(&full.path)?
        } else {
            return Err(StudioError::InvalidInput(
                "provide either rel_path or source".to_string(),
            ));
        };
        let lower_path = rel_path.unwrap_or_default().to_ascii_lowercase();
        let kind = req
            .kind
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_else(|| {
                if lower_path.ends_with(".glsl")
                    || lower_path.ends_with(".vert")
                    || lower_path.ends_with(".frag")
                    || lower_path.ends_with(".comp")
                {
                    "glsl".to_string()
                } else {
                    "wgsl".to_string()
                }
            });
        let stage = req
            .stage
            .as_deref()
            .and_then(meerai_studio_render::ShaderStageKind::parse)
            .or_else(|| {
                if lower_path.ends_with(".vert") {
                    Some(meerai_studio_render::ShaderStageKind::Vertex)
                } else if lower_path.ends_with(".comp") {
                    Some(meerai_studio_render::ShaderStageKind::Compute)
                } else if lower_path.ends_with(".frag") {
                    Some(meerai_studio_render::ShaderStageKind::Fragment)
                } else {
                    None
                }
            });
        let lang = if kind == "glsl" {
            meerai_studio_render::ShaderLanguage::Glsl
        } else {
            meerai_studio_render::ShaderLanguage::Wgsl
        };
        let validation = meerai_studio_render::validate_shader(lang, stage, &source);
        if !validation.valid {
            return Ok(StudioShaderProbeOutput {
                report: StudioShaderProbeReport {
                    validation,
                    visual_probe_status: "skipped_static_validation_failed".to_string(),
                    console_errors: Vec::new(),
                    pixel_health: None,
                    temporal_delta: None,
                    warnings: Vec::new(),
                },
                inline_images: Vec::new(),
            });
        }
        if matches!(
            stage,
            Some(meerai_studio_render::ShaderStageKind::Vertex)
                | Some(meerai_studio_render::ShaderStageKind::Compute)
        ) {
            return Ok(StudioShaderProbeOutput {
                report: StudioShaderProbeReport {
                    validation,
                    visual_probe_status: "skipped_non_fragment_stage".to_string(),
                    console_errors: Vec::new(),
                    pixel_health: None,
                    temporal_delta: None,
                    warnings: Vec::new(),
                },
                inline_images: Vec::new(),
            });
        }
        let status = self.browser_status();
        let Some(binary_path) = status.binary_path.clone() else {
            return Ok(StudioShaderProbeOutput {
                report: StudioShaderProbeReport {
                    validation,
                    visual_probe_status: "skipped_no_chromium".to_string(),
                    console_errors: Vec::new(),
                    pixel_health: None,
                    temporal_delta: None,
                    warnings: Vec::new(),
                },
                inline_images: Vec::new(),
            });
        };

        let width = req.width.clamp(256, 1024);
        let height = req.height.clamp(256, 1024);
        let times = if req.times.len() >= 4 {
            [req.times[0], req.times[1], req.times[2], req.times[3]]
        } else {
            [0.0, 0.33, 0.66, 1.0]
        };
        let mut nonce = [0u8; 6];
        let _ = getrandom::fill(&mut nonce);
        let hex: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
        let tmp_dir = base_root.join(format!(".meerai/tmp/shader_probe_{hex}"));
        let _ = fs::create_dir_all(&tmp_dir);
        let html = build_shader_sweep_html(&kind, &source, width, height, times);
        let _ = write_file_atomic(&tmp_dir.join("index.html"), html.as_bytes());
        let server = match LoopbackStaticServer::start(tmp_dir.clone()).await {
            Ok(s) => s,
            Err(err) => {
                let _ = fs::remove_dir_all(&tmp_dir);
                return Err(err);
            }
        };
        let target_url = format!("http://127.0.0.1:{}/", server.port);

        let guard = match HeadlessBrowserGuard::launch(Path::new(&binary_path), width, height).await
        {
            Ok(g) => g,
            Err(err) => {
                server.shutdown();
                let _ = fs::remove_dir_all(&tmp_dir);
                return Ok(StudioShaderProbeOutput {
                    report: StudioShaderProbeReport {
                        validation,
                        visual_probe_status: format!("browser_launch_failed: {err}"),
                        console_errors: Vec::new(),
                        pixel_health: None,
                        temporal_delta: None,
                        warnings: Vec::new(),
                    },
                    inline_images: Vec::new(),
                });
            }
        };
        let (guard, debug_port) = guard;
        let run = async {
            let mut cdp = CdpClient::connect_page(debug_port).await?;
            let _ = cdp.call("Page.enable", json!({})).await?;
            let _ = cdp.call("Runtime.enable", json!({})).await?;
            let _ = cdp
                .call(
                    "Emulation.setDeviceMetricsOverride",
                    json!({ "width": width, "height": height, "deviceScaleFactor": 1.0, "mobile": false }),
                )
                .await?;
            let _ = cdp.call("Page.navigate", json!({ "url": target_url })).await?;
            cdp.pump_until_load_or_timeout(LOAD_EVENT_TIMEOUT).await;
            cdp.drain_events_for(Duration::from_millis(800)).await;
            let state_val = cdp
                .call(
                    "Runtime.evaluate",
                    json!({ "expression": "window.__SHADER_PROBE_STATUS__ || 'unknown'", "returnByValue": true }),
                )
                .await
                .ok()
                .and_then(|v| v.pointer("/result/value").and_then(Value::as_str).map(ToOwned::to_owned))
                .unwrap_or_else(|| "unknown".to_string());
            let shot = cdp
                .call(
                    "Page.captureScreenshot",
                    json!({ "format": "png", "fromSurface": true }),
                )
                .await?;
            let b64 = shot
                .get("data")
                .and_then(Value::as_str)
                .ok_or_else(|| StudioError::Internal("missing shader probe screenshot".to_string()))?;
            let png_bytes = BASE64
                .decode(b64)
                .map_err(|e| StudioError::Internal(format!("invalid shader screenshot base64: {e}")))?;
            let decoded = crate::sprite_png::decode_png_rgba8(&png_bytes).ok();
            let pixel_health = decoded.as_ref().and_then(|(pw, ph, rgba)| {
                meerai_studio_core::qa::analyze_rgba8_pixel_health(*pw, *ph, rgba).ok()
            });
            let mut temporal_delta = None;
            let mut warnings = Vec::new();
            if state_val == "ok"
                && let Some((pw, ph, rgba)) = decoded.as_ref()
                && *pw >= 64
                && *ph >= 64
            {
                let hw = pw / 2;
                let hh = ph / 2;
                let q = |qx: u32, qy: u32| {
                    meerai_studio_core::qa::crop_rgba8(
                        *pw,
                        *ph,
                        rgba,
                        meerai_studio_core::qa::ImageCropRect {
                            x: qx * hw,
                            y: qy * hh,
                            width: hw,
                            height: hh,
                        },
                    )
                    .ok()
                };
                if let Some((_, _, q0)) = q(0, 0) {
                    let mut max_delta = 0.0f64;
                    for (qx, qy) in [(1, 0), (0, 1), (1, 1)] {
                        if let Some((_, _, qi)) = q(qx, qy)
                            && let Ok(d) = meerai_studio_core::qa::compute_loop_seam_delta(
                                hw, hh, &q0, hw, hh, &qi,
                            )
                        {
                            max_delta = max_delta.max(d);
                        }
                    }
                    temporal_delta = Some(max_delta);
                    let time_span = (times[3] - times[0]).abs();
                    if time_span > 1e-3 && max_delta < 0.001 {
                        warnings.push("shader output is static across u_time sweep".to_string());
                    }
                }
            }
            let mut inline_images = Vec::new();
            if req.attach_image.unwrap_or(true)
                && state_val == "ok"
                && let Some(img) = crate::visual_qa::make_tool_image_from_png(
                    &png_bytes,
                    Some("shader_sweep_2x2.png".to_string()),
                )
            {
                inline_images.push(img);
            }
            Ok::<StudioShaderProbeOutput, StudioError>(StudioShaderProbeOutput {
                report: StudioShaderProbeReport {
                    validation: validation.clone(),
                    visual_probe_status: state_val,
                    console_errors: cdp.console_errors,
                    pixel_health,
                    temporal_delta,
                    warnings,
                },
                inline_images,
            })
        }
        .await;
        guard.shutdown().await;
        server.shutdown();
        let _ = fs::remove_dir_all(&tmp_dir);
        match run {
            Ok(out) => Ok(out),
            Err(err) => Ok(StudioShaderProbeOutput {
                report: StudioShaderProbeReport {
                    validation,
                    visual_probe_status: format!("visual_probe_error: {err}"),
                    console_errors: Vec::new(),
                    pixel_health: None,
                    temporal_delta: None,
                    warnings: Vec::new(),
                },
                inline_images: Vec::new(),
            }),
        }
    }
}

const WEBAUDIO_TAP_INIT_SCRIPT: &str = r#"(() => {
  if (window.__MEERAI_AUDIO_TAP__) return;
  const MAX_SAMPLES = 44100 * 5;
  const chunks = [];
  let totalFrames = 0;
  let sampleRate = 44100;
  let channels = 2;
  const contexts = [];
  const origConnect = AudioNode.prototype.connect;
  function attachTap(ctx, dest) {
    if (dest.__meeraiTapped) return;
    dest.__meeraiTapped = true;
    try {
      sampleRate = ctx.sampleRate || 44100;
      const proc = ctx.createScriptProcessor(1024, 2, 2);
      proc.__meeraiBypass = true;
      proc.onaudioprocess = (ev) => {
        if (totalFrames >= MAX_SAMPLES) return;
        const l = ev.inputBuffer.getChannelData(0);
        const r = ev.inputBuffer.numberOfChannels > 1 ? ev.inputBuffer.getChannelData(1) : l;
        const take = Math.min(l.length, MAX_SAMPLES - totalFrames);
        const buf = new Int16Array(take * 2);
        for (let i = 0; i < take; i++) {
          const lv = Math.max(-1, Math.min(1, l[i]));
          const rv = Math.max(-1, Math.min(1, r[i]));
          buf[i * 2] = Math.round(lv * 32767);
          buf[i * 2 + 1] = Math.round(rv * 32767);
        }
        chunks.push(buf);
        totalFrames += take;
      };
      dest.__meeraiProc = proc;
      origConnect.call(proc, dest);
    } catch (_) {}
  }
  const OrigCtx = window.AudioContext || window.webkitAudioContext;
  if (OrigCtx) {
    const Wrapped = function(...args) {
      const ctx = new OrigCtx(...args);
      contexts.push(ctx);
      attachTap(ctx, ctx.destination);
      return ctx;
    };
    Wrapped.prototype = OrigCtx.prototype;
    window.AudioContext = Wrapped;
    if (window.webkitAudioContext) window.webkitAudioContext = Wrapped;
  }
  AudioNode.prototype.connect = function(target, ...rest) {
    if (!this.__meeraiBypass && target && target.context && target === target.context.destination) {
      attachTap(target.context, target);
      if (target.__meeraiProc) {
        try { origConnect.call(this, target.__meeraiProc); } catch (_) {}
      }
    }
    return origConnect.call(this, target, ...rest);
  };
  const resumeAll = () => { for (const c of contexts) { try { if (c.state === 'suspended') c.resume(); } catch (_) {} } };
  window.addEventListener('pointerdown', resumeAll, { passive: true });
  window.addEventListener('keydown', resumeAll, { passive: true });
  window.__MEERAI_AUDIO_TAP__ = {
    frameCount: () => totalFrames,
    drain: () => {
      if (totalFrames === 0) return { sampleRate, channels, pcm16Base64: '' };
      const bytes = new Uint8Array(totalFrames * 4);
      let off = 0;
      for (const ch of chunks) {
        const u8 = new Uint8Array(ch.buffer, ch.byteOffset, ch.byteLength);
        bytes.set(u8, off);
        off += u8.byteLength;
      }
      chunks.length = 0;
      totalFrames = 0;
      let bin = '';
      for (let i = 0; i < bytes.length; i += 8192) {
        bin += String.fromCharCode.apply(null, bytes.subarray(i, i + 8192));
      }
      return { sampleRate, channels, pcm16Base64: btoa(bin) };
    }
  };
})();"#;

fn build_shader_sweep_html(
    kind: &str,
    source: &str,
    width: u32,
    height: u32,
    times: [f64; 4],
) -> String {
    let src_json = serde_json::to_string(source).unwrap_or_else(|_| "\"\"".to_string());
    let times_json =
        serde_json::to_string(&times).unwrap_or_else(|_| "[0,0.33,0.66,1]".to_string());
    if kind == "glsl" {
        format!(
            "<!doctype html><html><body style='margin:0;background:#10141c;overflow:hidden'>\
            <canvas id='c' width='{width}' height='{height}'></canvas>\
            <script>\
            window.__SHADER_PROBE_STATUS__='pending';\
            const src={src_json};const times={times_json};\
            const canvas=document.getElementById('c');\
            const gl=canvas.getContext('webgl2');\
            if(!gl){{window.__SHADER_PROBE_STATUS__='no_webgl2';}}else{{\
              const vsSrc='#version 300 es\\nin vec2 p;out vec2 vUv;void main(){{vUv=p*0.5+0.5;gl_Position=vec4(p,0.0,1.0);}}';\
              const comp=(t,s)=>{{const sh=gl.createShader(t);gl.shaderSource(sh,s);gl.compileShader(sh);if(!gl.getShaderParameter(sh,gl.COMPILE_STATUS)){{throw new Error(gl.getShaderInfoLog(sh)||'compile failed');}}return sh;}};\
              try{{\
                const vs=comp(gl.VERTEX_SHADER,vsSrc);\
                const fs=comp(gl.FRAGMENT_SHADER,src);\
                const prog=gl.createProgram();gl.attachShader(prog,vs);gl.attachShader(prog,fs);gl.linkProgram(prog);\
                if(!gl.getProgramParameter(prog,gl.LINK_STATUS))throw new Error(gl.getProgramInfoLog(prog)||'link failed');\
                gl.useProgram(prog);\
                const buf=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,buf);\
                gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,1,-1,-1,1,1,1]),gl.STATIC_DRAW);\
                const loc=gl.getAttribLocation(prog,'p');if(loc>=0){{gl.enableVertexAttribArray(loc);gl.vertexAttribPointer(loc,2,gl.FLOAT,false,0,0);}}\
                const uTime=gl.getUniformLocation(prog,'u_time');\
                const uRes=gl.getUniformLocation(prog,'u_resolution');\
                const hw=Math.floor({width}/2),hh=Math.floor({height}/2);\
                gl.enable(gl.SCISSOR_TEST);\
                for(let i=0;i<4;i++){{\
                  const x=(i%2)*hw,y=(1-Math.floor(i/2))*hh;\
                  gl.viewport(x,y,hw,hh);gl.scissor(x,y,hw,hh);\
                  if(uTime)gl.uniform1f(uTime,times[i]);\
                  if(uRes)gl.uniform2f(uRes,hw,hh);\
                  gl.drawArrays(gl.TRIANGLE_STRIP,0,4);\
                }}\
                gl.disable(gl.SCISSOR_TEST);\
                window.__SHADER_PROBE_STATUS__='ok';\
              }}catch(e){{console.error(String(e));window.__SHADER_PROBE_STATUS__='incompatible_standalone_shader';}}\
            }}\
            </script></body></html>"
        )
    } else {
        format!(
            "<!doctype html><html><body style='margin:0;background:#10141c;overflow:hidden'>\
            <canvas id='c' width='{width}' height='{height}'></canvas>\
            <script type='module'>\
            window.__SHADER_PROBE_STATUS__='pending';\
            const src={src_json};const times={times_json};\
            if(!navigator.gpu){{window.__SHADER_PROBE_STATUS__='no_webgpu';}}else{{\
              try{{\
                const adapter=await navigator.gpu.requestAdapter();\
                if(!adapter)throw new Error('no adapter');\
                const device=await adapter.requestDevice();\
                const canvas=document.getElementById('c');\
                const ctx=canvas.getContext('webgpu');\
                const format=navigator.gpu.getPreferredCanvasFormat();\
                ctx.configure({{device,format}});\
                const mod=device.createShaderModule({{code:src}});\
                const info=await mod.getCompilationInfo();\
                const errs=info.messages.filter(m=>m.type==='error');\
                if(errs.length>0)throw new Error(errs.map(m=>m.message).join('; '));\
                const pipeline=device.createRenderPipeline({{layout:'auto',vertex:{{module:mod,entryPoint:'vs_main'}},fragment:{{module:mod,entryPoint:'fs_main',targets:[{{format}}]}}}});\
                const hw=Math.floor({width}/2),hh=Math.floor({height}/2);\
                const enc=device.createCommandEncoder();\
                const pass=enc.beginRenderPass({{colorAttachments:[{{view:ctx.getCurrentTexture().createView(),loadOp:'clear',clearValue:{{r:0.06,g:0.08,b:0.11,a:1}},storeOp:'store'}}]}});\
                pass.setPipeline(pipeline);\
                for(let i=0;i<4;i++){{\
                  const x=(i%2)*hw,y=Math.floor(i/2)*hh;\
                  pass.setViewport(x,y,hw,hh,0,1);\
                  pass.draw(3);\
                }}\
                pass.end();device.queue.submit([enc.finish()]);\
                window.__SHADER_PROBE_STATUS__='ok';\
              }}catch(e){{console.error(String(e));window.__SHADER_PROBE_STATUS__='incompatible_standalone_shader';}}\
            }}\
            </script></body></html>"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_loopback_urls_and_rejects_remote_and_file_schemes() {
        assert!(validate_loopback_probe_url("http://127.0.0.1:5173/").is_ok());
        assert!(validate_loopback_probe_url("http://localhost:8080/app?cam=hero").is_ok());
        assert!(validate_loopback_probe_url("http://[::1]:3000/").is_ok());

        for bad in [
            "",
            "https://127.0.0.1:5173/",
            "http://example.com:80/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,hi",
            "http://127.0.0.1/",
            "http://user:pass@127.0.0.1:5173/",
            "http://127.0.0.1:0/",
            "http://127.0.0.1:5173/\n",
        ] {
            assert!(
                validate_loopback_probe_url(bad).is_err(),
                "expected reject for {bad}"
            );
        }
    }

    #[test]
    fn browser_probe_request_keeps_url_compatibility_and_parses_actions() {
        let legacy: StudioBrowserProbeRequest =
            serde_json::from_str(r#"{"url":"http://127.0.0.1:5173/"}"#).unwrap();
        assert_eq!(legacy.url.as_deref(), Some("http://127.0.0.1:5173/"));
        assert!(legacy.static_dir.is_none());
        assert!(!legacy.save_ephemeral);
        assert!(legacy.actions.is_empty());

        let modern: StudioBrowserProbeRequest = serde_json::from_str(
            r##"{
                "static_dir": "dist",
                "path": "play.html",
                "save_ephemeral": true,
                "actions": [
                    {"type": "click", "selector": "#start"},
                    {"type": "tap", "x": 100, "y": 200},
                    {"type": "key", "key": "Space", "hold_ms": 80},
                    {"type": "wait", "ms": 200},
                    {"type": "set_camera", "camera": "hero"},
                    {"type": "step", "ticks": 4, "dt_sec": 0.016},
                    {"type": "eval", "expression": "document.title"}
                ]
            }"##,
        )
        .unwrap();
        assert_eq!(modern.static_dir.as_deref(), Some("dist"));
        assert_eq!(modern.path.as_deref(), Some("play.html"));
        assert!(modern.save_ephemeral);
        assert_eq!(modern.actions.len(), 7);
    }

    #[tokio::test]
    async fn static_server_serves_dist_and_blocks_traversal_and_methods() {
        let tmp = tempfile::tempdir().unwrap();
        let dist = tmp.path().join("dist");
        fs::create_dir_all(&dist).unwrap();
        fs::write(dist.join("index.html"), "<h1>ok</h1>").unwrap();
        fs::write(dist.join("app.js"), "console.log('hi');").unwrap();
        fs::write(tmp.path().join("secret.txt"), "secret").unwrap();

        assert!(resolve_safe_static_dir(tmp.path(), "../etc").is_err());
        assert!(resolve_safe_static_dir(tmp.path(), "/etc").is_err());

        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("leak.txt"), "nope").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path(), tmp.path().join("link_out")).unwrap();
            assert!(resolve_safe_static_dir(tmp.path(), "link_out").is_err());
        }

        let serve_root = resolve_safe_static_dir(tmp.path(), "dist").unwrap();
        let server = LoopbackStaticServer::start(serve_root).await.unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let base = format!("http://127.0.0.1:{}", server.port);

        let root_resp = client.get(format!("{base}/")).send().await.unwrap();
        assert_eq!(root_resp.status(), reqwest::StatusCode::OK);
        assert!(
            root_resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap()
                .contains("text/html")
        );
        assert_eq!(root_resp.text().await.unwrap(), "<h1>ok</h1>");

        let js_resp = client.get(format!("{base}/app.js")).send().await.unwrap();
        assert_eq!(js_resp.status(), reqwest::StatusCode::OK);
        assert!(
            js_resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap()
                .contains("javascript")
        );

        let missing = client.get(format!("{base}/nope.js")).send().await.unwrap();
        assert_eq!(missing.status(), reqwest::StatusCode::NOT_FOUND);

        let post = client.post(format!("{base}/")).send().await.unwrap();
        assert_eq!(post.status(), reqwest::StatusCode::METHOD_NOT_ALLOWED);

        let mut raw = TcpStream::connect(("127.0.0.1", server.port))
            .await
            .unwrap();
        raw.write_all(b"GET /%2e%2e/secret.txt HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .await
            .unwrap();
        let mut resp = String::new();
        raw.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 403"), "unexpected: {resp}");

        server.shutdown();
    }

    #[test]
    fn resolve_preview_dir_detects_dist_and_rejects_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let dist = dir.path().join("dist");
        fs::create_dir_all(&dist).unwrap();
        fs::write(dist.join("index.html"), "<h1>game</h1>").unwrap();
        let empty = dir.path().join("empty");
        fs::create_dir_all(&empty).unwrap();

        let (resolved, rel) = resolve_preview_dir(dir.path(), None).unwrap();
        assert_eq!(rel, "dist");
        assert_eq!(resolved, fs::canonicalize(&dist).unwrap());
        assert_eq!(available_preview_dirs(dir.path()), vec!["dist".to_string()]);
        assert!(resolve_preview_dir(dir.path(), Some("../outside")).is_err());
        assert!(resolve_preview_dir(dir.path(), Some("empty")).is_err());
    }
}
