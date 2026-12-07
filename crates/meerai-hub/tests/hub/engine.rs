use std::sync::Arc;

use meerai_hub::{HubEngine, HubRuntimeConfig};
use meerai_store::Store;
use tempfile::TempDir;

use super::common::{FakeOpener, start_engine};

fn engine(dir: &TempDir) -> HubEngine {
    let store = Store::open(dir.path().join("store.db")).expect("store");
    let opener = Arc::new(FakeOpener::new(store.clone()));
    start_engine(dir.path(), HubRuntimeConfig::default(), store, opener)
}

#[tokio::test]
async fn engine_builds_and_exposes_runtime_without_http_server() {
    let dir = TempDir::new().expect("tempdir");
    let engine = engine(&dir);

    let body = serde_json::to_string(engine.runner().runtime()).expect("json");
    assert!(
        body.contains("report_max_chars"),
        "engine exposes runtime config: {body}"
    );

    let hub = engine.runner().store().hub();
    assert!(
        hub.list_workspaces().expect("workspaces").is_empty(),
        "a fresh engine starts with no workspaces"
    );

    assert!(engine.shutdown(), "engine shutdown signals its stop watch");
}

#[tokio::test]
async fn engine_subscribes_to_events_and_exposes_opener_and_registry() {
    let dir = TempDir::new().expect("tempdir");
    let engine = engine(&dir);
    let mut rx = engine.subscribe_events();

    let ws = dir.path().join("biz");
    std::fs::create_dir_all(&ws).expect("mkdir");
    let overview = engine
        .runner()
        .register_workspace(meerai_hub::RegisterWorkspaceRequest {
            path: ws.to_string_lossy().to_string(),
            orchestrator_name: Some("biz-orch".to_string()),
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .expect("register");
    assert!(overview.orchestrator.is_some());

    let ev = rx.try_recv().expect("event");
    assert!(matches!(
        ev,
        meerai_hub::HubSseEvent::AgentUpdated { .. }
            | meerai_hub::HubSseEvent::WorkspaceUpdated { .. }
    ));
    assert!(engine.shutdown());
}
