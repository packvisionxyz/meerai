use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use meerai_mcp::client::{connect_with_auth, default_resolver};
use meerai_mcp::config::{McpAuthConfig, McpServerConfig, McpTransport};
use meerai_mcp::error::McpError;
use meerai_mcp::toolset::ToolCaller;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_http_mcp<F>(handler: F) -> (String, tokio::task::JoinHandle<()>)
where
    F: Fn(String, BTreeMap<String, String>, Value) -> (u16, String, String, Option<String>)
        + Send
        + Sync
        + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handler = Arc::new(handler);
    let task = tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let handler = handler.clone();
            tokio::spawn(async move {
                let Some((method, headers, body)) = read_http_request(&mut socket).await else {
                    return;
                };
                if method == "DELETE" {
                    let resp = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }
                let rpc: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                let (status, content_type, resp_body, session_id) = handler(method, headers, rpc);
                let session_header = session_id
                    .map(|sid| format!("Mcp-Session-Id: {sid}\r\n"))
                    .unwrap_or_default();
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: {content_type}\r\n{session_header}Content-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            });
        }
    });
    (format!("http://{addr}/mcp"), task)
}

async fn read_http_request(
    socket: &mut tokio::net::TcpStream,
) -> Option<(String, BTreeMap<String, String>, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = socket.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next()?;
    let method = request_line.split_whitespace().next()?.to_string();
    let mut headers = BTreeMap::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if key == "content-length" {
                content_length = val.parse().unwrap_or(0);
            }
            headers.insert(key, val);
        }
    }
    let body_start = header_end + 4;
    while buf.len() < body_start + content_length {
        let n = socket.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    Some((method, headers, buf[body_start..].to_vec()))
}

fn http_server(name: &str, url: String) -> McpServerConfig {
    McpServerConfig {
        name: name.to_string(),
        enabled: true,
        read_only: false,
        timeout_ms: 5_000,
        tools: None,
        transport: McpTransport::Http {
            url,
            headers: BTreeMap::new(),
        },
        auth: McpAuthConfig::None,
    }
}

#[tokio::test]
async fn http_modern_sse_legacy_fallback_and_auth_required() {
    let (modern_url, modern_task) = spawn_http_mcp(|_, headers, rpc| {
        let id = rpc.get("id").cloned().unwrap_or(Value::Null);
        match rpc.get("method").and_then(Value::as_str) {
            Some("server/discover") => {
                assert_eq!(
                    headers.get("mcp-protocol-version").map(String::as_str),
                    Some("2026-07-28")
                );
                assert_eq!(
                    headers.get("mcp-method").map(String::as_str),
                    Some("server/discover")
                );
                (
                    200,
                    "application/json".to_string(),
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {"supportedVersions": ["2026-07-28"]}
                    })
                    .to_string(),
                    None,
                )
            }
            Some("tools/list") => (
                200,
                "application/json".to_string(),
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "tools": [{"name": "greet", "description": "say hi", "inputSchema": {"type": "object"}}]
                    }
                })
                .to_string(),
                None,
            ),
            Some("tools/call") => {
                assert_eq!(headers.get("mcp-name").map(String::as_str), Some("greet"));
                let body = format!(
                    "event: message\ndata: {}\n\n",
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {"content": [{"type": "text", "text": "hi from sse"}]}
                    })
                );
                (200, "text/event-stream".to_string(), body, None)
            }
            other => panic!("unexpected modern method: {other:?}"),
        }
    })
    .await;

    let conn = connect_with_auth(
        &http_server("modern", modern_url),
        default_resolver(),
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(conn.tools().len(), 1);
    let obs = conn.call(&conn.tools()[0], "{}").await.unwrap();
    assert_eq!(obs.status, meerai_core::ObservationStatus::Success);
    assert_eq!(obs.stdout, "hi from sse");
    conn.shutdown().await.unwrap();
    modern_task.abort();

    let saw_initialized = Arc::new(AtomicBool::new(false));
    let saw_initialized_srv = saw_initialized.clone();
    let (legacy_url, legacy_task) = spawn_http_mcp(move |_, headers, rpc| {
        let id = rpc.get("id").cloned().unwrap_or(Value::Null);
        match rpc.get("method").and_then(Value::as_str) {
            Some("server/discover") => (
                400,
                "application/json".to_string(),
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {"code": -32022, "message": "unsupported protocol version"}
                })
                .to_string(),
                None,
            ),
            Some("initialize") => {
                assert!(!headers.contains_key("mcp-protocol-version"));
                (
                    200,
                    "application/json".to_string(),
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {"protocolVersion": "2025-11-25", "capabilities": {}}
                    })
                    .to_string(),
                    Some("sess-123".to_string()),
                )
            }
            Some("notifications/initialized") => {
                assert_eq!(
                    headers.get("mcp-session-id").map(String::as_str),
                    Some("sess-123")
                );
                saw_initialized_srv.store(true, Ordering::SeqCst);
                (202, "application/json".to_string(), String::new(), None)
            }
            Some("tools/list") => {
                assert_eq!(
                    headers.get("mcp-session-id").map(String::as_str),
                    Some("sess-123")
                );
                let cursor = rpc
                    .get("params")
                    .and_then(|p| p.get("cursor"))
                    .and_then(Value::as_str);
                let result = if cursor.is_none() {
                    json!({
                        "tools": [{"name": "a", "inputSchema": {"type": "object"}}],
                        "nextCursor": "page-2"
                    })
                } else {
                    json!({
                        "tools": [{"name": "b", "inputSchema": {"type": "object"}}]
                    })
                };
                (
                    200,
                    "application/json".to_string(),
                    json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string(),
                    None,
                )
            }
            other => panic!("unexpected legacy method: {other:?}"),
        }
    })
    .await;

    let legacy_conn = connect_with_auth(
        &http_server("legacy", legacy_url),
        default_resolver(),
        None,
        None,
    )
    .await
    .unwrap();
    assert!(saw_initialized.load(Ordering::SeqCst));
    let names: Vec<&str> = legacy_conn
        .tools()
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(names, vec!["a", "b"]);
    legacy_conn.shutdown().await.unwrap();
    legacy_task.abort();

    let (auth_url, auth_task) = spawn_http_mcp(|_, _, _| {
        (
            401,
            "text/plain".to_string(),
            "unauthorized".to_string(),
            None,
        )
    })
    .await;
    let err = connect_with_auth(
        &http_server("auth", auth_url),
        default_resolver(),
        None,
        None,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, McpError::AuthRequired(_)), "got {err:?}");
    auth_task.abort();
}

#[test]
fn detects_http_unauthorized_without_matching_forbidden() {
    assert!(meerai_mcp::is_http_unauthorized("HTTP 401 Unauthorized"));
    assert!(meerai_mcp::is_http_unauthorized("invalid_token: expired"));
    assert!(meerai_mcp::is_http_unauthorized("invalid_grant"));
    assert!(!meerai_mcp::is_http_unauthorized("HTTP 403 Forbidden"));
}
