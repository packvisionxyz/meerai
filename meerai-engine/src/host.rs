use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use anyhow::Result;
use meerai_agents::{
    AcpRunToolset, AgentHarness, ChatStreamer, DEFAULT_GLOBAL_CONCURRENCY, HarnessConfig,
    HookEngine, LoopInterceptor, MemoryCapture, MemoryToolset, MultiTurnAgent,
    MultiTurnAgentConfig, QuestionToolset, RoutingCoordinator, SubagentToolFactory,
    SubagentToolset, TokenPricing, WorkspaceToolset, load_memory_prompt,
};
use meerai_common::definitions::{
    AgentDefinition, SkillDefinition, load_workspace_only_definitions,
};
use meerai_common::hooks::load_hooks_for_run;
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_common::providers::{
    ProviderCatalog, RuntimeProviderState, canonical_provider_id, resolve_credential,
};
use meerai_common::secrets::{Credential, McpCredential, SecretStore};
use meerai_common::settings::{
    AppSettings, ContextSettings, find_project_root, load_project_settings, load_user_settings,
    merge_project_settings, save_user_settings,
};
use meerai_common::workspace_tools::load_workspace_custom_tools;
use meerai_core::{PermissionAction, Toolset};
use meerai_mcp::{
    McpAuthConfig, McpAuthResolver, McpRegistry, McpServerConfig, ResolvedMcpAuth,
    build_hub_workspace_setup, mcp_vault_key,
};
use meerai_policy::{
    ActionSelector, ApprovalMode, DirAccessLevel, DirPermissionRule, Effect, PermissionRule,
    ToolPermissionRule, parse_approval_mode,
};
use meerai_session::{Session, SessionConfig, SessionId};
use meerai_skills::{LoopToolset, SkillToolset, new_loop_handle};
use meerai_store::{
    HubAgentCapabilities, HubAgentRole, HubDirAccess, HubDirPermission, HubPermissionLevel,
    HubToolProfile, Store,
};
use meerai_tools::search_as_code::ScriptRuntime;
use meerai_tools::{CodeTools, ExecutionWorld, LspToolset, RepoMapToolset, SearchAsCodeToolset};

use crate::custom_tools::CustomWorkspaceToolset;
use crate::toolsets::{
    AllowlistToolset, CapabilityToolsToolset, DisabledToolsToolset, EngineAcpSpawner, build_policy,
    build_workspace_toolsets, build_workspace_toolsets_for_profile, last_loop_state,
    matches_tool_pattern, parse_allowed_tools, tighten_only_rules,
};

#[cfg(feature = "host")]
mod opener;

pub const FALLBACK_PROVIDER: &str = "opencode-go";

pub type HubToolsetFactory =
    Arc<dyn Fn(&str, Option<&str>) -> Option<Box<dyn Toolset>> + Send + Sync>;
pub type HubEnvResolverFactory =
    Arc<dyn Fn(&str) -> Option<meerai_tools::SharedEnvResolver> + Send + Sync>;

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
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = Command::new("open");
        command.arg(url);
        command
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]).arg(url);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = Command::new("xdg-open");
        command.arg(url);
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
    pub shared_routing: Option<Arc<RoutingCoordinator>>,
    pub hub_toolset_factory: Option<HubToolsetFactory>,
    pub hub_env_resolver_factory: Option<HubEnvResolverFactory>,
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

    pub fn memory_prompt_block(&self, context: Option<&ContextSettings>) -> Option<String> {
        let bytes = context
            .and_then(|context| context.memory_prompt_bytes)
            .unwrap_or(meerai_store::DEFAULT_MEMORY_PROMPT_BYTES as u64)
            as usize;
        let project_root = find_project_root(&self.workspace_root);
        self.store()
            .ok()
            .and_then(|store| load_memory_prompt(&store, &project_root, bytes))
    }

    pub fn resolve_session_provider_model(
        &self,
        meta_provider: Option<&str>,
        meta_model: Option<&str>,
    ) -> (String, String) {
        let (catalog, runtime_provider) = {
            let rt = self
                .runtime
                .read()
                .ok()
                .map(|rt| (rt.catalog.clone(), rt.active_provider.clone()));
            match rt {
                Some((catalog, provider)) => (Some(catalog), provider),
                None => (None, self.default_provider.clone()),
            }
        };
        resolve_session_model(
            catalog.as_ref(),
            &runtime_provider,
            &self.settings,
            &self.default_provider,
            &self.default_model,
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
        let pref_model = agent_model.or(ws_model).or(fallback_model);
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
        let tool_profile = hub_agent.as_ref().map(|agent| {
            if let Some(orch) = &hub_orchestrator {
                clamp_tool_profile_rank(agent.tool_profile, orch.tool_profile)
            } else {
                agent.tool_profile
            }
        });
        let effective_read_only =
            read_only || matches!(tool_profile, Some(HubToolProfile::Readonly));
        let mode = if effective_read_only {
            ApprovalMode::Plan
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
        let effective_caps: Option<HubAgentCapabilities> = hub_agent.as_ref().and_then(|agent| {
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
                if let Some(req) = agent.capabilities.as_ref().or(orch.capabilities.as_ref()) {
                    return Some(meerai_hub::clamp_worker_capabilities(
                        req,
                        orch,
                        ws_dirs,
                        effective_profile,
                        effective_mode,
                    ));
                }
            }
            agent.capabilities.clone()
        });
        let workspace_root = session.meta().cwd;
        let policy_project_root = hub_agent
            .as_ref()
            .map(|agent| PathBuf::from(&agent.workspace))
            .unwrap_or_else(|| find_project_root(&workspace_root));
        let settings = self.settings_for(&policy_project_root);
        let mut policy = build_policy(mode, settings.permissions.as_ref(), &workspace_root)?;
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
                            if effective_read_only {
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
            let extra: Vec<PathBuf> = workspace
                .dirs
                .iter()
                .map(|dir| PathBuf::from(&dir.path))
                .filter(|root| root != &workspace_root)
                .collect();
            if !extra.is_empty() {
                policy = policy.with_extra_workspace_roots(extra);
            }
        }

        let ws_catalog =
            is_hub_agent.then(|| load_workspace_only_definitions(&policy_project_root));
        let mut system = system;
        let mut agent_rules = Vec::new();
        let mut capability_allows = Vec::new();
        if let Some(agent) = &hub_agent {
            #[cfg(feature = "hub")]
            if agent.role == HubAgentRole::Orchestrator {
                if !system.is_empty() {
                    system.push_str("\n\n");
                }
                system.push_str(meerai_hub::DEFAULT_CEO_ORCHESTRATOR_INSTRUCTIONS);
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
        if let Some(caps) = &effective_caps {
            for grant in &caps.mcp_servers {
                let resource = if grant.server == "*" {
                    "*/*".to_string()
                } else {
                    format!("{}/*", grant.server)
                };
                match grant.permission {
                    HubPermissionLevel::Deny => agent_rules.push(PermissionRule {
                        action: ActionSelector::Action(PermissionAction::Mcp),
                        resource,
                        effect: Effect::Deny,
                    }),
                    HubPermissionLevel::Ask => agent_rules.push(PermissionRule {
                        action: ActionSelector::Action(PermissionAction::Mcp),
                        resource,
                        effect: Effect::Ask,
                    }),
                    HubPermissionLevel::Allow => capability_allows.push(PermissionRule {
                        action: ActionSelector::Action(PermissionAction::Mcp),
                        resource,
                        effect: Effect::Allow,
                    }),
                }
            }
            for grant in &caps.subagents {
                match grant.permission {
                    HubPermissionLevel::Deny => agent_rules.push(PermissionRule {
                        action: ActionSelector::Action(PermissionAction::Subagent),
                        resource: grant.agent_type.clone(),
                        effect: Effect::Deny,
                    }),
                    HubPermissionLevel::Ask => agent_rules.push(PermissionRule {
                        action: ActionSelector::Action(PermissionAction::Subagent),
                        resource: grant.agent_type.clone(),
                        effect: Effect::Ask,
                    }),
                    HubPermissionLevel::Allow => capability_allows.push(PermissionRule {
                        action: ActionSelector::Action(PermissionAction::Subagent),
                        resource: grant.agent_type.clone(),
                        effect: Effect::Allow,
                    }),
                }
            }
            if !caps.tools.is_empty() {
                let tool_rules = caps
                    .tools
                    .iter()
                    .map(|grant| ToolPermissionRule {
                        pattern: grant.tool.clone(),
                        effect: match grant.permission {
                            HubPermissionLevel::Deny => Effect::Deny,
                            HubPermissionLevel::Ask => Effect::Ask,
                            HubPermissionLevel::Allow => Effect::Allow,
                        },
                    })
                    .collect();
                policy = policy.with_tool_rules(tool_rules);
            }
        }
        if !agent_rules.is_empty() {
            policy = policy.with_agent_rules(agent_rules);
        }
        if !capability_allows.is_empty() {
            policy = policy.with_capability_allows(capability_allows);
        }

        let effective_hooks = if is_hub_agent {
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
        let (effective_skills, custom_agents) = if let Some(catalog) = ws_catalog {
            let agents = catalog
                .agents
                .into_iter()
                .filter(|agent| {
                    agent.enabled && !settings.disabled_subagents.iter().any(|d| d == &agent.id)
                })
                .collect();
            (Arc::new(catalog.skills), agents)
        } else {
            (Arc::clone(&self.skill_catalog), self.custom_agents.clone())
        };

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
                if !effective_read_only
                    && grant.permission == HubDirAccess::ReadWrite
                    && !writable.contains(&root)
                {
                    writable.push(root);
                }
            }
            (readable, writable)
        } else {
            let mut readable = vec![workspace_root.clone()];
            let mut writable = if effective_read_only {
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
                    if !effective_read_only
                        && dir.permission == HubDirPermission::Edit
                        && !writable.contains(&root)
                    {
                        writable.push(root);
                    }
                }
            }
            (readable, writable)
        };

        let external_dir_notes: Vec<String> = if is_hub_worker {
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
        let network_policy = if effective_read_only || mode == ApprovalMode::Plan {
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
                .unwrap_or(meerai_tools::NetworkPolicy::Deny);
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
            settings_network.unwrap_or(meerai_tools::NetworkPolicy::Deny)
        };

        let custom_writable_roots = writable_roots.clone();
        let hub_env_resolver = agent_id
            .as_deref()
            .and_then(|aid| self.hub_env_resolver_factory.as_ref().and_then(|f| f(aid)));
        let mut code_tools = CodeTools::new(workspace_root.clone())
            .with_writable_roots(writable_roots)
            .with_readable_roots(readable_roots.clone())
            .with_sensitive_env_vars(self.sensitive_env_vars.clone())
            .with_execution_world(self.execution_world.clone())
            .with_require_sandbox(require_for_shell)
            .with_strict_env(strict_env)
            .with_network_policy(network_policy.clone());
        if let Some(resolver) = hub_env_resolver.clone() {
            code_tools = code_tools.with_env_resolver(resolver);
        }
        let repo_map =
            RepoMapToolset::new(workspace_root.clone()).with_readable_roots(readable_roots.clone());
        let lsp = LspToolset::new(workspace_root.clone()).with_readable_roots(readable_roots);
        let mut sac = SearchAsCodeToolset::new(workspace_root.clone())
            .with_sensitive_env_vars(self.sensitive_env_vars.clone())
            .with_execution_world(self.execution_world.clone())
            .with_require_sandbox(require_for_scripts)
            .with_strict_env(strict_env)
            .with_network_policy(network_policy);
        if let Some(resolver) = hub_env_resolver.clone() {
            sac = sac.with_env_resolver(resolver);
        }
        if let Some(runtime) = self.script_runtime {
            sac = sac.with_runtime(runtime);
        }
        let mut initial_tools = build_workspace_toolsets_for_profile(
            &code_tools,
            &repo_map,
            &lsp,
            &sac,
            effective_read_only,
            tool_profile,
        );
        let memory_project_root = policy_project_root.clone();
        let memory_store = if effective_read_only {
            None
        } else {
            shared_store.clone()
        };
        if let Some(store) = &memory_store {
            initial_tools.push(Box::new(
                MemoryToolset::new(store.clone(), &memory_project_root)
                    .with_source_session(Some(session.id().clone())),
            ));
            initial_tools.push(Box::new(QuestionToolset));
            if !is_hub_agent {
                initial_tools.push(Box::new(WorkspaceToolset));
            }
        }
        if effective_skills.iter().any(|skill| skill.model_invocable) {
            initial_tools.push(Box::new(SkillToolset::new(effective_skills)));
        }
        if let (Some(aid), Some(factory)) = (agent_id.as_deref(), self.hub_toolset_factory.as_ref())
            && let Some(hub_tools) = factory(aid, Some(session.id().as_str()))
        {
            initial_tools.push(hub_tools);
        }
        if !effective_read_only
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
        if is_hub_agent && !effective_read_only && mode != ApprovalMode::Plan {
            let allow_full = tool_profile.is_none_or(|p| p == HubToolProfile::Full);
            #[cfg(feature = "hub")]
            let allow_scoped = {
                let trust_root = std::fs::canonicalize(&policy_project_root)
                    .unwrap_or_else(|_| policy_project_root.clone());
                matches!(
                    tool_profile,
                    Some(HubToolProfile::Content | HubToolProfile::Support)
                ) && shared_store
                    .as_ref()
                    .is_some_and(|s| meerai_hub::workspace_tools_is_trusted(&trust_root, s))
            };
            #[cfg(not(feature = "hub"))]
            let allow_scoped = false;
            if allow_full || allow_scoped {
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
                        self.execution_world.clone(),
                        self.sensitive_env_vars.clone(),
                        require_for_shell,
                        strict_env,
                        allowed_custom,
                    );
                    if let Some(resolver) = hub_env_resolver.clone() {
                        custom_toolset = custom_toolset.with_env_resolver(resolver);
                    }
                    initial_tools.push(Box::new(custom_toolset));
                }
            }
        }
        let mcp_registry = self.mcp_registry(&policy_project_root).await;
        let plan_mode = mode == ApprovalMode::Plan;
        let filter_mcp_by_caps = effective_caps
            .as_ref()
            .is_some_and(|caps| is_hub_worker || !caps.mcp_servers.is_empty());
        // Policy denies every `mcp` call in plan mode, so registering a server
        // would spend prompt budget on tools that cannot run.
        let mcp_toolsets = if plan_mode || effective_read_only {
            Vec::new()
        } else {
            mcp_registry.toolsets_filtered(false).await
        };
        let mut allowed_mcp_servers: Vec<String> = Vec::new();
        for (server, connection) in mcp_toolsets {
            if filter_mcp_by_caps
                && effective_caps
                    .as_ref()
                    .is_some_and(|caps| !mcp_server_allowed(caps, &server))
            {
                continue;
            }
            let Some(config) = mcp_registry.server(&server).cloned() else {
                continue;
            };
            allowed_mcp_servers.push(server);
            initial_tools.push(Box::new(McpRegistry::build_toolset(
                connection,
                config.timeout_ms,
            )));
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
        let mcp_for_subagents = mcp_registry.clone();
        let subagent_mcp_allowlist = filter_mcp_by_caps.then_some(allowed_mcp_servers);
        let subagent_tool_grants = effective_caps
            .as_ref()
            .filter(|caps| !caps.tools.is_empty())
            .map(|caps| caps.tools.clone());
        let subagent_factory: SubagentToolFactory = Arc::new(move |sub_ro| {
            let effective_sub_ro = sub_ro || effective_read_only;
            let mut tools =
                build_workspace_toolsets(&code_tools, &repo_map, &lsp, &sac, effective_sub_ro);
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

        let mut agent = MultiTurnAgent::with_streamer(
            self.streamer.clone(),
            model_spec,
            initial_tools,
            system,
            MultiTurnAgentConfig::default(),
        );
        agent.set_provider(canonical_provider_id(provider));
        let mut config = self.harness_config(provider, model, &settings);
        if effective_read_only {
            config.auto_memory = false;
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
        if !effective_read_only {
            let state = new_loop_handle();
            if let Some(saved) = last_loop_state(&session) {
                *state.lock() = saved;
            }
            agent.set_loop_handle(state.clone());
            agent.add_tool(LoopToolset::new(state.clone()));
            agent.add_shared_interceptor(Arc::new(LoopInterceptor::new(state)));
            agent.set_hooks(effective_hooks.clone());
            if let Some(store) = memory_store {
                agent.set_memory_capture(MemoryCapture::new(
                    store,
                    &memory_project_root,
                    Some(session.id().clone()),
                ));
            }
        }
        agent.set_post_edit_diagnostics(
            settings
                .context
                .as_ref()
                .and_then(|context| context.post_edit_diagnostics)
                .unwrap_or(false),
        );
        let allowlist_permits_subagent = agent_allowlist.is_empty()
            || agent_allowlist
                .iter()
                .any(|pattern| matches_tool_pattern(pattern, "subagent-run"));
        let subagent_access = allowlist_permits_subagent
            .then(|| {
                resolve_subagent_access(is_hub_worker, effective_read_only, effective_caps.as_ref())
            })
            .flatten()
            .and_then(|allowed_types| {
                if settings.disabled_subagents.is_empty() {
                    return Some(allowed_types);
                }
                let filtered: Vec<String> = match allowed_types {
                    Some(list) => list
                        .into_iter()
                        .filter(|id| !settings.disabled_subagents.iter().any(|d| d == id))
                        .collect(),
                    None => meerai_agents::builtin_agents()
                        .iter()
                        .map(|a| a.id.to_string())
                        .chain(custom_agents.iter().map(|a| a.id.clone()))
                        .filter(|id| !settings.disabled_subagents.iter().any(|d| d == id))
                        .collect(),
                };
                (!filtered.is_empty()).then_some(Some(filtered))
            });
        if let Some(allowed_types) = subagent_access {
            let mut subagent_tool = SubagentToolset::from_agent(&agent, subagent_factory.clone())
                .with_hooks(effective_hooks)
                .with_custom_agents(custom_agents.clone());
            if let Some(types) = allowed_types {
                subagent_tool = subagent_tool.with_allowed_agent_types(types);
            }
            agent.add_tool(subagent_tool);
            agent.set_subagent_support(subagent_factory, custom_agents);
        }
        let plan_usage = config.plan_usage;
        if let Ok(mut runtime) = self.runtime.write() {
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
                });
            }
        }
        config
    }

    pub async fn mcp_registry(&self, project_root: &Path) -> McpRegistry {
        let mut guard = self.mcp.lock().await;
        if let Some(registry) = guard.get(project_root) {
            return registry.clone();
        }
        let registry = if self.paths.profile == RuntimeProfile::Hub {
            let user = self.user_settings_snapshot();
            let trusted = user
                .mcp
                .as_ref()
                .and_then(|mcp| mcp.trusted_hash(project_root));
            let report = build_hub_workspace_setup(project_root, trusted);
            let resolver = self.hub_mcp_auth_resolver(project_root, &report.configs);
            McpRegistry::new(report.configs, project_root).with_auth_resolver(resolver)
        } else {
            let user = self.user_settings_snapshot();
            let trusted = user
                .mcp
                .as_ref()
                .and_then(|mcp| mcp.trusted_hash(project_root));
            let report =
                meerai_mcp::build_setup(self.paths.config_dir.as_deref(), project_root, trusted);
            // Keep every merged server so reports can still explain a disabled or
            // unsupported entry. Only connectable ones are ever started.
            McpRegistry::new(report.configs, project_root)
        };
        guard.insert(project_root.to_path_buf(), registry.clone());
        registry
    }

    pub async fn invalidate_mcp_registry(&self, project_root: &Path) {
        let mut guard = self.mcp.lock().await;
        if let Some(registry) = guard.remove(project_root) {
            registry.retire();
        }
        let canonical = std::fs::canonicalize(project_root).ok();
        if let Some(canon) = canonical
            && let Some(registry) = guard.remove(&canon)
        {
            registry.retire();
        }
    }

    fn hub_mcp_auth_resolver(
        &self,
        project_root: &Path,
        configs: &[McpServerConfig],
    ) -> McpAuthResolver {
        let canonical = std::fs::canonicalize(project_root)
            .unwrap_or_else(|_| project_root.to_path_buf())
            .to_string_lossy()
            .trim_end_matches(['/', '\\'])
            .to_string();
        let workspace_key = if canonical.is_empty() {
            "/".to_string()
        } else {
            canonical
        };
        let secrets = Arc::clone(&self.secrets);
        let configs = configs.to_vec();
        Arc::new(move |server_name: &str| -> Option<ResolvedMcpAuth> {
            let key = mcp_vault_key(&workspace_key, server_name);
            let cred = secrets.read_credential(&key).ok().flatten()?;
            let mcp_cred = cred.mcp()?;
            let server_cfg = configs.iter().find(|s| s.name == server_name);
            match mcp_cred {
                McpCredential::Bearer { token } => {
                    let header_name = match server_cfg.map(|s| &s.auth) {
                        Some(McpAuthConfig::Bearer {
                            header_name: Some(name),
                        }) if !name.trim().is_empty() => name.trim().to_string(),
                        _ => "Authorization".to_string(),
                    };
                    let header_value = if header_name.eq_ignore_ascii_case("authorization")
                        && !token.to_ascii_lowercase().starts_with("bearer ")
                    {
                        format!("Bearer {token}")
                    } else {
                        token.clone()
                    };
                    Some(ResolvedMcpAuth {
                        bearer_header: Some((header_name, header_value)),
                        extra_env: BTreeMap::new(),
                    })
                }
                McpCredential::OAuth { access_token, .. } => Some(ResolvedMcpAuth {
                    bearer_header: Some((
                        "Authorization".to_string(),
                        format!("Bearer {access_token}"),
                    )),
                    extra_env: BTreeMap::new(),
                }),
                McpCredential::Env { values } => Some(ResolvedMcpAuth {
                    bearer_header: None,
                    extra_env: values.clone(),
                }),
            }
        })
    }

    pub fn load_merged_settings(&self) -> (AppSettings, AppSettings, Vec<String>) {
        let project_root = find_project_root(&self.workspace_root);
        let user = self.user_settings_snapshot();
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
    let rank = |mode: ApprovalMode| match mode {
        ApprovalMode::Plan => 0u8,
        ApprovalMode::Ask => 1,
        ApprovalMode::Auto => 2,
    };
    if rank(requested) <= rank(ceiling) {
        requested
    } else {
        ceiling
    }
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

fn resolve_subagent_access(
    is_hub_worker: bool,
    effective_read_only: bool,
    caps: Option<&HubAgentCapabilities>,
) -> Option<Option<Vec<String>>> {
    let grants = caps.map(|c| c.subagents.as_slice()).unwrap_or(&[]);
    if !is_hub_worker {
        if effective_read_only {
            return None;
        }
        if grants.is_empty() {
            return Some(None);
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
            return Some(None);
        }
        return (!allowed.is_empty()).then_some(Some(allowed));
    }
    if grants.is_empty() {
        return None;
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
            return Some(Some(vec![
                "explore".into(),
                "plan".into(),
                "research".into(),
                "review".into(),
            ]));
        }
        return Some(None);
    }
    (!allowed.is_empty()).then_some(Some(allowed))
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
