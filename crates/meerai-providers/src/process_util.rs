use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};

const MAX_LOG_LINES: usize = 400;
const MAX_LOG_LINE_BYTES: usize = 4096;
const PROGRESS_BAR_MATCH_WINDOW: usize = 6;

fn progress_bar_label(line: &str) -> Option<&str> {
    let pos = line.find("%|")?;
    let prefix = line[..pos].trim_end();
    let digit_start = prefix
        .rfind(|c: char| !c.is_ascii_digit())
        .map(|i| i + 1)
        .unwrap_or(0);
    let digits = &prefix[digit_start..];
    if digits.is_empty() {
        return None;
    }
    let label = prefix[..digit_start].trim();
    (!label.is_empty()).then_some(label)
}

pub(crate) struct LogBuffer {
    lines: VecDeque<String>,
    last_was_carriage: bool,
}

impl LogBuffer {
    pub(crate) fn new() -> Self {
        Self {
            lines: VecDeque::with_capacity(MAX_LOG_LINES),
            last_was_carriage: false,
        }
    }

    fn replace_matching_bar(&mut self, line: &str) -> bool {
        let Some(label) = progress_bar_label(line) else {
            return false;
        };
        let len = self.lines.len();
        let start = len.saturating_sub(PROGRESS_BAR_MATCH_WINDOW);
        for idx in (start..len).rev() {
            if progress_bar_label(&self.lines[idx]) == Some(label) {
                self.lines[idx] = line.to_string();
                return true;
            }
        }
        false
    }

    fn push_line(&mut self, raw: String) {
        let has_escape = raw.contains('\x1b');
        let line = sanitize_log_line(raw.trim_end_matches(['\r', '\n']));
        if has_escape && line.is_empty() {
            return;
        }
        if self.replace_matching_bar(&line) {
            self.last_was_carriage = false;
            return;
        }
        if self.last_was_carriage {
            self.last_was_carriage = false;
            if let Some(back) = self.lines.back_mut() {
                *back = line;
                return;
            }
        }
        self.last_was_carriage = false;
        if self.lines.back().is_some_and(|prev| prev == &line) {
            return;
        }
        if self.lines.len() >= MAX_LOG_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    fn push_progress(&mut self, raw: String) {
        let line = sanitize_log_line(raw.trim_end_matches(['\r', '\n']));
        if line.is_empty() {
            return;
        }
        if self.replace_matching_bar(&line) {
            self.last_was_carriage = true;
            return;
        }
        if self.last_was_carriage
            && let Some(back) = self.lines.back_mut()
        {
            *back = line;
            return;
        }
        if self.lines.len() >= MAX_LOG_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
        self.last_was_carriage = true;
    }

    fn snapshot(&self) -> Vec<String> {
        self.lines.iter().cloned().collect()
    }
}

fn sanitize_log_line(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(MAX_LOG_LINE_BYTES));
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() && out.len() < MAX_LOG_LINE_BYTES {
        if bytes[i] == 0x1b {
            match bytes.get(i + 1) {
                Some(&b'[') => {
                    i += 2;
                    while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                        i += 1;
                    }
                    if i < bytes.len() {
                        i += 1;
                    }
                }
                Some(&b']') => {
                    i += 2;
                    while i < bytes.len() {
                        if bytes[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if bytes[i] == 0x1b && bytes.get(i + 1) == Some(&b'\\') {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                }
                Some(_) => {
                    i += 2;
                }
                None => {
                    i += 1;
                }
            }
            continue;
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        i += ch.len_utf8();
        if ch == '\t' {
            if out.len() + 2 > MAX_LOG_LINE_BYTES {
                break;
            }
            out.push_str("  ");
            continue;
        }
        if ch.is_control() {
            continue;
        }
        if out.len() + ch.len_utf8() > MAX_LOG_LINE_BYTES {
            break;
        }
        out.push(ch);
    }
    out
}

pub(crate) fn push_log_line(logs: &Arc<Mutex<LogBuffer>>, line: String) {
    if let Ok(mut guard) = logs.lock() {
        guard.push_line(line);
    }
}

pub(crate) fn snapshot_logs(logs: &Arc<Mutex<LogBuffer>>) -> Vec<String> {
    logs.lock()
        .map(|guard| guard.snapshot())
        .unwrap_or_default()
}

pub(crate) fn format_exit_error_for(label: &str, code: Option<i32>, logs: &[String]) -> String {
    let base = match code {
        Some(code) => format!("{label} exited with status {code}"),
        None => format!("{label} terminated by signal"),
    };
    let tail: Vec<&str> = logs
        .iter()
        .rev()
        .filter(|line| !line.trim().is_empty())
        .take(3)
        .map(String::as_str)
        .collect();
    if tail.is_empty() {
        base
    } else {
        let joined: Vec<&str> = tail.into_iter().rev().collect();
        format!("{base}: {}", joined.join(" | "))
    }
}

pub(crate) struct ManagedLocalServer<M> {
    pub(crate) child: Child,
    pub(crate) pid: u32,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) logs: Arc<Mutex<LogBuffer>>,
    pub(crate) meta: M,
}

pub(crate) struct ManagedServerRuntime<M> {
    pub(crate) managed: Option<ManagedLocalServer<M>>,
    pub(crate) last_error: Option<String>,
    pub(crate) last_logs: Vec<String>,
}

impl<M> Default for ManagedServerRuntime<M> {
    fn default() -> Self {
        Self {
            managed: None,
            last_error: None,
            last_logs: Vec::new(),
        }
    }
}

impl<M> ManagedServerRuntime<M> {
    pub(crate) fn reap_if_exited(&mut self, label: &str) {
        let Some(managed) = self.managed.as_mut() else {
            return;
        };
        match managed.child.try_wait() {
            Ok(Some(status)) => {
                let exit_note = match status.code() {
                    Some(code) => format!("[meerai] {label} exited with status {code}"),
                    None => format!("[meerai] {label} terminated by signal"),
                };
                push_log_line(&managed.logs, exit_note);
                let logs = snapshot_logs(&managed.logs);
                let error = if status.success() {
                    None
                } else {
                    Some(format_exit_error_for(label, status.code(), &logs))
                };
                self.last_logs = logs;
                self.last_error = error;
                self.managed = None;
            }
            Ok(None) => {}
            Err(err) => {
                self.last_error = Some(format!("Failed to check {label} status: {err}"));
                self.managed = None;
            }
        }
    }
}

pub(crate) async fn terminate_child(child: &mut Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id() {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
        if tokio::time::timeout(Duration::from_secs(3), child.wait())
            .await
            .is_ok()
        {
            return;
        }
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

struct LogLineParser {
    pending: Vec<u8>,
    saw_cr: bool,
}

impl LogLineParser {
    fn new() -> Self {
        Self {
            pending: Vec::new(),
            saw_cr: false,
        }
    }

    fn push_chunk(&mut self, chunk: &[u8], logs: &Arc<Mutex<LogBuffer>>) {
        for &byte in chunk {
            if self.saw_cr {
                self.saw_cr = false;
                if byte == b'\n' {
                    let line = String::from_utf8_lossy(&self.pending).into_owned();
                    self.pending.clear();
                    push_log_line(logs, line);
                    continue;
                }
                let line = String::from_utf8_lossy(&self.pending).into_owned();
                self.pending.clear();
                if let Ok(mut guard) = logs.lock() {
                    guard.push_progress(line);
                }
            }
            if byte == b'\n' {
                let line = String::from_utf8_lossy(&self.pending).into_owned();
                self.pending.clear();
                push_log_line(logs, line);
            } else if byte == b'\r' {
                self.saw_cr = true;
            } else if self.pending.len() < MAX_LOG_LINE_BYTES * 2 {
                self.pending.push(byte);
            }
        }
        if !self.pending.is_empty() {
            let line = String::from_utf8_lossy(&self.pending).into_owned();
            if let Ok(mut guard) = logs.lock() {
                guard.push_progress(line);
            }
        }
    }

    fn finish(&mut self, logs: &Arc<Mutex<LogBuffer>>) {
        if !self.pending.is_empty() {
            let line = String::from_utf8_lossy(&self.pending).into_owned();
            self.pending.clear();
            if self.saw_cr {
                if let Ok(mut guard) = logs.lock() {
                    guard.push_progress(line);
                }
            } else {
                push_log_line(logs, line);
            }
        }
        self.saw_cr = false;
    }
}

pub(crate) fn spawn_log_reader<R>(mut reader: R, logs: Arc<Mutex<LogBuffer>>)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        let mut parser = LogLineParser::new();

        loop {
            match reader.read(&mut buf).await {
                Ok(0) | Err(_) => {
                    parser.finish(&logs);
                    break;
                }
                Ok(n) => {
                    parser.push_chunk(&buf[..n], &logs);
                }
            }
        }
    });
}

#[cfg(unix)]
pub(crate) fn spawn_blocking_log_reader(mut reader: std::fs::File, logs: Arc<Mutex<LogBuffer>>) {
    use std::io::Read;

    tokio::task::spawn_blocking(move || {
        let mut buf = [0u8; 4096];
        let mut parser = LogLineParser::new();

        loop {
            match reader.read(&mut buf) {
                Ok(0) => {
                    parser.finish(&logs);
                    break;
                }
                Ok(n) => {
                    parser.push_chunk(&buf[..n], &logs);
                }
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    parser.finish(&logs);
                    break;
                }
            }
        }
    });
}

#[cfg(unix)]
pub(crate) struct PtyPair {
    pub(crate) master: std::fs::File,
    pub(crate) slave: std::fs::File,
}

#[cfg(unix)]
pub(crate) fn open_output_pty(cols: u16, rows: u16) -> Option<PtyPair> {
    use std::os::unix::io::{AsRawFd, FromRawFd};

    let mut master_fd: libc::c_int = -1;
    let mut slave_fd: libc::c_int = -1;
    let mut ws = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let rc = unsafe {
        libc::openpty(
            &mut master_fd,
            &mut slave_fd,
            std::ptr::null_mut(),
            std::ptr::null_mut() as _,
            &mut ws as *mut libc::winsize as _,
        )
    };
    if rc != 0 || master_fd < 0 || slave_fd < 0 {
        return None;
    }
    let master = unsafe { std::fs::File::from_raw_fd(master_fd) };
    let slave = unsafe { std::fs::File::from_raw_fd(slave_fd) };

    // FD_CLOEXEC prevents the child from inheriting the master fd so EOF/EIO fires on exit.
    for fd in [master.as_raw_fd(), slave.as_raw_fd()] {
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) } != 0 {
            return None;
        }
    }

    unsafe {
        let mut termios: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(slave.as_raw_fd(), &mut termios) == 0 {
            termios.c_lflag &= !libc::ECHO;
            let _ = libc::tcsetattr(slave.as_raw_fd(), libc::TCSANOW, &termios);
        }
    }

    Some(PtyPair { master, slave })
}

pub(crate) fn find_binary(binary: &str) -> Option<PathBuf> {
    let direct = Path::new(binary);
    if direct.components().count() > 1 {
        return direct.is_file().then(|| direct.to_path_buf());
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(binary);
            if candidate.is_file() {
                return Some(candidate);
            }
            #[cfg(windows)]
            {
                let exe = dir.join(format!("{binary}.exe"));
                if exe.is_file() {
                    return Some(exe);
                }
            }
        }
    }
    #[cfg(unix)]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let local_bin = PathBuf::from(home).join(".local").join("bin").join(binary);
            if local_bin.is_file() {
                return Some(local_bin);
            }
        }
        for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
            let candidate = Path::new(dir).join(binary);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
