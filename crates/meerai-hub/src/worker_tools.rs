use std::sync::Arc;

use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    Toolset, async_trait,
};
use meerai_store::HubPermissionRequestKind;
use serde::Deserialize;

use crate::runner::HubRunner;

const WORKER_TOOLSET_NAME: &str = "hub_worker";
pub const TOOL_REQUEST_PERMISSION: &str = "hub-request_permission";
pub const TOOL_LIST_BINARIES: &str = "hub-list_binaries";
pub const TOOL_ENV_GET: &str = "hub-env_get";
pub const TOOL_ENV_SET: &str = "hub-env_set";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HubWorkerTool {
    RequestPermission,
    ListBinaries,
    EnvGet,
    EnvSet,
}

impl HubWorkerTool {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            TOOL_REQUEST_PERMISSION => Some(Self::RequestPermission),
            TOOL_LIST_BINARIES => Some(Self::ListBinaries),
            TOOL_ENV_GET => Some(Self::EnvGet),
            TOOL_ENV_SET => Some(Self::EnvSet),
            _ => None,
        }
    }

    fn effect(self) -> EffectClass {
        match self {
            Self::RequestPermission | Self::EnvSet => EffectClass::Write,
            Self::ListBinaries | Self::EnvGet => EffectClass::Read,
        }
    }
}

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
                description: "Request a capability from the orchestrator (network/binary installs park for operator approval)."
                    .to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "kind": {
                            "type": "string",
                            "enum": ["mcp", "working_dir", "subagent", "tool", "network", "binary"],
                            "description": "Capability category"
                        },
                        "target": {
                            "type": "string",
                            "description": "Server, directory, subagent, tool, egress host/URL, or curated binary id (bun, uv, rg, just)"
                        },
                        "level": {
                            "type": "string",
                            "enum": ["read", "read_write", "ask", "allow"],
                            "description": "read/read_write for working_dir; allow for network/binary; ask/allow otherwise"
                        },
                        "reason": {
                            "type": "string",
                            "description": "Why this task needs the permission"
                        }
                    },
                    "required": ["kind", "target", "level", "reason"],
                    "additionalProperties": false
                }),
            },
            ToolDefinition {
                r#type: "function".to_string(),
                name: TOOL_LIST_BINARIES.to_string(),
                description: "List curated standalone binaries (bun, uv, rg, just) and their availability."
                    .to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }),
            },
            ToolDefinition {
                r#type: "function".to_string(),
                name: TOOL_ENV_GET.to_string(),
                description: "Read a workspace env variable or secret; injects it as $VAR into shell and custom tools."
                    .to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "key": {
                            "type": "string",
                            "description": "Variable name matching [A-Z_][A-Z0-9_]*"
                        },
                        "reason": {
                            "type": "string",
                            "description": "Why this worker needs the variable"
                        }
                    },
                    "required": ["key"],
                    "additionalProperties": false
                }),
            },
            ToolDefinition {
                r#type: "function".to_string(),
                name: TOOL_ENV_SET.to_string(),
                description: "Ask the human to set a workspace variable or secret in the Hub vault."
                    .to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "key": {
                            "type": "string",
                            "description": "Variable name matching [A-Z_][A-Z0-9_]*"
                        },
                        "description": {
                            "type": "string",
                            "description": "What value to enter and where to obtain it"
                        },
                        "is_secret": {
                            "type": "boolean",
                            "description": "Mask in UI and redact from chat"
                        }
                    },
                    "required": ["key"],
                    "additionalProperties": false
                }),
            },
        ]
    }

    fn contain(&self, fn_name: &str) -> bool {
        HubWorkerTool::from_name(fn_name).is_some()
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        HubWorkerTool::from_name(fn_name)
            .map(HubWorkerTool::effect)
            .unwrap_or(EffectClass::Read)
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        let tool = HubWorkerTool::from_name(fn_name)?;
        let action = match tool {
            HubWorkerTool::ListBinaries | HubWorkerTool::EnvGet => PermissionAction::Read,
            HubWorkerTool::RequestPermission | HubWorkerTool::EnvSet => PermissionAction::Edit,
        };
        Some(ToolPermissionSpec {
            action,
            resource_arg: None,
        })
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        let tool = HubWorkerTool::from_name(fn_name)
            .ok_or_else(|| ToolError::InvalidFunctionName(fn_name.to_string()))?;
        match tool {
            HubWorkerTool::RequestPermission => {
                #[derive(Deserialize)]
                struct Args {
                    kind: HubPermissionRequestKind,
                    target: String,
                    level: String,
                    reason: String,
                }
                let parsed: Args = serde_json::from_str(args).map_err(ToolError::WrongArguments)?;
                if parsed.kind == HubPermissionRequestKind::Binary {
                    let worker = self
                        .runner
                        .store()
                        .hub()
                        .get_agent(&self.worker_id)
                        .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?
                        .ok_or_else(|| {
                            ToolError::Unknown(anyhow::anyhow!(
                                "agent {} not found",
                                self.worker_id
                            ))
                        })?;
                    let current = self
                        .runner
                        .resolve_workspace_binary(&worker.workspace, &parsed.target)
                        .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                    if current.source != crate::binaries::HubBinarySource::None {
                        let text = serde_json::to_string_pretty(&serde_json::json!({
                            "status": "already_available",
                            "binary": current,
                        }))
                        .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                        return Ok(ToolOutput::Text(text));
                    }
                }
                let req = self
                    .runner
                    .request_worker_permission_and_wait(
                        &self.worker_id,
                        self.session_id.as_deref(),
                        parsed.kind,
                        parsed.target,
                        parsed.level,
                        parsed.reason,
                    )
                    .await
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                let text = serde_json::to_string_pretty(&req)
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                Ok(ToolOutput::Text(text))
            }
            HubWorkerTool::ListBinaries => {
                let worker = self
                    .runner
                    .store()
                    .hub()
                    .get_agent(&self.worker_id)
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?
                    .ok_or_else(|| {
                        ToolError::Unknown(anyhow::anyhow!("agent {} not found", self.worker_id))
                    })?;
                let res = self
                    .runner
                    .list_workspace_binaries(&worker.workspace)
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                let text = serde_json::to_string_pretty(&res)
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                Ok(ToolOutput::Text(text))
            }
            HubWorkerTool::EnvGet => {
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
                let denied = outcome.status == crate::env::HubEnvGetStatus::Denied;
                let text = serde_json::to_string_pretty(&outcome)
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                if denied {
                    Ok(ToolOutput::Fail(text))
                } else {
                    Ok(ToolOutput::Text(text))
                }
            }
            HubWorkerTool::EnvSet => {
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
                let denied = outcome.status == crate::env::HubEnvSetStatus::Denied;
                let text = serde_json::to_string_pretty(&outcome)
                    .map_err(|err| ToolError::Unknown(anyhow::anyhow!(err.to_string())))?;
                if denied {
                    Ok(ToolOutput::Fail(text))
                } else {
                    Ok(ToolOutput::Text(text))
                }
            }
        }
    }
}
