use std::sync::Arc;

use meerai_core::{
    EffectClass, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec, Toolset, async_trait,
};
use meerai_store::HubPermissionRequestKind;
use serde::Deserialize;

use crate::runner::HubRunner;

const WORKER_TOOLSET_NAME: &str = "hub_worker";
pub const TOOL_REQUEST_PERMISSION: &str = "hub-request_permission";
pub const TOOL_ENV_GET: &str = "hub-env_get";
pub const TOOL_ENV_SET: &str = "hub-env_set";

pub struct HubWorkerToolset {
    runner: Arc<HubRunner>,
    worker_id: String,
    session_id: Option<String>,
}

impl HubWorkerToolset {
    pub fn new(runner: Arc<HubRunner>, worker_id: String, session_id: Option<String>) -> Self {
        Self {
            runner,
            worker_id,
            session_id,
        }
    }
}

#[async_trait]
impl Toolset for HubWorkerToolset {
    fn name(&self) -> String {
        WORKER_TOOLSET_NAME.to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![
            ToolDefinition {
                r#type: "function".to_string(),
                name: TOOL_REQUEST_PERMISSION.to_string(),
                description: "Request additional permission (MCP server, working directory, subagent type, or tool) from the workspace orchestrator. The orchestrator may grant it within its own permission ceiling or escalate it to the human operator.".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "kind": {
                            "type": "string",
                            "enum": ["mcp", "working_dir", "subagent", "tool"],
                            "description": "Capability category being requested."
                        },
                        "target": {
                            "type": "string",
                            "description": "Server name, directory path, subagent type (e.g. explore, plan, build, review), or tool name/glob."
                        },
                        "level": {
                            "type": "string",
                            "description": "Requested access level: 'read' or 'read_write' for working_dir; 'ask' or 'allow' for mcp, subagent, or tool."
                        },
                        "reason": {
                            "type": "string",
                            "description": "Concise explanation of why this task requires the permission."
                        }
                    },
                    "required": ["kind", "target", "level", "reason"]
                }),
            },
            ToolDefinition {
                r#type: "function".to_string(),
                name: TOOL_ENV_GET.to_string(),
                description: "Access a workspace environment variable or secret for this worker. If already granted, returns non-secret values (like IDs) directly and injects secret or non-secret values as $VAR into code-shell and custom tools. If missing or ungranted, pauses and prompts the human operator for the value and/or awaits orchestrator approval, then resumes automatically.".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "key": {
                            "type": "string",
                            "description": "Environment variable name matching [A-Z_][A-Z0-9_]* (e.g. META_SYSTEM_USER_TOKEN, META_PAGE_ID, GEMINI_API_KEY)."
                        },
                        "reason": {
                            "type": "string",
                            "description": "Concise explanation of why this worker needs access to this variable."
                        }
                    },
                    "required": ["key"]
                }),
            },
            ToolDefinition {
                r#type: "function".to_string(),
                name: TOOL_ENV_SET.to_string(),
                description: "Prompt the human user to provide or update a workspace environment variable or secret in the Hub vault (automatically granted to this worker once saved). Pauses until the user submits or cancels.".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "key": {
                            "type": "string",
                            "description": "Environment variable name matching [A-Z_][A-Z0-9_]*."
                        },
                        "description": {
                            "type": "string",
                            "description": "Clear user-facing explanation of what value/token/ID to enter and where to obtain it."
                        },
                        "is_secret": {
                            "type": "boolean",
                            "description": "Whether the value is sensitive (masked in UI and redacted from chat output, injected as $VAR in shell). Defaults from key name."
                        }
                    },
                    "required": ["key"]
                }),
            },
        ]
    }

    fn contain(&self, fn_name: &str) -> bool {
        matches!(
            fn_name,
            TOOL_REQUEST_PERMISSION | TOOL_ENV_GET | TOOL_ENV_SET
        )
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        match fn_name {
            TOOL_ENV_SET => EffectClass::Write,
            _ => EffectClass::Read,
        }
    }

    fn permission_spec(&self, _fn_name: &str) -> Option<ToolPermissionSpec> {
        None
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        match fn_name {
            TOOL_REQUEST_PERMISSION => {
                #[derive(Deserialize)]
                struct Args {
                    kind: HubPermissionRequestKind,
                    target: String,
                    level: String,
                    reason: String,
                }
                let parsed: Args = serde_json::from_str(args).map_err(ToolError::WrongArguments)?;
                let req = self
                    .runner
                    .request_worker_permission(
                        &self.worker_id,
                        self.session_id.as_deref(),
                        parsed.kind,
                        parsed.target,
                        parsed.level,
                        parsed.reason,
                    )
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                let text = serde_json::to_string_pretty(&req)
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                Ok(ToolOutput::Text(text))
            }
            TOOL_ENV_GET => {
                #[derive(Deserialize)]
                struct Args {
                    key: String,
                    #[serde(default)]
                    reason: Option<String>,
                }
                let parsed: Args = serde_json::from_str(args).map_err(ToolError::WrongArguments)?;
                let outcome = self
                    .runner
                    .request_or_get_env_for_worker(
                        &self.worker_id,
                        self.session_id.as_deref(),
                        parsed.key,
                        parsed.reason.unwrap_or_default(),
                    )
                    .await
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                let denied = outcome.status == "denied";
                let text = serde_json::to_string_pretty(&outcome)
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                if denied {
                    Ok(ToolOutput::Fail(text))
                } else {
                    Ok(ToolOutput::Text(text))
                }
            }
            TOOL_ENV_SET => {
                #[derive(Deserialize)]
                struct Args {
                    key: String,
                    #[serde(default)]
                    description: Option<String>,
                    #[serde(default)]
                    is_secret: Option<bool>,
                }
                let parsed: Args = serde_json::from_str(args).map_err(ToolError::WrongArguments)?;
                let outcome = self
                    .runner
                    .request_env_set_from_agent(
                        &self.worker_id,
                        self.session_id.as_deref(),
                        parsed.key,
                        parsed.description.unwrap_or_default(),
                        parsed.is_secret,
                        Some(self.worker_id.clone()),
                    )
                    .await
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                let denied = outcome.status == "denied";
                let text = serde_json::to_string_pretty(&outcome)
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                if denied {
                    Ok(ToolOutput::Fail(text))
                } else {
                    Ok(ToolOutput::Text(text))
                }
            }
            other => Err(ToolError::InvalidFunctionName(other.to_string())),
        }
    }
}
