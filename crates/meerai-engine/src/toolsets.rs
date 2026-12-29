use std::path::{Path, PathBuf};

use anyhow::Result;
use meerai_acp::{AGY, AcpStart, AcpWorkerConfig, find_preset, presets, spawn_acp_worker};
use meerai_agents::{AcpChild, AcpSpawner};
use meerai_common::definitions::{DefinitionCatalog, validate_agent_model};
use meerai_common::profile::RuntimePaths;
use meerai_core::{
    EffectClass, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec, ToolRun, Toolset,
    async_trait,
};
use meerai_policy::{ApprovalMode, Effect, PermissionRule, PolicyEngine, rules_from_yaml};
use meerai_session::{LoopState, Session};
use meerai_skills::{load_definitions_for, load_definitions_with_builtins};
use meerai_store::{HubPermissionLevel, HubToolGrant, HubToolProfile};
use meerai_tools::{CodeTools, LspToolset, RepoMapToolset, SearchAsCodeToolset, WebTools};

pub struct EngineAcpSpawner;

impl AcpSpawner for EngineAcpSpawner {
    fn spawn(&self, agent: &str, session: Session, cwd: PathBuf) -> AcpChild {
        let preset = find_preset(agent).unwrap_or(AGY);
        let (cmd_tx, event_rx) = spawn_acp_worker(AcpWorkerConfig {
            session,
            preset,
            cwd,
            start: AcpStart::New,
        });
        AcpChild { cmd_tx, event_rx }
    }

    fn supported_agents(&self) -> Vec<&'static str> {
        presets().iter().map(|preset| preset.id).collect()
    }
}

pub fn load_definitions_for_paths(paths: &RuntimePaths, project_root: &Path) -> DefinitionCatalog {
    match paths.open_store() {
        Ok(store) => load_definitions_for(&store, paths.config_dir.as_deref(), project_root),
        Err(_) => load_definitions_with_builtins(project_root),
    }
}

pub fn last_loop_state(session: &Session) -> Option<LoopState> {
    meerai_session::last_loop(&session.events())
}

pub fn build_policy(
    mode: ApprovalMode,
    permissions: Option<&serde_yaml::Value>,
    workspace: &Path,
) -> Result<PolicyEngine> {
    let mut policy = PolicyEngine::new(mode);
    if let Some(value) = permissions {
        policy = policy.with_rules(rules_from_yaml(value)?);
    }
    Ok(policy.with_workspace_root(workspace.to_path_buf()))
}

pub fn build_workspace_toolsets(
    code_tools: &CodeTools,
    repo_map: &RepoMapToolset,
    lsp: &LspToolset,
    sac: &SearchAsCodeToolset,
    read_only: bool,
) -> Vec<Box<dyn Toolset>> {
    build_workspace_toolsets_for_profile(code_tools, repo_map, lsp, sac, read_only, None)
}

pub fn build_workspace_toolsets_for_profile(
    code_tools: &CodeTools,
    repo_map: &RepoMapToolset,
    lsp: &LspToolset,
    sac: &SearchAsCodeToolset,
    read_only: bool,
    tool_profile: Option<HubToolProfile>,
) -> Vec<Box<dyn Toolset>> {
    build_workspace_toolsets_for_profile_with_network(
        code_tools,
        repo_map,
        lsp,
        sac,
        read_only,
        tool_profile,
        None,
    )
}

pub fn build_workspace_toolsets_for_profile_with_network(
    code_tools: &CodeTools,
    repo_map: &RepoMapToolset,
    lsp: &LspToolset,
    sac: &SearchAsCodeToolset,
    read_only: bool,
    tool_profile: Option<HubToolProfile>,
    network_policy_resolver: Option<meerai_tools::SharedNetworkPolicyResolver>,
) -> Vec<Box<dyn Toolset>> {
    let script_runtime = sac.runtime();
    let effective_read_only = read_only
        || matches!(
            tool_profile,
            Some(HubToolProfile::Support | HubToolProfile::Readonly)
        );
    let code = if effective_read_only {
        code_tools.clone().with_allowed_tools([
            "read_file",
            "inspect_video",
            "list_dir",
            "grep",
            "glob",
        ])
    } else if matches!(tool_profile, Some(HubToolProfile::Content)) {
        code_tools.clone().with_allowed_tools([
            "read_file",
            "inspect_video",
            "list_dir",
            "grep",
            "glob",
            "write_file",
            "edit_file",
        ])
    } else {
        code_tools.clone()
    };
    let mut toolsets: Vec<Box<dyn Toolset>> = vec![
        Box::new(code),
        Box::new(repo_map.clone()),
        Box::new(lsp.clone()),
    ];
    let allow_scripts = !read_only
        && script_runtime.is_some()
        && tool_profile.is_none_or(|p| p == HubToolProfile::Full);
    if allow_scripts {
        toolsets.push(Box::new(sac.clone()));
    }
    let allow_web = !read_only
        && !matches!(
            tool_profile,
            Some(HubToolProfile::Support | HubToolProfile::Readonly)
        );
    if allow_web {
        let mut web = WebTools::new();
        if let Some(resolver) = network_policy_resolver {
            web = web.with_network_policy_resolver(resolver);
        }
        toolsets.push(Box::new(web));
    }
    toolsets
}

pub fn parse_allowed_tools(raw: Option<&[String]>) -> Vec<String> {
    raw.unwrap_or_default()
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn tighten_only_rules(yaml: &str) -> Vec<PermissionRule> {
    let Ok(val) = serde_yaml::from_str::<serde_yaml::Value>(yaml) else {
        return Vec::new();
    };
    let Ok(rules) = rules_from_yaml(&val) else {
        return Vec::new();
    };
    rules
        .into_iter()
        .filter(|rule| rule.effect != Effect::Allow)
        .collect()
}

pub fn validate_agent_model_for_primary(
    model: Option<&str>,
) -> std::result::Result<Option<&str>, &str> {
    validate_agent_model(model)
}

pub(crate) fn matches_tool_pattern(pattern: &str, tool_name: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return tool_name.starts_with(prefix);
    }
    pattern == tool_name
}

pub struct AllowlistToolset {
    pub inner: Box<dyn Toolset>,
    pub patterns: Vec<String>,
}

impl AllowlistToolset {
    fn allowed(&self, fn_name: &str) -> bool {
        self.patterns
            .iter()
            .any(|pattern| matches_tool_pattern(pattern, fn_name))
    }
}

#[async_trait]
impl Toolset for AllowlistToolset {
    fn name(&self) -> String {
        self.inner.name()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        self.inner
            .definition()
            .into_iter()
            .filter(|def| self.allowed(&def.name))
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        self.allowed(fn_name) && self.inner.contain(fn_name)
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        self.inner.effect_of(fn_name)
    }

    fn effect_of_call(&self, fn_name: &str, args: &str) -> EffectClass {
        self.inner.effect_of_call(fn_name, args)
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        if !self.allowed(fn_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        self.inner.invoke(fn_name, args).await
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        if !self.allowed(fn_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        self.inner.invoke_structured(fn_name, args).await
    }

    async fn invoke_structured_unsandboxed(
        &self,
        fn_name: &str,
        args: &str,
    ) -> Result<ToolRun, ToolError> {
        if !self.allowed(fn_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        self.inner
            .invoke_structured_unsandboxed(fn_name, args)
            .await
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        if !self.allowed(fn_name) {
            return None;
        }
        self.inner.permission_spec(fn_name)
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        if !self.allowed(fn_name) {
            return None;
        }
        self.inner.permission_resource(fn_name, args)
    }

    fn should_spill_output(&self, fn_name: &str) -> bool {
        self.inner.should_spill_output(fn_name)
    }

    fn grant_path_root(&self, root: &Path) {
        self.inner.grant_path_root(root);
    }

    fn grant_read_path_root(&self, root: &Path) {
        self.inner.grant_read_path_root(root);
    }

    fn grant_write_path_root(&self, root: &Path) {
        self.inner.grant_write_path_root(root);
    }

    fn replace_extra_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.inner.replace_extra_path_roots(read_roots, write_roots);
    }

    fn replace_policy_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.inner
            .replace_policy_path_roots(read_roots, write_roots);
    }
}

pub struct CapabilityToolsToolset {
    pub inner: Box<dyn Toolset>,
    pub grants: Vec<HubToolGrant>,
    pub allow_hub_manager: bool,
}

impl CapabilityToolsToolset {
    fn allowed(&self, fn_name: &str) -> bool {
        if fn_name == "question-ask"
            || fn_name == "hub-request_permission"
            || fn_name == "hub-list_binaries"
            || fn_name == "hub-env_get"
            || fn_name == "hub-env_set"
            || fn_name == "subagent-run"
            || fn_name == crate::TOOL_MCP_SEARCH
            || fn_name.starts_with("mcp__")
        {
            return true;
        }
        if self.allow_hub_manager && fn_name.starts_with("hub-") {
            return true;
        }
        let mut matched: Option<HubPermissionLevel> = None;
        for grant in &self.grants {
            if matches_tool_pattern(&grant.tool, fn_name) {
                matched = Some(grant.permission);
            }
        }
        matches!(
            matched,
            Some(HubPermissionLevel::Ask | HubPermissionLevel::Allow)
        )
    }
}

#[async_trait]
impl Toolset for CapabilityToolsToolset {
    fn name(&self) -> String {
        self.inner.name()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        self.inner
            .definition()
            .into_iter()
            .filter(|def| self.allowed(&def.name))
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        self.allowed(fn_name) && self.inner.contain(fn_name)
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        self.inner.effect_of(fn_name)
    }

    fn effect_of_call(&self, fn_name: &str, args: &str) -> EffectClass {
        self.inner.effect_of_call(fn_name, args)
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        if !self.allowed(fn_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        self.inner.invoke(fn_name, args).await
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        if !self.allowed(fn_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        self.inner.invoke_structured(fn_name, args).await
    }

    async fn invoke_structured_unsandboxed(
        &self,
        fn_name: &str,
        args: &str,
    ) -> Result<ToolRun, ToolError> {
        if !self.allowed(fn_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        self.inner
            .invoke_structured_unsandboxed(fn_name, args)
            .await
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        if !self.allowed(fn_name) {
            return None;
        }
        self.inner.permission_spec(fn_name)
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        if !self.allowed(fn_name) {
            return None;
        }
        self.inner.permission_resource(fn_name, args)
    }

    fn should_spill_output(&self, fn_name: &str) -> bool {
        self.inner.should_spill_output(fn_name)
    }

    fn grant_path_root(&self, root: &Path) {
        self.inner.grant_path_root(root);
    }

    fn grant_read_path_root(&self, root: &Path) {
        self.inner.grant_read_path_root(root);
    }

    fn grant_write_path_root(&self, root: &Path) {
        self.inner.grant_write_path_root(root);
    }

    fn replace_extra_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.inner.replace_extra_path_roots(read_roots, write_roots);
    }

    fn replace_policy_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.inner
            .replace_policy_path_roots(read_roots, write_roots);
    }
}

pub struct DisabledToolsToolset {
    pub inner: Box<dyn Toolset>,
    pub disabled: Vec<String>,
}

impl DisabledToolsToolset {
    fn is_disabled(&self, fn_name: &str) -> bool {
        self.disabled
            .iter()
            .any(|pattern| matches_tool_pattern(pattern, fn_name))
    }
}

#[async_trait]
impl Toolset for DisabledToolsToolset {
    fn name(&self) -> String {
        self.inner.name()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        self.inner
            .definition()
            .into_iter()
            .filter(|def| !self.is_disabled(&def.name))
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        !self.is_disabled(fn_name) && self.inner.contain(fn_name)
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        self.inner.effect_of(fn_name)
    }

    fn effect_of_call(&self, fn_name: &str, args: &str) -> EffectClass {
        self.inner.effect_of_call(fn_name, args)
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        if self.is_disabled(fn_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        self.inner.invoke(fn_name, args).await
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        if self.is_disabled(fn_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        self.inner.invoke_structured(fn_name, args).await
    }

    async fn invoke_structured_unsandboxed(
        &self,
        fn_name: &str,
        args: &str,
    ) -> Result<ToolRun, ToolError> {
        if self.is_disabled(fn_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        self.inner
            .invoke_structured_unsandboxed(fn_name, args)
            .await
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        if self.is_disabled(fn_name) {
            return None;
        }
        self.inner.permission_spec(fn_name)
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        if self.is_disabled(fn_name) {
            return None;
        }
        self.inner.permission_resource(fn_name, args)
    }

    fn should_spill_output(&self, fn_name: &str) -> bool {
        self.inner.should_spill_output(fn_name)
    }

    fn grant_path_root(&self, root: &Path) {
        self.inner.grant_path_root(root);
    }

    fn grant_read_path_root(&self, root: &Path) {
        self.inner.grant_read_path_root(root);
    }

    fn grant_write_path_root(&self, root: &Path) {
        self.inner.grant_write_path_root(root);
    }

    fn replace_extra_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.inner.replace_extra_path_roots(read_roots, write_roots);
    }

    fn replace_policy_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.inner
            .replace_policy_path_roots(read_roots, write_roots);
    }
}
