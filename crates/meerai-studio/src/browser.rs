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
use tokio::net::TcpStream;
use tokio::process::{Child, Command};

use crate::engine::StudioEngine;
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

const CFT_VERSIONS_URL: &str = "https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json";
const MAX_WS_MESSAGE_BYTES: usize = 32 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_CAMERAS: usize = 8;
const MAX_STEP_TICKS: u32 = 600;
const MAX_DIAGNOSTIC_ITEMS: usize = 100;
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioBrowserProbeRequest {
    pub url: String,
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
    pub save_snapshots: bool,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flicker_analysis: Option<meerai_studio_core::qa::FlickerAnalysisReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_time_report: Option<meerai_studio_core::qa::FrameTimeReport>,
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
    #[cfg(test)]
    fn from_stream(stream: S) -> Self {
        Self {
            stream,
            read_buf: Vec::new(),
        }
    }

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
        let project = self.get_project(project_id)?;
        let url = validate_loopback_probe_url(&req.url)?;
        let status = self.browser_status();
        let Some(binary_path) = status.binary_path.clone() else {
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

        let (guard, debug_port) =
            HeadlessBrowserGuard::launch(Path::new(&binary_path), width, height).await?;
        let probe_res = async {
            let mut cdp = CdpClient::connect_page(debug_port).await?;
            let _ = cdp.call("Page.enable", json!({})).await?;
            let _ = cdp.call("Runtime.enable", json!({})).await?;
            let _ = cdp.call("Log.enable", json!({})).await?;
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

            let mut captures = Vec::with_capacity(cameras.len());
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
                    try {\
                        if (window.__MEERAI_STUDIO__?.getState) studioState = window.__MEERAI_STUDIO__.getState();\
                        else if (window.__MEERAI_PREVIEW__?.getState) studioState = window.__MEERAI_PREVIEW__.getState();\
                    } catch (_) {}\
                    return {\
                        title: document.title || '',\
                        readyState: document.readyState || '',\
                        canvasCount: document.querySelectorAll('canvas').length,\
                        canvasWidth: c ? c.width : 0,\
                        canvasHeight: c ? c.height : 0,\
                        studioState,\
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

                let (snapshot_id, image_rel_path) = if req.save_snapshots {
                    let rel = format!(
                        "{STUDIO_RENDERS_DIR}/probe_{safe_cam}_{}.png",
                        &sha[..12]
                    );
                    let full = Path::new(&project.root_path).join(&rel);
                    write_file_atomic(&full, &png_bytes)?;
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
                } else {
                    (None, None)
                };

                let dom_metrics = diag
                    .get("domMetrics")
                    .cloned()
                    .and_then(|v| serde_json::from_value::<StudioBrowserDomMetrics>(v).ok())
                    .unwrap_or_default();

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
                });
            }

            if req.save_snapshots && captures.iter().any(|c| c.snapshot_id.is_some()) {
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

            Ok(StudioBrowserProbeReport {
                url,
                browser_path: binary_path,
                browser_source: status.source,
                console_errors: cdp.console_errors,
                console_warnings: cdp.console_warnings,
                page_exceptions: cdp.page_exceptions,
                captures,
                flicker_analysis,
                frame_time_report,
            })
        }
        .await;

        guard.shutdown().await;
        probe_res
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::{Store, StudioModule};

    use super::*;
    use crate::{CreateStudioProjectInput, StudioEngineConfig};

    struct DummyOpener;

    #[meerai_core::async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(
            &self,
            _id: &SessionId,
            _turn: &TurnId,
        ) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
            Ok(false)
        }
    }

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

    #[tokio::test]
    async fn ws_frame_codec_handles_masking_large_payloads_and_fragmentation() {
        let (a, b) = tokio::io::duplex(256 * 1024);
        let mut client = LoopbackWs::from_stream(a);
        let mut server = LoopbackWs::from_stream(b);

        let large = "x".repeat(70_000);
        let large_clone = large.clone();
        let send_task = tokio::spawn(async move {
            client.send_text(&large_clone).await.unwrap();
        });
        let received = server.read_message().await.unwrap();
        send_task.await.unwrap();
        assert_eq!(received.len(), large.len());
        assert_eq!(received, large);

        let (c, d) = tokio::io::duplex(16 * 1024);
        let mut rx = LoopbackWs::from_stream(c);
        let mut tx = d;
        let write_task = tokio::spawn(async move {
            tx.write_all(&[0x89, 0x02, b'h', b'i']).await.unwrap();
            tx.write_all(&[0x01, 0x03, b'a', b'b', b'c']).await.unwrap();
            tx.write_all(&[0x80, 0x02, b'd', b'e']).await.unwrap();
            let mut pong_hdr = [0u8; 2];
            tx.read_exact(&mut pong_hdr).await.unwrap();
            assert_eq!(pong_hdr[0] & 0x0F, 0xA);
            assert_ne!(pong_hdr[1] & 0x80, 0);
        });
        let msg = rx.read_message().await.unwrap();
        write_task.await.unwrap();
        assert_eq!(msg, "abcde");
    }

    #[test]
    fn cft_platform_and_browser_status_work() {
        let tmp = tempfile::tempdir().unwrap();
        let status = detect_browser_status(tmp.path());
        assert!(!status.platform.is_empty());
        assert!(status.managed_dir.contains("chrome-headless-shell"));
        assert!(validate_archive_entry_path("chrome-headless-shell/chrome").is_ok());
        assert!(validate_archive_entry_path("../escape").is_err());
        assert!(validate_archive_entry_path("/abs/path").is_err());
    }

    #[tokio::test]
    #[ignore]
    async fn live_chrome_cdp_probe_captures_canvas_state_and_errors() {
        let html = r#"<!doctype html>
<html><head><title>Probe Fixture</title></head>
<body style="margin:0;background:#10141d;">
<canvas id="c" width="640" height="360"></canvas>
<script>
  const ctx = document.getElementById('c').getContext('2d');
  let cam = 'hero';
  let t = 0;
  function draw() {
    ctx.fillStyle = cam === 'wide' ? '#2563eb' : '#e11d48';
    ctx.fillRect(0, 0, 640, 360);
    ctx.fillStyle = '#fff';
    ctx.fillRect(40 + t * 200, 80, 120, 120);
  }
  draw();
  window.__MEERAI_STUDIO__ = {
    setCamera(p) { cam = p; draw(); },
    step(dt) { t += dt; draw(); },
    getState() { return { camera: cam, timeSec: t }; },
  };
  console.error('probe-test-err');
</script></body></html>"#;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let body = html.to_string();
        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut req_buf = [0u8; 2048];
                let _ = sock.read(&mut req_buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });

        let proj_dir = tempfile::tempdir().unwrap();
        let data_dir = tempfile::tempdir().unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(data_dir.path().to_path_buf()),
            },
            Store::open(":memory:").unwrap(),
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "LiveProbe".to_string(),
                root_path: proj_dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let report = engine
            .probe_browser_url(
                &proj.id,
                StudioBrowserProbeRequest {
                    url: format!("http://127.0.0.1:{port}/"),
                    width: 640,
                    height: 360,
                    wait_ms: 250,
                    cameras: vec!["hero".to_string(), "wide".to_string()],
                    step_ticks: 5,
                    step_dt_sec: 1.0 / 60.0,
                    save_snapshots: true,
                    asset_id: None,
                    device_scale_factor: None,
                    mobile: false,
                    burst_frames: 0,
                    measure_frame_times_ms: 0,
                    target_fps: None,
                },
            )
            .await
            .unwrap();

        srv.abort();

        assert_eq!(report.captures.len(), 2);
        assert!(report.captures[0].png_bytes > 500);
        assert_eq!(report.captures[0].width_px, 640);
        assert_eq!(report.captures[0].height_px, 360);
        assert_eq!(report.captures[0].canvas_count, 1);
        assert_eq!(
            report.captures[0].studio_state.as_ref().unwrap()["camera"],
            json!("hero")
        );
        assert!(
            report.captures[0].studio_state.as_ref().unwrap()["timeSec"]
                .as_f64()
                .unwrap()
                > 0.0
        );
        assert_eq!(
            report.captures[1].studio_state.as_ref().unwrap()["camera"],
            json!("wide")
        );
        assert!(
            report
                .console_errors
                .iter()
                .any(|e| e.contains("probe-test-err")),
            "expected probe-test-err in {:?}",
            report.console_errors
        );
        let snaps = engine
            .store()
            .studio()
            .list_snapshots(&proj.id, 20)
            .unwrap();
        assert_eq!(snaps.len(), 2);
    }
}
