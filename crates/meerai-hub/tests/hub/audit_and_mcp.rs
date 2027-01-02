use std::sync::Arc;

use meerai_hub::audit::{
    ACTION_AGENT_CREATE, ACTION_AGENT_STATE, ACTION_RUN_START, ACTION_TRIGGER_CREATE,
    ACTION_WORKSPACE_REGISTER,
};
use meerai_store::{HubAuditActorKind, HubAuditOutcome, HubAuditQuery, Store};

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
async fn audit_records_lifecycle_and_run_events_with_filters() {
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

    engine
        .runner()
        .set_agent_state(&worker.id, meerai_store::HubAgentState::Active)
        .unwrap();
    trigger_manual_run(&engine, &worker.id, "do work").await;

    let run_entries = engine
        .runner()
        .list_audit(HubAuditQuery {
            action: Some(ACTION_RUN_START.to_string()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(run_entries.len(), 1);
    assert_eq!(run_entries[0].target_kind.as_deref(), Some("run"));
    assert!(run_entries[0].target_id.is_some());
    assert!(
        engine
            .runner()
            .list_audit(HubAuditQuery {
                outcome: Some(HubAuditOutcome::Denied),
                ..Default::default()
            })
            .unwrap()
            .is_empty()
    );
}
