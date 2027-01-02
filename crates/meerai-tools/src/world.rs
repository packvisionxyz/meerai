use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::time::Duration;

use ignore::WalkBuilder;
use meerai_core::async_trait;
use meerai_core::network::NetworkPolicy;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

use crate::code::paths::is_sensitive_path;
use crate::code::shell::scrub_command_env;
use crate::net_proxy::AllowlistProxy;

const MAX_CAPTURED_STREAM_BYTES: usize = 1024 * 1024;
const MAX_WORKSPACE_SENSITIVE_FILES: usize = 1024;
const WORKSPACE_SENSITIVE_SCAN_DEPTH: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SandboxPolicy {
    WorkspaceWrite {
        workspace_root: PathBuf,
        writable_roots: Vec<PathBuf>,
        network: NetworkPolicy,
    },
    ReadOnly {
        workspace_root: PathBuf,
        network: NetworkPolicy,
    },
    Unrestricted,
}

impl SandboxPolicy {
    pub fn network_policy(&self) -> &NetworkPolicy {
        match self {
            Self::WorkspaceWrite { network, .. } | Self::ReadOnly { network, .. } => network,
            Self::Unrestricted => &NetworkPolicy::AllowAll,
        }
    }
}

#[derive(Clone)]
pub struct SharedEnvResolver(Arc<dyn Fn() -> BTreeMap<String, String> + Send + Sync>);

impl SharedEnvResolver {
    pub fn new<F>(resolver: F) -> Self
    where
        F: Fn() -> BTreeMap<String, String> + Send + Sync + 'static,
    {
        Self(Arc::new(resolver))
    }

    pub fn resolve(&self) -> BTreeMap<String, String> {
        (self.0)()
    }
}

impl std::fmt::Debug for SharedEnvResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SharedEnvResolver").finish()
    }
}

#[derive(Clone)]
pub struct SharedNetworkPolicyResolver(Arc<dyn Fn() -> NetworkPolicy + Send + Sync>);

impl SharedNetworkPolicyResolver {
    pub fn new<F>(resolver: F) -> Self
    where
        F: Fn() -> NetworkPolicy + Send + Sync + 'static,
    {
        Self(Arc::new(resolver))
    }

    pub fn resolve(&self) -> NetworkPolicy {
        (self.0)()
    }
}

impl std::fmt::Debug for SharedNetworkPolicyResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SharedNetworkPolicyResolver").finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldCommand {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub removed_env_vars: Vec<String>,
    pub env_allowlist: Option<Vec<String>>,
    pub injected_env: BTreeMap<String, String>,
}

#[derive(Debug)]
pub enum WorldExecOutcome {
    Output {
        output: Output,
        blocked_network_hosts: Vec<String>,
    },
    TimedOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldKind {
    Host,
    Seatbelt,
    Bubblewrap,
}

impl WorldKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Seatbelt => "seatbelt",
            Self::Bubblewrap => "bubblewrap",
        }
    }
}

impl std::fmt::Display for WorldKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[async_trait]
pub trait ExecutionWorld: Send + Sync + std::fmt::Debug {
    fn kind(&self) -> WorldKind;
    fn is_sandboxed(&self) -> bool;
    fn warning(&self) -> Option<&str> {
        None
    }
    async fn spawn_command(
        &self,
        command: &WorldCommand,
        policy: &SandboxPolicy,
        timeout: Duration,
    ) -> std::io::Result<WorldExecOutcome>;
}

#[derive(Clone, Debug, Default)]
pub struct HostWorld {
    warning: Option<String>,
}

impl HostWorld {
    pub fn new() -> Self {
        Self { warning: None }
    }

    pub fn with_warning(warning: impl Into<String>) -> Self {
        Self {
            warning: Some(warning.into()),
        }
    }
}

#[async_trait]
impl ExecutionWorld for HostWorld {
    fn kind(&self) -> WorldKind {
        WorldKind::Host
    }

    fn is_sandboxed(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }

    async fn spawn_command(
        &self,
        command: &WorldCommand,
        policy: &SandboxPolicy,
        timeout: Duration,
    ) -> std::io::Result<WorldExecOutcome> {
        let proxy = start_allowlist_proxy_if_needed(policy).await?;
        let mut cmd = Command::new(&command.program);
        cmd.args(&command.args).current_dir(&command.cwd);
        let outcome = run_command(
            cmd,
            command,
            proxy.as_ref().map(AllowlistProxy::proxy_url).as_deref(),
            &[],
            timeout,
        )
        .await?;
        Ok(attach_blocked_hosts(outcome, proxy.as_ref()))
    }
}

#[derive(Clone, Debug, Default)]
pub struct SeatbeltWorld;

impl SeatbeltWorld {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl ExecutionWorld for SeatbeltWorld {
    fn kind(&self) -> WorldKind {
        WorldKind::Seatbelt
    }

    fn is_sandboxed(&self) -> bool {
        true
    }

    async fn spawn_command(
        &self,
        command: &WorldCommand,
        policy: &SandboxPolicy,
        timeout: Duration,
    ) -> std::io::Result<WorldExecOutcome> {
        #[cfg(target_os = "macos")]
        {
            if matches!(policy, SandboxPolicy::Unrestricted) {
                let mut cmd = Command::new(&command.program);
                cmd.args(&command.args).current_dir(&command.cwd);
                return run_command(cmd, command, None, &[], timeout).await;
            }

            let proxy = start_allowlist_proxy_if_needed(policy).await?;
            let sensitive = collect_sensitive_paths(policy, false);
            let profile = seatbelt_profile_with_sensitive_and_proxy(
                policy,
                &sensitive,
                proxy.as_ref().map(AllowlistProxy::port),
            );
            let mut cmd = Command::new("/usr/bin/sandbox-exec");
            cmd.arg("-p")
                .arg(&profile)
                .arg(&command.program)
                .args(&command.args)
                .current_dir(&command.cwd);
            let mut sandbox_env = vec![("GIT_CONFIG_GLOBAL", "/dev/null".to_string())];
            sandbox_env.extend(sandbox_cache_env(policy, command, &std::env::temp_dir()));
            let outcome = run_command(
                cmd,
                command,
                proxy.as_ref().map(AllowlistProxy::proxy_url).as_deref(),
                &sandbox_env,
                timeout,
            )
            .await?;
            Ok(attach_blocked_hosts(outcome, proxy.as_ref()))
        }

        #[cfg(not(target_os = "macos"))]
        {
            let _ = (command, policy, timeout);
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "Seatbelt sandbox is only supported on macOS",
            ))
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct BubblewrapWorld;

impl BubblewrapWorld {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl ExecutionWorld for BubblewrapWorld {
    fn kind(&self) -> WorldKind {
        WorldKind::Bubblewrap
    }

    fn is_sandboxed(&self) -> bool {
        true
    }

    async fn spawn_command(
        &self,
        command: &WorldCommand,
        policy: &SandboxPolicy,
        timeout: Duration,
    ) -> std::io::Result<WorldExecOutcome> {
        #[cfg(target_os = "linux")]
        {
            if matches!(policy, SandboxPolicy::Unrestricted) {
                let mut cmd = Command::new(&command.program);
                cmd.args(&command.args).current_dir(&command.cwd);
                return run_command(cmd, command, None, &[], timeout).await;
            }

            let proxy = start_allowlist_proxy_if_needed(policy).await?;
            let args = bwrap_args(policy, command);
            let mut cmd = Command::new("bwrap");
            cmd.args(args);
            let sandbox_env = sandbox_cache_env(policy, command, Path::new("/tmp"));
            let outcome = run_command(
                cmd,
                command,
                proxy.as_ref().map(AllowlistProxy::proxy_url).as_deref(),
                &sandbox_env,
                timeout,
            )
            .await?;
            Ok(attach_blocked_hosts(outcome, proxy.as_ref()))
        }

        #[cfg(not(target_os = "linux"))]
        {
            let _ = (command, policy, timeout);
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "bubblewrap sandbox is only supported on Linux",
            ))
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SensitivePaths {
    pub(crate) dirs: Vec<PathBuf>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) allowed_read_dirs: Vec<PathBuf>,
}

fn push_unique_path(list: &mut Vec<PathBuf>, path: PathBuf) {
    if !list.contains(&path) {
        list.push(path);
    }
}

fn canonical_or_self(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn collect_host_sensitive_paths(workspace_root: &Path, out: &mut SensitivePaths) {
    let canon_ws = canonical_or_self(workspace_root);
    if let Some(home) = meerai_core::env::home_dir() {
        for rel in [
            ".ssh",
            ".aws",
            ".gnupg",
            ".kube",
            ".docker",
            ".config/gh",
            ".config/gcloud",
            ".azure",
            ".config/op",
            ".config/helm",
            ".config/git",
            ".config/hub",
            ".config/heroku",
            ".config/vercel",
            ".config/netlify",
            ".config/wrangler",
            ".config/fly",
            ".config/doctl",
            ".config/terraform",
            ".terraform.d",
            ".config/rclone",
            ".config/restic",
            ".config/borg",
            ".config/age",
            ".config/sops",
            ".config/1password",
            ".config/Bitwarden",
            ".config/Code",
            ".config/google-chrome",
            ".config/Signal",
            ".config/Slack",
            ".config/discord",
            ".password-store",
            ".local/share/keyrings",
            ".mozilla",
            ".cache/meerai",
            "Library/Keychains",
        ] {
            let dir = home.join(rel);
            let canon_dir = canonical_or_self(&dir);
            if !canon_ws.starts_with(&canon_dir) {
                push_unique_path(&mut out.dirs, dir);
            }
        }
        for rel in [
            ".netrc",
            "_netrc",
            ".npmrc",
            ".pypirc",
            ".git-credentials",
            ".gitconfig",
            ".bash_history",
            ".zsh_history",
            ".cargo/credentials",
            ".cargo/credentials.toml",
            ".gem/credentials",
            ".m2/settings.xml",
            ".pgpass",
            ".my.cnf",
        ] {
            push_unique_path(&mut out.files, home.join(rel));
        }
    }

    if let Some(dir) = meerai_core::env::config_dir() {
        let canon_dir = canonical_or_self(&dir);
        if !canon_ws.starts_with(&canon_dir) {
            push_unique_path(&mut out.dirs, dir);
        }
    }
    if let Some(dir) = meerai_core::env::data_dir() {
        let canon_dir = canonical_or_self(&dir);
        if !canon_ws.starts_with(&canon_dir) {
            push_unique_path(&mut out.dirs, dir.clone());
            push_unique_path(&mut out.allowed_read_dirs, dir.join("studio").join("bin"));
            push_unique_path(&mut out.allowed_read_dirs, dir.join("hub").join("bin"));
        }
    }
}

fn collect_worktree_sensitive_paths(
    workspace_root: &Path,
    writable_roots: &[PathBuf],
    out: &mut SensitivePaths,
) {
    let dot_git = workspace_root.join(".git");
    let Ok(meta) = std::fs::symlink_metadata(&dot_git) else {
        return;
    };
    if !meta.is_file() {
        return;
    }
    let Ok(raw) = std::fs::read_to_string(&dot_git) else {
        return;
    };
    let Some(gitdir_raw) = raw
        .lines()
        .find_map(|line| line.trim().strip_prefix("gitdir:"))
    else {
        return;
    };
    let gitdir_path = {
        let p = PathBuf::from(gitdir_raw.trim());
        if p.is_absolute() {
            p
        } else {
            workspace_root.join(p)
        }
    };
    let canon_gitdir = canonical_or_self(&gitdir_path);
    let Some(worktrees_dir) = canon_gitdir.parent() else {
        return;
    };
    if worktrees_dir.file_name().and_then(|n| n.to_str()) != Some("worktrees") {
        return;
    }
    let Some(repo_git_dir) = worktrees_dir.parent() else {
        return;
    };
    push_unique_path(&mut out.dirs, repo_git_dir.join("hooks"));
    if let Ok(entries) = std::fs::read_dir(worktrees_dir) {
        let current_name = canon_gitdir.file_name().map(ToOwned::to_owned);
        for entry in entries.flatten() {
            if Some(entry.file_name()) != current_name {
                push_unique_path(&mut out.dirs, entry.path());
            }
        }
    }
    if let Some(repo_root) = repo_git_dir.parent() {
        let canon_ws = canonical_or_self(workspace_root);
        let canon_root = canonical_or_self(repo_root);
        if canon_root != canon_ws
            && !writable_roots
                .iter()
                .any(|r| canonical_or_self(r) == canon_root)
        {
            collect_workspace_sensitive_files(repo_root, out);
        }
    }
}

fn is_cache_envrc(path: &Path, cache_root: &Path) -> bool {
    path.starts_with(cache_root)
        && path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(".envrc"))
}

fn collect_workspace_sensitive_files(workspace_root: &Path, out: &mut SensitivePaths) {
    if !workspace_root.is_dir() {
        return;
    }
    let cache_root = workspace_root.join(".meerai").join("cache");
    let walker = WalkBuilder::new(workspace_root)
        .hidden(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false)
        .follow_links(false)
        .max_depth(Some(WORKSPACE_SENSITIVE_SCAN_DEPTH))
        .filter_entry(|entry| {
            !matches!(
                entry.file_name().to_str(),
                Some(".git" | "target" | "node_modules" | ".venv" | "venv")
            )
        })
        .build();

    for entry in walker.flatten() {
        if out.files.len() >= MAX_WORKSPACE_SENSITIVE_FILES {
            break;
        }
        let path = entry.path();
        if entry.file_type().is_some_and(|ft| ft.is_file())
            && is_sensitive_path(path)
            && !is_cache_envrc(path, &cache_root)
        {
            push_unique_path(&mut out.files, path.to_path_buf());
        }
    }
}

fn collect_sensitive_paths(policy: &SandboxPolicy, existing_only: bool) -> SensitivePaths {
    let mut out = SensitivePaths::default();
    let (workspace_root, writable_roots): (&Path, &[PathBuf]) = match policy {
        SandboxPolicy::Unrestricted => return out,
        SandboxPolicy::ReadOnly { workspace_root, .. } => (workspace_root.as_path(), &[]),
        SandboxPolicy::WorkspaceWrite {
            workspace_root,
            writable_roots,
            ..
        } => (workspace_root.as_path(), writable_roots.as_slice()),
    };

    collect_host_sensitive_paths(workspace_root, &mut out);
    collect_worktree_sensitive_paths(workspace_root, writable_roots, &mut out);
    collect_workspace_sensitive_files(workspace_root, &mut out);

    if existing_only {
        out.dirs
            .retain(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()));
        out.files
            .retain(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file()));
        out.allowed_read_dirs
            .retain(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()));
    }
    out
}

async fn read_capped_stream<R: AsyncRead + Unpin>(mut reader: R) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut truncated = false;
    loop {
        let n = reader.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        if buf.len() < MAX_CAPTURED_STREAM_BYTES {
            let remaining = MAX_CAPTURED_STREAM_BYTES - buf.len();
            let take = n.min(remaining);
            buf.extend_from_slice(&chunk[..take]);
            if take < n {
                truncated = true;
            }
        } else {
            truncated = true;
        }
    }
    if truncated {
        buf.extend_from_slice(b"\n[stream capped at 1 MiB]");
    }
    Ok(buf)
}

fn attach_blocked_hosts(
    outcome: WorldExecOutcome,
    proxy: Option<&AllowlistProxy>,
) -> WorldExecOutcome {
    match outcome {
        WorldExecOutcome::Output { output, .. } => WorldExecOutcome::Output {
            output,
            blocked_network_hosts: proxy.map(AllowlistProxy::blocked_hosts).unwrap_or_default(),
        },
        WorldExecOutcome::TimedOut => WorldExecOutcome::TimedOut,
    }
}

async fn start_allowlist_proxy_if_needed(
    policy: &SandboxPolicy,
) -> std::io::Result<Option<AllowlistProxy>> {
    match policy.network_policy() {
        NetworkPolicy::AllowHosts { allow_groups } => {
            AllowlistProxy::start(allow_groups).await.map(Some)
        }
        NetworkPolicy::Deny | NetworkPolicy::AllowAll => Ok(None),
    }
}

fn sandbox_cache_env(
    policy: &SandboxPolicy,
    command: &WorldCommand,
    tmp_root: &Path,
) -> Vec<(&'static str, String)> {
    let SandboxPolicy::WorkspaceWrite { workspace_root, .. } = policy else {
        return Vec::new();
    };
    let mut env = Vec::new();
    for (key, subdir) in [
        ("UV_CACHE_DIR", "meerai-uv-cache"),
        ("BUN_INSTALL_CACHE_DIR", "meerai-bun-cache"),
    ] {
        if !command.injected_env.contains_key(key) {
            env.push((key, tmp_root.join(subdir).to_string_lossy().into_owned()));
        }
    }
    let cache_root = workspace_root.join(".meerai").join("cache");
    for (key, subdir) in [
        ("CARGO_HOME", "cargo-home"),
        ("NPM_CONFIG_CACHE", "npm"),
        ("PIP_CACHE_DIR", "pip"),
        ("GOMODCACHE", "gomod"),
    ] {
        if !command.injected_env.contains_key(key) {
            env.push((key, cache_root.join(subdir).to_string_lossy().into_owned()));
        }
    }
    env
}

async fn run_command(
    mut cmd: Command,
    command: &WorldCommand,
    proxy_url: Option<&str>,
    sandbox_env: &[(&str, String)],
    timeout: Duration,
) -> std::io::Result<WorldExecOutcome> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(allow) = &command.env_allowlist {
        cmd.env_clear();
        for key in allow {
            if let Ok(value) = std::env::var(key) {
                cmd.env(key, value);
            }
        }
    }
    scrub_command_env(&mut cmd, &command.removed_env_vars);
    for var in &command.removed_env_vars {
        cmd.env_remove(var);
    }
    for (key, value) in sandbox_env {
        cmd.env(key, value);
    }
    for (key, value) in &command.injected_env {
        cmd.env(key, value);
    }
    if let Some(proxy_url) = proxy_url {
        for key in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "http_proxy",
            "https_proxy",
            "ALL_PROXY",
            "all_proxy",
        ] {
            cmd.env(key, proxy_url);
        }
        cmd.env_remove("NO_PROXY");
        cmd.env_remove("no_proxy");
    }
    #[cfg(unix)]
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.as_std_mut().pre_exec(|| {
            libc::setpgid(0, 0);
            let file_limit = libc::rlimit {
                rlim_cur: 1024 * 1024 * 1024,
                rlim_max: 1024 * 1024 * 1024,
            };
            libc::setrlimit(libc::RLIMIT_FSIZE, &file_limit);
            let core_limit = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            libc::setrlimit(libc::RLIMIT_CORE, &core_limit);
            Ok(())
        });
    }

    let mut child = cmd.spawn()?;
    let stdout_handle = child
        .stdout
        .take()
        .map(|pipe| tokio::spawn(read_capped_stream(pipe)));
    let stderr_handle = child
        .stderr
        .take()
        .map(|pipe| tokio::spawn(read_capped_stream(pipe)));

    let status = match tokio::time::timeout(timeout, child.wait()).await {
        Err(_) => {
            #[cfg(unix)]
            if let Some(pid) = child.id().filter(|&pid| pid > 0) {
                unsafe {
                    libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
                }
            }
            #[cfg(windows)]
            if let Some(pid) = child.id().filter(|&pid| pid > 0) {
                let _ = Command::new("taskkill")
                    .args(["/T", "/F", "/PID", &pid.to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await;
            }
            let _ = child.start_kill();
            let _ = child.wait().await;
            if let Some(handle) = stdout_handle {
                handle.abort();
            }
            if let Some(handle) = stderr_handle {
                handle.abort();
            }
            return Ok(WorldExecOutcome::TimedOut);
        }
        Ok(Err(error)) => {
            if let Some(handle) = stdout_handle {
                handle.abort();
            }
            if let Some(handle) = stderr_handle {
                handle.abort();
            }
            return Err(error);
        }
        Ok(Ok(status)) => status,
    };

    let stdout = match stdout_handle {
        Some(handle) => handle.await.unwrap_or(Ok(Vec::new()))?,
        None => Vec::new(),
    };
    let stderr = match stderr_handle {
        Some(handle) => handle.await.unwrap_or(Ok(Vec::new()))?,
        None => Vec::new(),
    };

    Ok(WorldExecOutcome::Output {
        output: Output {
            status,
            stdout,
            stderr,
        },
        blocked_network_hosts: Vec::new(),
    })
}

pub fn strict_env_allowlist() -> Vec<String> {
    let mut keys: Vec<String> = [
        "PATH",
        "HOME",
        "USER",
        "LOGNAME",
        "SHELL",
        "TERM",
        "TMPDIR",
        "PWD",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "LC_MESSAGES",
    ]
    .iter()
    .map(|key| key.to_string())
    .collect();
    for (key, _) in std::env::vars() {
        if key.starts_with("LC_") && !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

fn escape_sbpl_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(ch),
        }
    }
    out
}

fn normalize_sbpl_subpath(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if raw == "/" {
        return "/".to_string();
    }
    raw.trim_end_matches('/').to_string()
}

fn push_sbpl_filter(rules: &mut Vec<String>, kind: &str, path: &Path) {
    let primary = normalize_sbpl_subpath(path);
    if !primary.is_empty() {
        let rule = format!("  ({kind} \"{}\")", escape_sbpl_string(&primary));
        if !rules.contains(&rule) {
            rules.push(rule);
        }
    }
    if let Ok(canonical) = std::fs::canonicalize(path) {
        let canon = normalize_sbpl_subpath(&canonical);
        if !canon.is_empty() {
            let rule = format!("  ({kind} \"{}\")", escape_sbpl_string(&canon));
            if !rules.contains(&rule) {
                rules.push(rule);
            }
        }
    }
}

fn push_sbpl_subpath(rules: &mut Vec<String>, path: &Path) {
    push_sbpl_filter(rules, "subpath", path);
}

fn push_sbpl_literal(rules: &mut Vec<String>, path: &Path) {
    push_sbpl_filter(rules, "literal", path);
}

fn sbpl_sensitive_read_rules(sensitive: &SensitivePaths) -> Vec<String> {
    let mut deny_rules = Vec::new();
    for dir in &sensitive.dirs {
        push_sbpl_subpath(&mut deny_rules, dir);
    }
    for file in &sensitive.files {
        push_sbpl_literal(&mut deny_rules, file);
    }
    deny_rules
}

fn sbpl_allowed_read_rules(sensitive: &SensitivePaths) -> Vec<String> {
    let mut allow_rules = Vec::new();
    for dir in &sensitive.allowed_read_dirs {
        push_sbpl_subpath(&mut allow_rules, dir);
    }
    allow_rules
}

fn seatbelt_network_rules(network: &NetworkPolicy, proxy_port: Option<u16>) -> String {
    match network {
        NetworkPolicy::Deny => "(deny network*)".to_string(),
        NetworkPolicy::AllowAll => "(allow network*)".to_string(),
        NetworkPolicy::AllowHosts { .. } => match proxy_port {
            Some(port) => format!(
                "(deny network*)\n(allow system-socket)\n(allow network-outbound (remote tcp \"localhost:{port}\"))"
            ),
            None => "(deny network*)".to_string(),
        },
    }
}

pub fn seatbelt_profile(policy: &SandboxPolicy) -> String {
    let sensitive = collect_sensitive_paths(policy, false);
    seatbelt_profile_with_sensitive_and_proxy(policy, &sensitive, None)
}

pub(crate) fn seatbelt_profile_with_sensitive_and_proxy(
    policy: &SandboxPolicy,
    sensitive: &SensitivePaths,
    proxy_port: Option<u16>,
) -> String {
    match policy {
        SandboxPolicy::Unrestricted => "(version 1)\n(allow default)\n".to_string(),
        SandboxPolicy::ReadOnly { network, .. } => {
            let network_rule = seatbelt_network_rules(network, proxy_port);
            let deny_reads = sbpl_sensitive_read_rules(sensitive);
            let deny_read_block = if deny_reads.is_empty() {
                String::new()
            } else {
                format!("(deny file-read*\n{}\n)\n", deny_reads.join("\n"))
            };
            let allow_reads = sbpl_allowed_read_rules(sensitive);
            let allow_read_block = if allow_reads.is_empty() {
                String::new()
            } else {
                format!("(allow file-read*\n{}\n)\n", allow_reads.join("\n"))
            };
            format!(
                "(version 1)\n\
                 (deny default)\n\
                 (allow process*)\n\
                 (allow sysctl-read)\n\
                 (allow mach-lookup)\n\
                 (allow signal (target self))\n\
                 {network_rule}\n\
                 (allow file-read*)\n\
                 {deny_read_block}\
                 {allow_read_block}\
                 (allow file-write*\n  (literal \"/dev/null\")\n)\n"
            )
        }
        SandboxPolicy::WorkspaceWrite {
            workspace_root,
            writable_roots,
            network,
            ..
        } => {
            let network_rule = seatbelt_network_rules(network, proxy_port);
            let deny_reads = sbpl_sensitive_read_rules(sensitive);
            let deny_read_block = if deny_reads.is_empty() {
                String::new()
            } else {
                format!("(deny file-read*\n{}\n)\n", deny_reads.join("\n"))
            };
            let allow_reads = sbpl_allowed_read_rules(sensitive);
            let allow_read_block = if allow_reads.is_empty() {
                String::new()
            } else {
                format!("(allow file-read*\n{}\n)\n", allow_reads.join("\n"))
            };
            let mut write_rules = vec!["  (literal \"/dev/null\")".to_string()];
            push_sbpl_subpath(&mut write_rules, &std::env::temp_dir());
            push_sbpl_subpath(&mut write_rules, workspace_root);
            for root in writable_roots {
                push_sbpl_subpath(&mut write_rules, root);
            }
            let write_block = write_rules.join("\n");
            let mut deny_writes = Vec::new();
            for dir in &sensitive.dirs {
                push_sbpl_subpath(&mut deny_writes, dir);
            }
            for file in &sensitive.files {
                push_sbpl_literal(&mut deny_writes, file);
            }
            for root in std::iter::once(workspace_root).chain(writable_roots.iter()) {
                push_sbpl_subpath(&mut deny_writes, &root.join(".git").join("hooks"));
            }
            let deny_write_block = if deny_writes.is_empty() {
                String::new()
            } else {
                format!("(deny file-write*\n{}\n)\n", deny_writes.join("\n"))
            };
            format!(
                "(version 1)\n\
                 (deny default)\n\
                 (allow process*)\n\
                 (allow sysctl-read)\n\
                 (allow mach-lookup)\n\
                 (allow signal (target self))\n\
                 {network_rule}\n\
                 (allow file-read*)\n\
                 {deny_read_block}\
                 {allow_read_block}\
                 (allow file-write*\n{write_block}\n)\n\
                 {deny_write_block}"
            )
        }
    }
}

pub fn bwrap_args(policy: &SandboxPolicy, command: &WorldCommand) -> Vec<String> {
    let sensitive = collect_sensitive_paths(policy, true);
    bwrap_args_with_sensitive(policy, command, &sensitive)
}

pub(crate) fn bwrap_args_with_sensitive(
    policy: &SandboxPolicy,
    command: &WorldCommand,
    sensitive: &SensitivePaths,
) -> Vec<String> {
    let mut args = Vec::new();
    match policy {
        SandboxPolicy::Unrestricted => {
            args.extend(["--bind", "/", "/"].into_iter().map(str::to_string));
            args.extend(["--dev", "/dev"].into_iter().map(str::to_string));
            args.extend(["--proc", "/proc"].into_iter().map(str::to_string));
        }
        SandboxPolicy::ReadOnly { network, .. } => {
            args.extend(["--ro-bind", "/", "/"].into_iter().map(str::to_string));
            args.extend(["--dev", "/dev"].into_iter().map(str::to_string));
            args.extend(["--proc", "/proc"].into_iter().map(str::to_string));
            args.extend(["--tmpfs", "/tmp"].into_iter().map(str::to_string));
            args.extend(
                [
                    "--unshare-pid",
                    "--unshare-ipc",
                    "--unshare-uts",
                    "--new-session",
                ]
                .into_iter()
                .map(str::to_string),
            );
            push_bwrap_sensitive_masks(&mut args, sensitive);
            if network.is_denied() {
                args.push("--unshare-net".to_string());
            }
        }
        SandboxPolicy::WorkspaceWrite {
            workspace_root,
            writable_roots,
            network,
            ..
        } => {
            args.extend(["--ro-bind", "/", "/"].into_iter().map(str::to_string));
            args.extend(["--dev", "/dev"].into_iter().map(str::to_string));
            args.extend(["--proc", "/proc"].into_iter().map(str::to_string));
            args.extend(["--tmpfs", "/tmp"].into_iter().map(str::to_string));
            args.extend(
                [
                    "--unshare-pid",
                    "--unshare-ipc",
                    "--unshare-uts",
                    "--new-session",
                ]
                .into_iter()
                .map(str::to_string),
            );

            let mut seen = Vec::new();
            for root in std::iter::once(workspace_root).chain(writable_roots.iter()) {
                let root_str = root.to_string_lossy().into_owned();
                if !seen.contains(&root_str) {
                    args.push("--bind".to_string());
                    args.push(root_str.clone());
                    args.push(root_str.clone());
                    seen.push(root_str);
                }
                let hooks_dir = root.join(".git").join("hooks");
                if std::fs::symlink_metadata(&hooks_dir).is_ok_and(|m| m.is_dir()) {
                    let hooks_str = hooks_dir.to_string_lossy().into_owned();
                    args.push("--ro-bind".to_string());
                    args.push(hooks_str.clone());
                    args.push(hooks_str);
                }
            }

            push_bwrap_sensitive_masks(&mut args, sensitive);

            if network.is_denied() {
                args.push("--unshare-net".to_string());
            }
        }
    }

    args.push("--die-with-parent".to_string());
    args.push("--chdir".to_string());
    args.push(command.cwd.to_string_lossy().into_owned());
    args.push("--".to_string());
    args.push(command.program.clone());
    args.extend(command.args.iter().cloned());
    args
}

fn push_bwrap_sensitive_masks(args: &mut Vec<String>, sensitive: &SensitivePaths) {
    for dir in &sensitive.dirs {
        args.push("--tmpfs".to_string());
        args.push(dir.to_string_lossy().into_owned());
    }
    for file in &sensitive.files {
        args.push("--ro-bind".to_string());
        args.push("/dev/null".to_string());
        args.push(file.to_string_lossy().into_owned());
    }
    for dir in &sensitive.allowed_read_dirs {
        let dir_str = dir.to_string_lossy().into_owned();
        args.push("--ro-bind".to_string());
        args.push(dir_str.clone());
        args.push(dir_str);
    }
}

fn sandbox_disabled_by_env() -> bool {
    std::env::var("MEERAI_DISABLE_SANDBOX")
        .ok()
        .is_some_and(|val| matches!(val.trim().to_ascii_lowercase().as_str(), "1" | "true"))
}

pub async fn detect_execution_world(enabled: bool) -> Arc<dyn ExecutionWorld> {
    if !enabled || sandbox_disabled_by_env() {
        return Arc::new(HostWorld::with_warning(
            "OS sandbox disabled; using Phase-1 in-process path guards",
        ));
    }

    #[cfg(target_os = "macos")]
    {
        let ok = tokio::time::timeout(
            Duration::from_secs(5),
            Command::new("/usr/bin/sandbox-exec")
                .args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status(),
        )
        .await
        .is_ok_and(|res| res.is_ok_and(|status| status.success()));
        if ok {
            return Arc::new(SeatbeltWorld::new());
        }
        Arc::new(HostWorld::with_warning(
            "Seatbelt sandbox unavailable; falling back to Phase-1 in-process path guards",
        ))
    }

    #[cfg(target_os = "linux")]
    {
        let ok = tokio::time::timeout(
            Duration::from_secs(5),
            Command::new("bwrap")
                .args(["--ro-bind", "/", "/", "--", "true"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status(),
        )
        .await
        .is_ok_and(|res| res.is_ok_and(|status| status.success()));
        if ok {
            return Arc::new(BubblewrapWorld::new());
        }
        Arc::new(HostWorld::with_warning(
            "bubblewrap sandbox unavailable; falling back to Phase-1 in-process path guards",
        ))
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Arc::new(HostWorld::with_warning(
            "no OS sandbox available on this platform; using Phase-1 in-process path guards",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::const_new(());

    struct EnvGuard {
        key: &'static str,
        prev: Option<String>,
    }

    impl EnvGuard {
        fn set(key: &'static str, val: &str) -> Self {
            let prev = std::env::var(key).ok();
            unsafe {
                std::env::set_var(key, val);
            }
            Self { key, prev }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            unsafe {
                match &self.prev {
                    Some(val) => std::env::set_var(self.key, val),
                    None => std::env::remove_var(self.key),
                }
            }
        }
    }

    #[test]
    fn seatbelt_profile_workspace_write_denies_network_and_scopes_writes() {
        let profile = seatbelt_profile(&SandboxPolicy::WorkspaceWrite {
            workspace_root: PathBuf::from("/tmp/my\"ws\\dir"),
            writable_roots: vec![PathBuf::from("/tmp/extra")],
            network: NetworkPolicy::Deny,
        });

        assert!(profile.contains("(version 1)"));
        assert!(profile.contains("(deny default)"));
        assert!(profile.contains("(allow process*)"));
        assert!(profile.contains("(allow sysctl-read)"));
        assert!(profile.contains("(allow mach-lookup)"));
        assert!(profile.contains("(allow signal (target self))"));
        assert!(profile.contains("(deny network*)"));
        assert!(!profile.contains("(allow network*)"));
        assert!(profile.contains("(allow file-read*)"));
        assert!(profile.contains("(literal \"/dev/null\")"));
        assert!(profile.contains("(subpath \"/tmp/my\\\"ws\\\\dir\")"));
        assert!(profile.contains("(subpath \"/tmp/extra\")"));
        assert!(profile.contains("(deny file-write*"));
        assert!(profile.contains("(subpath \"/tmp/my\\\"ws\\\\dir/.git/hooks\")"));
        assert!(profile.contains("(subpath \"/tmp/extra/.git/hooks\")"));
    }

    #[test]
    fn bwrap_args_builds_workspace_write_and_readonly_invocations() {
        let cmd = WorldCommand {
            program: "sh".to_string(),
            args: vec!["-c".to_string(), "echo ok".to_string()],
            cwd: PathBuf::from("/workspace"),
            removed_env_vars: Vec::new(),
            env_allowlist: None,
            injected_env: BTreeMap::new(),
        };

        let write_args = bwrap_args_with_sensitive(
            &SandboxPolicy::WorkspaceWrite {
                workspace_root: PathBuf::from("/workspace"),
                writable_roots: vec![PathBuf::from("/workspace"), PathBuf::from("/cache")],
                network: NetworkPolicy::Deny,
            },
            &cmd,
            &SensitivePaths::default(),
        );
        assert_eq!(
            write_args,
            vec![
                "--ro-bind",
                "/",
                "/",
                "--dev",
                "/dev",
                "--proc",
                "/proc",
                "--tmpfs",
                "/tmp",
                "--unshare-pid",
                "--unshare-ipc",
                "--unshare-uts",
                "--new-session",
                "--bind",
                "/workspace",
                "/workspace",
                "--bind",
                "/cache",
                "/cache",
                "--unshare-net",
                "--die-with-parent",
                "--chdir",
                "/workspace",
                "--",
                "sh",
                "-c",
                "echo ok",
            ]
        );

        let ro_args = bwrap_args_with_sensitive(
            &SandboxPolicy::ReadOnly {
                workspace_root: PathBuf::from("/workspace"),
                network: NetworkPolicy::AllowAll,
            },
            &cmd,
            &SensitivePaths::default(),
        );
        assert!(!ro_args.contains(&"--bind".to_string()));
        assert!(!ro_args.contains(&"--unshare-net".to_string()));
        assert!(ro_args.contains(&"--tmpfs".to_string()));
        assert!(ro_args.contains(&"--die-with-parent".to_string()));
    }

    #[tokio::test]
    async fn sensitive_paths_are_masked_in_seatbelt_and_bwrap() {
        let _lock = ENV_LOCK.lock().await;
        let fake_home = tempfile::tempdir().unwrap();
        let ssh_dir = fake_home.path().join(".ssh");
        std::fs::create_dir_all(&ssh_dir).unwrap();
        let netrc = fake_home.path().join(".netrc");
        std::fs::write(&netrc, "machine example").unwrap();

        let _home = EnvGuard::set("HOME", fake_home.path().to_str().unwrap());
        let _xdg_cfg = EnvGuard::set(
            "XDG_CONFIG_HOME",
            fake_home.path().join(".config").to_str().unwrap(),
        );
        let _xdg_data = EnvGuard::set(
            "XDG_DATA_HOME",
            fake_home.path().join(".local/share").to_str().unwrap(),
        );

        let ws = tempfile::tempdir().unwrap();
        let env_file = ws.path().join(".env");
        std::fs::write(&env_file, "SECRET=1").unwrap();
        let env_example = ws.path().join(".env.example");
        std::fs::write(&env_example, "SECRET=placeholder").unwrap();

        let ro_policy = SandboxPolicy::ReadOnly {
            workspace_root: ws.path().to_path_buf(),
            network: NetworkPolicy::Deny,
        };
        let profile = seatbelt_profile(&ro_policy);
        assert!(profile.contains("(deny file-read*"));
        assert!(profile.contains(&ssh_dir.to_string_lossy().to_string()));
        assert!(profile.contains(&netrc.to_string_lossy().to_string()));
        assert!(profile.contains(&env_file.to_string_lossy().to_string()));
        assert!(!profile.contains(&env_example.to_string_lossy().to_string()));

        let write_policy = SandboxPolicy::WorkspaceWrite {
            workspace_root: ws.path().to_path_buf(),
            writable_roots: Vec::new(),
            network: NetworkPolicy::Deny,
        };
        let cmd = WorldCommand {
            program: "sh".to_string(),
            args: vec!["-c".to_string(), "echo ok".to_string()],
            cwd: ws.path().to_path_buf(),
            removed_env_vars: Vec::new(),
            env_allowlist: None,
            injected_env: BTreeMap::new(),
        };
        let args = bwrap_args(&write_policy, &cmd);
        let bind_idx = args.iter().position(|a| a == "--bind").unwrap();
        let tmpfs_ssh_idx = args
            .windows(2)
            .position(|w| w[0] == "--tmpfs" && w[1] == ssh_dir.to_string_lossy())
            .expect("expected --tmpfs for .ssh");
        let ro_env_idx = args
            .windows(3)
            .position(|w| {
                w[0] == "--ro-bind" && w[1] == "/dev/null" && w[2] == env_file.to_string_lossy()
            })
            .expect("expected --ro-bind /dev/null for .env");
        assert!(tmpfs_ssh_idx > bind_idx);
        assert!(ro_env_idx > bind_idx);
        assert!(!args.iter().any(|a| a == &*env_example.to_string_lossy()));
    }

    #[test]
    fn worktree_masks_parent_git_hooks_sibling_worktrees_and_parent_env() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        let hooks = repo.join(".git").join("hooks");
        let self_wt_git = repo.join(".git").join("worktrees").join("w1");
        let sibling_wt_git = repo.join(".git").join("worktrees").join("w2");
        let wt = dir.path().join("wt-w1");
        std::fs::create_dir_all(&hooks).unwrap();
        std::fs::create_dir_all(&self_wt_git).unwrap();
        std::fs::create_dir_all(&sibling_wt_git).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(repo.join(".env"), "PARENT_SECRET=1").unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", self_wt_git.display()),
        )
        .unwrap();

        let profile = seatbelt_profile(&SandboxPolicy::WorkspaceWrite {
            workspace_root: wt,
            writable_roots: Vec::new(),
            network: NetworkPolicy::Deny,
        });
        assert!(profile.contains(&hooks.canonicalize().unwrap().to_string_lossy().to_string()));
        assert!(
            profile.contains(
                &sibling_wt_git
                    .canonicalize()
                    .unwrap()
                    .to_string_lossy()
                    .to_string()
            )
        );
        assert!(profile.contains(".env"));
    }

    #[test]
    fn workspace_cache_exempts_only_envrc_and_sets_package_env() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        let cache_pkg = ws.join(".meerai/cache/cargo-home/registry/src/pkg");
        let cache_envrc = cache_pkg.join(".envrc");
        let cache_creds = ws.join(".meerai/cache/cargo-home/credentials.toml");
        let root_envrc = ws.join(".envrc");
        std::fs::create_dir_all(&cache_pkg).unwrap();
        std::fs::write(&cache_envrc, "use flake\n").unwrap();
        std::fs::write(&cache_creds, "[registry]\ntoken = \"secret\"\n").unwrap();
        std::fs::write(&root_envrc, "export SECRET=1\n").unwrap();

        let mut sensitive = SensitivePaths::default();
        collect_workspace_sensitive_files(ws, &mut sensitive);
        assert!(!sensitive.files.contains(&cache_envrc));
        assert!(sensitive.files.contains(&cache_creds));
        assert!(sensitive.files.contains(&root_envrc));

        let policy = SandboxPolicy::WorkspaceWrite {
            workspace_root: ws.to_path_buf(),
            writable_roots: Vec::new(),
            network: NetworkPolicy::Deny,
        };
        let env = sandbox_cache_env(
            &policy,
            &WorldCommand {
                program: "sh".to_string(),
                args: Vec::new(),
                cwd: ws.to_path_buf(),
                env_allowlist: None,
                removed_env_vars: Vec::new(),
                injected_env: std::collections::BTreeMap::new(),
            },
            ws,
        );
        let cache_root = ws.join(".meerai/cache");
        for (key, subdir) in [
            ("CARGO_HOME", "cargo-home"),
            ("NPM_CONFIG_CACHE", "npm"),
            ("PIP_CACHE_DIR", "pip"),
            ("GOMODCACHE", "gomod"),
        ] {
            let expected = cache_root.join(subdir).to_string_lossy().into_owned();
            assert!(env.contains(&(key, expected)));
        }
    }
}
