use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::auth::{McpAuthResolver, ResolvedMcpAuth};
use crate::client::{McpConnection, connect_with_auth};
use crate::config::McpServerConfig;
use crate::error::{McpError, McpResult};
use crate::setup::{ServerReport, ServerStatus};
use crate::toolset::McpToolset;

#[derive(Debug, Default)]
struct RegistryState {
    entries: BTreeMap<String, ServerEntry>,
    completed_attempts: BTreeMap<String, u64>,
}

#[derive(Debug)]
enum ServerEntry {
    Connected(Arc<McpConnection>),
    NeedsAuth(String),
    Failed(String),
}

type ConnectGuard = Arc<tokio::sync::Mutex<()>>;

#[derive(Clone)]
pub struct McpRegistry {
    servers: Arc<Vec<McpServerConfig>>,
    workspace: PathBuf,
    state: Arc<Mutex<RegistryState>>,
    retired: tokio::sync::watch::Sender<bool>,
    attempts: Arc<Mutex<BTreeMap<String, ConnectGuard>>>,
    auth_resolver: Option<McpAuthResolver>,
}

impl std::fmt::Debug for McpRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpRegistry")
            .field("servers", &self.servers)
            .field("workspace", &self.workspace)
            .finish()
    }
}

impl McpRegistry {
    pub fn new(servers: Vec<McpServerConfig>, workspace: impl Into<PathBuf>) -> Self {
        let mut servers = servers;
        servers.sort_by(|left, right| left.name.cmp(&right.name));
        Self {
            servers: Arc::new(servers),
            workspace: workspace.into(),
            state: Arc::new(Mutex::new(RegistryState::default())),
            retired: tokio::sync::watch::channel(false).0,
            attempts: Arc::new(Mutex::new(BTreeMap::new())),
            auth_resolver: None,
        }
    }

    pub fn with_auth_resolver(mut self, resolver: McpAuthResolver) -> Self {
        self.auth_resolver = Some(resolver);
        self
    }

    pub fn empty(workspace: impl Into<PathBuf>) -> Self {
        Self::new(Vec::new(), workspace)
    }

    pub fn is_empty(&self) -> bool {
        self.servers.is_empty()
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    pub fn servers(&self) -> &[McpServerConfig] {
        &self.servers
    }

    pub fn server(&self, name: &str) -> Option<&McpServerConfig> {
        self.servers.iter().find(|server| server.name == name)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, RegistryState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn cached(&self, name: &str) -> Option<Arc<McpConnection>> {
        if self.is_retired() {
            return None;
        }
        match self.lock().entries.get(name) {
            Some(ServerEntry::Connected(conn)) => Some(conn.clone()),
            _ => None,
        }
    }

    pub fn is_retired(&self) -> bool {
        *self.retired.borrow()
    }

    pub fn retire(&self) {
        self.retired.send_replace(true);
        for connection in self.drain() {
            connection.invalidate();
        }
    }

    fn drain(&self) -> Vec<Arc<McpConnection>> {
        let mut state = self.lock();
        std::mem::take(&mut state.entries)
            .into_values()
            .filter_map(|entry| match entry {
                ServerEntry::Connected(conn) => Some(conn),
                ServerEntry::NeedsAuth(_) | ServerEntry::Failed(_) => None,
            })
            .collect()
    }

    pub fn failure(&self, name: &str) -> Option<String> {
        match self.lock().entries.get(name) {
            Some(ServerEntry::Failed(error)) => Some(error.clone()),
            _ => None,
        }
    }

    pub fn needs_auth_detail(&self, name: &str) -> Option<String> {
        match self.lock().entries.get(name) {
            Some(ServerEntry::NeedsAuth(detail)) => Some(detail.clone()),
            _ => None,
        }
    }

    pub fn mark_unauthorized(&self, name: &str, detail: String) {
        let message = sanitize_diagnostic(&detail);
        let removed = {
            let mut state = self.lock();
            state
                .entries
                .insert(name.to_string(), ServerEntry::NeedsAuth(message))
                .and_then(|entry| match entry {
                    ServerEntry::Connected(conn) => Some(conn),
                    _ => None,
                })
        };
        if let Some(conn) = removed {
            conn.invalidate();
        }
    }

    pub async fn ensure(&self, name: &str) -> McpResult<Arc<McpConnection>> {
        if let Some(connection) = self.cached(name) {
            return Ok(connection);
        }
        let server = self
            .server(name)
            .ok_or_else(|| crate::error::McpError::Config(format!("unknown mcp server '{name}'")))?
            .clone();
        // One attempt per server at a time: a second caller waits for the first
        // and then reuses its connection instead of starting a second process.
        let guard = {
            let mut attempts = self.attempts.lock().unwrap_or_else(|p| p.into_inner());
            attempts.entry(name.to_string()).or_default().clone()
        };
        let seen = self.completed_attempts(name);
        let _held = guard.lock().await;
        if let Some(connection) = self.cached(name) {
            return Ok(connection);
        }
        // A caller that waited behind an attempt reuses that attempt's result
        // instead of starting a second process.
        if self.completed_attempts(name) > seen {
            if let Some(detail) = self.needs_auth_detail(name) {
                return Err(McpError::AuthRequired(detail));
            }
            return match self.failure(name) {
                Some(error) => Err(crate::error::McpError::Transport(error)),
                None => Err(retired_error()),
            };
        }
        self.connect_and_store(name, &server).await
    }

    fn completed_attempts(&self, name: &str) -> u64 {
        self.lock()
            .completed_attempts
            .get(name)
            .copied()
            .unwrap_or(0)
    }

    async fn connect_and_store(
        &self,
        name: &str,
        server: &McpServerConfig,
    ) -> McpResult<Arc<McpConnection>> {
        let resolved_auth: Option<ResolvedMcpAuth> = self
            .auth_resolver
            .as_ref()
            .and_then(|resolver| resolver(name));
        let mut retired = self.retired.subscribe();
        let result = tokio::select! {
            biased;
            _ = retired.wait_for(|retired| *retired) => return Err(retired_error()),
            result = connect_with_auth(
                server,
                crate::client::default_resolver(),
                resolved_auth.as_ref(),
                Some(&self.workspace),
            ) => result,
        };
        let connection = match result {
            Ok(connection) => Arc::new(connection),
            Err(McpError::AuthRequired(detail)) => {
                let message = sanitize_diagnostic(&detail);
                let mut state = self.lock();
                state
                    .entries
                    .insert(name.to_string(), ServerEntry::NeedsAuth(message.clone()));
                *state
                    .completed_attempts
                    .entry(name.to_string())
                    .or_insert(0) += 1;
                return Err(McpError::AuthRequired(message));
            }
            Err(error) => {
                let message = sanitize_diagnostic(&error.to_string());
                let mut state = self.lock();
                state
                    .entries
                    .insert(name.to_string(), ServerEntry::Failed(message.clone()));
                *state
                    .completed_attempts
                    .entry(name.to_string())
                    .or_insert(0) += 1;
                return Err(crate::error::McpError::Transport(message));
            }
        };
        let mut state = self.lock();
        if *self.retired.borrow() {
            connection.invalidate();
            return Err(retired_error());
        }
        *state
            .completed_attempts
            .entry(name.to_string())
            .or_insert(0) += 1;
        if let Some(ServerEntry::Connected(cached)) = state.entries.get(name) {
            connection.invalidate();
            return Ok(cached.clone());
        }
        state
            .entries
            .insert(name.to_string(), ServerEntry::Connected(connection.clone()));
        Ok(connection)
    }

    pub async fn toolsets(&self) -> Vec<(String, Arc<McpConnection>)> {
        self.toolsets_filtered(false).await
    }

    pub async fn toolsets_filtered(
        &self,
        read_only_only: bool,
    ) -> Vec<(String, Arc<McpConnection>)> {
        let targets: Vec<(usize, String)> = self
            .servers
            .iter()
            .filter(|server| server.is_connectable() && (!read_only_only || server.read_only))
            .enumerate()
            .map(|(idx, server)| (idx, server.name.clone()))
            .collect();
        if targets.is_empty() {
            return Vec::new();
        }
        let mut set = tokio::task::JoinSet::new();
        for (idx, name) in targets {
            let registry = self.clone();
            set.spawn(async move {
                let res = registry.ensure(&name).await;
                (idx, name, res)
            });
        }
        let mut results = Vec::new();
        while let Some(joined) = set.join_next().await {
            let Ok((idx, name, res)) = joined else {
                continue;
            };
            match res {
                Ok(connection) => results.push((idx, name, connection)),
                Err(McpError::AuthRequired(detail)) => {
                    self.lock()
                        .entries
                        .insert(name, ServerEntry::NeedsAuth(detail));
                }
                Err(error) => {
                    self.lock()
                        .entries
                        .insert(name, ServerEntry::Failed(error.to_string()));
                }
            }
        }
        results.sort_by_key(|(idx, _, _)| *idx);
        results
            .into_iter()
            .map(|(_, name, conn)| (name, conn))
            .collect()
    }

    pub fn build_toolset(connection: Arc<McpConnection>, timeout_ms: u64) -> McpToolset {
        let tools = connection.tools().to_vec();
        McpToolset::new(connection, tools, timeout_ms)
    }

    pub fn reports(&self) -> Vec<ServerReport> {
        let state = self.lock();
        self.servers
            .iter()
            .map(|server| {
                let mut report = ServerReport {
                    name: server.name.clone(),
                    kind: server.kind().to_string(),
                    enabled: server.enabled,
                    status: if !server.enabled {
                        ServerStatus::Disabled
                    } else if !server.is_connectable() {
                        ServerStatus::Unsupported
                    } else {
                        ServerStatus::Configured
                    },
                    tools: Vec::new(),
                    detail: None,
                };
                match state.entries.get(&server.name) {
                    Some(ServerEntry::Connected(connection)) => {
                        crate::setup::apply_connection(&mut report, connection);
                    }
                    Some(ServerEntry::NeedsAuth(detail)) => {
                        crate::setup::mark_needs_auth(&mut report, detail);
                    }
                    Some(ServerEntry::Failed(error)) => {
                        crate::setup::mark_failed(&mut report, error);
                    }
                    None => {}
                }
                report
            })
            .collect()
    }

    pub async fn shutdown(&self) {
        self.retired.send_replace(true);
        let mut set = tokio::task::JoinSet::new();
        for connection in self.drain() {
            connection.invalidate();
            if let Ok(connection) = Arc::try_unwrap(connection) {
                set.spawn(async move {
                    let _ = connection.shutdown().await;
                });
            }
        }
        while set.join_next().await.is_some() {}
    }
}

/// Server text is untrusted and may carry escaped control sequences intended
/// for the terminal. Keep reports to bounded, single-line, printable text.
pub fn sanitize_diagnostic(raw: &str) -> String {
    const MAX_CHARS: usize = 600;
    let cleaned: String = raw
        .chars()
        .map(|ch| {
            if ch.is_control() || is_bidi_control(ch) {
                ' '
            } else {
                ch
            }
        })
        .collect();
    let mut text: String = cleaned.chars().take(MAX_CHARS).collect();
    if cleaned.chars().count() > MAX_CHARS {
        text.push('…');
    }
    text
}

/// Rendering-order overrides can make one line read as another. They are not
/// `char::is_control`, so strip them explicitly.
fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{202a}'
            | '\u{202b}'
            | '\u{202c}'
            | '\u{202d}'
            | '\u{202e}'
            | '\u{2066}'
            | '\u{2067}'
            | '\u{2068}'
            | '\u{2069}'
    )
}

fn retired_error() -> crate::error::McpError {
    crate::error::McpError::Transport(
        "the mcp configuration was reloaded; this session must reopen its servers".to_string(),
    )
}
