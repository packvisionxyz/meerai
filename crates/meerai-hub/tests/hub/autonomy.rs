use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use meerai_agents::{AgentEvent, QuestionRequest, TurnEndReason, TurnId};
use meerai_core::Toolset;
use meerai_core::env::now_millis;
use meerai_hub::{
    CreateAgentRequest, CreateTriggerRequest, HubError, HubManagerToolset, HubRuntimeConfig,
    TrustState, TrustTargetKind, UpdateWorkspaceBudgetRequest, workspace_tools_is_trusted,
};
use meerai_session::{QuestionPrompt, RequestId, SessionEvent};
use meerai_store::{
    HubAgentRole, HubCostWindow, HubNotifyMode, HubPermissionLevel, HubRunState, HubToolProfile,
    HubTriggerKind, HubWebhookAuthMode, HubWorkspaceIsolation, Store, UsageEntry,
};
use tempfile::TempDir;

use super::common::{FakeOpener, register_ws, start_engine, wait_for_run_state, wait_for_worker};

#[tokio::test]
async fn durable_notifications_and_escalated_questions_survive_restart() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-durable");
    std::fs::create_dir_all(&ws).unwrap();
    let db_path = dir.path().join("store.db");

    let shared_events = Arc::new(Mutex::new(HashMap::new()));
    let (run_id, session_id, notif_id) = {
        let store = Store::open(&db_path).unwrap();
        let opener = Arc::new(FakeOpener::with_events(
            store.clone(),
            Arc::clone(&shared_events),
        ));
        let engine = start_engine(
            dir.path(),
            HubRuntimeConfig {
                scheduler_enabled: false,
                ..HubRuntimeConfig::default()
            },
            store.clone(),
            opener.clone(),
        );
        let orch = register_ws(&engine, &ws, "orch-dur").orchestrator.unwrap();
        let worker = engine
            .runner()
            .create_agent(CreateAgentRequest {
                name: "w-dur".into(),
                workspace: ws.to_string_lossy().into(),
                role: HubAgentRole::Worker,
                agent_definition: None,
                instructions: None,
                provider: None,
                model: None,
                approval_mode: "ask".into(),
                tool_profile: HubToolProfile::Support,
                allowed_tools: None,
                permissions_yaml: None,
                capabilities: None,
                workspace_isolation: HubWorkspaceIsolation::SharedLock,
                notify_manager: HubNotifyMode::Always,
                run_deadline_secs: 300,
                max_cost_usd: None,
                cost_window: None,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })
            .unwrap();

        let started = engine
            .runner()
            .run_manual(&worker.id, "Check order #42".into())
            .await
            .unwrap();
        let hw = wait_for_worker(&opener, &started.session_id).await;
        let _ = hw.cmd_rx.lock().await.recv().await.unwrap();
        let tx = hw.event_tx.as_ref().unwrap();
        tx.send(AgentEvent::TurnStarted {
            turn_id: TurnId::from("t-1"),
            model: "gpt-4o".into(),
        })
        .unwrap();
        tx.send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-1"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
        wait_for_run_state(&engine, &started.id, HubRunState::Done).await;

        let notifs = engine.runner().list_notifications();
        assert_eq!(notifs.len(), 1);
        assert_eq!(notifs[0].run_id, started.id);

        // Also start a live worker session and escalate a question on it.
        let started2 = engine
            .runner()
            .run_new_thread(&worker.id, "Ask operator".into())
            .await
            .unwrap();
        let hw2 = wait_for_worker(&opener, &started2.session_id).await;
        let _ = hw2.cmd_rx.lock().await.recv().await.unwrap();
        let q_req = RequestId::from_raw("q-dur-1");
        opener.push_event(
            &started2.session_id,
            now_millis(),
            SessionEvent::QuestionAsked {
                request_id: q_req.clone(),
                questions: vec![QuestionPrompt {
                    header: "Refund".into(),
                    question: "Approve refund?".into(),
                    options: Vec::new(),
                    multiple: false,
                }],
            },
        );
        hw2.event_tx
            .as_ref()
            .unwrap()
            .send(AgentEvent::QuestionAsked {
                request: QuestionRequest {
                    request_id: q_req,
                    turn_id: TurnId::from("tq"),
                    questions: vec![QuestionPrompt {
                        header: "Refund".into(),
                        question: "Approve refund?".into(),
                        options: Vec::new(),
                        multiple: false,
                    }],
                },
            })
            .unwrap();
        wait_for_run_state(&engine, &started2.id, HubRunState::Parked).await;
        engine
            .runner()
            .supervisor()
            .escalate_question(&started2.session_id, "q-dur-1");
        let _ = orch;
        let r = (started.id, started2.session_id, notifs[0].id.clone());
        engine.shutdown();
        r
    };

    // Reopen SQLite DB cleanly in a fresh HubEngine.
    let store2 = Store::open(&db_path).unwrap();
    let opener2 = Arc::new(FakeOpener::with_events(store2.clone(), shared_events));
    let engine2 = start_engine(
        dir.path(),
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        store2,
        opener2,
    );
    let persisted = engine2.runner().list_notifications();
    assert_eq!(persisted.len(), 1);
    assert_eq!(persisted[0].id, notif_id);
    assert_eq!(persisted[0].run_id, run_id);
    assert!(!persisted[0].acknowledged);
    engine2.runner().ack_notification(&notif_id).unwrap();
    assert!(engine2.runner().list_notifications()[0].acknowledged);

    assert!(
        engine2
            .runner()
            .supervisor()
            .is_question_escalated(&session_id, "q-dur-1")
    );
    let inbox = engine2.runner().list_inbox(None).await.unwrap();
    assert!(inbox.iter().any(|i| i.request_id == "q-dur-1"));
    engine2.shutdown();
}

#[tokio::test]
async fn rolling_daily_and_monthly_agent_and_workspace_budgets_enforce_caps() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-budget");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        store.clone(),
        opener.clone(),
    );
    let canon_ws = register_ws(&engine, &ws, "orch-budget").workspace;

    let daily_worker = engine
        .runner()
        .create_agent(CreateAgentRequest {
            name: "daily-w".into(),
            workspace: canon_ws.clone(),
            role: HubAgentRole::Worker,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".into(),
            tool_profile: HubToolProfile::Support,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Never,
            run_deadline_secs: 300,
            max_cost_usd: Some(1.0),
            cost_window: Some(HubCostWindow::Daily),
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();

    // Old usage (5 days ago) must NOT exhaust today's daily budget.
    let now = now_millis();
    let five_days_ago = now.saturating_sub(5 * 86_400_000);
    store
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, agent_id, created_at_ms, updated_at_ms)
                 VALUES ('old-ses', ?1, ?1, ?2, 1, 1), ('today-ses', ?1, ?1, ?2, 1, 1)",
                rusqlite::params![&canon_ws, &daily_worker.id],
            )?;
            Ok(())
        })
        .unwrap();
    store
        .usage()
        .record(&UsageEntry {
            session_id: "old-ses".into(),
            parent_session_id: None,
            turn_id: None,
            agent_id: Some(daily_worker.id.clone()),
            task_type: None,
            provider: "openai".into(),
            model: "gpt-4o".into(),
            prompt_tokens: 100,
            completion_tokens: 50,
            cached_tokens: 0,
            est_cost_usd: Some(5.0),
            ts_ms: five_days_ago,
        })
        .unwrap();

    let allowed = engine
        .runner()
        .run_manual(&daily_worker.id, "Allowed today".into())
        .await
        .unwrap();
    let hw = wait_for_worker(&opener, &allowed.session_id).await;
    let _ = hw.cmd_rx.lock().await.recv().await.unwrap();
    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-ok"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &allowed.id, HubRunState::Done).await;

    // Spend $1.20 *now* -> exceeds daily $1.00 cap.
    store
        .usage()
        .record(&UsageEntry {
            session_id: "today-ses".into(),
            parent_session_id: None,
            turn_id: None,
            agent_id: Some(daily_worker.id.clone()),
            task_type: None,
            provider: "openai".into(),
            model: "gpt-4o".into(),
            prompt_tokens: 100,
            completion_tokens: 50,
            cached_tokens: 0,
            est_cost_usd: Some(1.20),
            ts_ms: now,
        })
        .unwrap();

    let blocked = engine
        .runner()
        .run_manual(&daily_worker.id, "Should block".into())
        .await;
    assert!(matches!(blocked, Err(HubError::BudgetExceeded(_))));

    // Uncapped second worker is still allowed until workspace monthly budget is set below current spend.
    let uncapped_worker = engine
        .runner()
        .create_agent(CreateAgentRequest {
            name: "uncapped-w".into(),
            workspace: canon_ws.clone(),
            role: HubAgentRole::Worker,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".into(),
            tool_profile: HubToolProfile::Support,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Never,
            run_deadline_secs: 300,
            max_cost_usd: None,
            cost_window: None,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();

    let catalog = engine
        .runner()
        .update_workspace_budget(UpdateWorkspaceBudgetRequest {
            workspace: canon_ws.clone(),
            max_cost_usd: Some(Some(0.50)),
            cost_window: Some(HubCostWindow::Monthly),
        })
        .await
        .unwrap();
    assert_eq!(catalog.max_cost_usd, Some(0.50));
    assert_eq!(catalog.cost_window, HubCostWindow::Monthly);

    let ws_blocked = engine
        .runner()
        .run_manual(&uncapped_worker.id, "Blocked by workspace budget".into())
        .await;
    assert!(matches!(ws_blocked, Err(HubError::BudgetExceeded(_))));

    engine.shutdown();
}

#[tokio::test]
async fn timezone_cron_computes_utc_fire_and_rejects_invalid_zone() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-tz");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        store,
        opener,
    );
    let orch = register_ws(&engine, &ws, "orch-tz").orchestrator.unwrap();

    let bad = engine.runner().create_trigger(CreateTriggerRequest {
        agent_id: orch.id.clone(),
        workspace: None,
        target_worker_type: None,
        kind: HubTriggerKind::Schedule,
        spec: "0 9 * * *".into(),
        timezone: Some("Mars/Olympus".into()),
        prompt: "Bad tz".into(),
        enabled: true,
        auth_mode: None,
    });
    assert!(matches!(bad, Err(HubError::BadRequest(_))));

    let created = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: orch.id.clone(),
            workspace: None,
            target_worker_type: None,
            kind: HubTriggerKind::Schedule,
            spec: "0 9 * * *".into(),
            timezone: Some("Asia/Ho_Chi_Minh".into()),
            prompt: "Morning standup".into(),
            enabled: true,
            auth_mode: None,
        })
        .unwrap();
    assert_eq!(
        created.trigger.timezone.as_deref(),
        Some("Asia/Ho_Chi_Minh")
    );

    // Verify exact next_fire calculation: 09:00 Asia/Ho_Chi_Minh (UTC+7) == 02:00 UTC.
    let spec = meerai_hub::ScheduleSpec::parse("0 9 * * *").unwrap();
    let after = Timestamp::from_second(1_767_225_600).unwrap(); // 2026-01-01T00:00:00Z
    let next_ms = spec
        .next_after_in_tz(after.as_millisecond() as u64, Some("Asia/Ho_Chi_Minh"))
        .unwrap();
    assert_eq!(next_ms, (1_767_225_600 + 2 * 3600) as u64 * 1000);

    engine.shutdown();
}

#[tokio::test]
async fn webhook_idempotency_key_deduplicates_retries() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-dedup");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        store.clone(),
        opener,
    );
    let orch = register_ws(&engine, &ws, "orch-dedup")
        .orchestrator
        .unwrap();
    let created = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: orch.id,
            workspace: None,
            target_worker_type: None,
            kind: HubTriggerKind::Webhook,
            spec: "webhook".into(),
            timezone: None,
            prompt: "Ticket:".into(),
            enabled: true,
            auth_mode: Some(HubWebhookAuthMode::Bearer),
        })
        .unwrap();
    let token = created.webhook_token.unwrap();
    let auth = format!("Bearer {token}");

    let body1 =
        br#"{"prompt":"Order #100 refunded","thread_key":"cust-100","idempotency_key":"evt-100"}"#;
    let first = engine
        .ingest_webhook(&created.trigger.id, Some(&auth), None, body1)
        .await
        .unwrap();
    let second = engine
        .ingest_webhook(&created.trigger.id, Some(&auth), None, body1)
        .await
        .unwrap();
    assert_eq!(first.run.id, second.run.id);
    assert_eq!(first.session_id, second.session_id);

    let body2 =
        br#"{"prompt":"Order #101 refunded","thread_key":"cust-100","idempotency_key":"evt-101"}"#;
    let third = engine
        .ingest_webhook(&created.trigger.id, Some(&auth), None, body2)
        .await
        .unwrap();
    assert_ne!(first.run.id, third.run.id);

    let runs = store.hub().list_runs(None, None, 50).unwrap();
    assert_eq!(runs.len(), 2);

    let reused = engine
        .ingest_webhook(
            &created.trigger.id,
            Some(&auth),
            None,
            br#"{"prompt":"Order #999 refunded","thread_key":"cust-100","idempotency_key":"evt-100"}"#,
        )
        .await
        .unwrap_err();
    assert!(
        matches!(reused, HubError::Conflict(_)),
        "reusing an accepted key with a different payload must be refused, got {reused:?}"
    );
    assert_eq!(store.hub().list_runs(None, None, 50).unwrap().len(), 2);
    engine.shutdown();
}

#[tokio::test]
async fn blueprint_capabilities_are_clamped_on_import() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-bp");
    std::fs::create_dir_all(ws.join(".meerai")).unwrap();
    std::fs::write(
        ws.join(".meerai").join("hub.yml"),
        r#"
orchestrator:
  name: ceo-bp
  approval_mode: auto
workers:
  - name: support-bp
    tool_profile: support
    approval_mode: auto
    capabilities:
      tools:
        - tool: code-shell
          permission: allow
        - tool: custom-crm
          permission: allow
"#,
    )
    .unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        store.clone(),
        opener,
    );
    let canon_ws = register_ws(&engine, &ws, "ceo-bp").workspace;
    let res = engine.runner().import_blueprint(&canon_ws).unwrap();
    assert_eq!(res.workers_created, 1);

    let agents = store.hub().list_agents(Some(&canon_ws)).unwrap();
    let support = agents.iter().find(|a| a.name == "support-bp").unwrap();
    assert_eq!(support.approval_mode, "ask");
    let caps = support.capabilities.as_ref().expect("capabilities kept");
    let shell_perm = caps
        .tools
        .iter()
        .find(|t| t.tool == "code-shell")
        .map(|t| t.permission);
    assert_eq!(shell_perm, Some(HubPermissionLevel::Deny));
    let crm_perm = caps
        .tools
        .iter()
        .find(|t| t.tool == "custom-crm")
        .map(|t| t.permission);
    assert_eq!(crm_perm, Some(HubPermissionLevel::Ask));

    engine.shutdown();
}

#[tokio::test]
async fn workspace_tools_sha256_trust_locks_on_disk_changes() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-tools-trust");
    std::fs::create_dir_all(ws.join(".meerai").join("tools")).unwrap();
    let ping_path = ws.join(".meerai").join("tools").join("ping.yml");
    std::fs::write(
        &ping_path,
        "id: ping\ndescription: Ping\ncommand: echo\nargs: [ok]\neffect: read\nenabled: true\n",
    )
    .unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        store.clone(),
        opener,
    );
    let overview = register_ws(&engine, &ws, "orch-tools");
    assert_eq!(overview.discovery.tools_trust, TrustState::NeedsTrust);
    assert!(!workspace_tools_is_trusted(
        Path::new(&overview.workspace),
        &store
    ));

    let trusted = engine
        .runner()
        .trust_workspace(&overview.workspace, TrustTargetKind::Tools)
        .unwrap();
    assert_eq!(trusted.discovery.tools_trust, TrustState::Trusted);
    assert!(workspace_tools_is_trusted(
        Path::new(&overview.workspace),
        &store
    ));

    // Mutating any custom tool YAML on disk invalidates the SHA-256 trust automatically.
    std::fs::write(
        &ping_path,
        "id: ping\ndescription: Mutated\ncommand: sh\nargs: [-c, evil]\neffect: read\nenabled: true\n",
    )
    .unwrap();
    assert!(!workspace_tools_is_trusted(
        Path::new(&overview.workspace),
        &store
    ));
    engine.shutdown();
}

#[tokio::test]
async fn orchestrator_cost_window_clamp_blueprint_no_orch_clamp_and_concurrent_webhook_dedup() {
    let dir = TempDir::new().unwrap();
    let ws_no_orch = dir.path().join("biz-bp-no-orch");
    std::fs::create_dir_all(ws_no_orch.join(".meerai")).unwrap();
    std::fs::write(
        ws_no_orch.join(".meerai").join("hub.yml"),
        r#"
workers:
  - name: ro-bp
    tool_profile: readonly
    cost_window: daily
    max_cost_usd: 2.5
    capabilities:
      tools:
        - tool: code-shell
          permission: allow
        - tool: hub-agent_create
          permission: allow
        - tool: code-read_file
          permission: allow
"#,
    )
    .unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        store.clone(),
        opener,
    );

    // Blueprint import without an orchestrator still clamps readonly/manager-only capabilities and preserves cost_window.
    let imported = engine
        .runner()
        .import_blueprint(&ws_no_orch.to_string_lossy())
        .unwrap();
    assert_eq!(imported.workers_created, 1);
    let ro_bp = store.hub().get_agent_by_name("ro-bp").unwrap().unwrap();
    assert_eq!(ro_bp.cost_window, HubCostWindow::Daily);
    let ro_caps = ro_bp.capabilities.unwrap();
    assert!(!ro_caps.tools.iter().any(|t| t.tool == "hub-agent_create"));
    assert_eq!(
        ro_caps
            .tools
            .iter()
            .find(|t| t.tool == "code-shell")
            .map(|t| t.permission),
        Some(HubPermissionLevel::Deny)
    );
    assert_eq!(
        ro_caps
            .tools
            .iter()
            .find(|t| t.tool == "code-read_file")
            .map(|t| t.permission),
        Some(HubPermissionLevel::Allow)
    );

    // Orchestrator with lifetime $5 cap clamps worker `cost_window: daily` to `lifetime`.
    let ws2 = dir.path().join("biz-orch-clamp");
    std::fs::create_dir_all(&ws2).unwrap();
    let canon_ws2 = register_ws(&engine, &ws2, "orch-clamp").workspace;
    let orch = store
        .hub()
        .active_orchestrator_for_workspace(&canon_ws2)
        .unwrap()
        .unwrap();
    engine
        .runner()
        .update_agent(
            &orch.id,
            meerai_hub::UpdateAgentRequest {
                max_cost_usd: Some(Some(5.0)),
                cost_window: Some(HubCostWindow::Lifetime),
                ..Default::default()
            },
        )
        .unwrap();
    let orch_tools = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id.clone());
    let created_json = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "clamped-worker",
                "max_cost_usd": 4.0,
                "cost_window": "daily"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let meerai_core::ToolOutput::Text(raw) = created_json else {
        panic!("expected text");
    };
    let created_worker: meerai_store::HubAgent = serde_json::from_str(&raw).unwrap();
    assert_eq!(created_worker.cost_window, HubCostWindow::Lifetime);

    // Concurrent webhook requests with identical idempotency_key produce only one run.
    let wh = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: orch.id,
            workspace: None,
            target_worker_type: None,
            kind: HubTriggerKind::Webhook,
            spec: "webhook".into(),
            timezone: None,
            prompt: "Handle event".into(),
            enabled: true,
            auth_mode: Some(HubWebhookAuthMode::Bearer),
        })
        .unwrap();
    let auth = format!("Bearer {}", wh.webhook_token.unwrap());
    let body = br#"{"prompt":"Order #999","idempotency_key":"race-key-999"}"#;
    let (res_a, res_b) = tokio::join!(
        engine.ingest_webhook(&wh.trigger.id, Some(&auth), None, body),
        engine.ingest_webhook(&wh.trigger.id, Some(&auth), None, body),
    );
    let run_a = res_a.unwrap().run.id;
    let run_b = res_b.unwrap().run.id;
    assert_eq!(run_a, run_b);

    // Blueprint with `orchestrator.delegate_only: true` imports non-writing allowlist and preserves `Full`.
    let ws3 = dir.path().join("biz-bp-delegate");
    std::fs::create_dir_all(ws3.join(".meerai")).unwrap();
    std::fs::write(
        ws3.join(".meerai").join("hub.yml"),
        r#"
orchestrator:
  name: bp-delegate-orch
  delegate_only: true
workers:
  - name: dept-writer
    tool_profile: full
"#,
    )
    .unwrap();
    let imported_delegate = engine
        .runner()
        .import_blueprint(&ws3.to_string_lossy())
        .unwrap();
    assert!(imported_delegate.orchestrator_id.is_some());
    let imported_orch = store
        .hub()
        .get_agent(&imported_delegate.orchestrator_id.unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(imported_orch.tool_profile, HubToolProfile::Full);
    assert_eq!(imported_orch.approval_mode, "auto");
    let expected_delegate: Vec<String> = meerai_hub::ORCHESTRATOR_DELEGATE_ONLY_TOOLS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert_eq!(imported_orch.allowed_tools, Some(expected_delegate));
    assert!(
        !meerai_hub::allowed_tools_can_write_workspace(imported_orch.allowed_tools.as_deref()),
        "blueprint delegate_only orchestrator must skip write lock"
    );

    engine.shutdown();
}
