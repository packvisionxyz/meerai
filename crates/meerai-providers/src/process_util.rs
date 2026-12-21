use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};

const MAX_LOG_LINES: usize = 400;
const MAX_LOG_LINE_BYTES: usize = 4096;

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

    fn push_line(&mut self, raw: String) {
        let line = sanitize_log_line(raw.trim_end_matches(['\r', '\n']));
        if self.last_was_carriage {
            self.last_was_carriage = false;
            if let Some(back) = self.lines.back_mut() {
                *back = line;
                return;
            }
        }
        self.last_was_carriage = false;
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

pub(crate) fn spawn_log_reader<R>(mut reader: R, logs: Arc<Mutex<LogBuffer>>)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        let mut pending: Vec<u8> = Vec::new();
        let mut saw_cr = false;

        loop {
            match reader.read(&mut buf).await {
                Ok(0) => {
                    if !pending.is_empty() {
                        let line = String::from_utf8_lossy(&pending).into_owned();
                        if saw_cr {
                            if let Ok(mut guard) = logs.lock() {
                                guard.push_progress(line);
                            }
                        } else {
                            push_log_line(&logs, line);
                        }
                    }
                    break;
                }
                Ok(n) => {
                    for &byte in &buf[..n] {
                        if saw_cr {
                            saw_cr = false;
                            if byte == b'\n' {
                                let line = String::from_utf8_lossy(&pending).into_owned();
                                pending.clear();
                                push_log_line(&logs, line);
                                continue;
                            }
                            let line = String::from_utf8_lossy(&pending).into_owned();
                            pending.clear();
                            if let Ok(mut guard) = logs.lock() {
                                guard.push_progress(line);
                            }
                        }
                        if byte == b'\n' {
                            let line = String::from_utf8_lossy(&pending).into_owned();
                            pending.clear();
                            push_log_line(&logs, line);
                        } else if byte == b'\r' {
                            saw_cr = true;
                        } else if pending.len() < MAX_LOG_LINE_BYTES * 2 {
                            pending.push(byte);
                        }
                    }
                    if !pending.is_empty() {
                        let line = String::from_utf8_lossy(&pending).into_owned();
                        if let Ok(mut guard) = logs.lock() {
                            guard.push_progress(line);
                        }
                    }
                }
                Err(_) => break,
            }
        }
    });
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
