use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use http::header::{AUTHORIZATION, CONTENT_TYPE};
use http::{HeaderValue, Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::config::SecretToken;
use crate::error::{AutonomyError, Result};
use crate::state::{AutonomyPhase, BootOutcome, DailySpend, StagedRelease, VerifyJobState};

const MAX_RPC_BODY_BYTES: usize = 256 * 1024;
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] =
    &["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartVerifyResponse {
    pub accepted: bool,
    pub job_id: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UpgradeStatusResponse {
    pub phase: AutonomyPhase,
    pub active_sha: Option<String>,
    pub previous_sha: Option<String>,
    pub staged: Option<StagedRelease>,
    pub verify_job: VerifyJobState,
    pub consecutive_rollbacks: u32,
    pub circuit_breaker_reason: Option<String>,
    pub last_boot: BootOutcome,
    pub daily_spend: Option<DailySpend>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestRestartResponse {
    pub scheduled: bool,
    pub staged_sha: String,
    pub message: String,
}

#[async_trait]
pub trait AutonomyControl: Send + Sync {
    async fn start_verify_and_stage(&self, note: Option<String>) -> Result<StartVerifyResponse>;
    async fn upgrade_status(&self) -> UpgradeStatusResponse;
    async fn request_restart(&self, reason: Option<String>) -> Result<RequestRestartResponse>;
}

pub struct RunningMcpServer {
    pub addr: SocketAddr,
    shutdown_tx: oneshot::Sender<()>,
    handle: JoinHandle<()>,
}

impl RunningMcpServer {
    pub async fn shutdown(self) {
        let _ = self.shutdown_tx.send(());
        let _ = self.handle.await;
    }
}

struct McpState {
    bearer_token: SecretToken,
    control: Arc<dyn AutonomyControl>,
    session_id: String,
}

pub async fn start_mcp_server(
    bind_addr: SocketAddr,
    bearer_token: SecretToken,
    control: Arc<dyn AutonomyControl>,
) -> Result<RunningMcpServer> {
    if !bind_addr.ip().is_loopback() {
        return Err(AutonomyError::NonLoopbackBind(bind_addr));
    }

    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|source| AutonomyError::Io {
            path: std::path::PathBuf::from(bind_addr.to_string()),
            source,
        })?;
    let addr = listener.local_addr().map_err(|source| AutonomyError::Io {
        path: std::path::PathBuf::from(bind_addr.to_string()),
        source,
    })?;

    let session_token = SecretToken::generate()?;
    let state = Arc::new(McpState {
        bearer_token,
        control,
        session_id: format!("autonomy-{}", session_token.expose()),
    });

    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    let (stop_tx, stop_rx) = watch::channel(false);

    let handle = tokio::spawn(async move {
        let mut conns = JoinSet::new();
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    let _ = stop_tx.send(true);
                    break;
                }
                accepted = listener.accept() => {
                    let Ok((stream, _)) = accepted else {
                        break;
                    };
                    let state = Arc::clone(&state);
                    let mut conn_stop = stop_rx.clone();
                    conns.spawn(async move {
                        let io = TokioIo::new(stream);
                        let svc = service_fn(move |req| {
                            let state = Arc::clone(&state);
                            handle_http(state, req)
                        });
                        let mut conn = http1::Builder::new().serve_connection(io, svc);
                        tokio::select! {
                            _ = &mut conn => {}
                            _ = conn_stop.changed() => {
                                std::pin::Pin::new(&mut conn).graceful_shutdown();
                                let _ = tokio::time::timeout(std::time::Duration::from_secs(1), conn).await;
                            }
                        }
                    });
                }
            }
            while conns.try_join_next().is_some() {}
        }
        while conns.join_next().await.is_some() {}
    });

    Ok(RunningMcpServer {
        addr,
        shutdown_tx,
        handle,
    })
}

async fn handle_http(
    state: Arc<McpState>,
    req: Request<Incoming>,
) -> std::result::Result<Response<Full<Bytes>>, Infallible> {
    if !is_authorized(req.headers(), &state.bearer_token) {
        return Ok(empty_response(StatusCode::UNAUTHORIZED));
    }

    let path = req.uri().path();
    if path != "/mcp" {
        return Ok(empty_response(StatusCode::NOT_FOUND));
    }

    match *req.method() {
        Method::GET => Ok(empty_response(StatusCode::METHOD_NOT_ALLOWED)),
        Method::DELETE => Ok(empty_response(StatusCode::NO_CONTENT)),
        Method::POST => {
            let body = match Limited::new(req.into_body(), MAX_RPC_BODY_BYTES)
                .collect()
                .await
            {
                Ok(collected) => collected.to_bytes(),
                Err(_) => {
                    return Ok(json_rpc_response(
                        StatusCode::BAD_REQUEST,
                        None,
                        json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "request body too large or unreadable"}}),
                    ));
                }
            };
            let payload: Value = match serde_json::from_slice(&body) {
                Ok(v) => v,
                Err(err) => {
                    return Ok(json_rpc_response(
                        StatusCode::BAD_REQUEST,
                        None,
                        json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("invalid json: {err}")}}),
                    ));
                }
            };
            Ok(dispatch_rpc(&state, payload).await)
        }
        _ => Ok(empty_response(StatusCode::METHOD_NOT_ALLOWED)),
    }
}

fn is_authorized(headers: &http::HeaderMap, expected: &SecretToken) -> bool {
    let mut values = headers.get_all(AUTHORIZATION).iter();
    let Some(header) = values.next() else {
        return false;
    };
    if values.next().is_some() {
        return false;
    }
    let Ok(raw) = header.to_str() else {
        return false;
    };
    let Some((scheme, token)) = raw.split_once(' ') else {
        return false;
    };
    scheme.eq_ignore_ascii_case("bearer") && expected.ct_eq(token.trim())
}

async fn dispatch_rpc(state: &McpState, msg: Value) -> Response<Full<Bytes>> {
    let id = msg.get("id").cloned();
    let method = msg
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    if id.is_none() || method.starts_with("notifications/") {
        return empty_response(StatusCode::ACCEPTED);
    }
    let req_id = id.unwrap_or(Value::Null);

    match method {
        "initialize" => {
            let requested = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-11-25");
            let protocol = if SUPPORTED_PROTOCOL_VERSIONS.contains(&requested) {
                requested
            } else {
                "2025-11-25"
            };
            let body = json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "protocolVersion": protocol,
                    "capabilities": {
                        "tools": { "listChanged": false }
                    },
                    "serverInfo": {
                        "name": "meerai-autonomy",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            });
            json_rpc_response(StatusCode::OK, Some(&state.session_id), body)
        }
        "ping" => json_rpc_response(
            StatusCode::OK,
            Some(&state.session_id),
            json!({ "jsonrpc": "2.0", "id": req_id, "result": {} }),
        ),
        "tools/list" => json_rpc_response(
            StatusCode::OK,
            Some(&state.session_id),
            json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "tools": tool_definitions()
                }
            }),
        ),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let outcome = call_tool(state, name, arguments).await;
            let body = match outcome {
                Ok(result) => json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "content": [{ "type": "text", "text": result }],
                        "isError": false
                    }
                }),
                Err(err_text) => json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "content": [{ "type": "text", "text": err_text }],
                        "isError": true
                    }
                }),
            };
            json_rpc_response(StatusCode::OK, Some(&state.session_id), body)
        }
        other => json_rpc_response(
            StatusCode::OK,
            Some(&state.session_id),
            json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": {
                    "code": -32601,
                    "message": format!("unknown method '{other}'")
                }
            }),
        ),
    }
}

async fn call_tool(
    state: &McpState,
    name: &str,
    arguments: Value,
) -> std::result::Result<String, String> {
    match name {
        "start_verify_and_stage" => {
            let note = arguments
                .get("note")
                .and_then(Value::as_str)
                .map(str::to_string);
            let resp = state
                .control
                .start_verify_and_stage(note)
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&resp).map_err(|e| e.to_string())
        }
        "upgrade_status" => {
            let status = state.control.upgrade_status().await;
            serde_json::to_string_pretty(&status).map_err(|e| e.to_string())
        }
        "request_restart" => {
            let reason = arguments
                .get("reason")
                .and_then(Value::as_str)
                .map(str::to_string);
            let resp = state
                .control
                .request_restart(reason)
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&resp).map_err(|e| e.to_string())
        }
        other => Err(format!("unknown autonomy tool '{other}'")),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "start_verify_and_stage",
            "description": "Check protected paths, start the full verification and build gate asynchronously, and stage meerai.next on success.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "note": {
                        "type": "string",
                        "description": "Optional note describing the verified change."
                    }
                },
                "additionalProperties": false
            },
            "annotations": {
                "readOnlyHint": false
            }
        },
        {
            "name": "upgrade_status",
            "description": "Read active SHA, verification job state, staged SHA, consecutive rollback count, and latest boot outcome.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            },
            "annotations": {
                "readOnlyHint": true
            }
        },
        {
            "name": "request_restart",
            "description": "Schedule a turn-safe swap to the staged binary and restart of meerai web once active Hub runs drain.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "reason": {
                        "type": "string",
                        "description": "Optional reason recorded for the restart."
                    }
                },
                "additionalProperties": false
            },
            "annotations": {
                "readOnlyHint": false
            }
        }
    ])
}

fn empty_response(status: StatusCode) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .body(Full::new(Bytes::new()))
        .unwrap_or_else(|_| Response::new(Full::new(Bytes::new())))
}

fn json_rpc_response(
    status: StatusCode,
    session_id: Option<&str>,
    value: Value,
) -> Response<Full<Bytes>> {
    let bytes = serde_json::to_vec(&value).unwrap_or_default();
    let mut builder = Response::builder()
        .status(status)
        .header(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    if let Some(sid) = session_id
        && let Ok(hv) = HeaderValue::from_str(sid)
    {
        builder = builder.header("Mcp-Session-Id", hv);
    }
    builder
        .body(Full::new(Bytes::from(bytes)))
        .unwrap_or_else(|_| Response::new(Full::new(Bytes::new())))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use meerai_mcp::client::{connect_with, default_resolver};
    use meerai_mcp::config::{McpAuthConfig, McpServerConfig, McpTransport};
    use meerai_mcp::toolset::ToolCaller;

    use super::*;

    struct MockControl;

    #[async_trait]
    impl AutonomyControl for MockControl {
        async fn start_verify_and_stage(
            &self,
            note: Option<String>,
        ) -> Result<StartVerifyResponse> {
            Ok(StartVerifyResponse {
                accepted: true,
                job_id: "job-1".to_string(),
                message: note.unwrap_or_else(|| "started".to_string()),
            })
        }

        async fn upgrade_status(&self) -> UpgradeStatusResponse {
            UpgradeStatusResponse {
                phase: AutonomyPhase::Running,
                active_sha: Some("abc123".to_string()),
                previous_sha: None,
                staged: None,
                verify_job: VerifyJobState::Idle,
                consecutive_rollbacks: 0,
                circuit_breaker_reason: None,
                last_boot: BootOutcome::None,
                daily_spend: None,
            }
        }

        async fn request_restart(&self, reason: Option<String>) -> Result<RequestRestartResponse> {
            Ok(RequestRestartResponse {
                scheduled: true,
                staged_sha: "def456".to_string(),
                message: reason.unwrap_or_else(|| "scheduled".to_string()),
            })
        }
    }

    #[tokio::test]
    async fn mcp_server_rejects_non_loopback_and_bad_bearer_and_serves_real_meerai_mcp_client() {
        let token = SecretToken::validate("test-bearer-token-123").unwrap();
        let bad_bind: SocketAddr = "0.0.0.0:28961".parse().unwrap();
        let err = start_mcp_server(bad_bind, token.clone(), Arc::new(MockControl))
            .await
            .err()
            .unwrap();
        assert!(matches!(err, AutonomyError::NonLoopbackBind(_)));

        let server = match start_mcp_server(
            "127.0.0.1:0".parse().unwrap(),
            token.clone(),
            Arc::new(MockControl),
        )
        .await
        {
            Ok(server) => server,
            Err(AutonomyError::Io { source, .. })
                if source.kind() == std::io::ErrorKind::PermissionDenied =>
            {
                eprintln!("skipping: the sandbox denies loopback bind ({source})");
                return;
            }
            Err(err) => panic!("start mcp server: {err}"),
        };
        let url = format!("http://{}/mcp", server.addr);

        let raw_client = reqwest::Client::builder().no_proxy().build().unwrap();
        let unauth = raw_client
            .post(&url)
            .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}))
            .send()
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        let mut headers = BTreeMap::new();
        headers.insert(
            "Authorization".to_string(),
            format!("Bearer {}", token.expose()),
        );
        let cfg = McpServerConfig {
            name: "autonomy".to_string(),
            transport: McpTransport::Http { url, headers },
            enabled: true,
            read_only: false,
            timeout_ms: 10_000,
            tools: None,
            auth: McpAuthConfig::None,
        };

        let conn = connect_with(&cfg, default_resolver(), None).await.unwrap();
        let names: Vec<&str> = conn.tools().iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "request_restart",
                "start_verify_and_stage",
                "upgrade_status",
            ]
        );

        let status_tool = conn
            .tools()
            .iter()
            .find(|t| t.name == "upgrade_status")
            .unwrap();
        let status_obs = conn.call(status_tool, "{}").await.unwrap();
        assert!(status_obs.stdout.contains("abc123"));

        let restart_tool = conn
            .tools()
            .iter()
            .find(|t| t.name == "request_restart")
            .unwrap();
        let restart_obs = conn
            .call(restart_tool, r#"{"reason":"verified"}"#)
            .await
            .unwrap();
        assert!(restart_obs.stdout.contains("def456"));

        let _ = conn.shutdown().await;
        server.shutdown().await;
    }
}
