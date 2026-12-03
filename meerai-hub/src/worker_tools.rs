use std::sync::Arc;

use meerai_core::{
    EffectClass, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec, Toolset, async_trait,
};
use meerai_store::HubPermissionRequestKind;
use serde::Deserialize;

use crate::runner::HubRunner;

const WORKER_TOOLSET_NAME: &str = "hub_worker";
pub const TOOL_REQUEST_PERMISSION: &str = "hub-request_permission";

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
        vec![ToolDefinition {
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
        }]
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == TOOL_REQUEST_PERMISSION
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Read
    }

    fn permission_spec(&self, _fn_name: &str) -> Option<ToolPermissionSpec> {
        None
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        if fn_name != TOOL_REQUEST_PERMISSION {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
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
}
