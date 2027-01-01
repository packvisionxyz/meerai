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

    fn permission_resources(&self, fn_name: &str, args: &str) -> Vec<String> {
        if !self.allowed(fn_name) {
            return Vec::new();
        }
        self.inner.permission_resources(fn_name, args)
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

    fn permission_resources(&self, fn_name: &str, args: &str) -> Vec<String> {
        if !self.allowed(fn_name) {
            return Vec::new();
        }
        self.inner.permission_resources(fn_name, args)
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

    fn permission_resources(&self, fn_name: &str, args: &str) -> Vec<String> {
        if self.is_disabled(fn_name) {
            return Vec::new();
        }
        self.inner.permission_resources(fn_name, args)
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudioMcpScriptAccess {
    Untrusted,
    NotAllowlisted,
    Allowed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioMcpScriptTarget {
    pub server_name: String,
    pub entry_path: String,
    pub dir_prefix: Option<String>,
    pub access: StudioMcpScriptAccess,
}

fn normalize_mcp_rel_path(raw: &str, project_root: &Path) -> String {
    let mut normalized = raw.trim().replace('\\', "/");
    let root_norm = project_root
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    if !root_norm.is_empty()
        && let Some(rest) = normalized.strip_prefix(&root_norm)
    {
        normalized = rest.trim_start_matches('/').to_string();
    }
    while let Some(rest) = normalized.strip_prefix("./") {
        normalized = rest.to_string();
    }
    normalized.trim_end_matches('/').to_string()
}

fn looks_like_mcp_script_arg(arg: &str) -> bool {
    let trimmed = arg.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
    {
        return false;
    }
    let has_script_ext = [
        ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts", ".py", ".sh", ".rb", ".go",
        ".rs",
    ]
    .iter()
    .any(|ext| trimmed.ends_with(ext));
    if trimmed.starts_with('@') && !has_script_ext {
        return false;
    }
    has_script_ext || trimmed.contains('/') || trimmed.contains('\\')
}

fn mcp_dir_prefix(entry_path: &str) -> Option<String> {
    let (parent, _) = entry_path.rsplit_once('/')?;
    let parent = parent.trim_matches('/');
    if parent.is_empty() {
        return None;
    }
    let has_mcp = parent.to_ascii_lowercase().contains("mcp");
    let depth = parent.split('/').filter(|s| !s.is_empty()).count();
    (has_mcp || depth >= 2).then(|| parent.to_string())
}

pub(crate) fn extract_mcp_script_targets(
    project_root: &Path,
    server: &meerai_mcp::McpServerConfig,
    access: StudioMcpScriptAccess,
) -> Vec<StudioMcpScriptTarget> {
    let meerai_mcp::McpTransport::Stdio { args, cwd, .. } = &server.transport else {
        return Vec::new();
    };
    let cwd_prefix = cwd
        .as_deref()
        .map(|raw| normalize_mcp_rel_path(raw, project_root))
        .filter(|s| !s.is_empty() && s != ".");
    let mut out = Vec::new();
    for arg in args {
        if !looks_like_mcp_script_arg(arg) {
            continue;
        }
        let raw_entry = match &cwd_prefix {
            Some(prefix) if !arg.starts_with('/') => format!("{prefix}/{}", arg.trim()),
            _ => arg.trim().to_string(),
        };
        let entry_path = normalize_mcp_rel_path(&raw_entry, project_root);
        if entry_path.is_empty() {
            continue;
        }
        let dir_prefix = mcp_dir_prefix(&entry_path);
        out.push(StudioMcpScriptTarget {
            server_name: server.name.clone(),
            entry_path,
            dir_prefix,
            access,
        });
    }
    out
}

fn split_shell_segments(command: &str) -> Vec<&str> {
    let mut segments = Vec::new();
    let bytes = command.as_bytes();
    let mut start = 0;
    let mut i = 0;
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if b == b'\\' && quote != Some(b'\'') {
            escaped = true;
            i += 1;
            continue;
        }
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' => {
                quote = Some(b);
                i += 1;
            }
            b';' | b'\n' => {
                segments.push(&command[start..i]);
                i += 1;
                start = i;
            }
            b'&' if bytes.get(i + 1) == Some(&b'&') => {
                segments.push(&command[start..i]);
                i += 2;
                start = i;
            }
            b'|' => {
                segments.push(&command[start..i]);
                i += if bytes.get(i + 1) == Some(&b'|') {
                    2
                } else {
                    1
                };
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < command.len() {
        segments.push(&command[start..]);
    }
    segments
}

fn is_env_assignment(token: &str) -> bool {
    let Some((name, _)) = token.split_once('=') else {
        return false;
    };
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_allowed_mcp_dev_segment(tokens: &[&str]) -> bool {
    let cmd = tokens.first().copied().unwrap_or("");
    let cmd_base = cmd.rsplit('/').next().unwrap_or(cmd);
    let sub = tokens.get(1).copied().unwrap_or("");
    match cmd_base {
        "bun" | "npm" | "pnpm" | "yarn" => sub == "test",
        "vitest" | "pytest" | "tsc" | "eslint" | "biome" | "prettier" => true,
        "bunx" | "npx" => matches!(
            sub,
            "vitest" | "tsc" | "pytest" | "eslint" | "biome" | "prettier"
        ),
        "python" | "python3" => tokens.get(1) == Some(&"-m") && tokens.get(2) == Some(&"pytest"),
        "uv" => sub == "run" && tokens.get(2) == Some(&"pytest"),
        "cargo" => sub == "test",
        "git" => matches!(
            sub,
            "status" | "diff" | "log" | "show" | "blame" | "grep" | "add" | "commit" | "restore"
        ),
        "find" => !tokens.iter().any(|t| matches!(*t, "-exec" | "-execdir")),
        "cat" | "sed" | "head" | "tail" | "less" | "more" | "nl" | "bat" | "ls" | "stat" | "wc"
        | "file" | "grep" | "egrep" | "fgrep" | "rg" | "ag" | "fd" | "diff" | "cmp" | "jq"
        | "dirname" | "basename" | "realpath" | "readlink" | "cp" | "mv" | "mkdir" | "touch"
        | "tee" => true,
        _ => false,
    }
}

fn contains_path_boundary(haystack: &str, needle: &str) -> bool {
    let mut search = haystack;
    while let Some(pos) = search.find(needle) {
        let before = pos
            .checked_sub(1)
            .and_then(|idx| search.as_bytes().get(idx).copied());
        let after = search.as_bytes().get(pos + needle.len()).copied();
        let before_ok = matches!(
            before,
            None | Some(b' ' | b'\t' | b'/' | b'\'' | b'"' | b'=' | b'(' | b':')
        );
        let after_ok = matches!(
            after,
            None | Some(b' ' | b'\t' | b'/' | b'\'' | b'"' | b')' | b';' | b',' | b':')
        );
        if before_ok && after_ok {
            return true;
        }
        search = &search[pos + needle.len()..];
    }
    false
}

fn match_blocked_mcp_script<'a>(
    command: &str,
    targets: &'a [StudioMcpScriptTarget],
) -> Option<&'a StudioMcpScriptTarget> {
    for raw_segment in split_shell_segments(command) {
        let segment = raw_segment.trim();
        if segment.is_empty() {
            continue;
        }
        let mut tokens: Vec<&str> = segment.split_whitespace().collect();
        while tokens.first().is_some_and(|tok| is_env_assignment(tok)) {
            tokens.remove(0);
        }
        if tokens.is_empty() || is_allowed_mcp_dev_segment(&tokens) {
            continue;
        }
        let normalized_seg = segment.replace('\\', "/");
        for target in targets {
            if contains_path_boundary(&normalized_seg, &target.entry_path) {
                return Some(target);
            }
            if let Some(dir) = &target.dir_prefix
                && contains_path_boundary(&normalized_seg, dir)
            {
                return Some(target);
            }
        }
    }
    None
}

fn blocked_mcp_script_message(target: &StudioMcpScriptTarget) -> String {
    match target.access {
        StudioMcpScriptAccess::Untrusted => format!(
            "Blocked: cannot execute MCP script '{}' (`{}`). View/edit/test allowed. Server is untrusted; call `studio_request_permission(kind: \"mcp\", target: \"{}\")`.",
            target.entry_path, target.server_name, target.server_name
        ),
        StudioMcpScriptAccess::NotAllowlisted => format!(
            "Blocked: cannot execute MCP script '{}' (`{}`). View/edit/test allowed. Server is not allowlisted; call `studio_request_permission(kind: \"mcp\", target: \"{}\")`, then `mcp_search`.",
            target.entry_path, target.server_name, target.server_name
        ),
        StudioMcpScriptAccess::Allowed => format!(
            "Blocked: cannot execute MCP script '{}' (`{}`). View/edit/test allowed. Call `mcp_search` to use `{}` tools.",
            target.entry_path, target.server_name, target.server_name
        ),
    }
}

pub struct StudioMcpShellGuardToolset {
    pub inner: Box<dyn Toolset>,
    pub targets: Vec<StudioMcpScriptTarget>,
}

impl StudioMcpShellGuardToolset {
    fn check_shell(&self, fn_name: &str, args: &str) -> Option<String> {
        if fn_name != "code-shell" || self.targets.is_empty() {
            return None;
        }
        let parsed: serde_json::Value = serde_json::from_str(args).ok()?;
        let command = parsed.get("command").and_then(serde_json::Value::as_str)?;
        let target = match_blocked_mcp_script(command, &self.targets)?;
        Some(blocked_mcp_script_message(target))
    }
}

#[async_trait]
impl Toolset for StudioMcpShellGuardToolset {
    fn name(&self) -> String {
        self.inner.name()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        self.inner.definition()
    }

    fn contain(&self, fn_name: &str) -> bool {
        self.inner.contain(fn_name)
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        self.inner.effect_of(fn_name)
    }

    fn effect_of_call(&self, fn_name: &str, args: &str) -> EffectClass {
        self.inner.effect_of_call(fn_name, args)
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        if let Some(msg) = self.check_shell(fn_name, args) {
            return Ok(ToolOutput::Fail(msg));
        }
        self.inner.invoke(fn_name, args).await
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        if let Some(msg) = self.check_shell(fn_name, args) {
            return Ok(ToolRun::from_output(ToolOutput::Fail(msg)));
        }
        self.inner.invoke_structured(fn_name, args).await
    }

    async fn invoke_structured_unsandboxed(
        &self,
        fn_name: &str,
        args: &str,
    ) -> Result<ToolRun, ToolError> {
        if let Some(msg) = self.check_shell(fn_name, args) {
            return Ok(ToolRun::from_output(ToolOutput::Fail(msg)));
        }
        self.inner
            .invoke_structured_unsandboxed(fn_name, args)
            .await
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        self.inner.permission_spec(fn_name)
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        self.inner.permission_resource(fn_name, args)
    }

    fn permission_resources(&self, fn_name: &str, args: &str) -> Vec<String> {
        self.inner.permission_resources(fn_name, args)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_mcp_shell_guard_blocks_bypass_and_allows_tests() {
        let targets = vec![
            StudioMcpScriptTarget {
                server_name: "defence-assets".to_string(),
                entry_path: "tools/mcp/assets/server.ts".to_string(),
                dir_prefix: Some("tools/mcp/assets".to_string()),
                access: StudioMcpScriptAccess::Untrusted,
            },
            StudioMcpScriptTarget {
                server_name: "defence-rules".to_string(),
                entry_path: "tools/mcp/rules/server.ts".to_string(),
                dir_prefix: Some("tools/mcp/rules".to_string()),
                access: StudioMcpScriptAccess::NotAllowlisted,
            },
            StudioMcpScriptTarget {
                server_name: "defence-studio".to_string(),
                entry_path: "tools/mcp/studio/server.ts".to_string(),
                dir_prefix: Some("tools/mcp/studio".to_string()),
                access: StudioMcpScriptAccess::Allowed,
            },
        ];

        let untrusted = match_blocked_mcp_script(
            "cd /work/DefenceInDepth && bun tools/mcp/assets/server.ts",
            &targets,
        )
        .unwrap();
        assert!(blocked_mcp_script_message(untrusted).contains("untrusted"));
        assert!(blocked_mcp_script_message(untrusted).contains("studio_request_permission"));

        let not_allowed =
            match_blocked_mcp_script("bun run tools/mcp/rules/server.ts", &targets).unwrap();
        assert!(blocked_mcp_script_message(not_allowed).contains("not allowlisted"));

        let allowed =
            match_blocked_mcp_script("node ./tools/mcp/studio/server.ts", &targets).unwrap();
        assert!(blocked_mcp_script_message(allowed).contains("mcp_search"));

        assert!(
            match_blocked_mcp_script("bun -e \"import './tools/mcp/assets/atlas.ts'\"", &targets)
                .is_some()
        );
        assert!(
            match_blocked_mcp_script(
                "bun test tools/mcp/assets && bun tools/mcp/assets/server.ts",
                &targets
            )
            .is_some()
        );

        assert!(
            match_blocked_mcp_script(
                "cd /work/DefenceInDepth && sed -n 1,80p tools/mcp/assets/atlas.ts",
                &targets
            )
            .is_none()
        );
        assert!(match_blocked_mcp_script("cat ./tools/mcp/studio/server.ts", &targets).is_none());
        assert!(match_blocked_mcp_script("rg foo tools/mcp/assets", &targets).is_none());
        assert!(match_blocked_mcp_script("bun test tools/mcp/assets", &targets).is_none());
        assert!(match_blocked_mcp_script("git diff tools/mcp/assets", &targets).is_none());
        assert!(match_blocked_mcp_script("bun tools/mcp/assets2/foo.ts", &targets).is_none());
    }
}
