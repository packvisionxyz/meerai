use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use meerai_common::workspace_tools::{CustomToolEffect, CustomWorkspaceTool};
use meerai_core::redact::sensitive_env_names;
use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    Toolset,
};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const MAX_OUTPUT_CHARS: usize = 64 * 1024;

pub struct CustomWorkspaceToolset {
    workspace_root: PathBuf,
    tools: Vec<CustomWorkspaceTool>,
}

impl CustomWorkspaceToolset {
    pub fn new(workspace_root: PathBuf, tools: Vec<CustomWorkspaceTool>) -> Self {
        let enabled = tools.into_iter().filter(|tool| tool.enabled).collect();
        Self {
            workspace_root,
            tools: enabled,
        }
    }

    fn find_tool(&self, fn_name: &str) -> Option<&CustomWorkspaceTool> {
        self.tools
            .iter()
            .find(|tool| tool.runtime_name() == fn_name)
    }
}

#[async_trait]
impl Toolset for CustomWorkspaceToolset {
    fn name(&self) -> String {
        "custom".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        self.tools
            .iter()
            .map(|tool| ToolDefinition {
                r#type: "function".to_string(),
                name: tool.runtime_name(),
                description: tool.description.clone(),
                parameters: tool.parameters.clone().unwrap_or_else(|| {
                    serde_json::json!({
                        "type": "object",
                        "additionalProperties": true
                    })
                }),
            })
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        self.find_tool(fn_name).is_some()
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        match self.find_tool(fn_name).map(|t| t.effect) {
            Some(CustomToolEffect::Read) => EffectClass::Read,
            Some(CustomToolEffect::Write) => EffectClass::Write,
            Some(CustomToolEffect::External) => EffectClass::External,
            Some(CustomToolEffect::Execute) | None => EffectClass::Execute,
        }
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        let tool = self.find_tool(fn_name)?;
        let action = match tool.effect {
            CustomToolEffect::Read => PermissionAction::Read,
            CustomToolEffect::Write => PermissionAction::Edit,
            CustomToolEffect::Execute => PermissionAction::Shell,
            CustomToolEffect::External => PermissionAction::WebFetch,
        };
        Some(ToolPermissionSpec {
            action,
            resource_arg: None,
        })
    }

    fn permission_resource(&self, fn_name: &str, _args: &str) -> Option<String> {
        self.find_tool(fn_name).map(|tool| tool.command.clone())
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        let tool = self
            .find_tool(fn_name)
            .ok_or_else(|| ToolError::InvalidFunctionName(fn_name.to_string()))?;

        let mut cmd = Command::new(&tool.command);
        cmd.args(&tool.args)
            .current_dir(&self.workspace_root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        for var in sensitive_env_names(&[]) {
            cmd.env_remove(var);
        }
        cmd.env("MEERAI_TOOL_ARGS", args);

        let mut child = cmd.spawn().map_err(|error| {
            ToolError::Unknown(anyhow::anyhow!(
                "spawn '{}' for {fn_name}: {error}",
                tool.command
            ))
        })?;

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(args.as_bytes()).await;
            let _ = stdin.shutdown().await;
        }

        let timeout = Duration::from_millis(tool.timeout_ms.max(1_000));
        let output = match tokio::time::timeout(timeout, child.wait_with_output()).await {
            Ok(Ok(output)) => output,
            Ok(Err(error)) => {
                return Err(ToolError::Unknown(anyhow::anyhow!(
                    "run '{fn_name}': {error}"
                )));
            }
            Err(_) => {
                return Ok(ToolOutput::Fail(format!(
                    "custom tool '{fn_name}' timed out after {}ms",
                    tool.timeout_ms
                )));
            }
        };

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut combined = String::new();
        if !stdout.is_empty() {
            combined.push_str(&stdout);
        }
        if !stderr.is_empty() {
            if !combined.is_empty() && !combined.ends_with('\n') {
                combined.push('\n');
            }
            combined.push_str(&stderr);
        }
        if combined.chars().count() > MAX_OUTPUT_CHARS {
            let capped: String = combined.chars().take(MAX_OUTPUT_CHARS).collect();
            combined = format!("{capped}\n... [output truncated]");
        }
        if output.status.success() {
            Ok(ToolOutput::Text(combined))
        } else {
            let code = output
                .status
                .code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "signal".to_string());
            if combined.trim().is_empty() {
                Ok(ToolOutput::Fail(format!(
                    "custom tool '{fn_name}' exited with status {code}"
                )))
            } else {
                Ok(ToolOutput::Fail(format!("exit {code}:\n{combined}")))
            }
        }
    }
}
