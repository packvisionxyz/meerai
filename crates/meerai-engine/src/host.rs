use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use anyhow::Result;
use meerai_agents::{
    AcpRunToolset, AgentHarness, ChatStreamer, DEFAULT_GLOBAL_CONCURRENCY, HarnessConfig,
    HistoryToolset, HookEngine, LoopInterceptor, MemoryCapture, MemoryToolset, MultiTurnAgent,
    MultiTurnAgentConfig, QuestionToolset, RoutingCoordinator, SubagentToolFactory,
    SubagentToolset, TokenPricing, WorkspaceToolset, load_memory_prompt_in_scope,
};
use meerai_common::definitions::{
    AgentDefinition, SkillDefinition, load_workspace_only_definitions,
};
use meerai_common::hooks::load_hooks_for_run;
use meerai_common::profile::RuntimePaths;
use meerai_common::providers::{
    ProviderCatalog, RuntimeProviderState, canonical_provider_id, resolve_credential,
};
use meerai_common::secrets::{Credential, SecretStore};
use meerai_common::settings::{
    AppSettings, ContextSettings, ExternalDirAccess, ExternalDirSetting, find_project_root,
    load_project_settings, load_user_settings, merge_project_settings, save_user_settings,
};
use meerai_common::workspace_tools::load_workspace_custom_tools;
use meerai_core::{PermissionAction, Toolset};
use meerai_mcp::McpRegistry;
use meerai_policy::{
    ActionSelector, ApprovalMode, DirAccessLevel, DirPermissionRule, Effect, PermissionRule,
    ToolPermissionRule, parse_approval_mode,
};
use meerai_session::{Session, SessionConfig, SessionId};
use meerai_skills::{LoopToolset, SkillToolset, new_loop_handle};
use meerai_store::{
    HubAgentCapabilities, HubAgentRole, HubDirAccess, HubDirPermission, HubPermissionLevel,
    HubToolProfile, MemoryScope, Store,
};
use meerai_tools::search_as_code::ScriptRuntime;
use meerai_tools::{CodeTools, ExecutionWorld, LspToolset, RepoMapToolset, SearchAsCodeToolset};

use crate::custom_tools::CustomWorkspaceToolset;
use crate::mcp_auth::{
    LiveMcpToolset, McpAuthRuntime, McpAuthService, McpAuthToolset, McpSearchToolset,
    canonical_path_buf,
};
use crate::toolsets::{
    AllowlistToolset, CapabilityToolsToolset, DisabledToolsToolset, EngineAcpSpawner,
    StudioMcpScriptAccess, StudioMcpScriptTarget, StudioMcpShellGuardToolset, build_policy,
    build_workspace_toolsets_for_profile_with_network, extract_mcp_script_targets, last_loop_state,
    matches_tool_pattern, parse_allowed_tools, tighten_only_rules,
};

#[cfg(feature = "host")]
mod opener;

pub const FALLBACK_PROVIDER: &str = "opencode-go";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineStudioToolProfile {
    Readonly,
    ReadonlySubagent,
    Coordinator,
    Creative,
    Full,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EngineStudioPolicy {
    pub project_id: String,
    pub role_id: String,
    pub tool_profile: EngineStudioToolProfile,
    pub approval_mode: ApprovalMode,
    pub mcp_servers: Vec<String>,
    pub ask_mcp_servers: Vec<String>,
    pub max_cost_usd: Option<f64>,
    pub allow_custom_workspace_tools: bool,
    pub read_only_drift: meerai_agents::ReadOnlyDriftPolicy,
    pub extra_roots: Vec<DirPermissionRule>,
}

pub struct StudioSubagentConfig {
    pub custom_agents: Vec<AgentDefinition>,
    pub tier_models: BTreeMap<String, String>,
    pub default_max_cost_usd: Option<f64>,
    pub cost_reporter: Option<meerai_agents::SubagentCostReporter>,
}

pub type HubToolsetFactory =
    Arc<dyn Fn(&str, Option<&str>) -> Option<Box<dyn Toolset>> + Send + Sync>;
pub type StudioToolsetFactory = Arc<
    dyn Fn(&str, &str, EngineStudioToolProfile, &Path) -> Option<Box<dyn Toolset>> + Send + Sync,
>;
pub type StudioToolsetSlot = Arc<std::sync::OnceLock<StudioToolsetFactory>>;
pub type StudioSubagentProviderFactory =
    Arc<dyn Fn(&str, &str) -> Option<StudioSubagentConfig> + Send + Sync>;
pub type StudioSubagentProviderSlot = Arc<std::sync::OnceLock<StudioSubagentProviderFactory>>;
pub type StudioEnvResolverFactory =
    Arc<dyn Fn(&str) -> Option<meerai_tools::SharedEnvResolver> + Send + Sync>;
pub type StudioEnvResolverSlot = Arc<std::sync::OnceLock<StudioEnvResolverFactory>>;
pub type StudioNetworkResolverFactory =
    Arc<dyn Fn(&str) -> Option<meerai_tools::SharedNetworkPolicyResolver> + Send + Sync>;
pub type StudioNetworkResolverSlot = Arc<std::sync::OnceLock<StudioNetworkResolverFactory>>;
pub type HubEnvResolverFactory =
    Arc<dyn Fn(&str) -> Option<meerai_tools::SharedEnvResolver> + Send + Sync>;
pub type HubNetworkResolverFactory =
    Arc<dyn Fn(&str) -> Option<meerai_tools::SharedNetworkPolicyResolver> + Send + Sync>;
pub type HubSecretValuesFactory =
    Arc<dyn Fn(&str) -> Option<meerai_agents::SecretValuesProvider> + Send + Sync>;

pub fn non_empty_env(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn pick_model(
    cli_model: Option<&str>,
    env_model: Option<&str>,
    agent_model: Option<&str>,
    configured_model: Option<&str>,
) -> Option<String> {
    [cli_model, env_model, agent_model, configured_model]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|candidate| !candidate.is_empty())
        .map(str::to_string)
}

pub fn resolve_approval_mode(flag: Option<&str>, configured: Option<&str>) -> Result<ApprovalMode> {
    if let Some(raw) = flag {
        return parse_approval_mode(raw).ok_or_else(|| {
            anyhow::anyhow!("invalid --mode value '{raw}': expected plan, ask, auto")
        });
    }
    match configured {
        Some(raw) => parse_approval_mode(raw).ok_or_else(|| {
            anyhow::anyhow!(
                "invalid approval_mode '{raw}' in settings.yml: expected plan, ask, auto"
            )
        }),
        None => Ok(ApprovalMode::Ask),
    }
}

pub fn split_session_model(
    catalog: &ProviderCatalog,
    current_provider: &str,
    raw: &str,
) -> (String, String) {
    if let Some((prefix, model)) = raw.split_once("::") {
        let provider = catalog
            .provider(prefix)
            .map(|provider| provider.id.clone())
            .or_else(|| {
                catalog
                    .providers()
                    .iter()
                    .find(|provider| provider.adapter == prefix)
                    .map(|provider| provider.id.clone())
            })
            .unwrap_or_else(|| current_provider.to_string());
        return (provider, model.trim().to_string());
    }
    (current_provider.to_string(), raw.to_string())
}

pub fn resolve_session_model(
    catalog: Option<&ProviderCatalog>,
    runtime_provider: &str,
    settings: &AppSettings,
    default_provider: &str,
    default_model: &str,
    meta_provider: Option<&str>,
    meta_model: Option<&str>,
) -> (String, String) {
    let pinned = meta_provider
        .map(str::trim)
        .filter(|provider| !provider.is_empty())
        .map(canonical_provider_id)
        .filter(|provider| catalog.is_none_or(|catalog| catalog.provider(provider).is_some()));
    let use_pinned = pinned.is_some();
    let provider = pinned.unwrap_or_else(|| runtime_provider.to_string());

    if let Some(raw) = meta_model.map(str::trim).filter(|model| !model.is_empty()) {
        if use_pinned {
            let bare = raw
                .split_once("::")
                .map(|(_, model)| model.trim())
                .unwrap_or(raw);
            return (provider, bare.to_string());
        }
        if let Some(catalog) = catalog {
            return split_session_model(catalog, &provider, raw);
        }
        if let Some((prefix, model)) = raw.split_once("::") {
            return (canonical_provider_id(prefix), model.trim().to_string());
        }
        return (provider, raw.to_string());
    }

    let fallback = (provider == default_provider && !default_model.trim().is_empty())
        .then(|| default_model.to_string())
        .or_else(|| settings.provider_model(&provider).map(str::to_string))
        .or_else(|| catalog.and_then(|catalog| catalog.default_model_for_provider(&provider)))
        .unwrap_or_default();
    (provider, fallback)
}

pub fn open_browser(url: &str) -> io::Result<()> {
    #[cfg(feature = "host")]
    {
        meerai_host::open_external_url(url)
    }
    #[cfg(not(feature = "host"))]
    {
        let trimmed = url.trim();
        if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "external URL must use http:// or https://",
            ));
        }
        #[cfg(target_os = "macos")]
        let mut command = {
            let mut command = std::process::Command::new("open");
            command.arg(trimmed);
            command
        };
        #[cfg(target_os = "windows")]
        let mut command = {
            let mut command = std::process::Command::new("cmd");
            command.args(["/C", "start", ""]).arg(trimmed);
            command
        };
        #[cfg(all(unix, not(target_os = "macos")))]
        let mut command = {
            let mut command = std::process::Command::new("xdg-open");
            command.arg(trimmed);
            command
        };
        let mut child = command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

pub struct SessionHost {
    pub paths: RuntimePaths,
    pub workspace_root: PathBuf,
    pub session_config: SessionConfig,
    pub runtime: Arc<RwLock<RuntimeProviderState>>,
    pub secrets: Arc<dyn SecretStore>,
    pub settings: AppSettings,
    pub user_settings: Mutex<AppSettings>,
    pub streamer: Arc<dyn ChatStreamer>,
    pub approval_mode: ApprovalMode,
    pub execution_world: Arc<dyn ExecutionWorld>,
    pub sensitive_env_vars: Vec<String>,
    pub hooks: Arc<HookEngine>,
    pub custom_agents: Vec<AgentDefinition>,
    pub skill_catalog: Arc<Vec<SkillDefinition>>,
    pub base_system: String,
    pub launch_system: String,
    pub launch_definitions: String,
    pub script_runtime: Option<ScriptRuntime>,
    pub default_provider: String,
    pub default_model: String,
    pub mcp: Arc<tokio::sync::Mutex<BTreeMap<PathBuf, McpRegistry>>>,
    pub mcp_runtime: Arc<McpAuthRuntime>,
    pub shared_routing: Option<Arc<RoutingCoordinator>>,
    pub hub_toolset_factory: Option<HubToolsetFactory>,
    pub studio_toolset_slot: Option<StudioToolsetSlot>,
    pub studio_subagent_provider_slot: Option<StudioSubagentProviderSlot>,
    pub studio_env_resolver_slot: Option<StudioEnvResolverSlot>,
    pub studio_network_resolver_slot: Option<StudioNetworkResolverSlot>,
    pub hub_env_resolver_factory: Option<HubEnvResolverFactory>,
    pub hub_network_resolver_factory: Option<HubNetworkResolverFactory>,
    pub hub_secret_values_factory: Option<HubSecretValuesFactory>,
    pub local_models: Arc<crate::runtime::SharedLocalModels>,
    pub probed_load_states: Mutex<
        std::collections::HashMap<(String, String), meerai_common::providers::ModelLoadState>,
    >,
}

impl SessionHost {
    pub fn store(&self) -> Result<Store> {
        self.paths.open_store()
    }

    pub fn lock_user_settings(&self) -> MutexGuard<'_, AppSettings> {
        self.user_settings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn user_settings_snapshot(&self) -> AppSettings {
        self.store()
            .ok()
            .and_then(|store| load_user_settings(&store).ok())
            .unwrap_or_else(|| self.lock_user_settings().clone())
    }

    pub fn persist_user_settings(&self, user: &AppSettings) -> Result<()> {
        let store = self.store()?;
        save_user_settings(&store, user)
    }

    pub async fn project_root_for_session(&self, id: Option<&SessionId>) -> PathBuf {
        let workspace = match id {
            Some(id) => match Session::stored_meta(&self.session_config, id).await {
                Ok(meta) => meta.cwd,
                Err(_) => self.workspace_root.clone(),
            },
            None => self.workspace_root.clone(),
        };
        find_project_root(&workspace)
    }

    pub fn settings_for(&self, workspace: &Path) -> AppSettings {
        let user = self.user_settings_snapshot();
        let mut merged = user.clone();
        let project_root = find_project_root(workspace);
        if let Ok(Some(project)) = load_project_settings(&project_root) {
            merged = merge_project_settings(user, project).0;
        }
        merged
    }

    pub fn memory_prompt_block_for(
        &self,
        memory_root: &Path,
        context: Option<&ContextSettings>,
    ) -> Option<String> {
        self.memory_prompt_block_in_scope(memory_root, &MemoryScope::Workspace, context)
    }

    pub fn memory_prompt_block_in_scope(
        &self,
        memory_root: &Path,
        scope: &MemoryScope,
        context: Option<&ContextSettings>,
    ) -> Option<String> {
        let bytes = context
            .and_then(|context| context.memory_prompt_bytes)
            .unwrap_or(meerai_store::DEFAULT_MEMORY_PROMPT_BYTES as u64)
            as usize;
        self.store()
            .ok()
            .and_then(|store| load_memory_prompt_in_scope(&store, memory_root, scope, bytes))
    }

    pub fn memory_prompt_block(&self, context: Option<&ContextSettings>) -> Option<String> {
        let project_root = find_project_root(&self.workspace_root);
        self.memory_prompt_block_for(&project_root, context)
    }

    pub async fn compose_session_system(
        &self,
        workspace_root: &Path,
        memory_root: Option<&Path>,
        context: Option<&ContextSettings>,
        include_launch_definitions: bool,
    ) -> String {
        self.compose_session_system_in_scope(
            workspace_root,
            memory_root,
            &MemoryScope::Workspace,
            context,
            include_launch_definitions,
        )
        .await
    }

    pub async fn compose_session_system_in_scope(
        &self,
        workspace_root: &Path,
        memory_root: Option<&Path>,
        memory_scope: &MemoryScope,
        context: Option<&ContextSettings>,
        include_launch_definitions: bool,
    ) -> String {
        if !self
            .base_system
            .starts_with(meerai_agents::prompt::BASE_SYSTEM_PROMPT)
        {
            return self.base_system.clone();
        }
        let memory_block = memory_root
            .and_then(|root| self.memory_prompt_block_in_scope(root, memory_scope, context));
        let composed = meerai_agents::prompt::compose_system_prompt_with_memory(
            &self.launch_system,
            workspace_root,
            memory_block.as_deref(),
        )
        .await;
        let mut system = meerai_agents::prompt::append_script_guidance(
            composed,
            self.script_runtime.map(ScriptRuntime::program),
        );
        if include_launch_definitions && !self.launch_definitions.is_empty() {
            system.push_str(&self.launch_definitions);
        }
        system
    }

    pub fn resolve_session_provider_model(
        &self,
        meta_provider: Option<&str>,
        meta_model: Option<&str>,
    ) -> (String, String) {
        let user = self.lock_user_settings().clone();
        let mut effective_settings = self.settings.clone();
        if user.active_provider.is_some() {
            effective_settings.active_provider = user.active_provider.clone();
        }
        if user.active_model.is_some() {
            effective_settings.active_model = user.active_model.clone();
        }
        for (provider_id, entry) in &user.providers {
            effective_settings
                .providers
                .insert(provider_id.clone(), entry.clone());
        }
        let live_default_provider = user
            .active_provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(canonical_provider_id)
            .unwrap_or_else(|| self.default_provider.clone());
        let live_default_model = user
            .active_model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                if live_default_provider == self.default_provider {
                    self.default_model.clone()
                } else {
                    String::new()
                }
            });
        let (catalog, runtime_provider) = {
            let rt = self
                .runtime
                .read()
                .ok()
                .map(|rt| (rt.catalog.clone(), rt.active_provider.clone()));
            match rt {
                Some((catalog, provider)) => (Some(catalog), provider),
                None => (None, live_default_provider.clone()),
            }
        };
        resolve_session_model(
            catalog.as_ref(),
            &runtime_provider,
            &effective_settings,
            &live_default_provider,
            &live_default_model,
            meta_provider,
            meta_model,
        )
    }

    pub fn resolve_hub_agent_provider_model(
        &self,
        agent_id: &str,
        fallback_provider: Option<&str>,
        fallback_model: Option<&str>,
    ) -> (String, String) {
        let store = self.store().ok();
        let hub_agent = store
            .as_ref()
            .and_then(|store| store.hub().get_agent(agent_id).ok().flatten());
        let hub_workspace = store.as_ref().and_then(|store| {
            hub_agent.as_ref().and_then(|agent| {
                store
                    .hub()
                    .get_workspace_by_path(&agent.workspace)
                    .ok()
                    .flatten()
            })
        });
        let agent_provider = hub_agent
            .as_ref()
            .and_then(|a| a.provider.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let ws_provider = hub_workspace
            .as_ref()
            .and_then(|w| w.orchestrator_provider.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let pref_provider = agent_provider.or(ws_provider).or(fallback_provider);

        let agent_model = hub_agent
            .as_ref()
            .and_then(|a| a.model.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let ws_model = hub_workspace
            .as_ref()
            .and_then(|w| w.orchestrator_model.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .filter(|_| agent_provider.is_none() || agent_provider == ws_provider);
        let safe_fallback_model = fallback_model
            .filter(|_| pref_provider.is_none() || pref_provider == fallback_provider);
        let pref_model = agent_model.or(ws_model).or(safe_fallback_model);
        self.resolve_session_provider_model(pref_provider, pref_model)
    }

    pub fn resolve_hub_agent_sampling(&self, agent_id: &str) -> (Option<String>, Option<f32>) {
        let store = self.store().ok();
        let hub_agent = store
            .as_ref()
            .and_then(|store| store.hub().get_agent(agent_id).ok().flatten());
        let hub_workspace = store.as_ref().and_then(|store| {
            hub_agent.as_ref().and_then(|agent| {
                store
                    .hub()
                    .get_workspace_by_path(&agent.workspace)
                    .ok()
                    .flatten()
            })
        });
        let effort = hub_agent
            .as_ref()
            .and_then(|a| a.effort.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                hub_workspace
                    .as_ref()
                    .and_then(|w| w.default_effort.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
            });
        let temperature = hub_agent
            .as_ref()
            .and_then(|a| a.temperature)
            .or_else(|| hub_workspace.as_ref().and_then(|w| w.default_temperature));
        (effort, temperature)
    }

    pub async fn build_agent(
        &self,
        session: Session,
        provider: &str,
        model: &str,
        system: String,
        approval_mode: ApprovalMode,
    ) -> Result<MultiTurnAgent> {
        self.build_agent_with_options(
            session,
            provider,
            model,
            system,
            false,
            approval_mode,
            None,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn build_agent_with_options(
        &self,
        session: Session,
        provider: &str,
        model: &str,
        system: String,
        read_only: bool,
        approval_mode: ApprovalMode,
        agent_id: Option<String>,
        max_turn_secs_override: Option<u64>,
    ) -> Result<MultiTurnAgent> {
        self.build_agent_with_studio_policy(
            session,
            provider,
            model,
            system,
            read_only,
            approval_mode,
            agent_id,
            max_turn_secs_override,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn build_agent_with_studio_policy(
        &self,
        session: Session,
        provider: &str,
        model: &str,
        system: String,
        read_only: bool,
        approval_mode: ApprovalMode,
        agent_id: Option<String>,
        max_turn_secs_override: Option<u64>,
        studio_policy: Option<EngineStudioPolicy>,
    ) -> Result<MultiTurnAgent> {
        let shared_store = if agent_id.is_some() {
            Some(self.store()?)
        } else {
            self.store().ok()
        };
        let hub_agent = match (agent_id.as_deref(), shared_store.as_ref()) {
            (Some(id), Some(store)) => Some(
                store
                    .hub()
                    .get_agent(id)?
                    .ok_or_else(|| anyhow::anyhow!("hub agent {id} not found"))?,
            ),
            _ => None,
        };
        let is_hub_agent = hub_agent.is_some();
        let is_studio_session = studio_policy.is_some();
        let is_studio_coordinator = studio_policy
            .as_ref()
            .is_some_and(|s| s.tool_profile == EngineStudioToolProfile::Coordinator);
        let studio_allows_mcp_in_readonly = studio_policy.as_ref().is_some_and(|s| {
            matches!(
                s.tool_profile,
                EngineStudioToolProfile::Readonly
                    | EngineStudioToolProfile::ReadonlySubagent
                    | EngineStudioToolProfile::Coordinator
            ) && !s.mcp_servers.is_empty()
                && s.approval_mode != ApprovalMode::Plan
        });
        let is_hub_worker = hub_agent
            .as_ref()
            .is_some_and(|agent| agent.role == HubAgentRole::Worker);
        let hub_workspace = hub_agent.as_ref().and_then(|agent| {
            shared_store
                .as_ref()
                .and_then(|store| store.hub().get_workspace_by_path(&agent.workspace).ok())
                .flatten()
        });
        let hub_orchestrator = if is_hub_worker {
            hub_agent.as_ref().and_then(|agent| {
                shared_store
                    .as_ref()
                    .and_then(|store| {
                        store
                            .hub()
                            .active_orchestrator_for_workspace(&agent.workspace)
                            .ok()
                    })
                    .flatten()
            })
        } else {
            None
        };
        let tool_profile = if let Some(studio) = &studio_policy {
            Some(match studio.tool_profile {
                EngineStudioToolProfile::Readonly
                | EngineStudioToolProfile::ReadonlySubagent
                | EngineStudioToolProfile::Coordinator => HubToolProfile::Readonly,
                EngineStudioToolProfile::Creative | EngineStudioToolProfile::Full => {
                    HubToolProfile::Full
                }
            })
        } else {
            hub_agent.as_ref().map(|agent| {
                if let Some(orch) = &hub_orchestrator {
                    clamp_tool_profile_rank(agent.tool_profile, orch.tool_profile)
                } else {
                    agent.tool_profile
                }
            })
        };
        let is_readonly_profile = matches!(tool_profile, Some(HubToolProfile::Readonly));
        let effective_read_only = read_only;
        let structurally_read_only = effective_read_only || is_readonly_profile;
        let worker_memory_scope = hub_agent
            .as_ref()
            .filter(|agent| agent.role == HubAgentRole::Worker)
            .and_then(|agent| agent.worker_type.as_deref())
            .and_then(|wt| MemoryScope::worker_type(wt).ok())
            .unwrap_or(MemoryScope::Workspace);
        let mode = if effective_read_only {
            ApprovalMode::Plan
        } else if let Some(studio) = &studio_policy {
            studio.approval_mode
        } else if let Some(agent) = &hub_agent {
            if agent.role == HubAgentRole::Orchestrator {
                ApprovalMode::Auto
            } else {
                let parsed = parse_approval_mode(&agent.approval_mode).ok_or_else(|| {
                    anyhow::anyhow!("invalid approval mode for hub agent {}", agent.id)
                })?;
                if let Some(orch) = &hub_orchestrator {
                    let ceiling =
                        parse_approval_mode(&orch.approval_mode).unwrap_or(ApprovalMode::Auto);
                    clamp_approval_mode_rank(parsed, ceiling)
                } else {
                    parsed
                }
            }
        } else {
            approval_mode
        };
        let effective_caps: Option<HubAgentCapabilities> = if let Some(studio) = &studio_policy {
            let has_wildcard = studio.mcp_servers.iter().any(|s| s == "*");
            let mcp_servers = if has_wildcard {
                let mut grants = vec![meerai_store::HubMcpGrant {
                    server: "*".to_string(),
                    permission: if studio.approval_mode == ApprovalMode::Auto {
                        HubPermissionLevel::Allow
                    } else {
                        HubPermissionLevel::Ask
                    },
                }];
                for s in &studio.ask_mcp_servers {
                    if s != "*" {
                        grants.push(meerai_store::HubMcpGrant {
                            server: s.clone(),
                            permission: HubPermissionLevel::Ask,
                        });
                    }
                }
                grants
            } else {
                studio
                    .mcp_servers
                    .iter()
                    .map(|s| meerai_store::HubMcpGrant {
                        server: s.clone(),
                        permission: if studio.approval_mode == ApprovalMode::Auto
                            && !studio.ask_mcp_servers.contains(s)
                        {
                            HubPermissionLevel::Allow
                        } else {
                            HubPermissionLevel::Ask
                        },
                    })
                    .collect()
            };
            Some(HubAgentCapabilities {
                mcp_servers,
                ..Default::default()
            })
        } else {
            hub_agent.as_ref().and_then(|agent| {
                #[cfg(feature = "hub")]
                if let Some(orch) = &hub_orchestrator {
                    let ws_dirs = hub_workspace
                        .as_ref()
                        .map(|ws| ws.dirs.as_slice())
                        .unwrap_or(&[]);
                    let effective_profile = tool_profile.unwrap_or(agent.tool_profile);
                    let effective_mode = match mode {
                        ApprovalMode::Plan => "plan",
                        ApprovalMode::Ask => "ask",
                        ApprovalMode::Auto => "auto",
                    };
                    let ws_net = hub_workspace
                        .as_ref()
                        .and_then(|ws| ws.network_policy.clone());
                    if let Some(req) = agent.capabilities.as_ref().or(orch.capabilities.as_ref()) {
                        return Some(
                            meerai_hub::clamp_worker_capabilities_with_workspace_network(
                                req,
                                orch,
                                ws_dirs,
                                ws_net,
                                effective_profile,
                                effective_mode,
                            ),
                        );
                    }
                }
                agent.capabilities.clone()
            })
        };
        let session_meta = session.meta();
        let workspace_root = session_meta.cwd.clone();
        let policy_project_root = hub_agent
            .as_ref()
            .map(|agent| PathBuf::from(&agent.workspace))
            .unwrap_or_else(|| find_project_root(&workspace_root));
        let settings = self.settings_for(&policy_project_root);
        let mut policy = build_policy(mode, settings.permissions.as_ref(), &workspace_root)?
            .with_session_artifact_owner(session.id().as_str());
        let cap_dirs = effective_caps
            .as_ref()
            .filter(|caps| !caps.working_dirs.is_empty())
            .map(|caps| caps.working_dirs.as_slice());
        if let Some(grants) = cap_dirs {
            let extra: Vec<PathBuf> = grants
                .iter()
                .filter(|grant| grant.permission != HubDirAccess::None)
                .map(|grant| PathBuf::from(&grant.path))
                .filter(|root| root != &workspace_root)
                .collect();
            if !extra.is_empty() {
                policy = policy.with_extra_workspace_roots(extra);
            }
            let mut dir_rules: Vec<DirPermissionRule> = grants
                .iter()
                .map(|grant| DirPermissionRule {
                    path: PathBuf::from(&grant.path),
                    level: match grant.permission {
                        HubDirAccess::None => DirAccessLevel::None,
                        HubDirAccess::Read => DirAccessLevel::Read,
                        HubDirAccess::ReadWrite => {
                            if structurally_read_only {
                                DirAccessLevel::Read
                            } else {
                                DirAccessLevel::ReadWrite
                            }
                        }
                    },
                })
                .collect();
            if let Some(dir) = session.dir() {
                dir_rules.push(DirPermissionRule {
                    path: dir.to_path_buf(),
                    level: DirAccessLevel::Read,
                });
            }
            policy = policy.with_dir_rules(dir_rules);
        } else if let Some(workspace) = &hub_workspace {
            let extra_roots: Vec<DirPermissionRule> = workspace
                .dirs
                .iter()
                .filter_map(|dir| {
                    let root = PathBuf::from(&dir.path);
                    if root == workspace_root {
                        return None;
                    }
                    let level =
                        if !structurally_read_only && dir.permission == HubDirPermission::Edit {
                            DirAccessLevel::ReadWrite
                        } else {
                            DirAccessLevel::Read
                        };
                    Some(DirPermissionRule { path: root, level })
                })
                .collect();
            if !extra_roots.is_empty() {
                policy = policy.with_extra_roots(extra_roots);
            }
        }
        let agent_external_dirs = if !is_hub_agent && !is_studio_session {
            let mut combined = settings.external_dirs.clone();
            combined.extend(self.settings.external_dirs.clone());
            resolve_configured_external_dirs(&combined, &workspace_root)
        } else {
            Vec::new()
        };
        if !agent_external_dirs.is_empty() {
            let extra_roots: Vec<DirPermissionRule> = agent_external_dirs
                .iter()
                .map(|(root, access)| DirPermissionRule {
                    path: root.clone(),
                    level: if !structurally_read_only && *access == ExternalDirAccess::ReadWrite {
                        DirAccessLevel::ReadWrite
                    } else {
                        DirAccessLevel::Read
                    },
                })
                .collect();
            policy = policy.with_extra_roots(extra_roots);
        }

        let ws_catalog = (is_hub_agent || is_studio_session)
            .then(|| load_workspace_only_definitions(&policy_project_root));
        let mut system = system;
        let mut agent_rules = Vec::new();
        let mut capability_allows = Vec::new();
        if let Some(agent) = &hub_agent {
            #[cfg(feature = "hub")]
            if agent.role == HubAgentRole::Orchestrator {
                if !system.is_empty() {
                    system.push_str("\n\n");
                }
                system.push_str(&meerai_hub::orchestrator_instructions(Path::new(
                    &agent.workspace,
                )));
                system.push_str("\n\n");
                system.push_str(meerai_core::prompt::ORCHESTRATOR_CONNECTOR_CONTRACT);
            }
            if let (Some(def_id), Some(catalog)) =
                (agent.agent_definition.as_deref(), ws_catalog.as_ref())
                && let Some(def) = catalog.agents.iter().find(|entry| entry.id == def_id)
            {
                if !def.prompt.trim().is_empty() {
                    if !system.is_empty() {
                        system.push_str("\n\n");
                    }
                    system.push_str(def.prompt.trim());
                }
                agent_rules.extend(
                    def.permissions
                        .iter()
                        .filter(|rule| rule.effect != Effect::Allow)
                        .cloned(),
                );
            }
            if let Some(inst) = agent
                .instructions
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if !system.is_empty() {
                    system.push_str("\n\n");
                }
                system.push_str(inst);
            }
            if let Some(perms) = agent.permissions_yaml.as_deref() {
                agent_rules.extend(tighten_only_rules(perms));
            }
        }
        let mut studio_clamped_extra_roots: Vec<DirPermissionRule> = Vec::new();
        if let Some(studio) = &studio_policy {
            studio_clamped_extra_roots = studio
                .extra_roots
                .iter()
                .filter(|rule| rule.level != DirAccessLevel::None && rule.path != workspace_root)
                .map(|rule| DirPermissionRule {
                    path: rule.path.clone(),
                    level: if (matches!(
                        studio.tool_profile,
                        EngineStudioToolProfile::Readonly
                            | EngineStudioToolProfile::ReadonlySubagent
                            | EngineStudioToolProfile::Coordinator
                    ) || studio.approval_mode == ApprovalMode::Plan
                        || structurally_read_only)
                        && rule.level == DirAccessLevel::ReadWrite
                    {
                        DirAccessLevel::Read
                    } else {
                        rule.level
                    },
                })
                .collect();
            if !studio_clamped_extra_roots.is_empty() {
                policy = policy.with_extra_roots(studio_clamped_extra_roots.clone());
            }
            let has_wildcard_mcp = studio.mcp_servers.iter().any(|s| s == "*");
            if !has_wildcard_mcp {
                agent_rules.push(PermissionRule {
                    action: ActionSelector::Action(PermissionAction::Mcp),
                    resource: "*/*".to_string(),
                    effect: Effect::Deny,
                });
                for server in &studio.mcp_servers {
                    if server != "*" {
                        let effect = if studio.approval_mode == ApprovalMode::Auto
                            && !studio.ask_mcp_servers.contains(server)
                        {
                            Effect::Allow
                        } else {
                            Effect::Ask
                        };
                        agent_rules.push(PermissionRule {
                            action: ActionSelector::Action(PermissionAction::Mcp),
                            resource: format!("{server}/*"),
                            effect,
                        });
                    }
                }
                if !studio.mcp_servers.is_empty() && studio.approval_mode != ApprovalMode::Plan {
                    let search_effect = if studio.approval_mode == ApprovalMode::Auto {
                        Effect::Allow
                    } else {
                        Effect::Ask
                    };
                    agent_rules.push(PermissionRule {
                        action: ActionSelector::Action(PermissionAction::Mcp),
                        resource: crate::mcp_auth::MCP_SEARCH_ALL_RESOURCE.to_string(),
                        effect: search_effect,
                    });
                }
            }
            let denied_tools: &[&str] = match studio.tool_profile {
                EngineStudioToolProfile::Readonly
                | EngineStudioToolProfile::ReadonlySubagent
                | EngineStudioToolProfile::Coordinator => &[
                    "code-write_file",
                    "code-edit_file",
                    "code-shell",
                    "sac-*",
                    "custom-*",
                ],
                EngineStudioToolProfile::Creative | EngineStudioToolProfile::Full => &[],
            };
            if !denied_tools.is_empty() {
                let tool_rules = denied_tools
                    .iter()
                    .map(|pat| ToolPermissionRule {
                        pattern: (*pat).to_string(),
                        effect: Effect::Deny,
                    })
                    .collect();
                policy = policy.with_tool_rules(tool_rules);
            }
        }
        if let Some(caps) = &effective_caps {
            let compiled = meerai_common::capabilities::compile_hub_capability_rules(caps);
            agent_rules.extend(compiled.agent_rules);
            capability_allows.extend(compiled.capability_allows);
            if !compiled.tool_rules.is_empty() {
                policy = policy.with_tool_rules(compiled.tool_rules);
            }
        }
        if !agent_rules.is_empty() {
            policy = policy.with_agent_rules(agent_rules);
        }
        if !capability_allows.is_empty() {
            policy = policy.with_capability_allows(capability_allows);
        }

        let effective_hooks = if is_hub_agent || is_studio_session {
            let user_hooks = self.user_settings_snapshot().hooks;
            let (entries, _) = load_hooks_for_run(
                self.paths.config_dir.as_deref(),
                &policy_project_root,
                user_hooks.as_ref(),
            );
            Arc::new(HookEngine::new(entries))
        } else {
            Arc::clone(&self.hooks)
        };
        let studio_subagent_config = studio_policy.as_ref().and_then(|studio| {
            self.studio_subagent_provider_slot
                .as_ref()
                .and_then(|s| s.get())
                .and_then(|f| f(&studio.project_id, &studio.role_id))
        });
        let (effective_skills, mut custom_agents) = if let Some(catalog) = ws_catalog {
            let mut skills = catalog.skills;
            #[cfg(feature = "studio")]
            if is_studio_session {
                meerai_studio::skills::merge_builtin_studio_skills_for_root(
                    &mut skills,
                    &policy_project_root,
                );
            }
            if self.paths.profile != meerai_common::profile::RuntimeProfile::Agent
                || is_hub_agent
                || is_studio_session
            {
                skills.retain(|skill| {
                    !(skill.source == meerai_common::definitions::DefinitionSource::Builtin
                        && skill.id == "local-model-setup")
                });
            }
            let agents = catalog
                .agents
                .into_iter()
                .filter(|agent| {
                    agent.enabled && !settings.disabled_subagents.iter().any(|d| d == &agent.id)
                })
                .collect();
            (Arc::new(skills), agents)
        } else if self.paths.profile != meerai_common::profile::RuntimeProfile::Agent
            || is_hub_agent
            || is_studio_session
        {
            let filtered: Vec<_> = self
                .skill_catalog
                .iter()
                .filter(|skill| {
                    !(skill.source == meerai_common::definitions::DefinitionSource::Builtin
                        && skill.id == "local-model-setup")
                })
                .cloned()
                .collect();
            (Arc::new(filtered), self.custom_agents.clone())
        } else {
            (Arc::clone(&self.skill_catalog), self.custom_agents.clone())
        };
        if let Some(cfg) = &studio_subagent_config {
            for agent in &cfg.custom_agents {
                if !settings.disabled_subagents.iter().any(|d| d == &agent.id)
                    && !custom_agents.iter().any(|existing| existing.id == agent.id)
                {
                    custom_agents.push(agent.clone());
                }
            }
        }
        if (is_hub_agent || is_studio_session)
            && let Some(index) = meerai_agents::prompt::skill_index(&effective_skills)
        {
            if !system.is_empty() {
                system.push_str("\n\n");
            }
            system.push_str(&index);
        }

        let (readable_roots, writable_roots) = if let Some(grants) = cap_dirs {
            let mut readable = Vec::new();
            let mut writable = Vec::new();
            if let Some(dir) = session.dir() {
                readable.push(dir.to_path_buf());
            }
            for grant in grants {
                let root = PathBuf::from(&grant.path);
                if grant.permission != HubDirAccess::None && !readable.contains(&root) {
                    readable.push(root.clone());
                }
                if !structurally_read_only
                    && grant.permission == HubDirAccess::ReadWrite
                    && !writable.contains(&root)
                {
                    writable.push(root);
                }
            }
            (readable, writable)
        } else {
            let mut readable = vec![workspace_root.clone()];
            let mut writable = if structurally_read_only {
                Vec::new()
            } else {
                vec![workspace_root.clone()]
            };
            if let Some(dir) = session.dir() {
                readable.push(dir.to_path_buf());
            }
            if let Some(workspace) = &hub_workspace {
                for dir in &workspace.dirs {
                    let root = PathBuf::from(&dir.path);
                    if root == workspace_root {
                        continue;
                    }
                    if !readable.contains(&root) {
                        readable.push(root.clone());
                    }
                    if !structurally_read_only
                        && dir.permission == HubDirPermission::Edit
                        && !writable.contains(&root)
                    {
                        writable.push(root);
                    }
                }
            }
            for (root, access) in &agent_external_dirs {
                if !readable.contains(root) {
                    readable.push(root.clone());
                }
                if !structurally_read_only
                    && *access == ExternalDirAccess::ReadWrite
                    && !writable.contains(root)
                {
                    writable.push(root.clone());
                }
            }
            for rule in &studio_clamped_extra_roots {
                if rule.level != DirAccessLevel::None && !readable.contains(&rule.path) {
                    readable.push(rule.path.clone());
                }
                if !structurally_read_only
                    && rule.level == DirAccessLevel::ReadWrite
                    && !writable.contains(&rule.path)
                {
                    writable.push(rule.path.clone());
                }
            }
            (readable, writable)
        };

        let external_dir_notes: Vec<String> = if is_hub_worker || !agent_external_dirs.is_empty() {
            let session_dir = session.dir().map(Path::to_path_buf);
            readable_roots
                .iter()
                .filter(|root| {
                    *root != &workspace_root && session_dir.as_ref().is_none_or(|sd| *root != sd)
                })
                .map(|root| {
                    let access = if writable_roots.contains(root) {
                        "read/write"
                    } else {
                        "read-only"
                    };
                    format!("- {} ({access})", root.display())
                })
                .collect()
        } else {
            Vec::new()
        };
        if !external_dir_notes.is_empty() {
            if !system.is_empty() {
                system.push_str("\n\n");
            }
            system.push_str(
                "External working directories (outside the workspace root; use for work, storing data, and saving, reusing, or cleaning up temporary scripts):\n",
            );
            system.push_str(&external_dir_notes.join("\n"));
        }

        let require_for_shell = settings
            .sandbox
            .as_ref()
            .and_then(|sandbox| sandbox.require_for_shell)
            .unwrap_or(false);
        let require_for_scripts = settings
            .sandbox
            .as_ref()
            .and_then(|sandbox| sandbox.require_for_scripts)
            .unwrap_or(false);
        let strict_env = settings
            .sandbox
            .as_ref()
            .and_then(|sandbox| sandbox.strict_env)
            .unwrap_or(false);
        let settings_network = settings
            .sandbox
            .as_ref()
            .and_then(|sandbox| sandbox.network.as_ref())
            .map(meerai_common::settings::SandboxNetworkSettings::effective_policy);
        let network_policy = if structurally_read_only || mode == ApprovalMode::Plan {
            meerai_tools::NetworkPolicy::Deny
        } else if is_hub_agent {
            let mut resolved = effective_caps
                .as_ref()
                .and_then(|caps| caps.network.as_ref())
                .or_else(|| {
                    hub_workspace
                        .as_ref()
                        .and_then(|ws| ws.network_policy.as_ref())
                })
                .map(meerai_store::HubNetworkPolicy::to_network_policy)
                .unwrap_or_else(|| {
                    meerai_store::HubNetworkPolicy::default_trusted().to_network_policy()
                });
            if let Some(ws_net) = hub_workspace
                .as_ref()
                .and_then(|ws| ws.network_policy.as_ref())
            {
                resolved = resolved.narrow(&ws_net.to_network_policy());
            }
            if let Some(orch) = &hub_orchestrator
                && let Some(orch_net) = orch.capabilities.as_ref().and_then(|c| c.network.as_ref())
            {
                resolved = resolved.narrow(&orch_net.to_network_policy());
            }
            if let Some(settings_net) = &settings_network {
                resolved = resolved.narrow(settings_net);
            }
            resolved
        } else {
            settings_network
                .clone()
                .unwrap_or(meerai_tools::NetworkPolicy::Deny)
        };

        let custom_writable_roots = writable_roots.clone();
        let hub_env_resolver = agent_id
            .as_deref()
            .and_then(|aid| self.hub_env_resolver_factory.as_ref().and_then(|f| f(aid)));
        let hub_network_resolver =
            if is_hub_agent && !structurally_read_only && mode != ApprovalMode::Plan {
                agent_id.as_deref().and_then(|aid| {
                    let resolver = self
                        .hub_network_resolver_factory
                        .as_ref()
                        .and_then(|f| f(aid))?;
                    Some(match settings_network.clone() {
                        Some(settings_net) => {
                            meerai_tools::SharedNetworkPolicyResolver::new(move || {
                                resolver.resolve().narrow(&settings_net)
                            })
                        }
                        None => resolver,
                    })
                })
            } else {
                None
            };
        let studio_env_resolver = studio_policy.as_ref().and_then(|studio| {
            self.studio_env_resolver_slot
                .as_ref()
                .and_then(|s| s.get())
                .and_then(|f| f(&studio.project_id))
        });
        let studio_network_resolver = if let Some(studio) = &studio_policy
            && (!structurally_read_only || is_studio_coordinator)
            && mode != ApprovalMode::Plan
        {
            self.studio_network_resolver_slot
                .as_ref()
                .and_then(|s| s.get())
                .and_then(|f| f(&studio.project_id))
                .map(|resolver| match settings_network.clone() {
                    Some(settings_net) => {
                        meerai_tools::SharedNetworkPolicyResolver::new(move || {
                            resolver.resolve().narrow(&settings_net)
                        })
                    }
                    None => resolver,
                })
        } else {
            None
        };
        let effective_env_resolver = hub_env_resolver.clone().or(studio_env_resolver.clone());
        let effective_network_resolver = hub_network_resolver
            .clone()
            .or(studio_network_resolver.clone());
        let mut code_tools = CodeTools::new(workspace_root.clone())
            .with_writable_roots(writable_roots)
            .with_readable_roots(readable_roots.clone())
            .with_sensitive_env_vars(self.sensitive_env_vars.clone())
            .with_execution_world(self.execution_world.clone())
            .with_require_sandbox(require_for_shell)
            .with_strict_env(strict_env)
            .with_network_policy(network_policy.clone());
        if let Some(resolver) = effective_env_resolver.clone() {
            code_tools = code_tools.with_env_resolver(resolver);
        }
        if let Some(resolver) = effective_network_resolver.clone() {
            code_tools = code_tools.with_network_policy_resolver(resolver);
        }
        let repo_map =
            RepoMapToolset::new(workspace_root.clone()).with_readable_roots(readable_roots.clone());
        let lsp = LspToolset::new(workspace_root.clone()).with_readable_roots(readable_roots);
        let mut sac = SearchAsCodeToolset::new(workspace_root.clone())
            .with_sensitive_env_vars(self.sensitive_env_vars.clone())
            .with_execution_world(self.execution_world.clone())
            .with_require_sandbox(require_for_scripts)
            .with_strict_env(strict_env)
            .with_network_policy(network_policy.clone());
        if let Some(resolver) = effective_env_resolver.clone() {
            sac = sac.with_env_resolver(resolver);
        }
        if let Some(resolver) = effective_network_resolver.clone() {
            sac = sac.with_network_policy_resolver(resolver);
        }
        if let Some(runtime) = self.script_runtime {
            sac = sac.with_runtime(runtime);
        }
        let web_escalation_profile = if is_studio_session {
            meerai_tools::WebEscalationProfile::Studio
        } else if is_hub_agent {
            meerai_tools::WebEscalationProfile::Hub
        } else {
            meerai_tools::WebEscalationProfile::Agent
        };
        let mut initial_tools = build_workspace_toolsets_for_profile_with_network(
            &code_tools,
            &repo_map,
            &lsp,
            &sac,
            structurally_read_only,
            tool_profile,
            effective_network_resolver.clone(),
            web_escalation_profile,
        );
        if is_studio_coordinator && mode != ApprovalMode::Plan {
            let mut web = meerai_tools::WebTools::new()
                .with_escalation_profile(meerai_tools::WebEscalationProfile::Studio);
            if let Some(resolver) = effective_network_resolver.clone() {
                web = web.with_network_policy_resolver(resolver);
            }
            initial_tools.push(Box::new(web));
        }
        let memory_project_root = policy_project_root.clone();
        if let Some(store) = &shared_store {
            let memory_read_only = effective_read_only
                || (is_readonly_profile && !is_studio_coordinator)
                || mode == ApprovalMode::Plan;
            initial_tools.push(Box::new(
                MemoryToolset::new(store.clone(), &memory_project_root)
                    .with_scope(worker_memory_scope.clone())
                    .with_source_session(Some(session.id().clone()))
                    .with_read_only(memory_read_only),
            ));
            if !structurally_read_only || is_studio_coordinator {
                initial_tools.push(Box::new(QuestionToolset));
                if !is_hub_agent {
                    initial_tools.push(Box::new(WorkspaceToolset));
                }
            }
        }
        if self.paths.profile == meerai_common::profile::RuntimeProfile::Agent
            && !is_hub_agent
            && !is_studio_session
            && !structurally_read_only
            && tool_profile.is_none()
        {
            initial_tools.push(Box::new(meerai_core::LazyToolset::always_indexed(
                Box::new(crate::local_models_tool::LocalModelToolset::new(
                    Arc::clone(&self.local_models),
                    Arc::clone(&self.runtime),
                )),
            )));
        }
        initial_tools.push(Box::new(HistoryToolset::new(
            &self.session_config.root,
            &memory_project_root,
        )));
        if effective_skills.iter().any(|skill| skill.model_invocable) {
            initial_tools.push(Box::new(SkillToolset::new(Arc::clone(&effective_skills))));
        }
        if let (Some(aid), Some(factory)) = (agent_id.as_deref(), self.hub_toolset_factory.as_ref())
            && let Some(hub_tools) = factory(aid, Some(session.id().as_str()))
        {
            initial_tools.push(Box::new(meerai_core::LazyToolset::new(hub_tools)));
        }
        if let Some(studio) = &studio_policy
            && let Some(factory) = self.studio_toolset_slot.as_ref().and_then(|s| s.get())
            && let Some(studio_tools) = factory(
                &studio.project_id,
                &studio.role_id,
                studio.tool_profile,
                &workspace_root,
            )
        {
            initial_tools.push(Box::new(meerai_core::LazyToolset::new(studio_tools)));
        }
        if !structurally_read_only
            && !is_studio_session
            && tool_profile.is_none_or(|p| p == HubToolProfile::Full)
            && (!is_hub_worker
                || effective_caps
                    .as_ref()
                    .is_some_and(acp_tool_granted_by_caps))
        {
            initial_tools.push(Box::new(
                AcpRunToolset::new(Arc::new(EngineAcpSpawner)).with_hooks(effective_hooks.clone()),
            ));
        }
        let studio_allows_custom_tools = studio_policy
            .as_ref()
            .is_some_and(|s| s.allow_custom_workspace_tools);
        if (is_hub_agent || studio_allows_custom_tools)
            && !structurally_read_only
            && mode != ApprovalMode::Plan
        {
            let allow_full = tool_profile.is_none_or(|p| p == HubToolProfile::Full);
            let allow_scoped = matches!(
                tool_profile,
                Some(HubToolProfile::Content | HubToolProfile::Support)
            );
            #[cfg(feature = "hub")]
            let tools_trusted = studio_allows_custom_tools || {
                let trust_root = std::fs::canonicalize(&policy_project_root)
                    .unwrap_or_else(|_| policy_project_root.clone());
                shared_store
                    .as_ref()
                    .is_some_and(|s| meerai_hub::workspace_tools_is_trusted(&trust_root, s))
            };
            #[cfg(not(feature = "hub"))]
            let tools_trusted = studio_allows_custom_tools;
            if tools_trusted && (allow_full || allow_scoped) {
                let (custom_tools, _) = load_workspace_custom_tools(&policy_project_root);
                let allowed_custom: Vec<_> = custom_tools
                    .into_iter()
                    .filter(|tool| {
                        tool.enabled
                            && (allow_full
                                || effective_caps.as_ref().is_some_and(|caps| {
                                    custom_tool_granted_by_caps(caps, &tool.runtime_name())
                                }))
                    })
                    .collect();
                if !allowed_custom.is_empty() {
                    let mut custom_toolset = CustomWorkspaceToolset::new(
                        workspace_root.clone(),
                        custom_writable_roots,
                        network_policy.clone(),
                        self.execution_world.clone(),
                        self.sensitive_env_vars.clone(),
                        require_for_shell,
                        allowed_custom,
                    )
                    .with_strict_env(strict_env);
                    if let Some(resolver) = effective_env_resolver.clone() {
                        custom_toolset = custom_toolset.with_env_resolver(resolver);
                    }
                    if let Some(resolver) = effective_network_resolver.clone() {
                        custom_toolset = custom_toolset.with_network_policy_resolver(resolver);
                    }
                    initial_tools.push(Box::new(custom_toolset));
                }
            }
        }
        let mcp_registry = self.mcp_registry(&policy_project_root).await;
        let has_configured_mcp = !mcp_registry.servers().is_empty();
        let plan_mode = mode == ApprovalMode::Plan;
        let filter_mcp_by_caps = is_studio_session
            || effective_caps
                .as_ref()
                .is_some_and(|caps| is_hub_worker || !caps.mcp_servers.is_empty());
        let mcp_auth_service = self.mcp_auth_service();
        let studio_mcp_script_targets: Vec<StudioMcpScriptTarget> = if is_studio_session {
            let workspace_untrusted = mcp_auth_service
                .setup_report(&policy_project_root)
                .project_untrusted;
            let mut targets = Vec::new();
            let mut seen = std::collections::BTreeSet::new();
            let (ws_cfg, _, _, _) = meerai_mcp::load_workspace_only_config(&policy_project_root);
            for cfg in &ws_cfg.servers {
                let allowlisted = effective_caps
                    .as_ref()
                    .is_some_and(|caps| mcp_server_allowed(caps, &cfg.name));
                let access = if workspace_untrusted {
                    StudioMcpScriptAccess::Untrusted
                } else if !allowlisted {
                    StudioMcpScriptAccess::NotAllowlisted
                } else {
                    StudioMcpScriptAccess::Allowed
                };
                for target in extract_mcp_script_targets(&policy_project_root, cfg, access) {
                    if seen.insert((target.server_name.clone(), target.entry_path.clone())) {
                        targets.push(target);
                    }
                }
            }
            for cfg in mcp_registry.servers() {
                let allowlisted = effective_caps
                    .as_ref()
                    .is_some_and(|caps| mcp_server_allowed(caps, &cfg.name));
                let access = if !allowlisted {
                    StudioMcpScriptAccess::NotAllowlisted
                } else {
                    StudioMcpScriptAccess::Allowed
                };
                for target in extract_mcp_script_targets(&policy_project_root, cfg, access) {
                    if seen.insert((target.server_name.clone(), target.entry_path.clone())) {
                        targets.push(target);
                    }
                }
            }
            targets
        } else {
            Vec::new()
        };
        if has_configured_mcp && !is_hub_agent && (!structurally_read_only || is_studio_coordinator)
        {
            initial_tools.push(Box::new(meerai_core::LazyToolset::always_indexed(
                Box::new(McpAuthToolset::new(
                    mcp_auth_service.clone(),
                    policy_project_root.clone(),
                )),
            )));
        }
        let (used_mcp_servers, used_mcp_tools) = session_used_mcp_servers(&session.events());
        let mut allowed_mcp_servers: Vec<String> = Vec::new();
        let mut live_mcp: Vec<Arc<meerai_mcp::McpToolset>> = Vec::new();
        if has_configured_mcp
            && !plan_mode
            && (!structurally_read_only || studio_allows_mcp_in_readonly)
        {
            let mut to_reconnect: Vec<(meerai_mcp::McpServerConfig, bool)> = Vec::new();
            for config in mcp_registry.servers() {
                if !config.is_connectable() {
                    continue;
                }
                let cap_allowed = !filter_mcp_by_caps
                    || effective_caps
                        .as_ref()
                        .is_some_and(|caps| mcp_server_allowed(caps, &config.name));
                if cap_allowed {
                    allowed_mcp_servers.push(config.name.clone());
                }
                if let Some(connection) = mcp_registry.cached(&config.name) {
                    mcp_auth_service.record_discovered_tools(
                        &policy_project_root,
                        &config.name,
                        connection.tools(),
                    );
                    let toolset =
                        Arc::new(McpRegistry::build_toolset(connection, config.timeout_ms));
                    admit_used_mcp_tools(&toolset, used_mcp_tools.get(&config.name));
                    live_mcp.push(toolset);
                } else if cap_allowed && used_mcp_servers.contains(&config.name) {
                    let has_cred = mcp_auth_service
                        .read_stored_cred(&policy_project_root, &config.name)
                        .is_some();
                    to_reconnect.push((config.clone(), has_cred));
                }
            }
            if !to_reconnect.is_empty() {
                use futures::stream::{self, StreamExt};

                enum ReconnectOutcome {
                    Connected(Arc<meerai_mcp::McpConnection>),
                    NeedsAuth(String),
                    Failed(String),
                }

                let results: Vec<(meerai_mcp::McpServerConfig, ReconnectOutcome)> =
                    stream::iter(to_reconnect)
                        .map(|(cfg, has_cred)| {
                            let registry = mcp_registry.clone();
                            async move {
                                let connect_fut = async {
                                    if let meerai_mcp::McpTransport::Http { url, headers } =
                                        &cfg.transport
                                        && !has_cred
                                    {
                                        match meerai_mcp::check_http_auth_requirement(
                                            url, headers, None,
                                        )
                                        .await
                                        {
                                            meerai_mcp::HttpAuthProbe::NeedsAuth {
                                                detail, ..
                                            } => {
                                                return ReconnectOutcome::NeedsAuth(detail);
                                            }
                                            meerai_mcp::HttpAuthProbe::Unreachable(detail) => {
                                                return ReconnectOutcome::Failed(detail);
                                            }
                                            meerai_mcp::HttpAuthProbe::Ready => {}
                                        }
                                    }
                                    match registry.ensure(&cfg.name).await {
                                        Ok(conn) => ReconnectOutcome::Connected(conn),
                                        Err(meerai_mcp::McpError::AuthRequired(detail)) => {
                                            ReconnectOutcome::NeedsAuth(detail)
                                        }
                                        Err(error) => ReconnectOutcome::Failed(error.to_string()),
                                    }
                                };
                                let outcome = match tokio::time::timeout(
                                    std::time::Duration::from_secs(5),
                                    connect_fut,
                                )
                                .await
                                {
                                    Ok(outcome) => outcome,
                                    Err(_) => ReconnectOutcome::Failed(
                                        "timed out reconnecting MCP server".to_string(),
                                    ),
                                };
                                (cfg, outcome)
                            }
                        })
                        .buffer_unordered(8)
                        .collect()
                        .await;

                for (cfg, outcome) in results {
                    match outcome {
                        ReconnectOutcome::Connected(conn) => {
                            mcp_auth_service.record_discovered_tools(
                                &policy_project_root,
                                &cfg.name,
                                conn.tools(),
                            );
                            self.mcp_runtime.set_probe_status(
                                &policy_project_root,
                                &cfg.name,
                                meerai_mcp::ServerStatus::Connected,
                                None,
                            );
                            let toolset =
                                Arc::new(McpRegistry::build_toolset(conn, cfg.timeout_ms));
                            admit_used_mcp_tools(&toolset, used_mcp_tools.get(&cfg.name));
                            live_mcp.push(toolset);
                        }
                        ReconnectOutcome::NeedsAuth(detail) => {
                            if mcp_auth_service
                                .read_stored_cred(&policy_project_root, &cfg.name)
                                .is_some()
                                && meerai_mcp::is_http_unauthorized(&detail)
                            {
                                let _ = mcp_auth_service
                                    .handle_unauthorized(&policy_project_root, &cfg.name, &detail)
                                    .await;
                            } else {
                                self.mcp_runtime.set_probe_status(
                                    &policy_project_root,
                                    &cfg.name,
                                    meerai_mcp::ServerStatus::NeedsAuth,
                                    Some(detail),
                                );
                            }
                        }
                        ReconnectOutcome::Failed(detail) => {
                            self.mcp_runtime.set_probe_status(
                                &policy_project_root,
                                &cfg.name,
                                meerai_mcp::ServerStatus::Failed,
                                Some(detail),
                            );
                        }
                    }
                }
            }
            live_mcp.sort_by(|left, right| left.server_name().cmp(right.server_name()));
            self.mcp_runtime
                .update_live_toolsets(&policy_project_root, live_mcp);
            let grants_filter = if filter_mcp_by_caps {
                effective_caps.as_ref().map(|caps| caps.mcp_servers.clone())
            } else {
                None
            };
            initial_tools.push(Box::new(McpSearchToolset::new(
                mcp_auth_service.clone(),
                policy_project_root.clone(),
                grants_filter.clone(),
                false,
            )));
            initial_tools.push(Box::new(
                LiveMcpToolset::new(
                    Arc::clone(&self.mcp_runtime),
                    &policy_project_root,
                    grants_filter,
                )
                .with_auth_service(mcp_auth_service),
            ));
        }
        if let Some(caps) = &effective_caps
            && !caps.tools.is_empty()
        {
            initial_tools = initial_tools
                .into_iter()
                .map(|inner| {
                    Box::new(CapabilityToolsToolset {
                        inner,
                        grants: caps.tools.clone(),
                        allow_hub_manager: !is_hub_worker,
                    }) as Box<dyn Toolset>
                })
                .collect();
        }
        let agent_allowlist = hub_agent
            .as_ref()
            .map(|agent| parse_allowed_tools(agent.allowed_tools.as_deref()))
            .unwrap_or_default();
        if !agent_allowlist.is_empty() {
            initial_tools = initial_tools
                .into_iter()
                .map(|inner| {
                    Box::new(AllowlistToolset {
                        inner,
                        patterns: agent_allowlist.clone(),
                    }) as Box<dyn Toolset>
                })
                .collect();
        }
        if !settings.disabled_tools.is_empty() {
            let disabled = settings.disabled_tools.clone();
            initial_tools = initial_tools
                .into_iter()
                .map(|inner| {
                    Box::new(DisabledToolsToolset {
                        inner,
                        disabled: disabled.clone(),
                    }) as Box<dyn Toolset>
                })
                .collect();
        }
        if !studio_mcp_script_targets.is_empty() {
            initial_tools = initial_tools
                .into_iter()
                .map(|inner| {
                    if inner.contain("code-shell") {
                        Box::new(StudioMcpShellGuardToolset {
                            inner,
                            targets: studio_mcp_script_targets.clone(),
                        }) as Box<dyn Toolset>
                    } else {
                        inner
                    }
                })
                .collect();
        }
        let mcp_for_subagents = mcp_registry.clone();
        let subagent_mcp_script_targets = studio_mcp_script_targets;
        let subagent_mcp_allowlist = filter_mcp_by_caps.then_some(allowed_mcp_servers);
        let subagent_tool_grants = effective_caps
            .as_ref()
            .filter(|caps| !caps.tools.is_empty())
            .map(|caps| caps.tools.clone());
        let subagent_profile = tool_profile;
        let subagent_allowlist = agent_allowlist.clone();
        let subagent_disabled = settings.disabled_tools.clone();
        let subagent_store = shared_store.clone();
        let subagent_memory_root = memory_project_root.clone();
        let subagent_memory_scope = worker_memory_scope.clone();
        let subagent_session_root = self.session_config.root.clone();
        let subagent_network_resolver = effective_network_resolver.clone();
        let subagent_studio_slot = self.studio_toolset_slot.clone();
        let subagent_studio_ctx = studio_policy.as_ref().map(|s| {
            (
                s.project_id.clone(),
                s.role_id.clone(),
                workspace_root.clone(),
            )
        });
        let subagent_skills = Arc::clone(&effective_skills);
        let subagent_factory: SubagentToolFactory = Arc::new(move |sub_ro| {
            let effective_sub_ro = sub_ro || structurally_read_only || effective_read_only;
            let subagent_escalation = if subagent_studio_ctx.is_some() {
                meerai_tools::WebEscalationProfile::Studio
            } else if is_hub_agent {
                meerai_tools::WebEscalationProfile::Hub
            } else {
                meerai_tools::WebEscalationProfile::Agent
            };
            let mut tools = build_workspace_toolsets_for_profile_with_network(
                &code_tools,
                &repo_map,
                &lsp,
                &sac,
                effective_sub_ro,
                subagent_profile,
                subagent_network_resolver.clone(),
                subagent_escalation,
            );
            if let Some(store) = &subagent_store {
                tools.push(Box::new(
                    MemoryToolset::new(store.clone(), &subagent_memory_root)
                        .with_scope(subagent_memory_scope.clone())
                        .with_read_only(true),
                ));
            }
            tools.push(Box::new(HistoryToolset::new(
                &subagent_session_root,
                &subagent_memory_root,
            )));
            if subagent_skills.iter().any(|skill| skill.model_invocable) {
                tools.push(Box::new(SkillToolset::new(Arc::clone(&subagent_skills))));
            }
            if let (Some((pid, role_id, ws_root)), Some(slot)) =
                (&subagent_studio_ctx, &subagent_studio_slot)
                && let Some(factory) = slot.get()
                && let Some(studio_tools) = factory(
                    pid,
                    role_id,
                    EngineStudioToolProfile::ReadonlySubagent,
                    ws_root,
                )
            {
                tools.push(Box::new(meerai_core::LazyToolset::new(studio_tools)));
            }
            for server in mcp_for_subagents.servers() {
                if !server.is_connectable() || effective_sub_ro {
                    continue;
                }
                if let Some(allowed) = &subagent_mcp_allowlist
                    && !allowed.iter().any(|name| name == &server.name)
                {
                    continue;
                }
                if let Some(connection) = mcp_for_subagents.cached(&server.name) {
                    tools.push(Box::new(McpRegistry::build_toolset(
                        connection,
                        server.timeout_ms,
                    )));
                }
            }
            if let Some(grants) = &subagent_tool_grants {
                tools = tools
                    .into_iter()
                    .map(|inner| {
                        Box::new(CapabilityToolsToolset {
                            inner,
                            grants: grants.clone(),
                            allow_hub_manager: false,
                        }) as Box<dyn Toolset>
                    })
                    .collect();
            }
            if !subagent_allowlist.is_empty() {
                tools = tools
                    .into_iter()
                    .map(|inner| {
                        Box::new(AllowlistToolset {
                            inner,
                            patterns: subagent_allowlist.clone(),
                        }) as Box<dyn Toolset>
                    })
                    .collect();
            }
            if !subagent_disabled.is_empty() {
                tools = tools
                    .into_iter()
                    .map(|inner| {
                        Box::new(DisabledToolsToolset {
                            inner,
                            disabled: subagent_disabled.clone(),
                        }) as Box<dyn Toolset>
                    })
                    .collect();
            }
            if !subagent_mcp_script_targets.is_empty() {
                tools = tools
                    .into_iter()
                    .map(|inner| {
                        if inner.contain("code-shell") {
                            Box::new(StudioMcpShellGuardToolset {
                                inner,
                                targets: subagent_mcp_script_targets.clone(),
                            }) as Box<dyn Toolset>
                        } else {
                            inner
                        }
                    })
                    .collect();
            }
            tools
        });

        let model_spec = if model.trim().is_empty() {
            String::new()
        } else {
            let rt = self
                .runtime
                .read()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            rt.catalog.format_genai_spec(provider, model)
        };

        let system =
            meerai_agents::prompt::append_session_artifact_dir(system, session.id().as_str());
        let system = restored_session_system(&session).unwrap_or(system);
        let mut agent = MultiTurnAgent::with_streamer(
            self.streamer.clone(),
            model_spec,
            initial_tools,
            system,
            MultiTurnAgentConfig::default(),
        );
        agent.set_provider(canonical_provider_id(provider));
        if let Some(provider) = agent_id
            .as_deref()
            .and_then(|aid| self.hub_secret_values_factory.as_ref().and_then(|f| f(aid)))
        {
            agent.set_secret_values_provider(provider);
        }
        let mut config = self.harness_config(provider, model, &settings);
        if let Some(effort) = session_meta
            .effort
            .as_deref()
            .and_then(meerai_common::settings::EffortLevel::parse)
        {
            config.effort = Some(effort);
        }
        if let Some(temperature) = session_meta
            .temperature
            .and_then(|value| meerai_common::settings::Temperature::new(value).effective())
        {
            config.temperature = Some(temperature);
        }
        if effective_read_only {
            config.auto_memory = false;
        }
        if structurally_read_only
            || studio_policy
                .as_ref()
                .is_some_and(|s| s.read_only_drift == meerai_agents::ReadOnlyDriftPolicy::Exempt)
        {
            config.read_only_drift = meerai_agents::ReadOnlyDriftPolicy::Exempt;
        }
        if let Some(max_secs) = max_turn_secs_override {
            config.max_turn_secs = max_secs;
        }
        let routing = self.shared_routing.clone().unwrap_or_else(|| {
            Arc::new(RoutingCoordinator::from_settings(
                &config.routing,
                DEFAULT_GLOBAL_CONCURRENCY,
            ))
        });
        if !structurally_read_only || (is_studio_coordinator && mode != ApprovalMode::Plan) {
            if !structurally_read_only && !is_studio_session && !is_hub_worker {
                let state = new_loop_handle();
                if let Some(saved) = last_loop_state(&session) {
                    *state.lock() = saved;
                }
                agent.set_loop_handle(state.clone());
                let mut loop_tool: Box<dyn Toolset> = Box::new(LoopToolset::new(state.clone()));
                if let Some(caps) = &effective_caps
                    && !caps.tools.is_empty()
                {
                    loop_tool = Box::new(CapabilityToolsToolset {
                        inner: loop_tool,
                        grants: caps.tools.clone(),
                        allow_hub_manager: true,
                    });
                }
                if !agent_allowlist.is_empty() {
                    loop_tool = Box::new(AllowlistToolset {
                        inner: loop_tool,
                        patterns: agent_allowlist.clone(),
                    });
                }
                if !settings.disabled_tools.is_empty() {
                    loop_tool = Box::new(DisabledToolsToolset {
                        inner: loop_tool,
                        disabled: settings.disabled_tools.clone(),
                    });
                }
                agent.add_tools(vec![loop_tool]);
                agent.add_shared_interceptor(Arc::new(LoopInterceptor::new(state)));
            }
            agent.set_hooks(effective_hooks.clone());
            if let Some(store) = shared_store {
                agent.set_memory_capture(
                    MemoryCapture::new(store, &memory_project_root, Some(session.id().clone()))
                        .with_scope(worker_memory_scope),
                );
            }
        }
        agent.set_post_edit_diagnostics(
            settings
                .context
                .as_ref()
                .and_then(|context| context.post_edit_diagnostics)
                .unwrap_or(false),
        );
        let disabled_permits_subagent = !settings
            .disabled_tools
            .iter()
            .any(|pattern| matches_tool_pattern(pattern, "subagent-run"));
        let allowlist_permits_subagent = disabled_permits_subagent
            && (agent_allowlist.is_empty()
                || agent_allowlist
                    .iter()
                    .any(|pattern| matches_tool_pattern(pattern, "subagent-run")));
        let subagent_access = if is_studio_coordinator && allowlist_permits_subagent {
            let mut allowed: Vec<String> = ["explore", "research", "plan", "review"]
                .into_iter()
                .map(str::to_string)
                .collect();
            for agent in &custom_agents {
                if agent.id.starts_with("studio:") && !allowed.contains(&agent.id) {
                    allowed.push(agent.id.clone());
                }
            }
            allowed.retain(|id| !settings.disabled_subagents.iter().any(|d| d == id));
            (!allowed.is_empty()).then_some(Some(allowed))
        } else {
            if allowlist_permits_subagent {
                match resolve_subagent_access(
                    is_hub_worker,
                    structurally_read_only,
                    effective_caps.as_ref(),
                ) {
                    SubagentAccess::Denied => None,
                    SubagentAccess::All => {
                        if settings.disabled_subagents.is_empty() {
                            Some(None)
                        } else {
                            let filtered: Vec<String> = meerai_agents::builtin_agents()
                                .iter()
                                .map(|a| a.id.to_string())
                                .chain(custom_agents.iter().map(|a| a.id.clone()))
                                .filter(|id| !settings.disabled_subagents.iter().any(|d| d == id))
                                .collect();
                            (!filtered.is_empty()).then_some(Some(filtered))
                        }
                    }
                    SubagentAccess::Allowed(list) => {
                        if settings.disabled_subagents.is_empty() {
                            Some(Some(list))
                        } else {
                            let filtered: Vec<String> = list
                                .into_iter()
                                .filter(|id| !settings.disabled_subagents.iter().any(|d| d == id))
                                .collect();
                            (!filtered.is_empty()).then_some(Some(filtered))
                        }
                    }
                }
            } else {
                None
            }
        };
        if let Some(allowed_types) = subagent_access {
            let pricing_runtime = Arc::clone(&self.runtime);
            let pricing_resolver: meerai_agents::ModelPricingResolver =
                Arc::new(move |prov, model_name| {
                    let rt = pricing_runtime.read().ok()?;
                    let info = rt.catalog.model_info(prov, model_name)?;
                    Some(TokenPricing {
                        input_per_mtok: info.input_cost_per_mtok?,
                        output_per_mtok: info.output_cost_per_mtok?,
                        cache_read_per_mtok: info.cache_read_cost_per_mtok,
                        cache_write_per_mtok: info.cache_write_cost_per_mtok,
                    })
                });
            let mut subagent_tool = SubagentToolset::from_agent(&agent, subagent_factory.clone())
                .with_hooks(effective_hooks)
                .with_custom_agents(custom_agents.clone())
                .with_pricing_resolver(pricing_resolver.clone());
            if let Some(cfg) = studio_subagent_config {
                subagent_tool = subagent_tool
                    .with_tier_models(cfg.tier_models)
                    .with_default_max_cost_usd(cfg.default_max_cost_usd);
                if let Some(reporter) = cfg.cost_reporter {
                    subagent_tool = subagent_tool.with_cost_reporter(reporter);
                }
            }
            if let Some(types) = allowed_types {
                subagent_tool = subagent_tool.with_allowed_agent_types(types);
            }
            agent.add_tool(subagent_tool);
            agent.set_subagent_support(subagent_factory, custom_agents);
            agent.set_subagent_pricing_resolver(pricing_resolver);
        }
        let vision_runtime = Arc::clone(&self.runtime);
        let vision_resolver: meerai_agents::VisionSupportResolver =
            Arc::new(move |prov_opt, model_name| {
                let rt = vision_runtime.read().ok()?;
                let prov = prov_opt.unwrap_or(rt.active_provider.as_str());
                let info = rt.catalog.model_info(prov, model_name)?;
                if prov == "llama-cpp" {
                    Some(info.supports_vision())
                } else {
                    info.supports_vision
                }
            });
        agent.set_vision_support_resolver(vision_resolver);
        let plan_usage = config.plan_usage;
        if !is_hub_agent && let Ok(mut runtime) = self.runtime.write() {
            runtime.active_provider = canonical_provider_id(provider);
            runtime.plan_usage = plan_usage;
        }
        agent.set_harness(AgentHarness {
            session,
            policy,
            config,
            routing: Some(routing),
            agent_id,
        });
        Ok(agent)
    }

    fn harness_config(&self, provider: &str, model: &str, settings: &AppSettings) -> HarnessConfig {
        let mut config = HarnessConfig::from_context_settings(settings.context.as_ref())
            .with_routing(settings.routing.clone().unwrap_or_default());
        config.auto_title = true;
        let Ok(runtime) = self.runtime.read() else {
            return config;
        };
        config.plan_usage = runtime
            .catalog
            .provider(provider)
            .and_then(|provider| {
                resolve_credential(provider, self.secrets.as_ref())
                    .ok()
                    .flatten()
            })
            .is_some_and(|credential| matches!(credential, Credential::OAuth(_)));
        let configured_window = settings
            .context
            .as_ref()
            .and_then(|context| context.context_window_tokens);
        if let Some(info) = runtime.catalog.model_info(provider, model) {
            if configured_window.is_none()
                && let Some(window) = info.context_window
            {
                config.context_window_tokens = window;
            }
            config.effort_levels = info.effort_levels.clone();
            if let (Some(input), Some(output)) =
                (info.input_cost_per_mtok, info.output_cost_per_mtok)
            {
                config.token_pricing = Some(TokenPricing {
                    input_per_mtok: input,
                    output_per_mtok: output,
                    cache_read_per_mtok: info.cache_read_cost_per_mtok,
                    cache_write_per_mtok: info.cache_write_cost_per_mtok,
                });
            }
        }
        config
    }

    pub fn mcp_auth_service(&self) -> McpAuthService {
        McpAuthService {
            paths: self.paths.clone(),
            secrets: Arc::clone(&self.secrets),
            mcp: Arc::clone(&self.mcp),
            runtime: Arc::clone(&self.mcp_runtime),
            fallback_settings: self.user_settings_snapshot(),
        }
    }

    pub async fn mcp_registry(&self, project_root: &Path) -> McpRegistry {
        let canonical = canonical_path_buf(project_root);
        let service = self.mcp_auth_service();
        let report = service.setup_report(&canonical);
        let refreshed_map = service
            .refresh_expiring_tokens(&canonical, &report.configs, false)
            .await;
        let mut guard = self.mcp.lock().await;
        if refreshed_map.is_empty()
            && let Some(registry) = guard.get(&canonical).or_else(|| guard.get(project_root))
        {
            return registry.clone();
        }
        if let Some(old) = guard.remove(project_root) {
            old.retire();
        }
        if let Some(old) = guard.remove(&canonical) {
            old.retire();
        }
        let resolver = service.build_auth_resolver(&canonical, &report.configs);
        let registry = McpRegistry::new(report.configs, &canonical).with_auth_resolver(resolver);
        guard.insert(canonical, registry.clone());
        registry
    }

    pub async fn invalidate_mcp_registry(&self, project_root: &Path) {
        self.mcp_auth_service().invalidate(project_root).await;
    }

    pub fn load_merged_settings(&self) -> (AppSettings, AppSettings, Vec<String>) {
        let user = self.user_settings_snapshot();
        if self.paths.profile.is_workspace_agnostic() || self.workspace_root.as_os_str().is_empty()
        {
            return (user.clone(), user, Vec::new());
        }
        let project_root = find_project_root(&self.workspace_root);
        let mut merged = user.clone();
        let mut warnings = Vec::new();
        match load_project_settings(&project_root) {
            Ok(Some(project)) => {
                let (project_merged, project_warnings) =
                    merge_project_settings(user.clone(), project);
                merged = project_merged;
                warnings.extend(project_warnings);
            }
            Ok(None) => {}
            Err(err) => warnings.push(format!("ignoring project settings: {err:#}")),
        }
        (user, merged, warnings)
    }
}

fn clamp_tool_profile_rank(requested: HubToolProfile, ceiling: HubToolProfile) -> HubToolProfile {
    let rank = |profile: HubToolProfile| match profile {
        HubToolProfile::Readonly => 0u8,
        HubToolProfile::Support => 1,
        HubToolProfile::Content => 2,
        HubToolProfile::Full => 3,
    };
    if rank(requested) <= rank(ceiling) {
        requested
    } else {
        ceiling
    }
}

fn clamp_approval_mode_rank(requested: ApprovalMode, ceiling: ApprovalMode) -> ApprovalMode {
    requested.clamp_to(ceiling)
}

fn mcp_server_allowed(caps: &HubAgentCapabilities, server: &str) -> bool {
    let mut matched: Option<HubPermissionLevel> = None;
    for grant in &caps.mcp_servers {
        if grant.server == "*" || grant.server == server {
            matched = Some(grant.permission);
        }
    }
    matches!(
        matched,
        Some(HubPermissionLevel::Ask | HubPermissionLevel::Allow)
    )
}

enum SubagentAccess {
    Denied,
    All,
    Allowed(Vec<String>),
}

fn resolve_subagent_access(
    is_hub_worker: bool,
    effective_read_only: bool,
    caps: Option<&HubAgentCapabilities>,
) -> SubagentAccess {
    let grants = caps.map(|c| c.subagents.as_slice()).unwrap_or(&[]);
    if !is_hub_worker {
        if effective_read_only {
            return SubagentAccess::Denied;
        }
        if grants.is_empty() {
            return SubagentAccess::All;
        }
        let mut wildcard = false;
        let mut allowed = Vec::new();
        for grant in grants {
            if grant.permission == HubPermissionLevel::Deny {
                continue;
            }
            if grant.agent_type == "*" {
                wildcard = true;
            } else if !allowed.contains(&grant.agent_type) {
                allowed.push(grant.agent_type.clone());
            }
        }
        if wildcard {
            return SubagentAccess::All;
        }
        return if allowed.is_empty() {
            SubagentAccess::Denied
        } else {
            SubagentAccess::Allowed(allowed)
        };
    }
    if grants.is_empty() {
        return SubagentAccess::Denied;
    }
    let mut wildcard = false;
    let mut allowed = Vec::new();
    for grant in grants {
        if grant.permission == HubPermissionLevel::Deny {
            continue;
        }
        if grant.agent_type == "*" {
            wildcard = true;
            continue;
        }
        if effective_read_only
            && !matches!(
                grant.agent_type.as_str(),
                "explore" | "plan" | "research" | "review"
            )
        {
            continue;
        }
        if !allowed.contains(&grant.agent_type) {
            allowed.push(grant.agent_type.clone());
        }
    }
    if wildcard {
        if effective_read_only {
            return SubagentAccess::Allowed(vec![
                "explore".into(),
                "plan".into(),
                "research".into(),
                "review".into(),
            ]);
        }
        return SubagentAccess::All;
    }
    if allowed.is_empty() {
        SubagentAccess::Denied
    } else {
        SubagentAccess::Allowed(allowed)
    }
}

fn acp_tool_granted_by_caps(caps: &HubAgentCapabilities) -> bool {
    for grant in caps.tools.iter().rev() {
        let pattern = grant.tool.trim();
        if !crate::toolsets::matches_tool_pattern(pattern, "acp-run") {
            continue;
        }
        if grant.permission == HubPermissionLevel::Deny {
            return false;
        }
        if pattern == "acp-run" || pattern.starts_with("acp-") {
            return true;
        }
    }
    false
}

fn custom_tool_granted_by_caps(caps: &HubAgentCapabilities, runtime_name: &str) -> bool {
    for grant in caps.tools.iter().rev() {
        let pattern = grant.tool.trim();
        if !crate::toolsets::matches_tool_pattern(pattern, runtime_name) {
            continue;
        }
        if grant.permission == HubPermissionLevel::Deny {
            return false;
        }
        if pattern.starts_with("custom-") {
            return true;
        }
    }
    false
}

pub fn restored_session_system(session: &Session) -> Option<String> {
    let events = session.events();
    if !meerai_session::has_live_conversation(&events) {
        return None;
    }
    let (logged, _) = meerai_session::last_system_message(&events)?;
    let stripped = meerai_agents::prompt::strip_model_identity(&logged);
    (!stripped.trim().is_empty()).then(|| stripped.to_string())
}

fn admit_used_mcp_tools(toolset: &meerai_mcp::McpToolset, tools: Option<&Vec<String>>) {
    if let Some(tools) = tools {
        for runtime_name in tools {
            let _ = toolset.admit_tool(runtime_name);
        }
    }
}

fn session_used_mcp_servers(
    events: &[meerai_session::LoggedEvent],
) -> (
    std::collections::BTreeSet<String>,
    BTreeMap<String, Vec<String>>,
) {
    let mut used_servers = std::collections::BTreeSet::new();
    let mut used_tools: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut mcp_search_calls = std::collections::BTreeSet::new();

    for logged in meerai_session::live_events(events) {
        match &logged.event {
            meerai_session::SessionEvent::AssistantMessage { tool_calls, .. } => {
                for call in tool_calls {
                    if call.name == crate::mcp_auth::TOOL_MCP_SEARCH {
                        mcp_search_calls.insert(call.id.clone());
                    } else if let Some(rest) = call.name.strip_prefix("mcp__")
                        && let Some((server, tool)) = rest.split_once("__")
                        && !server.is_empty()
                    {
                        used_servers.insert(server.to_string());
                        if tool == meerai_mcp::LOAD_TOOL_SCHEMA {
                            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&call.args)
                                && let Some(raw_name) =
                                    val.get("name").and_then(serde_json::Value::as_str)
                            {
                                let trimmed = raw_name.trim();
                                if !trimmed.is_empty() {
                                    let runtime_name = if trimmed.starts_with("mcp__") {
                                        trimmed.to_string()
                                    } else {
                                        format!("mcp__{server}__{trimmed}")
                                    };
                                    let list = used_tools.entry(server.to_string()).or_default();
                                    if !list.contains(&runtime_name) {
                                        list.push(runtime_name);
                                    }
                                }
                            }
                        } else {
                            let list = used_tools.entry(server.to_string()).or_default();
                            if !list.contains(&call.name) {
                                list.push(call.name.clone());
                            }
                        }
                    }
                }
            }
            meerai_session::SessionEvent::ToolResult { call_id, output }
                if mcp_search_calls.contains(call_id.as_str()) =>
            {
                if let Ok(resp) =
                    serde_json::from_str::<crate::mcp_auth::EngineMcpSearchResponse>(&output.stdout)
                {
                    for server in resp.servers {
                        if server.callable_now {
                            used_servers.insert(server.server);
                        }
                    }
                    for matched in resp.matches {
                        if matched.callable_now {
                            used_servers.insert(matched.server.clone());
                            let list = used_tools.entry(matched.server).or_default();
                            if !list.contains(&matched.runtime_name) {
                                list.push(matched.runtime_name);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    (used_servers, used_tools)
}

pub fn resolve_configured_external_dirs(
    entries: &[ExternalDirSetting],
    workspace_root: &Path,
) -> Vec<(PathBuf, ExternalDirAccess)> {
    use std::path::Component;

    let canonical_ws =
        std::fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
    let mut resolved: Vec<(PathBuf, ExternalDirAccess)> = Vec::new();
    for entry in entries {
        let raw = entry.path.trim();
        if raw.is_empty() {
            continue;
        }
        let expanded = if raw == "~" {
            let Some(home) = meerai_core::env::home_dir() else {
                continue;
            };
            home
        } else if let Some(rest) = raw.strip_prefix("~/") {
            let Some(home) = meerai_core::env::home_dir() else {
                continue;
            };
            home.join(rest)
        } else {
            PathBuf::from(raw)
        };
        if !expanded.is_absolute() {
            continue;
        }
        let mut normalized = PathBuf::new();
        for component in expanded.components() {
            match component {
                Component::CurDir => {}
                Component::ParentDir => {
                    normalized.pop();
                }
                other => normalized.push(other),
            }
        }
        let canonical = std::fs::canonicalize(&normalized).unwrap_or(normalized);
        if canonical == canonical_ws || canonical == workspace_root {
            continue;
        }
        if let Some((_, existing)) = resolved.iter_mut().find(|(path, _)| path == &canonical) {
            if entry.access == ExternalDirAccess::ReadWrite {
                *existing = ExternalDirAccess::ReadWrite;
            }
        } else {
            resolved.push((canonical, entry.access));
        }
    }
    resolved
}

#[cfg(test)]
mod resume_cache_tests {
    use super::*;
    use meerai_common::profile::{RuntimePaths, RuntimeProfile};
    use meerai_common::providers::{ProviderCatalog, RuntimeProviderState};
    use meerai_common::secrets::MemorySecretStore;
    use meerai_common::settings::AppSettings;
    use meerai_session::{SessionConfig, SessionId};

    fn test_host(root: &Path) -> SessionHost {
        let config_dir = root.join("config");
        let workspace = root.join("workspace");
        let sessions_root = root.join("sessions");
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::create_dir_all(&workspace).unwrap();
        let settings = AppSettings::default();
        let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
            &settings,
            ProviderCatalog::new(),
        )));
        let provider = runtime.read().unwrap().active_provider.clone();
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
        let streamer: Arc<dyn ChatStreamer> = Arc::new(crate::ProviderStreamer::new(
            runtime.clone(),
            secrets.clone(),
            provider.clone(),
        ));
        let mut session_config = SessionConfig::new(workspace.clone());
        session_config.root = sessions_root;
        SessionHost {
            paths: RuntimePaths::for_dirs(
                RuntimeProfile::Agent,
                Some(config_dir.clone()),
                None,
                Some(config_dir.join("meerai.db")),
            ),
            workspace_root: workspace,
            session_config,
            runtime,
            secrets,
            settings: settings.clone(),
            user_settings: Mutex::new(settings),
            streamer,
            approval_mode: ApprovalMode::Ask,
            execution_world: Arc::new(meerai_tools::HostWorld::new()),
            sensitive_env_vars: Vec::new(),
            hooks: Arc::new(HookEngine::default()),
            custom_agents: Vec::new(),
            skill_catalog: Arc::new(Vec::new()),
            base_system: "Base".to_string(),
            launch_system: String::new(),
            launch_definitions: String::new(),
            script_runtime: None,
            default_provider: provider,
            default_model: "gpt-4o".to_string(),
            mcp: Arc::new(tokio::sync::Mutex::new(BTreeMap::new())),
            mcp_runtime: Default::default(),
            shared_routing: None,
            hub_toolset_factory: None,
            studio_toolset_slot: None,
            studio_subagent_provider_slot: None,
            studio_env_resolver_slot: None,
            studio_network_resolver_slot: None,
            hub_env_resolver_factory: None,
            hub_network_resolver_factory: None,
            hub_secret_values_factory: None,
            local_models: Arc::new(crate::runtime::SharedLocalModels::new(Some(
                config_dir.to_path_buf(),
            ))),
            probed_load_states: Mutex::new(std::collections::HashMap::new()),
        }
    }

    #[cfg(feature = "host")]
    #[tokio::test]
    async fn model_context_windows_and_llama_probe_persist_in_catalog() {
        use meerai_host::SessionOpener;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        {
            let dir = tempfile::tempdir().unwrap();
            let host = test_host(dir.path());
            SessionOpener::set_model_context_window(&host, "llama-cpp", "org/model", Some(32_768))
                .await
                .unwrap();
            assert_eq!(
                host.user_settings_snapshot()
                    .model_context_window("llama-cpp", "org/model"),
                Some(32_768)
            );
            assert_eq!(
                host.runtime
                    .read()
                    .unwrap()
                    .catalog
                    .model_info("llama-cpp", "org/model")
                    .and_then(|info| info.context_window),
                Some(32_768)
            );
            let err =
                SessionOpener::set_model_context_window(&host, "llama-cpp", "org/model", Some(0))
                    .await
                    .unwrap_err();
            assert!(err.to_string().contains("greater than 0"));
            SessionOpener::set_model_context_window(&host, "llama-cpp", "org/model", None)
                .await
                .unwrap();
            assert_eq!(
                host.user_settings_snapshot()
                    .model_context_window("llama-cpp", "org/model"),
                None
            );
        }

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let (status, body) = match path {
                        "/v1/models" => (
                            200,
                            r#"{"data":[{"id":"live-model","meta":{"n_ctx_train":262144}}]}"#,
                        ),
                        "/props" => (
                            200,
                            r#"{"default_generation_settings":{"n_ctx":131072},"modalities":{"vision":true},"chat_template_caps":{"supports_tool_calls":true,"reasoning_effort_levels":["low","high"]}}"#,
                        ),
                        _ => (404, "{}"),
                    };
                    let resp = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let host = test_host(dir.path());
        SessionOpener::set_provider_base_url(
            &host,
            "llama-cpp",
            Some(format!("http://{addr}/v1/")),
        )
        .await
        .unwrap();
        SessionOpener::set_model_context_window(&host, "llama-cpp", "live-model", Some(32_768))
            .await
            .unwrap();
        let saved = SessionOpener::upsert_llama_server_model(
            &host,
            meerai_common::llama_cpp::LlamaCppModelPreset {
                id: "offline-preset".to_string(),
                ctx_size: Some(65_536),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert!(saved.exists);
        assert!(saved.path.ends_with("llama-cpp/models.ini"));
        let probe = SessionOpener::probe_provider_models(&host, "llama-cpp")
            .await
            .unwrap();
        assert!(probe.reachable);
        assert!(probe.models.iter().any(|m| m.id == "live-model"));
        assert!(probe.models.iter().any(|m| m.id == "offline-preset"));
        let snapshot = SessionOpener::providers_snapshot(&host).await.unwrap();
        let live = snapshot
            .models
            .iter()
            .find(|m| m.provider == "llama-cpp" && m.id == "live-model")
            .unwrap();
        assert_eq!(live.context_window_tokens, Some(32_768));
        assert!(live.supports_vision);
        assert!(live.supports_tools);
        assert_eq!(
            live.effort_levels.as_deref(),
            Some(
                &[
                    meerai_common::settings::EffortLevel::Low,
                    meerai_common::settings::EffortLevel::High
                ][..]
            )
        );
        let preset = snapshot
            .models
            .iter()
            .find(|m| m.provider == "llama-cpp" && m.id == "offline-preset")
            .unwrap();
        assert_eq!(preset.context_window_tokens, Some(65_536));
        assert_eq!(
            preset.load_state,
            meerai_common::providers::ModelLoadState::Unloaded
        );
        server.abort();
    }

    #[tokio::test]
    async fn profile_toolsets_enforce_studio_and_hub_role_boundaries() {
        {
            let dir = tempfile::tempdir().unwrap();
            let mut host = test_host(dir.path());
            host.script_runtime = Some(ScriptRuntime::Python);
            let tools_dir = host.workspace_root.join(".meerai/tools");
            std::fs::create_dir_all(&tools_dir).unwrap();
            std::fs::write(
                tools_dir.join("smoke.yml"),
                "id: smoke\ndescription: smoke check\ncommand: echo\nargs: [\"ok\"]\nenabled: true\n",
            )
            .unwrap();
            let creative_session = Session::open_or_create(
                &host.session_config,
                SessionId::new(),
                host.workspace_root.clone(),
            )
            .await
            .unwrap();
            let creative_agent = host
                .build_agent_with_studio_policy(
                    creative_session,
                    "openai",
                    "gpt-4o",
                    "System".to_string(),
                    false,
                    ApprovalMode::Auto,
                    None,
                    None,
                    Some(EngineStudioPolicy {
                        project_id: "proj-1".to_string(),
                        role_id: "tech-artist-3d".to_string(),
                        tool_profile: EngineStudioToolProfile::Creative,
                        approval_mode: ApprovalMode::Auto,
                        mcp_servers: Vec::new(),
                        ask_mcp_servers: Vec::new(),
                        max_cost_usd: None,
                        allow_custom_workspace_tools: true,
                        read_only_drift: meerai_agents::ReadOnlyDriftPolicy::Enforce,
                        extra_roots: Vec::new(),
                    }),
                )
                .await
                .unwrap();
            let creative_tools = creative_agent.registered_tool_names();
            assert!(creative_tools.iter().any(|t| t == "code-shell"));
            assert!(creative_tools.iter().any(|t| t == "sac-run_script"));
            assert!(creative_tools.iter().any(|t| t == "custom-smoke"));
            assert!(!creative_tools.iter().any(|t| t == "acp-run"));
            assert!(!creative_tools.iter().any(|t| t.starts_with("loop-")));
            let creative_sub_tools = creative_agent.subagent_child_tool_names(false);
            assert!(creative_sub_tools.iter().any(|t| t == "code-shell"));
            assert!(creative_sub_tools.iter().any(|t| t == "sac-run_script"));

            let ro_session = Session::open_or_create(
                &host.session_config,
                SessionId::new(),
                host.workspace_root.clone(),
            )
            .await
            .unwrap();
            let ro_agent = host
                .build_agent_with_studio_policy(
                    ro_session,
                    "openai",
                    "gpt-4o",
                    "System".to_string(),
                    false,
                    ApprovalMode::Auto,
                    None,
                    None,
                    Some(EngineStudioPolicy {
                        project_id: "proj-1".to_string(),
                        role_id: "critic-qa".to_string(),
                        tool_profile: EngineStudioToolProfile::Readonly,
                        approval_mode: ApprovalMode::Plan,
                        mcp_servers: Vec::new(),
                        ask_mcp_servers: Vec::new(),
                        max_cost_usd: None,
                        allow_custom_workspace_tools: false,
                        read_only_drift: meerai_agents::ReadOnlyDriftPolicy::Exempt,
                        extra_roots: Vec::new(),
                    }),
                )
                .await
                .unwrap();
            let ro_tools = ro_agent.registered_tool_names();
            for denied in [
                "code-shell",
                "code-write_file",
                "code-edit_file",
                "sac-run_script",
                "custom-smoke",
            ] {
                assert!(!ro_tools.iter().any(|t| t == denied), "{denied}");
            }
            let ro_sub_tools = ro_agent.subagent_child_tool_names(false);
            assert!(!ro_sub_tools.iter().any(|t| t == "code-shell"));
            assert!(!ro_sub_tools.iter().any(|t| t == "sac-run_script"));
        }

        {
            let dir = tempfile::tempdir().unwrap();
            let host = test_host(dir.path());
            let config_dir = dir.path().join("config");
            std::fs::create_dir_all(&config_dir).unwrap();
            std::fs::write(
                config_dir.join(meerai_mcp::MCP_CONFIG_FILE),
                r#"{"mcpServers":{"playwright":{"type":"stdio","command":"echo","args":[],"enabled":true},"other":{"type":"stdio","command":"echo","args":[],"enabled":true}}}"#,
            )
            .unwrap();
            let session = Session::open_or_create(
                &host.session_config,
                SessionId::new(),
                host.workspace_root.clone(),
            )
            .await
            .unwrap();
            let agent = host
                .build_agent_with_studio_policy(
                    session,
                    "openai",
                    "gpt-4o",
                    "System".to_string(),
                    false,
                    ApprovalMode::Auto,
                    None,
                    None,
                    Some(EngineStudioPolicy {
                        project_id: "proj-1".to_string(),
                        role_id: "critic-qa".to_string(),
                        tool_profile: EngineStudioToolProfile::Readonly,
                        approval_mode: ApprovalMode::Auto,
                        mcp_servers: vec!["playwright".to_string()],
                        ask_mcp_servers: Vec::new(),
                        max_cost_usd: None,
                        allow_custom_workspace_tools: false,
                        read_only_drift: meerai_agents::ReadOnlyDriftPolicy::Exempt,
                        extra_roots: Vec::new(),
                    }),
                )
                .await
                .unwrap();
            let tools = agent.registered_tool_names();
            assert!(tools.iter().any(|t| t == "mcp-search"));
            assert!(!tools.iter().any(|t| t == "code-shell"));
            assert!(!tools.iter().any(|t| t == "sac-run_script"));
            let policy = &agent.harness().unwrap().policy;
            assert_eq!(
                policy.decide(&meerai_policy::PermissionCheck {
                    action: PermissionAction::Mcp,
                    resource: crate::mcp_auth::MCP_SEARCH_ALL_RESOURCE.to_string(),
                    effect: meerai_core::EffectClass::External,
                    tool_name: "mcp-search".to_string(),
                }),
                meerai_policy::Decision::Allow
            );
            assert_eq!(
                policy.decide(&meerai_policy::PermissionCheck {
                    action: PermissionAction::Mcp,
                    resource: "playwright/navigate".to_string(),
                    effect: meerai_core::EffectClass::External,
                    tool_name: "mcp__playwright__navigate".to_string(),
                }),
                meerai_policy::Decision::Allow
            );
            assert!(matches!(
                policy.decide(&meerai_policy::PermissionCheck {
                    action: PermissionAction::Mcp,
                    resource: "other/tool".to_string(),
                    effect: meerai_core::EffectClass::External,
                    tool_name: "mcp__other__tool".to_string(),
                }),
                meerai_policy::Decision::Deny { .. }
            ));

            let plain_ro_session = Session::open_or_create(
                &host.session_config,
                SessionId::new(),
                host.workspace_root.clone(),
            )
            .await
            .unwrap();
            let plain_ro = host
                .build_agent_with_studio_policy(
                    plain_ro_session,
                    "openai",
                    "gpt-4o",
                    "System".to_string(),
                    false,
                    ApprovalMode::Auto,
                    None,
                    None,
                    Some(EngineStudioPolicy {
                        project_id: "proj-1".to_string(),
                        role_id: "code-reviewer".to_string(),
                        tool_profile: EngineStudioToolProfile::Readonly,
                        approval_mode: ApprovalMode::Auto,
                        mcp_servers: Vec::new(),
                        ask_mcp_servers: Vec::new(),
                        max_cost_usd: None,
                        allow_custom_workspace_tools: false,
                        read_only_drift: meerai_agents::ReadOnlyDriftPolicy::Exempt,
                        extra_roots: Vec::new(),
                    }),
                )
                .await
                .unwrap();
            assert_eq!(
                plain_ro.harness().unwrap().policy.mode(),
                ApprovalMode::Auto
            );
            assert!(
                !plain_ro
                    .registered_tool_names()
                    .iter()
                    .any(|t| t == "code-shell")
            );
        }

        {
            let dir = tempfile::tempdir().unwrap();
            let host = test_host(dir.path());
            let store = host.store().unwrap();
            let workspace = host.workspace_root.to_string_lossy().to_string();
            let orchestrator = store
                .hub()
                .create_agent(&meerai_store::NewHubAgent {
                    name: "orch".to_string(),
                    workspace: workspace.clone(),
                    role: HubAgentRole::Orchestrator,
                    worker_type: None,
                    lifecycle: meerai_store::HubAgentLifecycle::Orchestrator,
                    state: meerai_store::HubAgentState::Active,
                    idle_ttl_secs: None,
                    managed_by: None,
                    agent_definition: None,
                    instructions: None,
                    provider: None,
                    model: None,
                    approval_mode: "auto".to_string(),
                    tool_profile: HubToolProfile::Full,
                    allowed_tools: None,
                    permissions_yaml: None,
                    capabilities: None,
                    workspace_isolation: meerai_store::HubWorkspaceIsolation::SharedLock,
                    notify_manager: meerai_store::HubNotifyMode::Never,
                    run_deadline_secs: 600,
                    max_cost_usd: None,
                    cost_window: meerai_store::HubCostWindow::Lifetime,
                    max_concurrency: None,
                    effort: None,
                    temperature: None,
                })
                .unwrap();
            let worker = store
                .hub()
                .create_agent(&meerai_store::NewHubAgent {
                    name: "worker".to_string(),
                    workspace,
                    role: HubAgentRole::Worker,
                    worker_type: None,
                    lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
                    state: meerai_store::HubAgentState::Active,
                    idle_ttl_secs: None,
                    managed_by: Some(orchestrator.id.clone()),
                    agent_definition: None,
                    instructions: None,
                    provider: None,
                    model: None,
                    approval_mode: "auto".to_string(),
                    tool_profile: HubToolProfile::Full,
                    allowed_tools: None,
                    permissions_yaml: None,
                    capabilities: None,
                    workspace_isolation: meerai_store::HubWorkspaceIsolation::SharedLock,
                    notify_manager: meerai_store::HubNotifyMode::Never,
                    run_deadline_secs: 600,
                    max_cost_usd: None,
                    cost_window: meerai_store::HubCostWindow::Lifetime,
                    max_concurrency: None,
                    effort: None,
                    temperature: None,
                })
                .unwrap();
            let orch_session = Session::open_or_create(
                &host.session_config,
                SessionId::new(),
                host.workspace_root.clone(),
            )
            .await
            .unwrap();
            let orch_agent = host
                .build_agent_with_options(
                    orch_session,
                    "openai",
                    "gpt-4o",
                    "System".to_string(),
                    false,
                    ApprovalMode::Auto,
                    Some(orchestrator.id),
                    None,
                )
                .await
                .unwrap();
            assert!(
                orch_agent
                    .registered_tool_names()
                    .iter()
                    .any(|t| t == "loop-plan")
            );
            let worker_session = Session::open_or_create(
                &host.session_config,
                SessionId::new(),
                host.workspace_root.clone(),
            )
            .await
            .unwrap();
            let worker_agent = host
                .build_agent_with_options(
                    worker_session,
                    "openai",
                    "gpt-4o",
                    "System".to_string(),
                    false,
                    ApprovalMode::Auto,
                    Some(worker.id),
                    None,
                )
                .await
                .unwrap();
            assert!(
                !worker_agent
                    .registered_tool_names()
                    .iter()
                    .any(|t| t.starts_with("loop-"))
            );
        }

        {
            let dir = tempfile::tempdir().unwrap();
            let mut host = test_host(dir.path());
            let prompt_path = dir.path().join("studio/prompts/gameplay-coder.md");
            let slot: StudioSubagentProviderSlot = Arc::new(std::sync::OnceLock::new());
            let _ = slot.set(Arc::new(move |_pid, _role| {
                Some(StudioSubagentConfig {
                    custom_agents: vec![AgentDefinition {
                        id: "studio:gameplay-coder".to_string(),
                        source: meerai_common::definitions::DefinitionSource::Builtin,
                        description: Some("Gameplay coder consult".to_string()),
                        model: Some("openai::gpt-4o-mini".to_string()),
                        mode: meerai_common::definitions::AgentMode::Subagent,
                        steps: Some(12),
                        enabled: true,
                        read_only: true,
                        permissions: Vec::new(),
                        prompt: "Consult".to_string(),
                        path: prompt_path.clone(),
                        token_estimate: 2,
                        warnings: Vec::new(),
                        supporting_files: Vec::new(),
                    }],
                    tier_models: BTreeMap::new(),
                    default_max_cost_usd: Some(1.0),
                    cost_reporter: None,
                })
            }));
            host.studio_subagent_provider_slot = Some(slot);
            let session = Session::open_or_create(
                &host.session_config,
                SessionId::new(),
                host.workspace_root.clone(),
            )
            .await
            .unwrap();
            let agent = host
                .build_agent_with_studio_policy(
                    session,
                    "openai",
                    "gpt-4o",
                    "System".to_string(),
                    false,
                    ApprovalMode::Auto,
                    None,
                    None,
                    Some(EngineStudioPolicy {
                        project_id: "proj-1".to_string(),
                        role_id: "director".to_string(),
                        tool_profile: EngineStudioToolProfile::Coordinator,
                        approval_mode: ApprovalMode::Auto,
                        mcp_servers: Vec::new(),
                        ask_mcp_servers: Vec::new(),
                        max_cost_usd: Some(2.0),
                        allow_custom_workspace_tools: false,
                        read_only_drift: meerai_agents::ReadOnlyDriftPolicy::Exempt,
                        extra_roots: Vec::new(),
                    }),
                )
                .await
                .unwrap();
            let tools = agent.registered_tool_names();
            for expected in [
                "code-read_file",
                "web-search",
                "memory-save",
                "subagent-run",
            ] {
                assert!(tools.iter().any(|t| t == expected), "{expected}");
            }
            for denied in [
                "code-write_file",
                "code-edit_file",
                "code-shell",
                "sac-run_script",
                "custom-smoke",
            ] {
                assert!(!tools.iter().any(|t| t == denied), "{denied}");
            }
            assert!(!tools.iter().any(|t| t.starts_with("loop-")));
            let subagent_desc = agent
                .tool_description("subagent-run")
                .expect("subagent-run should be mounted");
            for expected in [
                "explore",
                "research",
                "plan",
                "review",
                "studio:gameplay-coder",
            ] {
                assert!(subagent_desc.contains(expected), "{expected}");
            }
            assert!(!subagent_desc.contains("build"));
            assert!(!subagent_desc.contains("general"));
        }
    }
}
