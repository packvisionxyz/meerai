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
use meerai_common::profile::RuntimeProfile;
use meerai_common::providers::{
    CustomProviderSpec, ProviderAuthKind, ProviderCatalog, canonical_provider_id, check_key_status,
    is_bundled_provider, normalize_custom_provider_id, validate_custom_provider_spec,
};
use meerai_common::secrets::Credential;
use meerai_common::settings::{EffortLevel, find_project_root};
use meerai_core::Toolset;
use meerai_host::{
    AcpPresetInfo, Backend, ChatGptLogin, ChatGptLoginOutcome, HostAgentInfo, HostAuthKind,
    HostCustomProviderOutcome, HostCustomProviderRequest, HostDefinitionInfo,
    HostDefinitionsDiagnostics, HostInfoSnapshot, HostMcpAuthEvent, HostMcpAuthKind,
    HostMcpAuthStatus, HostMcpOAuthStart, HostMcpServerInfo, HostMcpStatus, HostModelItem,
    HostPalette, HostProviderItem, HostProvidersSnapshot, HostReloadOutcome, HostReloadPayload,
    HostSettingsUpdate, HostSettingsView, HostShadowedDefinition, HostSkillInfo, OpenedSession,
    ResolvedAgentApplication, ResolvedModelSelection, ResolvedSkillApplication, SessionOpener,
    current_branch,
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

use super::{SessionHost, open_browser};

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

impl SessionHost {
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
                self.compose_session_system(
                    &meta.cwd,
                    mem_root,
                    ws_settings.context.as_ref(),
                    false,
                )
                .await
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
            .build_agent_with_options(
                session,
                &provider,
                &model,
                system,
                transient,
                approval_mode,
                agent_id,
                max_turn_secs_override,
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
        let (cmd_tx, event_rx) = spawn_acp_worker(AcpWorkerConfig {
            session,
            preset,
            cwd: self.workspace_root.clone(),
            start,
        });
        let approval_mode = meta
            .approval_mode
            .as_deref()
            .and_then(parse_approval_mode)
            .unwrap_or(self.approval_mode);
        let provider = format!("acp:{}", preset.id);
        Ok(OpenedSession {
            session_id: meta.id,
            title: meta.title,
            backend: Backend::Acp {
                preset: preset.id.to_string(),
                remote_session_id: meta.remote_session_id.clone(),
            },
            provider,
            model: preset.id.to_string(),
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
        if self.paths.profile == meerai_common::profile::RuntimeProfile::Hub {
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
        for registry in previous.into_values() {
            registry.retire();
            registry.shutdown().await;
        }
    }

    async fn compute_host_info_from(
        &self,
        merged: &meerai_common::settings::AppSettings,
        hooks_count: usize,
    ) -> HostInfoSnapshot {
        let has_workspace = self.paths.profile != RuntimeProfile::Hub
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
                    let provider = self
                        .runtime
                        .read()
                        .map(|runtime| runtime.active_provider.clone())
                        .unwrap_or_else(|_| self.default_provider.clone());
                    let model = self
                        .lock_user_settings()
                        .active_model
                        .clone()
                        .unwrap_or_else(|| self.default_model.clone());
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

    async fn read_session_events(&self, id: &SessionId) -> Result<Vec<LoggedEvent>> {
        Session::load_events(&self.session_config, id).await
    }

    fn workspace_root(&self) -> Option<PathBuf> {
        (self.paths.profile != RuntimeProfile::Hub && !self.workspace_root.as_os_str().is_empty())
            .then(|| self.workspace_root.clone())
    }

    async fn host_info(&self) -> HostInfoSnapshot {
        let (_user, merged, _warnings) = self.load_merged_settings();
        self.compute_host_info_from(&merged, self.hooks.entries().len())
            .await
    }

    async fn providers_snapshot(&self) -> Result<HostProvidersSnapshot> {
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
                HostProviderItem {
                    id: provider.id.clone(),
                    display_name: provider.display_name.clone(),
                    adapter: provider.adapter.clone(),
                    auth_kind,
                    configured: status.is_configured(),
                    status_badge: status.badge(),
                    env_vars: provider.env_vars.clone(),
                    default_model: provider.default_model.clone(),
                    base_url: rt.effective_base_url(provider),
                    is_custom: bundled.provider(&provider.id).is_none(),
                }
            })
            .collect();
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
                supports_vision: false,
                supports_tools: true,
                is_custom: bundled.model_info(&model.provider, &model.id).is_none(),
            })
            .collect();
        let mut seen_models: std::collections::HashSet<(String, String)> = models
            .iter()
            .map(|model| (model.provider.clone(), model.id.clone()))
            .collect();
        for provider in rt.catalog.providers() {
            let saved = user_settings.providers.get(&provider.id);
            let candidates = saved
                .into_iter()
                .flat_map(|entry| {
                    entry
                        .model
                        .iter()
                        .chain(entry.recent_models.iter())
                        .cloned()
                })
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
                    display_name: clean,
                    context_window_tokens: info.and_then(|info| info.context_window),
                    max_output_tokens: info.and_then(|info| info.max_output_tokens),
                    supports_reasoning: info.is_none_or(|info| info.supports_reasoning()),
                    supports_vision: false,
                    supports_tools: true,
                    is_custom: true,
                });
            }
        }
        let recent_models = rt
            .catalog
            .providers()
            .iter()
            .filter_map(|provider| {
                let recent = user_settings.recent_models_for(&provider.id);
                (!recent.is_empty()).then(|| (provider.id.clone(), recent.to_vec()))
            })
            .collect();
        Ok(HostProvidersSnapshot {
            default_provider: Some(rt.active_provider.clone()),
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
        let reload = if context_changed && self.paths.profile != RuntimeProfile::Hub {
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
        Ok(canonical)
    }

    async fn select_model(
        &self,
        provider_id: &str,
        model_id: &str,
    ) -> Result<ResolvedModelSelection> {
        let canonical = canonical_provider_id(provider_id);
        let clean_model = model_id.trim().to_string();
        if clean_model.is_empty() {
            bail!("model id cannot be empty");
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

    fn resolve_model_selection(
        &self,
        provider_id: &str,
        model_id: &str,
    ) -> Result<ResolvedModelSelection> {
        let canonical = canonical_provider_id(provider_id);
        let clean_model = model_id.trim().to_string();
        if clean_model.is_empty() {
            anyhow::bail!("model id cannot be empty");
        }
        let rt = self
            .runtime
            .read()
            .map_err(|_| anyhow::anyhow!("provider runtime lock poisoned"))?;
        if rt.catalog.provider(&canonical).is_none() {
            anyhow::bail!("unknown provider '{canonical}'");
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
        let has_workspace = self.paths.profile != RuntimeProfile::Hub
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
        if candidates.len() > 1
            && !self.default_model.trim().is_empty()
            && let Ok(client) = meerai_providers::providers::build_genai_client_for(
                std::sync::Arc::clone(&self.runtime),
                std::sync::Arc::clone(&self.secrets),
                self.default_provider.clone(),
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
            if let Ok(Ok(response)) = tokio::time::timeout(
                std::time::Duration::from_secs(30),
                client.exec_chat(&self.default_model, request, None),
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

    async fn mcp_trust_project(&self, project_root: &Path) -> Result<String> {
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
        let hash = hash.context("could not hash the project mcp config")?;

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
