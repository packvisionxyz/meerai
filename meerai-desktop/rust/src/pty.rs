use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;

const MAX_BUFFER_BYTES: usize = 512 * 1024;
const EXIT_DRAIN_GRACE: Duration = Duration::from_millis(200);
const REAP_POLL_ATTEMPTS: usize = 5;
const REAP_POLL_INTERVAL: Duration = Duration::from_millis(10);

enum PtyLifecycle {
    Running,
    ChildExited { at: Instant, code: Option<i32> },
    ReaderClosed { code: Option<i32> },
}

struct PtyReadState {
    buffer: Vec<u8>,
    lifecycle: PtyLifecycle,
}

struct PtySession {
    master: Option<Box<dyn MasterPty + Send>>,
    writer: Arc<Mutex<Option<Box<dyn Write + Send>>>>,
    child: Option<Box<dyn Child + Send + Sync>>,
    state: Arc<Mutex<PtyReadState>>,
}

impl Drop for PtySession {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.writer.lock() {
            drop(guard.take());
        }
        drop(self.master.take());
        if let Some(child) = self.child.take() {
            reap_child(child);
        }
    }
}

fn reap_child(mut child: Box<dyn Child + Send + Sync>) {
    if child.try_wait().ok().flatten().is_some() {
        return;
    }
    let _ = child.kill();
    for _ in 0..REAP_POLL_ATTEMPTS {
        if child.try_wait().ok().flatten().is_some() {
            return;
        }
        thread::sleep(REAP_POLL_INTERVAL);
    }
    thread::spawn(move || {
        let _ = child.wait();
    });
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static SESSIONS: OnceLock<Mutex<HashMap<u64, PtySession>>> = OnceLock::new();

fn sessions() -> &'static Mutex<HashMap<u64, PtySession>> {
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn with_session<T>(
    id: u64,
    f: impl FnOnce(&mut PtySession) -> Result<T, String>,
) -> Result<T, String> {
    let mut map = sessions()
        .lock()
        .map_err(|_| "pty session table poisoned".to_string())?;
    let session = map
        .get_mut(&id)
        .ok_or_else(|| format!("unknown pty session: {id}"))?;
    f(session)
}

#[derive(Serialize)]
struct SpawnOutput {
    id: u64,
    shell: String,
    cwd: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReadOutput {
    data: String,
    exited: bool,
    exit_code: Option<i32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ForegroundProcessOutput {
    pid: Option<u32>,
    running: bool,
    command: Option<String>,
}

fn resolve_cwd(raw_cwd: &str) -> String {
    let trimmed = raw_cwd.trim();
    if !trimmed.is_empty() && Path::new(trimmed).is_dir() {
        return trimmed.to_string();
    }
    if let Ok(home) = std::env::var("HOME")
        && Path::new(&home).is_dir()
    {
        return home;
    }
    #[cfg(windows)]
    {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.trim().is_empty() && Path::new(&profile).is_dir() {
                return profile;
            }
        }
        if let (Ok(drive), Ok(path)) = (std::env::var("HOMEDRIVE"), std::env::var("HOMEPATH")) {
            let combined = format!("{drive}{path}");
            if !combined.trim().is_empty() && Path::new(&combined).is_dir() {
                return combined;
            }
        }
    }
    std::env::current_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| {
            if cfg!(windows) {
                "C:\\".to_string()
            } else {
                "/".to_string()
            }
        })
}

fn default_shell() -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        if let Ok(comspec) = std::env::var("COMSPEC") {
            if !comspec.trim().is_empty() {
                return (comspec, Vec::new());
            }
        }
        ("powershell.exe".to_string(), Vec::new())
    }
    #[cfg(not(windows))]
    {
        let fallback = if cfg!(target_os = "macos") {
            "/bin/zsh"
        } else {
            "/bin/sh"
        };
        let shell = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.trim().is_empty() && Path::new(s).exists())
            .unwrap_or_else(|| fallback.to_string());
        let args = if matches!(
            Path::new(&shell).file_name().and_then(|n| n.to_str()),
            Some("zsh" | "bash")
        ) {
            vec!["-l".to_string()]
        } else {
            Vec::new()
        };
        (shell, args)
    }
}

pub fn spawn(cwd: &str, cols: u16, rows: u16) -> Result<String, String> {
    let resolved_cwd = resolve_cwd(cwd);
    let (shell, args) = default_shell();
    let safe_cols = cols.max(20);
    let safe_rows = rows.max(5);

    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: safe_rows,
            cols: safe_cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|err| format!("openpty failed: {err}"))?;

    let mut cmd = CommandBuilder::new(&shell);
    for arg in &args {
        cmd.arg(arg);
    }
    cmd.cwd(&resolved_cwd);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");

    let child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|err| format!("spawn shell failed: {err}"))?;
    drop(pair.slave);

    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|err| format!("clone reader failed: {err}"))?;
    let writer = pair
        .master
        .take_writer()
        .map_err(|err| format!("take writer failed: {err}"))?;

    let state = Arc::new(Mutex::new(PtyReadState {
        buffer: Vec::new(),
        lifecycle: PtyLifecycle::Running,
    }));
    let reader_state = Arc::clone(&state);

    thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if let Ok(mut guard) = reader_state.lock() {
                        guard.buffer.extend_from_slice(&chunk[..n]);
                        if guard.buffer.len() > MAX_BUFFER_BYTES {
                            let drop_count = guard.buffer.len() - MAX_BUFFER_BYTES;
                            guard.buffer.drain(0..drop_count);
                        }
                    } else {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        if let Ok(mut guard) = reader_state.lock() {
            let code = match guard.lifecycle {
                PtyLifecycle::Running => None,
                PtyLifecycle::ChildExited { code, .. } | PtyLifecycle::ReaderClosed { code } => {
                    code
                }
            };
            guard.lifecycle = PtyLifecycle::ReaderClosed { code };
        }
    });

    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let session = PtySession {
        master: Some(pair.master),
        writer: Arc::new(Mutex::new(Some(writer))),
        child: Some(child),
        state,
    };
    sessions()
        .lock()
        .map_err(|_| "pty session table poisoned".to_string())?
        .insert(id, session);

    crate::to_json(&SpawnOutput {
        id,
        shell,
        cwd: resolved_cwd,
    })
}

pub fn read(id: u64) -> Result<String, String> {
    let (bytes, exited, exit_code) = with_session(id, |session| {
        let mut waited_exit_code = None;
        let mut child_just_exited = false;
        if let Some(child) = session.child.as_mut()
            && let Ok(Some(status)) = child.try_wait()
        {
            child_just_exited = true;
            waited_exit_code = Some(status.exit_code() as i32);
        }

        let mut guard = session
            .state
            .lock()
            .map_err(|_| "pty read state poisoned".to_string())?;
        if child_just_exited && matches!(guard.lifecycle, PtyLifecycle::Running) {
            guard.lifecycle = PtyLifecycle::ChildExited {
                at: Instant::now(),
                code: waited_exit_code,
            };
        }
        let bytes = std::mem::take(&mut guard.buffer);
        let (done, exit_code) = match guard.lifecycle {
            PtyLifecycle::Running => (false, None),
            PtyLifecycle::ChildExited { at, code } => (at.elapsed() >= EXIT_DRAIN_GRACE, code),
            PtyLifecycle::ReaderClosed { code } => (true, code),
        };
        let exited = bytes.is_empty() && done;
        Ok((bytes, exited, exit_code))
    })?;

    crate::to_json(&ReadOutput {
        data: STANDARD.encode(bytes),
        exited,
        exit_code,
    })
}

pub fn write(id: u64, bytes: &[u8]) -> Result<String, String> {
    let writer_arc = with_session(id, |session| Ok(Arc::clone(&session.writer)))?;
    let mut guard = writer_arc
        .lock()
        .map_err(|_| "pty writer lock poisoned".to_string())?;
    let writer = guard
        .as_mut()
        .ok_or_else(|| format!("pty session closed: {id}"))?;
    writer
        .write_all(bytes)
        .map_err(|err| format!("pty write failed: {err}"))?;
    writer
        .flush()
        .map_err(|err| format!("pty flush failed: {err}"))?;
    Ok("{}".to_string())
}

pub fn resize(id: u64, cols: u16, rows: u16) -> Result<String, String> {
    with_session(id, |session| {
        let master = session
            .master
            .as_ref()
            .ok_or_else(|| format!("pty session closed: {id}"))?;
        master
            .resize(PtySize {
                rows: rows.max(5),
                cols: cols.max(20),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|err| format!("pty resize failed: {err}"))?;
        Ok("{}".to_string())
    })
}

pub fn close(id: u64) -> Result<String, String> {
    let session = sessions()
        .lock()
        .map_err(|_| "pty session table poisoned".to_string())?
        .remove(&id);
    drop(session);
    Ok("{}".to_string())
}

#[cfg(unix)]
fn normalize_command_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let name = Path::new(trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(trimmed)
        .trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

#[cfg(target_os = "linux")]
fn lookup_process_command(pid: u32) -> Option<String> {
    let raw = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    normalize_command_name(&raw)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn lookup_process_command(pid: u32) -> Option<String> {
    let pid_arg = pid.to_string();
    let by_pid = std::process::Command::new("ps")
        .args(["-o", "comm=", "-p", &pid_arg])
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| text.lines().find_map(normalize_command_name));
    if by_pid.is_some() {
        return by_pid;
    }
    std::process::Command::new("ps")
        .args(["-o", "comm=", "-g", &pid_arg])
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| text.lines().find_map(normalize_command_name))
}

#[cfg(not(unix))]
fn lookup_process_command(_pid: u32) -> Option<String> {
    None
}

pub fn foreground_process(id: u64) -> Result<String, String> {
    let fg_pid = with_session(id, |session| {
        let exited_child = session
            .child
            .as_mut()
            .and_then(|child| child.try_wait().ok().flatten())
            .is_some();
        let exited_state = session
            .state
            .lock()
            .map_err(|_| "pty read state poisoned".to_string())
            .map(|guard| !matches!(guard.lifecycle, PtyLifecycle::Running))?;
        if exited_child || exited_state {
            return Ok(None);
        }
        #[cfg(unix)]
        {
            let shell_pid = session.child.as_ref().and_then(|c| c.process_id());
            let fg_pgrp = session
                .master
                .as_ref()
                .and_then(|m| m.process_group_leader());
            if let (Some(shell_pid), Some(fg_pid)) = (shell_pid, fg_pgrp)
                && fg_pid > 0
                && (fg_pid as u32) != shell_pid
            {
                return Ok(Some(fg_pid as u32));
            }
        }
        Ok(None)
    })?;
    let output = match fg_pid {
        Some(pid) => ForegroundProcessOutput {
            pid: Some(pid),
            running: true,
            command: lookup_process_command(pid),
        },
        None => ForegroundProcessOutput {
            pid: None,
            running: false,
            command: None,
        },
    };
    serde_json::to_string(&output).map_err(|err| err.to_string())
}
