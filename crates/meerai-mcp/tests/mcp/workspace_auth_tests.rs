use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

use meerai_mcp::{
    HttpAuthProbe, McpAuthConfig, McpRegistry, McpServerConfig, McpTransport, ServerStatus,
    build_hub_workspace_setup, check_http_auth_requirement, delete_workspace_server,
    exchange_oauth_code_with_resource, extract_resource_metadata_url, extract_www_auth_param,
    load_workspace_only_config, mcp_vault_key, parse_oauth_callback_input, pkce_challenge,
    refresh_oauth_token_with_resource, set_workspace_server_enabled, start_oauth_flow,
    start_oauth_flow_with_probe_scopes, upsert_workspace_server, wait_for_oauth_callback,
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
            redirect_uri: None,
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

#[tokio::test]
async fn oauth_config_serde_and_invalid_redirect_uri_validation() {
    let encoded_minimal = serde_json::to_string(&McpAuthConfig::OAuth {
        client_id: Some("app-123".to_string()),
        redirect_uri: None,
        scopes: Vec::new(),
        authorization_url: None,
        token_url: None,
    })
    .unwrap();
    assert!(!encoded_minimal.contains("redirect_uri"));

    let decoded_legacy: McpAuthConfig =
        serde_json::from_str(r#"{"type":"o_auth","data":{"client_id":"app-123"}}"#).unwrap();
    assert_eq!(
        decoded_legacy,
        McpAuthConfig::OAuth {
            client_id: Some("app-123".to_string()),
            redirect_uri: None,
            scopes: Vec::new(),
            authorization_url: None,
            token_url: None,
        }
    );

    let err = start_oauth_flow(
        "https://mcp.facebook.com/ads",
        &McpAuthConfig::OAuth {
            client_id: Some("app-123".to_string()),
            redirect_uri: Some("http://localhost/oauth/callback".to_string()),
            scopes: vec!["ads_read".to_string()],
            authorization_url: Some("https://www.facebook.com/v27.0/dialog/oauth".to_string()),
            token_url: Some("https://graph.facebook.com/v27.0/oauth/access_token".to_string()),
        },
        None,
    )
    .await
    .err()
    .expect("missing port on loopback redirect_uri should fail");
    assert!(err.to_string().contains("explicit port"), "{err}");

    let pending_https = start_oauth_flow(
        "https://mcp.facebook.com/ads",
        &McpAuthConfig::OAuth {
            client_id: Some("app-123".to_string()),
            redirect_uri: Some("https://hub.example.com/oauth/callback".to_string()),
            scopes: vec!["ads_read".to_string()],
            authorization_url: Some("https://www.facebook.com/v27.0/dialog/oauth".to_string()),
            token_url: Some("https://graph.facebook.com/v27.0/oauth/access_token".to_string()),
        },
        None,
    )
    .await
    .unwrap();
    assert!(pending_https.listener.is_none());
    assert_eq!(
        pending_https.redirect_uri,
        "https://hub.example.com/oauth/callback"
    );
    assert!(
        pending_https
            .authorize_url
            .contains("redirect_uri=https%3A%2F%2Fhub.example.com%2Foauth%2Fcallback")
    );
}

#[tokio::test]
async fn meta_style_oauth_sends_user_agent_and_supports_static_client_redirect_uri() {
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
                let has_user_agent = req
                    .lines()
                    .any(|line| line.to_ascii_lowercase().starts_with("user-agent: meerai/"));

                let (status, extra_headers, body) = match (method, path) {
                    ("POST", "/ads") => (
                        "401 Unauthorized",
                        format!(
                            "WWW-Authenticate: Bearer resource_metadata=\"{base}/.well-known/oauth-protected-resource/ads\", scope=\"ads_read ads_mcp_management\"\r\n"
                        ),
                        r#"{"title":"Authentication Required"}"#.to_string(),
                    ),
                    ("GET", "/.well-known/oauth-protected-resource/ads") => (
                        "200 OK",
                        String::new(),
                        format!(
                            r#"{{"resource":"{base}/ads","authorization_servers":["{base}/www/ads"],"scopes_supported":["ads_read","ads_mcp_management"]}}"#
                        ),
                    ),
                    ("GET", "/.well-known/oauth-authorization-server/www/ads") => {
                        if !has_user_agent {
                            (
                                "302 Found",
                                format!("Location: {base}/unsupportedbrowser\r\n"),
                                String::new(),
                            )
                        } else {
                            (
                                "200 OK",
                                String::new(),
                                format!(
                                    r#"{{"issuer":"{base}/www/ads","authorization_endpoint":"{base}/v27.0/dialog/oauth","token_endpoint":"{base}/v27.0/oauth/access_token","grant_types_supported":["authorization_code"],"scopes_supported":["ads_read","ads_mcp_management"],"registration_endpoint":"{base}/.well-known/register/ads"}}"#
                                ),
                            )
                        }
                    }
                    ("POST", "/.well-known/register/ads") => {
                        assert!(
                            !body_part.contains("refresh_token"),
                            "DCR should omit refresh_token when grant_types_supported excludes it: {body_part}"
                        );
                        (
                            "400 Bad Request",
                            String::new(),
                            r#"{"error":"invalid_client_metadata","error_description":"Dynamic registration is not available for this client."}"#.to_string(),
                        )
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

    let mcp_url = format!("{origin}/ads");
    let probe = check_http_auth_requirement(&mcp_url, &BTreeMap::new(), None).await;
    let HttpAuthProbe::NeedsAuth {
        resource_metadata_url,
        scope,
        ..
    } = probe
    else {
        panic!("expected NeedsAuth probe, got {probe:?}");
    };

    let dcr_err = start_oauth_flow_with_probe_scopes(
        &mcp_url,
        &McpAuthConfig::None,
        resource_metadata_url.as_deref(),
        scope.as_deref(),
    )
    .await
    .err()
    .expect("Meta DCR should surface registration error with client_id hint");
    assert!(
        dcr_err
            .to_string()
            .contains("Dynamic registration is not available")
            && dcr_err.to_string().contains("client_id"),
        "{dcr_err}"
    );

    let free_port_listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let callback_port = free_port_listener.local_addr().unwrap().port();
    drop(free_port_listener);
    let fixed_redirect = format!("http://127.0.0.1:{callback_port}/custom/cb");

    let pending = start_oauth_flow_with_probe_scopes(
        &mcp_url,
        &McpAuthConfig::OAuth {
            client_id: Some("meta-app-999".to_string()),
            redirect_uri: Some(fixed_redirect.clone()),
            scopes: Vec::new(),
            authorization_url: None,
            token_url: None,
        },
        resource_metadata_url.as_deref(),
        scope.as_deref(),
    )
    .await
    .unwrap();
    assert_eq!(pending.client_id, "meta-app-999");
    assert_eq!(pending.redirect_uri, fixed_redirect);
    assert!(pending.authorize_url.contains("client_id=meta-app-999"));
    assert!(pending.authorize_url.contains("%2Fcustom%2Fcb"));
    assert!(
        pending
            .authorize_url
            .contains("scope=ads_read%2Cads_mcp_management"),
        "Facebook Login dialog takes a comma-separated scope list: {}",
        pending.authorize_url
    );
    assert!(
        !pending.authorize_url.contains("resource="),
        "Facebook Login dialog rejects the RFC 8707 resource parameter: {}",
        pending.authorize_url
    );

    let cb_listener = pending.listener.expect("loopback redirect listener");
    let expected_state = pending.state.clone();
    let wait_task = tokio::spawn(async move {
        wait_for_oauth_callback(&cb_listener, &expected_state)
            .await
            .unwrap()
    });

    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", callback_port))
        .await
        .unwrap();
    let req = format!(
        "GET /custom/cb?code=meta-code-1&state={} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        pending.state
    );
    stream.write_all(req.as_bytes()).await.unwrap();
    let cb = wait_task.await.unwrap();
    assert_eq!(cb.code, "meta-code-1");

    handle.abort();
}

#[tokio::test]
async fn configured_and_probe_scopes_merge_and_follow_the_provider_scope_dialect() {
    let meta_pending = start_oauth_flow_with_probe_scopes(
        "https://mcp.facebook.com/ads",
        &McpAuthConfig::OAuth {
            client_id: Some("meta-app-1".to_string()),
            redirect_uri: Some("https://hub.example.com/cb".to_string()),
            scopes: vec!["ads_management".to_string(), "ads_read".to_string()],
            authorization_url: Some("https://www.facebook.com/v27.0/dialog/oauth".to_string()),
            token_url: Some("https://graph.facebook.com/v27.0/oauth/access_token".to_string()),
        },
        None,
        Some("ads_read ads_mcp_management"),
    )
    .await
    .unwrap();
    assert_eq!(
        meta_pending.scopes,
        vec![
            "ads_management".to_string(),
            "ads_read".to_string(),
            "ads_mcp_management".to_string()
        ]
    );
    assert!(
        meta_pending
            .authorize_url
            .contains("scope=ads_management%2Cads_read%2Cads_mcp_management"),
        "{}",
        meta_pending.authorize_url
    );
    assert!(
        !meta_pending.authorize_url.contains("resource="),
        "{}",
        meta_pending.authorize_url
    );

    let generic_pending = start_oauth_flow_with_probe_scopes(
        "https://mcp.example.com/mcp",
        &McpAuthConfig::OAuth {
            client_id: Some("app-1".to_string()),
            redirect_uri: Some("https://hub.example.com/cb".to_string()),
            scopes: vec!["ads_management".to_string(), "ads_read".to_string()],
            authorization_url: Some("https://auth.example.com/authorize".to_string()),
            token_url: Some("https://auth.example.com/token".to_string()),
        },
        None,
        Some("ads_read,ads_mcp_management"),
    )
    .await
    .unwrap();
    assert!(
        generic_pending
            .authorize_url
            .contains("scope=ads_management+ads_read+ads_mcp_management"),
        "{}",
        generic_pending.authorize_url
    );
    assert!(
        generic_pending.authorize_url.contains("resource="),
        "{}",
        generic_pending.authorize_url
    );
}
