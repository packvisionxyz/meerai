use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use meerai_core::network::{
    NetworkAccessMode, host_target_to_allowlist_pattern, network_allowlist_covers_target,
    normalize_network_host_target, validate_network_allowlist,
};
use meerai_store::{
    HubAgent, HubAgentCapabilities, HubDirAccess, HubDirGrant, HubDirPermission, HubEnvGrant,
    HubMcpGrant, HubNetworkPolicy, HubPermissionLevel, HubPermissionRequestKind, HubSubagentGrant,
    HubToolGrant, HubToolProfile, HubWorkspaceDir,
};

use crate::profile::ToolProfileSpec;

const READ_ONLY_SUBAGENT_TYPES: &[&str] = &["explore", "plan", "research", "review"];

const READ_TOOLS: &[&str] = &[
    "code-read_file",
    "code-list_dir",
    "code-grep",
    "code-glob",
    "retrieval-repo_map",
    "lsp-*",
    "skill-load",
    "memory-search",
    "memory-get",
    "memory-save",
    "memory-delete",
    "history-search",
    "history-get",
];

#[derive(Clone, Debug)]
pub struct OrchestratorCeiling {
    pub workspace: String,
    pub tool_profile: HubToolProfile,
    pub approval_mode: String,
    pub dirs: Vec<HubDirGrant>,
    pub capabilities: Option<HubAgentCapabilities>,
    pub workspace_network: Option<HubNetworkPolicy>,
}

impl OrchestratorCeiling {
    pub fn from_agent(orch: &HubAgent, workspace_dirs: &[HubWorkspaceDir]) -> Self {
        let orch_ro = orch.tool_profile == HubToolProfile::Readonly
            || orch.approval_mode.eq_ignore_ascii_case("plan");
        let max_dir = if orch_ro {
            HubDirAccess::Read
        } else {
            HubDirAccess::ReadWrite
        };

        let mut dirs = Vec::new();
        dirs.push(HubDirGrant {
            path: normalize_dir_path(&orch.workspace),
            permission: max_dir,
        });
        for dir in workspace_dirs {
            let norm = normalize_dir_path(&dir.path);
            let access = match dir.permission {
                HubDirPermission::Read => HubDirAccess::Read,
                HubDirPermission::Edit => HubDirAccess::ReadWrite,
            }
            .min(max_dir);
            upsert_dir_grant(&mut dirs, norm, access);
        }

        if let Some(caps) = &orch.capabilities
            && !caps.working_dirs.is_empty()
        {
            let mut explicit = Vec::new();
            for grant in &caps.working_dirs {
                let norm = normalize_dir_path(&grant.path);
                if norm.is_empty() {
                    continue;
                }
                let access = grant.permission.min(max_dir);
                if access != HubDirAccess::None {
                    upsert_dir_grant(&mut explicit, norm, access);
                }
            }
            dirs = explicit;
        }

        Self {
            workspace: normalize_dir_path(&orch.workspace),
            tool_profile: orch.tool_profile,
            approval_mode: orch.approval_mode.clone(),
            dirs,
            capabilities: orch.capabilities.clone(),
            workspace_network: None,
        }
    }

    pub fn with_workspace_network(mut self, network: Option<HubNetworkPolicy>) -> Self {
        self.workspace_network = network;
        self
    }

    pub fn is_read_only(&self) -> bool {
        self.tool_profile == HubToolProfile::Readonly
            || self.approval_mode.eq_ignore_ascii_case("plan")
    }

    pub fn mcp_ceiling(&self, server: &str) -> HubPermissionLevel {
        let spec = ToolProfileSpec::for_profile(self.tool_profile);
        if self.is_read_only() || !spec.allow_mcp {
            return HubPermissionLevel::Deny;
        }
        if let Some(caps) = &self.capabilities
            && !caps.mcp_servers.is_empty()
        {
            return match_mcp_permission(&caps.mcp_servers, server)
                .unwrap_or(HubPermissionLevel::Deny);
        }
        if self.approval_mode.eq_ignore_ascii_case("auto") {
            HubPermissionLevel::Allow
        } else {
            HubPermissionLevel::Ask
        }
    }

    pub fn dir_ceiling(&self, path: &str) -> HubDirAccess {
        let target = normalize_dir_path(path);
        if target.is_empty() {
            return HubDirAccess::None;
        }
        let target_path = Path::new(&target);
        let mut best: Option<(usize, HubDirAccess)> = None;
        for grant in &self.dirs {
            let base_path = Path::new(&grant.path);
            if target_path == base_path || target_path.starts_with(base_path) {
                let depth = base_path.components().count();
                if best.is_none_or(|(best_depth, _)| depth >= best_depth) {
                    best = Some((depth, grant.permission));
                }
            }
        }
        best.map(|(_, access)| access).unwrap_or(HubDirAccess::None)
    }

    pub fn subagent_ceiling(&self, agent_type: &str) -> HubPermissionLevel {
        let trimmed = agent_type.trim();
        if trimmed.is_empty() {
            return HubPermissionLevel::Deny;
        }
        let is_ro_type = is_read_only_subagent(trimmed);
        let mode_ceiling = if self.is_read_only() {
            if is_ro_type {
                HubPermissionLevel::Allow
            } else {
                HubPermissionLevel::Deny
            }
        } else if is_ro_type || self.approval_mode.eq_ignore_ascii_case("auto") {
            HubPermissionLevel::Allow
        } else {
            HubPermissionLevel::Ask
        };

        if let Some(caps) = &self.capabilities
            && !caps.subagents.is_empty()
        {
            let explicit = match_subagent_permission(&caps.subagents, trimmed)
                .unwrap_or(HubPermissionLevel::Deny);
            return explicit.min(mode_ceiling);
        }
        mode_ceiling
    }

    pub fn tool_ceiling(&self, tool: &str) -> HubPermissionLevel {
        let trimmed = tool.trim();
        if trimmed.is_empty() || is_manager_only_tool(trimmed) {
            return HubPermissionLevel::Deny;
        }
        let profile_ceiling =
            tool_ceiling_for_profile_and_mode(trimmed, self.tool_profile, &self.approval_mode);
        if let Some(caps) = &self.capabilities
            && !caps.tools.is_empty()
        {
            let explicit =
                match_tool_permission(&caps.tools, trimmed).unwrap_or(HubPermissionLevel::Deny);
            return explicit.min(profile_ceiling);
        }
        profile_ceiling
    }

    pub fn env_ceiling(&self, name: &str) -> HubPermissionLevel {
        let trimmed = name.trim();
        if trimmed.is_empty() || self.is_read_only() {
            return HubPermissionLevel::Deny;
        }
        if let Some(caps) = &self.capabilities
            && !caps.env_vars.is_empty()
        {
            return match_env_permission(&caps.env_vars, trimmed)
                .unwrap_or(HubPermissionLevel::Deny);
        }
        if self.approval_mode.eq_ignore_ascii_case("auto") {
            HubPermissionLevel::Allow
        } else {
            HubPermissionLevel::Ask
        }
    }

    pub fn network_ceiling(&self) -> HubNetworkPolicy {
        if self.is_read_only() {
            return HubNetworkPolicy::deny();
        }
        let base = if let Some(caps) = &self.capabilities
            && let Some(network) = &caps.network
        {
            network.clone()
        } else if self.approval_mode.eq_ignore_ascii_case("auto") {
            HubNetworkPolicy::allow_all()
        } else {
            HubNetworkPolicy::deny()
        };
        match &self.workspace_network {
            Some(ws_net) => clamp_network_policy(&base, ws_net),
            None => base,
        }
    }
}

pub fn validate_hub_network_policy(policy: HubNetworkPolicy) -> Result<HubNetworkPolicy, String> {
    match policy.mode {
        NetworkAccessMode::Deny => Ok(HubNetworkPolicy::deny()),
        NetworkAccessMode::AllowAll => Ok(HubNetworkPolicy::allow_all()),
        NetworkAccessMode::Allowlist => {
            let allowlist = validate_network_allowlist(&policy.allowlist)?;
            Ok(HubNetworkPolicy::allowlist(allowlist))
        }
    }
}

fn clamp_network_policy(
    requested: &HubNetworkPolicy,
    ceiling: &HubNetworkPolicy,
) -> HubNetworkPolicy {
    match (ceiling.mode, requested.mode) {
        (NetworkAccessMode::Deny, _) | (_, NetworkAccessMode::Deny) => HubNetworkPolicy::deny(),
        (NetworkAccessMode::AllowAll, _) => requested.clone(),
        (NetworkAccessMode::Allowlist, NetworkAccessMode::AllowAll) => ceiling.clone(),
        (NetworkAccessMode::Allowlist, NetworkAccessMode::Allowlist) => {
            if requested.allowlist.is_empty() || ceiling.allowlist.is_empty() {
                HubNetworkPolicy::deny()
            } else {
                let mut intersected: Vec<String> = Vec::new();
                for req_raw in &requested.allowlist {
                    let req_pat = req_raw.trim();
                    if req_pat.is_empty() {
                        continue;
                    }
                    if ceiling
                        .allowlist
                        .iter()
                        .any(|ceil_pat| ceil_pat.trim().eq_ignore_ascii_case(req_pat))
                        || network_allowlist_covers_target(&ceiling.allowlist, req_pat)
                    {
                        if !intersected
                            .iter()
                            .any(|existing| existing.eq_ignore_ascii_case(req_pat))
                        {
                            intersected.push(req_pat.to_string());
                        }
                    } else if req_pat.contains('*') {
                        for ceil_raw in &ceiling.allowlist {
                            let ceil_pat = ceil_raw.trim();
                            if !ceil_pat.is_empty()
                                && network_allowlist_covers_target(&[req_pat.to_string()], ceil_pat)
                                && !intersected
                                    .iter()
                                    .any(|existing| existing.eq_ignore_ascii_case(ceil_pat))
                            {
                                intersected.push(ceil_pat.to_string());
                            }
                        }
                    }
                }
                if intersected.is_empty() {
                    HubNetworkPolicy::deny()
                } else {
                    HubNetworkPolicy::allowlist(intersected)
                }
            }
        }
    }
}

pub fn clamp_worker_capabilities(
    requested: &HubAgentCapabilities,
    orch: &HubAgent,
    workspace_dirs: &[HubWorkspaceDir],
    worker_profile: HubToolProfile,
    worker_mode: &str,
) -> HubAgentCapabilities {
    let ceiling = OrchestratorCeiling::from_agent(orch, workspace_dirs);
    clamp_worker_capabilities_with_ceiling(requested, &ceiling, worker_profile, worker_mode)
}

pub fn clamp_worker_capabilities_with_workspace_network(
    requested: &HubAgentCapabilities,
    orch: &HubAgent,
    workspace_dirs: &[HubWorkspaceDir],
    workspace_network: Option<HubNetworkPolicy>,
    worker_profile: HubToolProfile,
    worker_mode: &str,
) -> HubAgentCapabilities {
    let ceiling = OrchestratorCeiling::from_agent(orch, workspace_dirs)
        .with_workspace_network(workspace_network);
    clamp_worker_capabilities_with_ceiling(requested, &ceiling, worker_profile, worker_mode)
}

pub fn clamp_worker_capabilities_for_workspace(
    requested: &HubAgentCapabilities,
    workspace: &str,
    workspace_dirs: &[HubWorkspaceDir],
    worker_profile: HubToolProfile,
    worker_mode: &str,
) -> HubAgentCapabilities {
    clamp_worker_capabilities_for_workspace_with_network(
        requested,
        workspace,
        workspace_dirs,
        None,
        worker_profile,
        worker_mode,
    )
}

pub fn clamp_worker_capabilities_for_workspace_with_network(
    requested: &HubAgentCapabilities,
    workspace: &str,
    workspace_dirs: &[HubWorkspaceDir],
    workspace_network: Option<HubNetworkPolicy>,
    worker_profile: HubToolProfile,
    worker_mode: &str,
) -> HubAgentCapabilities {
    let ws_ro =
        worker_profile == HubToolProfile::Readonly || worker_mode.eq_ignore_ascii_case("plan");
    let max_dir = if ws_ro {
        HubDirAccess::Read
    } else {
        HubDirAccess::ReadWrite
    };
    let mut dirs = vec![HubDirGrant {
        path: normalize_dir_path(workspace),
        permission: max_dir,
    }];
    for dir in workspace_dirs {
        let norm = normalize_dir_path(&dir.path);
        let access = match dir.permission {
            HubDirPermission::Read => HubDirAccess::Read,
            HubDirPermission::Edit => HubDirAccess::ReadWrite,
        }
        .min(max_dir);
        upsert_dir_grant(&mut dirs, norm, access);
    }
    let ceiling = OrchestratorCeiling {
        workspace: normalize_dir_path(workspace),
        tool_profile: worker_profile,
        approval_mode: worker_mode.to_string(),
        dirs,
        capabilities: None,
        workspace_network,
    };
    clamp_worker_capabilities_with_ceiling(requested, &ceiling, worker_profile, worker_mode)
}

pub fn clamp_worker_capabilities_with_ceiling(
    requested: &HubAgentCapabilities,
    ceiling: &OrchestratorCeiling,
    worker_profile: HubToolProfile,
    worker_mode: &str,
) -> HubAgentCapabilities {
    let worker_ro =
        worker_profile == HubToolProfile::Readonly || worker_mode.eq_ignore_ascii_case("plan");
    let worker_spec = ToolProfileSpec::for_profile(worker_profile);

    let mut mcp_servers = Vec::new();
    for grant in &requested.mcp_servers {
        let server = grant.server.trim();
        if server.is_empty() {
            continue;
        }
        let max_perm = if worker_ro || !worker_spec.allow_mcp {
            HubPermissionLevel::Deny
        } else {
            ceiling.mcp_ceiling(server)
        };
        let clamped = grant.permission.min(max_perm);
        upsert_mcp_grant(&mut mcp_servers, server.to_string(), clamped);
        if (server.contains('*') || server.contains('?'))
            && clamped > HubPermissionLevel::Deny
            && let Some(orch_caps) = &ceiling.capabilities
        {
            for orch_grant in &orch_caps.mcp_servers {
                if glob_matches(server, &orch_grant.server) {
                    let orch_max = ceiling.mcp_ceiling(&orch_grant.server);
                    if orch_max < clamped {
                        mcp_servers.retain(|g| !g.server.eq_ignore_ascii_case(&orch_grant.server));
                        mcp_servers.push(HubMcpGrant {
                            server: orch_grant.server.clone(),
                            permission: orch_max,
                        });
                    }
                }
            }
        }
    }

    let mut working_dirs = Vec::new();
    for grant in &requested.working_dirs {
        let path = normalize_dir_path(&grant.path);
        if path.is_empty() {
            continue;
        }
        let orch_access = ceiling.dir_ceiling(&path);
        if orch_access == HubDirAccess::None {
            continue;
        }
        let max_access = if worker_ro {
            orch_access.min(HubDirAccess::Read)
        } else {
            orch_access
        };
        let clamped = grant.permission.min(max_access);
        upsert_dir_grant(&mut working_dirs, path, clamped);
    }

    let mut subagents = Vec::new();
    for grant in &requested.subagents {
        let agent_type = grant.agent_type.trim();
        if agent_type.is_empty() {
            continue;
        }
        let mut max_perm = ceiling.subagent_ceiling(agent_type);
        if worker_ro && !is_read_only_subagent(agent_type) {
            max_perm = HubPermissionLevel::Deny;
        }
        let clamped = grant.permission.min(max_perm);
        upsert_subagent_grant(&mut subagents, agent_type.to_string(), clamped);
        if (agent_type.contains('*') || agent_type.contains('?'))
            && clamped > HubPermissionLevel::Deny
            && let Some(orch_caps) = &ceiling.capabilities
        {
            for orch_grant in &orch_caps.subagents {
                if glob_matches(agent_type, &orch_grant.agent_type) {
                    let mut orch_max = ceiling.subagent_ceiling(&orch_grant.agent_type);
                    if worker_ro && !is_read_only_subagent(&orch_grant.agent_type) {
                        orch_max = HubPermissionLevel::Deny;
                    }
                    if orch_max < clamped {
                        subagents
                            .retain(|g| !g.agent_type.eq_ignore_ascii_case(&orch_grant.agent_type));
                        subagents.push(HubSubagentGrant {
                            agent_type: orch_grant.agent_type.clone(),
                            permission: orch_max,
                        });
                    }
                }
            }
        }
    }

    let mut tools = Vec::new();
    for grant in &requested.tools {
        let tool = grant.tool.trim();
        if tool.is_empty() || is_manager_only_tool(tool) {
            continue;
        }
        let orch_max = ceiling.tool_ceiling(tool);
        let worker_max = tool_ceiling_for_profile_and_mode(tool, worker_profile, worker_mode);
        let clamped = grant.permission.min(orch_max).min(worker_max);
        upsert_tool_grant(&mut tools, tool.to_string(), clamped);
        if (tool.contains('*') || tool.contains('?'))
            && clamped > HubPermissionLevel::Deny
            && let Some(orch_caps) = &ceiling.capabilities
        {
            for orch_grant in &orch_caps.tools {
                if !is_manager_only_tool(&orch_grant.tool) && glob_matches(tool, &orch_grant.tool) {
                    let orch_effective = ceiling.tool_ceiling(&orch_grant.tool).min(
                        tool_ceiling_for_profile_and_mode(
                            &orch_grant.tool,
                            worker_profile,
                            worker_mode,
                        ),
                    );
                    if orch_effective < clamped {
                        tools.retain(|g| !g.tool.eq_ignore_ascii_case(&orch_grant.tool));
                        tools.push(HubToolGrant {
                            tool: orch_grant.tool.clone(),
                            permission: orch_effective,
                        });
                    }
                }
            }
        }
    }

    let mut env_vars = Vec::new();
    for grant in &requested.env_vars {
        let name = grant.name.trim().to_ascii_uppercase();
        if name.is_empty() {
            continue;
        }
        let orch_max = ceiling.env_ceiling(&name);
        let clamped = grant.permission.min(orch_max);
        upsert_env_grant(&mut env_vars, name, clamped);
    }

    let network = requested.network.as_ref().map(|req_net| {
        if worker_ro {
            HubNetworkPolicy::deny()
        } else {
            clamp_network_policy(req_net, &ceiling.network_ceiling())
        }
    });

    HubAgentCapabilities {
        mcp_servers,
        working_dirs,
        subagents,
        tools,
        env_vars,
        network,
    }
}

pub fn widen_network_policy_with_target(
    existing: Option<&HubNetworkPolicy>,
    target: &str,
) -> Result<HubNetworkPolicy, String> {
    let pattern = host_target_to_allowlist_pattern(target)?;
    Ok(match existing {
        None => HubNetworkPolicy::allowlist(vec![pattern]),
        Some(policy) => match policy.mode {
            NetworkAccessMode::Deny => HubNetworkPolicy::allowlist(vec![pattern]),
            NetworkAccessMode::AllowAll => HubNetworkPolicy::allow_all(),
            NetworkAccessMode::Allowlist => {
                let mut list = policy.allowlist.clone();
                if !list
                    .iter()
                    .any(|item| item.trim().eq_ignore_ascii_case(&pattern))
                {
                    list.push(pattern);
                }
                HubNetworkPolicy::allowlist(list)
            }
        },
    })
}

pub fn check_request_within_orchestrator_ceiling(
    orch: &HubAgent,
    workspace_dirs: &[HubWorkspaceDir],
    kind: HubPermissionRequestKind,
    target: &str,
    requested_level: &str,
) -> Result<(), String> {
    check_request_within_orchestrator_ceiling_with_network(
        orch,
        workspace_dirs,
        None,
        kind,
        target,
        requested_level,
    )
}

pub fn check_request_within_orchestrator_ceiling_with_network(
    orch: &HubAgent,
    workspace_dirs: &[HubWorkspaceDir],
    workspace_network: Option<HubNetworkPolicy>,
    kind: HubPermissionRequestKind,
    target: &str,
    requested_level: &str,
) -> Result<(), String> {
    let ceiling = OrchestratorCeiling::from_agent(orch, workspace_dirs);
    match kind {
        HubPermissionRequestKind::Mcp => {
            let wanted = HubPermissionLevel::parse(requested_level).map_err(|e| e.to_string())?;
            let max = ceiling.mcp_ceiling(target.trim());
            if wanted > max {
                return Err(format!(
                    "403 ceiling exceeded: orchestrator ceiling for MCP '{}' is '{}', cannot grant '{}'; use decision='ask_user' to ask the operator",
                    target.trim(),
                    max.as_str(),
                    wanted.as_str()
                ));
            }
        }
        HubPermissionRequestKind::WorkingDir => {
            let wanted = HubDirAccess::parse(requested_level).map_err(|e| e.to_string())?;
            let max = ceiling.dir_ceiling(target);
            if wanted > max {
                return Err(format!(
                    "403 ceiling exceeded: orchestrator ceiling for directory '{}' is '{}', cannot grant '{}'; use decision='ask_user' to ask the operator",
                    target.trim(),
                    max.as_str(),
                    wanted.as_str()
                ));
            }
        }
        HubPermissionRequestKind::Subagent => {
            let wanted = HubPermissionLevel::parse(requested_level).map_err(|e| e.to_string())?;
            let max = ceiling.subagent_ceiling(target.trim());
            if wanted > max {
                return Err(format!(
                    "403 ceiling exceeded: orchestrator ceiling for subagent '{}' is '{}', cannot grant '{}'; use decision='ask_user' to ask the operator",
                    target.trim(),
                    max.as_str(),
                    wanted.as_str()
                ));
            }
        }
        HubPermissionRequestKind::Tool => {
            if is_manager_only_tool(target.trim()) {
                return Err(
                    "403 forbidden: workers cannot be granted hub-* orchestrator tools".to_string(),
                );
            }
            let wanted = HubPermissionLevel::parse(requested_level).map_err(|e| e.to_string())?;
            let max = ceiling.tool_ceiling(target.trim());
            if wanted > max {
                return Err(format!(
                    "403 ceiling exceeded: orchestrator ceiling for tool '{}' is '{}', cannot grant '{}'; use decision='ask_user' to ask the operator",
                    target.trim(),
                    max.as_str(),
                    wanted.as_str()
                ));
            }
        }
        HubPermissionRequestKind::Network => {
            if !requested_level.trim().eq_ignore_ascii_case("allow") {
                return Err(format!(
                    "403 forbidden: network permission level must be 'allow', got '{}'; use decision='ask_user' to ask the operator",
                    requested_level.trim()
                ));
            }
            let norm = normalize_network_host_target(target)?;
            let net_ceiling = ceiling
                .with_workspace_network(workspace_network)
                .network_ceiling();
            let covered = match net_ceiling.mode {
                NetworkAccessMode::AllowAll => true,
                NetworkAccessMode::Allowlist => {
                    network_allowlist_covers_target(&net_ceiling.allowlist, &norm)
                }
                NetworkAccessMode::Deny => false,
            };
            if !covered {
                return Err(format!(
                    "403 ceiling exceeded: network egress to '{norm}' exceeds workspace/orchestrator ceiling; use decision='ask_user' to ask the operator"
                ));
            }
        }
        HubPermissionRequestKind::Binary => {
            return Err(
                "403 forbidden: standalone binary installations require human operator approval; use decision='ask_user' to escalate"
                    .to_string(),
            );
        }
    }
    Ok(())
}

pub fn apply_grant_to_capabilities(
    caps: &mut HubAgentCapabilities,
    kind: HubPermissionRequestKind,
    target: &str,
    level: &str,
) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("permission target cannot be empty".to_string());
    }
    match kind {
        HubPermissionRequestKind::Mcp => {
            let perm = HubPermissionLevel::parse(level).map_err(|e| e.to_string())?;
            upsert_mcp_grant(&mut caps.mcp_servers, trimmed.to_string(), perm);
        }
        HubPermissionRequestKind::WorkingDir => {
            let access = HubDirAccess::parse(level).map_err(|e| e.to_string())?;
            let norm = normalize_dir_path(trimmed);
            upsert_dir_grant(&mut caps.working_dirs, norm, access);
        }
        HubPermissionRequestKind::Subagent => {
            let perm = HubPermissionLevel::parse(level).map_err(|e| e.to_string())?;
            upsert_subagent_grant(&mut caps.subagents, trimmed.to_string(), perm);
        }
        HubPermissionRequestKind::Tool => {
            if is_manager_only_tool(trimmed) {
                return Err("hub-* tools cannot be granted".to_string());
            }
            let perm = HubPermissionLevel::parse(level).map_err(|e| e.to_string())?;
            upsert_tool_grant(&mut caps.tools, trimmed.to_string(), perm);
        }
        HubPermissionRequestKind::Network => {
            if !level.trim().eq_ignore_ascii_case("allow") {
                return Err("network permission level must be 'allow'".to_string());
            }
            caps.network = Some(widen_network_policy_with_target(
                caps.network.as_ref(),
                trimmed,
            )?);
        }
        HubPermissionRequestKind::Binary => {}
    }
    Ok(())
}

pub fn default_capabilities_for_template(
    template_id: &str,
    workspace: &str,
) -> HubAgentCapabilities {
    default_capabilities_for_template_with_mode(template_id, workspace, "ask")
}

pub fn default_capabilities_for_template_with_mode(
    template_id: &str,
    workspace: &str,
    approval_mode: &str,
) -> HubAgentCapabilities {
    let ws = normalize_dir_path(workspace);
    let action_perm = if approval_mode.eq_ignore_ascii_case("auto") {
        HubPermissionLevel::Allow
    } else {
        HubPermissionLevel::Ask
    };
    let read_tools = || {
        READ_TOOLS
            .iter()
            .map(|tool| HubToolGrant {
                tool: (*tool).to_string(),
                permission: HubPermissionLevel::Allow,
            })
            .collect::<Vec<_>>()
    };

    match template_id.trim().to_ascii_lowercase().as_str() {
        "explorer" => HubAgentCapabilities {
            mcp_servers: Vec::new(),
            working_dirs: vec![HubDirGrant {
                path: ws,
                permission: HubDirAccess::Read,
            }],
            subagents: vec![
                HubSubagentGrant {
                    agent_type: "explore".to_string(),
                    permission: HubPermissionLevel::Allow,
                },
                HubSubagentGrant {
                    agent_type: "research".to_string(),
                    permission: HubPermissionLevel::Allow,
                },
            ],
            tools: read_tools(),
            env_vars: Vec::new(),
            network: None,
        },
        "planner" => HubAgentCapabilities {
            mcp_servers: Vec::new(),
            working_dirs: vec![HubDirGrant {
                path: ws,
                permission: HubDirAccess::Read,
            }],
            subagents: vec![
                HubSubagentGrant {
                    agent_type: "explore".to_string(),
                    permission: HubPermissionLevel::Allow,
                },
                HubSubagentGrant {
                    agent_type: "plan".to_string(),
                    permission: HubPermissionLevel::Allow,
                },
                HubSubagentGrant {
                    agent_type: "research".to_string(),
                    permission: HubPermissionLevel::Allow,
                },
            ],
            tools: read_tools(),
            env_vars: Vec::new(),
            network: None,
        },
        "reviewer" => HubAgentCapabilities {
            mcp_servers: Vec::new(),
            working_dirs: vec![HubDirGrant {
                path: ws,
                permission: HubDirAccess::Read,
            }],
            subagents: vec![
                HubSubagentGrant {
                    agent_type: "explore".to_string(),
                    permission: HubPermissionLevel::Allow,
                },
                HubSubagentGrant {
                    agent_type: "review".to_string(),
                    permission: HubPermissionLevel::Allow,
                },
            ],
            tools: read_tools(),
            env_vars: Vec::new(),
            network: None,
        },
        "implementer" => {
            let mut tools = read_tools();
            for tool in [
                "code-write_file",
                "code-edit_file",
                "code-shell",
                "acp-*",
                "sac-*",
                "search_as_code-*",
                "memory-*",
            ] {
                tools.push(HubToolGrant {
                    tool: tool.to_string(),
                    permission: action_perm,
                });
            }
            HubAgentCapabilities {
                mcp_servers: Vec::new(),
                working_dirs: vec![HubDirGrant {
                    path: ws,
                    permission: HubDirAccess::ReadWrite,
                }],
                subagents: vec![
                    HubSubagentGrant {
                        agent_type: "explore".to_string(),
                        permission: HubPermissionLevel::Allow,
                    },
                    HubSubagentGrant {
                        agent_type: "plan".to_string(),
                        permission: HubPermissionLevel::Allow,
                    },
                    HubSubagentGrant {
                        agent_type: "review".to_string(),
                        permission: HubPermissionLevel::Allow,
                    },
                ],
                tools,
                env_vars: Vec::new(),
                network: None,
            }
        }
        "integrator" => {
            let mut tools = read_tools();
            for tool in [
                "code-write_file",
                "code-edit_file",
                "code-shell",
                "web-fetch",
                "web-search",
                "sac-*",
                "search_as_code-*",
                "memory-*",
                "custom-*",
            ] {
                tools.push(HubToolGrant {
                    tool: tool.to_string(),
                    permission: action_perm,
                });
            }
            HubAgentCapabilities {
                mcp_servers: vec![HubMcpGrant {
                    server: "*".to_string(),
                    permission: action_perm,
                }],
                working_dirs: vec![HubDirGrant {
                    path: ws,
                    permission: HubDirAccess::ReadWrite,
                }],
                subagents: vec![HubSubagentGrant {
                    agent_type: "explore".to_string(),
                    permission: HubPermissionLevel::Allow,
                }],
                tools,
                env_vars: Vec::new(),
                network: None,
            }
        }
        "support" => HubAgentCapabilities {
            mcp_servers: vec![HubMcpGrant {
                server: "*".to_string(),
                permission: action_perm,
            }],
            working_dirs: vec![HubDirGrant {
                path: ws,
                permission: HubDirAccess::Read,
            }],
            subagents: vec![HubSubagentGrant {
                agent_type: "explore".to_string(),
                permission: HubPermissionLevel::Allow,
            }],
            tools: read_tools(),
            env_vars: Vec::new(),
            network: None,
        },
        "content" => {
            let mut tools = read_tools();
            for tool in [
                "code-write_file",
                "code-edit_file",
                "web-fetch",
                "web-search",
                "memory-*",
            ] {
                tools.push(HubToolGrant {
                    tool: tool.to_string(),
                    permission: action_perm,
                });
            }
            HubAgentCapabilities {
                mcp_servers: vec![HubMcpGrant {
                    server: "*".to_string(),
                    permission: action_perm,
                }],
                working_dirs: vec![HubDirGrant {
                    path: ws,
                    permission: HubDirAccess::ReadWrite,
                }],
                subagents: vec![
                    HubSubagentGrant {
                        agent_type: "explore".to_string(),
                        permission: HubPermissionLevel::Allow,
                    },
                    HubSubagentGrant {
                        agent_type: "research".to_string(),
                        permission: HubPermissionLevel::Allow,
                    },
                ],
                tools,
                env_vars: Vec::new(),
                network: None,
            }
        }
        _ => HubAgentCapabilities::default(),
    }
}

pub fn promote_ask_grants_for_auto(caps: &mut HubAgentCapabilities) {
    for grant in &mut caps.mcp_servers {
        if grant.permission == HubPermissionLevel::Ask {
            grant.permission = HubPermissionLevel::Allow;
        }
    }
    for grant in &mut caps.subagents {
        if grant.permission == HubPermissionLevel::Ask {
            grant.permission = HubPermissionLevel::Allow;
        }
    }
    for grant in &mut caps.tools {
        if grant.permission == HubPermissionLevel::Ask && !is_manager_only_tool(&grant.tool) {
            grant.permission = HubPermissionLevel::Allow;
        }
    }
    for grant in &mut caps.env_vars {
        if grant.permission == HubPermissionLevel::Ask {
            grant.permission = HubPermissionLevel::Allow;
        }
    }
}

pub fn format_capabilities_brief(caps: &HubAgentCapabilities) -> String {
    let mut parts = Vec::new();
    if !caps.mcp_servers.is_empty() {
        let items: Vec<String> = caps
            .mcp_servers
            .iter()
            .map(|g| format!("{}:{}", g.server, g.permission.as_str()))
            .collect();
        parts.push(format!("mcp=[{}]", items.join(",")));
    }
    if !caps.working_dirs.is_empty() {
        let items: Vec<String> = caps
            .working_dirs
            .iter()
            .map(|g| format!("{}:{}", g.path, g.permission.as_str()))
            .collect();
        parts.push(format!("dirs=[{}]", items.join(",")));
    }
    if !caps.subagents.is_empty() {
        let items: Vec<String> = caps
            .subagents
            .iter()
            .map(|g| format!("{}:{}", g.agent_type, g.permission.as_str()))
            .collect();
        parts.push(format!("subagents=[{}]", items.join(",")));
    }
    if !caps.tools.is_empty() {
        let items: Vec<String> = caps
            .tools
            .iter()
            .map(|g| format!("{}:{}", g.tool, g.permission.as_str()))
            .collect();
        parts.push(format!("tools=[{}]", items.join(",")));
    }
    if !caps.env_vars.is_empty() {
        let items: Vec<String> = caps
            .env_vars
            .iter()
            .map(|g| format!("{}:{}", g.name, g.permission.as_str()))
            .collect();
        parts.push(format!("env=[{}]", items.join(",")));
    }
    if let Some(net) = &caps.network {
        match net.mode {
            NetworkAccessMode::Deny => parts.push("net=deny".to_string()),
            NetworkAccessMode::AllowAll => parts.push("net=allow_all".to_string()),
            NetworkAccessMode::Allowlist => {
                parts.push(format!("net=allowlist({})", net.allowlist.len()))
            }
        }
    }
    parts.join(" ")
}

pub fn is_read_only_subagent(agent_type: &str) -> bool {
    READ_ONLY_SUBAGENT_TYPES
        .iter()
        .any(|id| id.eq_ignore_ascii_case(agent_type.trim()))
}

pub fn is_manager_only_tool(tool: &str) -> bool {
    let lower = tool.trim().to_ascii_lowercase();
    lower.starts_with("hub-")
        && !matches!(
            lower.as_str(),
            "hub-request_permission" | "hub-list_binaries" | "hub-env_get" | "hub-env_set"
        )
}

fn tool_ceiling_for_profile_and_mode(
    tool: &str,
    profile: HubToolProfile,
    mode: &str,
) -> HubPermissionLevel {
    let spec = ToolProfileSpec::for_profile(profile);
    let ro = profile == HubToolProfile::Readonly || mode.eq_ignore_ascii_case("plan");
    let lower = tool.trim().to_ascii_lowercase();
    let is_auto = mode.eq_ignore_ascii_case("auto");

    if lower == "*" || lower == "**" || lower.starts_with('*') || lower.starts_with('?') {
        if ro || profile != HubToolProfile::Full {
            return HubPermissionLevel::Deny;
        }
        return if is_auto {
            HubPermissionLevel::Allow
        } else {
            HubPermissionLevel::Ask
        };
    }
    if lower == "code-*" {
        if ro || !spec.allow_shell || !spec.allow_workspace_write {
            return HubPermissionLevel::Deny;
        }
        return if is_auto {
            HubPermissionLevel::Allow
        } else {
            HubPermissionLevel::Ask
        };
    }
    if lower.starts_with("custom-") {
        if ro
            || !matches!(
                profile,
                HubToolProfile::Full | HubToolProfile::Content | HubToolProfile::Support
            )
        {
            return HubPermissionLevel::Deny;
        }
        return if is_auto {
            HubPermissionLevel::Allow
        } else {
            HubPermissionLevel::Ask
        };
    }
    if lower.starts_with("mcp__") || lower.starts_with("mcp-") {
        if ro || !spec.allow_mcp {
            return HubPermissionLevel::Deny;
        }
        return if is_auto {
            HubPermissionLevel::Allow
        } else {
            HubPermissionLevel::Ask
        };
    }
    if matches!(
        lower.as_str(),
        "code-read_file"
            | "code-list_dir"
            | "code-grep"
            | "code-glob"
            | "retrieval-repo_map"
            | "skill-load"
            | "question-ask"
            | "memory-search"
            | "memory-get"
            | "history-search"
            | "history-get"
            | "hub-request_permission"
            | "hub-list_binaries"
            | "hub-env_get"
            | "hub-env_set"
    ) || lower.starts_with("lsp-")
        || lower.starts_with("loop-")
    {
        return HubPermissionLevel::Allow;
    }
    if lower == "acp-run" || lower.starts_with("acp-") {
        if ro || profile != HubToolProfile::Full {
            return HubPermissionLevel::Deny;
        }
        return if is_auto {
            HubPermissionLevel::Allow
        } else {
            HubPermissionLevel::Ask
        };
    }
    if lower == "code-shell"
        || lower == "sac-run_script"
        || lower.starts_with("sac-")
        || lower.starts_with("search_as_code")
    {
        if ro || !spec.allow_shell {
            return HubPermissionLevel::Deny;
        }
        return if is_auto {
            HubPermissionLevel::Allow
        } else {
            HubPermissionLevel::Ask
        };
    }
    if matches!(lower.as_str(), "web-fetch" | "web-search") || lower.starts_with("web-") {
        if ro || !spec.allow_web {
            return HubPermissionLevel::Deny;
        }
        return if is_auto {
            HubPermissionLevel::Allow
        } else {
            HubPermissionLevel::Ask
        };
    }
    if matches!(lower.as_str(), "memory-save" | "memory-delete") {
        return if mode.eq_ignore_ascii_case("plan") {
            HubPermissionLevel::Deny
        } else {
            HubPermissionLevel::Allow
        };
    }
    if matches!(lower.as_str(), "code-write_file" | "code-edit_file") {
        if ro || !spec.allow_workspace_write {
            return HubPermissionLevel::Deny;
        }
        return if is_auto {
            HubPermissionLevel::Allow
        } else {
            HubPermissionLevel::Ask
        };
    }
    if ro {
        HubPermissionLevel::Deny
    } else if is_auto {
        HubPermissionLevel::Allow
    } else {
        HubPermissionLevel::Ask
    }
}

fn match_mcp_permission(grants: &[HubMcpGrant], server: &str) -> Option<HubPermissionLevel> {
    grants
        .iter()
        .rev()
        .find(|g| glob_matches(&g.server, server))
        .map(|g| g.permission)
}

fn match_subagent_permission(
    grants: &[HubSubagentGrant],
    agent_type: &str,
) -> Option<HubPermissionLevel> {
    grants
        .iter()
        .rev()
        .find(|g| glob_matches(&g.agent_type, agent_type))
        .map(|g| g.permission)
}

pub(crate) fn match_tool_permission(
    grants: &[HubToolGrant],
    tool: &str,
) -> Option<HubPermissionLevel> {
    grants
        .iter()
        .rev()
        .find(|g| glob_matches(&g.tool, tool))
        .map(|g| g.permission)
}

fn glob_matches(pattern: &str, value: &str) -> bool {
    let pat = pattern.trim().to_ascii_lowercase();
    let val = value.trim().to_ascii_lowercase();
    if pat == "*" || pat == "**" {
        return true;
    }
    let p: Vec<char> = pat.chars().collect();
    let v: Vec<char> = val.chars().collect();
    let (mut pi, mut vi) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;
    while vi < v.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == v[vi]) {
            pi += 1;
            vi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = vi;
            pi += 1;
        } else if let Some(star) = star_idx {
            pi = star + 1;
            match_idx += 1;
            vi = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub(crate) fn canonicalize_path_allowing_missing(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return PathBuf::new();
    }
    let mut normalized = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::Normal(part) => normalized.push(part),
            Component::ParentDir => {
                let last_is_normal = matches!(
                    normalized.components().next_back(),
                    Some(Component::Normal(_))
                );
                if last_is_normal {
                    normalized.pop();
                } else if !normalized.has_root() {
                    normalized.push(comp.as_os_str());
                }
            }
        }
    }
    let mut cur = normalized.clone();
    let mut tail: Vec<OsString> = Vec::new();
    while !cur.exists() {
        let Some(name) = cur.file_name().map(OsString::from) else {
            break;
        };
        if cur.parent().is_none() || !cur.pop() {
            tail.clear();
            return normalized;
        }
        tail.push(name);
    }
    if cur.exists() {
        let mut resolved = std::fs::canonicalize(&cur).unwrap_or(cur);
        for part in tail.into_iter().rev() {
            resolved.push(part);
        }
        resolved
    } else {
        normalized
    }
}

pub(crate) fn path_to_clean_string(path: &Path) -> String {
    if path.as_os_str().is_empty() {
        return String::new();
    }
    let text = path.to_string_lossy();
    let clean = text.trim_end_matches(['/', '\\']);
    if clean.is_empty() {
        "/".to_string()
    } else {
        clean.to_string()
    }
}

pub(crate) fn normalize_dir_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    path_to_clean_string(&canonicalize_path_allowing_missing(trimmed))
}

fn upsert_mcp_grant(list: &mut Vec<HubMcpGrant>, server: String, permission: HubPermissionLevel) {
    if let Some(item) = list
        .iter_mut()
        .find(|g| g.server.eq_ignore_ascii_case(&server))
    {
        item.permission = permission;
    } else {
        list.push(HubMcpGrant { server, permission });
    }
}

fn upsert_dir_grant(list: &mut Vec<HubDirGrant>, path: String, permission: HubDirAccess) {
    if let Some(item) = list.iter_mut().find(|g| g.path == path) {
        item.permission = permission;
    } else {
        list.push(HubDirGrant { path, permission });
    }
}

fn upsert_subagent_grant(
    list: &mut Vec<HubSubagentGrant>,
    agent_type: String,
    permission: HubPermissionLevel,
) {
    if let Some(item) = list
        .iter_mut()
        .find(|g| g.agent_type.eq_ignore_ascii_case(&agent_type))
    {
        item.permission = permission;
    } else {
        list.push(HubSubagentGrant {
            agent_type,
            permission,
        });
    }
}

pub(crate) fn match_env_permission(
    grants: &[HubEnvGrant],
    name: &str,
) -> Option<HubPermissionLevel> {
    grants
        .iter()
        .rev()
        .find(|g| glob_matches(&g.name, name))
        .map(|g| g.permission)
}

pub(crate) fn upsert_tool_grant(
    list: &mut Vec<HubToolGrant>,
    tool: String,
    permission: HubPermissionLevel,
) {
    if let Some(item) = list.iter_mut().find(|g| g.tool.eq_ignore_ascii_case(&tool)) {
        item.permission = permission;
    } else {
        list.push(HubToolGrant { tool, permission });
    }
}

pub(crate) fn upsert_env_grant(
    list: &mut Vec<HubEnvGrant>,
    name: String,
    permission: HubPermissionLevel,
) {
    if let Some(item) = list.iter_mut().find(|g| g.name.eq_ignore_ascii_case(&name)) {
        item.permission = permission;
    } else {
        list.push(HubEnvGrant { name, permission });
    }
}

#[cfg(test)]
mod tests {
    use meerai_store::{HubAgentRole, HubAgentState, HubNotifyMode, HubWorkspaceIsolation};

    use super::*;

    fn sample_orch(mode: &str, profile: HubToolProfile) -> HubAgent {
        HubAgent {
            id: "orch-1".into(),
            name: "acme-secretary".into(),
            workspace: "/tmp/acme".into(),
            role: HubAgentRole::Orchestrator,
            worker_type: None,
            lifecycle: meerai_store::HubAgentLifecycle::Orchestrator,
            state: HubAgentState::Active,
            idle_ttl_secs: None,
            terminated_at_ms: None,
            managed_by: None,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: mode.into(),
            tool_profile: profile,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            run_deadline_secs: 1800,
            max_cost_usd: None,
            cost_window: meerai_store::HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
            created_at_ms: 1,
            updated_at_ms: 1,
        }
    }

    #[test]
    fn worker_capabilities_cannot_exceed_orchestrator_ceiling() {
        let mut orch = sample_orch("ask", HubToolProfile::Full);
        orch.capabilities = Some(HubAgentCapabilities {
            mcp_servers: vec![HubMcpGrant {
                server: "github".into(),
                permission: HubPermissionLevel::Ask,
            }],
            working_dirs: vec![HubDirGrant {
                path: "/tmp/acme".into(),
                permission: HubDirAccess::ReadWrite,
            }],
            subagents: vec![HubSubagentGrant {
                agent_type: "explore".into(),
                permission: HubPermissionLevel::Allow,
            }],
            tools: vec![
                HubToolGrant {
                    tool: "code-read_file".into(),
                    permission: HubPermissionLevel::Allow,
                },
                HubToolGrant {
                    tool: "code-edit_file".into(),
                    permission: HubPermissionLevel::Ask,
                },
            ],
            env_vars: Vec::new(),
            network: None,
        });

        let requested = HubAgentCapabilities {
            mcp_servers: vec![
                HubMcpGrant {
                    server: "github".into(),
                    permission: HubPermissionLevel::Allow,
                },
                HubMcpGrant {
                    server: "stripe".into(),
                    permission: HubPermissionLevel::Allow,
                },
            ],
            working_dirs: vec![
                HubDirGrant {
                    path: "/tmp/acme/src".into(),
                    permission: HubDirAccess::ReadWrite,
                },
                HubDirGrant {
                    path: "/etc".into(),
                    permission: HubDirAccess::Read,
                },
            ],
            subagents: vec![
                HubSubagentGrant {
                    agent_type: "explore".into(),
                    permission: HubPermissionLevel::Allow,
                },
                HubSubagentGrant {
                    agent_type: "build".into(),
                    permission: HubPermissionLevel::Allow,
                },
            ],
            tools: vec![
                HubToolGrant {
                    tool: "code-edit_file".into(),
                    permission: HubPermissionLevel::Allow,
                },
                HubToolGrant {
                    tool: "code-shell".into(),
                    permission: HubPermissionLevel::Allow,
                },
                HubToolGrant {
                    tool: "hub-agent_create".into(),
                    permission: HubPermissionLevel::Allow,
                },
            ],
            env_vars: Vec::new(),
            network: None,
        };

        let clamped =
            clamp_worker_capabilities(&requested, &orch, &[], HubToolProfile::Full, "ask");

        assert_eq!(
            clamped.mcp_servers,
            vec![
                HubMcpGrant {
                    server: "github".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubMcpGrant {
                    server: "stripe".into(),
                    permission: HubPermissionLevel::Deny,
                },
            ]
        );
        let expected_src = canonicalize_path_allowing_missing("/tmp/acme/src");
        assert_eq!(
            clamped.working_dirs,
            vec![HubDirGrant {
                path: expected_src.to_string_lossy().into_owned(),
                permission: HubDirAccess::ReadWrite,
            }]
        );
        assert_eq!(
            clamped.subagents,
            vec![
                HubSubagentGrant {
                    agent_type: "explore".into(),
                    permission: HubPermissionLevel::Allow,
                },
                HubSubagentGrant {
                    agent_type: "build".into(),
                    permission: HubPermissionLevel::Deny,
                },
            ]
        );
        assert_eq!(
            clamped.tools,
            vec![
                HubToolGrant {
                    tool: "code-edit_file".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubToolGrant {
                    tool: "code-shell".into(),
                    permission: HubPermissionLevel::Deny,
                },
            ]
        );
    }

    #[test]
    fn readonly_workspace_dir_cannot_be_widened_to_read_write() {
        let orch = sample_orch("ask", HubToolProfile::Full);
        let ws_dirs = vec![HubWorkspaceDir {
            path: "/tmp/shared-docs".into(),
            permission: HubDirPermission::Read,
        }];
        let err = check_request_within_orchestrator_ceiling(
            &orch,
            &ws_dirs,
            HubPermissionRequestKind::WorkingDir,
            "/tmp/shared-docs/spec",
            "read_write",
        )
        .unwrap_err();
        assert!(err.contains("403 ceiling exceeded"));

        check_request_within_orchestrator_ceiling(
            &orch,
            &ws_dirs,
            HubPermissionRequestKind::WorkingDir,
            "/tmp/shared-docs/spec",
            "read",
        )
        .unwrap();
    }

    #[test]
    fn auto_orchestrator_without_explicit_mcp_list_allows_worker_mcp_allow() {
        let orch = sample_orch("auto", HubToolProfile::Full);
        let requested = HubAgentCapabilities {
            mcp_servers: vec![HubMcpGrant {
                server: "browse".into(),
                permission: HubPermissionLevel::Allow,
            }],
            ..Default::default()
        };

        for profile in [
            HubToolProfile::Full,
            HubToolProfile::Content,
            HubToolProfile::Support,
        ] {
            let clamped = clamp_worker_capabilities(&requested, &orch, &[], profile, "ask");
            assert_eq!(
                clamped.mcp_servers[0].permission,
                HubPermissionLevel::Allow,
                "expected Allow for {profile:?}"
            );
        }

        let readonly_clamped =
            clamp_worker_capabilities(&requested, &orch, &[], HubToolProfile::Readonly, "auto");
        assert_eq!(
            readonly_clamped.mcp_servers[0].permission,
            HubPermissionLevel::Deny
        );

        let plan_clamped =
            clamp_worker_capabilities(&requested, &orch, &[], HubToolProfile::Full, "plan");
        assert_eq!(
            plan_clamped.mcp_servers[0].permission,
            HubPermissionLevel::Deny
        );
    }

    #[test]
    fn auto_template_defaults_and_promote_upgrade_ask_without_widening_deny() {
        let ask_caps = default_capabilities_for_template_with_mode("implementer", "/tmp/ws", "ask");
        assert_eq!(
            match_tool_permission(&ask_caps.tools, "code-shell"),
            Some(HubPermissionLevel::Ask)
        );

        let auto_caps =
            default_capabilities_for_template_with_mode("implementer", "/tmp/ws", "auto");
        assert_eq!(
            match_tool_permission(&auto_caps.tools, "code-shell"),
            Some(HubPermissionLevel::Allow)
        );
        assert_eq!(
            match_tool_permission(&auto_caps.tools, "code-edit_file"),
            Some(HubPermissionLevel::Allow)
        );

        let mut mixed = ask_caps;
        mixed.tools.push(HubToolGrant {
            tool: "web-fetch".into(),
            permission: HubPermissionLevel::Deny,
        });
        mixed.mcp_servers.push(HubMcpGrant {
            server: "browse".into(),
            permission: HubPermissionLevel::Ask,
        });
        promote_ask_grants_for_auto(&mut mixed);
        assert_eq!(
            match_tool_permission(&mixed.tools, "code-shell"),
            Some(HubPermissionLevel::Allow)
        );
        assert_eq!(
            match_tool_permission(&mixed.tools, "web-fetch"),
            Some(HubPermissionLevel::Deny)
        );
        assert_eq!(
            match_mcp_permission(&mixed.mcp_servers, "browse"),
            Some(HubPermissionLevel::Allow)
        );
    }

    #[test]
    fn worker_network_policy_clamps_to_orchestrator_and_readonly() {
        let mut orch = sample_orch("auto", HubToolProfile::Full);
        orch.capabilities = Some(HubAgentCapabilities {
            network: Some(HubNetworkPolicy::allowlist(vec![
                r"^graph\.facebook\.com$".to_string(),
            ])),
            ..Default::default()
        });

        let req_all = HubAgentCapabilities {
            network: Some(HubNetworkPolicy::allow_all()),
            ..Default::default()
        };
        let clamped_all =
            clamp_worker_capabilities(&req_all, &orch, &[], HubToolProfile::Full, "auto");
        assert_eq!(
            clamped_all.network,
            Some(HubNetworkPolicy::allowlist(vec![
                r"^graph\.facebook\.com$".to_string(),
            ]))
        );

        let ro_clamped =
            clamp_worker_capabilities(&req_all, &orch, &[], HubToolProfile::Readonly, "auto");
        assert_eq!(ro_clamped.network, Some(HubNetworkPolicy::deny()));

        orch.capabilities = Some(HubAgentCapabilities {
            network: Some(HubNetworkPolicy::deny()),
            ..Default::default()
        });
        let deny_clamped =
            clamp_worker_capabilities(&req_all, &orch, &[], HubToolProfile::Full, "auto");
        assert_eq!(deny_clamped.network, Some(HubNetworkPolicy::deny()));
    }

    #[test]
    fn profile_clamps_sac_wildcards_network_intersection_and_last_match_wins() {
        let mut orch = sample_orch("auto", HubToolProfile::Full);
        orch.capabilities = Some(HubAgentCapabilities {
            tools: vec![
                HubToolGrant {
                    tool: "*".into(),
                    permission: HubPermissionLevel::Allow,
                },
                HubToolGrant {
                    tool: "code-shell".into(),
                    permission: HubPermissionLevel::Deny,
                },
            ],
            network: Some(HubNetworkPolicy::allowlist(vec![
                r"^api\.github\.com$".into(),
                r"^pypi\.org$".into(),
            ])),
            ..Default::default()
        });
        let req = HubAgentCapabilities {
            tools: vec![
                HubToolGrant {
                    tool: "*".into(),
                    permission: HubPermissionLevel::Allow,
                },
                HubToolGrant {
                    tool: "sac-run_script".into(),
                    permission: HubPermissionLevel::Allow,
                },
                HubToolGrant {
                    tool: "custom-*".into(),
                    permission: HubPermissionLevel::Allow,
                },
            ],
            network: Some(HubNetworkPolicy::allowlist(vec![
                r"^api\.github\.com$".into(),
                r"^evil\.example$".into(),
            ])),
            ..Default::default()
        };

        let clamped_content = clamp_worker_capabilities_with_workspace_network(
            &req,
            &orch,
            &[],
            Some(HubNetworkPolicy::allowlist(vec![r"^pypi\.org$".into()])),
            HubToolProfile::Content,
            "auto",
        );
        assert_eq!(
            match_tool_permission(&clamped_content.tools, "custom-ping"),
            Some(HubPermissionLevel::Allow)
        );
        assert_eq!(
            match_tool_permission(&clamped_content.tools, "sac-run_script"),
            Some(HubPermissionLevel::Deny)
        );
        assert_eq!(
            match_tool_permission(&clamped_content.tools, "code-shell"),
            Some(HubPermissionLevel::Deny)
        );
        assert_eq!(clamped_content.network, Some(HubNetworkPolicy::deny()));

        let clamped_full = clamp_worker_capabilities_with_workspace_network(
            &req,
            &orch,
            &[],
            Some(HubNetworkPolicy::allowlist(vec![
                r"^api\.github\.com$".into(),
            ])),
            HubToolProfile::Full,
            "auto",
        );
        assert_eq!(
            match_tool_permission(&clamped_full.tools, "code-shell"),
            Some(HubPermissionLevel::Deny)
        );
        assert_eq!(
            clamped_full.network,
            Some(HubNetworkPolicy::allowlist(vec![
                r"^api\.github\.com$".into(),
            ]))
        );

        let trailing_deny = vec![
            HubToolGrant {
                tool: "code-read_file".into(),
                permission: HubPermissionLevel::Allow,
            },
            HubToolGrant {
                tool: "code-*".into(),
                permission: HubPermissionLevel::Deny,
            },
        ];
        assert_eq!(
            match_tool_permission(&trailing_deny, "code-read_file"),
            Some(HubPermissionLevel::Deny)
        );
    }

    #[test]
    fn network_permission_ceiling_and_widening_respect_workspace_and_reject_invalid() {
        let orch = sample_orch("auto", HubToolProfile::Full);
        let err = check_request_within_orchestrator_ceiling_with_network(
            &orch,
            &[],
            Some(HubNetworkPolicy::deny()),
            HubPermissionRequestKind::Network,
            "graph.facebook.com",
            "allow",
        )
        .unwrap_err();
        assert!(err.contains("ask_user"), "{err}");

        check_request_within_orchestrator_ceiling_with_network(
            &orch,
            &[],
            Some(HubNetworkPolicy::allowlist(vec![
                r"^(?:[^.]+\.)+facebook\.com$".into(),
            ])),
            HubPermissionRequestKind::Network,
            "graph.facebook.com",
            "allow",
        )
        .unwrap();

        let err_level = check_request_within_orchestrator_ceiling_with_network(
            &orch,
            &[],
            Some(HubNetworkPolicy::allow_all()),
            HubPermissionRequestKind::Network,
            "graph.facebook.com",
            "allow_all",
        )
        .unwrap_err();
        assert!(err_level.contains("must be 'allow'"), "{err_level}");

        let mut caps = HubAgentCapabilities::default();
        apply_grant_to_capabilities(
            &mut caps,
            HubPermissionRequestKind::Network,
            "graph.facebook.com",
            "allow",
        )
        .unwrap();
        apply_grant_to_capabilities(
            &mut caps,
            HubPermissionRequestKind::Network,
            "graph.facebook.com",
            "allow",
        )
        .unwrap();
        assert_eq!(
            caps.network,
            Some(HubNetworkPolicy::allowlist(vec![
                r"^graph\.facebook\.com$".into()
            ]))
        );
    }

    #[test]
    fn glob_matches_supports_multi_star_and_question_mark() {
        assert!(glob_matches("hub-*_set", "hub-trigger_set"));
        assert!(glob_matches("mcp/*/read?", "mcp/github/reads"));
        assert!(!glob_matches("mcp/*/read?", "mcp/github/read_all"));
        assert!(glob_matches("a*b*c", "axxxbyyyc"));
        assert!(!glob_matches("a*b*c", "axxxbyyyd"));
    }

    #[test]
    fn normalize_dir_path_resolves_parent_traversal() {
        let normalized = normalize_dir_path("/tmp/acme/src/../../etc/passwd");
        let expected = canonicalize_path_allowing_missing("/tmp/etc/passwd");
        assert_eq!(normalized, expected.to_string_lossy());
    }

    #[test]
    fn clamp_network_policy_preserves_exact_regex_allowlist_entries() {
        let entry = r"^rupload\.facebook\.com$".to_string();
        let req = HubNetworkPolicy::allowlist(vec![entry.clone()]);
        let ceil = HubNetworkPolicy::allowlist(vec![entry.clone()]);
        let clamped = clamp_network_policy(&req, &ceil);
        assert_eq!(clamped, HubNetworkPolicy::allowlist(vec![entry]));
    }
}
