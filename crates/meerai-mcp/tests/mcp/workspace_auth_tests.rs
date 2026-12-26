#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

use meerai_mcp::{
    HttpAuthProbe, MCP_PROTOCOL_VERSION, McpAuthConfig, McpRegistry, McpServerConfig, McpTransport,
    ServerStatus, build_hub_workspace_setup, build_setup, callback_input_is_bare_code,
    check_http_auth_requirement, delete_workspace_server, discover_oauth_metadata,
    extract_resource_metadata_url, load_workspace_only_config, mcp_vault_key,
    parse_oauth_callback_input, pkce_challenge, render_result, set_workspace_server_enabled,
    start_oauth_flow, start_oauth_flow_with_probe_scopes, upsert_workspace_server,
    validate_cimd_client_id_url, validate_oauth_callback, wait_for_oauth_callback_verified,
};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const META_MCP_URL: &str = "https://mcp.facebook.com/ads";
const META_AUTHORIZATION_URL: &str = "https://www.facebook.com/v27.0/dialog/oauth";
const META_TOKEN_URL: &str = "https://graph.facebook.com/v27.0/oauth/access_token";

fn meta_oauth_config(
    client_id: &str,
    redirect_uri: Option<&str>,
    scopes: &[&str],
) -> McpAuthConfig {
    McpAuthConfig::OAuth {
        client_id: Some(client_id.to_string()),
        redirect_uri: redirect_uri.map(str::to_string),
        scopes: scopes.iter().map(|scope| (*scope).to_string()).collect(),
        authorization_url: Some(META_AUTHORIZATION_URL.to_string()),
        token_url: Some(META_TOKEN_URL.to_string()),
    }
}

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
            token_url: None
        }
    );

    let err = start_oauth_flow(
        META_MCP_URL,
        &meta_oauth_config(
            "app-123",
            Some("http://localhost/oauth/callback"),
            &["ads_read"],
        ),
        None,
    )
    .await
    .err()
    .expect("missing port on loopback redirect_uri should fail");
    assert!(err.to_string().contains("explicit port"), "{err}");

    let pending_https = start_oauth_flow(
        META_MCP_URL,
        &meta_oauth_config(
            "app-123",
            Some("https://hub.example.com/oauth/callback"),
            &["ads_read"],
        ),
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
async fn configured_and_probe_scopes_merge_and_follow_the_provider_scope_dialect() {
    let meta_pending = start_oauth_flow_with_probe_scopes(
        META_MCP_URL,
        &meta_oauth_config(
            "meta-app-1",
            Some("https://hub.example.com/cb"),
            &["ads_management", "ads_read"],
        ),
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

#[tokio::test]
async fn http_auth_probe_uses_2026_07_28_discover_and_headers() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 8192];
        let n = socket.read(&mut buf).await.unwrap();
        let req = String::from_utf8_lossy(&buf[..n]).into_owned();
        let resp = format!(
            "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Bearer resource_metadata=\"http://127.0.0.1:{}/.well-known/oauth-protected-resource\", scope=\"mcp:tools\"\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}",
            addr.port()
        );
        socket.write_all(resp.as_bytes()).await.unwrap();
        let _ = socket.shutdown().await;
        req
    });

    let url = format!("http://127.0.0.1:{}/mcp", addr.port());
    let probe = check_http_auth_requirement(&url, &BTreeMap::new(), None).await;
    let raw_req = server_task.await.unwrap();
    let lower = raw_req.to_ascii_lowercase();
    assert!(
        lower.contains(&format!(
            "mcp-protocol-version: {}",
            MCP_PROTOCOL_VERSION.to_ascii_lowercase()
        )),
        "{raw_req}"
    );
    assert!(lower.contains("mcp-method: server/discover"), "{raw_req}");
    assert!(
        raw_req.contains(r#""method":"server/discover""#),
        "{raw_req}"
    );
    assert!(
        raw_req.contains("io.modelcontextprotocol/protocolVersion"),
        "{raw_req}"
    );
    assert!(!raw_req.contains(r#""method":"initialize""#), "{raw_req}");
    assert!(
        matches!(probe, HttpAuthProbe::NeedsAuth { .. }),
        "{probe:?}"
    );
}

#[tokio::test]
async fn oauth_callback_enforces_state_and_rfc9207_issuer() {
    let parsed = parse_oauth_callback_input(
        "http://127.0.0.1:50000/oauth/callback?code=c1&state=s1&iss=https%3A%2F%2Fauth.example.com",
    )
    .unwrap();
    assert_eq!(parsed.iss.as_deref(), Some("https://auth.example.com"));
    assert!(!callback_input_is_bare_code(
        "http://127.0.0.1:50000/oauth/callback?code=c1&state=s1"
    ));
    assert!(callback_input_is_bare_code("bare-code"));

    assert!(
        validate_oauth_callback(&parsed, "s1", Some("https://auth.example.com"), true, true)
            .is_ok()
    );
    assert!(
        validate_oauth_callback(&parsed, "s1", Some("https://other.example.com"), true, true)
            .is_err()
    );
    let no_state =
        parse_oauth_callback_input("?code=c1&iss=https%3A%2F%2Fauth.example.com").unwrap();
    assert!(
        validate_oauth_callback(
            &no_state,
            "s1",
            Some("https://auth.example.com"),
            true,
            true
        )
        .is_err()
    );
    let no_iss = parse_oauth_callback_input("?code=c1&state=s1").unwrap();
    assert!(
        validate_oauth_callback(&no_iss, "s1", Some("https://auth.example.com"), true, true)
            .is_err()
    );
    assert!(
        validate_oauth_callback(&no_iss, "s1", Some("https://auth.example.com"), true, false)
            .is_ok()
    );

    let pending = start_oauth_flow(
        META_MCP_URL,
        &meta_oauth_config("app-1", Some("http://127.0.0.1:0/cb"), &["ads_read"]),
        None,
    )
    .await
    .unwrap();
    let listener = pending.listener.unwrap();
    let callback_uri = pending.redirect_uri.clone();
    let state = pending.state.clone();

    let wait_task = tokio::spawn(async move {
        wait_for_oauth_callback_verified(&listener, &state, Some("https://auth.example.com"), true)
            .await
    });

    let client = reqwest::Client::new();
    let missing_state_resp = client
        .get(format!(
            "{callback_uri}?code=abc&iss=https%3A%2F%2Fauth.example.com"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(
        missing_state_resp.status(),
        reqwest::StatusCode::BAD_REQUEST
    );
    let err = wait_task.await.unwrap().unwrap_err();
    assert!(err.to_string().contains("missing required state"), "{err}");

    let pending2 = start_oauth_flow(
        META_MCP_URL,
        &meta_oauth_config("app-1", Some("http://127.0.0.1:0/cb"), &["ads_read"]),
        None,
    )
    .await
    .unwrap();
    let listener2 = pending2.listener.unwrap();
    let callback_uri2 = pending2.redirect_uri.clone();
    let state2 = pending2.state.clone();
    let wait_task2 = tokio::spawn(async move {
        wait_for_oauth_callback_verified(
            &listener2,
            &state2,
            Some("https://auth.example.com"),
            true,
        )
        .await
    });
    let ok_resp = client
        .get(format!(
            "{callback_uri2}?code=abc&state={}&iss=https%3A%2F%2Fauth.example.com",
            pending2.state
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(ok_resp.status(), reqwest::StatusCode::OK);
    let got = wait_task2.await.unwrap().unwrap();
    assert_eq!(got.code, "abc");
    assert_eq!(got.iss.as_deref(), Some("https://auth.example.com"));
}

#[tokio::test]
async fn oauth_metadata_parses_issuer_and_cimd_and_validates_cimd_urls() {
    assert!(validate_cimd_client_id_url("https://app.example.com/oauth/client.json").is_ok());
    assert!(validate_cimd_client_id_url("http://app.example.com/oauth/client.json").is_err());
    assert!(validate_cimd_client_id_url("https://app.example.com/").is_err());
    assert!(validate_cimd_client_id_url("https://app.example.com/client.json#frag").is_err());
    assert!(validate_cimd_client_id_url("https://user:pass@app.example.com/client.json").is_err());

    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://127.0.0.1:{}", addr.port());
    let base_clone = base.clone();
    let mock = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let b = base_clone.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or_default();
                let (status, body) = match path {
                    "/.well-known/oauth-authorization-server" => (
                        "200 OK",
                        format!(
                            r#"{{"issuer":"https://auth.example.com","authorization_endpoint":"{b}/authorize","token_endpoint":"{b}/token","authorization_response_iss_parameter_supported":true,"client_id_metadata_document_supported":true}}"#
                        ),
                    ),
                    _ => ("404 Not Found", "{}".to_string()),
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });

    let meta = discover_oauth_metadata(&format!("{base}/mcp"), None, &McpAuthConfig::None)
        .await
        .unwrap();
    assert_eq!(meta.issuer.as_deref(), Some("https://auth.example.com"));
    assert!(meta.authorization_response_iss_parameter_supported);
    assert!(meta.client_id_metadata_document_supported);

    let err = start_oauth_flow(&format!("{base}/mcp"), &McpAuthConfig::None, None)
        .await
        .err()
        .unwrap();
    assert!(err.to_string().contains("CIMD"), "{err}");

    mock.abort();
}

#[test]
fn render_result_formats_audio_and_setup_reports_deprecated_sse() {
    let result = rmcp::model::CallToolResult::success(vec![rmcp::model::ContentBlock::Audio(
        rmcp::model::AudioContent::new("AAAA", "audio/wav"),
    )]);
    let obs = render_result(result);
    assert_eq!(obs.stdout, "[audio: audio/wav]");

    let user_dir = TempDir::new().unwrap();
    let project_dir = TempDir::new().unwrap();
    fs::write(
        user_dir.path().join(".mcp.json"),
        r#"{"mcpServers":{"old":{"type":"sse","url":"https://example.com/sse"}}}"#,
    )
    .unwrap();
    let setup = build_setup(Some(user_dir.path()), project_dir.path(), None);
    let detail = setup.servers[0].detail.as_deref().unwrap_or_default();
    assert!(detail.contains("deprecated"), "{detail}");
    assert!(detail.contains("Streamable HTTP"), "{detail}");
}
