use std::sync::Arc;

use anyhow::{Context, Result};
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_host::{SessionOpener, SessionRegistry};
use meerai_studio::{StudioEngine, StudioEngineConfig};

use crate::runtime::{ProfileBootConfig, ProfileRuntime, SharedLocalModels, boot_profile_runtime};

#[derive(Default)]
pub struct StudioBootConfig {
    pub paths: Option<RuntimePaths>,
    pub cli_provider: Option<String>,
    pub cli_model: Option<String>,
    pub local_models: Option<Arc<SharedLocalModels>>,
}

pub struct StudioRuntime {
    pub profile: ProfileRuntime,
    pub registry: Arc<SessionRegistry>,
    pub engine: StudioEngine,
}

pub async fn boot_studio_runtime(cfg: StudioBootConfig) -> Result<StudioRuntime> {
    let paths = cfg
        .paths
        .unwrap_or_else(|| RuntimePaths::resolve(RuntimeProfile::Studio));

    let studio_toolset_slot: crate::host::StudioToolsetSlot = Arc::new(std::sync::OnceLock::new());
    let studio_subagent_provider_slot: crate::host::StudioSubagentProviderSlot =
        Arc::new(std::sync::OnceLock::new());
    let studio_env_resolver_slot: crate::host::StudioEnvResolverSlot =
        Arc::new(std::sync::OnceLock::new());
    let studio_network_resolver_slot: crate::host::StudioNetworkResolverSlot =
        Arc::new(std::sync::OnceLock::new());
    let profile = boot_profile_runtime(ProfileBootConfig {
        profile: RuntimeProfile::Studio,
        paths: Some(paths),
        workspace_root: None,
        cli_provider: cfg.cli_provider,
        cli_model: cfg.cli_model,
        cli_mode: None,
        cli_system: String::new(),
        launch_definitions: String::new(),
        agent_model: None,
        shared_routing: None,
        local_models: cfg.local_models,
        hub_toolset_factory: None,
        studio_toolset_slot: Some(Arc::clone(&studio_toolset_slot)),
        studio_subagent_provider_slot: Some(Arc::clone(&studio_subagent_provider_slot)),
        studio_env_resolver_slot: Some(Arc::clone(&studio_env_resolver_slot)),
        studio_network_resolver_slot: Some(Arc::clone(&studio_network_resolver_slot)),
        hub_env_resolver_factory: None,
        hub_network_resolver_factory: None,
        hub_secret_values_factory: None,
    })
    .await?;

    let store = profile
        .store
        .clone()
        .context("studio runtime requires an initialized SQLite store")?;

    let registry = SessionRegistry::new();
    let engine = StudioEngine::new(
        StudioEngineConfig {
            config_dir: profile.paths.config_dir.clone(),
            data_dir: profile.paths.data_dir.clone(),
        },
        store,
        Arc::clone(&profile.host) as Arc<dyn SessionOpener>,
        Arc::clone(&registry),
        Arc::clone(&profile.secrets),
    )
    .map_err(|err| anyhow::anyhow!("{err}"))?;

    let weak_toolset_engine = engine.downgrade();
    let _ = studio_toolset_slot.set(Arc::new(
        move |project_id, role_id, tool_profile, workspace_root| {
            let engine = weak_toolset_engine.upgrade()?;
            let session_profile = match tool_profile {
                crate::host::EngineStudioToolProfile::Readonly => {
                    meerai_host::StudioSessionToolProfile::Readonly
                }
                crate::host::EngineStudioToolProfile::ReadonlySubagent => {
                    meerai_host::StudioSessionToolProfile::ReadonlySubagent
                }
                crate::host::EngineStudioToolProfile::Coordinator => {
                    meerai_host::StudioSessionToolProfile::Coordinator
                }
                crate::host::EngineStudioToolProfile::Creative => {
                    meerai_host::StudioSessionToolProfile::Creative
                }
                crate::host::EngineStudioToolProfile::Full => {
                    meerai_host::StudioSessionToolProfile::Full
                }
            };
            Some(Box::new(
                meerai_studio::toolset::StudioToolset::new(engine, project_id)
                    .with_role_id(role_id)
                    .with_tool_profile(session_profile)
                    .with_workspace_root(workspace_root.to_path_buf()),
            ))
        },
    ));
    let weak_subagent_engine = engine.downgrade();
    let _ = studio_subagent_provider_slot.set(Arc::new(move |project_id, caller_role_id| {
        let engine = weak_subagent_engine.upgrade()?;
        let (custom_agents, tier_models, default_max_cost_usd) =
            engine.build_studio_subagent_config(project_id, caller_role_id);
        let weak_cost_engine = weak_subagent_engine.clone();
        let pid = project_id.to_string();
        let caller = caller_role_id.to_string();
        let cost_reporter: meerai_agents::SubagentCostReporter =
            Arc::new(move |subagent_id, _usage, est_cost_usd| {
                if let Some(cost) = est_cost_usd
                    && let Some(engine) = weak_cost_engine.upgrade()
                {
                    engine.record_subagent_usage(&pid, &caller, subagent_id, cost);
                }
            });
        Some(crate::host::StudioSubagentConfig {
            custom_agents,
            tier_models,
            default_max_cost_usd,
            cost_reporter: Some(cost_reporter),
        })
    }));
    let weak_env_engine = engine.downgrade();
    let _ = studio_env_resolver_slot.set(Arc::new(move |project_id| {
        let weak_inner = weak_env_engine.clone();
        let pid = project_id.to_string();
        Some(meerai_tools::SharedEnvResolver::new(move || {
            weak_inner
                .upgrade()
                .map(|engine| engine.project_shell_env(&pid))
                .unwrap_or_default()
        }))
    }));
    let weak_net_engine = engine.downgrade();
    let _ = studio_network_resolver_slot.set(Arc::new(move |project_id| {
        let weak_inner = weak_net_engine.clone();
        let pid = project_id.to_string();
        Some(meerai_tools::SharedNetworkPolicyResolver::new(move || {
            weak_inner
                .upgrade()
                .map(|engine| engine.effective_project_network_policy(&pid))
                .unwrap_or(meerai_core::network::NetworkPolicy::Deny)
        }))
    }));

    if let Ok(projects) = engine.list_projects() {
        for project in projects {
            let _ = engine.sync_history_docs(&project.id);
            let _ = engine.start_project_watcher(&project.id, None);
            let _ = engine.reconcile_interrupted_change_requests(&project.id);
        }
    }
    engine.start_log_retention_scheduler();

    Ok(StudioRuntime {
        profile,
        registry,
        engine,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use meerai_common::profile::STUDIO_PASSPHRASE_ENV;

    #[tokio::test]
    async fn studio_host_isolates_vault_enforces_worker_gates_and_trusts_mcp() {
        use meerai_host::SessionOpener;
        use meerai_store::{
            NewStudioGenerationJob, StudioApprovalMode, StudioJobKind, StudioJobStatus,
            StudioPermissionKind, StudioToolProfile,
        };
        use meerai_studio::{
            CreateStudioProjectInput, DispatchWorkerInput, StudioError, UpdateStudioMcpConfigInput,
            UpdateStudioWorkerInput,
        };

        {
            let tmp = tempfile::tempdir().unwrap();
            let launch_dir = tmp.path().join("workspace");
            std::fs::create_dir_all(launch_dir.join(".meerai")).unwrap();
            std::fs::write(
                launch_dir.join(".meerai/settings.yml"),
                "active_provider: anthropic\nactive_model: bad-model\n",
            )
            .unwrap();
            let agent_paths = RuntimePaths::for_dirs(
                RuntimeProfile::Agent,
                Some(tmp.path().join("cfg")),
                Some(tmp.path().join("data")),
                Some(tmp.path().join("data/meerai.db")),
            );
            let studio_paths = RuntimePaths::for_dirs(
                RuntimeProfile::Studio,
                Some(tmp.path().join("cfg/studio")),
                Some(tmp.path().join("data/studio")),
                Some(tmp.path().join("data/studio/meerai.db")),
            );
            let agent = boot_profile_runtime(ProfileBootConfig {
                profile: RuntimeProfile::Agent,
                paths: Some(agent_paths),
                workspace_root: Some(launch_dir),
                cli_provider: None,
                cli_model: None,
                cli_mode: None,
                cli_system: String::new(),
                launch_definitions: String::new(),
                agent_model: None,
                shared_routing: None,
                local_models: None,
                hub_toolset_factory: None,
                studio_toolset_slot: None,
                studio_subagent_provider_slot: None,
                studio_env_resolver_slot: None,
                studio_network_resolver_slot: None,
                hub_env_resolver_factory: None,
                hub_network_resolver_factory: None,
                hub_secret_values_factory: None,
            })
            .await
            .unwrap();
            let mut agent_cfg = agent.host.user_settings_snapshot();
            agent_cfg.active_provider = Some("openai".to_string());
            agent.host.persist_user_settings(&agent_cfg).unwrap();

            let studio = boot_studio_runtime(StudioBootConfig {
                paths: Some(studio_paths),
                cli_provider: None,
                cli_model: None,
                local_models: None,
            })
            .await
            .unwrap();
            assert_eq!(agent.paths.passphrase_env(), "MEERAI_VAULT_PASSPHRASE");
            assert_eq!(studio.profile.paths.passphrase_env(), STUDIO_PASSPHRASE_ENV);
            assert_ne!(agent.paths.db_path, studio.profile.paths.db_path);
            assert_ne!(
                agent.host.session_config.root,
                studio.profile.host.session_config.root
            );
            assert!(studio.profile.host.workspace_root.as_os_str().is_empty());
            assert_eq!(
                studio.profile.host.user_settings_snapshot().active_provider,
                None
            );
            assert!(meerai_core::redact::is_sensitive_env_with(
                STUDIO_PASSPHRASE_ENV,
                &[]
            ));
            let secret_rows: i64 = studio
                .engine
                .store()
                .read(|conn| {
                    conn.query_row("SELECT COUNT(*) FROM vault_secrets", [], |row| row.get(0))
                        .map_err(Into::into)
                })
                .unwrap();
            assert_eq!(secret_rows, 0);
            let version: i64 = studio
                .engine
                .store()
                .read(|conn| {
                    conn.pragma_query_value(None, "user_version", |row| row.get(0))
                        .map_err(Into::into)
                })
                .unwrap();
            assert_eq!(version, 26);
        }

        {
            let tmp = tempfile::tempdir().unwrap();
            let studio_paths = RuntimePaths::for_dirs(
                RuntimeProfile::Studio,
                Some(tmp.path().join("cfg/studio")),
                Some(tmp.path().join("data/studio")),
                Some(tmp.path().join("data/studio/meerai.db")),
            );
            let studio = boot_studio_runtime(StudioBootConfig {
                paths: Some(studio_paths.clone()),
                cli_provider: None,
                cli_model: None,
                local_models: None,
            })
            .await
            .unwrap();
            let project = studio
                .engine
                .create_project(CreateStudioProjectInput {
                    name: "Nebula".to_string(),
                    root_path: tmp.path().join("nebula"),
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    scaffold: true,
                })
                .unwrap();
            let catalog = studio
                .engine
                .list_mcp_catalog(Some(&project.id), None)
                .await
                .unwrap();
            assert_eq!(catalog.len(), meerai_studio::built_in_mcp_presets().len());
            assert!(catalog.len() >= 43);
            assert!(catalog.iter().all(|entry| !entry.enabled));

            studio
                .engine
                .upsert_worker_config(
                    &project.id,
                    "artist-2d",
                    UpdateStudioWorkerInput {
                        provider: Some("openai".to_string()),
                        model: Some("model-2d".to_string()),
                        effort: None,
                        acp_preset: None,
                        mcp_servers: vec!["image-gen".to_string()],
                        tool_profile: StudioToolProfile::Creative,
                        approval_mode: StudioApprovalMode::Ask,
                        max_cost_usd: Some(0.10),
                    },
                )
                .unwrap();
            studio
                .engine
                .upsert_worker_config(
                    &project.id,
                    "tech-artist-3d",
                    UpdateStudioWorkerInput {
                        provider: Some("anthropic".to_string()),
                        model: Some("model-3d".to_string()),
                        effort: None,
                        acp_preset: None,
                        mcp_servers: vec!["blender".to_string()],
                        tool_profile: StudioToolProfile::Creative,
                        approval_mode: StudioApprovalMode::Ask,
                        max_cost_usd: Some(2.0),
                    },
                )
                .unwrap();
            let j1 = studio
                .engine
                .dispatch_worker(
                    &project.id,
                    DispatchWorkerInput {
                        role_id: "artist-2d".to_string(),
                        job_kind: StudioJobKind::Generate,
                        mcp_server: Some("image-gen".to_string()),
                        mcp_tool: Some("generate".to_string()),
                        prompt_text: "hero concept turnaround".to_string(),
                        seed: Some("101".to_string()),
                        source_rel_path: Some("assets/concepts/brief.png".to_string()),
                        output_rel_path: Some("assets/concepts/hero.png".to_string()),
                        estimated_cost_usd: Some(0.06),
                        approved_by_operator: false,
                    },
                )
                .unwrap();
            assert_eq!(j1.status, StudioJobStatus::Queued);
            assert_eq!(
                studio
                    .engine
                    .store()
                    .studio()
                    .list_edges_for_project(&project.id)
                    .unwrap()
                    .len(),
                1
            );
            assert!(matches!(
                studio.engine.dispatch_worker(
                    &project.id,
                    DispatchWorkerInput {
                        role_id: "artist-2d".to_string(),
                        job_kind: StudioJobKind::Generate,
                        mcp_server: Some("image-gen".to_string()),
                        mcp_tool: Some("generate".to_string()),
                        prompt_text: "second turnaround".to_string(),
                        seed: None,
                        source_rel_path: None,
                        output_rel_path: None,
                        estimated_cost_usd: Some(0.06),
                        approved_by_operator: false,
                    },
                ),
                Err(StudioError::BudgetExceeded(_))
            ));
            assert!(matches!(
                studio.engine.dispatch_worker(
                    &project.id,
                    DispatchWorkerInput {
                        role_id: "tech-artist-3d".to_string(),
                        job_kind: StudioJobKind::Convert,
                        mcp_server: Some("blender".to_string()),
                        mcp_tool: Some("run_script".to_string()),
                        prompt_text: "retopo hero".to_string(),
                        seed: None,
                        source_rel_path: None,
                        output_rel_path: None,
                        estimated_cost_usd: Some(0.0),
                        approved_by_operator: false,
                    },
                ),
                Err(StudioError::ApprovalRequired(_))
            ));
            assert!(
                studio
                    .engine
                    .dispatch_worker(
                        &project.id,
                        DispatchWorkerInput {
                            role_id: "tech-artist-3d".to_string(),
                            job_kind: StudioJobKind::Convert,
                            mcp_server: Some("blender".to_string()),
                            mcp_tool: Some("run_script".to_string()),
                            prompt_text: "retopo hero".to_string(),
                            seed: None,
                            source_rel_path: None,
                            output_rel_path: None,
                            estimated_cost_usd: Some(0.0),
                            approved_by_operator: true,
                        },
                    )
                    .is_ok()
            );
            studio
                .engine
                .upsert_mcp_server_config(
                    "comfyui",
                    UpdateStudioMcpConfigInput {
                        project_id: Some(project.id.clone()),
                        enabled: true,
                        transport: "http".to_string(),
                        command: None,
                        args: Vec::new(),
                        url: Some("http://127.0.0.1:8188/mcp".to_string()),
                        env: Default::default(),
                    },
                )
                .await
                .unwrap();
            assert!(matches!(
                studio
                    .engine
                    .upsert_mcp_server_config(
                        "studio",
                        UpdateStudioMcpConfigInput {
                            project_id: Some(project.id.clone()),
                            enabled: true,
                            transport: "http".to_string(),
                            command: None,
                            args: Vec::new(),
                            url: Some("http://127.0.0.1:9999/mcp".to_string()),
                            env: Default::default(),
                        },
                    )
                    .await,
                Err(StudioError::InvalidInput(_))
            ));
            let _ = studio.engine.trust_project_mcp(&project.id).await.unwrap();
            let trusted_list = studio
                .engine
                .list_mcp_catalog(Some(&project.id), None)
                .await
                .unwrap();
            assert!(
                trusted_list
                    .iter()
                    .find(|e| e.preset.id == "comfyui")
                    .unwrap()
                    .trusted
            );
            let mcp_path = std::path::PathBuf::from(&project.root_path).join(".meerai/mcp.json");
            let mut raw = std::fs::read_to_string(&mcp_path).unwrap();
            raw.push(' ');
            std::fs::write(&mcp_path, raw).unwrap();
            let after_tamper = studio
                .engine
                .list_mcp_catalog(Some(&project.id), None)
                .await
                .unwrap();
            assert!(
                !after_tamper
                    .iter()
                    .find(|e| e.preset.id == "comfyui")
                    .unwrap()
                    .trusted
            );
            studio
                .engine
                .store()
                .studio()
                .create_job(NewStudioGenerationJob {
                    id: "sjob_stale".to_string(),
                    project_id: project.id.clone(),
                    job_kind: StudioJobKind::Generate,
                    worker_role: "artist-2d".to_string(),
                    mcp_server: None,
                    mcp_tool: None,
                    status: StudioJobStatus::Running,
                    prompt_text: "in flight".to_string(),
                    params_json: "{}".to_string(),
                    seed: None,
                    source_asset_id: None,
                    output_asset_id: None,
                    cost_usd: Some(0.0),
                })
                .unwrap();
            drop(studio);
            let rebooted = boot_studio_runtime(StudioBootConfig {
                paths: Some(studio_paths),
                cli_provider: None,
                cli_model: None,
                local_models: None,
            })
            .await
            .unwrap();
            assert_eq!(
                rebooted
                    .engine
                    .store()
                    .studio()
                    .get_job("sjob_stale")
                    .unwrap()
                    .unwrap()
                    .status,
                StudioJobStatus::Interrupted
            );
        }

        {
            let tmp = tempfile::tempdir().unwrap();
            let studio_paths = RuntimePaths::for_dirs(
                RuntimeProfile::Studio,
                Some(tmp.path().join("cfg/studio")),
                Some(tmp.path().join("data/studio")),
                Some(tmp.path().join("data/studio/meerai.db")),
            );
            let studio = boot_studio_runtime(StudioBootConfig {
                paths: Some(studio_paths),
                cli_provider: None,
                cli_model: None,
                local_models: None,
            })
            .await
            .unwrap();
            let project = studio
                .engine
                .create_project(CreateStudioProjectInput {
                    name: "TrustCheck".to_string(),
                    root_path: tmp.path().join("trust-check"),
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    scaffold: true,
                })
                .unwrap();
            let root = std::path::PathBuf::from(&project.root_path);
            let meerai_dir = root.join(".meerai");
            std::fs::create_dir_all(&meerai_dir).unwrap();
            let mcp_path = meerai_dir.join("mcp.json");
            std::fs::write(
                &mcp_path,
                serde_json::json!({
                    "mcpServers": {
                        "alpha": { "type": "stdio", "command": "bun", "args": ["alpha.ts"], "enabled": true },
                        "beta": { "type": "stdio", "command": "bun", "args": ["beta.ts"], "enabled": true }
                    }
                })
                .to_string(),
            )
            .unwrap();
            std::fs::write(
                meerai_dir.join("hooks.json"),
                serde_json::json!([{ "event": "PreToolUse", "command": "echo ok" }]).to_string(),
            )
            .unwrap();
            let first = studio
                .engine
                .sync_untrusted_workspace_permissions(&project.id, None, Some("CR TC-1"))
                .await
                .unwrap();
            assert_eq!(first.len(), 3);
            assert!(
                studio
                    .engine
                    .sync_untrusted_workspace_permissions(&project.id, None, None)
                    .await
                    .unwrap()
                    .is_empty()
            );
            let beta = first
                .iter()
                .find(|r| r.kind == StudioPermissionKind::Mcp && r.target == "beta")
                .unwrap();
            let _ = studio
                .engine
                .decide_permission_request(&project.id, &beta.id, false, None, Some("not yet"))
                .await
                .unwrap();
            assert!(
                studio
                    .engine
                    .sync_untrusted_workspace_permissions(&project.id, None, None)
                    .await
                    .unwrap()
                    .is_empty()
            );
            std::fs::write(
                &mcp_path,
                serde_json::json!({
                    "mcpServers": {
                        "alpha": { "type": "stdio", "command": "bun", "args": ["alpha.ts"], "enabled": true },
                        "beta": { "type": "stdio", "command": "bun", "args": ["beta-v2.ts"], "enabled": true }
                    }
                })
                .to_string(),
            )
            .unwrap();
            let after_modify = studio
                .engine
                .sync_untrusted_workspace_permissions(&project.id, None, None)
                .await
                .unwrap();
            assert_eq!(after_modify.len(), 1);
            assert_eq!(after_modify[0].target, "beta");
            let alpha = first
                .iter()
                .find(|r| r.kind == StudioPermissionKind::Mcp && r.target == "alpha")
                .unwrap();
            let _ = studio
                .engine
                .decide_permission_request(&project.id, &alpha.id, true, None, None)
                .await
                .unwrap();
            assert!(studio.profile.host.mcp_is_trusted(&root).await.unwrap());
            let qa_cfg = studio
                .engine
                .store()
                .studio()
                .get_worker_config(&project.id, "critic-qa")
                .unwrap()
                .unwrap();
            assert!(qa_cfg.mcp_servers.iter().any(|s| s == "alpha"));
            let hooks_req = first
                .iter()
                .find(|r| r.kind == StudioPermissionKind::Hooks)
                .unwrap();
            let _ = studio
                .engine
                .decide_permission_request(&project.id, &hooks_req.id, true, None, None)
                .await
                .unwrap();
            assert!(studio.profile.host.hooks_is_trusted(&root).await.unwrap());
            studio
                .engine
                .upsert_mcp_server_config(
                    "gamma",
                    UpdateStudioMcpConfigInput {
                        project_id: Some(project.id.clone()),
                        enabled: true,
                        transport: "stdio".to_string(),
                        command: Some("bun".to_string()),
                        args: vec!["gamma.ts".to_string()],
                        url: None,
                        env: Default::default(),
                    },
                )
                .await
                .unwrap();
            assert!(studio.profile.host.mcp_is_trusted(&root).await.unwrap());
        }
    }
}
