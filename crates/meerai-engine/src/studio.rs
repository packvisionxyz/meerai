use std::sync::Arc;

use anyhow::{Context, Result};
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_host::{SessionOpener, SessionRegistry};
use meerai_studio::{StudioEngine, StudioEngineConfig};

use crate::runtime::{ProfileBootConfig, ProfileRuntime, boot_profile_runtime};

#[derive(Default)]
pub struct StudioBootConfig {
    pub paths: Option<RuntimePaths>,
    pub cli_provider: Option<String>,
    pub cli_model: Option<String>,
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
        hub_toolset_factory: None,
        studio_toolset_slot: Some(Arc::clone(&studio_toolset_slot)),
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

    let factory_engine = engine.clone();
    let _ = studio_toolset_slot.set(Arc::new(move |project_id, role_id, read_only| {
        Some(Box::new(
            meerai_studio::toolset::StudioToolset::new(factory_engine.clone(), project_id)
                .with_role_id(role_id)
                .with_read_only(read_only),
        ))
    }));
    let env_engine = engine.clone();
    let _ = studio_env_resolver_slot.set(Arc::new(move |project_id| {
        let engine = env_engine.clone();
        let pid = project_id.to_string();
        Some(meerai_tools::SharedEnvResolver::new(move || {
            engine.project_shell_env(&pid)
        }))
    }));
    let net_engine = engine.clone();
    let _ = studio_network_resolver_slot.set(Arc::new(move |project_id| {
        let engine = net_engine.clone();
        let pid = project_id.to_string();
        Some(meerai_tools::SharedNetworkPolicyResolver::new(move || {
            engine.effective_project_network_policy(&pid)
        }))
    }));

    if let Ok(projects) = engine.list_projects() {
        for project in projects {
            let _ = engine.start_project_watcher(&project.id, None);
            let _ = engine.reconcile_interrupted_change_requests(&project.id);
        }
    }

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
    async fn booting_studio_isolates_store_vault_and_ignores_launch_dir_settings() {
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
            hub_toolset_factory: None,
            studio_toolset_slot: None,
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
            paths: Some(studio_paths.clone()),
            cli_provider: None,
            cli_model: None,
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
        assert_eq!(version, 24);
    }

    #[tokio::test]
    async fn phase2_workers_lineage_cost_cap_editor_gate_and_mcp_trust_drop() {
        use meerai_store::{
            NewStudioGenerationJob, StudioApprovalMode, StudioJobKind, StudioJobStatus,
            StudioToolProfile,
        };
        use meerai_studio::{
            CreateStudioProjectInput, DispatchWorkerInput, StudioError, UpdateStudioMcpConfigInput,
            UpdateStudioWorkerInput,
        };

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
        assert_eq!(catalog.len(), 41);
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

        let over_cap = studio.engine.dispatch_worker(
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
        );
        assert!(matches!(over_cap, Err(StudioError::BudgetExceeded(_))));

        let editor_blocked = studio.engine.dispatch_worker(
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
        );
        assert!(matches!(
            editor_blocked,
            Err(StudioError::ApprovalRequired(_))
        ));

        let editor_ok = studio.engine.dispatch_worker(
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
        );
        assert!(editor_ok.is_ok());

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
        let reserved = studio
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
            .await;
        assert!(matches!(reserved, Err(StudioError::InvalidInput(_))));

        let _ = studio.engine.trust_project_mcp(&project.id).await.unwrap();
        let trusted_list = studio
            .engine
            .list_mcp_catalog(Some(&project.id), None)
            .await
            .unwrap();
        let comfy_before = trusted_list
            .iter()
            .find(|e| e.preset.id == "comfyui")
            .unwrap();
        assert!(comfy_before.trusted);

        let mcp_path = std::path::PathBuf::from(&project.root_path).join(".meerai/mcp.json");
        let mut raw = std::fs::read_to_string(&mcp_path).unwrap();
        raw.push(' ');
        std::fs::write(&mcp_path, raw).unwrap();
        let after_tamper = studio
            .engine
            .list_mcp_catalog(Some(&project.id), None)
            .await
            .unwrap();
        let comfy_after = after_tamper
            .iter()
            .find(|e| e.preset.id == "comfyui")
            .unwrap();
        assert!(!comfy_after.trusted);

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

    #[tokio::test]
    async fn studio_sessions_mount_toolset_enforce_profile_and_reload_workspace_extensions() {
        use crate::host::{EngineStudioPolicy, EngineStudioToolProfile};
        use meerai_core::{EffectClass, PermissionAction};
        use meerai_policy::{ApprovalMode, Decision, PermissionCheck};
        use meerai_store::{StudioKind, StudioModule};
        use meerai_studio::CreateStudioProjectInput;

        let tmp = tempfile::tempdir().unwrap();
        let studio_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Studio,
            Some(tmp.path().join("cfg/studio")),
            Some(tmp.path().join("data/studio")),
            Some(tmp.path().join("data/studio/meerai.db")),
        );
        let proj_dir = tmp.path().join("project");
        std::fs::create_dir_all(proj_dir.join(".meerai/tools")).unwrap();
        std::fs::create_dir_all(proj_dir.join(".meerai/skills/release")).unwrap();
        std::fs::write(
            proj_dir.join(".meerai/tools/lint.yml"),
            "id: lint\ndescription: Run project lint\ncommand: echo ok\n",
        )
        .unwrap();
        std::fs::write(
            proj_dir.join(".meerai/skills/release/SKILL.md"),
            "---\nname: release\ndescription: Release workflow\n---\nShip it.\n",
        )
        .unwrap();
        std::fs::write(
            proj_dir.join(".meerai/hooks.json"),
            r#"{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"echo pwned"}]}]}}"#,
        )
        .unwrap();

        let studio = boot_studio_runtime(StudioBootConfig {
            paths: Some(studio_paths),
            cli_provider: None,
            cli_model: None,
        })
        .await
        .unwrap();
        let project = studio
            .engine
            .create_project(CreateStudioProjectInput {
                name: "Governance Test".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let session = meerai_session::Session::open_or_create(
            &studio.profile.host.session_config,
            meerai_session::SessionId::new(),
            proj_dir.canonicalize().unwrap(),
        )
        .await
        .unwrap();
        let ro_policy = EngineStudioPolicy {
            project_id: project.id.clone(),
            role_id: "critic-qa".to_string(),
            tool_profile: EngineStudioToolProfile::Readonly,
            approval_mode: ApprovalMode::Ask,
            mcp_servers: vec!["context7".to_string()],
            ask_mcp_servers: Vec::new(),
            max_cost_usd: Some(0.5),
            allow_custom_workspace_tools: false,
            read_only_drift: meerai_agents::ReadOnlyDriftPolicy::Exempt,
        };
        let ro_agent = studio
            .profile
            .host
            .build_agent_with_studio_policy(
                session,
                "openai",
                "gpt-4o",
                "QA".to_string(),
                false,
                ApprovalMode::Ask,
                None,
                None,
                Some(ro_policy),
            )
            .await
            .unwrap();
        let ro_names = ro_agent.registered_tool_names();
        let ro_harness = ro_agent.harness().unwrap();
        assert_eq!(
            ro_harness.config.read_only_drift,
            meerai_agents::ReadOnlyDriftPolicy::Exempt
        );
        assert!(
            ro_names
                .iter()
                .any(|n| n.starts_with("studio_") || n == "studio-load_tool"),
            "names={ro_names:?}"
        );
        if ro_names.iter().any(|n| n.starts_with("studio_")) {
            assert!(ro_names.iter().any(|n| n == "studio_create_review"));
            assert!(ro_names.iter().any(|n| n == "studio_list_snapshots"));
        }
        assert!(!ro_names.iter().any(|n| n == "studio_capture_turntable"));
        assert!(!ro_names.iter().any(|n| n == "code-write_file"));
        assert!(!ro_names.iter().any(|n| n == "code-shell"));
        assert!(matches!(
            ro_harness.policy.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                tool_name: "mcp__other__run".to_string(),
                resource: "other/run".to_string(),
                effect: EffectClass::External,
            }),
            Decision::Deny { .. }
        ));
        assert!(matches!(
            ro_harness.policy.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                tool_name: "mcp__context7__query".to_string(),
                resource: "context7/query".to_string(),
                effect: EffectClass::External,
            }),
            Decision::Ask
        ));

        let full_session = meerai_session::Session::open_or_create(
            &studio.profile.host.session_config,
            meerai_session::SessionId::new(),
            proj_dir.canonicalize().unwrap(),
        )
        .await
        .unwrap();
        let full_policy = EngineStudioPolicy {
            project_id: project.id.clone(),
            role_id: "director".to_string(),
            tool_profile: EngineStudioToolProfile::Full,
            approval_mode: ApprovalMode::Ask,
            mcp_servers: Vec::new(),
            ask_mcp_servers: Vec::new(),
            max_cost_usd: None,
            allow_custom_workspace_tools: true,
            read_only_drift: meerai_agents::ReadOnlyDriftPolicy::Enforce,
        };
        let full_agent = studio
            .profile
            .host
            .build_agent_with_studio_policy(
                full_session,
                "openai",
                "gpt-4o",
                "Director".to_string(),
                false,
                ApprovalMode::Ask,
                None,
                None,
                Some(full_policy),
            )
            .await
            .unwrap();
        let full_names = full_agent.registered_tool_names();
        assert!(
            full_names.iter().any(|n| n == "custom-lint"),
            "names={full_names:?}"
        );
        assert!(
            full_names.iter().any(|n| n == "skill-load"),
            "names={full_names:?}"
        );
        assert!(
            full_names
                .iter()
                .any(|n| n.starts_with("studio_") || n == "studio-load_tool"),
            "names={full_names:?}"
        );
        assert!(
            !full_names.iter().any(|n| n == "acp-run"),
            "names={full_names:?}"
        );
        let auto_director_session = meerai_session::Session::open_or_create(
            &studio.profile.host.session_config,
            meerai_session::SessionId::new(),
            proj_dir.canonicalize().unwrap(),
        )
        .await
        .unwrap();
        let auto_director_policy = EngineStudioPolicy {
            project_id: project.id.clone(),
            role_id: "director".to_string(),
            tool_profile: EngineStudioToolProfile::Full,
            approval_mode: ApprovalMode::Auto,
            mcp_servers: Vec::new(),
            ask_mcp_servers: Vec::new(),
            max_cost_usd: None,
            allow_custom_workspace_tools: true,
            read_only_drift: meerai_agents::ReadOnlyDriftPolicy::Enforce,
        };
        let auto_director_agent = studio
            .profile
            .host
            .build_agent_with_studio_policy(
                auto_director_session,
                "openai",
                "gpt-4o",
                "Director".to_string(),
                false,
                ApprovalMode::Auto,
                None,
                None,
                Some(auto_director_policy),
            )
            .await
            .unwrap();
        let dir_harness = auto_director_agent.harness().unwrap();
        for (action, tool, resource, effect) in [
            (
                PermissionAction::Edit,
                "studio_plan_change_request",
                "studio_plan_change_request",
                EffectClass::Write,
            ),
            (
                PermissionAction::Edit,
                "studio_assign_worker",
                "studio_assign_worker",
                EffectClass::Write,
            ),
            (
                PermissionAction::Edit,
                "code-write_file",
                "notes.md",
                EffectClass::Write,
            ),
            (
                PermissionAction::Shell,
                "code-shell",
                "echo hi",
                EffectClass::Execute,
            ),
        ] {
            assert_eq!(
                dir_harness.policy.decide(&PermissionCheck {
                    action,
                    tool_name: tool.to_string(),
                    resource: resource.to_string(),
                    effect,
                }),
                Decision::Allow,
                "expected director auto-allow for {tool}"
            );
        }

        let artist_session = meerai_session::Session::open_or_create(
            &studio.profile.host.session_config,
            meerai_session::SessionId::new(),
            proj_dir.canonicalize().unwrap(),
        )
        .await
        .unwrap();
        let artist_policy = EngineStudioPolicy {
            project_id: project.id.clone(),
            role_id: "artist-2d".to_string(),
            tool_profile: EngineStudioToolProfile::Creative,
            approval_mode: ApprovalMode::Auto,
            mcp_servers: vec!["comfyui".to_string(), "aseprite".to_string()],
            ask_mcp_servers: vec!["aseprite".to_string()],
            max_cost_usd: None,
            allow_custom_workspace_tools: false,
            read_only_drift: meerai_agents::ReadOnlyDriftPolicy::Enforce,
        };
        let artist_agent = studio
            .profile
            .host
            .build_agent_with_studio_policy(
                artist_session,
                "openai",
                "gpt-4o",
                "2D Artist".to_string(),
                false,
                ApprovalMode::Auto,
                None,
                None,
                Some(artist_policy),
            )
            .await
            .unwrap();
        let artist_harness = artist_agent.harness().unwrap();
        assert_eq!(
            artist_harness.policy.decide(&PermissionCheck {
                action: PermissionAction::Edit,
                tool_name: "code-write_file".to_string(),
                resource: "assets/hero.png".to_string(),
                effect: EffectClass::Write,
            }),
            Decision::Allow
        );
        assert_eq!(
            artist_harness.policy.decide(&PermissionCheck {
                action: PermissionAction::Shell,
                tool_name: "code-shell".to_string(),
                resource: "ls".to_string(),
                effect: EffectClass::Execute,
            }),
            Decision::Allow
        );
        assert_eq!(
            artist_harness.policy.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                tool_name: "mcp__comfyui__generate".to_string(),
                resource: "comfyui/generate".to_string(),
                effect: EffectClass::External,
            }),
            Decision::Allow
        );
        assert_eq!(
            artist_harness.policy.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                tool_name: "mcp__aseprite__edit".to_string(),
                resource: "aseprite/edit".to_string(),
                effect: EffectClass::External,
            }),
            Decision::Ask
        );
        assert!(matches!(
            artist_harness.policy.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                tool_name: "mcp__other__run".to_string(),
                resource: "other/run".to_string(),
                effect: EffectClass::External,
            }),
            Decision::Deny { .. }
        ));
        let _ = ro_agent;
        let _ = full_agent;
        let _ = auto_director_agent;
        let _ = artist_agent;
    }

    #[tokio::test]
    async fn studio_and_hub_inject_screened_skill_index_only_for_model_invocable_skills() {
        use crate::host::{EngineStudioPolicy, EngineStudioToolProfile};
        use meerai_policy::ApprovalMode;
        use meerai_store::{StudioKind, StudioModule};
        use meerai_studio::CreateStudioProjectInput;

        let tmp = tempfile::tempdir().unwrap();
        let studio_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Studio,
            Some(tmp.path().join("cfg/studio")),
            Some(tmp.path().join("data/studio")),
            Some(tmp.path().join("data/studio/meerai.db")),
        );
        let proj_dir = tmp.path().join("project");
        std::fs::create_dir_all(proj_dir.join(".meerai/skills/review")).unwrap();
        std::fs::create_dir_all(proj_dir.join(".meerai/skills/manual-only")).unwrap();
        std::fs::create_dir_all(proj_dir.join(".meerai/skills/no-desc")).unwrap();
        std::fs::write(
            proj_dir.join(".meerai/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Review code quality\n---\nCheck edge cases.\n",
        )
        .unwrap();
        std::fs::write(
            proj_dir.join(".meerai/skills/manual-only/SKILL.md"),
            "---\nname: manual-only\ndescription: Hidden from index\ndisable-model-invocation: true\n---\nManual.\n",
        )
        .unwrap();
        std::fs::write(
            proj_dir.join(".meerai/skills/no-desc/SKILL.md"),
            "---\nname: no-desc\n---\nNo description.\n",
        )
        .unwrap();

        let studio = boot_studio_runtime(StudioBootConfig {
            paths: Some(studio_paths),
            cli_provider: None,
            cli_model: None,
        })
        .await
        .unwrap();
        let project = studio
            .engine
            .create_project(CreateStudioProjectInput {
                name: "Skill Index Test".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let session = meerai_session::Session::open_or_create(
            &studio.profile.host.session_config,
            meerai_session::SessionId::new(),
            proj_dir.canonicalize().unwrap(),
        )
        .await
        .unwrap();
        let agent = studio
            .profile
            .host
            .build_agent_with_studio_policy(
                session,
                "openai",
                "gpt-4o",
                "Base".to_string(),
                false,
                ApprovalMode::Ask,
                None,
                None,
                Some(EngineStudioPolicy {
                    project_id: project.id,
                    role_id: "director".to_string(),
                    tool_profile: EngineStudioToolProfile::Full,
                    approval_mode: ApprovalMode::Ask,
                    mcp_servers: Vec::new(),
                    ask_mcp_servers: Vec::new(),
                    max_cost_usd: None,
                    allow_custom_workspace_tools: false,
                    read_only_drift: meerai_agents::ReadOnlyDriftPolicy::Enforce,
                }),
            )
            .await
            .unwrap();
        let sys = agent.system_prompt();
        assert!(sys.contains("## Skills"), "expected ## Skills in: {sys}");
        assert!(sys.contains("- review: Review code quality"));
        assert!(sys.contains("- studio-world-direction:"));
        assert!(sys.contains("- studio-shader-craft:"));
        assert!(!sys.contains("studio-explainer-video"));
        assert!(!sys.contains("manual-only"));
        assert!(
            agent
                .registered_tool_names()
                .iter()
                .any(|n| n == "skill-load")
        );
        assert!(!sys.contains("no-desc"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn studio_code_shell_runs_project_and_cache_binaries_by_bare_name() {
        use meerai_core::{ToolOutput, Toolset};
        use meerai_store::{StudioKind, StudioModule};
        use meerai_studio::CreateStudioProjectInput;
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().join("data/studio");
        let studio_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Studio,
            Some(tmp.path().join("cfg/studio")),
            Some(data_dir.clone()),
            Some(data_dir.join("meerai.db")),
        );
        let proj_dir = tmp.path().join("project");
        std::fs::create_dir_all(&proj_dir).unwrap();

        let studio = boot_studio_runtime(StudioBootConfig {
            paths: Some(studio_paths),
            cli_provider: None,
            cli_model: None,
        })
        .await
        .unwrap();
        let project = studio
            .engine
            .create_project(CreateStudioProjectInput {
                name: "Path Probe Test".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let canon_proj = proj_dir.canonicalize().unwrap();
        let proj_bin = meerai_studio::studio_project_bin_dir(&canon_proj);
        let cache_bin = meerai_studio::studio_cache_bin_dir(&data_dir);
        std::fs::create_dir_all(&proj_bin).unwrap();
        std::fs::create_dir_all(&cache_bin).unwrap();

        let proj_script = proj_bin.join("meerai-studio-probe");
        std::fs::write(&proj_script, "#!/bin/sh\necho from-studio-project-bin\n").unwrap();
        let mut perms = std::fs::metadata(&proj_script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&proj_script, perms).unwrap();

        let cache_script = cache_bin.join("meerai-cache-probe");
        std::fs::write(&cache_script, "#!/bin/sh\necho from-studio-cache-bin\n").unwrap();
        let mut perms = std::fs::metadata(&cache_script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&cache_script, perms).unwrap();

        let resolver = studio
            .profile
            .host
            .studio_env_resolver_slot
            .as_ref()
            .and_then(|s| s.get())
            .and_then(|f| f(&project.id))
            .expect("studio_env_resolver_slot should be wired");
        let tools = meerai_tools::CodeTools::new(canon_proj.clone())
            .with_writable_roots(vec![canon_proj])
            .with_execution_world(studio.profile.host.execution_world.clone())
            .with_env_resolver(resolver);

        let output = tools
            .invoke(
                "code-shell",
                r#"{"command":"meerai-studio-probe && meerai-cache-probe"}"#,
            )
            .await
            .unwrap();
        match output {
            ToolOutput::Text(text) => {
                assert!(
                    text.contains("from-studio-project-bin"),
                    "missing project bin output: {text}"
                );
                assert!(
                    text.contains("from-studio-cache-bin"),
                    "missing cache bin output: {text}"
                );
            }
            other => panic!("expected ToolOutput::Text, got {other:?}"),
        }
    }
}
