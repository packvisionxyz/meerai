use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

use meerai_mcp::{
    McpAuthConfig, McpRegistry, McpServerConfig, McpTransport, ServerStatus,
    build_hub_workspace_setup, delete_workspace_server, extract_resource_metadata_url,
    load_workspace_only_config, mcp_vault_key, parse_oauth_callback_input, pkce_challenge,
    set_workspace_server_enabled, upsert_workspace_server,
};
use tempfile::TempDir;

#[test]
fn workspace_mcp_crud_stores_in_meerai_dir_and_ignores_external_and_user_dirs() {
    let root = TempDir::new().unwrap();
    let ws = root.path().join("workspace");
    let external = root.path().join("external");
    fs::create_dir_all(&ws).unwrap();
    fs::create_dir_all(&external).unwrap();

    fs::write(
        external.join(".mcp.json"),
        r#"{"mcpServers":{"ext_only":{"command":"echo"}}}"#,
    )
    .unwrap();
    fs::write(
        ws.join(".mcp.json"),
        r#"{"mcpServers":{"legacy":{"command":"echo","args":["hi"]}}}"#,
    )
    .unwrap();

    let server = McpServerConfig {
        name: "github".to_string(),
        transport: McpTransport::Http {
            url: "https://api.example.com/mcp".to_string(),
            headers: BTreeMap::new(),
        },
        enabled: true,
        read_only: false,
        timeout_ms: 30_000,
        tools: None,
        auth: McpAuthConfig::OAuth {
            client_id: None,
            scopes: vec!["repo".to_string()],
            authorization_url: None,
            token_url: None,
        },
    };
    upsert_workspace_server(&ws, &server).unwrap();

    let (cfg, hash, warnings, sources) = load_workspace_only_config(&ws);
    assert!(hash.is_some());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(cfg.server("ext_only").is_none());
    assert_eq!(sources.get("github").copied(), Some(".meerai/mcp.json"));
    assert_eq!(sources.get("legacy").copied(), Some(".mcp.json"));

    let untrusted = build_hub_workspace_setup(&ws, None);
    assert!(untrusted.project_untrusted);
    assert!(untrusted.configs.is_empty());
    assert!(
        untrusted
            .servers
            .iter()
            .all(|s| s.status == ServerStatus::Untrusted)
    );

    let setup = build_hub_workspace_setup(&ws, hash.as_deref());
    assert!(!setup.project_untrusted);
    assert_eq!(setup.configs.len(), 2);
    assert_eq!(setup.servers.len(), 2);

    set_workspace_server_enabled(&ws, "legacy", false).unwrap();
    let (cfg2, _, _, sources2) = load_workspace_only_config(&ws);
    assert!(!cfg2.server("legacy").unwrap().enabled);
    assert_eq!(sources2.get("legacy").copied(), Some(".meerai/mcp.json"));

    assert!(delete_workspace_server(&ws, "github").unwrap());
    let (cfg3, _, _, _) = load_workspace_only_config(&ws);
    assert!(cfg3.server("github").is_none());
}

#[test]
fn oauth_helpers_parse_callbacks_and_pkce_challenge() {
    assert_eq!(
        pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );

    let parsed = parse_oauth_callback_input(
        "http://127.0.0.1:50000/oauth/callback?code=abc_123&state=xyz_99",
    )
    .unwrap();
    assert_eq!(parsed.code, "abc_123");
    assert_eq!(parsed.state.as_deref(), Some("xyz_99"));

    let bare = parse_oauth_callback_input("raw-auth-code").unwrap();
    assert_eq!(bare.code, "raw-auth-code");
    assert_eq!(bare.state, None);

    let prm = extract_resource_metadata_url(
        r#"Bearer realm="mcp", resource_metadata="https://mcp.example.com/.well-known/oauth-protected-resource""#,
    );
    assert_eq!(
        prm.as_deref(),
        Some("https://mcp.example.com/.well-known/oauth-protected-resource")
    );
    assert_ne!(
        mcp_vault_key("/tmp/a", "github"),
        mcp_vault_key("/tmp/b", "github")
    );
}

#[tokio::test]
async fn registry_reports_needs_auth_when_bearer_or_oauth_missing() {
    let server = McpServerConfig {
        name: "linear".to_string(),
        transport: McpTransport::Http {
            url: "http://127.0.0.1:9/mcp".to_string(),
            headers: BTreeMap::new(),
        },
        enabled: true,
        read_only: false,
        timeout_ms: 2_000,
        tools: None,
        auth: McpAuthConfig::Bearer { header_name: None },
    };
    let registry = McpRegistry::new(vec![server], ".").with_auth_resolver(Arc::new(|_| None));
    let connected = registry.toolsets().await;
    assert!(connected.is_empty());

    let reports = registry.reports();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].status, ServerStatus::NeedsAuth);
}
