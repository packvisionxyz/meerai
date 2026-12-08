use std::sync::Arc;

use meerai_store::{HubAuditActorKind, HubAuditOutcome, HubRunQuery, HubRunState};
use serde_json::{Value, json};

use crate::audit::{
    ACTION_MCP_DENIED, ACTION_MCP_TOOL_CALL, ACTION_RUN_START, AuditEvent, TARGET_AGENT, TARGET_RUN,
};
use crate::error::HubError;
use crate::runner::HubRunner;

pub const MCP_PROTOCOL_VERSION: &str = "2025-06-18";
const SERVER_NAME: &str = "meerai-hub";
const MAX_TOOL_RESULT_CHARS: usize = 32_000;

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
        let request: Value = match serde_json::from_slice(body) {
            Ok(value) => value,
            Err(err) => {
                return jsonrpc_error(Value::Null, -32700, &format!("parse error: {err}"));
            }
        };
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let Some(method) = request.get("method").and_then(Value::as_str) else {
            return jsonrpc_error(id, -32600, "invalid request: missing method");
        };
        let params = request.get("params").cloned().unwrap_or(Value::Null);

        match method {
            "initialize" => self.initialize(id),
            "notifications/initialized" => json!({}),
            "ping" => jsonrpc_result(id, json!({})),
            "tools/list" => self.tools_list(id),
            "tools/call" => self.tools_call(id, &params).await,
            other => jsonrpc_error(id, -32601, &format!("unknown method: {other}")),
        }
    }

    fn initialize(&self, id: Value) -> Value {
        jsonrpc_result(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
            }),
        )
    }

    fn tools_list(&self, id: Value) -> Value {
        jsonrpc_result(id, json!({ "tools": tool_definitions() }))
    }

    async fn tools_call(&self, id: Value, params: &Value) -> Value {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return jsonrpc_error(id, -32602, "invalid params: missing tool name");
        };
        let args = params.get("arguments").cloned().unwrap_or(json!({}));
        match self.call_tool(name, &args).await {
            Ok(text) => jsonrpc_result(
                id,
                json!({ "content": [{ "type": "text", "text": text }], "isError": false }),
            ),
            Err(err) => {
                let message = err.to_string();
                self.runner.record_audit(
                    AuditEvent::system(ACTION_MCP_DENIED)
                        .target(crate::audit::TARGET_TOOL, name.to_string())
                        .outcome(HubAuditOutcome::Denied)
                        .detail(message.clone()),
                );
                jsonrpc_result(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": message }],
                        "isError": true,
                    }),
                )
            }
        }
    }

    async fn call_tool(&self, name: &str, args: &Value) -> Result<String, HubError> {
        let result = match name {
            "hub_list_workspaces" => self.list_workspaces(),
            "hub_list_agents" => self.list_agents(args),
            "hub_list_runs" => self.list_runs(args),
            "hub_run_summary" => self.run_summary(args),
            "hub_list_audit" => self.list_audit(args),
            "hub_run_agent" => self.run_agent(args).await,
            other => Err(HubError::NotFound(format!("unknown tool: {other}"))),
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

    fn list_workspaces(&self) -> Result<String, HubError> {
        let workspaces = self.runner.list_workspaces()?;
        let items: Vec<Value> = workspaces
            .iter()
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
        let workspace = args.get("workspace").and_then(Value::as_str);
        let agents = self.runner.store().hub().list_agents(workspace)?;
        let items: Vec<Value> = agents
            .iter()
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
            workspace: args
                .get("workspace")
                .and_then(Value::as_str)
                .map(str::to_string),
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
        self.runner.record_audit(
            AuditEvent::system(ACTION_RUN_START)
                .workspace(agent.workspace.clone())
                .target(TARGET_AGENT, agent.id.clone())
                .target(TARGET_RUN, run.id.clone())
                .detail("via mcp"),
        );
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
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "hub_list_agents",
            "description": "List hub agents, optionally filtered by workspace.",
            "inputSchema": {
                "type": "object",
                "properties": { "workspace": { "type": "string" } },
                "additionalProperties": false
            }
        },
        {
            "name": "hub_list_runs",
            "description": "Search hub runs by workspace, agent, state, origin, and time window.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "state": { "type": "string" },
                    "origin": { "type": "string" },
                    "since_ms": { "type": "integer" },
                    "until_ms": { "type": "integer" },
                    "include_dismissed": { "type": "boolean" },
                    "limit": { "type": "integer" },
                    "offset": { "type": "integer" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "hub_run_summary",
            "description": "Summarize hub runs by state, origin, and agent with total cost.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "since_ms": { "type": "integer" },
                    "until_ms": { "type": "integer" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "hub_list_audit",
            "description": "Read the hub audit log, newest first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace": { "type": "string" },
                    "action": { "type": "string" },
                    "actor_kind": { "type": "string" },
                    "outcome": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "hub_run_agent",
            "description": "Start a run for one hub agent with a prompt. Returns the run id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "agent_id": { "type": "string" },
                    "prompt": { "type": "string" }
                },
                "required": ["agent_id", "prompt"],
                "additionalProperties": false
            }
        }
    ])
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
