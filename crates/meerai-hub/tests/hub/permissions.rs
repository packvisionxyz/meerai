use std::path::Path;
use std::sync::Arc;

use meerai_core::{ToolOutput, Toolset};
use meerai_hub::{
    DecidePermissionRequest, HubCreateWorkspaceRequest, HubEngine, HubError, HubManagerToolset,
    HubRuntimeConfig, HubWorkerToolset, UpdateAgentRequest,
};
use meerai_store::{
    HubAgent, HubAgentCapabilities, HubAgentRole, HubDirAccess, HubDirGrant, HubEnvGrant,
    HubEnvRequestStatus, HubMcpGrant, HubNotifyMode, HubPermissionLevel, HubPermissionRequest,
    HubPermissionRequestStatus, HubSubagentGrant, HubToolGrant, HubToolProfile,
    HubWorkspaceIsolation, Store,
};
use tempfile::TempDir;

use super::common::{FakeOpener, start_engine};

fn new_engine(dir: &Path, store: Store) -> HubEngine {
    let opener = Arc::new(FakeOpener::new(store.clone()));
    start_engine(
        dir,
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        store,
        opener,
    )
}

fn ok_text(output: ToolOutput) -> String {
    match output {
        ToolOutput::Text(text) => text,
        other => panic!("expected tool text output, got: {other:?}"),
    }
}

#[tokio::test]
async fn worker_permission_lifecycle_clamps_to_orchestrator_and_escalates_above_ceiling() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path().join("acme");
    let docs_dir = ws.join("docs");
    std::fs::create_dir_all(&docs_dir).unwrap();
    let ws_canon = std::fs::canonicalize(&ws)
        .unwrap()
        .to_string_lossy()
        .to_string();
    let docs_canon = std::fs::canonicalize(&docs_dir)
        .unwrap()
        .to_string_lossy()
        .to_string();

    let store = Store::open(tmp.path().join("hub.db")).unwrap();
    let engine = new_engine(tmp.path(), store.clone());
    let runner = Arc::clone(engine.runner());

    let _ws_dto = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "acme".into(),
            path: ws_canon.clone(),
            dirs: Vec::new(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            orchestrator_instructions: Some("Manage acme.".into()),
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();
    let orch = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .expect("orchestrator");

    runner
        .update_agent(
            &orch.id,
            meerai_hub::UpdateAgentRequest {
                capabilities: Some(Some(HubAgentCapabilities {
                    mcp_servers: vec![HubMcpGrant {
                        server: "github".into(),
                        permission: HubPermissionLevel::Ask,
                    }],
                    working_dirs: vec![HubDirGrant {
                        path: ws_canon.clone(),
                        permission: HubDirAccess::ReadWrite,
                    }],
                    subagents: vec![
                        HubSubagentGrant {
                            agent_type: "explore".into(),
                            permission: HubPermissionLevel::Allow,
                        },
                        HubSubagentGrant {
                            agent_type: "general".into(),
                            permission: HubPermissionLevel::Ask,
                        },
                    ],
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
                })),
                ..Default::default()
            },
        )
        .unwrap();

    let orch_tools = HubManagerToolset::new(Arc::clone(&runner), orch.id.clone());

    let create_out = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "acme-doc-bot",
                "tool_profile": "full",
                "approval_mode": "auto",
                "capabilities": {
                    "mcp_servers": [
                        { "server": "github", "permission": "allow" },
                        { "server": "stripe", "permission": "allow" }
                    ],
                    "working_dirs": [
                        { "path": docs_canon, "permission": "read" }
                    ],
                    "subagents": [
                        { "agent_type": "explore", "permission": "allow" },
                        { "agent_type": "general", "permission": "allow" }
                    ],
                    "tools": [
                        { "tool": "code-read_file", "permission": "allow" },
                        { "tool": "code-edit_file", "permission": "allow" }
                    ]
                }
            })
            .to_string(),
        )
        .await
        .unwrap();
    let worker: HubAgent = serde_json::from_str(&ok_text(create_out)).unwrap();
    assert_eq!(worker.approval_mode, "auto");
    let w_caps = worker.capabilities.expect("clamped capabilities");
    assert_eq!(
        w_caps
            .mcp_servers
            .iter()
            .find(|g| g.server == "github")
            .map(|g| g.permission),
        Some(HubPermissionLevel::Ask),
        "worker github MCP must clamp to orchestrator's ask ceiling"
    );
    assert_eq!(
        w_caps
            .mcp_servers
            .iter()
            .find(|g| g.server == "stripe")
            .map(|g| g.permission),
        Some(HubPermissionLevel::Deny),
        "ungranted MCP server must clamp to deny"
    );
    assert_eq!(
        w_caps
            .subagents
            .iter()
            .find(|g| g.agent_type == "general")
            .map(|g| g.permission),
        Some(HubPermissionLevel::Ask),
        "worker subagent permission must clamp to orchestrator ceiling"
    );
    assert_eq!(
        w_caps
            .tools
            .iter()
            .find(|g| g.tool == "code-edit_file")
            .map(|g| g.permission),
        Some(HubPermissionLevel::Ask),
        "worker tool permission must clamp to orchestrator ceiling"
    );

    let worker_tools = HubWorkerToolset::new(Arc::clone(&runner), worker.id.clone(), None);

    let req1_out = worker_tools
        .invoke(
            "hub-request_permission",
            &serde_json::json!({
                "kind": "working_dir",
                "target": docs_canon,
                "level": "read_write",
                "reason": "Need to update docs/architecture.md"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let req1: HubPermissionRequest = serde_json::from_str(&ok_text(req1_out)).unwrap();
    assert_eq!(req1.status, HubPermissionRequestStatus::PendingOrchestrator);

    let list_out = orch_tools
        .invoke(
            "hub-list_permission_requests",
            r#"{"status":"pending_orchestrator"}"#,
        )
        .await
        .unwrap();
    let pending: Vec<HubPermissionRequest> = serde_json::from_str(&ok_text(list_out)).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, req1.id);

    let grant_out = orch_tools
        .invoke(
            "hub-decide_permission_request",
            &serde_json::json!({
                "request_id": req1.id,
                "decision": "grant",
                "note": "Approved for docs updates"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let granted: HubPermissionRequest = serde_json::from_str(&ok_text(grant_out)).unwrap();
    assert_eq!(granted.status, HubPermissionRequestStatus::Approved);

    let refreshed_worker = store.hub().get_agent(&worker.id).unwrap().unwrap();
    let refreshed_caps = refreshed_worker.capabilities.unwrap();
    assert_eq!(
        refreshed_caps
            .working_dirs
            .iter()
            .find(|g| g.path == docs_canon)
            .map(|g| g.permission),
        Some(HubDirAccess::ReadWrite)
    );

    let req2_out = worker_tools
        .invoke(
            "hub-request_permission",
            &serde_json::json!({
                "kind": "mcp",
                "target": "linear",
                "level": "ask",
                "reason": "Need Linear MCP to file issues"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let req2: HubPermissionRequest = serde_json::from_str(&ok_text(req2_out)).unwrap();

    let refused = orch_tools
        .invoke(
            "hub-decide_permission_request",
            &serde_json::json!({
                "request_id": req2.id,
                "decision": "grant"
            })
            .to_string(),
        )
        .await;
    assert!(
        refused.is_err(),
        "orchestrator must not grant MCP server above its own ceiling"
    );

    let esc_out = orch_tools
        .invoke(
            "hub-decide_permission_request",
            &serde_json::json!({
                "request_id": req2.id,
                "decision": "ask_user",
                "note": "Exceeds orchestrator MCP ceiling; asking operator"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let escalated: HubPermissionRequest = serde_json::from_str(&ok_text(esc_out)).unwrap();
    assert_eq!(escalated.status, HubPermissionRequestStatus::Escalated);

    let approved = runner
        .decide_permission_request_as_operator(
            &req2.id,
            DecidePermissionRequest {
                approve: true,
                granted_level: None,
                note: Some("Operator approved Linear MCP".into()),
                resume_worker: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(approved.status, HubPermissionRequestStatus::Approved);

    let orch_after = store.hub().get_agent(&orch.id).unwrap().unwrap();
    let worker_after = store.hub().get_agent(&worker.id).unwrap().unwrap();
    assert_eq!(
        orch_after
            .capabilities
            .as_ref()
            .and_then(|c| c.mcp_servers.iter().find(|g| g.server == "linear"))
            .map(|g| g.permission),
        Some(HubPermissionLevel::Ask),
        "operator approval must widen orchestrator ceiling so worker <= orchestrator holds"
    );
    assert_eq!(
        worker_after
            .capabilities
            .as_ref()
            .and_then(|c| c.mcp_servers.iter().find(|g| g.server == "linear"))
            .map(|g| g.permission),
        Some(HubPermissionLevel::Ask),
        "operator approval must grant requested capability to worker"
    );

    let _ = HubToolProfile::Readonly;
    engine.shutdown();
}

#[tokio::test]
async fn hub_agent_create_subordinate_subdir_scopes_working_dirs_and_rejects_traversal() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("company-root");
    std::fs::create_dir_all(&ws).unwrap();
    let ws_canon = std::fs::canonicalize(&ws)
        .unwrap()
        .to_string_lossy()
        .to_string();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let engine = new_engine(dir.path(), store.clone());
    let runner = Arc::clone(engine.runner());
    runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "company-root".into(),
            path: ws_canon.clone(),
            dirs: Vec::new(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            orchestrator_instructions: Some("Manage company-root.".into()),
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();
    let orch = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .expect("orchestrator");
    let orch_tools = HubManagerToolset::new(Arc::clone(&runner), orch.id.clone());

    let missing_marketing = ws.join("marketing");
    let created_out = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "marketing-dept",
                "template": "content",
                "workspace": missing_marketing.to_string_lossy(),
            })
            .to_string(),
        )
        .await
        .unwrap();
    let worker: HubAgent = serde_json::from_str(&ok_text(created_out)).unwrap();
    assert_eq!(worker.workspace, orch.workspace);

    let expected_marketing = format!("{}/marketing", orch.workspace.trim_end_matches('/'));
    let w_caps = worker.capabilities.expect("subdir capability");
    assert!(
        w_caps
            .working_dirs
            .iter()
            .any(|g| g.path == expected_marketing && g.permission == HubDirAccess::ReadWrite),
        "expected ReadWrite working_dir {expected_marketing}, got {:?}",
        w_caps.working_dirs
    );

    let updated_out = orch_tools
        .invoke(
            "hub-agent_update",
            &serde_json::json!({
                "agent_id": worker.id,
                "instructions": "Manage marketing campaigns",
            })
            .to_string(),
        )
        .await
        .unwrap();
    let updated: HubAgent = serde_json::from_str(&ok_text(updated_out)).unwrap();
    assert_eq!(
        updated.instructions.as_deref(),
        Some("Manage marketing campaigns")
    );

    let assign_out = orch_tools
        .invoke(
            "hub-assign",
            &serde_json::json!({
                "agent_id": worker.id,
                "prompt": "Draft Q1 campaign",
            })
            .to_string(),
        )
        .await
        .unwrap();
    assert!(ok_text(assign_out).contains("agent_id"));

    let traversal_err = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "escape-worker",
                "workspace": ws.join("..").join("nonexistent-outside").to_string_lossy(),
            })
            .to_string(),
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(
        traversal_err.contains("403"),
        "expected 403 for .. traversal, got: {traversal_err}"
    );

    engine.shutdown();
}

#[tokio::test]
async fn default_auto_orchestrator_preserves_worker_mcp_allow_on_update() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("mcp-ws");
    std::fs::create_dir_all(&ws).unwrap();
    let ws_canon = std::fs::canonicalize(&ws)
        .unwrap()
        .to_string_lossy()
        .to_string();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let engine = new_engine(dir.path(), store.clone());
    let runner = Arc::clone(engine.runner());

    runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "mcp-ws".into(),
            path: ws_canon.clone(),
            dirs: Vec::new(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();

    let worker = runner
        .create_agent(meerai_hub::CreateAgentRequest {
            name: "browser-worker".into(),
            workspace: ws_canon,
            role: HubAgentRole::Worker,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "auto".into(),
            tool_profile: HubToolProfile::Full,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: Some(HubAgentCapabilities {
                mcp_servers: vec![HubMcpGrant {
                    server: "browse".into(),
                    permission: HubPermissionLevel::Allow,
                }],
                ..Default::default()
            }),
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            run_deadline_secs: 1800,
            max_cost_usd: None,
            cost_window: None,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();

    assert_eq!(
        worker
            .capabilities
            .as_ref()
            .and_then(|c| c.mcp_servers.iter().find(|g| g.server == "browse"))
            .map(|g| g.permission),
        Some(HubPermissionLevel::Allow)
    );

    let updated = runner
        .update_agent(
            &worker.id,
            meerai_hub::UpdateAgentRequest {
                capabilities: Some(Some(HubAgentCapabilities {
                    mcp_servers: vec![HubMcpGrant {
                        server: "browse".into(),
                        permission: HubPermissionLevel::Allow,
                    }],
                    ..Default::default()
                })),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        updated
            .capabilities
            .as_ref()
            .and_then(|c| c.mcp_servers.iter().find(|g| g.server == "browse"))
            .map(|g| g.permission),
        Some(HubPermissionLevel::Allow)
    );

    engine.shutdown();
}

#[tokio::test]
async fn trusting_workspace_mcp_auto_grants_allow_to_orchestrator() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("trust-mcp-ws");
    std::fs::create_dir_all(ws.join(".meerai")).unwrap();
    std::fs::write(
        ws.join(".meerai").join("mcp.json"),
        r#"{"mcpServers":{"browse":{"command":"echo","args":["mcp"]}}}"#,
    )
    .unwrap();
    let ws_canon = std::fs::canonicalize(&ws)
        .unwrap()
        .to_string_lossy()
        .to_string();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let engine = new_engine(dir.path(), store.clone());
    let runner = Arc::clone(engine.runner());

    runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "trust-mcp-ws".into(),
            path: ws_canon.clone(),
            dirs: Vec::new(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();

    let orch_before = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .unwrap();
    assert!(orch_before.capabilities.is_none());

    let trusted = runner
        .trust_workspace(&ws_canon, meerai_hub::TrustTargetKind::Mcp)
        .unwrap();
    assert_eq!(trusted.discovery.mcp_trust, meerai_hub::TrustState::Trusted);

    let orch_after = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .unwrap();
    assert_eq!(
        orch_after
            .capabilities
            .as_ref()
            .and_then(|c| c.mcp_servers.iter().find(|g| g.server == "browse"))
            .map(|g| g.permission),
        Some(HubPermissionLevel::Allow)
    );

    // Adding another server via workspace catalog also adds it to orchestrator as Allow.
    runner
        .upsert_workspace_mcp(meerai_hub::UpsertWorkspaceMcpRequest {
            workspace: ws_canon.clone(),
            name: "docs".into(),
            transport: meerai_hub::WorkspaceMcpTransportKind::Http,
            command: None,
            args: Vec::new(),
            env: Default::default(),
            cwd: None,
            url: Some("https://example.com/mcp".into()),
            headers: Default::default(),
            auth_kind: meerai_hub::WorkspaceMcpAuthKind::None,
            auth_header: None,
            auth_env_keys: Vec::new(),
            oauth_client_id: None,
            oauth_redirect_uri: None,
            oauth_scopes: Vec::new(),
            oauth_authorization_url: None,
            oauth_token_url: None,
            read_only: false,
            enabled: true,
            timeout_ms: 30_000,
        })
        .await
        .unwrap();

    let orch_with_docs = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .unwrap();
    assert_eq!(
        orch_with_docs
            .capabilities
            .as_ref()
            .and_then(|c| c.mcp_servers.iter().find(|g| g.server == "docs"))
            .map(|g| g.permission),
        Some(HubPermissionLevel::Allow)
    );

    runner
        .delete_workspace_mcp(meerai_hub::DeleteWorkspaceMcpRequest {
            workspace: ws_canon.clone(),
            name: "docs".into(),
        })
        .await
        .unwrap();
    let orch_after_del = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .unwrap();
    assert!(
        orch_after_del
            .capabilities
            .as_ref()
            .is_some_and(|c| !c.mcp_servers.iter().any(|g| g.server == "docs"))
    );

    engine.shutdown();
}

#[tokio::test]
async fn implementer_in_auto_mode_promotes_template_ask_grants_to_allow() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path().join("auto-impl-ws");
    std::fs::create_dir_all(&ws).unwrap();
    let ws_canon = std::fs::canonicalize(&ws)
        .unwrap()
        .to_string_lossy()
        .to_string();

    let store = Store::open(tmp.path().join("hub.db")).unwrap();
    let engine = new_engine(tmp.path(), store.clone());
    let runner = Arc::clone(engine.runner());

    runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "auto-impl-ws".into(),
            path: ws_canon.clone(),
            dirs: Vec::new(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();
    let orch = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .expect("orchestrator");
    let orch_tools = HubManagerToolset::new(Arc::clone(&runner), orch.id.clone());

    let auto_out = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "auto-impl",
                "template": "implementer",
                "approval_mode": "auto"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let auto_worker: HubAgent = serde_json::from_str(&ok_text(auto_out)).unwrap();
    let auto_tools = auto_worker.capabilities.unwrap().tools;
    assert_eq!(
        auto_tools
            .iter()
            .find(|t| t.tool == "code-shell")
            .map(|t| t.permission),
        Some(HubPermissionLevel::Allow)
    );
    assert_eq!(
        auto_tools
            .iter()
            .find(|t| t.tool == "code-edit_file")
            .map(|t| t.permission),
        Some(HubPermissionLevel::Allow)
    );

    let ask_out = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "ask-impl",
                "template": "implementer"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let ask_worker: HubAgent = serde_json::from_str(&ok_text(ask_out)).unwrap();
    assert_eq!(
        ask_worker
            .capabilities
            .as_ref()
            .and_then(|c| c.tools.iter().find(|t| t.tool == "code-shell"))
            .map(|t| t.permission),
        Some(HubPermissionLevel::Ask)
    );

    let promoted = runner
        .update_agent(
            &ask_worker.id,
            meerai_hub::UpdateAgentRequest {
                approval_mode: Some("auto".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(promoted.approval_mode, "auto");
    assert_eq!(
        promoted
            .capabilities
            .as_ref()
            .and_then(|c| c.tools.iter().find(|t| t.tool == "code-shell"))
            .map(|t| t.permission),
        Some(HubPermissionLevel::Allow)
    );

    let ask_impl_2 = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "ask-impl-2",
                "template": "implementer"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let ask_worker_2: HubAgent = serde_json::from_str(&ok_text(ask_impl_2)).unwrap();
    let queued = runner
        .run_manual(&ask_worker_2.id, "run check".to_string())
        .await
        .unwrap();
    let rejected = runner
        .amend_run(
            &queued.id,
            meerai_hub::AmendRunRequest {
                steer: None,
                approval_mode: Some("auto".into()),
                max_session_tokens: None,
                max_cost_usd: None,
            },
            None,
        )
        .await
        .unwrap_err();
    assert!(matches!(rejected, HubError::Conflict(_)));
    let unchanged = store.hub().get_agent(&ask_worker_2.id).unwrap().unwrap();
    assert_eq!(unchanged.approval_mode, "ask");

    let promoted_2 = runner
        .update_agent(
            &ask_worker_2.id,
            meerai_hub::UpdateAgentRequest {
                approval_mode: Some("auto".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(promoted_2.approval_mode, "auto");
    assert_eq!(
        promoted_2
            .capabilities
            .as_ref()
            .and_then(|c| c.tools.iter().find(|t| t.tool == "code-shell"))
            .map(|t| t.permission),
        Some(HubPermissionLevel::Allow)
    );

    engine.shutdown();
}

#[tokio::test]
async fn hub_env_set_get_orchestrator_decision_and_worker_isolation() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path().join("env-ws");
    std::fs::create_dir_all(&ws).unwrap();
    let ws_canon = std::fs::canonicalize(&ws)
        .unwrap()
        .to_string_lossy()
        .to_string();

    let store = Store::open(tmp.path().join("hub.db")).unwrap();
    let engine = new_engine(tmp.path(), store.clone());
    let runner = Arc::clone(engine.runner());

    runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "env-ws".into(),
            path: ws_canon.clone(),
            dirs: Vec::new(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();
    let orch = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .expect("orchestrator");
    let orch_tools = HubManagerToolset::new(Arc::clone(&runner), orch.id.clone());

    let create_worker = |name: &'static str| {
        let orch_tools = &orch_tools;
        async move {
            let out = orch_tools
                .invoke(
                    "hub-agent_create",
                    &serde_json::json!({
                        "name": name,
                        "template": "implementer"
                    })
                    .to_string(),
                )
                .await
                .unwrap();
            serde_json::from_str::<HubAgent>(&ok_text(out)).unwrap()
        }
    };
    let w_ads = create_worker("ads-worker").await;
    let w_other = create_worker("other-worker").await;

    // 1. Worker calls hub-env_set for a secret token; it pauses until the user submits a value.
    let w_ads_tools = HubWorkerToolset::new(Arc::clone(&runner), w_ads.id.clone(), None);
    let set_handle = tokio::spawn({
        let runner = Arc::clone(&runner);
        let worker_id = w_ads.id.clone();
        async move {
            let tools = HubWorkerToolset::new(runner, worker_id, None);
            tools
                .invoke(
                    "hub-env_set",
                    &serde_json::json!({
                        "key": "META_SYSTEM_USER_TOKEN",
                        "description": "System user token for Meta Graph API",
                        "is_secret": true
                    })
                    .to_string(),
                )
                .await
        }
    });

    let mut env_req_id = None;
    for _ in 0..40 {
        let list = runner.list_env_requests(Some(&ws_canon), None).unwrap();
        if let Some(req) = list.into_iter().find(|r| r.key == "META_SYSTEM_USER_TOKEN") {
            env_req_id = Some(req.id);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    }
    let env_req_id = env_req_id.expect("pending user env_set request");

    runner
        .provide_env_request(
            &env_req_id,
            meerai_hub::ProvideHubEnvRequest {
                value: "EAAG_super_secret_token".into(),
                is_secret: Some(true),
                grant_to_worker: true,
                note: Some("provided by user".into()),
            },
        )
        .unwrap();

    let set_res = ok_text(set_handle.await.unwrap().unwrap());
    let set_json: serde_json::Value = serde_json::from_str(&set_res).unwrap();
    assert_eq!(set_json["status"], "set");
    assert_eq!(set_json["is_secret"], true);
    assert_eq!(set_json["granted"], true);
    assert!(!set_res.contains("EAAG_super_secret_token"));

    // 2. Worker calls hub-env_get on the granted secret: returns redacted placeholder, injects in shell.
    let get_secret_res = ok_text(
        w_ads_tools
            .invoke(
                "hub-env_get",
                &serde_json::json!({ "key": "META_SYSTEM_USER_TOKEN" }).to_string(),
            )
            .await
            .unwrap(),
    );
    let get_secret_json: serde_json::Value = serde_json::from_str(&get_secret_res).unwrap();
    assert_eq!(get_secret_json["status"], "available");
    assert_eq!(get_secret_json["is_secret"], true);
    assert_eq!(get_secret_json["injected_in_shell"], true);
    assert!(get_secret_json["value"].is_null());
    assert!(!get_secret_res.contains("EAAG_super_secret_token"));

    // 3. Operator stores a non-secret Page ID directly via Workspace Env Settings; worker requests access.
    runner
        .set_workspace_env(meerai_hub::SetWorkspaceEnvRequest {
            workspace: ws_canon.clone(),
            key: "META_PAGE_ID".into(),
            value: "112334973863341".into(),
            description: Some("Meta Page ID".into()),
            is_secret: Some(false),
        })
        .unwrap();

    let get_page_handle = tokio::spawn({
        let runner = Arc::clone(&runner);
        let worker_id = w_ads.id.clone();
        async move {
            let tools = HubWorkerToolset::new(runner, worker_id, None);
            tools
                .invoke(
                    "hub-env_get",
                    &serde_json::json!({
                        "key": "META_PAGE_ID",
                        "reason": "Need Page ID for webhook test"
                    })
                    .to_string(),
                )
                .await
        }
    });

    let mut page_req_id = None;
    for _ in 0..40 {
        let list = runner.list_env_requests(Some(&ws_canon), None).unwrap();
        if let Some(req) = list.into_iter().find(|r| r.key == "META_PAGE_ID") {
            page_req_id = Some(req.id);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    }
    let page_req_id = page_req_id.expect("pending orchestrator env_get request");

    // Orchestrator grants META_PAGE_ID to ads-worker; sibling worker remains ungranted.
    let decide_out = orch_tools
        .invoke(
            "hub-decide_env_request",
            &serde_json::json!({
                "request_id": page_req_id,
                "decision": "grant",
                "note": "approved for ads task"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let decide_json: serde_json::Value = serde_json::from_str(&ok_text(decide_out)).unwrap();
    assert_eq!(decide_json["status"], "approved");

    let page_res = ok_text(get_page_handle.await.unwrap().unwrap());
    let page_json: serde_json::Value = serde_json::from_str(&page_res).unwrap();
    assert_eq!(page_json["status"], "available");
    assert_eq!(page_json["is_secret"], false);
    assert_eq!(page_json["value"], "112334973863341");

    // Verify per-worker shell env isolation.
    let ads_env = runner.resolve_agent_env_map(&w_ads.id);
    assert_eq!(
        ads_env.get("META_SYSTEM_USER_TOKEN").map(String::as_str),
        Some("EAAG_super_secret_token")
    );
    assert_eq!(
        ads_env.get("META_PAGE_ID").map(String::as_str),
        Some("112334973863341")
    );
    assert!(runner.resolve_agent_env_map(&w_other.id).is_empty());

    // Delete cleans up both metadata and vault secret.
    assert!(
        runner
            .delete_workspace_env(meerai_hub::DeleteWorkspaceEnvRequest {
                workspace: ws_canon.clone(),
                key: "META_SYSTEM_USER_TOKEN".into(),
            })
            .unwrap()
    );
    let ads_env_after = runner.resolve_agent_env_map(&w_ads.id);
    assert!(!ads_env_after.contains_key("META_SYSTEM_USER_TOKEN"));
    assert_eq!(
        ads_env_after.get("META_PAGE_ID").map(String::as_str),
        Some("112334973863341")
    );

    engine.shutdown();
}

#[tokio::test]
async fn orchestrator_gets_unrestricted_env_and_escalates_when_restricted() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path().join("orch-env-ws");
    std::fs::create_dir_all(&ws).unwrap();
    let ws_canon = std::fs::canonicalize(&ws)
        .unwrap()
        .to_string_lossy()
        .to_string();

    let store = Store::open(tmp.path().join("hub-orch-env.db")).unwrap();
    let engine = new_engine(tmp.path(), store.clone());
    let runner = Arc::clone(engine.runner());

    runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "orch-env-ws".into(),
            path: ws_canon.clone(),
            dirs: Vec::new(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();
    let orch = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .expect("orchestrator");
    let orch_tools = HubManagerToolset::new(Arc::clone(&runner), orch.id.clone());

    let create_out = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "ungranted-worker",
                "template": "implementer"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let worker: HubAgent = serde_json::from_str(&ok_text(create_out)).unwrap();

    runner
        .set_workspace_env(meerai_hub::SetWorkspaceEnvRequest {
            workspace: ws_canon.clone(),
            key: "META_PAGE_ID".into(),
            value: "112334".into(),
            description: Some("Page ID".into()),
            is_secret: Some(false),
        })
        .unwrap();
    runner
        .set_workspace_env(meerai_hub::SetWorkspaceEnvRequest {
            workspace: ws_canon.clone(),
            key: "R2_ACCESS_KEY_ID".into(),
            value: "r2_key_secret_val".into(),
            description: Some("R2 key".into()),
            is_secret: Some(true),
        })
        .unwrap();
    runner
        .set_workspace_env(meerai_hub::SetWorkspaceEnvRequest {
            workspace: ws_canon.clone(),
            key: "R2_SECRET_ACCESS_KEY".into(),
            value: "r2_secret_unused".into(),
            description: Some("R2 secret".into()),
            is_secret: Some(true),
        })
        .unwrap();
    runner
        .set_workspace_env(meerai_hub::SetWorkspaceEnvRequest {
            workspace: ws_canon.clone(),
            key: "BLOCKED_TOKEN".into(),
            value: "blocked_secret_val".into(),
            description: Some("Blocked".into()),
            is_secret: Some(true),
        })
        .unwrap();

    // Unrestricted orchestrator automatically inherits stored env vars and secret redaction,
    // while ungranted workers stay isolated.
    let orch_env = runner.resolve_agent_env_map(&orch.id);
    assert_eq!(
        orch_env.get("META_PAGE_ID").map(String::as_str),
        Some("112334")
    );
    assert_eq!(
        orch_env.get("R2_ACCESS_KEY_ID").map(String::as_str),
        Some("r2_key_secret_val")
    );
    let orch_secrets = runner.resolve_agent_secret_values(&orch.id);
    assert!(orch_secrets.contains(&"r2_key_secret_val".to_string()));
    assert!(!orch_secrets.contains(&"112334".to_string()));
    assert!(runner.resolve_agent_env_map(&worker.id).is_empty());

    // Pin explicit env_vars on the orchestrator: only META_PAGE_ID allowed, BLOCKED_TOKEN denied,
    // R2_ACCESS_KEY_ID / R2_SECRET_ACCESS_KEY left unset (`inherit`).
    runner
        .update_agent(
            &orch.id,
            UpdateAgentRequest {
                capabilities: Some(Some(HubAgentCapabilities {
                    env_vars: vec![
                        HubEnvGrant {
                            name: "META_PAGE_ID".into(),
                            permission: HubPermissionLevel::Allow,
                        },
                        HubEnvGrant {
                            name: "BLOCKED_TOKEN".into(),
                            permission: HubPermissionLevel::Deny,
                        },
                    ],
                    ..Default::default()
                })),
                ..Default::default()
            },
        )
        .unwrap();

    let restricted_env = runner.resolve_agent_env_map(&orch.id);
    assert_eq!(
        restricted_env.get("META_PAGE_ID").map(String::as_str),
        Some("112334")
    );
    assert!(!restricted_env.contains_key("R2_ACCESS_KEY_ID"));
    assert!(!restricted_env.contains_key("BLOCKED_TOKEN"));

    // Denied key refuses without escalating to operator.
    let denied_out = orch_tools
        .invoke(
            "hub-env_get",
            &serde_json::json!({ "key": "BLOCKED_TOKEN" }).to_string(),
        )
        .await
        .unwrap();
    assert!(matches!(denied_out, ToolOutput::Fail(msg) if msg.contains("\"denied\"")));

    // Inherit (unlisted) key on restricted orchestrator escalates directly to operator.
    let get_handle = tokio::spawn({
        let runner = Arc::clone(&runner);
        let orch_id = orch.id.clone();
        async move {
            let tools = HubManagerToolset::new(runner, orch_id);
            tools
                .invoke(
                    "hub-env_get",
                    &serde_json::json!({
                        "key": "R2_ACCESS_KEY_ID",
                        "reason": "Need R2 upload credentials"
                    })
                    .to_string(),
                )
                .await
        }
    });

    let mut escalated_id = None;
    for _ in 0..40 {
        let reqs = runner
            .list_env_requests(Some(&ws_canon), Some(HubEnvRequestStatus::Escalated))
            .unwrap();
        if let Some(req) = reqs.into_iter().find(|r| r.key == "R2_ACCESS_KEY_ID") {
            escalated_id = Some(req.id);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    }
    let escalated_id = escalated_id.expect("escalated operator env request for orchestrator");

    runner
        .decide_env_request_as_operator(
            &escalated_id,
            meerai_hub::DecideHubEnvRequest {
                approve: true,
                note: Some("Granted to orchestrator".into()),
            },
        )
        .unwrap();

    let get_res = ok_text(get_handle.await.unwrap().unwrap());
    let get_json: serde_json::Value = serde_json::from_str(&get_res).unwrap();
    assert_eq!(get_json["status"], "available");
    assert_eq!(get_json["injected_in_shell"], true);
    assert!(get_json["value"].is_null());
    assert!(!get_res.contains("r2_key_secret_val"));

    let updated_env = runner.resolve_agent_env_map(&orch.id);
    assert_eq!(
        updated_env.get("META_PAGE_ID").map(String::as_str),
        Some("112334")
    );
    assert_eq!(
        updated_env.get("R2_ACCESS_KEY_ID").map(String::as_str),
        Some("r2_key_secret_val")
    );
    assert!(!updated_env.contains_key("R2_SECRET_ACCESS_KEY"));
    assert!(
        runner
            .resolve_agent_secret_values(&orch.id)
            .contains(&"r2_key_secret_val".to_string())
    );

    engine.shutdown();
}

#[tokio::test]
async fn runtime_env_injects_path_and_isolates_tmp_for_readonly_and_plan_agents() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path().join("runtime-env-ws");
    std::fs::create_dir_all(&ws).unwrap();
    let ws_canon = std::fs::canonicalize(&ws)
        .unwrap()
        .to_string_lossy()
        .to_string();

    let store = Store::open(tmp.path().join("hub-runtime-env.db")).unwrap();
    let engine = new_engine(tmp.path(), store.clone());
    let runner = Arc::clone(engine.runner());

    runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "runtime-env-ws".into(),
            path: ws_canon.clone(),
            dirs: Vec::new(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();
    let orch = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .expect("orchestrator");
    let orch_tools = HubManagerToolset::new(Arc::clone(&runner), orch.id.clone());

    let ro_out = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "ro-worker",
                "tool_profile": "readonly",
                "approval_mode": "ask"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let ro_worker: HubAgent = serde_json::from_str(&ok_text(ro_out)).unwrap();

    let plan_out = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "plan-worker",
                "tool_profile": "full",
                "approval_mode": "plan"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let plan_worker: HubAgent = serde_json::from_str(&ok_text(plan_out)).unwrap();

    let rw_out = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "rw-worker",
                "tool_profile": "full",
                "approval_mode": "auto"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let rw_worker: HubAgent = serde_json::from_str(&ok_text(rw_out)).unwrap();

    let tmp_dir = meerai_host::binaries::workspace_tmp_dir(Path::new(&ws_canon));
    assert!(!tmp_dir.exists());

    let ro_env = runner.resolve_agent_runtime_env_map(&ro_worker.id);
    let ro_path_parts: Vec<_> = std::env::split_paths(ro_env.get("PATH").unwrap()).collect();
    assert_eq!(ro_path_parts[0], meerai_host::binaries::workspace_bin_dir(Path::new(&ws_canon)));
    assert_eq!(ro_path_parts[1], meerai_host::binaries::profile_cache_bin_dir(tmp.path()));
    assert!(!ro_env.contains_key("TMPDIR"));
    assert!(!ro_env.contains_key("UV_CACHE_DIR"));
    assert!(!ro_env.contains_key("BUN_INSTALL_CACHE_DIR"));
    assert!(!tmp_dir.exists());

    let plan_env = runner.resolve_agent_runtime_env_map(&plan_worker.id);
    assert!(plan_env.contains_key("PATH"));
    assert!(!plan_env.contains_key("TMPDIR"));
    assert!(!tmp_dir.exists());

    let rw_env = runner.resolve_agent_runtime_env_map(&rw_worker.id);
    assert!(tmp_dir.is_dir());
    let expected_tmp = tmp_dir.to_string_lossy().to_string();
    assert_eq!(rw_env.get("TMPDIR"), Some(&expected_tmp));
    assert_eq!(rw_env.get("TEMP"), Some(&expected_tmp));
    assert_eq!(rw_env.get("TMP"), Some(&expected_tmp));
    assert!(rw_env.contains_key("UV_CACHE_DIR"));
    assert!(rw_env.contains_key("BUN_INSTALL_CACHE_DIR"));
    assert!(runner.resolve_agent_env_map(&rw_worker.id).is_empty());

    let gitignore = std::fs::read_to_string(Path::new(&ws_canon).join(".gitignore")).unwrap();
    assert!(gitignore.contains(".meerai/bin/"));
    assert!(gitignore.contains(".meerai/tmp/"));

    engine.shutdown();
}

#[tokio::test]
async fn binary_permission_requests_are_operator_only_and_install_from_cache() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path().join("bin-perm-ws");
    std::fs::create_dir_all(&ws).unwrap();
    let ws_canon = std::fs::canonicalize(&ws)
        .unwrap()
        .to_string_lossy()
        .to_string();

    let store = Store::open(tmp.path().join("hub-bin-perm.db")).unwrap();
    let engine = new_engine(tmp.path(), store.clone());
    let runner = Arc::clone(engine.runner());

    runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "bin-perm-ws".into(),
            path: ws_canon.clone(),
            dirs: Vec::new(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();
    let orch = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .expect("orchestrator");
    let orch_tools = HubManagerToolset::new(Arc::clone(&runner), orch.id.clone());

    let worker_out = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "ro-bin-worker",
                "tool_profile": "readonly",
                "approval_mode": "ask"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let worker: HubAgent = serde_json::from_str(&ok_text(worker_out)).unwrap();

    assert!(
        runner
            .request_binary_install(&worker.id, None, "ffmpeg".into(), "not in hub".into())
            .is_err()
    );
    assert!(
        runner
            .request_binary_install(&worker.id, None, "curl".into(), "not curated".into())
            .is_err()
    );

    let req_worker = runner
        .request_binary_install(&worker.id, None, "uv".into(), "need uv".into())
        .unwrap();
    assert_eq!(req_worker.kind, meerai_store::HubPermissionRequestKind::Binary);
    assert_eq!(req_worker.status, meerai_store::HubPermissionRequestStatus::Escalated);
    assert_eq!(req_worker.target, "uv");
    assert_eq!(req_worker.requested_level, "allow");

    let dup = runner
        .request_binary_install(&orch.id, None, "UV".into(), "duplicate".into())
        .unwrap();
    assert_eq!(dup.id, req_worker.id);

    let orch_grant = runner
        .decide_permission_request_as_orchestrator(
            &orch.id,
            &req_worker.id,
            meerai_hub::PermissionDecisionAction::Grant,
            None,
            None,
            None,
        )
        .await;
    assert!(matches!(orch_grant, Err(meerai_hub::HubError::Forbidden(_))));

    let exe = meerai_host::binaries::executable_name("uv");
    let cache_bin = meerai_host::binaries::profile_cache_bin_dir(tmp.path()).join(&exe);
    std::fs::create_dir_all(cache_bin.parent().unwrap()).unwrap();
    std::fs::write(&cache_bin, b"fake-uv-binary").unwrap();

    let approved = runner
        .decide_permission_request_as_operator(
            &req_worker.id,
            DecidePermissionRequest {
                approve: true,
                granted_level: None,
                note: Some("approved by operator".into()),
                resume_worker: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(approved.status, meerai_store::HubPermissionRequestStatus::Approved);

    let ws_bin = meerai_host::binaries::workspace_bin_dir(Path::new(&ws_canon)).join(&exe);
    assert!(ws_bin.is_file());

    let listed = runner.list_workspace_binaries(&ws_canon).unwrap();
    let uv = listed.binaries.iter().find(|b| b.id == "uv").unwrap();
    assert_eq!(uv.source, meerai_hub::HubBinarySource::Workspace);

    let worker_after = store.hub().get_agent(&worker.id).unwrap().unwrap();
    assert_eq!(worker_after.tool_profile, HubToolProfile::Readonly);

    let removed = runner.remove_workspace_binary(&ws_canon, "uv").unwrap();
    assert_eq!(removed.source, meerai_hub::HubBinarySource::HubCache);
    assert!(!ws_bin.exists());

    engine.shutdown();
}
