use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use meerai_common::llama_cpp::{
    LlamaCacheCleanupResult, LlamaCacheSource, LlamaServerRunState, LlamaServerStatus,
    default_models_ini, loopback_bind_target, resolve_llama_cache_dir_with_override,
    validate_models_ini,
};
use tokio::process::{Child, Command};

use crate::process_util::{
    LogBuffer, find_binary, format_exit_error_for, push_log_line, snapshot_logs, spawn_log_reader,
    terminate_child,
};

const START_POLL_ATTEMPTS: usize = 20;
const START_POLL_INTERVAL: Duration = Duration::from_millis(250);

fn resolved_cache(
    cache_dir_override: Option<&str>,
) -> (Option<String>, Option<LlamaCacheSource>, Option<String>) {
    let clean_override = cache_dir_override
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let (dir, source) = resolve_llama_cache_dir_with_override(clean_override.as_deref());
    (
        dir.map(|p| p.display().to_string()),
        Some(source),
        clean_override,
    )
}

pub fn clean_llama_cache_dir(dir: &Path) -> Result<LlamaCacheCleanupResult> {
    if !dir.exists() {
        return Ok(LlamaCacheCleanupResult {
            path: dir.display().to_string(),
            removed_entries: 0,
            freed_bytes: 0,
        });
    }
    let meta = fs::symlink_metadata(dir)
        .with_context(|| format!("failed to inspect {}", dir.display()))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        bail!(
            "Refusing to clean non-directory or symlink cache path: {}",
            dir.display()
        );
    }
    let canonical =
        fs::canonicalize(dir).with_context(|| format!("failed to resolve {}", dir.display()))?;
    validate_cleanable_cache_dir(&canonical)?;

    let mut removed_entries = 0usize;
    let mut freed_bytes = 0u64;
    for entry in fs::read_dir(&canonical)
        .with_context(|| format!("failed to read {}", canonical.display()))?
    {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let path = entry.path();
        let entry_meta = fs::symlink_metadata(&path)?;
        if entry_meta.file_type().is_symlink() {
            continue;
        }
        if entry_meta.is_dir() && is_cache_artifact_dir(&name_str) {
            let size = dir_size_bytes(&path);
            fs::remove_dir_all(&path)
                .with_context(|| format!("failed to remove {}", path.display()))?;
            removed_entries += 1;
            freed_bytes = freed_bytes.saturating_add(size);
        } else if entry_meta.is_file() && is_cache_artifact_file(&name_str) {
            let size = entry_meta.len();
            fs::remove_file(&path)
                .with_context(|| format!("failed to remove {}", path.display()))?;
            removed_entries += 1;
            freed_bytes = freed_bytes.saturating_add(size);
        }
    }

    Ok(LlamaCacheCleanupResult {
        path: canonical.display().to_string(),
        removed_entries,
        freed_bytes,
    })
}

fn validate_cleanable_cache_dir(canonical: &Path) -> Result<()> {
    if canonical.parent().is_none() {
        bail!("Refusing to clean filesystem root: {}", canonical.display());
    }
    const FORBIDDEN_ROOTS: &[&str] = &[
        "/Users",
        "/home",
        "/Volumes",
        "/tmp",
        "/var",
        "/etc",
        "/opt",
        "/usr",
        "/Library",
        "/System",
        "/Applications",
    ];
    let text = canonical.to_string_lossy();
    if FORBIDDEN_ROOTS.iter().any(|root| text == *root) {
        bail!(
            "Refusing to clean protected system directory: {}",
            canonical.display()
        );
    }
    if canonical.parent() == Some(Path::new("/Volumes")) {
        bail!(
            "Refusing to clean mounted volume root: {}",
            canonical.display()
        );
    }
    #[cfg(windows)]
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    if let Some(home_os) = home {
        let home_path = PathBuf::from(home_os);
        let home_canon = fs::canonicalize(&home_path).unwrap_or(home_path);
        if home_canon.starts_with(canonical) {
            bail!(
                "Refusing to clean home directory or its parent: {}",
                canonical.display()
            );
        }
    }
    Ok(())
}

fn is_cache_artifact_dir(name: &str) -> bool {
    name.starts_with("models--")
        || matches!(name, "blobs" | "snapshots" | "refs" | ".locks" | "xet")
}

fn is_cache_artifact_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".gguf")
        || lower.ends_with(".gguf.downloadinprogress")
        || lower.ends_with(".etag")
        || lower.ends_with(".lock")
        || lower.ends_with(".part")
        || lower.ends_with(".tmp")
        || lower.ends_with(".download")
        || lower.starts_with("manifest=")
        || lower.contains(".gguf")
}

fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            total = total.saturating_add(dir_size_bytes(&p));
        } else if meta.is_file() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

struct ManagedProcess {
    child: Child,
    pid: u32,
    host: String,
    port: u16,
    logs: Arc<Mutex<LogBuffer>>,
}

#[derive(Default)]
struct LlamaServerRuntime {
    managed: Option<ManagedProcess>,
    last_error: Option<String>,
    last_logs: Vec<String>,
}

pub struct LlamaServerManager {
    inner: tokio::sync::Mutex<LlamaServerRuntime>,
    binary: String,
}

impl Default for LlamaServerManager {
    fn default() -> Self {
        Self::new("llama-server")
    }
}

impl LlamaServerManager {
    pub fn new(binary: impl Into<String>) -> Self {
        Self {
            inner: tokio::sync::Mutex::new(LlamaServerRuntime::default()),
            binary: binary.into(),
        }
    }

    fn resolve_binary(&self) -> Option<PathBuf> {
        find_binary(&self.binary)
    }

    fn reap_if_exited(state: &mut LlamaServerRuntime) {
        let Some(managed) = state.managed.as_mut() else {
            return;
        };
        match managed.child.try_wait() {
            Ok(Some(status)) => {
                let exit_note = match status.code() {
                    Some(code) => format!("[meerai] llama-server exited with status {code}"),
                    None => "[meerai] llama-server terminated by signal".to_string(),
                };
                push_log_line(&managed.logs, exit_note);
                let logs = snapshot_logs(&managed.logs);
                let error = if status.success() {
                    None
                } else {
                    Some(format_exit_error(status.code(), &logs))
                };
                state.last_logs = logs;
                state.last_error = error;
                state.managed = None;
            }
            Ok(None) => {}
            Err(err) => {
                state.last_error = Some(format!("Failed to check llama-server status: {err}"));
                state.managed = None;
            }
        }
    }

    pub async fn status(
        &self,
        base_url: &str,
        config_path: Option<&Path>,
        cache_dir_override: Option<&str>,
    ) -> LlamaServerStatus {
        let binary_found = self.resolve_binary().is_some();
        let config_exists = config_path.is_some_and(Path::is_file);
        let config_path_str = config_path.map(|p| p.display().to_string());
        let (cache_dir, cache_source, clean_override) = resolved_cache(cache_dir_override);
        let (run_state, pid, last_error, recent_logs) = {
            let mut state = self.inner.lock().await;
            Self::reap_if_exited(&mut state);
            if let Some(managed) = state.managed.as_ref() {
                let reachable = probe_reachable(&managed.host, managed.port).await;
                let run_state = if reachable {
                    LlamaServerRunState::RunningManaged
                } else {
                    LlamaServerRunState::Starting
                };
                (
                    run_state,
                    Some(managed.pid),
                    None,
                    snapshot_logs(&managed.logs),
                )
            } else {
                let external = match loopback_bind_target(Some(base_url)) {
                    Ok((host, port)) => probe_reachable(&host, port).await,
                    Err(_) => false,
                };
                if external {
                    (
                        LlamaServerRunState::RunningExternal,
                        None,
                        None,
                        state.last_logs.clone(),
                    )
                } else if state.last_error.is_some() {
                    (
                        LlamaServerRunState::Failed,
                        None,
                        state.last_error.clone(),
                        state.last_logs.clone(),
                    )
                } else {
                    (
                        LlamaServerRunState::Stopped,
                        None,
                        None,
                        state.last_logs.clone(),
                    )
                }
            }
        };

        LlamaServerStatus {
            state: run_state,
            base_url: base_url.to_string(),
            config_path: config_path_str,
            config_exists,
            binary_found,
            pid,
            last_error,
            recent_logs,
            cache_dir,
            cache_source,
            cache_dir_override: clean_override,
        }
    }

    pub async fn start(
        &self,
        base_url: &str,
        config_path: &Path,
        cache_dir_override: Option<&str>,
    ) -> Result<LlamaServerStatus> {
        let (host, port) = loopback_bind_target(Some(base_url))?;
        let Some(binary_path) = self.resolve_binary() else {
            bail!("'{}' not found in PATH", self.binary);
        };
        let (cache_dir, cache_source, clean_override) = resolved_cache(cache_dir_override);

        {
            let mut state = self.inner.lock().await;
            Self::reap_if_exited(&mut state);
            if let Some(managed) = state.managed.as_ref()
                && managed.host == host
                && managed.port == port
            {
                let reachable = probe_reachable(&host, port).await;
                return Ok(LlamaServerStatus {
                    state: if reachable {
                        LlamaServerRunState::RunningManaged
                    } else {
                        LlamaServerRunState::Starting
                    },
                    base_url: base_url.to_string(),
                    config_path: Some(config_path.display().to_string()),
                    config_exists: config_path.is_file(),
                    binary_found: true,
                    pid: Some(managed.pid),
                    last_error: None,
                    recent_logs: snapshot_logs(&managed.logs),
                    cache_dir,
                    cache_source,
                    cache_dir_override: clean_override,
                });
            }
            if probe_reachable(&host, port).await {
                return Ok(LlamaServerStatus {
                    state: LlamaServerRunState::RunningExternal,
                    base_url: base_url.to_string(),
                    config_path: Some(config_path.display().to_string()),
                    config_exists: config_path.is_file(),
                    binary_found: true,
                    pid: None,
                    last_error: None,
                    recent_logs: state.last_logs.clone(),
                    cache_dir,
                    cache_source,
                    cache_dir_override: clean_override,
                });
            }

            if !config_path.is_file() {
                write_models_ini_private(config_path, &default_models_ini())?;
            }
            let raw = fs::read_to_string(config_path)
                .with_context(|| format!("failed to read {}", config_path.display()))?;
            validate_models_ini(&raw)?;

            let mut cmd = Command::new(&binary_path);
            cmd.arg("--models-preset")
                .arg(config_path)
                .arg("--host")
                .arg(&host)
                .arg("--port")
                .arg(port.to_string())
                .env_remove("MEERAI_VAULT_PASSPHRASE")
                .env_remove("MEERAI_HUB_VAULT_PASSPHRASE")
                .env_remove("MEERAI_STUDIO_VAULT_PASSPHRASE")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            if cache_source == Some(LlamaCacheSource::Override)
                && let Some(ref dir) = cache_dir
            {
                fs::create_dir_all(dir)
                    .with_context(|| format!("failed to create cache directory {dir}"))?;
                cmd.env("LLAMA_CACHE", dir);
            }

            let logs = Arc::new(Mutex::new(LogBuffer::new()));
            push_log_line(
                &logs,
                format!(
                    "[meerai] starting: {} --models-preset {} --host {} --port {}",
                    binary_path.display(),
                    config_path.display(),
                    host,
                    port
                ),
            );
            let cache_label = cache_source
                .map(LlamaCacheSource::display_label)
                .unwrap_or("default");
            let cache_path = cache_dir.as_deref().unwrap_or("unknown");
            let cache_note = if cache_source == Some(LlamaCacheSource::Default) {
                "; LLAMA_CACHE not set in daemon env"
            } else {
                ""
            };
            push_log_line(
                &logs,
                format!("[meerai] model cache: {cache_path} ({cache_label}{cache_note})"),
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
            state.last_error = None;
            state.last_logs.clear();
            state.managed = Some(ManagedProcess {
                child,
                pid,
                host: host.clone(),
                port,
                logs,
            });
        }

        for _ in 0..START_POLL_ATTEMPTS {
            {
                let mut state = self.inner.lock().await;
                Self::reap_if_exited(&mut state);
                if state.managed.is_none() {
                    let msg = state
                        .last_error
                        .clone()
                        .unwrap_or_else(|| "llama-server exited during startup".to_string());
                    bail!("{msg}");
                }
            }
            if probe_reachable(&host, port).await {
                break;
            }
            tokio::time::sleep(START_POLL_INTERVAL).await;
        }

        Ok(self
            .status(base_url, Some(config_path), cache_dir_override)
            .await)
    }

    pub async fn stop(
        &self,
        base_url: &str,
        config_path: Option<&Path>,
        cache_dir_override: Option<&str>,
    ) -> Result<LlamaServerStatus> {
        let managed = {
            let mut state = self.inner.lock().await;
            Self::reap_if_exited(&mut state);
            state.managed.take()
        };
        if let Some(mut process) = managed {
            push_log_line(
                &process.logs,
                format!(
                    "[meerai] stopping managed llama-server (pid {})",
                    process.pid
                ),
            );
            terminate_child(&mut process.child).await;
            push_log_line(
                &process.logs,
                "[meerai] managed llama-server stopped".to_string(),
            );
            let logs = snapshot_logs(&process.logs);
            let mut state = self.inner.lock().await;
            state.last_logs = logs;
            state.last_error = None;
        }
        Ok(self.status(base_url, config_path, cache_dir_override).await)
    }
}

pub fn write_models_ini_private(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }
    fs::write(path, content).with_context(|| format!("failed to write {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn format_exit_error(code: Option<i32>, logs: &[String]) -> String {
    format_exit_error_for("llama-server", code, logs)
}

async fn probe_reachable(host: &str, port: u16) -> bool {
    let formatted_host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let Ok(client) = reqwest::Client::builder()
        .connect_timeout(Duration::from_millis(500))
        .timeout(Duration::from_secs(1))
        .http1_only()
        .build()
    else {
        return false;
    };
    for path in ["/health", "/v1/models"] {
        let url = format!("http://{formatted_host}:{port}{path}");
        if let Ok(resp) = client.get(url).send().await
            && (resp.status().is_success() || resp.status().as_u16() == 503)
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn start_rejects_non_loopback_base_url() {
        let tmp = tempfile::tempdir().unwrap();
        let manager = LlamaServerManager::default();
        let err = manager
            .start(
                "http://0.0.0.0:9931/v1/",
                &tmp.path().join("models.ini"),
                None,
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("loopback"));
    }

    #[tokio::test]
    async fn start_reports_missing_binary() {
        let tmp = tempfile::tempdir().unwrap();
        let manager = LlamaServerManager::new("meerai-nonexistent-llama-server-bin");
        let err = manager
            .start(
                "http://127.0.0.1:9931/v1/",
                &tmp.path().join("models.ini"),
                None,
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("not found in PATH"));
    }

    #[tokio::test]
    async fn attaches_to_external_server_without_spawning_or_stopping_it() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf).await;
                    let body = r#"{"status":"ok"}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });

        let tmp = tempfile::tempdir().unwrap();
        let manager = LlamaServerManager::default();
        let base_url = format!("http://{addr}/v1/");
        let status = manager
            .status(&base_url, Some(&tmp.path().join("models.ini")), None)
            .await;
        assert_eq!(status.state, LlamaServerRunState::RunningExternal);

        let after_stop = manager
            .stop(&base_url, Some(&tmp.path().join("models.ini")), None)
            .await
            .unwrap();
        assert_eq!(after_stop.state, LlamaServerRunState::RunningExternal);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn starts_and_stops_managed_process_and_writes_default_ini() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let script = tmp.path().join("fake-llama-server");
        fs::write(
            &script,
            "#!/bin/sh\necho \"booting $@ cache=$LLAMA_CACHE\"\nwhile true; do sleep 1; done\n",
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let base_url = format!("http://127.0.0.1:{port}/v1/");
        let ini_path = tmp.path().join("llama-cpp").join("models.ini");
        let cache_override = tmp.path().join("custom-llama-cache");
        let cache_override_str = cache_override.display().to_string();

        let manager = LlamaServerManager::new(script.display().to_string());
        let started = manager
            .start(&base_url, &ini_path, Some(&cache_override_str))
            .await
            .unwrap();
        assert!(ini_path.is_file());
        assert!(cache_override.is_dir());
        assert_eq!(started.state, LlamaServerRunState::Starting);
        assert!(started.pid.is_some());
        assert_eq!(started.cache_source, Some(LlamaCacheSource::Override));
        assert_eq!(
            started.cache_dir_override.as_deref(),
            Some(cache_override_str.as_str())
        );
        assert!(
            started
                .recent_logs
                .iter()
                .any(|line| line.contains("[meerai] starting:")),
            "logs: {:?}",
            started.recent_logs
        );
        assert!(
            started
                .recent_logs
                .iter()
                .any(|line| line.contains("[meerai] model cache:")),
            "logs: {:?}",
            started.recent_logs
        );
        assert!(
            started
                .recent_logs
                .iter()
                .any(|line| line.contains(&format!("cache={cache_override_str}"))),
            "logs: {:?}",
            started.recent_logs
        );

        let stopped = manager
            .stop(&base_url, Some(&ini_path), Some(&cache_override_str))
            .await
            .unwrap();
        assert_eq!(stopped.state, LlamaServerRunState::Stopped);
        assert!(stopped.pid.is_none());
        assert!(
            stopped
                .recent_logs
                .iter()
                .any(|line| line.contains("[meerai] managed llama-server stopped")),
            "logs: {:?}",
            stopped.recent_logs
        );
    }

    #[tokio::test]
    async fn log_reader_handles_invalid_utf8_ansi_and_carriage_returns() {
        let logs = Arc::new(Mutex::new(LogBuffer::new()));
        let mut input: Vec<u8> = Vec::new();
        input.extend_from_slice(b"\x1b]0;title\x07\x1b[32mhello\x1b[0m\t\x00\x07\x08 ");
        input.extend_from_slice(&[0xff, 0xfe]);
        input.extend_from_slice(b"\r\n");
        input.extend_from_slice(b"download 10%\rdownload 50%\rdownload 100%\n");
        input.extend_from_slice(b"done");

        spawn_log_reader(std::io::Cursor::new(input), logs.clone());
        tokio::time::sleep(Duration::from_millis(50)).await;

        let snapshot = snapshot_logs(&logs);
        assert_eq!(snapshot.len(), 3, "snapshot: {snapshot:?}");
        assert!(
            snapshot[0].starts_with("hello   "),
            "line 0: {:?}",
            snapshot[0]
        );
        assert!(!snapshot[0].contains('\x1b'), "line 0: {:?}", snapshot[0]);
        assert!(!snapshot[0].contains("title"), "line 0: {:?}", snapshot[0]);
        assert!(
            !snapshot[0].chars().any(char::is_control),
            "line 0: {:?}",
            snapshot[0]
        );
        assert_eq!(snapshot[1], "download 100%");
        assert_eq!(snapshot[2], "done");
    }

    #[tokio::test]
    async fn log_reader_publishes_carriage_progress_without_trailing_newline() {
        let logs = Arc::new(Mutex::new(LogBuffer::new()));
        let (mut writer, reader) = tokio::io::duplex(1024);
        spawn_log_reader(reader, logs.clone());

        writer
            .write_all(b"\rQwen4.gguf: 12%|##| 1.2G/10G [00:05<00:35, 240MB/s]")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(40)).await;
        let first = snapshot_logs(&logs);
        assert_eq!(first.len(), 1, "first: {first:?}");
        assert!(first[0].contains("12%"), "first: {first:?}");

        writer
            .write_all(b"\rQwen4.gguf: 55%|#####| 5.5G/10G [00:22<00:18, 250MB/s]")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(40)).await;
        let second = snapshot_logs(&logs);
        assert_eq!(second.len(), 1, "second: {second:?}");
        assert!(second[0].contains("55%"), "second: {second:?}");
        drop(writer);
    }

    #[test]
    fn clean_llama_cache_dir_removes_artifacts_and_preserves_other_files() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("llama-cache");
        fs::create_dir_all(cache.join("models--org--test")).unwrap();
        fs::write(
            cache.join("models--org--test").join("weights.bin"),
            vec![1u8; 32],
        )
        .unwrap();
        fs::create_dir_all(cache.join(".locks")).unwrap();
        fs::write(cache.join(".locks").join("a.lock"), b"lock").unwrap();
        fs::write(cache.join("model.gguf"), vec![2u8; 16]).unwrap();
        fs::write(cache.join("model.gguf.downloadInProgress"), vec![3u8; 8]).unwrap();
        fs::write(cache.join("notes.txt"), b"keep me").unwrap();

        let result = clean_llama_cache_dir(&cache).unwrap();
        assert_eq!(result.removed_entries, 4);
        assert_eq!(result.freed_bytes, 60);
        assert!(cache.is_dir());
        assert!(cache.join("notes.txt").is_file());
        assert!(!cache.join("model.gguf").exists());
        assert!(!cache.join("model.gguf.downloadInProgress").exists());
        assert!(!cache.join("models--org--test").exists());
        assert!(!cache.join(".locks").exists());
    }

    #[test]
    fn clean_llama_cache_dir_refuses_root_and_home() {
        assert!(clean_llama_cache_dir(Path::new("/")).is_err());
        if let Some(home) = std::env::var_os("HOME") {
            assert!(clean_llama_cache_dir(Path::new(&home)).is_err());
        }
    }
}
