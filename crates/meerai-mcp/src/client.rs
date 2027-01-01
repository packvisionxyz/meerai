use std::collections::BTreeMap;

use meerai_core::ToolObservation;
use meerai_core::async_trait;

use crate::auth::{HttpAuthProbe, ResolvedMcpAuth, check_http_auth_requirement};
use crate::config::{McpAuthConfig, McpServerConfig, McpTransport};
use crate::error::{McpError, McpResult};
pub use crate::protocol::{CallToolResult, ContentBlock};
use crate::stderr::StderrTail;
use crate::tool::{McpTool, screen_description};
pub use crate::transport::McpPeer;

pub const MAX_INLINE_RESULT_CHARS: usize = 64 * 1024;

pub struct McpConnection {
    name: String,
    peer: McpPeer,
    tools: Vec<McpTool>,
    warnings: Vec<String>,
    stderr: StderrTail,
}

impl McpConnection {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn peer(&self) -> &McpPeer {
        &self.peer
    }

    pub fn tools(&self) -> &[McpTool] {
        &self.tools
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn stderr_tail(&self) -> Option<String> {
        self.stderr.snapshot()
    }

    pub(crate) fn invalidate(&self) {
        self.peer.invalidate();
    }

    pub async fn shutdown(self) -> McpResult<()> {
        self.peer
            .shutdown()
            .await
            .map_err(|error| McpError::Transport(format!("shutdown {}: {error}", self.name)))
    }
}

impl std::fmt::Debug for McpConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpConnection")
            .field("name", &self.name)
            .field("tools", &self.tools.len())
            .finish()
    }
}

#[async_trait]
impl crate::toolset::ToolCaller for McpConnection {
    fn server_name(&self) -> &str {
        &self.name
    }

    async fn call(&self, tool: &McpTool, args: &str) -> Result<ToolObservation, String> {
        if self.peer.is_closed() {
            return Err("MCP connection is no longer active; reopen the session".to_string());
        }
        match call_tool(&self.peer, tool, args).await {
            Ok(obs) => Ok(obs),
            Err(McpError::AuthRequired(detail)) => {
                if crate::error::is_http_unauthorized(&detail) {
                    self.peer.invalidate();
                }
                Err(McpError::AuthRequired(detail).to_string())
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

pub type EnvResolver = std::sync::Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub fn default_resolver() -> EnvResolver {
    std::sync::Arc::new(meerai_core::expand::env_lookup)
}

/// A handshake or tool listing that never answers must not stall a turn, so
/// every connection attempt is bounded by the server's own timeout.
pub async fn connect(server: &McpServerConfig) -> McpResult<McpConnection> {
    connect_with(server, default_resolver(), None).await
}

pub async fn connect_with(
    server: &McpServerConfig,
    resolver: EnvResolver,
    base_dir: Option<&std::path::Path>,
) -> McpResult<McpConnection> {
    connect_with_auth(server, resolver, None, base_dir).await
}

pub async fn connect_with_auth(
    server: &McpServerConfig,
    resolver: EnvResolver,
    auth: Option<&ResolvedMcpAuth>,
    base_dir: Option<&std::path::Path>,
) -> McpResult<McpConnection> {
    let limit = std::time::Duration::from_millis(server.timeout_ms);
    match tokio::time::timeout(limit, start(server, resolver, auth, base_dir)).await {
        Ok(result) => result,
        Err(_) => Err(McpError::Transport(format!(
            "connect {} timed out after {}ms",
            server.name, server.timeout_ms
        ))),
    }
}

async fn start(
    server: &McpServerConfig,
    resolver: EnvResolver,
    auth: Option<&ResolvedMcpAuth>,
    base_dir: Option<&std::path::Path>,
) -> McpResult<McpConnection> {
    let mut stderr = StderrTail::default();
    let peer = match &server.transport {
        McpTransport::Stdio { .. } => {
            if let McpAuthConfig::Env { keys } = &server.auth {
                let missing: Vec<&str> = keys
                    .iter()
                    .map(String::as_str)
                    .filter(|key| {
                        let in_auth = auth
                            .and_then(|a| a.extra_env.get(*key))
                            .is_some_and(|v| !v.is_empty());
                        let in_env = resolver(key).is_some_and(|v| !v.is_empty());
                        !in_auth && !in_env
                    })
                    .collect();
                if !missing.is_empty() {
                    return Err(McpError::AuthRequired(format!(
                        "missing credentials for {}",
                        missing.join(", ")
                    )));
                }
            }
            let mut plan = spawn_plan(server, &resolver, base_dir)?;
            if let Some(auth) = auth {
                for (k, v) in &auth.extra_env {
                    plan.env.insert(k.clone(), v.clone());
                }
            }
            let (peer, tail) = McpPeer::connect_stdio(&plan).await.map_err(|error| {
                McpError::Transport(format!(
                    "connect {} over stdio: {error}{}",
                    server.name,
                    stderr.suffix()
                ))
            })?;
            stderr = tail;
            peer
        }
        McpTransport::Http { url, headers } => {
            if matches!(
                server.auth,
                McpAuthConfig::Bearer { .. } | McpAuthConfig::OAuth { .. }
            ) && auth.and_then(|a| a.bearer_header.as_ref()).is_none()
            {
                return Err(McpError::AuthRequired(format!(
                    "MCP server '{}' requires authentication",
                    server.name
                )));
            }
            let mut effective_headers = headers.clone();
            if let Some((header_name, header_value)) = auth.and_then(|a| a.bearer_header.as_ref()) {
                effective_headers.insert(header_name.clone(), header_value.clone());
            }
            let (expanded_url, header_map) = http_config(url, &effective_headers, &resolver)?;
            match McpPeer::connect_http(expanded_url, header_map).await {
                Ok(peer) => peer,
                Err(McpError::AuthRequired(detail)) => {
                    return Err(McpError::AuthRequired(format!(
                        "connect {} over http: {detail}",
                        server.name
                    )));
                }
                Err(error) => {
                    let msg = error.to_string();
                    if msg.contains("401")
                        || msg.contains("403")
                        || msg.to_ascii_lowercase().contains("unauthorized")
                    {
                        return Err(McpError::AuthRequired(format!(
                            "connect {} over http: {msg}",
                            server.name
                        )));
                    }
                    if let HttpAuthProbe::NeedsAuth { detail, .. } =
                        check_http_auth_requirement(url, headers, auth).await
                    {
                        return Err(McpError::AuthRequired(detail));
                    }
                    return Err(McpError::Transport(format!(
                        "connect {} over http: {msg}",
                        server.name
                    )));
                }
            }
        }
        McpTransport::Unsupported { kind } => {
            return Err(McpError::Transport(format!(
                "server '{}' uses unsupported transport '{kind}'",
                server.name
            )));
        }
    };

    let (tools, warnings) = list_tools(server, &peer).await?;
    Ok(McpConnection {
        name: server.name.clone(),
        peer,
        tools,
        warnings,
        stderr,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnPlan {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: Option<std::path::PathBuf>,
}

pub fn spawn_plan(
    server: &McpServerConfig,
    resolver: &EnvResolver,
    base_dir: Option<&std::path::Path>,
) -> McpResult<SpawnPlan> {
    let McpTransport::Stdio {
        command,
        args,
        env,
        cwd,
    } = &server.transport
    else {
        return Err(McpError::Config(format!(
            "server '{}' is not a stdio server",
            server.name
        )));
    };
    let lookup = |name: &str| resolver(name);
    let required = |label: &str, value: &str| -> McpResult<String> {
        let expanded = meerai_core::expand::expand_env_reference_trimmed(value, &lookup);
        expanded.ok_or_else(|| {
            McpError::Config(format!(
                "server '{}' {label} is empty after environment expansion",
                server.name
            ))
        })
    };

    let program = required("command", command)?;
    let mut resolved_args = Vec::with_capacity(args.len());
    for arg in args {
        resolved_args.push(meerai_core::expand::expand_env_reference(arg, &lookup));
    }
    let mut resolved_env = BTreeMap::new();
    for (key, value) in env {
        let name = required("environment name", key)?;
        resolved_env.insert(
            name,
            meerai_core::expand::expand_env_reference(value, &lookup),
        );
    }
    let cwd = match cwd {
        Some(raw) => {
            let expanded = required("cwd", raw)?;
            Some(resolve_cwd(&expanded, base_dir))
        }
        None => base_dir.map(std::path::Path::to_path_buf),
    };

    Ok(SpawnPlan {
        program,
        args: resolved_args,
        env: resolved_env,
        cwd,
    })
}

fn resolve_cwd(cwd: &str, base_dir: Option<&std::path::Path>) -> std::path::PathBuf {
    let path = std::path::Path::new(cwd);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    match base_dir {
        Some(base) => base.join(path),
        None => path.to_path_buf(),
    }
}

fn http_config(
    url: &str,
    headers: &BTreeMap<String, String>,
    resolver: &EnvResolver,
) -> McpResult<(String, http::HeaderMap)> {
    let lookup = |name: &str| resolver(name);
    let expanded_url = meerai_core::expand::expand_env_reference_trimmed(url, &lookup)
        .ok_or_else(|| McpError::Config("mcp url is empty after expansion".to_string()))?;
    let mut map = http::HeaderMap::new();
    for (name, value) in headers {
        let expanded = meerai_core::expand::expand_env_reference(value, &lookup);
        let key = http::HeaderName::from_bytes(name.as_bytes())
            .map_err(|error| McpError::Config(format!("invalid header name '{name}': {error}")))?;
        let value = http::HeaderValue::from_str(&expanded).map_err(|error| {
            McpError::Config(format!("invalid header value for '{name}': {error}"))
        })?;
        map.insert(key, value);
    }
    Ok((expanded_url, map))
}

async fn list_tools(
    server: &McpServerConfig,
    peer: &McpPeer,
) -> McpResult<(Vec<McpTool>, Vec<String>)> {
    let mut warnings = Vec::new();
    let listed = peer.list_all_tools().await.map_err(|error| match error {
        McpError::AuthRequired(detail) => {
            McpError::AuthRequired(format!("list tools for '{}': {detail}", server.name))
        }
        other => McpError::Protocol(format!("list tools for '{}': {other}", server.name)),
    })?;

    let mut tools = Vec::with_capacity(listed.len());
    for tool in listed {
        if let Some(filter) = &server.tools
            && !filter.allows(&tool.name)
        {
            continue;
        }
        let read_only = tool
            .annotations
            .as_ref()
            .and_then(|annotations| annotations.read_only_hint)
            .unwrap_or(false);
        tools.push(McpTool {
            server: server.name.clone(),
            description: screen_description(tool.description.as_deref().unwrap_or_default()),
            name: tool.name,
            schema: serde_json::Value::Object(tool.input_schema),
            read_only,
        });
    }

    if server.read_only && tools.iter().any(|tool| !tool.read_only) {
        warnings.push(format!(
            "server '{}' is marked read_only but declares tools without readOnlyHint; those tools stay unavailable in plan mode",
            server.name
        ));
    }

    tools.sort_by(|left, right| left.name.cmp(&right.name));
    Ok((tools, warnings))
}

pub async fn call_tool(peer: &McpPeer, tool: &McpTool, args: &str) -> McpResult<ToolObservation> {
    let arguments: serde_json::Map<String, serde_json::Value> = if args.trim().is_empty() {
        serde_json::Map::new()
    } else {
        serde_json::from_str(args)
            .map_err(|error| McpError::Protocol(format!("invalid tool arguments: {error}")))?
    };
    let result = peer
        .call_tool_raw(&tool.name, arguments)
        .await
        .map_err(|error| match error {
            McpError::AuthRequired(detail) => {
                McpError::AuthRequired(format!("call {}: {detail}", tool.runtime_name()))
            }
            other => McpError::Protocol(format!("call {}: {other}", tool.runtime_name())),
        })?;
    Ok(render_result(result))
}

pub fn render_result(result: CallToolResult) -> ToolObservation {
    let mut text = String::new();
    for block in &result.content {
        match block {
            ContentBlock::Text { text: line } => push_line(&mut text, line),
            ContentBlock::Image { mime_type } => {
                push_line(&mut text, &format!("[image: {mime_type}]"));
            }
            ContentBlock::Audio { mime_type } => {
                push_line(&mut text, &format!("[audio: {mime_type}]"));
            }
            ContentBlock::Resource { uri } => {
                push_line(&mut text, &format!("[resource: {uri}]"));
            }
            ContentBlock::ResourceLink { uri } => {
                push_line(&mut text, &format!("[resource link: {uri}]"));
            }
            ContentBlock::Unsupported => push_line(&mut text, "[unsupported content block]"),
        }
    }

    if text.is_empty()
        && let Some(structured) = &result.structured_content
    {
        text = structured.to_string();
    }

    if text.chars().count() > MAX_INLINE_RESULT_CHARS {
        let capped: String = text.chars().take(MAX_INLINE_RESULT_CHARS).collect();
        text = format!("{capped}\n... [mcp result truncated]");
    }

    if result.is_error == Some(true) {
        return ToolObservation::error(text);
    }
    ToolObservation::success(text)
}

fn push_line(text: &mut String, line: &str) {
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(line);
}
