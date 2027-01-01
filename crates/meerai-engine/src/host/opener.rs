use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use futures::FutureExt;
use meerai_acp::{
    AGY, AcpPreset, AcpStart, AcpWorkerConfig, find_preset, preset_for_harness, spawn_acp_worker,
};
use meerai_agents::spawn_worker;
use meerai_common::definitions::{DefinitionCatalog, validate_agent_model};
use meerai_common::hooks::load_hooks_for_run;
use meerai_common::providers::{
    CustomProviderSpec, ProviderAuthKind, ProviderCatalog, canonical_provider_id, check_key_status,
    is_bundled_provider, normalize_custom_provider_id, tracks_model_history,
    validate_custom_provider_spec,
};
use meerai_common::secrets::Credential;
use meerai_common::settings::{ContextSettings, EffortLevel, Temperature, find_project_root};
use meerai_core::Toolset;
use meerai_host::{
    AcpPresetInfo, Backend, ChatGptLogin, ChatGptLoginOutcome, HostAgentInfo, HostAuthKind,
    HostCustomProviderOutcome, HostCustomProviderRequest, HostDefaultSamplingUpdate,
    HostDefinitionInfo, HostDefinitionsDiagnostics, HostInfoSnapshot, HostLlamaServerConfig,
    HostMcpAuthEvent, HostMcpAuthKind, HostMcpAuthStatus, HostMcpOAuthStart, HostMcpServerInfo,
    HostMcpStatus, HostModelItem, HostPalette, HostPromptCompletion, HostProviderItem,
    HostProviderProbe, HostProvidersSnapshot, HostReloadOutcome, HostReloadPayload,
    HostSettingsUpdate, HostSettingsView, HostShadowedDefinition, HostSkillInfo, OpenedSession,
    ResolvedAgentApplication, ResolvedModelSelection, ResolvedSkillApplication, SamplingFieldPatch,
    SessionOpener, StudioSessionPolicy, StudioSessionToolProfile, current_branch,
};
use meerai_policy::{ApprovalMode, parse_approval_mode, rules_from_yaml};
use meerai_providers::secrets::open_vault_for_store_with_env;
use meerai_session::{
    LoggedEvent, Session, SessionId, SessionSummary, TurnId, delete_session, list_sessions,
};
use meerai_skills::SKILL_TOOL;
use meerai_tools::{CodeTools, LspToolset, RepoMapToolset, SearchAsCodeToolset};

use crate::mcp_auth::{
    EngineMcpAuthKind, EngineMcpAuthStatus, McpAuthNotice, McpAuthToolset, McpSearchToolset,
    canonical_path_buf,
};
use crate::toolsets::{EngineAcpSpawner, build_workspace_toolsets, load_definitions_for_paths};

use super::{EngineStudioPolicy, EngineStudioToolProfile, SessionHost, open_browser};

fn convert_studio_policy(policy: StudioSessionPolicy) -> EngineStudioPolicy {
    EngineStudioPolicy {
        project_id: policy.project_id,
        role_id: policy.role_id,
        tool_profile: match policy.tool_profile {
            StudioSessionToolProfile::Readonly => EngineStudioToolProfile::Readonly,
            StudioSessionToolProfile::Coordinator => EngineStudioToolProfile::Coordinator,
            StudioSessionToolProfile::Creative => EngineStudioToolProfile::Creative,
            StudioSessionToolProfile::Full => EngineStudioToolProfile::Full,
        },
        approval_mode: policy.approval_mode,
        mcp_servers: policy.mcp_servers,
        ask_mcp_servers: policy.ask_mcp_servers,
        max_cost_usd: policy.max_cost_usd,
        allow_custom_workspace_tools: policy.allow_custom_workspace_tools,
        read_only_drift: policy.read_only_drift,
        extra_roots: policy.extra_roots,
    }
}

struct HostLoginInteraction {
    url_tx: tokio::sync::Mutex<Option<tokio::sync::oneshot::Sender<String>>>,
    paste_rx: tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<String>>,
    cancel_rx: tokio::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
}

#[async_trait]
impl meerai_providers::oauth::LoginInteraction for HostLoginInteraction {
    async fn present_url(&self, url: &str) -> Result<()> {
        let _ = open_browser(url);
        if let Some(tx) = self.url_tx.lock().await.take() {
            let _ = tx.send(url.to_string());
        }
        Ok(())
    }

    async fn read_pasted_input(&self) -> Result<String> {
        let mut paste = self.paste_rx.lock().await;
        let cancel = self.cancel_rx.lock().await.take();
        match cancel {
            Some(cancel) => tokio::select! {
                line = paste.recv() => line.context("ChatGPT sign-in was cancelled"),
                _ = cancel => bail!("ChatGPT sign-in cancelled"),
            },
            None => paste.recv().await.context("ChatGPT sign-in was cancelled"),
        }
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic".to_string()
    }
}

async fn run_blocking<T>(task: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T>
where
    T: Send + 'static,
{
    tokio::task::spawn_blocking(task)
        .await
        .map_err(|err| anyhow::anyhow!("session task failed: {err}"))?
}

fn llama_preset_to_probed(
    preset: &meerai_common::llama_cpp::LlamaCppModelPreset,
    load_state: meerai_common::providers::ModelLoadState,
) -> meerai_common::providers::ProbedModelInfo {
    meerai_common::providers::ProbedModelInfo {
        id: preset.id.clone(),
        load_state,
        context_window: preset.ctx_size,
        supports_vision: (preset.mmproj.is_some() || preset.image_max_tokens.is_some())
            .then_some(true),
        default_temperature: preset.temp,
        default_top_p: preset.top_p,
        default_top_k: preset.top_k,
        ..meerai_common::providers::ProbedModelInfo::default()
    }
}

impl SessionHost {
    fn local_models_config(&self) -> meerai_common::local_models::SharedLocalModelsConfig {
        self.local_models
            .config_dir
            .as_deref()
            .map(meerai_common::local_models::load_shared_local_models_config)
            .unwrap_or_default()
    }

    fn update_local_models_config(
        &self,
        mutate: impl FnOnce(&mut meerai_common::local_models::SharedLocalModelsConfig),
    ) -> Result<()> {
        let Some(dir) = self.local_models.config_dir.as_deref() else {
            bail!("no shared config directory available for local models");
        };
        let mut cfg = meerai_common::local_models::load_shared_local_models_config(dir);
        mutate(&mut cfg);
        meerai_common::local_models::save_shared_local_models_config(dir, &cfg)
    }

    fn llama_models_ini_path(&self) -> Option<PathBuf> {
        self.local_models
            .config_dir
            .as_deref()
            .map(meerai_common::llama_cpp::models_ini_path_for_dir)
    }

    fn llama_cpp_base_url(&self) -> String {
        if let Some(url) = self
            .local_models_config()
            .llama_cpp_base_url
            .filter(|u| !u.trim().is_empty())
        {
            return url;
        }
        self.runtime
            .read()
            .ok()
            .and_then(|rt| {
                rt.catalog
                    .provider("llama-cpp")
                    .and_then(|provider| rt.effective_base_url(provider))
            })
            .unwrap_or_else(|| meerai_common::llama_cpp::DEFAULT_LLAMA_CPP_BASE_URL.to_string())
    }

    fn mlx_base_url(&self) -> String {
        if let Some(url) = self
            .local_models_config()
            .mlx_base_url
            .filter(|u| !u.trim().is_empty())
        {
            return url;
        }
        self.runtime
            .read()
            .ok()
            .and_then(|rt| {
                rt.catalog
                    .provider("mlx")
                    .and_then(|provider| rt.effective_base_url(provider))
            })
            .unwrap_or_else(|| meerai_common::mlx::DEFAULT_MLX_BASE_URL.to_string())
    }

    fn mlx_options(&self) -> meerai_common::mlx::MlxServerOptions {
        self.local_models_config().mlx_options.unwrap_or_default()
    }

    fn ollama_base_url(&self) -> String {
        self.runtime
            .read()
            .ok()
            .and_then(|rt| {
                rt.catalog
                    .provider("ollama")
                    .and_then(|provider| rt.effective_base_url(provider))
            })
            .unwrap_or_else(|| "http://127.0.0.1:11434".to_string())
    }

    fn llama_cpp_cache_dir_override(&self) -> Option<String> {
        self.local_models_config().llama_cpp_cache_dir
    }

    fn hf_download_dir_override(&self) -> Option<String> {
        self.local_models_config().hf_download_dir
    }

    fn apply_llama_presets_to_catalog(
        &self,
        presets: &[meerai_common::llama_cpp::LlamaCppModelPreset],
    ) {
        let user_settings = self.user_settings_snapshot();
        let existing_states = self
            .probed_load_states
            .lock()
            .ok()
            .map(|states| states.clone())
            .unwrap_or_default();
        let mut probed: Vec<meerai_common::providers::ProbedModelInfo> = presets
            .iter()
            .map(|preset| {
                let state = existing_states
                    .get(&("llama-cpp".to_string(), preset.id.clone()))
                    .copied()
                    .unwrap_or(meerai_common::providers::ModelLoadState::Unloaded);
                llama_preset_to_probed(preset, state)
            })
            .collect();
        if let Ok(mut rt) = self.runtime.write() {
            let live_extras: Vec<meerai_common::providers::ProbedModelInfo> = rt
                .catalog
                .models_for_provider("llama-cpp")
                .into_iter()
                .filter_map(|info| {
                    if probed.iter().any(|p| p.id == info.id) {
                        return None;
                    }
                    let state = existing_states
                        .get(&("llama-cpp".to_string(), info.id.clone()))
                        .copied()?;
                    (state != meerai_common::providers::ModelLoadState::Unloaded).then(|| {
                        meerai_common::providers::ProbedModelInfo {
                            id: info.id.clone(),
                            load_state: state,
                            context_window: info.context_window,
                            effort_levels: info.effort_levels.clone(),
                            supports_vision: info.supports_vision,
                            supports_tools: info.supports_tools,
                            ..meerai_common::providers::ProbedModelInfo::default()
                        }
                    })
                })
                .collect();
            probed.extend(live_extras);
            rt.catalog
                .sync_provider_models("llama-cpp", &probed, &user_settings);
        }
        let keep_ids: std::collections::HashSet<&str> =
            probed.iter().map(|p| p.id.as_str()).collect();
        if let Ok(mut states) = self.probed_load_states.lock() {
            states.retain(|(p, id), _| p != "llama-cpp" || keep_ids.contains(id.as_str()));
        }
    }

    fn sync_llama_presets_from_disk(&self) {
        if let Some(ini_path) = self.llama_models_ini_path()
            && ini_path.is_file()
            && let Ok(raw) = std::fs::read_to_string(&ini_path)
        {
            let parsed = meerai_common::llama_cpp::parse_models_ini(&raw);
            let effective: Vec<_> = parsed
                .models
                .iter()
                .map(|preset| parsed.effective_preset(preset))
                .collect();
            self.apply_llama_presets_to_catalog(&effective);
        }
    }

    pub async fn build_opened_session(
        &self,
        session: Session,
        provider: String,
        model: String,
    ) -> Result<OpenedSession> {
        self.build_opened_session_with(session, provider, model, false)
            .await
    }

    pub async fn build_opened_session_with(
        &self,
        session: Session,
        provider: String,
        model: String,
        transient: bool,
    ) -> Result<OpenedSession> {
        self.build_opened_session_inner(session, provider, model, transient, None, None)
            .await
    }

    pub async fn build_opened_session_inner(
        &self,
        session: Session,
        provider: String,
        model: String,
        transient: bool,
        agent_id: Option<String>,
        max_turn_secs_override: Option<u64>,
    ) -> Result<OpenedSession> {
        self.build_opened_session_with_studio_policy(
            session,
            provider,
            model,
            transient,
            agent_id,
            max_turn_secs_override,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn build_opened_session_with_studio_policy(
        &self,
        session: Session,
        provider: String,
        model: String,
        transient: bool,
        agent_id: Option<String>,
        max_turn_secs_override: Option<u64>,
        studio_policy: Option<StudioSessionPolicy>,
    ) -> Result<OpenedSession> {
        let meta = session.meta();
        if let Some(preset) = meta.harness.as_deref().and_then(preset_for_harness) {
            let start = meta
                .remote_session_id
                .clone()
                .map(|id| AcpStart::Load { session_id: id })
                .unwrap_or(AcpStart::New);
            return self.build_acp_opened_session(session, preset, start);
        }
        let events = session.events();
        let approval_mode = if transient {
            ApprovalMode::Plan
        } else {
            meta.approval_mode
                .as_deref()
                .and_then(parse_approval_mode)
                .unwrap_or(self.approval_mode)
        };
        let is_hub = agent_id.is_some();
        let system = if is_hub {
            if let Some((aid, Ok(store))) = agent_id.as_deref().zip(Some(self.store()))
                && let Ok(Some(agent)) = store.hub().get_agent(aid)
            {
                let ws_root = Path::new(&agent.workspace);
                let ws_settings = self.settings_for(ws_root);
                let mem_root =
                    (agent.role != meerai_store::HubAgentRole::Orchestrator).then_some(ws_root);
                let mem_scope = agent
                    .worker_type
                    .as_deref()
                    .and_then(|wt| meerai_store::MemoryScope::worker_type(wt).ok())
                    .unwrap_or(meerai_store::MemoryScope::Workspace);
                let mut composed = self
                    .compose_session_system_in_scope(
                        &meta.cwd,
                        mem_root,
                        &mem_scope,
                        ws_settings.context.as_ref(),
                        false,
                    )
                    .await;
                if agent.role == meerai_store::HubAgentRole::Worker {
                    let writable = agent.tool_profile != meerai_store::HubToolProfile::Readonly
                        && !agent.approval_mode.eq_ignore_ascii_case("plan");
                    let runtime_body = meerai_host::binaries::format_workspace_environment_section(
                        ws_root,
                        self.paths.data_dir.as_deref(),
                        meerai_host::binaries::HUB_BINARY_IDS,
                        writable,
                        "hub_cache",
                        "call `hub-request_permission(kind: \"binary\", target: \"{id}\", level: \"allow\", reason: \"...\")`",
                    );
                    if !composed.is_empty() {
                        composed.push_str("\n\n");
                    }
                    composed.push_str("## Workspace Runtime & Tools\n");
                    composed.push_str(&runtime_body);
                    composed.push_str(
                        "\n- Blocked or inaccessible URL? Call `hub-request_permission(kind: \"network\", target: \"<host-or-url>\", level: \"allow\", reason: \"...\")` to escalate whitelisting.",
                    );
                }
                composed
            } else {
                self.base_system.clone()
            }
        } else {
            let project_root = find_project_root(&meta.cwd);
            let ws_settings = self.settings_for(&meta.cwd);
            self.compose_session_system(
                &meta.cwd,
                Some(&project_root),
                ws_settings.context.as_ref(),
                true,
            )
            .await
        };
        let mut agent = self
            .build_agent_with_studio_policy(
                session,
                &provider,
                &model,
                system,
                transient,
                approval_mode,
                agent_id,
                max_turn_secs_override,
                studio_policy.map(convert_studio_policy),
            )
            .await?;
        let approval_mode = if let Some(harness) = agent.harness().filter(|_| is_hub) {
            let mode = harness.policy.mode();
            if meta.approval_mode.as_deref() != Some(mode.label()) {
                harness.session.set_approval_mode(mode.label()).await?;
            }
            mode
        } else {
            approval_mode
        };
        if is_hub {
            agent.set_loop_auto_continue(false);
            agent.set_auto_recovery(false);
        }
        let session_effort = agent.harness().and_then(|harness| harness.config.effort);
        let session_temperature = agent
            .harness()
            .and_then(|harness| harness.config.temperature)
            .and_then(|value| meerai_common::settings::Temperature::new(value).effective())
            .map(meerai_common::settings::Temperature::new);
        let (cmd_tx, event_rx) = spawn_worker(agent);
        Ok(OpenedSession {
            session_id: meta.id,
            title: meta.title,
            backend: Backend::Native,
            provider,
            model,
            approval_mode,
            transient,
            effort: session_effort,
            temperature: session_temperature,
            cwd: meta.cwd,
            events,
            cmd_tx,
            event_rx,
        })
    }

    pub fn build_acp_opened_session(
        &self,
        session: Session,
        preset: AcpPreset,
        start: AcpStart,
    ) -> Result<OpenedSession> {
        let meta = session.meta();
        let events = session.events();
        let acp_cwd = if meta.cwd.as_os_str().is_empty() {
            self.workspace_root.clone()
        } else {
            meta.cwd.clone()
        };
        let (cmd_tx, event_rx) = spawn_acp_worker(AcpWorkerConfig {
            session,
            preset,
            cwd: acp_cwd,
            start,
        });
        let approval_mode = meta
            .approval_mode
            .as_deref()
            .and_then(parse_approval_mode)
            .unwrap_or(self.approval_mode);
        let provider = format!("acp:{}", preset.id);
        let model = meta
            .model
            .clone()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| preset.id.to_string());
        Ok(OpenedSession {
            session_id: meta.id,
            title: meta.title,
            backend: Backend::Acp {
                preset: preset.id.to_string(),
                remote_session_id: meta.remote_session_id.clone(),
            },
            provider,
            model,
            approval_mode,
            transient: false,
            effort: None,
            temperature: None,
            cwd: meta.cwd,
            events,
            cmd_tx,
            event_rx,
        })
    }

    pub fn enabled_tool_names(&self) -> Vec<String> {
        let code_tools = CodeTools::new(self.workspace_root.clone());
        let repo_map = RepoMapToolset::new(self.workspace_root.clone());
        let lsp = LspToolset::new(self.workspace_root.clone());
        let mut sac = SearchAsCodeToolset::new(self.workspace_root.clone());
        if let Some(runtime) = self.script_runtime {
            sac = sac.with_runtime(runtime);
        }
        let mut toolsets = build_workspace_toolsets(&code_tools, &repo_map, &lsp, &sac, false);
        toolsets.push(Box::new(meerai_agents::QuestionToolset));
        toolsets.push(Box::new(meerai_agents::WorkspaceToolset));
        toolsets.push(Box::new(McpSearchToolset::new(
            self.mcp_auth_service(),
            self.workspace_root.clone(),
            None,
            false,
        )));
        if self.paths.profile == meerai_common::profile::RuntimeProfile::Agent {
            toolsets.push(Box::new(McpAuthToolset::new(
                self.mcp_auth_service(),
                self.workspace_root.clone(),
            )));
        }
        toolsets.push(Box::new(meerai_agents::AcpRunToolset::new(
            std::sync::Arc::new(EngineAcpSpawner),
        )));
        let mut names = toolsets
            .into_iter()
            .flat_map(|toolset| toolset.definition().into_iter().map(|def| def.name))
            .collect::<Vec<_>>();
        names.push("subagent-run".to_string());
        if self.skill_catalog.iter().any(|skill| skill.model_invocable) {
            names.push(SKILL_TOOL.to_string());
        }
        names
    }

    async fn mcp_reports(&self, project_root: &Path) -> Vec<meerai_mcp::ServerReport> {
        let canonical = canonical_path_buf(project_root);
        let registry = {
            let guard = self.mcp.lock().await;
            guard
                .get(&canonical)
                .or_else(|| guard.get(project_root))
                .cloned()
        };
        let reports = if let Some(registry) = registry.filter(|reg| !reg.is_retired()) {
            let mut list = registry.reports();
            let known: std::collections::BTreeSet<String> =
                list.iter().map(|server| server.name.clone()).collect();
            list.extend(
                self.mcp_config_reports(project_root)
                    .into_iter()
                    .filter(|server| !known.contains(&server.name)),
            );
            list.sort_by(|left, right| left.name.cmp(&right.name));
            list
        } else {
            self.mcp_config_reports(project_root)
        };
        self.mcp_auth_service()
            .overlay_cached_reports(project_root, reports)
    }

    fn mcp_config_reports(&self, project_root: &Path) -> Vec<meerai_mcp::ServerReport> {
        let user = self.user_settings_snapshot();
        let trusted = user
            .mcp
            .as_ref()
            .and_then(|mcp| mcp.trusted_hash(project_root));
        if self.paths.profile.is_workspace_agnostic() {
            return meerai_mcp::build_hub_workspace_setup(project_root, trusted).servers;
        }
        meerai_mcp::build_setup(self.paths.config_dir.as_deref(), project_root, trusted).servers
    }

    async fn mcp_snapshot(&self, project_root: &Path) -> Vec<HostMcpServerInfo> {
        self.mcp_reports(project_root)
            .await
            .into_iter()
            .map(|server| HostMcpServerInfo {
                name: server.name,
                kind: server.kind,
                enabled: server.enabled,
                status: match server.status {
                    meerai_mcp::ServerStatus::Disabled => HostMcpStatus::Disabled,
                    meerai_mcp::ServerStatus::Unsupported => HostMcpStatus::Unsupported,
                    meerai_mcp::ServerStatus::Untrusted => HostMcpStatus::Untrusted,
                    meerai_mcp::ServerStatus::Undeclared => HostMcpStatus::Undeclared,
                    meerai_mcp::ServerStatus::NeedsAuth => HostMcpStatus::NeedsAuth,
                    meerai_mcp::ServerStatus::Configured => HostMcpStatus::Configured,
                    meerai_mcp::ServerStatus::Connected => HostMcpStatus::Connected,
                    meerai_mcp::ServerStatus::Failed => HostMcpStatus::Failed,
                },
                tools: server.tools,
                detail: server.detail,
            })
            .collect()
    }

    async fn clear_mcp_cache(&self) {
        let previous = std::mem::take(&mut *self.mcp.lock().await);
        self.mcp_runtime.clear_live_toolsets();
        futures::future::join_all(previous.into_values().map(|registry| async move {
            registry.retire();
            registry.shutdown().await;
        }))
        .await;
    }

    async fn compute_host_info_from(
        &self,
        merged: &meerai_common::settings::AppSettings,
        hooks_count: usize,
    ) -> HostInfoSnapshot {
        let has_workspace = !self.paths.profile.is_workspace_agnostic()
            && !self.workspace_root.as_os_str().is_empty();
        let (definitions, git_branch, mcp_servers) = if has_workspace {
            let project_root = find_project_root(&self.workspace_root);
            let definitions = load_definitions_for_paths(&self.paths, &project_root);
            let git_branch = current_branch(&self.workspace_root);
            let mcp_servers = self.mcp_snapshot(&project_root).await;
            (definitions, git_branch, mcp_servers)
        } else {
            (DefinitionCatalog::default(), None, Vec::new())
        };
        let acp_presets = meerai_acp::presets()
            .iter()
            .map(|preset| AcpPresetInfo {
                id: preset.id.to_string(),
                label: preset.id.to_string(),
                command: format!("{} {}", preset.command, preset.args.join(" "))
                    .trim()
                    .to_string(),
            })
            .collect();
        let agents = definitions
            .agents
            .into_iter()
            .filter(|agent| agent.mode.selectable_primary())
            .map(|agent| HostAgentInfo {
                id: agent.id,
                source: agent.source.label().to_string(),
                description: agent.description,
                model: agent.model,
            })
            .collect();
        let skills = definitions
            .skills
            .into_iter()
            .map(|skill| HostSkillInfo {
                id: skill.id,
                source: skill.source.label().to_string(),
                description: skill.description,
            })
            .collect();
        let raw_theme = merged.theme.clone().unwrap_or_default();
        let (palette, _) = HostPalette::from_settings(&raw_theme);
        let permissions_summary = merged
            .permissions
            .as_ref()
            .and_then(|value| rules_from_yaml(value).ok())
            .map(|rules| {
                rules
                    .into_iter()
                    .map(|rule| {
                        let action = String::from(rule.action);
                        let effect = match rule.effect {
                            meerai_policy::Effect::Allow => "allow",
                            meerai_policy::Effect::Ask => "ask",
                            meerai_policy::Effect::Deny => "deny",
                        };
                        format!("{effect}: {action}({})", rule.resource)
                    })
                    .collect()
            })
            .unwrap_or_default();
        HostInfoSnapshot {
            workspace_root: self.workspace_root.display().to_string(),
            git_branch,
            acp_presets,
            agents,
            skills,
            mcp_servers,
            enabled_tools: self.enabled_tool_names(),
            hooks_count,
            update_available: None,
            install_hint: meerai_host::update::install_hint().to_string(),
            settings: HostSettingsView {
                theme: palette.to_hex_tokens(),
                raw_theme,
                context: merged.context.clone().unwrap_or_default(),
                effort_levels: {
                    let (provider, model) = self.resolve_session_provider_model(None, None);
                    self.runtime
                        .read()
                        .ok()
                        .and_then(|runtime| runtime.catalog.effort_levels_for(&provider, &model))
                        .unwrap_or_else(|| EffortLevel::ALL.to_vec())
                },
                session: merged.sessions.clone().unwrap_or_default(),
                sandbox: merged.sandbox.clone().unwrap_or_default(),
                permissions_summary,
                config_writable: self.paths.db_path.is_some() || self.paths.config_dir.is_some(),
            },
        }
    }
}

#[async_trait]
impl SessionOpener for SessionHost {
    async fn ensure_credentials(&self) -> Result<()> {
        let provider = self
            .runtime
            .read()
            .map(|runtime| runtime.active_provider.clone())
            .unwrap_or_else(|_| self.default_provider.clone());
        meerai_providers::oauth::ensure_fresh_credential(self.secrets.as_ref(), &provider).await
    }

    async fn start_chatgpt_login(&self, provider_id: &str) -> Result<ChatGptLogin> {
        let provider = self
            .runtime
            .read()
            .ok()
            .and_then(|runtime| runtime.catalog.provider(provider_id).cloned())
            .with_context(|| format!("unknown provider '{provider_id}'"))?;
        if !provider.auth.supports_oauth() {
            bail!("provider '{provider_id}' does not support ChatGPT plan sign-in");
        }
        let data_dir = self
            .paths
            .data_dir
            .clone()
            .context("no data directory; set HOME or XDG_DATA_HOME before signing in")?;
        let store = self.secrets.clone();
        let provider_id = provider_id.to_string();
        let (url_tx, url_rx) = tokio::sync::oneshot::channel();
        let (paste_tx, paste_rx) = tokio::sync::mpsc::unbounded_channel();
        let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel();
        let (result_tx, result_rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let interaction = HostLoginInteraction {
                url_tx: tokio::sync::Mutex::new(Some(url_tx)),
                paste_rx: tokio::sync::Mutex::new(paste_rx),
                cancel_rx: tokio::sync::Mutex::new(Some(cancel_rx)),
            };
            let login = std::panic::AssertUnwindSafe(meerai_providers::oauth::login_chatgpt(
                store.as_ref(),
                &provider_id,
                &data_dir,
                &interaction,
            ))
            .catch_unwind()
            .await;
            let result = match login {
                Ok(Ok(credential)) => store
                    .write_credential(&provider_id, &Credential::OAuth(credential.clone()))
                    .map(|()| ChatGptLoginOutcome {
                        provider_id: provider_id.clone(),
                        account: credential.account,
                    }),
                Ok(Err(err)) => Err(err),
                Err(panic) => Err(anyhow::anyhow!(
                    "ChatGPT sign-in crashed: {}",
                    panic_message(panic)
                )),
            };
            let _ = result_tx.send(result);
        });
        let url = url_rx.await.context("ChatGPT sign-in did not start")?;
        Ok(ChatGptLogin {
            url,
            paste_tx,
            cancel_tx,
            result_rx,
        })
    }

    async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
        let root = self.session_config.root.clone();
        run_blocking(move || list_sessions(&root)).await
    }

    async fn session_lock_holder(&self, id: &SessionId) -> Option<String> {
        let root = self.session_config.root.clone();
        let id = id.clone();
        tokio::task::spawn_blocking(move || meerai_session::session_lock_holder(&root, &id))
            .await
            .ok()
            .flatten()
    }

    async fn open_session(&self, id: &SessionId) -> Result<OpenedSession> {
        let session = Session::open(
            &self.session_config,
            id.clone(),
            self.workspace_root.clone(),
        )
        .await?;
        let meta = session.meta();
        let (provider, model) =
            self.resolve_session_provider_model(meta.provider.as_deref(), meta.model.as_deref());
        self.build_opened_session(session, provider, model).await
    }

    async fn create_session(&self) -> Result<OpenedSession> {
        let session = Session::open_or_create(
            &self.session_config,
            SessionId::new(),
            self.workspace_root.clone(),
        )
        .await?;
        let (provider, model) = self.resolve_session_provider_model(None, None);
        session.set_provider(&provider).await?;
        if !model.trim().is_empty() {
            session.set_model(&model).await?;
        }
        self.build_opened_session(session, provider, model).await
    }

    async fn switch_workspace(&self, id: &SessionId, cwd: &Path) -> Result<OpenedSession> {
        let target = cwd
            .canonicalize()
            .with_context(|| format!("not a workspace directory: {}", cwd.display()))?;
        if !target.is_dir() {
            bail!("not a directory: {}", target.display());
        }
        let current = Session::open(
            &self.session_config,
            id.clone(),
            self.workspace_root.clone(),
        )
        .await?;
        let meta = current.meta();
        let (provider, model) =
            self.resolve_session_provider_model(meta.provider.as_deref(), meta.model.as_deref());
        current
            .update_meta(|meta| meta.cwd = target.clone())
            .await?;
        drop(current);

        let session = Session::open(&self.session_config, id.clone(), target).await?;
        self.build_opened_session(session, provider, model).await
    }

    async fn create_session_at(&self, cwd: &Path) -> Result<OpenedSession> {
        let target = cwd
            .canonicalize()
            .with_context(|| format!("not a workspace directory: {}", cwd.display()))?;
        let session =
            Session::open_or_create(&self.session_config, SessionId::new(), target.to_path_buf())
                .await?;
        let (provider, model) = self.resolve_session_provider_model(None, None);
        session.set_provider(&provider).await?;
        if !model.trim().is_empty() {
            session.set_model(&model).await?;
        }
        self.build_opened_session(session, provider, model).await
    }

    async fn open_hub_session(
        &self,
        id: &SessionId,
        agent_id: &str,
        max_turn_secs: u64,
    ) -> Result<OpenedSession> {
        let session = Session::open(
            &self.session_config,
            id.clone(),
            self.workspace_root.clone(),
        )
        .await?;
        let meta = session.meta();
        let (provider, model) = self.resolve_hub_agent_provider_model(
            agent_id,
            meta.provider.as_deref(),
            meta.model.as_deref(),
        );
        if meta.provider.as_deref() != Some(provider.as_str()) {
            session.set_provider(&provider).await?;
        }
        if !model.trim().is_empty() && meta.model.as_deref() != Some(model.as_str()) {
            session.set_model(&model).await?;
        }
        let (ws_effort, ws_temperature) = self.resolve_hub_agent_sampling(agent_id);
        let fill_effort = meta.effort.is_none().then_some(ws_effort).flatten();
        let fill_temperature = meta
            .temperature
            .is_none()
            .then_some(ws_temperature)
            .flatten();
        if fill_effort.is_some() || fill_temperature.is_some() {
            session.set_sampling(fill_effort, fill_temperature).await?;
        }
        self.build_opened_session_inner(
            session,
            provider,
            model,
            false,
            Some(agent_id.to_string()),
            Some(max_turn_secs),
        )
        .await
    }

    async fn create_studio_session(
        &self,
        cwd: &Path,
        policy: StudioSessionPolicy,
    ) -> Result<OpenedSession> {
        let target = cwd
            .canonicalize()
            .with_context(|| format!("not a workspace directory: {}", cwd.display()))?;
        let session =
            Session::open_or_create(&self.session_config, SessionId::new(), target).await?;
        let (provider, model) = self.resolve_session_provider_model(None, None);
        session.set_provider(&provider).await?;
        if !model.trim().is_empty() {
            session.set_model(&model).await?;
        }
        self.build_opened_session_with_studio_policy(
            session,
            provider,
            model,
            false,
            None,
            None,
            Some(policy),
        )
        .await
    }

    async fn open_studio_session(
        &self,
        id: &SessionId,
        cwd: &Path,
        policy: StudioSessionPolicy,
    ) -> Result<OpenedSession> {
        let target = cwd
            .canonicalize()
            .with_context(|| format!("not a workspace directory: {}", cwd.display()))?;
        let session = Session::open(&self.session_config, id.clone(), target).await?;
        let meta = session.meta();
        if meta
            .harness
            .as_deref()
            .and_then(preset_for_harness)
            .is_some()
        {
            return self
                .build_opened_session_with_studio_policy(
                    session,
                    String::new(),
                    String::new(),
                    false,
                    None,
                    None,
                    Some(policy),
                )
                .await;
        }
        let (provider, model) =
            self.resolve_session_provider_model(meta.provider.as_deref(), meta.model.as_deref());
        if meta.provider.as_deref() != Some(provider.as_str()) {
            session.set_provider(&provider).await?;
        }
        if !model.trim().is_empty() && meta.model.as_deref() != Some(model.as_str()) {
            session.set_model(&model).await?;
        }
        self.build_opened_session_with_studio_policy(
            session,
            provider,
            model,
            false,
            None,
            None,
            Some(policy),
        )
        .await
    }

    async fn create_hub_session(
        &self,
        cwd: &Path,
        agent_id: &str,
        max_turn_secs: u64,
    ) -> Result<OpenedSession> {
        let target = cwd
            .canonicalize()
            .with_context(|| format!("not a workspace directory: {}", cwd.display()))?;
        let session =
            Session::open_or_create(&self.session_config, SessionId::new(), target).await?;
        let (provider, model) = self.resolve_hub_agent_provider_model(agent_id, None, None);
        session.set_provider(&provider).await?;
        if !model.trim().is_empty() {
            session.set_model(&model).await?;
        }
        let (effort, temperature) = self.resolve_hub_agent_sampling(agent_id);
        if effort.is_some() || temperature.is_some() {
            session.set_sampling(effort, temperature).await?;
        }
        self.build_opened_session_inner(
            session,
            provider,
            model,
            false,
            Some(agent_id.to_string()),
            Some(max_turn_secs),
        )
        .await
    }

    async fn append_session_event(
        &self,
        id: &SessionId,
        event: meerai_session::SessionEvent,
    ) -> Result<()> {
        let session = Session::open(
            &self.session_config,
            id.clone(),
            self.workspace_root.clone(),
        )
        .await?;
        session.append(event).await?;
        Ok(())
    }

    async fn run_user_shell(&self, command: &str) -> Result<String> {
        if self.approval_mode == ApprovalMode::Plan {
            bail!("shell commands are disabled in plan mode");
        }
        let sandbox = self.settings.sandbox.as_ref();
        let tools = CodeTools::new(self.workspace_root.clone())
            .with_writable_roots(vec![self.workspace_root.clone()])
            .with_sensitive_env_vars(self.sensitive_env_vars.clone())
            .with_execution_world(self.execution_world.clone())
            .with_require_sandbox(
                sandbox
                    .and_then(|sandbox| sandbox.require_for_shell)
                    .unwrap_or(false),
            )
            .with_strict_env(
                sandbox
                    .and_then(|sandbox| sandbox.strict_env)
                    .unwrap_or(false),
            )
            .with_network_policy(
                sandbox
                    .and_then(|sandbox| sandbox.network.as_ref())
                    .map(meerai_common::settings::SandboxNetworkSettings::effective_policy)
                    .unwrap_or(meerai_tools::NetworkPolicy::Deny),
            );
        let args = serde_json::json!({ "command": command }).to_string();
        match tools.invoke("code-shell", &args).await {
            Ok(meerai_core::ToolOutput::Text(text))
            | Ok(meerai_core::ToolOutput::Fail(text))
            | Ok(meerai_core::ToolOutput::Stop(text)) => Ok(text),
            Err(error) => bail!("{error}"),
        }
    }

    async fn open_in_editor(&self, path: &Path, line: Option<u32>) -> Result<()> {
        if self.approval_mode == ApprovalMode::Plan {
            bail!("opening an editor is disabled in plan mode");
        }
        let editor = std::env::var("MEERAI_EDITOR")
            .or_else(|_| std::env::var("VISUAL"))
            .or_else(|_| std::env::var("EDITOR"))
            .map_err(|_| anyhow::anyhow!("set EDITOR to open files from the transcript"))?;
        let mut argv = editor.split_whitespace();
        let program = argv.next().context("EDITOR is empty")?;
        let mut args: Vec<String> = argv.map(str::to_string).collect();
        if let Some(line) = line {
            args.push(format!("+{line}"));
        }
        args.push(path.display().to_string());
        let status = tokio::process::Command::new(program)
            .args(&args)
            .current_dir(&self.workspace_root)
            .status()
            .await
            .map_err(|error| anyhow::anyhow!("failed to start {program}: {error}"))?;
        if !status.success() {
            bail!("{program} exited with {status}");
        }
        Ok(())
    }

    async fn delete_session(&self, id: &SessionId) -> Result<bool> {
        let root = self.session_config.root.clone();
        let id = id.clone();
        run_blocking(move || delete_session(&root, &id)).await
    }

    async fn fork_session(&self, id: &SessionId, turn: &TurnId) -> Result<OpenedSession> {
        let forked = Session::fork_stored(&self.session_config, id, Some(turn)).await?;
        if let Some(preset) = forked
            .meta()
            .harness
            .as_deref()
            .and_then(preset_for_harness)
        {
            return self.build_acp_opened_session(forked, preset, AcpStart::New);
        }
        let meta = forked.meta();
        let (provider, model) =
            self.resolve_session_provider_model(meta.provider.as_deref(), meta.model.as_deref());
        self.build_opened_session(forked, provider, model).await
    }

    async fn btw_session(&self, id: &SessionId) -> Result<OpenedSession> {
        let source = Session::stored_meta(&self.session_config, id).await?;
        if source
            .harness
            .as_deref()
            .and_then(preset_for_harness)
            .is_some()
        {
            bail!("btw needs a native session; ACP sessions keep their own history");
        }
        let session = Session::memory_fork(&self.session_config, id).await?;
        let (provider, model) = self
            .resolve_session_provider_model(source.provider.as_deref(), source.model.as_deref());
        let mut opened = self
            .build_opened_session_with(session, provider, model, true)
            .await?;
        opened.title = Some("btw".to_string());
        Ok(opened)
    }

    async fn create_acp_session(&self, preset_id: &str) -> Result<OpenedSession> {
        let Some(preset) = find_preset(preset_id) else {
            bail!(
                "unknown ACP preset: {preset_id}. Available: {}",
                meerai_acp::presets()
                    .iter()
                    .map(|preset| preset.id)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        };
        let session = Session::open_or_create(
            &self.session_config,
            SessionId::new(),
            self.workspace_root.clone(),
        )
        .await?;
        let _ = AGY;
        self.build_acp_opened_session(session, preset, AcpStart::New)
    }

    async fn create_acp_session_at(&self, cwd: &Path, preset_id: &str) -> Result<OpenedSession> {
        let Some(preset) = find_preset(preset_id) else {
            bail!(
                "unknown ACP preset: {preset_id}. Available: {}",
                meerai_acp::presets()
                    .iter()
                    .map(|preset| preset.id)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        };
        let target = cwd
            .canonicalize()
            .with_context(|| format!("not a workspace directory: {}", cwd.display()))?;
        if !target.is_dir() {
            bail!("not a directory: {}", target.display());
        }
        let session =
            Session::open_or_create(&self.session_config, SessionId::new(), target).await?;
        self.build_acp_opened_session(session, preset, AcpStart::New)
    }

    async fn read_session_events(&self, id: &SessionId) -> Result<Vec<LoggedEvent>> {
        Session::load_events(&self.session_config, id).await
    }

    fn workspace_root(&self) -> Option<PathBuf> {
        (!self.paths.profile.is_workspace_agnostic() && !self.workspace_root.as_os_str().is_empty())
            .then(|| self.workspace_root.clone())
    }

    async fn host_info(&self) -> HostInfoSnapshot {
        let (_user, merged, _warnings) = self.load_merged_settings();
        self.compute_host_info_from(&merged, self.hooks.entries().len())
            .await
    }

    async fn providers_snapshot(&self) -> Result<HostProvidersSnapshot> {
        self.sync_llama_presets_from_disk();
        let shared_local = self.local_models_config();
        let bundled = ProviderCatalog::load_with_user_dir(None);
        let user_settings = self.lock_user_settings().clone();
        let rt = self
            .runtime
            .read()
            .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
        let providers = rt
            .catalog
            .providers()
            .iter()
            .map(|provider| {
                let status = check_key_status(provider, self.secrets.as_ref());
                let auth_kind = match provider.auth {
                    ProviderAuthKind::ApiKey => HostAuthKind::ApiKey,
                    ProviderAuthKind::OAuth => HostAuthKind::OAuth,
                    ProviderAuthKind::Either => HostAuthKind::Either,
                    ProviderAuthKind::None => HostAuthKind::None,
                };
                let base_url = match provider.id.as_str() {
                    "llama-cpp" => shared_local
                        .llama_cpp_base_url
                        .clone()
                        .or_else(|| rt.effective_base_url(provider)),
                    "mlx" => shared_local
                        .mlx_base_url
                        .clone()
                        .or_else(|| rt.effective_base_url(provider)),
                    _ => rt.effective_base_url(provider),
                };
                HostProviderItem {
                    id: provider.id.clone(),
                    display_name: provider.display_name.clone(),
                    adapter: provider.adapter.clone(),
                    auth_kind,
                    configured: status.is_configured(),
                    status_badge: status.badge(),
                    env_vars: provider.env_vars.clone(),
                    default_model: provider.default_model.clone(),
                    base_url,
                    extension: rt.effective_extension(provider).cloned(),
                    is_custom: bundled.provider(&provider.id).is_none(),
                }
            })
            .collect();
        let load_states = self
            .probed_load_states
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let mut models: Vec<HostModelItem> = rt
            .catalog
            .models()
            .iter()
            .map(|model| HostModelItem {
                id: model.id.clone(),
                provider: model.provider.clone(),
                display_name: model.id.clone(),
                context_window_tokens: model.context_window,
                max_output_tokens: model.max_output_tokens,
                supports_reasoning: model.supports_reasoning(),
                supports_vision: model.supports_vision(),
                supports_tools: model.supports_tools(),
                effort_levels: model.effort_levels.clone(),
                load_state: load_states
                    .get(&(model.provider.clone(), model.id.clone()))
                    .copied()
                    .unwrap_or_default(),
                is_custom: bundled.model_info(&model.provider, &model.id).is_none(),
            })
            .collect();
        let mut seen_models: std::collections::HashSet<(String, String)> = models
            .iter()
            .map(|model| (model.provider.clone(), model.id.clone()))
            .collect();
        for provider in rt.catalog.providers() {
            if provider.id == "llama-cpp" {
                continue;
            }
            let saved = user_settings.providers.get(&provider.id);
            let keep_history = tracks_model_history(&provider.id);
            let candidates = saved
                .into_iter()
                .flat_map(|entry| {
                    entry
                        .model
                        .iter()
                        .chain(entry.recent_models.iter().filter(move |_| keep_history))
                })
                .cloned()
                .chain(provider.default_model.iter().cloned());
            for model_id in candidates {
                let clean = model_id.trim().to_string();
                if clean.is_empty() || !seen_models.insert((provider.id.clone(), clean.clone())) {
                    continue;
                }
                let info = rt.catalog.model_info(&provider.id, &clean);
                models.push(HostModelItem {
                    id: clean.clone(),
                    provider: provider.id.clone(),
                    display_name: clean.clone(),
                    context_window_tokens: info.and_then(|info| info.context_window),
                    max_output_tokens: info.and_then(|info| info.max_output_tokens),
                    supports_reasoning: info.is_none_or(|info| info.supports_reasoning()),
                    supports_vision: info.is_some_and(|info| info.supports_vision()),
                    supports_tools: info.is_none_or(|info| info.supports_tools()),
                    effort_levels: info.and_then(|info| info.effort_levels.clone()),
                    load_state: load_states
                        .get(&(provider.id.clone(), clean))
                        .copied()
                        .unwrap_or_default(),
                    is_custom: true,
                });
            }
        }
        let recent_models = rt
            .catalog
            .providers()
            .iter()
            .filter(|provider| tracks_model_history(&provider.id))
            .filter_map(|provider| {
                let recent = user_settings.recent_models_for(&provider.id);
                (!recent.is_empty()).then(|| (provider.id.clone(), recent.to_vec()))
            })
            .collect();
        drop(rt);
        let (default_provider, default_model) = self.resolve_session_provider_model(None, None);
        let default_effort = user_settings.context.as_ref().and_then(|c| c.effort);
        let default_temperature = user_settings
            .context
            .as_ref()
            .and_then(|c| c.temperature)
            .and_then(Temperature::effective);
        Ok(HostProvidersSnapshot {
            default_provider: (!default_provider.is_empty()).then_some(default_provider),
            default_model: (!default_model.is_empty()).then_some(default_model),
            default_effort,
            default_temperature,
            providers,
            models,
            recent_models,
        })
    }

    async fn set_api_key(&self, provider_id: &str, api_key: &str) -> Result<()> {
        let canonical = canonical_provider_id(provider_id);
        let exists = self
            .runtime
            .read()
            .ok()
            .and_then(|rt| rt.catalog.provider(&canonical).cloned())
            .is_some();
        if !exists {
            bail!("unknown provider '{canonical}'");
        }
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            bail!("API key cannot be empty");
        }
        self.secrets.set_key(&canonical, trimmed)
    }

    async fn remove_credential(&self, provider_id: &str) -> Result<()> {
        let canonical = canonical_provider_id(provider_id);
        self.secrets.delete_credential(&canonical)
    }

    async fn set_provider_base_url(
        &self,
        provider_id: &str,
        base_url: Option<String>,
    ) -> Result<()> {
        let canonical = canonical_provider_id(provider_id);
        let clean = base_url
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());
        {
            let mut rt = self
                .runtime
                .write()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            if let Some(ref url) = clean {
                rt.base_urls.insert(canonical.clone(), url.clone());
            } else {
                rt.base_urls.remove(&canonical);
            }
        }
        if matches!(canonical.as_str(), "llama-cpp" | "mlx") {
            self.update_local_models_config(|cfg| match canonical.as_str() {
                "llama-cpp" => cfg.llama_cpp_base_url = clean.clone(),
                "mlx" => cfg.mlx_base_url = clean.clone(),
                _ => {}
            })?;
        }
        let updated = {
            let mut user = self.lock_user_settings();
            user.set_provider_base_url(&canonical, clean);
            user.clone()
        };
        if self.paths.db_path.is_some() {
            self.persist_user_settings(&updated)?;
        }
        Ok(())
    }

    async fn set_provider_extension(
        &self,
        provider_id: &str,
        extension: Option<meerai_common::provider_extension::ProviderExtension>,
    ) -> Result<()> {
        let canonical = canonical_provider_id(provider_id);
        let clean =
            extension.and_then(meerai_common::provider_extension::ProviderExtension::normalized);
        {
            let mut rt = self
                .runtime
                .write()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            let Some(provider) = rt.catalog.provider(&canonical) else {
                bail!("unknown provider '{canonical}'");
            };
            if let Some(ref ext) = clean
                && !ext.applies_to(provider)
            {
                bail!("extension is not supported for provider '{canonical}'");
            }
            if let Some(ref ext) = clean {
                rt.extensions.insert(canonical.clone(), ext.clone());
            } else {
                rt.extensions.remove(&canonical);
            }
        }
        let updated = {
            let mut user = self.lock_user_settings();
            user.set_provider_extension(&canonical, clean);
            user.clone()
        };
        if self.paths.db_path.is_some() {
            self.persist_user_settings(&updated)?;
        }
        Ok(())
    }

    async fn set_model_context_window(
        &self,
        provider_id: &str,
        model_id: &str,
        context_window_tokens: Option<u64>,
    ) -> Result<()> {
        let canonical = canonical_provider_id(provider_id);
        let clean_model = model_id.trim().to_string();
        if clean_model.is_empty() {
            bail!("model id cannot be empty");
        }
        if context_window_tokens == Some(0) {
            bail!("Max context must be greater than 0");
        }
        let updated = {
            let mut user = self.lock_user_settings();
            user.set_model_context_window(&canonical, &clean_model, context_window_tokens);
            user.clone()
        };
        if self.paths.db_path.is_some() {
            self.persist_user_settings(&updated)?;
        }
        {
            let mut rt = self
                .runtime
                .write()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            rt.set_model_context_window(&canonical, &clean_model, context_window_tokens);
        }
        Ok(())
    }

    async fn save_custom_provider(
        &self,
        req: HostCustomProviderRequest,
    ) -> Result<HostCustomProviderOutcome> {
        let candidate_id = match req.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => normalize_custom_provider_id(raw)?,
            None => normalize_custom_provider_id(&req.display_name)?,
        };
        let has_existing_credential = {
            let existing_stored = self
                .secrets
                .read_credential(&candidate_id)
                .ok()
                .flatten()
                .is_some();
            let existing_config = self
                .lock_user_settings()
                .provider_api_key(&candidate_id)
                .is_some();
            existing_stored || existing_config
        };
        let validated = validate_custom_provider_spec(
            CustomProviderSpec {
                id: req.id,
                display_name: req.display_name,
                adapter: req.adapter,
                base_url: req.base_url,
                api_key: req.api_key,
                requires_api_key: req.requires_api_key,
                model: req.model,
                context_window_tokens: req.context_window_tokens,
                effort: req.effort,
                temperature: req.temperature,
            },
            has_existing_credential,
        )?;
        let provider_id = validated.info.id.clone();
        if let Some(ref api_key) = validated.api_key {
            self.secrets.set_key(&provider_id, api_key)?;
        }
        let context_changed = validated.effort.is_some() || validated.temperature.is_some();
        let updated = {
            let mut user = self.lock_user_settings();
            user.upsert_custom_provider(
                &provider_id,
                Some(validated.info.display_name.clone()),
                Some(validated.info.adapter.clone()),
                Some(validated.base_url.clone()),
                Some(validated.requires_api_key),
                validated.model.as_deref(),
            );
            if let Some(model) = validated.model.as_deref() {
                user.set_model_context_window(&provider_id, model, validated.context_window_tokens);
            }
            if context_changed {
                let ctx = user.context.get_or_insert_with(Default::default);
                if let Some(effort) = validated.effort {
                    ctx.effort = Some(effort);
                }
                if let Some(temperature) = validated.temperature {
                    ctx.temperature = Some(temperature);
                }
            }
            user.clone()
        };
        if self.paths.db_path.is_some() {
            self.persist_user_settings(&updated)?;
        }
        {
            let mut rt = self
                .runtime
                .write()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            rt.apply_custom_provider(validated.info.clone(), validated.base_url.clone());
            if let Some(model) = validated.model.as_deref() {
                rt.set_model_context_window(&provider_id, model, validated.context_window_tokens);
            }
            if validated.model.is_some() {
                rt.active_provider = provider_id.clone();
            }
        }
        let reload = if context_changed && !self.paths.profile.is_workspace_agnostic() {
            Some(self.reload_config().await?)
        } else {
            None
        };
        Ok(HostCustomProviderOutcome {
            provider_id,
            display_model: validated.model,
            context_window_tokens: validated.context_window_tokens,
            effort: validated.effort,
            temperature: validated.temperature.and_then(|t| t.effective()),
            reload,
        })
    }

    async fn delete_custom_provider(&self, provider_id: &str) -> Result<String> {
        let canonical = canonical_provider_id(provider_id);
        if is_bundled_provider(&canonical) {
            bail!("cannot delete built-in provider '{canonical}'");
        }
        let exists = {
            let rt = self
                .runtime
                .read()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            rt.catalog.provider(&canonical).is_some()
        } || self.lock_user_settings().providers.contains_key(&canonical);
        if !exists {
            bail!("unknown provider '{canonical}'");
        }
        let _ = self.secrets.delete_credential(&canonical);
        let updated = {
            let mut user = self.lock_user_settings();
            user.remove_custom_provider(&canonical);
            user.clone()
        };
        if self.paths.db_path.is_some() {
            self.persist_user_settings(&updated)?;
        }
        {
            let mut rt = self
                .runtime
                .write()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            rt.remove_custom_provider(&canonical);
        }
        if let Ok(mut states) = self.probed_load_states.lock() {
            states.retain(|(p, _), _| p != &canonical);
        }
        Ok(canonical)
    }

    async fn probe_provider_models(&self, provider_id: &str) -> Result<HostProviderProbe> {
        let canonical = canonical_provider_id(provider_id);
        let (base_url, is_ollama) = {
            let rt = self
                .runtime
                .read()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            if !rt.can_probe_provider(&canonical) {
                return Ok(HostProviderProbe {
                    provider_id: canonical,
                    reachable: false,
                    models: Vec::new(),
                    error: Some("Provider does not support live probing.".to_string()),
                });
            }
            let Some(provider) = rt.catalog.provider(&canonical) else {
                bail!("unknown provider '{canonical}'");
            };
            let is_ollama = canonical == "ollama" || provider.adapter == "ollama";
            let url = if canonical == "llama-cpp" {
                Some(self.llama_cpp_base_url())
            } else if canonical == "mlx" {
                Some(self.mlx_base_url())
            } else {
                rt.effective_base_url(provider).or_else(|| {
                    is_ollama.then(|| meerai_providers::probe::DEFAULT_OLLAMA_BASE_URL.to_string())
                })
            };
            let Some(url) = url else {
                return Ok(HostProviderProbe {
                    provider_id: canonical,
                    reachable: false,
                    models: Vec::new(),
                    error: Some("Provider has no base URL configured.".to_string()),
                });
            };
            (url, is_ollama)
        };

        let result = if is_ollama {
            meerai_providers::probe::probe_ollama_server(
                &self.runtime,
                &self.secrets,
                &canonical,
                &base_url,
            )
            .await?
        } else {
            meerai_providers::probe::probe_openai_server(
                &self.runtime,
                &self.secrets,
                &canonical,
                &base_url,
            )
            .await?
        };
        let mut models = result.models;

        if canonical == "llama-cpp"
            && let Some(ini_path) = self.llama_models_ini_path()
            && let Ok(raw) = std::fs::read_to_string(&ini_path)
        {
            let parsed = meerai_common::llama_cpp::parse_models_ini(&raw);
            for preset in &parsed.models {
                if !models.iter().any(|model| model.id == preset.id) {
                    let eff = parsed.effective_preset(preset);
                    models.push(llama_preset_to_probed(
                        &eff,
                        meerai_common::providers::ModelLoadState::Unloaded,
                    ));
                }
            }
        }

        if canonical == "mlx" {
            let base_url = self.mlx_base_url();
            let hf_home = self
                .hf_download_dir_override()
                .map(std::path::PathBuf::from);
            let options = self.mlx_options();
            let status = self
                .local_models
                .mlx_server
                .status(&base_url, hf_home.as_deref(), &options)
                .await;
            if status.state.is_running()
                && let Some(ref model_id) = status.model
                && !models.iter().any(|model| model.id == *model_id)
            {
                models.push(meerai_common::providers::ProbedModelInfo {
                    id: model_id.clone(),
                    load_state: meerai_common::providers::ModelLoadState::Loaded,
                    ..meerai_common::providers::ProbedModelInfo::default()
                });
            }
        }

        let user_settings = self.user_settings_snapshot();
        {
            let mut rt = self
                .runtime
                .write()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            if matches!(canonical.as_str(), "llama-cpp" | "mlx") {
                rt.catalog
                    .sync_provider_models(&canonical, &models, &user_settings);
            } else {
                rt.catalog
                    .apply_probed_models(&canonical, &models, &user_settings);
            }
        }
        if let Ok(mut states) = self.probed_load_states.lock() {
            states.retain(|(p, _), _| p != &canonical);
            for model in &models {
                states.insert((canonical.clone(), model.id.clone()), model.load_state);
            }
        }

        Ok(HostProviderProbe {
            provider_id: canonical,
            reachable: result.reachable,
            models,
            error: result.error,
        })
    }

    async fn llama_server_status(&self) -> Result<meerai_common::llama_cpp::LlamaServerStatus> {
        let base_url = self.llama_cpp_base_url();
        let ini_path = self.llama_models_ini_path();
        let cache_override = self.llama_cpp_cache_dir_override();
        Ok(self
            .local_models
            .llama_server
            .status(&base_url, ini_path.as_deref(), cache_override.as_deref())
            .await)
    }

    async fn llama_server_config(&self) -> Result<HostLlamaServerConfig> {
        let Some(path) = self.llama_models_ini_path() else {
            bail!("no config directory available for llama-cpp models.ini");
        };
        let exists = path.is_file();
        let content = if exists {
            std::fs::read_to_string(&path)
                .map_err(|err| anyhow::anyhow!("failed to read {}: {err}", path.display()))?
        } else {
            meerai_common::llama_cpp::default_models_ini()
        };
        let models = meerai_common::llama_cpp::parse_models_ini(&content).models;
        Ok(HostLlamaServerConfig {
            path: path.display().to_string(),
            exists,
            content,
            models,
        })
    }

    async fn save_llama_server_config(&self, content: String) -> Result<HostLlamaServerConfig> {
        let Some(path) = self.llama_models_ini_path() else {
            bail!("no config directory available for llama-cpp models.ini");
        };
        let parsed = meerai_common::llama_cpp::validate_models_ini(&content)?;
        let startup_model = parsed
            .models
            .iter()
            .find(|m| m.load_on_startup == Some(true))
            .map(|m| m.id.clone());
        let content = match startup_model {
            Some(ref id) => meerai_common::llama_cpp::set_load_on_startup_model(&content, id)?,
            None => content,
        };
        let parsed = meerai_common::llama_cpp::validate_models_ini(&content)?;
        meerai_providers::llama_server::write_models_ini_private(&path, &content)?;
        let effective: Vec<_> = parsed
            .models
            .iter()
            .map(|preset| parsed.effective_preset(preset))
            .collect();
        self.apply_llama_presets_to_catalog(&effective);
        Ok(HostLlamaServerConfig {
            path: path.display().to_string(),
            exists: true,
            content,
            models: parsed.models,
        })
    }

    async fn upsert_llama_server_model(
        &self,
        preset: meerai_common::llama_cpp::LlamaCppModelPreset,
    ) -> Result<HostLlamaServerConfig> {
        let Some(path) = self.llama_models_ini_path() else {
            bail!("no config directory available for llama-cpp models.ini");
        };
        let existing = if path.is_file() {
            std::fs::read_to_string(&path)
                .map_err(|err| anyhow::anyhow!("failed to read {}: {err}", path.display()))?
        } else {
            meerai_common::llama_cpp::default_models_ini()
        };
        let updated = meerai_common::llama_cpp::upsert_model_section(&existing, &preset)?;
        let parsed = meerai_common::llama_cpp::validate_models_ini(&updated)?;
        meerai_providers::llama_server::write_models_ini_private(&path, &updated)?;
        let effective: Vec<_> = parsed
            .models
            .iter()
            .map(|preset| parsed.effective_preset(preset))
            .collect();
        self.apply_llama_presets_to_catalog(&effective);
        Ok(HostLlamaServerConfig {
            path: path.display().to_string(),
            exists: true,
            content: updated,
            models: parsed.models,
        })
    }

    async fn remove_llama_server_model(&self, model_id: &str) -> Result<HostLlamaServerConfig> {
        let Some(path) = self.llama_models_ini_path() else {
            bail!("no config directory available for llama-cpp models.ini");
        };
        let existing = if path.is_file() {
            std::fs::read_to_string(&path)
                .map_err(|err| anyhow::anyhow!("failed to read {}: {err}", path.display()))?
        } else {
            meerai_common::llama_cpp::default_models_ini()
        };
        let updated = meerai_common::llama_cpp::remove_model_section(&existing, model_id)?;
        let parsed = meerai_common::llama_cpp::validate_models_ini(&updated)?;
        meerai_providers::llama_server::write_models_ini_private(&path, &updated)?;
        let effective: Vec<_> = parsed
            .models
            .iter()
            .map(|preset| parsed.effective_preset(preset))
            .collect();
        self.apply_llama_presets_to_catalog(&effective);
        Ok(HostLlamaServerConfig {
            path: path.display().to_string(),
            exists: true,
            content: updated,
            models: parsed.models,
        })
    }

    async fn start_llama_server(&self) -> Result<meerai_common::llama_cpp::LlamaServerStatus> {
        let Some(path) = self.llama_models_ini_path() else {
            bail!("no config directory available for llama-cpp models.ini");
        };
        let base_url = self.llama_cpp_base_url();
        let cache_override = self.llama_cpp_cache_dir_override();
        let status = self
            .local_models
            .llama_server
            .start(&base_url, &path, cache_override.as_deref())
            .await?;
        if status.state.is_running() {
            let _ = self.probe_provider_models("llama-cpp").await;
        }
        Ok(status)
    }

    async fn stop_llama_server(&self) -> Result<meerai_common::llama_cpp::LlamaServerStatus> {
        let base_url = self.llama_cpp_base_url();
        let ini_path = self.llama_models_ini_path();
        let cache_override = self.llama_cpp_cache_dir_override();
        self.local_models
            .llama_server
            .stop(&base_url, ini_path.as_deref(), cache_override.as_deref())
            .await
    }

    async fn set_llama_server_cache_dir(
        &self,
        cache_dir: Option<String>,
    ) -> Result<meerai_common::llama_cpp::LlamaServerStatus> {
        let normalized =
            meerai_common::llama_cpp::validate_cache_dir_override(cache_dir.as_deref())?;
        self.update_local_models_config(|cfg| {
            cfg.llama_cpp_cache_dir = normalized;
        })?;
        self.llama_server_status().await
    }

    async fn clean_llama_server_cache(
        &self,
    ) -> Result<meerai_common::llama_cpp::LlamaCacheCleanupResult> {
        let cache_override = self.llama_cpp_cache_dir_override();
        let (dir, _) = meerai_common::llama_cpp::resolve_llama_cache_dir_with_override(
            cache_override.as_deref(),
        );
        let Some(dir) = dir else {
            bail!("could not resolve llama-server cache directory");
        };
        run_blocking(move || meerai_providers::llama_server::clean_llama_cache_dir(&dir)).await
    }

    async fn mlx_server_status(&self) -> Result<meerai_common::mlx::MlxServerStatus> {
        let base_url = self.mlx_base_url();
        let hf_home = self
            .hf_download_dir_override()
            .map(std::path::PathBuf::from);
        let options = self.mlx_options();
        Ok(self
            .local_models
            .mlx_server
            .status(&base_url, hf_home.as_deref(), &options)
            .await)
    }

    async fn start_mlx_server(
        &self,
        model: Option<String>,
        options: Option<meerai_common::mlx::MlxServerOptions>,
    ) -> Result<meerai_common::mlx::MlxServerStatus> {
        let base_url = self.mlx_base_url();
        let hf_home = self
            .hf_download_dir_override()
            .map(std::path::PathBuf::from);
        let effective_options = match options {
            Some(opts) => {
                let clean = meerai_common::mlx::validate_mlx_server_options(&opts)?;
                self.update_local_models_config(|cfg| {
                    cfg.mlx_options = (!clean.is_empty()).then_some(clean.clone());
                })?;
                clean
            }
            None => self.mlx_options(),
        };
        let effective_model = model
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .or_else(|| {
                self.user_settings_snapshot()
                    .providers
                    .get("mlx")
                    .and_then(|p| p.model.clone())
            });
        let status = self
            .local_models
            .mlx_server
            .start(
                &base_url,
                effective_model.as_deref(),
                hf_home.as_deref(),
                &effective_options,
            )
            .await?;
        if status.state.is_running() {
            let _ = self.probe_provider_models("mlx").await;
        }
        Ok(status)
    }

    async fn set_mlx_server_options(
        &self,
        options: meerai_common::mlx::MlxServerOptions,
    ) -> Result<meerai_common::mlx::MlxServerStatus> {
        let clean = meerai_common::mlx::validate_mlx_server_options(&options)?;
        self.update_local_models_config(|cfg| {
            cfg.mlx_options = (!clean.is_empty()).then_some(clean);
        })?;
        self.mlx_server_status().await
    }

    async fn stop_mlx_server(&self) -> Result<meerai_common::mlx::MlxServerStatus> {
        let base_url = self.mlx_base_url();
        let hf_home = self
            .hf_download_dir_override()
            .map(std::path::PathBuf::from);
        let options = self.mlx_options();
        self.local_models
            .mlx_server
            .stop(&base_url, hf_home.as_deref(), &options)
            .await
    }

    async fn probe_system_hardware(
        &self,
    ) -> Result<meerai_common::system_probe::SystemHardwareProfile> {
        let dir_override = self.hf_download_dir_override();
        let (root_opt, _) =
            meerai_common::hf::resolve_hf_download_root(None, dir_override.as_deref());
        let llama_url = self.llama_cpp_base_url();
        let mlx_url = self.mlx_base_url();
        let ollama_url = self.ollama_base_url();
        Ok(meerai_providers::system_probe::probe_system_hardware(
            root_opt.as_deref(),
            &llama_url,
            &mlx_url,
            &ollama_url,
        )
        .await)
    }

    async fn inspect_hf_repo(
        &self,
        repo_id: &str,
        revision: Option<&str>,
    ) -> Result<meerai_common::hf::HfRepoInspection> {
        let hw = self.probe_system_hardware().await.ok();
        let token = std::env::var("HF_TOKEN")
            .ok()
            .or_else(|| std::env::var("HUGGING_FACE_HUB_TOKEN").ok())
            .filter(|t| !t.trim().is_empty());
        meerai_providers::hf_inspect::inspect_hf_repo(
            repo_id,
            revision,
            token.as_deref(),
            hw.as_ref(),
        )
        .await
    }

    async fn hf_download_status(&self) -> Result<meerai_common::hf::HfDownloadStatus> {
        let dir_override = self.hf_download_dir_override();
        Ok(self
            .local_models
            .hf_download
            .status(dir_override.as_deref())
            .await)
    }

    async fn start_hf_download(
        &self,
        request: meerai_common::hf::HfDownloadRequest,
    ) -> Result<meerai_common::hf::HfDownloadStatus> {
        let dir_override = self.hf_download_dir_override();
        self.local_models
            .hf_download
            .start(request, dir_override.as_deref())
            .await
    }

    async fn cancel_hf_download(&self) -> Result<meerai_common::hf::HfDownloadStatus> {
        let dir_override = self.hf_download_dir_override();
        self.local_models
            .hf_download
            .cancel(dir_override.as_deref())
            .await
    }

    async fn list_hf_models(&self) -> Result<meerai_common::hf::HfLibrarySnapshot> {
        let dir_override = self.hf_download_dir_override();
        let (root_opt, source) =
            meerai_common::hf::resolve_hf_download_root(None, dir_override.as_deref());
        let models = match root_opt.clone() {
            Some(root) => {
                run_blocking(move || Ok(meerai_common::hf::discover_local_hf_models(&root))).await?
            }
            None => Vec::new(),
        };
        Ok(meerai_common::hf::HfLibrarySnapshot {
            download_root: root_opt.map(|p| p.display().to_string()),
            download_root_source: Some(source),
            download_dir_override: dir_override,
            models,
        })
    }

    async fn set_hf_download_dir(
        &self,
        download_dir: Option<String>,
    ) -> Result<meerai_common::hf::HfDownloadStatus> {
        let normalized = meerai_common::hf::validate_dir_override(download_dir.as_deref())?;
        self.update_local_models_config(|cfg| {
            cfg.hf_download_dir = normalized;
        })?;
        self.hf_download_status().await
    }

    async fn delete_hf_model(&self, repo_id: &str) -> Result<meerai_common::hf::HfLibrarySnapshot> {
        let dir_override = self.hf_download_dir_override();
        let (root_opt, _) =
            meerai_common::hf::resolve_hf_download_root(None, dir_override.as_deref());
        let Some(root) = root_opt else {
            bail!("could not resolve Hugging Face download directory");
        };
        let repo = repo_id.to_string();
        run_blocking(move || {
            meerai_common::hf::delete_local_hf_repo(&root, &repo)?;
            Ok(())
        })
        .await?;
        self.list_hf_models().await
    }

    async fn select_model(
        &self,
        provider_id: &str,
        model_id: &str,
    ) -> Result<ResolvedModelSelection> {
        let canonical = canonical_provider_id(provider_id);
        let adapter = self
            .runtime
            .read()
            .ok()
            .and_then(|rt| rt.catalog.provider(&canonical).map(|p| p.adapter.clone()))
            .unwrap_or_else(|| "openai".to_string());
        let clean_model =
            meerai_common::providers::strip_model_namespace(&canonical, &adapter, model_id)
                .to_string();
        if clean_model.is_empty() {
            bail!("model id cannot be empty");
        }
        let maybe_probe_url = {
            let rt = self
                .runtime
                .read()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            if !rt.can_probe_provider(&canonical) {
                None
            } else {
                let needs_ctx = rt
                    .catalog
                    .model_info(&canonical, &clean_model)
                    .and_then(|info| info.context_window)
                    .is_none();
                let is_unloaded = self.probed_load_states.lock().ok().and_then(|states| {
                    states
                        .get(&(canonical.clone(), clean_model.clone()))
                        .copied()
                }) == Some(meerai_common::providers::ModelLoadState::Unloaded);
                if needs_ctx || is_unloaded {
                    rt.catalog
                        .provider(&canonical)
                        .and_then(|p| rt.effective_base_url(p))
                } else {
                    None
                }
            }
        };
        if let Some(base_url) = maybe_probe_url
            && let Ok(Some(probed)) = meerai_providers::probe::probe_model_props(
                &self.runtime,
                &self.secrets,
                &canonical,
                &base_url,
                &clean_model,
            )
            .await
        {
            let user_settings = self.user_settings_snapshot();
            if let Ok(mut rt) = self.runtime.write() {
                rt.catalog.apply_probed_models(
                    &canonical,
                    std::slice::from_ref(&probed),
                    &user_settings,
                );
            }
            if let Ok(mut states) = self.probed_load_states.lock() {
                states.insert((canonical.clone(), clean_model.clone()), probed.load_state);
            }
        }
        let (command_model, context_window_tokens, effort_levels) = {
            let mut rt = self
                .runtime
                .write()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            if rt.catalog.provider(&canonical).is_none() {
                bail!("unknown provider '{canonical}'");
            }
            rt.active_provider = canonical.clone();
            let command_model = rt.catalog.format_genai_spec(&canonical, &clean_model);
            let ctx = rt
                .catalog
                .model_info(&canonical, &clean_model)
                .and_then(|info| info.context_window);
            let levels = rt.catalog.effort_levels_for(&canonical, &clean_model);
            (command_model, ctx, levels)
        };
        let updated = {
            let mut user = self.lock_user_settings();
            user.active_provider = Some(canonical.clone());
            user.active_model = Some(clean_model.clone());
            user.record_provider_model(&canonical, &clean_model);
            user.clone()
        };
        if self.paths.db_path.is_some() {
            self.persist_user_settings(&updated)?;
        }
        Ok(ResolvedModelSelection {
            provider: canonical,
            display_model: clean_model,
            command_model,
            context_window_tokens,
            effort_levels,
        })
    }

    async fn confirm_model_selection(&self, provider_id: &str, model_id: &str) -> Result<()> {
        let canonical = canonical_provider_id(provider_id);
        if canonical == "llama-cpp"
            && let Some(config_dir) = self.paths.config_dir.as_deref()
        {
            let clean_model = model_id.trim();
            if !clean_model.is_empty() {
                meerai_common::llama_cpp::mark_model_load_on_startup(config_dir, clean_model)?;
            }
        }
        Ok(())
    }

    async fn set_default_sampling(&self, update: HostDefaultSamplingUpdate) -> Result<()> {
        if let SamplingFieldPatch::Set(value) = update.temperature
            && (!value.is_finite() || !(0.0..=2.0).contains(&value))
        {
            bail!("temperature must be between 0.0 and 2.0");
        }
        let updated = {
            let mut user = self.lock_user_settings();
            let ctx = user.context.get_or_insert_with(Default::default);
            match update.effort {
                SamplingFieldPatch::Set(effort) => ctx.effort = Some(effort),
                SamplingFieldPatch::Clear => ctx.effort = None,
                SamplingFieldPatch::Unchanged => {}
            }
            match update.temperature {
                SamplingFieldPatch::Set(value) => ctx.temperature = Some(Temperature::new(value)),
                SamplingFieldPatch::Clear => ctx.temperature = None,
                SamplingFieldPatch::Unchanged => {}
            }
            if user
                .context
                .as_ref()
                .is_some_and(|c| *c == ContextSettings::default())
            {
                user.context = None;
            }
            user.clone()
        };
        if self.paths.db_path.is_some() {
            self.persist_user_settings(&updated)?;
        }
        Ok(())
    }

    fn resolve_model_selection(
        &self,
        provider_id: &str,
        model_id: &str,
    ) -> Result<ResolvedModelSelection> {
        let canonical = canonical_provider_id(provider_id);
        let rt = self
            .runtime
            .read()
            .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
        let Some(provider) = rt.catalog.provider(&canonical) else {
            anyhow::bail!("unknown provider '{canonical}'");
        };
        let clean_model = meerai_common::providers::strip_model_namespace(
            &canonical,
            &provider.adapter,
            model_id,
        )
        .to_string();
        if clean_model.is_empty() {
            anyhow::bail!("model id cannot be empty");
        }
        Ok(ResolvedModelSelection {
            command_model: rt.catalog.format_genai_spec(&canonical, &clean_model),
            context_window_tokens: rt
                .catalog
                .model_info(&canonical, &clean_model)
                .and_then(|info| info.context_window),
            effort_levels: rt.catalog.effort_levels_for(&canonical, &clean_model),
            provider: canonical,
            display_model: clean_model,
        })
    }

    async fn resolve_agent_application(
        &self,
        name: &str,
        current_provider: &str,
    ) -> Result<ResolvedAgentApplication> {
        let project_root = find_project_root(&self.workspace_root);
        let definitions = load_definitions_for_paths(&self.paths, &project_root);
        let agent = definitions
            .agents
            .into_iter()
            .find(|agent| agent.id == name)
            .with_context(|| format!("unknown agent: {name}"))?;
        if !agent.mode.selectable_primary() {
            bail!("agent '{name}' is mode: subagent; it cannot be applied as a primary agent");
        }
        let model_raw = match validate_agent_model(agent.model.as_deref()) {
            Ok(raw) => raw.map(str::to_string),
            Err(rejected) => {
                bail!(
                    "agent {} model '{rejected}' implies a provider change; it is not applied",
                    agent.id
                );
            }
        };
        let (model, context_window_tokens, effort_levels) = if let Some(raw) = model_raw {
            let rt = self
                .runtime
                .read()
                .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
            let spec = rt.catalog.format_genai_spec(current_provider, &raw);
            let ctx = rt
                .catalog
                .model_info(current_provider, &raw)
                .and_then(|info| info.context_window);
            let levels = rt.catalog.effort_levels_for(current_provider, &raw);
            (Some(spec), ctx, levels)
        } else {
            (None, None, None)
        };
        Ok(ResolvedAgentApplication {
            name: agent.id,
            instructions: agent.prompt,
            model,
            context_window_tokens,
            effort_levels,
        })
    }

    async fn resolve_skill_application(&self, name: &str) -> Result<ResolvedSkillApplication> {
        let project_root = find_project_root(&self.workspace_root);
        let definitions = load_definitions_for_paths(&self.paths, &project_root);
        let skill = definitions
            .skills
            .into_iter()
            .find(|skill| skill.id == name)
            .with_context(|| format!("unknown skill: {name}"))?;
        Ok(ResolvedSkillApplication {
            name: skill.id,
            instructions: skill.body,
        })
    }

    async fn update_settings(&self, update: HostSettingsUpdate) -> Result<HostReloadOutcome> {
        let mut user = self.user_settings_snapshot();
        if update.reset_theme {
            user.theme = None;
        } else if let Some(theme) = update.theme {
            if theme.is_empty() {
                user.theme = None;
            } else {
                let mut current = user.theme.take().unwrap_or_default();
                current.overlay(theme);
                user.theme = (!current.is_empty()).then_some(current);
            }
        }
        if let Some(context) = update.context {
            user.context = Some(context);
        }
        if let Some(session) = update.session {
            user.sessions = Some(session);
        }
        if let Some(mut sandbox) = update.sandbox {
            if let Some(net) = sandbox.network.as_mut() {
                if net.mode == meerai_core::network::NetworkAccessMode::Allowlist {
                    net.allowlist =
                        meerai_core::network::validate_network_allowlist(&net.allowlist)
                            .map_err(|err| anyhow::anyhow!("{err}"))?;
                } else {
                    net.allowlist.clear();
                }
            }
            user.sandbox = Some(sandbox);
        }
        if let Some(forget) = update.forget_model {
            user.forget_provider_model(&forget.provider, &forget.model);
        }
        self.persist_user_settings(&user)?;
        *self.lock_user_settings() = user;
        self.reload_config().await
    }

    async fn reload_config(&self) -> Result<HostReloadOutcome> {
        let (user, merged, mut warnings) = self.load_merged_settings();
        *self.lock_user_settings() = user.clone();
        let has_workspace = !self.paths.profile.is_workspace_agnostic()
            && !self.workspace_root.as_os_str().is_empty();
        let (system_prompt, hook_entries) = if has_workspace {
            let project_root = find_project_root(&self.workspace_root);
            let definitions = load_definitions_for_paths(&self.paths, &project_root);
            warnings.extend(definitions.warnings);
            let system_prompt = self
                .compose_session_system(
                    &self.workspace_root,
                    Some(&project_root),
                    merged.context.as_ref(),
                    true,
                )
                .await;
            let hooks_enabled = merged
                .hooks
                .as_ref()
                .and_then(|hooks| hooks.enabled)
                .unwrap_or(true);
            let hook_entries = if hooks_enabled {
                let (entries, hook_warnings) = load_hooks_for_run(
                    self.paths.config_dir.as_deref(),
                    &project_root,
                    merged.hooks.as_ref(),
                );
                warnings.extend(
                    hook_warnings
                        .into_iter()
                        .map(|warning| format!("hook config: {warning}")),
                );
                entries
            } else {
                Vec::new()
            };
            (system_prompt, hook_entries)
        } else {
            (self.base_system.clone(), Vec::new())
        };
        let rules = merged
            .permissions
            .as_ref()
            .and_then(|value| rules_from_yaml(value).ok());
        let host_info = self
            .compute_host_info_from(&merged, hook_entries.len())
            .await;
        Ok(HostReloadOutcome {
            host_info,
            warnings,
            payload: HostReloadPayload {
                rules,
                context: merged.context.clone(),
                system_prompt,
                hooks: hook_entries,
            },
        })
    }

    async fn list_memories(&self, project_root: &str) -> Result<Vec<meerai_store::ProjectMemory>> {
        self.store()?.memories().list(project_root)
    }

    async fn search_memories(
        &self,
        project_root: &str,
        query: &str,
    ) -> Result<Vec<meerai_store::ProjectMemory>> {
        self.store()?.memories().search(project_root, query)
    }

    async fn save_memory(
        &self,
        draft: meerai_store::NewProjectMemory,
        id: Option<&str>,
    ) -> Result<meerai_store::ProjectMemory> {
        let store = self.store()?;
        match id {
            Some(id) => {
                let updated = store.memories().update(
                    &draft.project_root,
                    id,
                    Some(draft.kind),
                    Some(&draft.title),
                    Some(&draft.body),
                )?;
                let _memory = updated.context("memory not found")?;
                store
                    .memories()
                    .set_pinned(&draft.project_root, id, draft.pinned)?
                    .context("memory not found")
            }
            None => store.memories().insert(&draft),
        }
    }

    async fn set_memory_pinned(
        &self,
        project_root: &str,
        id: &str,
        pinned: bool,
    ) -> Result<Option<meerai_store::ProjectMemory>> {
        self.store()?
            .memories()
            .set_pinned(project_root, id, pinned)
    }

    async fn delete_memory(&self, project_root: &str, id: &str) -> Result<bool> {
        self.store()?.memories().delete(project_root, id)
    }

    async fn compact_memories(
        &self,
        project_root: &str,
        include_pinned: bool,
    ) -> Result<meerai_store::MemoryCompactionOutcome> {
        let store = self.store()?;
        let repo = store.memories();
        let all = repo.list(project_root)?;
        let candidates: Vec<meerai_store::ProjectMemory> = all
            .into_iter()
            .filter(|memory| include_pinned || !memory.pinned)
            .collect();
        let (provider, model) = self.resolve_session_provider_model(None, None);
        if candidates.len() > 1
            && !model.trim().is_empty()
            && let Ok(client) = meerai_providers::providers::build_genai_client_for(
                std::sync::Arc::clone(&self.runtime),
                std::sync::Arc::clone(&self.secrets),
                provider.clone(),
            )
        {
            let rendered = meerai_store::render_memories_for_compaction(&candidates, 24 * 1024);
            let request = meerai_core::genai::chat::ChatRequest::new(vec![
                meerai_core::genai::chat::ChatMessage::system(
                    meerai_core::prompt::MEMORY_COMPACT_PROMPT,
                ),
                meerai_core::genai::chat::ChatMessage::user(format!(
                    "Include pinned: {include_pinned}\n\n{rendered}"
                )),
            ]);
            let options = meerai_providers::providers::apply_provider_chat_options(
                &self.runtime,
                &provider,
                &meerai_core::genai::chat::ChatOptions::default(),
            );
            if let Ok(Ok(response)) = tokio::time::timeout(
                std::time::Duration::from_secs(30),
                client.exec_chat(&model, request, Some(&options)),
            )
            .await
                && let Some(raw) = response.first_text()
                && let Some(drafts) = meerai_store::parse_compacted_memories_json(
                    raw,
                    include_pinned,
                    candidates.len(),
                )
                && !drafts.is_empty()
                && drafts.len() < candidates.len()
            {
                let remove_ids: Vec<String> =
                    candidates.iter().map(|memory| memory.id.clone()).collect();
                return repo.replace_compacted(project_root, &remove_ids, &drafts, true);
            }
        }
        repo.compact_deterministic(project_root, include_pinned)
    }

    async fn routes(&self) -> Result<meerai_store::RoutingSettings> {
        self.store()?.routes().load()
    }

    async fn upsert_route(&self, route: meerai_store::ModelRoute) -> Result<()> {
        self.store()?.routes().upsert(&route)
    }

    async fn delete_route(&self, task_type: &str) -> Result<bool> {
        let task = meerai_store::TaskType::parse(task_type)?;
        self.store()?.routes().remove(&task)
    }

    async fn list_packs(&self) -> Result<Vec<meerai_store::InstalledPack>> {
        self.store()?.packs().list()
    }

    async fn install_pack(
        &self,
        source: &str,
        rev: Option<&str>,
    ) -> Result<meerai_store::InstalledPack> {
        let pack = meerai_common::packs::install_pack(source, rev)?;
        self.store()?.packs().upsert(&pack)?;
        Ok(pack)
    }

    async fn set_pack_enabled(&self, id: &str, enabled: bool) -> Result<bool> {
        self.store()?.packs().set_enabled(id, enabled)
    }

    async fn set_pack_trusted(&self, id: &str, trusted: bool) -> Result<bool> {
        self.store()?.packs().set_trusted(id, trusted)
    }

    async fn pin_pack(&self, id: &str, rev: &str) -> Result<bool> {
        self.store()?.packs().pin(id, rev)
    }

    async fn remove_pack(&self, id: &str) -> Result<bool> {
        self.store()?.packs().remove(id)
    }

    async fn definitions_diagnostics(&self) -> Result<HostDefinitionsDiagnostics> {
        let catalog = load_definitions_for_paths(&self.paths, &self.workspace_root);
        let agents = catalog
            .agents
            .iter()
            .map(|agent| HostDefinitionInfo {
                id: agent.id.clone(),
                kind: "agent".to_string(),
                source: agent.source.label().to_string(),
                path: agent.path.display().to_string(),
                description: agent.description.clone(),
                model_invocable: None,
                mode: Some(agent.mode.label().to_string()),
                token_estimate: agent.token_estimate,
                warnings: agent.warnings.clone(),
                supporting_files: agent.supporting_files.clone(),
            })
            .collect();
        let skills = catalog
            .skills
            .iter()
            .map(|skill| HostDefinitionInfo {
                id: skill.id.clone(),
                kind: "skill".to_string(),
                source: skill.source.label().to_string(),
                path: skill.path.display().to_string(),
                description: skill.description.clone(),
                model_invocable: Some(skill.model_invocable),
                mode: None,
                token_estimate: skill.token_estimate,
                warnings: skill.warnings.clone(),
                supporting_files: skill.supporting_files.clone(),
            })
            .collect();
        let shadows = catalog
            .shadows
            .iter()
            .map(|shadow| HostShadowedDefinition {
                id: shadow.id.clone(),
                kind: shadow.kind.to_string(),
                source: shadow.source.label().to_string(),
                path: shadow.path.display().to_string(),
                kept_source: shadow.kept_source.label().to_string(),
                kept_path: shadow.kept_path.display().to_string(),
            })
            .collect();
        Ok(HostDefinitionsDiagnostics {
            agents,
            skills,
            warnings: catalog.warnings,
            shadows,
        })
    }

    async fn reset_vault(&self) -> Result<usize> {
        let store = self.store()?;
        open_vault_for_store_with_env(store, self.paths.passphrase_env()).reset()
    }

    async fn list_vault_provider_credentials(&self) -> Result<Vec<(String, Credential)>> {
        let mut out = Vec::new();
        for id in self.secrets.list_providers()? {
            if let Some(cred) = self.secrets.read_credential(&id)?
                && matches!(cred, Credential::ApiKey(_) | Credential::OAuth(_))
            {
                out.push((id, cred));
            }
        }
        Ok(out)
    }

    async fn import_provider_credentials(
        &self,
        entries: Vec<(String, Credential)>,
    ) -> Result<(usize, usize)> {
        let existing: std::collections::HashSet<String> =
            self.secrets.list_providers()?.into_iter().collect();
        let mut copied = 0usize;
        let mut skipped = 0usize;
        for (id, cred) in entries {
            if !matches!(cred, Credential::ApiKey(_) | Credential::OAuth(_)) {
                continue;
            }
            if existing.contains(&id) {
                skipped += 1;
            } else {
                self.secrets.write_credential(&id, &cred)?;
                copied += 1;
            }
        }
        Ok((copied, skipped))
    }

    async fn mcp_servers(&self, project_root: &Path) -> Result<Vec<HostMcpServerInfo>> {
        Ok(self.mcp_snapshot(project_root).await)
    }

    async fn project_root_for(&self, session_id: Option<&SessionId>) -> Result<PathBuf> {
        Ok(self.project_root_for_session(session_id).await)
    }

    async fn mcp_is_trusted(&self, project_root: &Path) -> Result<bool> {
        let hash = if self.paths.profile.is_workspace_agnostic() {
            let (_config, hash, _warnings, sources) =
                meerai_mcp::load_workspace_only_config(project_root);
            if sources.is_empty() {
                return Ok(true);
            }
            hash
        } else {
            let (has_project, hash, _warnings) = meerai_mcp::load_project_config(project_root);
            if has_project.is_none() {
                return Ok(true);
            }
            hash
        };
        let user = self.load_merged_settings().0;
        let stored = user.mcp.as_ref().and_then(|m| m.trusted_hash(project_root));
        Ok(matches!((hash.as_deref(), stored), (Some(cur), Some(saved)) if cur == saved))
    }

    async fn mcp_trust_project(&self, project_root: &Path) -> Result<String> {
        let hash = if self.paths.profile.is_workspace_agnostic() {
            let (_config, hash, warnings, sources) =
                meerai_mcp::load_workspace_only_config(project_root);
            if sources.is_empty() {
                if !warnings.is_empty() {
                    bail!("{}", warnings.join("; "));
                }
                bail!(
                    "no {} in {}",
                    meerai_mcp::WORKSPACE_MCP_CONFIG_FILE,
                    project_root.display()
                );
            }
            hash.context("could not hash the project mcp config")?
        } else {
            let (has_project, hash, warnings) = meerai_mcp::load_project_config(project_root);
            if has_project.is_none() {
                if !warnings.is_empty() {
                    bail!("{}", warnings.join("; "));
                }
                bail!(
                    "no {} in {}",
                    meerai_mcp::MCP_CONFIG_FILE,
                    project_root.display()
                );
            }
            hash.context("could not hash the project mcp config")?
        };

        let mut user = self.load_merged_settings().0;
        user.mcp
            .get_or_insert_with(Default::default)
            .trust_project(project_root, &hash);
        self.persist_user_settings(&user)?;
        self.clear_mcp_cache().await;
        Ok(format!(
            "Trusted {} for this project ({}).",
            meerai_mcp::MCP_CONFIG_FILE,
            &hash[..hash.len().min(19)]
        ))
    }

    async fn mcp_revoke_project(&self, project_root: &Path) -> Result<String> {
        let mut user = self.load_merged_settings().0;
        let changed = user
            .mcp
            .as_mut()
            .is_some_and(|mcp| mcp.revoke_project(project_root));
        if changed {
            self.persist_user_settings(&user)?;
            self.clear_mcp_cache().await;
            Ok("Revoked project mcp trust.".to_string())
        } else {
            Ok("This project was not trusted.".to_string())
        }
    }

    async fn hooks_is_trusted(&self, project_root: &Path) -> Result<bool> {
        if !project_root.join(".meerai").join("hooks.json").is_file() {
            return Ok(true);
        }
        let env_trusted = std::env::var("MEERAI_TRUST_PROJECT_HOOKS")
            .ok()
            .map(|value| value.trim().to_ascii_lowercase())
            .is_some_and(|flag| matches!(flag.as_str(), "1" | "true" | "yes"));
        if env_trusted {
            return Ok(true);
        }
        let user = self.load_merged_settings().0;
        Ok(user.hooks.as_ref().is_some_and(|h| {
            h.trust_project == Some(true)
                || meerai_common::hooks::project_is_trusted(&h.trusted_projects, project_root)
        }))
    }

    async fn hooks_trust_project(&self, project_root: &Path) -> Result<String> {
        let hash = meerai_common::hooks::project_hooks_sha256(project_root)
            .with_context(|| format!("no .meerai/hooks.json in {}", project_root.display()))?;
        let mut user = self.load_merged_settings().0;
        let _ = meerai_common::hooks::add_trusted_project(
            &mut user
                .hooks
                .get_or_insert_with(Default::default)
                .trusted_projects,
            project_root,
        );
        self.persist_user_settings(&user)?;
        Ok(format!(
            "Trusted .meerai/hooks.json for this project ({}).",
            &hash[..hash.len().min(12)]
        ))
    }

    async fn mcp_reload(&self, project_root: &Path) -> Result<Vec<HostMcpServerInfo>> {
        let _ = self
            .mcp_auth_service()
            .reload_registry_and_live(project_root)
            .await;
        Ok(self.mcp_snapshot(project_root).await)
    }

    async fn invalidate_mcp(&self, project_root: &Path) {
        self.invalidate_mcp_registry(project_root).await;
    }

    fn subscribe_mcp_auth(&self) -> Option<tokio::sync::broadcast::Receiver<HostMcpAuthEvent>> {
        let mut rx = self.mcp_runtime.subscribe();
        let (tx, mapped_rx) = tokio::sync::broadcast::channel(64);
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(notice) => {
                        let ev = match notice {
                            McpAuthNotice::Started {
                                server,
                                authorize_url,
                                callback_url,
                                state,
                            } => HostMcpAuthEvent::Started {
                                server,
                                authorize_url,
                                callback_url,
                                state,
                            },
                            McpAuthNotice::Completed { server } => {
                                HostMcpAuthEvent::Completed { server }
                            }
                            McpAuthNotice::Failed { server, message } => {
                                HostMcpAuthEvent::Failed { server, message }
                            }
                            McpAuthNotice::Cleared { server } => {
                                HostMcpAuthEvent::Cleared { server }
                            }
                            McpAuthNotice::Unauthorized { server, message } => {
                                HostMcpAuthEvent::Unauthorized { server, message }
                            }
                        };
                        if tx.send(ev).is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        Some(mapped_rx)
    }

    async fn mcp_auth_status(
        &self,
        project_root: &Path,
        server: Option<&str>,
        refresh: bool,
    ) -> Result<Vec<HostMcpAuthStatus>> {
        let items = self
            .mcp_auth_service()
            .auth_status(project_root, server, refresh)
            .await?;
        Ok(items.into_iter().map(map_auth_status).collect())
    }

    async fn mcp_auth_start(&self, project_root: &Path, server: &str) -> Result<HostMcpOAuthStart> {
        let started = self
            .mcp_auth_service()
            .auth_start(project_root, server)
            .await?;
        Ok(HostMcpOAuthStart {
            server: started.server,
            authorize_url: started.authorize_url,
            callback_url: started.callback_url,
            state: started.state,
        })
    }

    async fn mcp_auth_complete(
        &self,
        project_root: &Path,
        server: &str,
        callback_input: &str,
    ) -> Result<HostMcpAuthStatus> {
        let status = self
            .mcp_auth_service()
            .auth_complete(project_root, server, callback_input)
            .await?;
        Ok(map_auth_status(status))
    }

    async fn mcp_auth_store_bearer(
        &self,
        project_root: &Path,
        server: &str,
        token: &str,
    ) -> Result<HostMcpAuthStatus> {
        let status = self
            .mcp_auth_service()
            .auth_store_bearer(project_root, server, token)
            .await?;
        Ok(map_auth_status(status))
    }

    async fn mcp_auth_store_env(
        &self,
        project_root: &Path,
        server: &str,
        values: BTreeMap<String, String>,
    ) -> Result<HostMcpAuthStatus> {
        let status = self
            .mcp_auth_service()
            .auth_store_env(project_root, server, values)
            .await?;
        Ok(map_auth_status(status))
    }

    async fn mcp_auth_clear(&self, project_root: &Path, server: &str) -> Result<HostMcpAuthStatus> {
        let status = self
            .mcp_auth_service()
            .auth_clear(project_root, server)
            .await?;
        Ok(map_auth_status(status))
    }

    async fn read_session_blob(&self, id: &SessionId, blob_key: &str) -> Result<String> {
        meerai_session::read_session_blob(&self.session_config, id, blob_key)
            .await?
            .with_context(|| format!("no spilled blob {blob_key} for session {id}"))
    }

    async fn complete_prompt(
        &self,
        provider: &str,
        model: &str,
        system: &str,
        user: &str,
    ) -> Result<HostPromptCompletion> {
        use futures::StreamExt;
        use meerai_core::genai::chat::{ChatMessage, ChatOptions, ChatRequest, ChatStreamEvent};

        let mut messages = Vec::new();
        if !system.trim().is_empty() {
            messages.push(ChatMessage::system(system));
        }
        messages.push(ChatMessage::user(user));
        let request = ChatRequest::new(messages);
        let options = ChatOptions::default();
        let start = std::time::Instant::now();
        let mut stream = self
            .streamer
            .stream_chat(Some(provider), model, request, &options)
            .await?;

        let mut text = String::new();
        let mut ttft_ms: Option<u64> = None;
        let mut input_tokens = 0u64;
        let mut output_tokens = 0u64;
        let mut cache_read_tokens = 0u64;

        while let Some(item) = stream.next().await {
            match item? {
                ChatStreamEvent::Chunk(chunk) => {
                    if ttft_ms.is_none() && !chunk.content.is_empty() {
                        ttft_ms = Some(start.elapsed().as_millis() as u64);
                    }
                    text.push_str(&chunk.content);
                }
                ChatStreamEvent::End(end) => {
                    if let Some(usage) = end.captured_usage {
                        input_tokens = usage.prompt_tokens.unwrap_or(0).max(0) as u64;
                        output_tokens = usage.completion_tokens.unwrap_or(0).max(0) as u64;
                        if let Some(details) = usage.prompt_tokens_details {
                            cache_read_tokens = details.cached_tokens.unwrap_or(0).max(0) as u64;
                        }
                    }
                    if text.is_empty()
                        && let Some(content) = end.captured_content
                    {
                        for part in content.into_parts() {
                            if let Some(t) = part.as_text() {
                                text.push_str(t);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let latency_ms = start.elapsed().as_millis() as u64;
        Ok(HostPromptCompletion {
            text,
            ttft_ms: ttft_ms.unwrap_or(latency_ms),
            latency_ms,
            input_tokens,
            output_tokens,
            cache_read_tokens,
            cost_usd: 0.0,
        })
    }
}

fn map_auth_kind(kind: EngineMcpAuthKind) -> HostMcpAuthKind {
    match kind {
        EngineMcpAuthKind::None => HostMcpAuthKind::None,
        EngineMcpAuthKind::Bearer => HostMcpAuthKind::Bearer,
        EngineMcpAuthKind::Env => HostMcpAuthKind::Env,
        EngineMcpAuthKind::Oauth => HostMcpAuthKind::Oauth,
    }
}

fn map_auth_status(item: EngineMcpAuthStatus) -> HostMcpAuthStatus {
    let status = match item.status.as_str() {
        "disabled" => HostMcpStatus::Disabled,
        "unsupported" => HostMcpStatus::Unsupported,
        "needs trust" => HostMcpStatus::Untrusted,
        "undeclared" => HostMcpStatus::Undeclared,
        "needs auth" => HostMcpStatus::NeedsAuth,
        "configured" => HostMcpStatus::Configured,
        "connected" => HostMcpStatus::Connected,
        _ => HostMcpStatus::Failed,
    };
    HostMcpAuthStatus {
        server: item.server,
        kind: item.kind,
        enabled: item.enabled,
        status,
        configured_auth: map_auth_kind(item.configured_auth),
        stored_auth: map_auth_kind(item.stored_auth),
        has_token: item.has_token,
        has_refresh_token: item.has_refresh_token,
        expired: item.expired,
        refreshed: item.refreshed,
        expires_at_ms: item.expires_at_ms,
        scopes: item.scopes,
        env_keys: item.env_keys,
        tools: item.tools,
        detail: item.detail,
    }
}
