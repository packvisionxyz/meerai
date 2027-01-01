use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use http::header::{ACCEPT, CONTENT_TYPE, WWW_AUTHENTICATE};
use http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use serde_json::{Map, Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex as AsyncMutex, oneshot};
use tokio::task::JoinHandle;

use crate::auth::MCP_PROTOCOL_VERSION;
use crate::client::SpawnPlan;
use crate::error::{McpError, McpResult};
use crate::protocol::{
    CallToolResult, JsonRpcNotification, JsonRpcRequest, JsonRpcResponse, LEGACY_PROTOCOL_VERSION,
    ListToolsResult, META_CLIENT_CAPABILITIES_KEY, META_CLIENT_INFO_KEY, META_PROTOCOL_VERSION_KEY,
    ProtocolMode, RemoteTool, id_matches,
};
use crate::stderr::StderrTail;

const USER_AGENT: &str = concat!("meerai/", env!("CARGO_PKG_VERSION"));
const MAX_TOOL_LIST_PAGES: usize = 100;
const MAX_HTTP_ERROR_CHARS: usize = 512;
const SHUTDOWN_DELETE_TIMEOUT: Duration = Duration::from_secs(2);
const SESSION_ID_HEADER: &str = "mcp-session-id";
const PROTOCOL_VERSION_HEADER: &str = "mcp-protocol-version";
const METHOD_HEADER: &str = "mcp-method";
const NAME_HEADER: &str = "mcp-name";

type PendingMap = HashMap<u64, oneshot::Sender<Result<JsonRpcResponse, String>>>;

#[derive(Clone)]
pub struct McpPeer {
    inner: Arc<PeerInner>,
}

struct PeerInner {
    transport: TransportKind,
    mode: RwLock<Option<ProtocolMode>>,
}

enum TransportKind {
    Stdio(StdioTransport),
    Http(HttpTransport),
}

enum RequestOutcome {
    Response(JsonRpcResponse),
    FallbackHttpStatus(StatusCode, String),
}

impl McpPeer {
    pub(crate) async fn connect_stdio(plan: &SpawnPlan) -> McpResult<(Self, StderrTail)> {
        let (transport, stderr) = StdioTransport::spawn(plan)?;
        let peer = Self {
            inner: Arc::new(PeerInner {
                transport: TransportKind::Stdio(transport),
                mode: RwLock::new(None),
            }),
        };
        if let Err(error) = peer.negotiate().await {
            peer.invalidate();
            let _ = peer.shutdown().await;
            return Err(error);
        }
        Ok((peer, stderr))
    }

    pub(crate) async fn connect_http(url: String, headers: HeaderMap) -> McpResult<Self> {
        let transport = HttpTransport::new(url, headers)?;
        let peer = Self {
            inner: Arc::new(PeerInner {
                transport: TransportKind::Http(transport),
                mode: RwLock::new(None),
            }),
        };
        if let Err(error) = peer.negotiate().await {
            peer.invalidate();
            return Err(error);
        }
        Ok(peer)
    }

    #[cfg(test)]
    pub(crate) async fn connect_io<R, W>(reader: R, writer: W) -> McpResult<Self>
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let transport = StdioTransport::from_io(reader, writer, None);
        let peer = Self {
            inner: Arc::new(PeerInner {
                transport: TransportKind::Stdio(transport),
                mode: RwLock::new(None),
            }),
        };
        peer.negotiate().await?;
        Ok(peer)
    }

    pub fn is_closed(&self) -> bool {
        match &self.inner.transport {
            TransportKind::Stdio(t) => t.is_closed(),
            TransportKind::Http(t) => t.is_closed(),
        }
    }

    pub(crate) fn invalidate(&self) {
        match &self.inner.transport {
            TransportKind::Stdio(t) => t.invalidate(),
            TransportKind::Http(t) => t.invalidate(),
        }
    }

    pub(crate) async fn shutdown(&self) -> McpResult<()> {
        match &self.inner.transport {
            TransportKind::Stdio(t) => t.shutdown().await,
            TransportKind::Http(t) => t.shutdown().await,
        }
    }

    fn mode(&self) -> Option<ProtocolMode> {
        self.inner
            .mode
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    fn set_mode(&self, mode: ProtocolMode) {
        *self.inner.mode.write().unwrap_or_else(|p| p.into_inner()) = Some(mode);
    }

    async fn send_request(
        &self,
        method: &str,
        params: Option<Value>,
        protocol_version: Option<&str>,
        mcp_method: Option<&str>,
        mcp_name: Option<&str>,
    ) -> McpResult<RequestOutcome> {
        match &self.inner.transport {
            TransportKind::Stdio(t) => t
                .send_request(method, params)
                .await
                .map(RequestOutcome::Response),
            TransportKind::Http(t) => {
                t.send_request(method, params, protocol_version, mcp_method, mcp_name)
                    .await
            }
        }
    }

    async fn send_notification(
        &self,
        method: &str,
        params: Option<Value>,
        protocol_version: Option<&str>,
    ) -> McpResult<()> {
        match &self.inner.transport {
            TransportKind::Stdio(t) => t.send_notification(method, params).await,
            TransportKind::Http(t) => t.send_notification(method, params, protocol_version).await,
        }
    }

    async fn negotiate(&self) -> McpResult<()> {
        let discover_params = json!({
            "_meta": {
                META_PROTOCOL_VERSION_KEY: MCP_PROTOCOL_VERSION,
                META_CLIENT_INFO_KEY: client_info(),
                META_CLIENT_CAPABILITIES_KEY: {},
            }
        });

        let fallback = match self
            .send_request(
                "server/discover",
                Some(discover_params),
                Some(MCP_PROTOCOL_VERSION),
                Some("server/discover"),
                None,
            )
            .await
        {
            Ok(RequestOutcome::Response(resp)) => {
                if resp.error.is_some() {
                    true
                } else if let Some(result) = resp.result {
                    if supports_modern_version(&result) {
                        self.set_mode(ProtocolMode::Modern2026 {
                            version: MCP_PROTOCOL_VERSION.to_string(),
                        });
                        return Ok(());
                    }
                    true
                } else {
                    true
                }
            }
            Ok(RequestOutcome::FallbackHttpStatus(_, _)) => true,
            Err(error) => return Err(error),
        };

        if !fallback {
            return Ok(());
        }

        let init_params = json!({
            "protocolVersion": LEGACY_PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": client_info(),
        });
        let init_resp = match self
            .send_request("initialize", Some(init_params), None, None, None)
            .await?
        {
            RequestOutcome::Response(resp) => resp,
            RequestOutcome::FallbackHttpStatus(status, snippet) => {
                return Err(McpError::Transport(format!("HTTP {status}: {snippet}")));
            }
        };

        if let Some(err) = init_resp.error {
            return Err(McpError::Protocol(format!("initialize failed: {err}")));
        }
        let result = init_resp
            .result
            .ok_or_else(|| McpError::Protocol("initialize response missing result".to_string()))?;
        let version = result
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or(LEGACY_PROTOCOL_VERSION)
            .to_string();

        self.set_mode(ProtocolMode::Legacy {
            version: version.clone(),
        });
        self.send_notification("notifications/initialized", None, Some(&version))
            .await?;
        Ok(())
    }

    pub(crate) async fn list_all_tools(&self) -> McpResult<Vec<RemoteTool>> {
        let mode = self.mode();
        let mut all = Vec::new();
        let mut cursor: Option<String> = None;
        let mut seen_cursors = HashSet::new();

        for _ in 0..MAX_TOOL_LIST_PAGES {
            let mut params = Map::new();
            if let Some(ref next) = cursor {
                params.insert("cursor".to_string(), Value::String(next.clone()));
            }
            if let Some(ref m) = mode
                && m.is_modern()
            {
                params.insert(
                    "_meta".to_string(),
                    json!({ META_PROTOCOL_VERSION_KEY: m.version() }),
                );
            }

            let protocol_version = mode.as_ref().map(ProtocolMode::version);
            let mcp_method = mode
                .as_ref()
                .filter(|m| m.is_modern())
                .map(|_| "tools/list");
            let resp = match self
                .send_request(
                    "tools/list",
                    Some(Value::Object(params)),
                    protocol_version,
                    mcp_method,
                    None,
                )
                .await?
            {
                RequestOutcome::Response(resp) => resp,
                RequestOutcome::FallbackHttpStatus(status, snippet) => {
                    return Err(McpError::Transport(format!("HTTP {status}: {snippet}")));
                }
            };

            if let Some(err) = resp.error {
                return Err(McpError::Protocol(err.to_string()));
            }
            let result_value = resp.result.ok_or_else(|| {
                McpError::Protocol("tools/list response missing result".to_string())
            })?;
            let page: ListToolsResult = serde_json::from_value(result_value)
                .map_err(|error| McpError::Protocol(format!("decode tools/list: {error}")))?;
            all.extend(page.tools);

            match page.next_cursor {
                Some(next) if !next.is_empty() && seen_cursors.insert(next.clone()) => {
                    cursor = Some(next);
                }
                _ => break,
            }
        }

        Ok(all)
    }

    pub(crate) async fn call_tool_raw(
        &self,
        name: &str,
        arguments: Map<String, Value>,
    ) -> McpResult<CallToolResult> {
        let mode = self.mode();
        let mut params = Map::new();
        params.insert("name".to_string(), Value::String(name.to_string()));
        params.insert("arguments".to_string(), Value::Object(arguments));
        if let Some(ref m) = mode
            && m.is_modern()
        {
            params.insert(
                "_meta".to_string(),
                json!({ META_PROTOCOL_VERSION_KEY: m.version() }),
            );
        }

        let protocol_version = mode.as_ref().map(ProtocolMode::version);
        let is_modern = mode.as_ref().is_some_and(ProtocolMode::is_modern);
        let resp = match self
            .send_request(
                "tools/call",
                Some(Value::Object(params)),
                protocol_version,
                is_modern.then_some("tools/call"),
                is_modern.then_some(name),
            )
            .await?
        {
            RequestOutcome::Response(resp) => resp,
            RequestOutcome::FallbackHttpStatus(status, snippet) => {
                return Err(McpError::Transport(format!("HTTP {status}: {snippet}")));
            }
        };

        if let Some(err) = resp.error {
            return Err(McpError::Protocol(err.to_string()));
        }
        let result_value = resp
            .result
            .ok_or_else(|| McpError::Protocol("tools/call response missing result".to_string()))?;
        serde_json::from_value(result_value)
            .map_err(|error| McpError::Protocol(format!("decode tools/call: {error}")))
    }
}

fn client_info() -> Value {
    json!({
        "name": "meerai",
        "version": env!("CARGO_PKG_VERSION"),
    })
}

fn supports_modern_version(result: &Value) -> bool {
    let Some(versions) = result.get("supportedVersions").and_then(Value::as_array) else {
        return true;
    };
    versions
        .iter()
        .any(|v| v.as_str() == Some(MCP_PROTOCOL_VERSION))
}

struct StdioTransport {
    writer: Arc<AsyncMutex<Option<Box<dyn AsyncWrite + Unpin + Send>>>>,
    pending: Arc<Mutex<PendingMap>>,
    closed: Arc<AtomicBool>,
    next_id: AtomicU64,
    child: Mutex<Option<Child>>,
    reader_task: Mutex<Option<JoinHandle<()>>>,
}

impl StdioTransport {
    fn spawn(plan: &SpawnPlan) -> McpResult<(Self, StderrTail)> {
        let mut command = Command::new(&plan.program);
        command.args(&plan.args);
        for name in meerai_core::redact::sensitive_env_names(&[]) {
            command.env_remove(name);
        }
        command.envs(&plan.env);
        if let Some(cwd) = &plan.cwd {
            command.current_dir(cwd);
        }
        command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);

        let mut child = command
            .spawn()
            .map_err(|error| McpError::Transport(format!("spawn '{}': {error}", plan.program)))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| McpError::Transport(format!("missing stdin for '{}'", plan.program)))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| McpError::Transport(format!("missing stdout for '{}'", plan.program)))?;
        let tail = child
            .stderr
            .take()
            .map(StderrTail::spawn)
            .unwrap_or_default();

        Ok((Self::from_io(stdout, stdin, Some(child)), tail))
    }

    fn from_io<R, W>(reader: R, writer: W, child: Option<Child>) -> Self
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let writer: Arc<AsyncMutex<Option<Box<dyn AsyncWrite + Unpin + Send>>>> =
            Arc::new(AsyncMutex::new(Some(Box::new(writer))));
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let closed = Arc::new(AtomicBool::new(false));

        let task = tokio::spawn(stdio_reader_loop(
            reader,
            writer.clone(),
            pending.clone(),
            closed.clone(),
        ));

        Self {
            writer,
            pending,
            closed,
            next_id: AtomicU64::new(1),
            child: Mutex::new(child),
            reader_task: Mutex::new(Some(task)),
        }
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    fn invalidate(&self) {
        self.closed.store(true, Ordering::SeqCst);
        fail_all_pending(&self.pending, "MCP connection closed");
        if let Some(task) = self
            .reader_task
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            task.abort();
        }
        if let Some(child) = self
            .child
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_mut()
        {
            let _ = child.start_kill();
        }
    }

    async fn shutdown(&self) -> McpResult<()> {
        self.invalidate();
        *self.writer.lock().await = None;
        let child = self.child.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(mut child) = child {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(SHUTDOWN_DELETE_TIMEOUT, child.wait()).await;
        }
        Ok(())
    }

    async fn send_raw(&self, line: &str) -> McpResult<()> {
        let mut guard = self.writer.lock().await;
        let Some(writer) = guard.as_mut() else {
            return Err(McpError::Transport(
                "MCP stdio transport closed".to_string(),
            ));
        };
        if let Err(error) = writer.write_all(line.as_bytes()).await {
            self.closed.store(true, Ordering::SeqCst);
            fail_all_pending(&self.pending, &format!("write failed: {error}"));
            return Err(McpError::Transport(format!("write stdin: {error}")));
        }
        if let Err(error) = writer.write_all(b"\n").await {
            self.closed.store(true, Ordering::SeqCst);
            fail_all_pending(&self.pending, &format!("write failed: {error}"));
            return Err(McpError::Transport(format!("write stdin: {error}")));
        }
        if let Err(error) = writer.flush().await {
            self.closed.store(true, Ordering::SeqCst);
            fail_all_pending(&self.pending, &format!("flush failed: {error}"));
            return Err(McpError::Transport(format!("flush stdin: {error}")));
        }
        Ok(())
    }

    async fn send_request(
        &self,
        method: &str,
        params: Option<Value>,
    ) -> McpResult<JsonRpcResponse> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let request = JsonRpcRequest {
            jsonrpc: "2.0",
            id,
            method,
            params,
        };
        let payload = serde_json::to_string(&request)
            .map_err(|error| McpError::Protocol(format!("encode request: {error}")))?;

        let (tx, rx) = oneshot::channel();
        {
            let mut pending = self.pending.lock().unwrap_or_else(|p| p.into_inner());
            if self.closed.load(Ordering::SeqCst) {
                return Err(McpError::Transport(
                    "MCP stdio transport closed".to_string(),
                ));
            }
            pending.insert(id, tx);
        }

        if let Err(error) = self.send_raw(&payload).await {
            self.pending
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&id);
            return Err(error);
        }

        match rx.await {
            Ok(Ok(response)) => Ok(response),
            Ok(Err(message)) => Err(McpError::Transport(message)),
            Err(_) => Err(McpError::Transport(
                "MCP stdio transport closed".to_string(),
            )),
        }
    }

    async fn send_notification(&self, method: &str, params: Option<Value>) -> McpResult<()> {
        if self.is_closed() {
            return Err(McpError::Transport(
                "MCP stdio transport closed".to_string(),
            ));
        }
        let note = JsonRpcNotification {
            jsonrpc: "2.0",
            method,
            params,
        };
        let payload = serde_json::to_string(&note)
            .map_err(|error| McpError::Protocol(format!("encode notification: {error}")))?;
        self.send_raw(&payload).await
    }
}

impl Drop for StdioTransport {
    fn drop(&mut self) {
        self.invalidate();
    }
}

async fn stdio_reader_loop<R: AsyncRead + Unpin>(
    reader: R,
    writer: Arc<AsyncMutex<Option<Box<dyn AsyncWrite + Unpin + Send>>>>,
    pending: Arc<Mutex<PendingMap>>,
    closed: Arc<AtomicBool>,
) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    let close_reason = loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf).await {
            Ok(0) => break "MCP stdio server closed stdout".to_string(),
            Ok(_) => {
                while matches!(buf.last(), Some(b'\n' | b'\r')) {
                    buf.pop();
                }
                if buf.iter().all(|b| b.is_ascii_whitespace()) {
                    continue;
                }
                let Ok(value) = serde_json::from_slice::<Value>(&buf) else {
                    continue;
                };
                match value {
                    Value::Object(_) => {
                        handle_stdio_message(value, &writer, &pending).await;
                    }
                    Value::Array(items) => {
                        for item in items {
                            if item.is_object() {
                                handle_stdio_message(item, &writer, &pending).await;
                            }
                        }
                    }
                    _ => {}
                }
            }
            Err(error) => break format!("MCP stdio read failed: {error}"),
        }
    };
    closed.store(true, Ordering::SeqCst);
    fail_all_pending(&pending, &close_reason);
}

async fn handle_stdio_message(
    value: Value,
    writer: &Arc<AsyncMutex<Option<Box<dyn AsyncWrite + Unpin + Send>>>>,
    pending: &Arc<Mutex<PendingMap>>,
) {
    let Some(obj) = value.as_object() else {
        return;
    };
    if let Some(method) = obj.get("method").and_then(Value::as_str) {
        if let Some(id) = obj.get("id") {
            let reply = if method == "ping" {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {},
                })
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": -32601,
                        "message": format!("unsupported client method: {method}"),
                    },
                })
            };
            if let Ok(encoded) = serde_json::to_string(&reply) {
                let mut guard = writer.lock().await;
                if let Some(out) = guard.as_mut() {
                    let _ = out.write_all(encoded.as_bytes()).await;
                    let _ = out.write_all(b"\n").await;
                    let _ = out.flush().await;
                }
            }
        }
        return;
    }

    if let Ok(resp) = serde_json::from_value::<JsonRpcResponse>(value)
        && let Some(id_val) = resp.id.as_ref()
        && let Some(id) = id_val
            .as_u64()
            .or_else(|| id_val.as_str().and_then(|s| s.parse().ok()))
        && let Some(tx) = pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&id)
    {
        let _ = tx.send(Ok(resp));
    }
}

fn fail_all_pending(pending: &Arc<Mutex<PendingMap>>, reason: &str) {
    let waiters: Vec<_> = pending
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .drain()
        .map(|(_, tx)| tx)
        .collect();
    for tx in waiters {
        let _ = tx.send(Err(reason.to_string()));
    }
}

struct HttpTransport {
    url: String,
    client: reqwest::Client,
    custom_headers: HeaderMap,
    session_id: Mutex<Option<String>>,
    closed: AtomicBool,
    next_id: AtomicU64,
}

impl HttpTransport {
    fn new(url: String, custom_headers: HeaderMap) -> McpResult<Self> {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .build()
            .map_err(|error| McpError::Transport(format!("build http client: {error}")))?;
        Ok(Self {
            url,
            client,
            custom_headers,
            session_id: Mutex::new(None),
            closed: AtomicBool::new(false),
            next_id: AtomicU64::new(1),
        })
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    fn invalidate(&self) {
        self.closed.store(true, Ordering::Release);
    }

    async fn shutdown(&self) -> McpResult<()> {
        self.invalidate();
        let session_id = self
            .session_id
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(sid) = session_id {
            let mut req = self.client.delete(&self.url);
            for (name, value) in &self.custom_headers {
                req = req.header(name, value);
            }
            if let Ok(val) = HeaderValue::from_str(&sid) {
                req = req.header(SESSION_ID_HEADER, val);
            }
            let _ = tokio::time::timeout(SHUTDOWN_DELETE_TIMEOUT, req.send()).await;
        }
        Ok(())
    }

    fn build_post(
        &self,
        body: String,
        protocol_version: Option<&str>,
        mcp_method: Option<&str>,
        mcp_name: Option<&str>,
    ) -> reqwest::RequestBuilder {
        let mut req = self
            .client
            .post(&self.url)
            .header(ACCEPT, "application/json, text/event-stream")
            .header(CONTENT_TYPE, "application/json");
        for (name, value) in &self.custom_headers {
            req = req.header(name, value);
        }
        if let Some(sid) = self
            .session_id
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
            && let Ok(val) = HeaderValue::from_str(&sid)
        {
            req = req.header(SESSION_ID_HEADER, val);
        }
        if let Some(version) = protocol_version
            && let Ok(val) = HeaderValue::from_str(version)
        {
            req = req.header(HeaderName::from_static(PROTOCOL_VERSION_HEADER), val);
        }
        if let Some(method) = mcp_method
            && let Ok(val) = HeaderValue::from_str(method)
        {
            req = req.header(METHOD_HEADER, val);
        }
        if let Some(name) = mcp_name
            && let Ok(val) = HeaderValue::from_str(name)
        {
            req = req.header(NAME_HEADER, val);
        }
        req.body(body)
    }

    fn capture_session_id(&self, headers: &HeaderMap) {
        if let Some(value) = headers
            .get(SESSION_ID_HEADER)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            *self.session_id.lock().unwrap_or_else(|p| p.into_inner()) = Some(value.to_string());
        }
    }

    async fn send_request(
        &self,
        method: &str,
        params: Option<Value>,
        protocol_version: Option<&str>,
        mcp_method: Option<&str>,
        mcp_name: Option<&str>,
    ) -> McpResult<RequestOutcome> {
        if self.is_closed() {
            return Err(McpError::Transport("MCP http transport closed".to_string()));
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let request = JsonRpcRequest {
            jsonrpc: "2.0",
            id,
            method,
            params,
        };
        let payload = serde_json::to_string(&request)
            .map_err(|error| McpError::Protocol(format!("encode request: {error}")))?;

        let response = self
            .build_post(payload, protocol_version, mcp_method, mcp_name)
            .send()
            .await
            .map_err(|error| McpError::Transport(error.to_string()))?;

        self.capture_session_id(response.headers());
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            let www_auth = response
                .headers()
                .get(WWW_AUTHENTICATE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            let detail = if www_auth.is_empty() {
                format!("HTTP {status} from MCP endpoint")
            } else {
                format!("HTTP {status}: {www_auth}")
            };
            return Err(McpError::AuthRequired(detail));
        }

        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            if let Ok(rpc) = serde_json::from_str::<JsonRpcResponse>(&text)
                && rpc.error.is_some()
            {
                return Ok(RequestOutcome::Response(rpc));
            }
            let snippet = truncate_chars(&text, MAX_HTTP_ERROR_CHARS);
            if matches!(
                status,
                StatusCode::BAD_REQUEST
                    | StatusCode::NOT_FOUND
                    | StatusCode::METHOD_NOT_ALLOWED
                    | StatusCode::UNSUPPORTED_MEDIA_TYPE
                    | StatusCode::NOT_IMPLEMENTED
            ) {
                return Ok(RequestOutcome::FallbackHttpStatus(status, snippet));
            }
            return Err(McpError::Transport(format!("HTTP {status}: {snippet}")));
        }

        let is_sse = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ct| ct.to_ascii_lowercase().contains("text/event-stream"));

        let rpc = if is_sse {
            read_sse_response(response, id).await?
        } else {
            let bytes = response
                .bytes()
                .await
                .map_err(|error| McpError::Transport(format!("read http response: {error}")))?;
            extract_rpc_response(&bytes, id)?
        };
        Ok(RequestOutcome::Response(rpc))
    }

    async fn send_notification(
        &self,
        method: &str,
        params: Option<Value>,
        protocol_version: Option<&str>,
    ) -> McpResult<()> {
        if self.is_closed() {
            return Err(McpError::Transport("MCP http transport closed".to_string()));
        }
        let note = JsonRpcNotification {
            jsonrpc: "2.0",
            method,
            params,
        };
        let payload = serde_json::to_string(&note)
            .map_err(|error| McpError::Protocol(format!("encode notification: {error}")))?;
        let response = self
            .build_post(payload, protocol_version, None, None)
            .send()
            .await
            .map_err(|error| McpError::Transport(error.to_string()))?;
        self.capture_session_id(response.headers());
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(McpError::AuthRequired(format!(
                "HTTP {status} from MCP endpoint"
            )));
        }
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            return Err(McpError::Transport(format!(
                "HTTP {status}: {}",
                truncate_chars(&text, MAX_HTTP_ERROR_CHARS)
            )));
        }
        Ok(())
    }
}

async fn read_sse_response(mut response: reqwest::Response, id: u64) -> McpResult<JsonRpcResponse> {
    let mut line_buf = Vec::new();
    let mut data_lines: Vec<String> = Vec::new();

    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| McpError::Transport(format!("read sse stream: {error}")))?
    {
        for &byte in &chunk {
            if byte != b'\n' {
                line_buf.push(byte);
                continue;
            }
            if line_buf.last() == Some(&b'\r') {
                line_buf.pop();
            }
            let line = String::from_utf8_lossy(&line_buf);
            if line.is_empty() {
                if let Some(rpc) = dispatch_sse_event(&mut data_lines, id) {
                    return Ok(rpc);
                }
            } else if let Some(rest) = line.strip_prefix("data:") {
                let data = rest.strip_prefix(' ').unwrap_or(rest);
                data_lines.push(data.to_string());
            }
            line_buf.clear();
        }
    }

    if !line_buf.is_empty() {
        if line_buf.last() == Some(&b'\r') {
            line_buf.pop();
        }
        let line = String::from_utf8_lossy(&line_buf);
        if let Some(rest) = line.strip_prefix("data:") {
            let data = rest.strip_prefix(' ').unwrap_or(rest);
            data_lines.push(data.to_string());
        }
    }
    if let Some(rpc) = dispatch_sse_event(&mut data_lines, id) {
        return Ok(rpc);
    }

    Err(McpError::Protocol(format!(
        "SSE stream ended before response for request {id}"
    )))
}

fn dispatch_sse_event(data_lines: &mut Vec<String>, id: u64) -> Option<JsonRpcResponse> {
    if data_lines.is_empty() {
        return None;
    }
    let payload = data_lines.join("\n");
    data_lines.clear();
    extract_rpc_response(payload.as_bytes(), id).ok()
}

fn extract_rpc_response(bytes: &[u8], expected_id: u64) -> McpResult<JsonRpcResponse> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|error| McpError::Protocol(format!("decode json-rpc response: {error}")))?;
    match value {
        Value::Object(_) => serde_json::from_value::<JsonRpcResponse>(value)
            .map_err(|error| McpError::Protocol(format!("decode json-rpc response: {error}"))),
        Value::Array(items) => {
            for item in items {
                if let Ok(resp) = serde_json::from_value::<JsonRpcResponse>(item)
                    && resp
                        .id
                        .as_ref()
                        .is_some_and(|val| id_matches(val, expected_id))
                {
                    return Ok(resp);
                }
            }
            Err(McpError::Protocol(format!(
                "batch response missing entry for request {expected_id}"
            )))
        }
        _ => Err(McpError::Protocol(
            "json-rpc response must be an object or array".to_string(),
        )),
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut out: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    use super::*;
    use crate::protocol::ContentBlock;

    #[tokio::test]
    async fn stdio_duplex_fallback_ping_and_unknown_content() {
        let (client_read, mut server_write) = tokio::io::duplex(4096);
        let (mut server_read, client_write) = tokio::io::duplex(4096);

        let server = tokio::spawn(async move {
            let mut lines = BufReader::new(&mut server_read).lines();

            let discover: Value =
                serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(discover["method"], "server/discover");
            let err = json!({
                "jsonrpc": "2.0",
                "id": discover["id"],
                "error": {"code": -32601, "message": "method not found"}
            });
            server_write
                .write_all(format!("{err}\n").as_bytes())
                .await
                .unwrap();

            let init: Value =
                serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(init["method"], "initialize");
            let ok = json!({
                "jsonrpc": "2.0",
                "id": init["id"],
                "result": {"protocolVersion": "2025-11-25", "capabilities": {}}
            });
            server_write
                .write_all(format!("{ok}\n").as_bytes())
                .await
                .unwrap();

            let note: Value =
                serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(note["method"], "notifications/initialized");

            let call: Value =
                serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(call["method"], "tools/call");
            let ping = json!({"jsonrpc": "2.0", "id": 99, "method": "ping"});
            server_write
                .write_all(format!("{ping}\n").as_bytes())
                .await
                .unwrap();
            let pong: Value =
                serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(pong["id"], 99);
            assert!(pong["result"].is_object());

            let call_resp = json!({
                "jsonrpc": "2.0",
                "id": call["id"],
                "result": {
                    "content": [
                        {"type": "text", "text": "hello"},
                        {"type": "future_widget", "extra": {"nested": [1, 2, 3]}}
                    ],
                    "isError": true
                }
            });
            server_write
                .write_all(format!("{call_resp}\n").as_bytes())
                .await
                .unwrap();
        });

        let peer = McpPeer::connect_io(client_read, client_write)
            .await
            .unwrap();
        let result = peer.call_tool_raw("echo", Map::new()).await.unwrap();
        assert_eq!(result.is_error, Some(true));
        assert_eq!(
            result.content,
            vec![
                ContentBlock::Text {
                    text: "hello".to_string()
                },
                ContentBlock::Unsupported,
            ]
        );
        peer.shutdown().await.unwrap();
        server.await.unwrap();
    }
}
