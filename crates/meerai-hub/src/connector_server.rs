use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::connector::{
    ConnectorManifest, ConnectorProtocol, ConnectorRestartPolicy, ConnectorServerSpec,
};

pub const MAX_MANAGED_SERVERS_PER_WORKSPACE: usize = 4;

const MAX_LOG_LINES: usize = 100;
const MAX_LOG_LINE_CHARS: usize = 512;
const HEALTH_POLL_INTERVAL: Duration = Duration::from_millis(200);
const CRASH_LOOP_WINDOW: Duration = Duration::from_secs(120);
const CRASH_LOOP_LIMIT: usize = 5;
const STOP_GRACE_PERIOD: Duration = Duration::from_secs(2);
const KILL_WAIT_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorServerState {
    #[default]
    Stopped,
    Starting,
    Running,
    Crashed,
    CrashLoop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManagedServerEndpoint {
    pub base_url: String,
    pub bearer_token: String,
}

#[derive(Clone, Debug, Default)]
pub struct ManagedServerSnapshot {
    pub state: ConnectorServerState,
    pub endpoint: Option<ManagedServerEndpoint>,
    pub last_error: Option<String>,
    pub recent_logs: Vec<String>,
}

pub type ServerStatusCallback = Arc<dyn Fn(ConnectorServerState, Option<String>) + Send + Sync>;

pub struct ManagedServerHandle {
    snapshot: Arc<Mutex<ManagedServerSnapshot>>,
    logs: Arc<Mutex<VecDeque<String>>>,
    stop_tx: watch::Sender<bool>,
    ready_rx: watch::Receiver<bool>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl ManagedServerHandle {
    pub fn snapshot(&self) -> ManagedServerSnapshot {
        let mut snap = self.snapshot.lock().map(|g| g.clone()).unwrap_or_default();
        snap.recent_logs = self
            .logs
            .lock()
            .map(|l| l.iter().cloned().collect())
            .unwrap_or_default();
        snap
    }

    pub fn endpoint(&self) -> Option<ManagedServerEndpoint> {
        self.snapshot.lock().ok().and_then(|g| g.endpoint.clone())
    }

    pub async fn wait_ready(&self, timeout: Duration) -> Result<ManagedServerEndpoint, String> {
        let mut rx = self.ready_rx.clone();
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if *rx.borrow()
                && let Some(ep) = self.endpoint()
            {
                return Ok(ep);
            }
            let snap = self.snapshot();
            if matches!(
                snap.state,
                ConnectorServerState::Stopped
                    | ConnectorServerState::Crashed
                    | ConnectorServerState::CrashLoop
            ) {
                return Err(snap.last_error.unwrap_or_else(|| {
                    "connector server stopped before becoming ready".to_string()
                }));
            }
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return Err("connector server readiness timed out".to_string());
            }
            let remaining = deadline.saturating_duration_since(now);
            match tokio::time::timeout(remaining, rx.changed()).await {
                Ok(Ok(())) => continue,
                Ok(Err(_)) => {
                    let snap = self.snapshot();
                    return Err(snap
                        .last_error
                        .unwrap_or_else(|| "connector server exited".to_string()));
                }
                Err(_) => return Err("connector server readiness timed out".to_string()),
            }
        }
    }

    pub fn stop(&self) {
        let _ = self.stop_tx.send(true);
    }

    pub async fn stop_and_wait(&self) {
        let _ = self.stop_tx.send(true);
        let handle = self.join.lock().ok().and_then(|mut slot| slot.take());
        if let Some(handle) = handle {
            let _ = tokio::time::timeout(
                STOP_GRACE_PERIOD + KILL_WAIT_TIMEOUT + Duration::from_secs(2),
                handle,
            )
            .await;
        }
    }
}

impl Drop for ManagedServerHandle {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(true);
    }
}

pub fn resolve_server_cwd(workspace: &Path, cwd: Option<&str>) -> Result<PathBuf> {
    let canonical_ws = std::fs::canonicalize(workspace)
        .with_context(|| format!("workspace path does not exist: {}", workspace.display()))?;
    let Some(rel) = cwd.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(canonical_ws);
    };
    let rel_path = Path::new(rel);
    ensure!(
        !rel_path.is_absolute(),
        "server.cwd must be workspace-relative"
    );
    for comp in rel_path.components() {
        ensure!(
            matches!(comp, Component::Normal(_) | Component::CurDir),
            "server.cwd cannot escape workspace"
        );
    }
    let joined = canonical_ws.join(rel_path);
    let canonical_cwd = std::fs::canonicalize(&joined)
        .with_context(|| format!("server.cwd does not exist: {}", joined.display()))?;
    ensure!(
        canonical_cwd.starts_with(&canonical_ws),
        "server.cwd resolved outside workspace"
    );
    Ok(canonical_cwd)
}

static ACTIVE_PORTS: OnceLock<Mutex<HashSet<u16>>> = OnceLock::new();

fn active_ports() -> &'static Mutex<HashSet<u16>> {
    ACTIVE_PORTS.get_or_init(|| Mutex::new(HashSet::new()))
}

struct PortLease(u16);

impl PortLease {
    fn port(&self) -> u16 {
        self.0
    }
}

impl Drop for PortLease {
    fn drop(&mut self) {
        if let Ok(mut guard) = active_ports().lock() {
            guard.remove(&self.0);
        }
    }
}

fn allocate_port_lease() -> Result<PortLease> {
    let mut held_listeners = Vec::new();
    for _ in 0..16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")
            .context("bind ephemeral loopback port for connector server")?;
        let port = listener.local_addr()?.port();
        let mut guard = active_ports()
            .lock()
            .map_err(|_| anyhow::anyhow!("port reservation lock poisoned"))?;
        if guard.insert(port) {
            return Ok(PortLease(port));
        }
        held_listeners.push(listener);
    }
    bail!("could not allocate unreserved loopback port for connector server")
}

pub fn allocate_loopback_port() -> Result<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")
        .context("bind ephemeral loopback port for connector server")?;
    Ok(listener.local_addr()?.port())
}

pub fn generate_connector_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|err| anyhow::anyhow!("random token failed: {err}"))?;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    Ok(out)
}

pub fn spawn_managed_server(
    workspace: String,
    manifest: ConnectorManifest,
    config: BTreeMap<String, String>,
    secrets: BTreeMap<String, String>,
    venv_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    client: reqwest::Client,
    on_status: ServerStatusCallback,
) -> Arc<ManagedServerHandle> {
    let snapshot = Arc::new(Mutex::new(ManagedServerSnapshot {
        state: ConnectorServerState::Starting,
        endpoint: None,
        last_error: None,
        recent_logs: Vec::new(),
    }));
    let logs = Arc::new(Mutex::new(VecDeque::new()));
    let (stop_tx, stop_rx) = watch::channel(false);
    let (ready_tx, ready_rx) = watch::channel(false);

    let snap_clone = Arc::clone(&snapshot);
    let logs_clone = Arc::clone(&logs);
    let handle = tokio::spawn(async move {
        supervise_loop(
            workspace, manifest, config, secrets, venv_dir, data_dir, client, snap_clone,
            logs_clone, stop_rx, ready_tx, on_status,
        )
        .await;
    });

    Arc::new(ManagedServerHandle {
        snapshot,
        logs,
        stop_tx,
        ready_rx,
        join: Mutex::new(Some(handle)),
    })
}

#[allow(clippy::too_many_arguments)]
async fn supervise_loop(
    workspace: String,
    manifest: ConnectorManifest,
    config: BTreeMap<String, String>,
    secrets: BTreeMap<String, String>,
    venv_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    client: reqwest::Client,
    snapshot: Arc<Mutex<ManagedServerSnapshot>>,
    logs: Arc<Mutex<VecDeque<String>>>,
    mut stop_rx: watch::Receiver<bool>,
    ready_tx: watch::Sender<bool>,
    on_status: ServerStatusCallback,
) {
    let Some(spec) = manifest.server.clone() else {
        update_snapshot(
            &snapshot,
            &ready_tx,
            &on_status,
            ConnectorServerState::Stopped,
            None,
            Some("missing server spec".to_string()),
        );
        return;
    };

    let mut crashes: VecDeque<Instant> = VecDeque::new();
    let mut backoff_secs = 1u64;

    loop {
        if *stop_rx.borrow() {
            update_snapshot(
                &snapshot,
                &ready_tx,
                &on_status,
                ConnectorServerState::Stopped,
                None,
                None,
            );
            break;
        }

        let port_lease = match allocate_port_lease() {
            Ok(lease) => lease,
            Err(err) => {
                let msg = format!("port allocation failed: {err}");
                update_snapshot(
                    &snapshot,
                    &ready_tx,
                    &on_status,
                    ConnectorServerState::Crashed,
                    None,
                    Some(msg),
                );
                break;
            }
        };
        let port = port_lease.port();
        let token = match generate_connector_token() {
            Ok(t) => t,
            Err(err) => {
                let msg = format!("token generation failed: {err}");
                update_snapshot(
                    &snapshot,
                    &ready_tx,
                    &on_status,
                    ConnectorServerState::Crashed,
                    None,
                    Some(msg),
                );
                break;
            }
        };
        let cwd = match resolve_server_cwd(Path::new(&workspace), spec.cwd.as_deref()) {
            Ok(cwd) => cwd,
            Err(err) => {
                update_snapshot(
                    &snapshot,
                    &ready_tx,
                    &on_status,
                    ConnectorServerState::Crashed,
                    None,
                    Some(err.to_string()),
                );
                break;
            }
        };

        let endpoint = ManagedServerEndpoint {
            base_url: format!("http://127.0.0.1:{port}"),
            bearer_token: token.clone(),
        };
        update_snapshot(
            &snapshot,
            &ready_tx,
            &on_status,
            ConnectorServerState::Starting,
            Some(endpoint.clone()),
            None,
        );

        let mut child = match spawn_child(
            &workspace,
            &manifest,
            &spec,
            &cwd,
            port,
            &token,
            &config,
            &secrets,
            venv_dir.as_deref(),
            data_dir.as_deref(),
        ) {
            Ok(child) => child,
            Err(err) => {
                drop(port_lease);
                let msg = format!("spawn failed: {err}");
                if !handle_failure(
                    &spec,
                    &mut crashes,
                    &mut backoff_secs,
                    &snapshot,
                    &ready_tx,
                    &on_status,
                    &mut stop_rx,
                    msg,
                )
                .await
                {
                    break;
                }
                continue;
            }
        };
        let child_pgid = child.id();

        let mut secret_values = Vec::with_capacity(manifest.secrets.len() + 1);
        secret_values.push(token.clone());
        for secret_spec in &manifest.secrets {
            if let Some(value) = secrets.get(&secret_spec.key)
                && !value.is_empty()
            {
                secret_values.push(value.clone());
            }
        }
        let secret_values = Arc::new(secret_values);

        if let Some(stdout) = child.stdout.take() {
            spawn_log_reader(stdout, Arc::clone(&logs), Arc::clone(&secret_values));
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_log_reader(stderr, Arc::clone(&logs), Arc::clone(&secret_values));
        }

        let health_url = format!("{}{}", endpoint.base_url, spec.health_path);
        let ready_res = wait_for_health(
            &client,
            manifest.protocol,
            &health_url,
            &token,
            Duration::from_secs(spec.startup_timeout_secs),
            &mut child,
            &mut stop_rx,
        )
        .await;

        match ready_res {
            Ok(()) => {
                backoff_secs = 1;
                update_snapshot(
                    &snapshot,
                    &ready_tx,
                    &on_status,
                    ConnectorServerState::Running,
                    Some(endpoint.clone()),
                    None,
                );
            }
            Err(ReadinessOutcome::Stopped) => {
                terminate_child(&mut child, child_pgid).await;
                drop(port_lease);
                update_snapshot(
                    &snapshot,
                    &ready_tx,
                    &on_status,
                    ConnectorServerState::Stopped,
                    None,
                    None,
                );
                break;
            }
            Err(ReadinessOutcome::Failed(err)) => {
                terminate_child(&mut child, child_pgid).await;
                drop(port_lease);
                if !handle_failure(
                    &spec,
                    &mut crashes,
                    &mut backoff_secs,
                    &snapshot,
                    &ready_tx,
                    &on_status,
                    &mut stop_rx,
                    err,
                )
                .await
                {
                    break;
                }
                continue;
            }
        }

        let exit_reason = loop {
            tokio::select! {
                status = child.wait() => {
                    kill_process_group_cleanup(child_pgid).await;
                    break match status {
                        Ok(s) => Err(format!("server exited ({s})")),
                        Err(err) => Err(format!("server wait error: {err}")),
                    };
                }
                changed = stop_rx.changed() => {
                    if changed.is_err() || *stop_rx.borrow() {
                        terminate_child(&mut child, child_pgid).await;
                        break Ok(());
                    }
                }
            }
        };
        drop(port_lease);

        match exit_reason {
            Ok(()) => {
                update_snapshot(
                    &snapshot,
                    &ready_tx,
                    &on_status,
                    ConnectorServerState::Stopped,
                    None,
                    None,
                );
                break;
            }
            Err(err) => {
                if !handle_failure(
                    &spec,
                    &mut crashes,
                    &mut backoff_secs,
                    &snapshot,
                    &ready_tx,
                    &on_status,
                    &mut stop_rx,
                    err,
                )
                .await
                {
                    break;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_failure(
    spec: &ConnectorServerSpec,
    crashes: &mut VecDeque<Instant>,
    backoff_secs: &mut u64,
    snapshot: &Arc<Mutex<ManagedServerSnapshot>>,
    ready_tx: &watch::Sender<bool>,
    on_status: &ServerStatusCallback,
    stop_rx: &mut watch::Receiver<bool>,
    reason: String,
) -> bool {
    if *stop_rx.borrow() {
        update_snapshot(
            snapshot,
            ready_tx,
            on_status,
            ConnectorServerState::Stopped,
            None,
            None,
        );
        return false;
    }
    if spec.restart_policy == ConnectorRestartPolicy::Never {
        update_snapshot(
            snapshot,
            ready_tx,
            on_status,
            ConnectorServerState::Crashed,
            None,
            Some(reason),
        );
        return false;
    }
    let now = Instant::now();
    crashes.push_back(now);
    while let Some(&front) = crashes.front() {
        if now.duration_since(front) > CRASH_LOOP_WINDOW {
            crashes.pop_front();
        } else {
            break;
        }
    }
    if crashes.len() >= CRASH_LOOP_LIMIT {
        update_snapshot(
            snapshot,
            ready_tx,
            on_status,
            ConnectorServerState::CrashLoop,
            None,
            Some(format!("crash loop: {reason}")),
        );
        return false;
    }
    update_snapshot(
        snapshot,
        ready_tx,
        on_status,
        ConnectorServerState::Crashed,
        None,
        Some(reason),
    );
    let wait = Duration::from_secs(*backoff_secs);
    *backoff_secs = (*backoff_secs * 2).min(16);
    tokio::select! {
        _ = tokio::time::sleep(wait) => !*stop_rx.borrow(),
        _ = stop_rx.changed() => {
            if *stop_rx.borrow() {
                update_snapshot(
                    snapshot,
                    ready_tx,
                    on_status,
                    ConnectorServerState::Stopped,
                    None,
                    None,
                );
                false
            } else {
                true
            }
        }
    }
}

fn update_snapshot(
    snapshot: &Arc<Mutex<ManagedServerSnapshot>>,
    ready_tx: &watch::Sender<bool>,
    on_status: &ServerStatusCallback,
    state: ConnectorServerState,
    endpoint: Option<ManagedServerEndpoint>,
    last_error: Option<String>,
) {
    if let Ok(mut guard) = snapshot.lock() {
        guard.state = state;
        guard.endpoint = endpoint;
        guard.last_error = last_error.clone();
    }
    let _ = ready_tx.send(state == ConnectorServerState::Running);
    on_status(state, last_error);
}

fn resolve_uv_args(command: &str, args: &[String], cwd: &Path) -> Result<Vec<String>> {
    if command != "uv"
        || args.first().map(String::as_str) != Some("run")
        || args.iter().any(|a| a == "extensions/requirements.txt")
    {
        return Ok(args.to_vec());
    }
    let req_rel = Path::new("extensions").join("requirements.txt");
    let req_path = cwd.join(&req_rel);
    match std::fs::symlink_metadata(&req_path) {
        Ok(meta) => {
            ensure!(
                !meta.file_type().is_symlink(),
                "refusing symlink extensions/requirements.txt"
            );
            if meta.is_file() && meta.len() > 0 {
                let mut resolved = Vec::with_capacity(args.len() + 2);
                resolved.push(args[0].clone());
                resolved.push("--with-requirements".to_string());
                resolved.push("extensions/requirements.txt".to_string());
                resolved.extend_from_slice(&args[1..]);
                return Ok(resolved);
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(err).context("inspect extensions/requirements.txt");
        }
    }
    Ok(args.to_vec())
}

#[allow(clippy::too_many_arguments)]
fn spawn_child(
    workspace: &str,
    manifest: &ConnectorManifest,
    spec: &ConnectorServerSpec,
    cwd: &Path,
    port: u16,
    token: &str,
    config: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
    venv_dir: Option<&Path>,
    data_dir: Option<&Path>,
) -> Result<Child> {
    let args = resolve_uv_args(&spec.command, &spec.args, cwd)?;
    let merged_path = meerai_host::binaries::build_workspace_path_env(
        Path::new(workspace),
        data_dir,
        std::env::var_os("PATH").as_deref(),
    );
    let resolved_cmd = meerai_host::binaries::resolve_command_in_path(
        &spec.command,
        merged_path.as_deref(),
    )
    .unwrap_or_else(|| PathBuf::from(&spec.command));
    let mut cmd = Command::new(&resolved_cmd);
    cmd.args(&args)
        .current_dir(cwd)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);

    for (k, v) in std::env::vars() {
        if !meerai_core::redact::is_sensitive_env_with(&k, &[]) {
            cmd.env(k, v);
        }
    }
    if let Some(path_val) = merged_path.as_deref() {
        cmd.env("PATH", path_val);
    }

    if !spec.env.contains_key("PYTHONDONTWRITEBYTECODE") {
        cmd.env("PYTHONDONTWRITEBYTECODE", "1");
    }
    if let Some(venv) = venv_dir
        && !spec.env.contains_key("UV_PROJECT_ENVIRONMENT")
    {
        cmd.env("UV_PROJECT_ENVIRONMENT", venv);
    }

    let mut resolved_config = BTreeMap::new();
    for entry in &manifest.config {
        let value = config
            .get(&entry.key)
            .cloned()
            .unwrap_or_else(|| entry.default.clone());
        resolved_config.insert(entry.key.clone(), value);
    }
    for (k, v) in config {
        resolved_config
            .entry(k.clone())
            .or_insert_with(|| v.clone());
    }

    for (k, v) in &spec.env {
        if k.starts_with("MEERAI_CONNECTOR_")
            || k == "MEERAI_WORKSPACE"
            || k == "MEERAI_CONFIG_JSON"
        {
            continue;
        }
        let mut expanded = v.clone();
        for (ck, cv) in &resolved_config {
            expanded = expanded.replace(&format!("{{config:{ck}}}"), cv);
        }
        cmd.env(k, expanded);
    }

    cmd.env("MEERAI_CONNECTOR_HOST", "127.0.0.1");
    cmd.env("MEERAI_CONNECTOR_PORT", port.to_string());
    cmd.env("MEERAI_CONNECTOR_TOKEN", token);
    cmd.env("MEERAI_CONNECTOR_ID", &manifest.id);
    cmd.env("MEERAI_WORKSPACE", workspace);
    cmd.env(
        "MEERAI_CONFIG_JSON",
        serde_json::to_string(&resolved_config).unwrap_or_else(|_| "{}".to_string()),
    );

    for secret_spec in &manifest.secrets {
        if let Some(value) = secrets.get(&secret_spec.key) {
            cmd.env(&secret_spec.key, value);
        }
    }

    cmd.spawn()
        .with_context(|| format!("failed to launch '{}'", spec.command))
}

enum ReadinessOutcome {
    Stopped,
    Failed(String),
}

fn is_health_response_ready(protocol: ConnectorProtocol, body: &[u8]) -> bool {
    match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(json) => {
            let Some(obj) = json.as_object() else {
                return false;
            };
            match protocol {
                ConnectorProtocol::HubV1 => {
                    obj.get("ok").and_then(|v| v.as_bool()) == Some(true)
                        && obj.get("ready").and_then(|v| v.as_bool()) == Some(true)
                }
                ConnectorProtocol::Http => {
                    let ok = obj.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
                    let ready = obj.get("ready").and_then(|v| v.as_bool()).unwrap_or(true);
                    ok && ready
                }
            }
        }
        Err(_) => protocol == ConnectorProtocol::Http,
    }
}

async fn wait_for_health(
    client: &reqwest::Client,
    protocol: ConnectorProtocol,
    url: &str,
    token: &str,
    timeout: Duration,
    child: &mut Child,
    stop_rx: &mut watch::Receiver<bool>,
) -> Result<(), ReadinessOutcome> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if *stop_rx.borrow() {
            return Err(ReadinessOutcome::Stopped);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                return Err(ReadinessOutcome::Failed(format!(
                    "server exited during startup ({status})"
                )));
            }
            Ok(None) => {}
            Err(err) => {
                return Err(ReadinessOutcome::Failed(format!(
                    "server process status error: {err}"
                )));
            }
        }
        if let Ok(resp) = client
            .get(url)
            .header("Authorization", format!("Bearer {token}"))
            .timeout(Duration::from_secs(2))
            .send()
            .await
            && resp.status().is_success()
            && let Ok(body) = resp.bytes().await
            && is_health_response_ready(protocol, &body)
        {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(ReadinessOutcome::Failed(
                "connector server health check timed out".to_string(),
            ));
        }
        tokio::select! {
            _ = tokio::time::sleep(HEALTH_POLL_INTERVAL) => {}
            _ = stop_rx.changed() => {
                if *stop_rx.borrow() {
                    return Err(ReadinessOutcome::Stopped);
                }
            }
        }
    }
}

fn spawn_log_reader<R: AsyncRead + Unpin + Send + 'static>(
    reader: R,
    logs: Arc<Mutex<VecDeque<String>>>,
    secret_values: Arc<Vec<String>>,
) {
    tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let redacted = meerai_agents::redact_text_with_secrets(&line, &secret_values);
            let clipped: String = redacted.chars().take(MAX_LOG_LINE_CHARS).collect();
            if let Ok(mut guard) = logs.lock() {
                if guard.len() >= MAX_LOG_LINES {
                    guard.pop_front();
                }
                guard.push_back(clipped);
            }
        }
    });
}

#[cfg(unix)]
async fn wait_for_process_group_exit(target: libc::pid_t, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while unsafe { libc::kill(target, 0) } == 0 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[cfg(unix)]
async fn kill_process_group_cleanup(pgid: Option<u32>) {
    let Some(pgid) = pgid.filter(|&p| p > 0) else {
        return;
    };
    let target = -(pgid as libc::pid_t);
    if unsafe { libc::kill(target, 0) } != 0 {
        return;
    }
    unsafe {
        libc::kill(target, libc::SIGTERM);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    unsafe {
        libc::kill(target, libc::SIGKILL);
    }
    wait_for_process_group_exit(target, KILL_WAIT_TIMEOUT).await;
}

#[cfg(windows)]
async fn kill_process_group_cleanup(pgid: Option<u32>) {
    let Some(pid) = pgid.filter(|&p| p > 0) else {
        return;
    };
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
}

#[cfg(not(any(unix, windows)))]
async fn kill_process_group_cleanup(_pgid: Option<u32>) {}

async fn terminate_child(child: &mut Child, pgid: Option<u32>) {
    #[cfg(unix)]
    {
        let valid_pgid = pgid.filter(|&p| p > 0).map(|p| -(p as libc::pid_t));
        if matches!(child.try_wait(), Ok(None)) {
            if let Some(target) = valid_pgid {
                unsafe {
                    libc::kill(target, libc::SIGTERM);
                }
            }
            let _ = tokio::time::timeout(STOP_GRACE_PERIOD, child.wait()).await;
        }
        if let Some(target) = valid_pgid {
            unsafe {
                libc::kill(target, libc::SIGKILL);
            }
        }
        if matches!(child.try_wait(), Ok(None)) {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(KILL_WAIT_TIMEOUT, child.wait()).await;
        }
        if let Some(target) = valid_pgid {
            wait_for_process_group_exit(target, KILL_WAIT_TIMEOUT).await;
        }
    }

    #[cfg(windows)]
    {
        let valid_pid = pgid.filter(|&p| p > 0);
        if matches!(child.try_wait(), Ok(None)) {
            if let Some(pid) = valid_pid {
                let _ = Command::new("taskkill")
                    .args(["/T", "/PID", &pid.to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await;
            }
            let _ = tokio::time::timeout(STOP_GRACE_PERIOD, child.wait()).await;
        }
        if let Some(pid) = valid_pid {
            let _ = Command::new("taskkill")
                .args(["/T", "/F", "/PID", &pid.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;
        }
        if matches!(child.try_wait(), Ok(None)) {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(KILL_WAIT_TIMEOUT, child.wait()).await;
        }
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = pgid;
        if matches!(child.try_wait(), Ok(None)) {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(KILL_WAIT_TIMEOUT, child.wait()).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_server_cwd_stays_inside_workspace() {
        let dir = tempfile::TempDir::new().unwrap();
        let ws = dir.path().join("ws");
        let sub = ws.join(".meerai/connectors/bridge");
        std::fs::create_dir_all(&sub).unwrap();
        assert_eq!(
            resolve_server_cwd(&ws, Some(".meerai/connectors/bridge")).unwrap(),
            sub.canonicalize().unwrap()
        );
        assert!(resolve_server_cwd(&ws, Some("../outside")).is_err());
        assert!(resolve_server_cwd(&ws, Some("/tmp")).is_err());
    }

    #[test]
    fn generate_connector_token_is_64_hex_chars() {
        let tok = generate_connector_token().unwrap();
        assert_eq!(tok.len(), 64);
        assert!(tok.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn health_readiness_requires_json_ok_and_ready_for_hub_v1() {
        assert!(is_health_response_ready(
            ConnectorProtocol::HubV1,
            br#"{"ok":true,"ready":true}"#
        ));
        assert!(!is_health_response_ready(
            ConnectorProtocol::HubV1,
            br#"{"ok":true,"ready":false}"#
        ));
        assert!(!is_health_response_ready(
            ConnectorProtocol::HubV1,
            br#"{"ok":true}"#
        ));
        assert!(!is_health_response_ready(
            ConnectorProtocol::HubV1,
            b"<html>200 OK</html>"
        ));
        assert!(is_health_response_ready(ConnectorProtocol::Http, b"ok"));
        assert!(!is_health_response_ready(
            ConnectorProtocol::Http,
            br#"{"ready":false}"#
        ));
    }

    #[test]
    fn port_lease_reserves_unique_ports_and_releases_on_drop() {
        let lease_a = allocate_port_lease().unwrap();
        let lease_b = allocate_port_lease().unwrap();
        assert_ne!(lease_a.port(), lease_b.port());
        let port_a = lease_a.port();
        assert!(active_ports().lock().unwrap().contains(&port_a));
        drop(lease_a);
        assert!(!active_ports().lock().unwrap().contains(&port_a));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn terminate_child_waits_until_grandchild_in_process_group_exits() {
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg("sleep 30 & echo $!; wait")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        cmd.process_group(0);

        let mut child = cmd.spawn().unwrap();
        let pgid = child.id();
        let stdout = child.stdout.take().unwrap();
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).await.unwrap();
        drop(reader);
        let grandchild_pid: libc::pid_t = line.trim().parse().unwrap();

        terminate_child(&mut child, pgid).await;
        let deadline = Instant::now() + KILL_WAIT_TIMEOUT;
        while unsafe { libc::kill(grandchild_pid, 0) } == 0 && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_ne!(unsafe { libc::kill(grandchild_pid, 0) }, 0);
    }

    #[test]
    fn resolve_uv_args_includes_extension_requirements_when_present() {
        let dir = tempfile::TempDir::new().unwrap();
        let base_args = vec![
            "run".to_string(),
            "--no-project".to_string(),
            "--with-requirements".to_string(),
            "requirements.txt".to_string(),
            "python".to_string(),
            "server.py".to_string(),
        ];
        assert_eq!(
            resolve_uv_args("uv", &base_args, dir.path()).unwrap(),
            base_args
        );

        let ext_dir = dir.path().join("extensions");
        std::fs::create_dir_all(&ext_dir).unwrap();
        let req_path = ext_dir.join("requirements.txt");
        std::fs::write(&req_path, "").unwrap();
        assert_eq!(
            resolve_uv_args("uv", &base_args, dir.path()).unwrap(),
            base_args
        );

        std::fs::write(&req_path, "httpx>=0.27\n").unwrap();
        assert_eq!(
            resolve_uv_args("uv", &base_args, dir.path()).unwrap(),
            vec![
                "run",
                "--with-requirements",
                "extensions/requirements.txt",
                "--no-project",
                "--with-requirements",
                "requirements.txt",
                "python",
                "server.py",
            ]
        );
        assert_eq!(
            resolve_uv_args("python3", &base_args, dir.path()).unwrap(),
            base_args
        );

        #[cfg(unix)]
        {
            std::fs::remove_file(&req_path).unwrap();
            let target = dir.path().join("outside.txt");
            std::fs::write(&target, "requests\n").unwrap();
            std::os::unix::fs::symlink(&target, &req_path).unwrap();
            assert!(resolve_uv_args("uv", &base_args, dir.path()).is_err());
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn spawn_child_resolves_command_from_workspace_meerai_bin() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::TempDir::new().unwrap();
        let ws = dir.path().join("ws");
        let bin_dir = meerai_host::binaries::workspace_bin_dir(&ws);
        std::fs::create_dir_all(&bin_dir).unwrap();
        let fake_cmd = bin_dir.join("meerai-fake-connector-bin");
        std::fs::write(&fake_cmd, "#!/bin/sh\necho from-workspace-bin\n").unwrap();
        let mut perms = std::fs::metadata(&fake_cmd).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&fake_cmd, perms).unwrap();

        let manifest = ConnectorManifest {
            id: "fake".to_string(),
            title: "Fake".to_string(),
            description: String::new(),
            enabled: true,
            pack: None,
            transport: crate::connector::ConnectorTransport::Push,
            protocol: ConnectorProtocol::HubV1,
            base_url: None,
            server: Some(ConnectorServerSpec {
                command: "meerai-fake-connector-bin".to_string(),
                args: Vec::new(),
                cwd: None,
                env: BTreeMap::new(),
                health_path: "/health".to_string(),
                startup_timeout_secs: 5,
                restart_policy: ConnectorRestartPolicy::Never,
            }),
            auth: None,
            secrets: Vec::new(),
            config: Vec::new(),
            poll: None,
            inbound: Default::default(),
            outbound: Default::default(),
            ui: Default::default(),
        };
        let spec = manifest.server.as_ref().unwrap();
        let child = spawn_child(
            ws.to_str().unwrap(),
            &manifest,
            spec,
            &ws,
            12345,
            "tok",
            &BTreeMap::new(),
            &BTreeMap::new(),
            None,
            None,
        )
        .unwrap();
        let out = child.wait_with_output().await.unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "from-workspace-bin");
    }
}
