use std::sync::Arc;

use meerai_store::{HubAuditActorKind, HubAuditOutcome, HubRunQuery, HubRunState};
use serde_json::{Value, json};

use crate::audit::{ACTION_MCP_DENIED, ACTION_MCP_TOOL_CALL, AuditEvent};
use crate::error::HubError;
use crate::runner::HubRunner;

pub const MCP_PROTOCOL_VERSION: &str = "2026-07-28";
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2026-07-28", "2025-11-25", "2025-06-18"];
const LEGACY_INITIALIZE_VERSION: &str = "2025-11-25";
const SERVER_NAME: &str = "meerai-hub";
const MAX_TOOL_RESULT_CHARS: usize = 32_000;
const ERR_HEADER_MISMATCH: i64 = -32020;
const ERR_UNSUPPORTED_PROTOCOL_VERSION: i64 = -32022;
const META_PROTOCOL_VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const META_SERVER_INFO_KEY: &str = "io.modelcontextprotocol/serverInfo";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HubMcpTool {
    ListWorkspaces,
    ListAgents,
    ListRuns,
    RunSummary,
    ListAudit,
    RunAgent,
}

impl HubMcpTool {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "hub_list_workspaces" => Some(Self::ListWorkspaces),
            "hub_list_agents" => Some(Self::ListAgents),
            "hub_list_runs" => Some(Self::ListRuns),
            "hub_run_summary" => Some(Self::RunSummary),
            "hub_list_audit" => Some(Self::ListAudit),
            "hub_run_agent" => Some(Self::RunAgent),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct McpHttpHeaders {
    pub protocol_version: Option<String>,
    pub method: Option<String>,
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum McpHttpResponse {
    Accepted,
    Json { status: u16, body: Value },
}

pub struct McpServer {
    runner: Arc<HubRunner>,
}

impl McpServer {
    pub fn new(runner: Arc<HubRunner>) -> Self {
        Self { runner }
    }

    pub fn enabled(&self) -> bool {
        self.runner.runtime().mcp_server_enabled
    }

    pub async fn handle(&self, body: &[u8]) -> Value {
        match self.handle_http(&McpHttpHeaders::default(), body).await {
            McpHttpResponse::Accepted => json!({}),
            McpHttpResponse::Json { body, .. } => body,
        }
    }

    pub async fn handle_http(&self, headers: &McpHttpHeaders, body: &[u8]) -> McpHttpResponse {
        let request: Value = match serde_json::from_slice(body) {
            Ok(value) => value,
            Err(err) => {
                return json_http(
                    400,
                    jsonrpc_error(Value::Null, -32700, &format!("parse error: {err}")),
                );
            }
        };
        let Some(object) = request.as_object() else {
            return json_http(
                400,
                jsonrpc_error(Value::Null, -32600, "invalid request: expected JSON object"),
            );
        };
        let id = object.get("id").cloned().unwrap_or(Value::Null);
        let is_notification = !object.contains_key("id");
        if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return json_http(
                400,
                jsonrpc_error(id, -32600, "invalid request: jsonrpc must be '2.0'"),
            );
        }
        let Some(method) = object.get("method").and_then(Value::as_str) else {
            return json_http(
                400,
                jsonrpc_error(id, -32600, "invalid request: missing method"),
            );
        };
        let params = object.get("params").cloned().unwrap_or(Value::Null);
        let meta_version = params
            .get("_meta")
            .and_then(|meta| meta.get(META_PROTOCOL_VERSION_KEY))
            .and_then(Value::as_str);
        let header_version = headers.protocol_version.as_deref();

        if let (Some(h_ver), Some(m_ver)) = (header_version, meta_version)
            && h_ver != m_ver
        {
            return json_http(
                400,
                jsonrpc_error(
                    id,
                    ERR_HEADER_MISMATCH,
                    "MCP-Protocol-Version header does not match params._meta protocolVersion",
                ),
            );
        }

        let effective_version = header_version.or(meta_version);
        if let Some(version) = effective_version
            && !SUPPORTED_PROTOCOL_VERSIONS.contains(&version)
        {
            return json_http(
                400,
                jsonrpc_error_with_data(
                    id,
                    ERR_UNSUPPORTED_PROTOCOL_VERSION,
                    &format!("unsupported protocol version: {version}"),
                    json!({
                        "requested": version,
                        "supported": SUPPORTED_PROTOCOL_VERSIONS,
                    }),
                ),
            );
        }

        if let Some(header_method) = headers.method.as_deref()
            && header_method != method
        {
            return json_http(
                400,
                jsonrpc_error(
                    id,
                    ERR_HEADER_MISMATCH,
                    "Mcp-Method header does not match JSON-RPC method",
                ),
            );
        }

        if let Some(header_name) = headers.name.as_deref() {
            let target = match method {
                "tools/call" | "prompts/get" => params.get("name").and_then(Value::as_str),
                "resources/read" => params.get("uri").and_then(Value::as_str),
                _ => None,
            };
            if let Some(actual_target) = target
                && actual_target != header_name
            {
                return json_http(
                    400,
                    jsonrpc_error(
                        id,
                        ERR_HEADER_MISMATCH,
                        "Mcp-Name header does not match request target",
                    ),
                );
            }
        }

        if is_notification {
            return McpHttpResponse::Accepted;
        }

        let is_modern = effective_version == Some(MCP_PROTOCOL_VERSION);
        let response = match method {
            "server/discover" => self.discover(id),
            "initialize" => self.initialize(id, &params),
            "ping" if is_modern => jsonrpc_error(id, -32601, "unknown method: ping"),
            "ping" => jsonrpc_result(id, json!({ "_meta": server_info_meta() })),
            "tools/list" => self.tools_list(id, is_modern),
            "tools/call" => self.tools_call(id, &params, is_modern).await,
            other => jsonrpc_error(id, -32601, &format!("unknown method: {other}")),
        };
        json_http(200, response)
    }

    fn discover(&self, id: Value) -> Value {
        jsonrpc_result(
            id,
            json!({
                "resultType": "complete",
                "supportedVersions": SUPPORTED_PROTOCOL_VERSIONS,
                "capabilities": { "tools": { "listChanged": false } },
                "ttlMs": 0,
                "cacheScope": "private",
                "_meta": server_info_meta(),
            }),
        )
    }

    fn initialize(&self, id: Value, params: &Value) -> Value {
        let negotiated = match params.get("protocolVersion").and_then(Value::as_str) {
            Some(requested) if SUPPORTED_PROTOCOL_VERSIONS.contains(&requested) => requested,
            None => MCP_PROTOCOL_VERSION,
            Some(_) => LEGACY_INITIALIZE_VERSION,
        };
        jsonrpc_result(
            id,
            json!({
                "protocolVersion": negotiated,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": server_info(),
                "_meta": server_info_meta(),
            }),
        )
    }

    fn tools_list(&self, id: Value, is_modern: bool) -> Value {
        let mut result = json!({
            "tools": tool_definitions(),
            "_meta": server_info_meta(),
        });
        if is_modern && let Some(map) = result.as_object_mut() {
            map.insert(
                "resultType".to_string(),
                Value::String("complete".to_string()),
            );
        }
        jsonrpc_result(id, result)
    }

    async fn tools_call(&self, id: Value, params: &Value, is_modern: bool) -> Value {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return jsonrpc_error(id, -32602, "invalid params: missing tool name");
        };
        let args = params.get("arguments").cloned().unwrap_or(json!({}));
        let mut result = match self.call_tool(name, &args).await {
            Ok(text) => json!({
                "content": [{ "type": "text", "text": text }],
                "isError": false,
                "_meta": server_info_meta(),
            }),
            Err(err) => {
                let message = err.to_string();
                self.runner.record_audit(
                    AuditEvent::system(ACTION_MCP_DENIED)
                        .target(crate::audit::TARGET_TOOL, name.to_string())
                        .outcome(HubAuditOutcome::Denied)
                        .detail(message.clone()),
                );
                json!({
                    "content": [{ "type": "text", "text": message }],
                    "isError": true,
                    "_meta": server_info_meta(),
                })
            }
        };
        if is_modern && let Some(map) = result.as_object_mut() {
            map.insert(
                "resultType".to_string(),
                Value::String("complete".to_string()),
            );
        }
        jsonrpc_result(id, result)
    }

    async fn call_tool(&self, name: &str, args: &Value) -> Result<String, HubError> {
        let Some(tool) = HubMcpTool::from_name(name) else {
            return Err(HubError::NotFound(format!("unknown tool: {name}")));
        };
        let result = match tool {
            HubMcpTool::ListWorkspaces => self.list_workspaces(args),
            HubMcpTool::ListAgents => self.list_agents(args),
            HubMcpTool::ListRuns => self.list_runs(args),
            HubMcpTool::RunSummary => self.run_summary(args),
            HubMcpTool::ListAudit => self.list_audit(args),
            HubMcpTool::RunAgent => self.run_agent(args).await,
        };
        if let Ok(text) = &result {
            self.runner.record_audit(
                AuditEvent::system(ACTION_MCP_TOOL_CALL)
                    .target(crate::audit::TARGET_TOOL, name.to_string())
                    .detail(format!("{} bytes", text.len())),
            );
        }
        result
    }

    fn list_workspaces(&self, args: &Value) -> Result<String, HubError> {
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .unwrap_or(100)
            .clamp(1, 500);
        let workspaces = self.runner.list_workspaces()?;
        let items: Vec<Value> = workspaces
            .iter()
            .take(limit)
            .map(|ws| {
                json!({
                    "workspace": ws.workspace,
                    "workers": ws.worker_count,
                    "running_runs": ws.running_runs,
                    "failed_runs": ws.failed_runs,
                })
            })
            .collect();
        Ok(truncate(&to_json(&items)?))
    }

    fn list_agents(&self, args: &Value) -> Result<String, HubError> {
        let workspace = args.get("workspace").and_then(Value::as_str).map(|ws| {
            crate::discovery::resolve_stored_workspace_path(std::path::Path::new(ws))
                .unwrap_or_else(|_| ws.to_string())
        });
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .unwrap_or(100)
            .clamp(1, 500);
        let agents = self
            .runner
            .store()
            .hub()
            .list_agents(workspace.as_deref())?;
        let items: Vec<Value> = agents
            .iter()
            .take(limit)
            .map(|agent| {
                json!({
                    "id": agent.id,
                    "name": agent.name,
                    "workspace": agent.workspace,
                    "role": agent.role.as_str(),
                    "state": agent.state.as_str(),
                    "approval_mode": agent.approval_mode,
                })
            })
            .collect();
        Ok(truncate(&to_json(&items)?))
    }

    fn list_runs(&self, args: &Value) -> Result<String, HubError> {
        let query = parse_run_query(args)?;
        let runs = self.runner.search_runs(query)?;
        let items: Vec<Value> = runs
            .iter()
            .map(|run| {
                json!({
                    "id": run.id,
                    "agent_id": run.agent_id,
                    "state": run.state.as_str(),
                    "origin": run.origin.as_str(),
                    "started_at_ms": run.started_at_ms,
                    "ended_at_ms": run.ended_at_ms,
                    "est_cost_usd": run.est_cost_usd,
                    "error": run.error,
                })
            })
            .collect();
        Ok(truncate(&to_json(&items)?))
    }

    fn run_summary(&self, args: &Value) -> Result<String, HubError> {
        let query = parse_run_query(args)?;
        let summary = self.runner.summarize_runs(&query)?;
        Ok(truncate(&to_json(&summary)?))
    }

    fn list_audit(&self, args: &Value) -> Result<String, HubError> {
        let mut query = meerai_store::HubAuditQuery {
            workspace: args.get("workspace").and_then(Value::as_str).map(|ws| {
                crate::discovery::resolve_stored_workspace_path(std::path::Path::new(ws))
                    .unwrap_or_else(|_| ws.to_string())
            }),
            action: args
                .get("action")
                .and_then(Value::as_str)
                .map(str::to_string),
            ..Default::default()
        };
        if let Some(raw) = args.get("actor_kind").and_then(Value::as_str) {
            query.actor_kind = Some(
                HubAuditActorKind::parse(raw)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?,
            );
        }
        if let Some(raw) = args.get("outcome").and_then(Value::as_str) {
            query.outcome = Some(
                HubAuditOutcome::parse(raw).map_err(|err| HubError::BadRequest(err.to_string()))?,
            );
        }
        query.limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok());
        let entries = self.runner.list_audit(query)?;
        Ok(truncate(&to_json(&entries)?))
    }

    async fn run_agent(&self, args: &Value) -> Result<String, HubError> {
        let agent_id = args
            .get("agent_id")
            .and_then(Value::as_str)
            .ok_or_else(|| HubError::BadRequest("agent_id is required".to_string()))?;
        let prompt = args
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| HubError::BadRequest("prompt is required".to_string()))?;
        let agent = self
            .runner
            .store()
            .hub()
            .get_agent(agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent {agent_id} not found")))?;
        let run = self
            .runner
            .run_manual_with_attachments(&agent.id, prompt.to_string(), Vec::new())
            .await?;
        Ok(truncate(&to_json(&json!({
            "run_id": run.id,
            "agent_id": run.agent_id,
            "state": run.state.as_str(),
        }))?))
    }
}

pub fn is_notification(body: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    value.get("id").is_none() && value.get("method").is_some()
}

fn parse_run_query(args: &Value) -> Result<HubRunQuery, HubError> {
    let state = match args.get("state").and_then(Value::as_str) {
        Some(raw) => {
            Some(HubRunState::parse(raw).map_err(|err| HubError::BadRequest(err.to_string()))?)
        }
        None => None,
    };
    let origin = match args.get("origin").and_then(Value::as_str) {
        Some(raw) => Some(
            meerai_store::HubRunOrigin::parse(raw)
                .map_err(|err| HubError::BadRequest(err.to_string()))?,
        ),
        None => None,
    };
    Ok(HubRunQuery {
        workspace: args
            .get("workspace")
            .and_then(Value::as_str)
            .map(str::to_string),
        agent_id: args
            .get("agent_id")
            .and_then(Value::as_str)
            .map(str::to_string),
        state,
        origin,
        since_ms: args.get("since_ms").and_then(Value::as_u64),
        until_ms: args.get("until_ms").and_then(Value::as_u64),
        include_dismissed: args
            .get("include_dismissed")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        limit: args
            .get("limit")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok()),
        offset: args
            .get("offset")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok()),
    })
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "hub_list_workspaces",
            "description": "List registered hub workspaces with agent and run counts.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500, "default": 100, "description": "Maximum workspaces to return" }
                },
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "hub_list_agents",
            "description": "List hub agents, optionally filtered by workspace.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace": { "type": "string", "description": "Optional workspace path filter" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500, "default": 100, "description": "Maximum agents to return" }
                },
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "hub_list_runs",
            "description": "Search hub runs by workspace, agent, state, origin, and time window.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace": { "type": "string", "description": "Optional workspace path filter" },
                    "agent_id": { "type": "string", "description": "Optional agent id filter" },
                    "state": { "type": "string", "enum": ["queued", "running", "parked", "done", "failed", "cancelled", "interrupted"], "description": "Run state filter" },
                    "origin": { "type": "string", "enum": ["manual", "schedule", "webhook", "chain"], "description": "Run origin filter" },
                    "since_ms": { "type": "integer", "minimum": 0, "description": "Start Unix epoch timestamp in ms" },
                    "until_ms": { "type": "integer", "minimum": 0, "description": "End Unix epoch timestamp in ms" },
                    "include_dismissed": { "type": "boolean", "default": true, "description": "Include dismissed runs" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500, "description": "Maximum runs to return" },
                    "offset": { "type": "integer", "minimum": 0, "description": "Pagination offset" }
                },
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "hub_run_summary",
            "description": "Summarize hub runs by state, origin, and agent with total cost.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace": { "type": "string", "description": "Optional workspace path filter" },
                    "agent_id": { "type": "string", "description": "Optional agent id filter" },
                    "state": { "type": "string", "enum": ["queued", "running", "parked", "done", "failed", "cancelled", "interrupted"], "description": "Run state filter" },
                    "origin": { "type": "string", "enum": ["manual", "schedule", "webhook", "chain"], "description": "Run origin filter" },
                    "since_ms": { "type": "integer", "minimum": 0, "description": "Start Unix epoch timestamp in ms" },
                    "until_ms": { "type": "integer", "minimum": 0, "description": "End Unix epoch timestamp in ms" },
                    "include_dismissed": { "type": "boolean", "default": true, "description": "Include dismissed runs" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500, "description": "Maximum runs scanned" },
                    "offset": { "type": "integer", "minimum": 0, "description": "Pagination offset" }
                },
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "hub_list_audit",
            "description": "Read the hub audit log, newest first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace": { "type": "string", "description": "Optional workspace path filter" },
                    "action": { "type": "string", "description": "Optional action name filter" },
                    "actor_kind": { "type": "string", "enum": ["operator", "orchestrator", "worker", "scheduler", "webhook", "system"], "description": "Actor kind filter" },
                    "outcome": { "type": "string", "enum": ["allowed", "denied", "failed"], "description": "Outcome filter" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Maximum audit rows to return" }
                },
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "hub_run_agent",
            "description": "Start a run for one hub agent with a prompt. Returns the run id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "agent_id": { "type": "string", "description": "Target hub agent id" },
                    "prompt": { "type": "string", "description": "Prompt text for the run" }
                },
                "required": ["agent_id", "prompt"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": false }
        }
    ])
}

fn server_info() -> Value {
    json!({ "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") })
}

fn server_info_meta() -> Value {
    json!({ META_SERVER_INFO_KEY: server_info() })
}

fn json_http(status: u16, body: Value) -> McpHttpResponse {
    McpHttpResponse::Json { status, body }
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<String, HubError> {
    serde_json::to_string_pretty(value).map_err(|err| HubError::Internal(err.into()))
}

fn jsonrpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn jsonrpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn jsonrpc_error_with_data(id: Value, code: i64, message: &str, data: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message, "data": data },
    })
}

fn truncate(text: &str) -> String {
    if text.len() <= MAX_TOOL_RESULT_CHARS {
        return text.to_string();
    }
    let mut cut = MAX_TOOL_RESULT_CHARS;
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}\n… truncated", &text[..cut])
}
