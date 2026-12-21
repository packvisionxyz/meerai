use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use meerai_common::workspace_tools::{CustomToolEffect, CustomWorkspaceTool};
use meerai_core::redact::sensitive_env_names;
use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    Toolset,
};
use meerai_tools::world::{
    ExecutionWorld, SandboxPolicy, SharedEnvResolver, SharedNetworkPolicyResolver, WorldCommand,
    WorldExecOutcome, strict_env_allowlist,
};

const MAX_OUTPUT_CHARS: usize = 64 * 1024;

pub struct CustomWorkspaceToolset {
    workspace_root: PathBuf,
    writable_roots: Vec<PathBuf>,
    dynamic_roots: meerai_core::SharedPathRoots,
    network_policy: meerai_tools::NetworkPolicy,
    network_policy_resolver: Option<SharedNetworkPolicyResolver>,
    execution_world: Arc<dyn ExecutionWorld>,
    sensitive_env_vars: Vec<String>,
    require_sandbox: bool,
    strict_env: bool,
    env_resolver: Option<SharedEnvResolver>,
    tools: Vec<CustomWorkspaceTool>,
}

impl CustomWorkspaceToolset {
    pub fn new(
        workspace_root: PathBuf,
        writable_roots: Vec<PathBuf>,
        network_policy: meerai_tools::NetworkPolicy,
        execution_world: Arc<dyn ExecutionWorld>,
        sensitive_env_vars: Vec<String>,
        require_sandbox: bool,
        tools: Vec<CustomWorkspaceTool>,
    ) -> Self {
        let canonical_ws = std::fs::canonicalize(&workspace_root).unwrap_or(workspace_root);
        let canonical_roots = writable_roots
            .into_iter()
            .map(|root| std::fs::canonicalize(&root).unwrap_or(root))
            .collect();
        let enabled = tools.into_iter().filter(|tool| tool.enabled).collect();
        Self {
            workspace_root: canonical_ws,
            writable_roots: canonical_roots,
            dynamic_roots: meerai_core::SharedPathRoots::new(),
            network_policy,
            network_policy_resolver: None,
            execution_world,
            sensitive_env_vars,
            require_sandbox,
            strict_env: false,
            env_resolver: None,
            tools: enabled,
        }
    }

    pub fn with_strict_env(mut self, strict_env: bool) -> Self {
        self.strict_env = strict_env;
        self
    }

    pub fn with_env_resolver(mut self, resolver: SharedEnvResolver) -> Self {
        self.env_resolver = Some(resolver);
        self
    }

    pub fn with_network_policy_resolver(mut self, resolver: SharedNetworkPolicyResolver) -> Self {
        self.network_policy_resolver = Some(resolver);
        self
    }

    fn find_tool(&self, fn_name: &str) -> Option<&CustomWorkspaceTool> {
        self.tools
            .iter()
            .find(|tool| tool.runtime_name() == fn_name)
    }

    pub fn effective_writable_roots(&self) -> Vec<PathBuf> {
        self.dynamic_roots
            .effective_write(&self.writable_roots)
            .into_iter()
            .map(|root| std::fs::canonicalize(&root).unwrap_or(root))
            .collect()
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
            Some(CustomToolEffect::External) => EffectClass::External,
            _ => EffectClass::Execute,
        }
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        let _ = self.find_tool(fn_name)?;
        Some(ToolPermissionSpec {
            action: PermissionAction::Shell,
            resource_arg: None,
        })
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        self.find_tool(fn_name).map(|tool| {
            let mut parts = Vec::with_capacity(1 + tool.args.len());
            parts.push(tool.command.clone());
            for arg in &tool.args {
                if arg == "{args}" {
                    if !args.is_empty() {
                        parts.push(args.to_string());
                    }
                } else {
                    parts.push(arg.clone());
                }
            }
            parts.join(" ")
        })
    }

    fn grant_path_root(&self, root: &std::path::Path) {
        self.grant_write_path_root(root);
    }

    fn grant_write_path_root(&self, root: &std::path::Path) {
        let canonical = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        self.dynamic_roots.add_extra_write(&canonical);
    }

    fn replace_extra_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        let canonical_read: Vec<PathBuf> = read_roots
            .iter()
            .map(|root| std::fs::canonicalize(root).unwrap_or_else(|_| root.clone()))
            .collect();
        let canonical_write: Vec<PathBuf> = write_roots
            .iter()
            .map(|root| std::fs::canonicalize(root).unwrap_or_else(|_| root.clone()))
            .collect();
        self.dynamic_roots
            .replace_extra(&canonical_read, &canonical_write);
    }

    fn replace_policy_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        let canonical_read: Vec<PathBuf> = read_roots
            .iter()
            .map(|root| std::fs::canonicalize(root).unwrap_or_else(|_| root.clone()))
            .collect();
        let canonical_write: Vec<PathBuf> = write_roots
            .iter()
            .map(|root| std::fs::canonicalize(root).unwrap_or_else(|_| root.clone()))
            .collect();
        self.dynamic_roots
            .replace_policy(&canonical_read, &canonical_write);
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        let tool = self
            .find_tool(fn_name)
            .ok_or_else(|| ToolError::InvalidFunctionName(fn_name.to_string()))?;

        if self.require_sandbox && !self.execution_world.is_sandboxed() {
            return Ok(ToolOutput::Fail(
                "custom tool refused: OS sandbox is required but unavailable".to_string(),
            ));
        }

        let argv: Vec<String> = tool
            .args
            .iter()
            .map(|arg| {
                if arg == "{args}" {
                    args.to_string()
                } else {
                    arg.clone()
                }
            })
            .collect();
        let command = WorldCommand {
            program: tool.command.clone(),
            args: argv,
            cwd: self.workspace_root.clone(),
            removed_env_vars: sensitive_env_names(&self.sensitive_env_vars),
            env_allowlist: self.strict_env.then(strict_env_allowlist),
            injected_env: self
                .env_resolver
                .as_ref()
                .map(SharedEnvResolver::resolve)
                .unwrap_or_default(),
        };
        let writable_roots = self.effective_writable_roots();
        let policy = match tool.effect {
            CustomToolEffect::Read => SandboxPolicy::ReadOnly {
                workspace_root: self.workspace_root.clone(),
                network: meerai_tools::NetworkPolicy::Deny,
            },
            CustomToolEffect::Write | CustomToolEffect::Execute => SandboxPolicy::WorkspaceWrite {
                workspace_root: self.workspace_root.clone(),
                writable_roots: writable_roots.clone(),
                network: meerai_tools::NetworkPolicy::Deny,
            },
            CustomToolEffect::External => SandboxPolicy::WorkspaceWrite {
                workspace_root: self.workspace_root.clone(),
                writable_roots,
                network: self
                    .network_policy_resolver
                    .as_ref()
                    .map(SharedNetworkPolicyResolver::resolve)
                    .unwrap_or_else(|| self.network_policy.clone()),
            },
        };

        let timeout = Duration::from_millis(tool.timeout_ms.max(1_000));
        let outcome = self
            .execution_world
            .spawn_command(&command, &policy, timeout)
            .await
            .map_err(|error| {
                ToolError::Unknown(anyhow::anyhow!(
                    "spawn '{}' for {fn_name}: {error}",
                    tool.command
                ))
            })?;

        let output = match outcome {
            WorldExecOutcome::TimedOut => {
                return Ok(ToolOutput::Fail(format!(
                    "custom tool '{fn_name}' timed out after {}ms",
                    tool.timeout_ms
                )));
            }
            WorldExecOutcome::Output { output, .. } => output,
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

#[cfg(test)]
mod tests {
    use super::*;
    use meerai_tools::HostWorld;
    use tempfile::TempDir;

    fn sample_tool(effect: CustomToolEffect, args: Vec<&str>) -> CustomWorkspaceTool {
        CustomWorkspaceTool {
            id: "check".to_string(),
            description: "Run check".to_string(),
            command: "echo".to_string(),
            args: args.into_iter().map(ToOwned::to_owned).collect(),
            effect,
            timeout_ms: 5_000,
            enabled: true,
            parameters: None,
        }
    }

    #[test]
    fn custom_tools_never_downgrade_effect_or_permission_to_read() {
        let dir = TempDir::new().unwrap();
        let toolset = CustomWorkspaceToolset::new(
            dir.path().to_path_buf(),
            vec![dir.path().to_path_buf()],
            meerai_tools::NetworkPolicy::Deny,
            Arc::new(HostWorld::new()),
            Vec::new(),
            false,
            vec![sample_tool(CustomToolEffect::Read, vec!["{args}"])],
        );

        assert_eq!(toolset.effect_of("custom-check"), EffectClass::Execute);
        assert_eq!(
            toolset
                .permission_spec("custom-check")
                .map(|spec| spec.action),
            Some(PermissionAction::Shell)
        );
        assert_eq!(
            toolset.permission_resource("custom-check", "hi").as_deref(),
            Some("echo hi")
        );
    }

    #[tokio::test]
    async fn custom_tool_requires_sandbox_when_enabled_and_runs_via_world() {
        let dir = TempDir::new().unwrap();
        let refused = CustomWorkspaceToolset::new(
            dir.path().to_path_buf(),
            vec![dir.path().to_path_buf()],
            meerai_tools::NetworkPolicy::Deny,
            Arc::new(HostWorld::new()),
            Vec::new(),
            true,
            vec![sample_tool(CustomToolEffect::Read, vec!["{args}"])],
        );
        let err_out = refused.invoke("custom-check", "hello").await.unwrap();
        assert!(matches!(err_out, ToolOutput::Fail(msg) if msg.contains("OS sandbox")));

        let allowed = CustomWorkspaceToolset::new(
            dir.path().to_path_buf(),
            vec![dir.path().to_path_buf()],
            meerai_tools::NetworkPolicy::Deny,
            Arc::new(HostWorld::new()),
            Vec::new(),
            false,
            vec![sample_tool(CustomToolEffect::Read, vec!["{args}"])],
        );
        let ok_out = allowed.invoke("custom-check", "hello-world").await.unwrap();
        assert!(matches!(ok_out, ToolOutput::Text(text) if text.trim() == "hello-world"));
    }
}
