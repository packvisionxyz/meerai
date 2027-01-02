use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use meerai_common::hf::{
    HF_METADATA_FILE_NAME, HfDownloadDetectedFiles, HfDownloadDirSource, HfDownloadProgress,
    HfDownloadRequest, HfDownloadState, HfDownloadStatus, HfModelSource, HfRepoMetadata,
    detect_downloaded_gguf_files, discover_models_in_dir, format_hf_bytes, format_hf_speed,
    has_byte_progress, hf_local_model_dir, parse_hf_progress_from_logs, resolve_hf_download_root,
    validate_hf_download_request,
};
use tokio::process::Command;
use tokio::sync::oneshot;

use crate::process_util::{
    LogBuffer, find_binary, format_exit_error_for, push_log_line, snapshot_logs, spawn_log_reader,
    terminate_child,
};
#[cfg(unix)]
use crate::process_util::{open_output_pty, spawn_blocking_log_reader};

const CANCEL_POLL_ATTEMPTS: usize = 40;
const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(100);
const MAX_MEASURE_DEPTH: usize = 6;
const SPEED_MIN_ELAPSED_SECS: f64 = 1.0;
const SPEED_STALE_SECS: f64 = 6.0;

#[derive(Default)]
struct DiskProgressTracker {
    last_sample: Option<(Instant, u64)>,
    last_speed_bps: Option<f64>,
}

impl DiskProgressTracker {
    fn record(&mut self, bytes: u64, now: Instant) -> Option<f64> {
        let Some((prev_time, prev_bytes)) = self.last_sample else {
            self.last_sample = Some((now, bytes));
            return None;
        };
        let elapsed = now.duration_since(prev_time).as_secs_f64();
        if elapsed >= SPEED_MIN_ELAPSED_SECS {
            if bytes > prev_bytes {
                self.last_speed_bps = Some((bytes - prev_bytes) as f64 / elapsed);
                self.last_sample = Some((now, bytes));
            } else if elapsed >= SPEED_STALE_SECS {
                self.last_speed_bps = None;
                self.last_sample = Some((now, bytes));
            }
        }
        self.last_speed_bps
    }
}

fn measure_dir_bytes(dir: &Path) -> u64 {
    fn walk(dir: &Path, depth: usize, total: &mut u64) {
        if depth > MAX_MEASURE_DEPTH {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.file_type().is_dir() {
                walk(&path, depth + 1, total);
            } else if meta.file_type().is_file()
                && entry.file_name().to_string_lossy() != HF_METADATA_FILE_NAME
            {
                *total = total.saturating_add(meta.len());
            }
        }
    }

    let mut total = 0u64;
    walk(dir, 0, &mut total);
    total
}

struct ActiveDownload {
    pid: u32,
    repo_id: String,
    local_dir: String,
    local_dir_path: PathBuf,
    cancel_tx: Option<oneshot::Sender<()>>,
    disk_tracker: Arc<Mutex<DiskProgressTracker>>,
    logs: Arc<Mutex<LogBuffer>>,
    include: Vec<String>,
    download_root: String,
    download_root_source: HfDownloadDirSource,
}

struct FinishedDownload {
    state: HfDownloadState,
    repo_id: Option<String>,
    include: Vec<String>,
    download_root: Option<String>,
    download_root_source: Option<HfDownloadDirSource>,
    local_dir: Option<String>,
    error: Option<String>,
    logs: Vec<String>,
    detected: Option<HfDownloadDetectedFiles>,
    discovered_models: Vec<meerai_common::hf::HfLocalModel>,
}

#[derive(Default)]
enum DownloadState {
    #[default]
    Idle,
    Running(ActiveDownload),
    Finished(FinishedDownload),
}

impl DownloadState {
    fn is_running(&self) -> bool {
        matches!(self, Self::Running(_))
    }

    fn finish_running(
        &mut self,
        state: HfDownloadState,
        error: Option<String>,
        logs: Vec<String>,
        detected: Option<HfDownloadDetectedFiles>,
        discovered_models: Vec<meerai_common::hf::HfLocalModel>,
    ) {
        let prev = std::mem::replace(self, Self::Idle);
        let finished = match prev {
            Self::Running(active) => FinishedDownload {
                state,
                repo_id: Some(active.repo_id),
                include: active.include,
                download_root: Some(active.download_root),
                download_root_source: Some(active.download_root_source),
                local_dir: Some(active.local_dir),
                error,
                logs,
                detected,
                discovered_models,
            },
            Self::Finished(prev) => FinishedDownload {
                state,
                error,
                logs,
                detected,
                discovered_models,
                ..prev
            },
            Self::Idle => FinishedDownload {
                state,
                repo_id: None,
                include: Vec::new(),
                download_root: None,
                download_root_source: None,
                local_dir: None,
                error,
                logs,
                detected,
                discovered_models,
            },
        };
        *self = Self::Finished(finished);
    }
}

#[derive(Default)]
struct HfDownloadRuntime {
    state: DownloadState,
}

pub struct HfDownloadManager {
    inner: Arc<tokio::sync::Mutex<HfDownloadRuntime>>,
    binaries: Vec<String>,
}

impl Default for HfDownloadManager {
    fn default() -> Self {
        Self::new(vec!["hf".to_string(), "huggingface-cli".to_string()])
    }
}

impl HfDownloadManager {
    pub fn new(binaries: Vec<String>) -> Self {
        Self {
            inner: Arc::new(tokio::sync::Mutex::new(HfDownloadRuntime::default())),
            binaries,
        }
    }

    fn resolve_binary(&self) -> Option<(String, PathBuf)> {
        for name in &self.binaries {
            if let Some(path) = find_binary(name) {
                let label = std::path::Path::new(name)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(name.as_str())
                    .to_string();
                return Some((label, path));
            }
        }
        None
    }

    pub async fn status(&self, hf_dir_override: Option<&str>) -> HfDownloadStatus {
        let resolved_bin = self.resolve_binary();
        let binary_found = resolved_bin.is_some();
        let binary_name = resolved_bin.map(|(name, _)| name);
        let active_snapshot = {
            let runtime = self.inner.lock().await;
            if let DownloadState::Running(active) = &runtime.state {
                Some((
                    active.pid,
                    active.repo_id.clone(),
                    active.include.clone(),
                    active.download_root.clone(),
                    active.download_root_source,
                    active.local_dir.clone(),
                    active.local_dir_path.clone(),
                    Arc::clone(&active.disk_tracker),
                    snapshot_logs(&active.logs),
                ))
            } else {
                None
            }
        };
        if let Some((
            pid,
            repo_id,
            include,
            download_root,
            download_root_source,
            local_dir,
            local_dir_path,
            disk_tracker,
            recent_logs,
        )) = active_snapshot
        {
            let mut progress = parse_hf_progress_from_logs(&recent_logs);
            if !progress.as_ref().is_some_and(has_byte_progress) {
                let dir_bytes =
                    tokio::task::spawn_blocking(move || measure_dir_bytes(&local_dir_path))
                        .await
                        .unwrap_or(0);
                let speed_bps = disk_tracker
                    .lock()
                    .ok()
                    .and_then(|mut tracker| tracker.record(dir_bytes, Instant::now()));
                if dir_bytes > 0 {
                    let label = match progress.as_ref() {
                        Some(p) => match (
                            p.current_file.as_deref(),
                            p.transferred.as_deref(),
                            p.total.as_deref(),
                        ) {
                            (Some(file), Some(tx), Some(tot)) if !has_byte_progress(p) => {
                                format!("{file} ({tx}/{tot})")
                            }
                            (Some(file), _, _) => file.to_string(),
                            _ => "Downloading".to_string(),
                        },
                        None => "Downloading".to_string(),
                    };
                    let summary_line = progress.and_then(|p| p.summary_line);
                    progress = Some(HfDownloadProgress {
                        percent: None,
                        transferred: Some(format_hf_bytes(dir_bytes)),
                        total: None,
                        speed: speed_bps.map(format_hf_speed),
                        eta: None,
                        current_file: Some(label),
                        summary_line,
                    });
                }
            }
            return HfDownloadStatus {
                state: HfDownloadState::Running,
                binary_found,
                binary_name,
                repo_id: Some(repo_id),
                include,
                download_root: Some(download_root),
                download_root_source: Some(download_root_source),
                local_dir: Some(local_dir),
                pid: Some(pid),
                last_error: None,
                recent_logs,
                detected: None,
                registered_preset: false,
                progress,
                discovered_models: Vec::new(),
            };
        }

        let runtime = self.inner.lock().await;

        let finished = match &runtime.state {
            DownloadState::Finished(f) => Some(f),
            DownloadState::Idle | DownloadState::Running(_) => None,
        };
        let last_state = finished.map_or(HfDownloadState::Idle, |f| f.state);

        let (download_root, download_root_source) =
            match finished.and_then(|f| f.download_root.clone().zip(f.download_root_source)) {
                Some((root, src)) if last_state != HfDownloadState::Idle => (Some(root), Some(src)),
                _ => {
                    let (dir, src) = resolve_hf_download_root(None, hf_dir_override);
                    (dir.map(|p| p.display().to_string()), Some(src))
                }
            };

        let mut progress = finished
            .map(|f| parse_hf_progress_from_logs(&f.logs))
            .unwrap_or(None);
        if last_state == HfDownloadState::Completed
            && let Some(ref mut p) = progress
        {
            p.percent = Some(100);
        }

        HfDownloadStatus {
            state: last_state,
            binary_found,
            binary_name,
            repo_id: finished.and_then(|f| f.repo_id.clone()),
            include: finished.map_or_else(Vec::new, |f| f.include.clone()),
            download_root,
            download_root_source,
            local_dir: finished.and_then(|f| f.local_dir.clone()),
            pid: None,
            last_error: finished.and_then(|f| f.error.clone()),
            recent_logs: finished.map_or_else(Vec::new, |f| f.logs.clone()),
            detected: finished.and_then(|f| f.detected.clone()),
            registered_preset: false,
            progress,
            discovered_models: finished.map_or_else(Vec::new, |f| f.discovered_models.clone()),
        }
    }

    pub async fn start(
        &self,
        request: HfDownloadRequest,
        hf_dir_override: Option<&str>,
    ) -> Result<HfDownloadStatus> {
        let req = validate_hf_download_request(&request)?;
        let Some((binary_name, binary_path)) = self.resolve_binary() else {
            bail!(
                "Hugging Face CLI not found in PATH ({})",
                self.binaries.join(", ")
            );
        };
        let (root_opt, root_source) =
            resolve_hf_download_root(req.target_dir.as_deref(), hf_dir_override);
        let Some(root) = root_opt else {
            bail!("Could not resolve Hugging Face download directory");
        };
        let local_dir = hf_local_model_dir(&root, &req.repo_id);
        tokio::fs::create_dir_all(&local_dir)
            .await
            .with_context(|| format!("failed to create {}", local_dir.display()))?;

        let meta_path = local_dir.join(HF_METADATA_FILE_NAME);
        let meta = HfRepoMetadata {
            repo_id: req.repo_id.clone(),
            revision: req.revision.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&meta) {
            let _ = tokio::fs::write(&meta_path, json).await;
        }

        let root_str = root.display().to_string();
        let local_dir_str = local_dir.display().to_string();
        let (cancel_tx, cancel_rx) = oneshot::channel::<()>();

        {
            let mut state = self.inner.lock().await;
            if state.state.is_running() {
                bail!("A Hugging Face download is already running");
            }

            let mut cmd = Command::new(&binary_path);
            let mut arg_display = vec![
                binary_path.display().to_string(),
                "download".to_string(),
                req.repo_id.clone(),
            ];
            cmd.arg("download").arg(&req.repo_id);
            if let Some(rev) = req.revision.as_deref() {
                cmd.arg("--revision").arg(rev);
                arg_display.push("--revision".to_string());
                arg_display.push(rev.to_string());
            }
            if !req.include.is_empty() {
                if binary_name == "huggingface-cli" {
                    cmd.arg("--include");
                    arg_display.push("--include".to_string());
                    for pat in &req.include {
                        cmd.arg(pat);
                        arg_display.push(pat.clone());
                    }
                } else {
                    for pat in &req.include {
                        cmd.arg("--include").arg(pat);
                        arg_display.push("--include".to_string());
                        arg_display.push(pat.clone());
                    }
                }
            }
            cmd.arg("--local-dir").arg(&local_dir);
            arg_display.push("--local-dir".to_string());
            arg_display.push(local_dir_str.clone());

            cmd.env_remove("MEERAI_VAULT_PASSPHRASE")
                .env_remove("MEERAI_HUB_VAULT_PASSPHRASE")
                .env_remove("MEERAI_STUDIO_VAULT_PASSPHRASE")
                .env("HF_HUB_DISABLE_PROGRESS_BARS", "0")
                .env("PYTHONUNBUFFERED", "1")
                .stdin(Stdio::null())
                .kill_on_drop(true);
            if std::env::var_os("TERM").is_none() {
                cmd.env("TERM", "xterm-256color");
            }
            if std::env::var_os("TQDM_MININTERVAL").is_none() {
                cmd.env("TQDM_MININTERVAL", "0.5");
            }
            if std::env::var_os("COLUMNS").is_none() {
                cmd.env("COLUMNS", "120");
            }

            match root_source {
                HfDownloadDirSource::RequestOverride | HfDownloadDirSource::ConfigOverride => {
                    cmd.env("HF_HOME", &root);
                    if std::env::var_os("HF_XET_CACHE").is_none() {
                        cmd.env("HF_XET_CACHE", root.join("xet"));
                    }
                }
                HfDownloadDirSource::HfHome => {}
                HfDownloadDirSource::HfHubCache
                | HfDownloadDirSource::LlamaCache
                | HfDownloadDirSource::Default => {
                    if std::env::var_os("HF_XET_CACHE").is_none() {
                        cmd.env("HF_XET_CACHE", root.join("xet"));
                    }
                    if std::env::var_os("HF_HUB_CACHE").is_none() {
                        cmd.env("HF_HUB_CACHE", &root);
                    }
                }
            }

            let logs = Arc::new(Mutex::new(LogBuffer::new()));
            push_log_line(
                &logs,
                format!("[meerai] running: {}", arg_display.join(" ")),
            );
            push_log_line(
                &logs,
                format!(
                    "[meerai] download root: {root_str} ({})",
                    root_source.display_label()
                ),
            );

            #[cfg(unix)]
            let pty_master = match open_output_pty(120, 30) {
                Some(pty) => match pty.slave.try_clone() {
                    Ok(slave_out) => {
                        cmd.stdout(Stdio::from(slave_out))
                            .stderr(Stdio::from(pty.slave));
                        Some(pty.master)
                    }
                    Err(_) => {
                        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
                        None
                    }
                },
                None => {
                    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
                    None
                }
            };
            #[cfg(not(unix))]
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

            let mut child = cmd
                .spawn()
                .with_context(|| format!("failed to spawn {}", binary_path.display()))?;
            let pid = child.id().unwrap_or(0);
            // Drop cmd immediately so the parent retains no slave PTY fd and EOF/EIO fires on exit.
            drop(cmd);

            #[cfg(unix)]
            if let Some(master) = pty_master {
                spawn_blocking_log_reader(master, logs.clone());
            } else {
                if let Some(stdout) = child.stdout.take() {
                    spawn_log_reader(stdout, logs.clone());
                }
                if let Some(stderr) = child.stderr.take() {
                    spawn_log_reader(stderr, logs.clone());
                }
            }
            #[cfg(not(unix))]
            {
                if let Some(stdout) = child.stdout.take() {
                    spawn_log_reader(stdout, logs.clone());
                }
                if let Some(stderr) = child.stderr.take() {
                    spawn_log_reader(stderr, logs.clone());
                }
            }

            state.state = DownloadState::Running(ActiveDownload {
                pid,
                repo_id: req.repo_id.clone(),
                local_dir: local_dir_str.clone(),
                local_dir_path: local_dir.clone(),
                cancel_tx: Some(cancel_tx),
                disk_tracker: Arc::new(Mutex::new(DiskProgressTracker::default())),
                logs: logs.clone(),
                include: req.include.clone(),
                download_root: root_str.clone(),
                download_root_source: root_source,
            });

            let inner = Arc::clone(&self.inner);
            let repo_id = req.repo_id.clone();
            let include = req.include.clone();
            tokio::spawn(async move {
                let outcome = tokio::select! {
                    status = child.wait() => DownloadOutcome::Exited(status),
                    _ = cancel_rx => {
                        terminate_child(&mut child).await;
                        DownloadOutcome::Cancelled
                    }
                };

                match outcome {
                    DownloadOutcome::Cancelled => {
                        push_log_line(&logs, "[meerai] hf download cancelled".to_string());
                        let final_logs = snapshot_logs(&logs);
                        let mut guard = inner.lock().await;
                        guard.state.finish_running(
                            HfDownloadState::Cancelled,
                            None,
                            final_logs,
                            None,
                            Vec::new(),
                        );
                    }
                    DownloadOutcome::Exited(Ok(status)) if status.success() => {
                        push_log_line(&logs, "[meerai] hf download completed".to_string());
                        let local_dir_scan = local_dir.clone();
                        let repo_scan = repo_id.clone();
                        let include_scan = include.clone();
                        let (detected, discovered_models) =
                            tokio::task::spawn_blocking(move || {
                                let detected = detect_downloaded_gguf_files(
                                    &local_dir_scan,
                                    &repo_scan,
                                    &include_scan,
                                );
                                let discovered = discover_models_in_dir(
                                    &local_dir_scan,
                                    &repo_scan,
                                    HfModelSource::LocalDir,
                                );
                                (detected, discovered)
                            })
                            .await
                            .unwrap_or_default();

                        if let Some(ref model) = detected.model {
                            push_log_line(&logs, format!("[meerai] detected model: {model}"));
                        } else if let Some(mlx) = discovered_models
                            .iter()
                            .find(|m| m.format == meerai_common::hf::HfModelFormat::Mlx)
                        {
                            push_log_line(
                                &logs,
                                format!("[meerai] detected MLX model: {}", mlx.model_path),
                            );
                        } else {
                            push_log_line(
                                &logs,
                                "[meerai] warning: no primary .gguf model file detected"
                                    .to_string(),
                            );
                        }
                        if !detected.shards.is_empty() {
                            push_log_line(
                                &logs,
                                format!("[meerai] detected shard: {}", detected.shards.join(",")),
                            );
                        }
                        if let Some(ref mmproj) = detected.mmproj {
                            push_log_line(&logs, format!("[meerai] detected mmproj: {mmproj}"));
                        }
                        if let Some(ref draft) = detected.draft {
                            push_log_line(&logs, format!("[meerai] detected model-draft: {draft}"));
                        }
                        if !discovered_models.is_empty() {
                            push_log_line(
                                &logs,
                                format!(
                                    "[meerai] {} local model(s) ready for discovery",
                                    discovered_models.len()
                                ),
                            );
                        }

                        let final_logs = snapshot_logs(&logs);
                        let mut guard = inner.lock().await;
                        guard.state.finish_running(
                            HfDownloadState::Completed,
                            None,
                            final_logs,
                            Some(detected),
                            discovered_models,
                        );
                    }
                    DownloadOutcome::Exited(Ok(status)) => {
                        let note = match status.code() {
                            Some(code) => format!("[meerai] hf exited with status {code}"),
                            None => "[meerai] hf terminated by signal".to_string(),
                        };
                        push_log_line(&logs, note);
                        let final_logs = snapshot_logs(&logs);
                        let error =
                            format_exit_error_for("hf download", status.code(), &final_logs);
                        let mut guard = inner.lock().await;
                        guard.state.finish_running(
                            HfDownloadState::Failed,
                            Some(error),
                            final_logs,
                            None,
                            Vec::new(),
                        );
                    }
                    DownloadOutcome::Exited(Err(err)) => {
                        let msg = format!("failed waiting for hf download: {err}");
                        push_log_line(&logs, format!("[meerai] {msg}"));
                        let final_logs = snapshot_logs(&logs);
                        let mut guard = inner.lock().await;
                        guard.state.finish_running(
                            HfDownloadState::Failed,
                            Some(msg),
                            final_logs,
                            None,
                            Vec::new(),
                        );
                    }
                }
            });
        }

        Ok(self.status(hf_dir_override).await)
    }

    pub async fn cancel(&self, hf_dir_override: Option<&str>) -> Result<HfDownloadStatus> {
        let tx = {
            let mut runtime = self.inner.lock().await;
            match &mut runtime.state {
                DownloadState::Running(active) => active.cancel_tx.take(),
                DownloadState::Idle | DownloadState::Finished(_) => None,
            }
        };
        if let Some(cancel_tx) = tx {
            let _ = cancel_tx.send(());
            for _ in 0..CANCEL_POLL_ATTEMPTS {
                {
                    let runtime = self.inner.lock().await;
                    if !runtime.state.is_running() {
                        break;
                    }
                }
                tokio::time::sleep(CANCEL_POLL_INTERVAL).await;
            }
        }
        Ok(self.status(hf_dir_override).await)
    }
}

enum DownloadOutcome {
    Exited(std::io::Result<std::process::ExitStatus>),
    Cancelled,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn hf_download_uses_pty_and_reports_byte_progress_until_completion() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().expect("tempdir");
        let script_path = temp.path().join("fake-hf");
        let script = r#"#!/bin/sh
if [ ! -t 2 ]; then
  exit 99
fi
local_dir=""
while [ $# -gt 0 ]; do
  if [ "$1" = "--local-dir" ]; then
    shift
    local_dir="$1"
  fi
  shift
done
printf 'Fetching 2 files:   0%%|          | 0/2 [00:00<?, ?it/s]\r' >&2
dd if=/dev/zero of="$local_dir/model.gguf" bs=1024 count=64 2>/dev/null
sleep 0.4
printf 'model.gguf:  50%%|#####     | 32.0KB/64.0KB [00:01<00:01, 32.0KB/s]\r' >&2
sleep 0.3
exit 0
"#;
        std::fs::write(&script_path, script).expect("write fake hf");
        let mut perms = std::fs::metadata(&script_path)
            .expect("stat fake hf")
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script_path, perms).expect("chmod fake hf");

        let manager = HfDownloadManager::new(vec![script_path.display().to_string()]);
        let target_dir = temp.path().join("root");
        let req = HfDownloadRequest {
            repo_id: "org/test-gguf".to_string(),
            include: Vec::new(),
            revision: None,
            target_dir: Some(target_dir.display().to_string()),
        };

        let started = manager.start(req, None).await.expect("start download");
        assert_eq!(started.state, HfDownloadState::Running);

        let mut saw_byte_progress = false;
        let mut final_status = started;
        for _ in 0..50 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let status = manager.status(None).await;
            if status.state == HfDownloadState::Running
                && status.progress.as_ref().is_some_and(has_byte_progress)
            {
                saw_byte_progress = true;
            }
            if !status.state.is_running() {
                final_status = status;
                break;
            }
            final_status = status;
        }

        assert!(
            saw_byte_progress,
            "expected byte progress while running, logs: {:?}",
            final_status.recent_logs
        );
        assert_eq!(
            final_status.state,
            HfDownloadState::Completed,
            "unexpected state: {:?}, error: {:?}, logs: {:?}",
            final_status.state,
            final_status.last_error,
            final_status.recent_logs
        );
    }
}
