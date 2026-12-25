use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use meerai_common::hf::{
    HF_METADATA_FILE_NAME, HfDownloadDetectedFiles, HfDownloadDirSource, HfDownloadRequest,
    HfDownloadState, HfDownloadStatus, HfModelSource, HfRepoMetadata, detect_downloaded_gguf_files,
    discover_models_in_dir, hf_local_model_dir, parse_hf_progress_from_logs,
    resolve_hf_download_root, validate_hf_download_request,
};
use tokio::process::Command;
use tokio::sync::oneshot;

use crate::process_util::{
    LogBuffer, find_binary, format_exit_error_for, push_log_line, snapshot_logs, spawn_log_reader,
    terminate_child,
};

const CANCEL_POLL_ATTEMPTS: usize = 40;
const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(100);

struct ActiveDownload {
    cancel_tx: Option<oneshot::Sender<()>>,
    pid: u32,
    repo_id: String,
    include: Vec<String>,
    download_root: String,
    download_root_source: HfDownloadDirSource,
    local_dir: String,
    logs: Arc<Mutex<LogBuffer>>,
}

#[derive(Default)]
struct HfDownloadRuntime {
    active: Option<ActiveDownload>,
    last_state: HfDownloadState,
    last_repo_id: Option<String>,
    last_include: Vec<String>,
    last_download_root: Option<String>,
    last_download_root_source: Option<HfDownloadDirSource>,
    last_local_dir: Option<String>,
    last_error: Option<String>,
    last_logs: Vec<String>,
    last_detected: Option<HfDownloadDetectedFiles>,
    last_discovered_models: Vec<meerai_common::hf::HfLocalModel>,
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
        let state = self.inner.lock().await;
        if let Some(active) = state.active.as_ref() {
            let recent_logs = snapshot_logs(&active.logs);
            let progress = parse_hf_progress_from_logs(&recent_logs);
            return HfDownloadStatus {
                state: HfDownloadState::Running,
                binary_found,
                binary_name,
                repo_id: Some(active.repo_id.clone()),
                include: active.include.clone(),
                download_root: Some(active.download_root.clone()),
                download_root_source: Some(active.download_root_source),
                local_dir: Some(active.local_dir.clone()),
                pid: Some(active.pid),
                last_error: None,
                recent_logs,
                detected: None,
                registered_preset: false,
                progress,
                discovered_models: Vec::new(),
            };
        }

        let (download_root, download_root_source) = match (
            state.last_download_root.clone(),
            state.last_download_root_source,
        ) {
            (Some(root), Some(src)) if state.last_state != HfDownloadState::Idle => {
                (Some(root), Some(src))
            }
            _ => {
                let (dir, src) = resolve_hf_download_root(None, hf_dir_override);
                (dir.map(|p| p.display().to_string()), Some(src))
            }
        };

        let mut progress = parse_hf_progress_from_logs(&state.last_logs);
        if state.last_state == HfDownloadState::Completed
            && let Some(ref mut p) = progress
        {
            p.percent = Some(100);
        }

        HfDownloadStatus {
            state: state.last_state,
            binary_found,
            binary_name,
            repo_id: state.last_repo_id.clone(),
            include: state.last_include.clone(),
            download_root,
            download_root_source,
            local_dir: state.last_local_dir.clone(),
            pid: None,
            last_error: state.last_error.clone(),
            recent_logs: state.last_logs.clone(),
            detected: state.last_detected.clone(),
            registered_preset: false,
            progress,
            discovered_models: state.last_discovered_models.clone(),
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
            if state.active.is_some() {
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
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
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

            let mut child = cmd
                .spawn()
                .with_context(|| format!("failed to spawn {}", binary_path.display()))?;
            let pid = child.id().unwrap_or(0);
            if let Some(stdout) = child.stdout.take() {
                spawn_log_reader(stdout, logs.clone());
            }
            if let Some(stderr) = child.stderr.take() {
                spawn_log_reader(stderr, logs.clone());
            }

            state.last_state = HfDownloadState::Running;
            state.last_repo_id = Some(req.repo_id.clone());
            state.last_include = req.include.clone();
            state.last_download_root = Some(root_str.clone());
            state.last_download_root_source = Some(root_source);
            state.last_local_dir = Some(local_dir_str.clone());
            state.last_error = None;
            state.last_logs.clear();
            state.last_detected = None;
            state.last_discovered_models.clear();
            state.active = Some(ActiveDownload {
                cancel_tx: Some(cancel_tx),
                pid,
                repo_id: req.repo_id.clone(),
                include: req.include.clone(),
                download_root: root_str.clone(),
                download_root_source: root_source,
                local_dir: local_dir_str.clone(),
                logs: logs.clone(),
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
                        guard.last_state = HfDownloadState::Cancelled;
                        guard.last_error = None;
                        guard.last_logs = final_logs;
                        guard.last_detected = None;
                        guard.last_discovered_models.clear();
                        guard.active = None;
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
                        guard.last_state = HfDownloadState::Completed;
                        guard.last_error = None;
                        guard.last_logs = final_logs;
                        guard.last_detected = Some(detected);
                        guard.last_discovered_models = discovered_models;
                        guard.active = None;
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
                        guard.last_state = HfDownloadState::Failed;
                        guard.last_error = Some(error);
                        guard.last_logs = final_logs;
                        guard.last_detected = None;
                        guard.last_discovered_models.clear();
                        guard.active = None;
                    }
                    DownloadOutcome::Exited(Err(err)) => {
                        let msg = format!("failed waiting for hf download: {err}");
                        push_log_line(&logs, format!("[meerai] {msg}"));
                        let final_logs = snapshot_logs(&logs);
                        let mut guard = inner.lock().await;
                        guard.last_state = HfDownloadState::Failed;
                        guard.last_error = Some(msg);
                        guard.last_logs = final_logs;
                        guard.last_detected = None;
                        guard.last_discovered_models.clear();
                        guard.active = None;
                    }
                }
            });
        }

        Ok(self.status(hf_dir_override).await)
    }

    pub async fn cancel(&self, hf_dir_override: Option<&str>) -> Result<HfDownloadStatus> {
        let tx = {
            let mut state = self.inner.lock().await;
            state.active.as_mut().and_then(|a| a.cancel_tx.take())
        };
        if let Some(cancel_tx) = tx {
            let _ = cancel_tx.send(());
            for _ in 0..CANCEL_POLL_ATTEMPTS {
                {
                    let state = self.inner.lock().await;
                    if state.active.is_none() {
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
    use std::fs;

    #[tokio::test]
    async fn start_reports_missing_binary() {
        let manager = HfDownloadManager::new(vec!["meerai-nonexistent-hf-bin".to_string()]);
        let err = manager
            .start(
                HfDownloadRequest {
                    repo_id: "org/model".to_string(),
                    ..HfDownloadRequest::default()
                },
                None,
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("not found in PATH"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn downloads_standalone_writes_metadata_and_discovers_models() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let script = tmp.path().join("fake-hf");
        fs::write(
            &script,
            r#"#!/bin/sh
echo "args=$*"
echo "hf_home=$HF_HOME xet=$HF_XET_CACHE pb=$HF_HUB_DISABLE_PROGRESS_BARS"
printf '\rModel-IQ3_XXS-00001-of-00002.gguf:  42%%|████| 5.12G/12.2G [00:31<00:43, 164MB/s]\n' >&2
dir=""
prev=""
for a in "$@"; do
  if [ "$prev" = "--local-dir" ]; then
    dir="$a"
  fi
  prev="$a"
done
mkdir -p "$dir/ngram"
touch "$dir/Model-IQ3_XXS-00001-of-00002.gguf"
touch "$dir/Model-IQ3_XXS-00002-of-00002.gguf"
touch "$dir/ngram/Model-ngram-BF16.gguf"
touch "$dir/mmproj-Model-BF16.gguf"
"#,
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

        let target = tmp.path().join("hf-root");
        let manager = HfDownloadManager::new(vec![script.display().to_string()]);

        let started = manager
            .start(
                HfDownloadRequest {
                    repo_id: "https://huggingface.co/org/Sample-GGUF#images".to_string(),
                    include: vec![
                        "*IQ3_XXS*.gguf".to_string(),
                        "ngram/*BF16*".to_string(),
                        "mmproj-*".to_string(),
                    ],
                    target_dir: Some(target.display().to_string()),
                    ..HfDownloadRequest::default()
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(started.state, HfDownloadState::Running);

        let mut final_status = started;
        for _ in 0..50 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            final_status = manager.status(None).await;
            if !final_status.state.is_running() {
                break;
            }
        }
        assert_eq!(
            final_status.state,
            HfDownloadState::Completed,
            "logs: {:?}",
            final_status.recent_logs
        );
        assert!(!final_status.registered_preset);
        assert_eq!(final_status.discovered_models.len(), 1);
        assert_eq!(
            final_status.discovered_models[0].ollama_ref,
            "hf.co/org/Sample-GGUF:IQ3_XXS"
        );
        let meta_path = hf_local_model_dir(&target, "org/Sample-GGUF").join(HF_METADATA_FILE_NAME);
        assert!(meta_path.is_file());
        assert!(
            final_status
                .recent_logs
                .iter()
                .any(|l| l.contains("--include *IQ3_XXS*.gguf --include ngram/*BF16*"))
        );
        assert!(
            final_status
                .recent_logs
                .iter()
                .any(|l| l.contains(&format!("hf_home={}", target.display())))
        );
        assert_eq!(
            final_status
                .detected
                .as_ref()
                .and_then(|d| d.preset_id.as_deref()),
            Some("org/Sample-GGUF:IQ3_XXS")
        );
        let progress = final_status.progress.as_ref().expect("progress parsed");
        assert_eq!(progress.percent, Some(100));
        assert_eq!(progress.transferred.as_deref(), Some("5.12G"));
        assert_eq!(progress.total.as_deref(), Some("12.2G"));
        assert_eq!(progress.speed.as_deref(), Some("164MB/s"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cancels_running_download() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let script = tmp.path().join("slow-hf");
        fs::write(
            &script,
            "#!/bin/sh\necho starting\nwhile true; do sleep 1; done\n",
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

        let target = tmp.path().join("hf-cancel");
        let manager = HfDownloadManager::new(vec![script.display().to_string()]);
        let started = manager
            .start(
                HfDownloadRequest {
                    repo_id: "org/slow-model".to_string(),
                    target_dir: Some(target.display().to_string()),
                    ..HfDownloadRequest::default()
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(started.state, HfDownloadState::Running);

        let cancelled = manager.cancel(None).await.unwrap();
        assert_eq!(cancelled.state, HfDownloadState::Cancelled);
        assert!(
            cancelled
                .recent_logs
                .iter()
                .any(|l| l.contains("[meerai] hf download cancelled"))
        );
    }
}
