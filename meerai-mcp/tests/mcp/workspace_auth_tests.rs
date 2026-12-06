use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

use meerai_mcp::{
    HttpAuthProbe, McpAuthConfig, McpRegistry, McpServerConfig, McpTransport, ServerStatus,
    build_hub_workspace_setup, check_http_auth_requirement, delete_workspace_server,
    exchange_oauth_code_with_resource, extract_resource_metadata_url, extract_www_auth_param,
    load_workspace_only_config, mcp_vault_key, parse_oauth_callback_input, pkce_challenge,
    refresh_oauth_token_with_resource, set_workspace_server_enabled, start_oauth_flow,
    upsert_workspace_server,
};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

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

async fn spawn_mock_oauth_server() -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let origin = format!("http://127.0.0.1:{}", addr.port());
    let origin_clone = origin.clone();

    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let base = origin_clone.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or_default();
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or_default();
                let path = parts.next().unwrap_or_default();
                let body_part = req.split("\r\n\r\n").nth(1).unwrap_or_default();

                let (status, extra_headers, body) = match (method, path) {
                    ("POST", "/mcp") => {
                        let has_token = req.contains("Bearer access-token-1")
                            || req.contains("Bearer access-token-2");
                        if has_token {
                            (
                                "200 OK",
                                String::new(),
                                r#"{"jsonrpc":"2.0","id":1,"result":{}}"#.to_string(),
                            )
                        } else {
                            (
                                "401 Unauthorized",
                                format!(
                                    "WWW-Authenticate: Bearer resource_metadata=\"{base}/.well-known/oauth-protected-resource\", scope=\"mcp:tools\"\r\n"
                                ),
                                r#"{"error":"unauthorized"}"#.to_string(),
                            )
                        }
                    }
                    ("GET", "/.well-known/oauth-protected-resource") => (
                        "200 OK",
                        String::new(),
                        format!(
                            r#"{{"resource":"{base}/mcp","authorization_servers":["{base}/auth"],"scopes_supported":["mcp:read"]}}"#
                        ),
                    ),
                    ("GET", "/.well-known/oauth-authorization-server/auth") => (
                        "200 OK",
                        String::new(),
                        format!(
                            r#"{{"authorization_endpoint":"{base}/auth/authorize","token_endpoint":"{base}/auth/token","registration_endpoint":"{base}/auth/register","scopes_supported":["mcp:read","mcp:tools"]}}"#
                        ),
                    ),
                    ("POST", "/auth/register") => (
                        "201 Created",
                        String::new(),
                        r#"{"client_id":"dyn-client-123"}"#.to_string(),
                    ),
                    ("POST", "/auth/token") => {
                        if body_part.contains("grant_type=authorization_code")
                            && body_part.contains("resource=")
                        {
                            (
                                "200 OK",
                                String::new(),
                                r#"{"access_token":"access-token-1","refresh_token":"refresh-1","expires_in":3600,"scope":"mcp:tools"}"#.to_string(),
                            )
                        } else if body_part.contains("grant_type=refresh_token")
                            && body_part.contains("resource=")
                        {
                            (
                                "200 OK",
                                String::new(),
                                r#"{"access_token":"access-token-2","refresh_token":"refresh-2","expires_in":3600}"#.to_string(),
                            )
                        } else {
                            (
                                "400 Bad Request",
                                String::new(),
                                r#"{"error":"missing_resource"}"#.to_string(),
                            )
                        }
                    }
                    _ => ("404 Not Found", String::new(), "{}".to_string()),
                };

                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });

    (origin, handle)
}

#[tokio::test]
async fn generic_http_mcp_oauth_discovers_protected_resource_dcr_and_exchanges_tokens() {
    assert_eq!(
        extract_www_auth_param(
            r#"Bearer resource_metadata="/.well-known/oauth-protected-resource", scope="mcp:tools""#,
            "scope",
        )
        .as_deref(),
        Some("mcp:tools")
    );

    let (origin, handle) = spawn_mock_oauth_server().await;
    let mcp_url = format!("{origin}/mcp");

    let probe = check_http_auth_requirement(&mcp_url, &BTreeMap::new(), None).await;
    let HttpAuthProbe::NeedsAuth {
        resource_metadata_url,
        scope,
        ..
    } = probe
    else {
        panic!("expected NeedsAuth probe, got {probe:?}");
    };
    assert_eq!(
        resource_metadata_url.as_deref(),
        Some(format!("{origin}/.well-known/oauth-protected-resource").as_str())
    );
    assert_eq!(scope.as_deref(), Some("mcp:tools"));

    let pending = start_oauth_flow(
        &mcp_url,
        &McpAuthConfig::None,
        resource_metadata_url.as_deref(),
    )
    .await
    .unwrap();
    assert_eq!(pending.client_id, "dyn-client-123");
    assert_eq!(pending.resource, mcp_url);
    assert!(
        pending
            .authorize_url
            .contains(&format!("{origin}/auth/authorize"))
    );
    assert!(pending.authorize_url.contains("code_challenge_method=S256"));
    assert!(pending.authorize_url.contains("resource="));

    let tokens = exchange_oauth_code_with_resource(
        &pending.token_endpoint,
        &pending.client_id,
        "auth-code-xyz",
        &pending.code_verifier,
        &pending.redirect_uri,
        &pending.scopes,
        Some(&pending.resource),
    )
    .await
    .unwrap();
    assert_eq!(tokens.access_token, "access-token-1");
    assert_eq!(tokens.refresh_token.as_deref(), Some("refresh-1"));

    let refreshed = refresh_oauth_token_with_resource(
        &pending.token_endpoint,
        &pending.client_id,
        tokens.refresh_token.as_deref().unwrap(),
        &tokens.scopes,
        Some(&pending.resource),
    )
    .await
    .unwrap();
    assert_eq!(refreshed.access_token, "access-token-2");

    handle.abort();
}
