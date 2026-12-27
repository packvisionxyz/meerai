use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use meerai_common::mlx::{
    MLX_INSTALL_HINT, MlxServerRunState, MlxServerStatus, mlx_loopback_bind_target,
    validate_mlx_model,
};
use tokio::process::{Child, Command};

use crate::process_util::{
    LogBuffer, find_binary, format_exit_error_for, push_log_line, snapshot_logs, spawn_log_reader,
    terminate_child,
};

const START_POLL_ATTEMPTS: usize = 20;
const START_POLL_INTERVAL: Duration = Duration::from_millis(250);

struct ManagedMlxProcess {
    child: Child,
    pid: u32,
    host: String,
    port: u16,
    model: Option<String>,
    logs: Arc<Mutex<LogBuffer>>,
}

#[derive(Default)]
struct MlxServerRuntime {
    managed: Option<ManagedMlxProcess>,
    last_error: Option<String>,
    last_logs: Vec<String>,
}

pub struct MlxServerManager {
    inner: tokio::sync::Mutex<MlxServerRuntime>,
    binary: String,
}

impl Default for MlxServerManager {
    fn default() -> Self {
        Self::new("mlx_lm.server")
    }
}

impl MlxServerManager {
    pub fn new(binary: impl Into<String>) -> Self {
        Self {
            inner: tokio::sync::Mutex::new(MlxServerRuntime::default()),
            binary: binary.into(),
        }
    }

    fn resolve_binary(&self) -> Option<std::path::PathBuf> {
        find_binary(&self.binary)
    }

    fn reap_if_exited(state: &mut MlxServerRuntime) {
        let Some(managed) = state.managed.as_mut() else {
            return;
        };
        match managed.child.try_wait() {
            Ok(Some(status)) => {
                let exit_note = match status.code() {
                    Some(code) => format!("[meerai] mlx_lm.server exited with status {code}"),
                    None => "[meerai] mlx_lm.server terminated by signal".to_string(),
                };
                push_log_line(&managed.logs, exit_note);
                let logs = snapshot_logs(&managed.logs);
                let error = if status.success() {
                    None
                } else {
                    Some(format_exit_error_for("mlx_lm.server", status.code(), &logs))
                };
                state.last_logs = logs;
                state.last_error = error;
                state.managed = None;
            }
            Ok(None) => {}
            Err(err) => {
                state.last_error = Some(format!("Failed to check mlx_lm.server status: {err}"));
                state.managed = None;
            }
        }
    }

    pub async fn status(&self, base_url: &str, hf_home: Option<&Path>) -> MlxServerStatus {
        let binary_found = self.resolve_binary().is_some();
        let hf_home_str = hf_home.map(|p| p.display().to_string());
        let (run_state, model, pid, last_error, recent_logs) = {
            let mut state = self.inner.lock().await;
            Self::reap_if_exited(&mut state);
            if let Some(managed) = state.managed.as_ref() {
                let reachable = probe_reachable(&managed.host, managed.port).await;
                let run_state = if reachable {
                    MlxServerRunState::RunningManaged
                } else {
                    MlxServerRunState::Starting
                };
                (
                    run_state,
                    managed.model.clone(),
                    Some(managed.pid),
                    None,
                    snapshot_logs(&managed.logs),
                )
            } else {
                let external = match mlx_loopback_bind_target(Some(base_url)) {
                    Ok((host, port)) => probe_reachable(&host, port).await,
                    Err(_) => false,
                };
                if external {
                    (
                        MlxServerRunState::RunningExternal,
                        None,
                        None,
                        None,
                        state.last_logs.clone(),
                    )
                } else if state.last_error.is_some() {
                    (
                        MlxServerRunState::Failed,
                        None,
                        None,
                        state.last_error.clone(),
                        state.last_logs.clone(),
                    )
                } else {
                    (
                        MlxServerRunState::Stopped,
                        None,
                        None,
                        None,
                        state.last_logs.clone(),
                    )
                }
            }
        };

        MlxServerStatus {
            state: run_state,
            base_url: base_url.to_string(),
            binary_found,
            model,
            pid,
            last_error,
            recent_logs,
            hf_home: hf_home_str,
        }
    }

    pub async fn start(
        &self,
        base_url: &str,
        model: Option<&str>,
        hf_home: Option<&Path>,
    ) -> Result<MlxServerStatus> {
        let (host, port) = mlx_loopback_bind_target(Some(base_url))?;
        let clean_model = match model.map(str::trim).filter(|m| !m.is_empty()) {
            Some(raw) => Some(validate_mlx_model(raw)?),
            None => None,
        };
        let Some(binary_path) = self.resolve_binary() else {
            bail!(
                "'{}' not found in PATH. Install with: {MLX_INSTALL_HINT}",
                self.binary
            );
        };
        let hf_home_str = hf_home.map(|p| p.display().to_string());

        let restart_existing = {
            let mut state = self.inner.lock().await;
            Self::reap_if_exited(&mut state);
            if let Some(managed) = state.managed.as_ref()
                && managed.host == host
                && managed.port == port
            {
                let same_model = clean_model.is_none() || managed.model == clean_model;
                if same_model {
                    let reachable = probe_reachable(&host, port).await;
                    return Ok(MlxServerStatus {
                        state: if reachable {
                            MlxServerRunState::RunningManaged
                        } else {
                            MlxServerRunState::Starting
                        },
                        base_url: base_url.to_string(),
                        binary_found: true,
                        model: managed.model.clone(),
                        pid: Some(managed.pid),
                        last_error: None,
                        recent_logs: snapshot_logs(&managed.logs),
                        hf_home: hf_home_str,
                    });
                }
                true
            } else {
                false
            }
        };

        if restart_existing {
            let _ = self.stop(base_url, hf_home).await;
        }

        {
            let mut state = self.inner.lock().await;
            Self::reap_if_exited(&mut state);
            if probe_reachable(&host, port).await {
                return Ok(MlxServerStatus {
                    state: MlxServerRunState::RunningExternal,
                    base_url: base_url.to_string(),
                    binary_found: true,
                    model: None,
                    pid: None,
                    last_error: None,
                    recent_logs: state.last_logs.clone(),
                    hf_home: hf_home_str,
                });
            }

            let mut cmd = Command::new(&binary_path);
            let mut banner = format!(
                "[meerai] starting: {} --host {host} --port {port}",
                binary_path.display()
            );
            cmd.arg("--host")
                .arg(&host)
                .arg("--port")
                .arg(port.to_string());
            if let Some(ref model_id) = clean_model {
                cmd.arg("--model").arg(model_id);
                banner.push_str(&format!(" --model {model_id}"));
            }
            cmd.env_remove("MEERAI_VAULT_PASSPHRASE")
                .env_remove("MEERAI_HUB_VAULT_PASSPHRASE")
                .env_remove("MEERAI_STUDIO_VAULT_PASSPHRASE")
                .env("PYTHONUNBUFFERED", "1")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            if let Some(dir) = hf_home {
                cmd.env("HF_HOME", dir);
            }

            let logs = Arc::new(Mutex::new(LogBuffer::new()));
            push_log_line(&logs, banner);
            if let Some(ref dir) = hf_home_str {
                push_log_line(&logs, format!("[meerai] HF_HOME: {dir}"));
            }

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
            state.managed = Some(ManagedMlxProcess {
                child,
                pid,
                host: host.clone(),
                port,
                model: clean_model,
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
                        .unwrap_or_else(|| "mlx_lm.server exited during startup".to_string());
                    bail!("{msg}");
                }
            }
            if probe_reachable(&host, port).await {
                break;
            }
            tokio::time::sleep(START_POLL_INTERVAL).await;
        }

        Ok(self.status(base_url, hf_home).await)
    }

    pub async fn stop(&self, base_url: &str, hf_home: Option<&Path>) -> Result<MlxServerStatus> {
        let managed = {
            let mut state = self.inner.lock().await;
            Self::reap_if_exited(&mut state);
            state.managed.take()
        };
        if let Some(mut process) = managed {
            push_log_line(
                &process.logs,
                format!(
                    "[meerai] stopping managed mlx_lm.server (pid {})",
                    process.pid
                ),
            );
            terminate_child(&mut process.child).await;
            push_log_line(
                &process.logs,
                "[meerai] managed mlx_lm.server stopped".to_string(),
            );
            let logs = snapshot_logs(&process.logs);
            let mut state = self.inner.lock().await;
            state.last_logs = logs;
            state.last_error = None;
        }
        Ok(self.status(base_url, hf_home).await)
    }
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
    for path in ["/v1/models", "/health"] {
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

    #[cfg(unix)]
    #[tokio::test]
    async fn mlx_server_rejects_non_loopback_and_manages_lifecycle() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().expect("tempdir");
        let script_path = temp.path().join("fake-mlx-server");
        let script = r#"#!/bin/sh
echo "started $@"
trap 'exit 0' TERM INT
while true; do sleep 0.2; done
"#;
        std::fs::write(&script_path, script).expect("write fake mlx");
        let mut perms = std::fs::metadata(&script_path)
            .expect("stat fake mlx")
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script_path, perms).expect("chmod fake mlx");

        let manager = MlxServerManager::new(script_path.display().to_string());
        assert!(
            manager
                .start("http://example.com:8080/v1/", None, None)
                .await
                .is_err()
        );
        assert!(
            manager
                .start("http://127.0.0.1:18089/v1/", Some("--bad"), None)
                .await
                .is_err()
        );

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind probe port");
        let port = listener.local_addr().expect("local addr").port();
        drop(listener);
        let url = format!("http://127.0.0.1:{port}/v1/");

        let started = manager
            .start(&url, Some("mlx-community/test-model"), None)
            .await
            .expect("start fake mlx");
        assert!(started.pid.is_some());
        assert_eq!(started.model.as_deref(), Some("mlx-community/test-model"));
        assert!(
            started.state == MlxServerRunState::Starting
                || started.state == MlxServerRunState::RunningManaged
        );

        let stopped = manager.stop(&url, None).await.expect("stop fake mlx");
        assert_eq!(stopped.state, MlxServerRunState::Stopped);
        assert!(stopped.pid.is_none());
    }
}
