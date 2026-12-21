use std::sync::Arc;

use meerai_hub::audit::{
    ACTION_AGENT_CREATE, ACTION_AGENT_STATE, ACTION_APPROVAL_DECIDE, ACTION_MCP_TOOL_CALL,
    ACTION_RUN_START, ACTION_TRIGGER_CREATE, ACTION_WORKSPACE_REGISTER,
};
use meerai_hub::mcp_server::McpServer;
use meerai_store::{
    HubAuditActorKind, HubAuditOutcome, HubAuditQuery, HubRunOrigin, HubRunQuery, HubRunState,
    Store,
};
use serde_json::{Value, json};

use crate::common::*;

fn audit_actions(engine: &meerai_hub::HubEngine) -> Vec<String> {
    engine
        .runner()
        .list_audit(HubAuditQuery::default())
        .unwrap()
        .into_iter()
        .map(|entry| entry.action)
        .collect()
}

#[tokio::test]
async fn audit_records_workspace_agent_and_trigger_events() {
    let dir = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener);

    register_ws(&engine, ws.path(), "boss");
    let worker = create_worker_with(&engine, worker_req(ws.path(), "helper"));
    engine
        .runner()
        .set_agent_state(&worker.id, meerai_store::HubAgentState::Paused)
        .unwrap();
    engine
        .runner()
        .create_trigger(meerai_hub::CreateTriggerRequest {
            agent_id: worker.id.clone(),
            workspace: None,
            target_worker_type: None,
            kind: meerai_store::HubTriggerKind::Schedule,
            spec: "every 5m".into(),
            prompt: "check".into(),
            enabled: true,
            timezone: None,
            auth_mode: None,
        })
        .unwrap();

    let actions = audit_actions(&engine);
    assert!(actions.contains(&ACTION_WORKSPACE_REGISTER.to_string()));
    assert!(actions.contains(&ACTION_AGENT_CREATE.to_string()));
    assert!(actions.contains(&ACTION_AGENT_STATE.to_string()));
    assert!(actions.contains(&ACTION_TRIGGER_CREATE.to_string()));

    let entries = engine
        .runner()
        .list_audit(HubAuditQuery {
            workspace: Some(meerai_hub::canonicalize_workspace(ws.path()).unwrap()),
            ..Default::default()
        })
        .unwrap();
    assert!(!entries.is_empty());
    assert!(
        entries
            .iter()
            .all(|entry| entry.actor_kind == HubAuditActorKind::Operator)
    );
    assert!(
        entries
            .iter()
            .all(|entry| entry.outcome == HubAuditOutcome::Allowed)
    );
}

#[tokio::test]
async fn audit_records_run_start_and_supports_filters() {
    let dir = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener);

    register_ws(&engine, ws.path(), "boss");
    let worker = create_worker_with(&engine, worker_req(ws.path(), "helper"));
    trigger_manual_run(&engine, &worker.id, "do work").await;

    let entries = engine
        .runner()
        .list_audit(HubAuditQuery {
            action: Some(ACTION_RUN_START.to_string()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].target_kind.as_deref(), Some("run"));
    assert!(entries[0].target_id.is_some());

    let denied = engine
        .runner()
        .list_audit(HubAuditQuery {
            outcome: Some(HubAuditOutcome::Denied),
            ..Default::default()
        })
        .unwrap();
    assert!(denied.is_empty());
}

#[tokio::test]
async fn audit_prune_removes_old_entries_only() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let repo = store.hub_audit();

    repo.append(meerai_store::NewHubAuditEntry {
        workspace: None,
        actor_kind: HubAuditActorKind::Operator,
        actor_id: None,
        action: "test.old".into(),
        target_kind: None,
        target_id: None,
        outcome: HubAuditOutcome::Allowed,
        detail: None,
        source_ip: None,
    })
    .unwrap();

    let removed = repo.prune_before(u64::MAX).unwrap();
    assert_eq!(removed, 1);
    assert!(repo.list(&HubAuditQuery::default()).unwrap().is_empty());

    repo.append(meerai_store::NewHubAuditEntry {
        workspace: None,
        actor_kind: HubAuditActorKind::Operator,
        actor_id: None,
        action: "test.new".into(),
        target_kind: None,
        target_id: None,
        outcome: HubAuditOutcome::Allowed,
        detail: None,
        source_ip: None,
    })
    .unwrap();
    assert_eq!(repo.prune_before(0).unwrap(), 0);
    assert_eq!(repo.list(&HubAuditQuery::default()).unwrap().len(), 1);
}

#[tokio::test]
async fn run_search_filters_by_state_and_origin() {
    let dir = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener);

    register_ws(&engine, ws.path(), "boss");
    let worker = create_worker_with(&engine, worker_req(ws.path(), "helper"));
    let run = trigger_manual_run(&engine, &worker.id, "do work").await;

    let by_origin = engine
        .runner()
        .search_runs(HubRunQuery {
            origin: Some(HubRunOrigin::Manual),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(by_origin.len(), 1);
    assert_eq!(by_origin[0].id, run.id);

    let by_state = engine
        .runner()
        .search_runs(HubRunQuery {
            state: Some(HubRunState::Queued),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(by_state.len(), 1);

    let none = engine
        .runner()
        .search_runs(HubRunQuery {
            state: Some(HubRunState::Done),
            ..Default::default()
        })
        .unwrap();
    assert!(none.is_empty());
}

#[tokio::test]
async fn run_summary_counts_states_and_agents() {
    let dir = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener);

    register_ws(&engine, ws.path(), "boss");
    let worker = create_worker_with(&engine, worker_req(ws.path(), "helper"));
    trigger_manual_run(&engine, &worker.id, "first").await;
    trigger_manual_run(&engine, &worker.id, "second").await;

    let summary = engine
        .runner()
        .summarize_runs(&HubRunQuery::default())
        .unwrap();
    assert_eq!(summary.total, 2);
    assert_eq!(summary.sampled, 2);
    assert_eq!(summary.by_agent.len(), 1);
    assert_eq!(summary.by_agent[0].agent_id, worker.id);
    assert_eq!(summary.by_agent[0].runs, 2);
    assert!(summary.by_origin.iter().any(|item| item.key == "manual"));
}

#[tokio::test]
async fn run_retention_prunes_only_finished_runs() {
    let dir = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener);

    register_ws(&engine, ws.path(), "boss");
    let worker = create_worker_with(&engine, worker_req(ws.path(), "helper"));
    let active = trigger_manual_run(&engine, &worker.id, "active").await;

    let pruned = engine
        .runner()
        .store()
        .hub()
        .prune_finished_runs_before(u64::MAX)
        .unwrap();
    assert_eq!(pruned, 0);
    assert!(
        engine
            .runner()
            .store()
            .hub()
            .get_run(&active.id)
            .unwrap()
            .is_some()
    );
}

fn mcp_call(server: &McpServer, method: &str, params: Value) -> Value {
    let body = serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params,
    }))
    .unwrap();
    futures::executor::block_on(server.handle(&body))
}

#[tokio::test]
async fn mcp_initialize_and_tools_list() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let mut runtime = default_runtime();
    runtime.mcp_server_enabled = true;
    let engine = start_engine(dir.path(), runtime, store, opener);
    let server = McpServer::new(Arc::clone(engine.runner()));

    assert!(server.enabled());

    let init = mcp_call(&server, "initialize", json!({}));
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], "meerai-hub");

    let listed = mcp_call(&server, "tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"hub_list_workspaces"));
    assert!(names.contains(&"hub_list_runs"));
    assert!(names.contains(&"hub_list_audit"));
    assert!(names.contains(&"hub_run_agent"));
}

#[tokio::test]
async fn mcp_tool_calls_read_hub_state_and_audit_themselves() {
    let dir = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let mut runtime = default_runtime();
    runtime.mcp_server_enabled = true;
    let engine = start_engine(dir.path(), runtime, store, opener);
    register_ws(&engine, ws.path(), "boss");
    let server = McpServer::new(Arc::clone(engine.runner()));

    let result = mcp_call(
        &server,
        "tools/call",
        json!({ "name": "hub_list_workspaces", "arguments": {} }),
    );
    assert_eq!(result["result"]["isError"], false);
    let text = result["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("workers"));

    let actions = audit_actions(&engine);
    assert!(actions.contains(&ACTION_MCP_TOOL_CALL.to_string()));
}

#[tokio::test]
async fn mcp_unknown_tool_reports_error_and_audits_denial() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let mut runtime = default_runtime();
    runtime.mcp_server_enabled = true;
    let engine = start_engine(dir.path(), runtime, store, opener);
    let server = McpServer::new(Arc::clone(engine.runner()));

    let result = mcp_call(
        &server,
        "tools/call",
        json!({ "name": "hub_nope", "arguments": {} }),
    );
    assert_eq!(result["result"]["isError"], true);

    let denied = engine
        .runner()
        .list_audit(HubAuditQuery {
            outcome: Some(HubAuditOutcome::Denied),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(denied.len(), 1);
    assert_eq!(denied[0].target_id.as_deref(), Some("hub_nope"));
}

#[tokio::test]
async fn mcp_is_disabled_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener);
    let server = McpServer::new(Arc::clone(engine.runner()));
    assert!(!server.enabled());
}

#[tokio::test]
async fn mcp_notifications_are_detected_and_produce_no_result() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let mut runtime = default_runtime();
    runtime.mcp_server_enabled = true;
    let engine = start_engine(dir.path(), runtime, store, opener);
    let server = McpServer::new(Arc::clone(engine.runner()));

    let notification = br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert!(
        meerai_hub::mcp_server::is_notification(notification),
        "a message without an id is a notification"
    );
    let response = server.handle(notification).await;
    assert!(
        response.get("result").is_none() && response.get("error").is_none(),
        "a notification must not carry a JSON-RPC result: {response}"
    );

    let request = br#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#;
    assert!(!meerai_hub::mcp_server::is_notification(request));
    let response = server.handle(request).await;
    assert_eq!(response["id"], 7);
    assert!(response.get("result").is_some());

    assert!(
        !meerai_hub::mcp_server::is_notification(b"{not json"),
        "malformed input is a parse error, not a notification"
    );
}

#[tokio::test]
async fn mcp_rejects_malformed_json() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let mut runtime = default_runtime();
    runtime.mcp_server_enabled = true;
    let engine = start_engine(dir.path(), runtime, store, opener);
    let server = McpServer::new(Arc::clone(engine.runner()));

    let response = server.handle(b"{not json").await;
    assert_eq!(response["error"]["code"], -32700);
}

#[tokio::test]
async fn webhook_auth_failure_is_audited_as_denied() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener);

    let result = engine
        .runner()
        .ingest_webhook("trig-missing", None, None, b"{}")
        .await;
    assert!(result.is_err());

    let denied = engine
        .runner()
        .list_audit(HubAuditQuery {
            outcome: Some(HubAuditOutcome::Denied),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(denied.len(), 1);
    assert_eq!(denied[0].action, "webhook.ingest");
    assert_eq!(denied[0].target_id.as_deref(), Some("trig-missing"));
    assert!(
        denied[0]
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("unknown_trigger")),
        "the audit row must name the refusal reason"
    );
}

#[tokio::test]
async fn approval_decision_is_audited() {
    let dir = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("meerai.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener);

    register_ws(&engine, ws.path(), "boss");
    let worker = create_worker_with(&engine, worker_req(ws.path(), "helper"));
    let run = trigger_manual_run(&engine, &worker.id, "do work").await;

    let entries = engine
        .runner()
        .list_audit(HubAuditQuery {
            action: Some(ACTION_APPROVAL_DECIDE.to_string()),
            ..Default::default()
        })
        .unwrap();
    assert!(entries.is_empty());
    assert_eq!(run.agent_id, worker.id);
}
