use std::sync::Arc;

use meerai_core::Toolset;
use meerai_hub::connector::{
    ConnectorConfigSpec, ConnectorInboundSpec, ConnectorManifest, ConnectorNotifyKind,
    ConnectorOutboundSpec, ConnectorProtocol, ConnectorSecretSpec, ConnectorTransport,
    ConnectorUiSpec,
};
use meerai_hub::{
    DeleteWorkspaceConnectorRequest, HubManagerToolset, SaveWorkspaceConnectorRequest,
    TrustWorkspaceConnectorRequest,
};
use meerai_store::{HubAuditActorKind, HubAuditQuery, Store};
use tempfile::TempDir;

use super::common::{FakeOpener, default_runtime, register_ws, start_engine, tool_json};

fn setup() -> (
    TempDir,
    std::path::PathBuf,
    meerai_hub::HubEngine,
    meerai_store::HubAgent,
    Arc<FakeOpener>,
    Store,
) {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-connectors");
    std::fs::create_dir_all(&ws).unwrap();
    let ws = ws.canonicalize().unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        &dir.path().join("data"),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );
    let orch = register_ws(&engine, &ws, "orchestrator")
        .orchestrator
        .expect("orchestrator created");
    (dir, ws, engine, orch, opener, store)
}

#[tokio::test]
async fn orchestrator_reads_schema_and_creates_custom_connector_without_template() {
    let (_dir, ws, engine, orch, _opener, store) = setup();
    let runner = engine.runner();
    let toolset = HubManagerToolset::new(Arc::clone(runner), orch.id.clone());

    let schema_out = toolset.invoke("hub-connector_schema", "{}").await.unwrap();
    let schema_json: serde_json::Value = tool_json(schema_out);
    assert!(schema_json.get("manifest_schema").is_some());
    assert!(schema_json.get("hub_v1").is_some());
    assert!(schema_json.get("http_placeholders").is_some());

    let manifest = serde_json::json!({
        "id": "discord-bridge",
        "title": "Discord Bridge",
        "description": "Generic channel connector for Discord",
        "transport": "poll",
        "protocol": "hub_v1",
        "base_url": "http://127.0.0.1:9999",
        "secrets": [
            {"key": "DISCORD_BOT_TOKEN", "description": "Bot token", "is_secret": true}
        ],
        "config": [
            {"key": "allowed_senders", "label": "Allowed senders", "default": "user-1"}
        ],
        "inbound": {
            "sender_policy": "allowlist",
            "allowed_senders_config": "allowed_senders"
        },
        "outbound": {
            "notify": ["approval", "reply"]
        }
    });
    let args = serde_json::json!({ "manifest": manifest }).to_string();
    let out = toolset.invoke("hub-connector_create", &args).await.unwrap();
    let list: serde_json::Value = tool_json(out);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert!(ws.join(".meerai/connectors/discord-bridge.yml").is_file());

    let connectors = runner.workspace_connectors(&ws.to_string_lossy());
    assert_eq!(connectors.len(), 1);
    assert_eq!(connectors[0].id, "discord-bridge");
    assert_eq!(connectors[0].protocol, ConnectorProtocol::HubV1);
    assert_eq!(connectors[0].transport, ConnectorTransport::Poll);
    assert_eq!(
        connectors[0].trust_state,
        meerai_hub::TrustState::NeedsTrust
    );

    let audit_entries = store
        .hub_audit()
        .list(&HubAuditQuery {
            workspace: Some(ws.to_string_lossy().to_string()),
            action: Some("connector.create".to_string()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(audit_entries.len(), 1);
    assert_eq!(audit_entries[0].actor_kind, HubAuditActorKind::Orchestrator);
    assert_eq!(audit_entries[0].actor_id.as_deref(), Some(orch.id.as_str()));
    engine.shutdown();
}

#[tokio::test]
async fn per_connector_trust_isolation_on_save_and_delete() {
    let (_dir, ws, engine, _orch, _opener, store) = setup();
    let runner = engine.runner();
    let ws_str = ws.to_string_lossy().to_string();

    let make_push = |id: &str, secret: &str| ConnectorManifest {
        id: id.to_string(),
        title: id.to_string(),
        description: String::new(),
        enabled: false,
        pack: None,
        transport: ConnectorTransport::Push,
        protocol: ConnectorProtocol::Http,
        base_url: Some("https://example.com".to_string()),
        server: None,
        auth: None,
        secrets: vec![ConnectorSecretSpec {
            key: secret.to_string(),
            description: "Token".to_string(),
            is_secret: true,
        }],
        config: vec![ConnectorConfigSpec {
            key: "channel".to_string(),
            label: "Channel".to_string(),
            default: "general".to_string(),
            description: String::new(),
            placeholder: String::new(),
        }],
        poll: None,
        inbound: ConnectorInboundSpec::default(),
        outbound: ConnectorOutboundSpec {
            notify: vec![ConnectorNotifyKind::FailedRun],
            path: Some("/send".to_string()),
            body: Some(r#"{"text":"{text}"}"#.to_string()),
            ..Default::default()
        },
        ui: ConnectorUiSpec::default(),
    };

    meerai_hub::connector::save_workspace_connector(&ws, &make_push("alpha", "ALPHA_TOK")).unwrap();
    meerai_hub::connector::save_workspace_connector(&ws, &make_push("beta", "BETA_TOK")).unwrap();
    meerai_hub::connector::save_workspace_connector(&ws, &make_push("gamma", "GAMMA_TOK")).unwrap();

    let catalog = runner
        .trust_workspace_connector(TrustWorkspaceConnectorRequest {
            workspace: ws_str.clone(),
            id: "alpha".to_string(),
        })
        .await
        .unwrap();
    let state_of = |cat: &meerai_hub::WorkspaceCatalogDto, id: &str| {
        cat.connectors
            .iter()
            .find(|c| c.id == id)
            .unwrap()
            .trust_state
    };
    assert_eq!(state_of(&catalog, "alpha"), meerai_hub::TrustState::Trusted);
    assert_eq!(
        state_of(&catalog, "beta"),
        meerai_hub::TrustState::NeedsTrust
    );
    assert_eq!(
        state_of(&catalog, "gamma"),
        meerai_hub::TrustState::NeedsTrust
    );

    let after_save = runner
        .save_workspace_connector(SaveWorkspaceConnectorRequest {
            workspace: ws_str.clone(),
            id: "alpha".to_string(),
            enabled: Some(true),
            config: Some(
                [("channel".to_string(), "ops".to_string())]
                    .into_iter()
                    .collect(),
            ),
            secrets: Some(
                [("ALPHA_TOK".to_string(), "sec-alpha".to_string())]
                    .into_iter()
                    .collect(),
            ),
        })
        .await
        .unwrap();
    assert_eq!(
        state_of(&after_save, "alpha"),
        meerai_hub::TrustState::Trusted
    );
    assert_eq!(
        state_of(&after_save, "beta"),
        meerai_hub::TrustState::NeedsTrust
    );

    let env_requests = store.hub().list_env_requests(Some(&ws_str), None).unwrap();
    assert!(
        !env_requests
            .iter()
            .any(|r| r.key == "BETA_TOK" || r.key == "GAMMA_TOK"),
        "untrusted connectors must not create env requests: {env_requests:?}"
    );

    let after_del = runner
        .delete_workspace_connector(DeleteWorkspaceConnectorRequest {
            workspace: ws_str.clone(),
            id: "alpha".to_string(),
        })
        .await
        .unwrap();
    assert_eq!(
        state_of(&after_del, "beta"),
        meerai_hub::TrustState::NeedsTrust
    );
    assert_eq!(
        state_of(&after_del, "gamma"),
        meerai_hub::TrustState::NeedsTrust
    );
    engine.shutdown();
}
