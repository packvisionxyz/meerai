use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use http::{HeaderMap, HeaderValue, Method, Request, Response, StatusCode};
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, Limited, StreamBody};
use hyper::body::{Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use meerai_agents::{AgentCommand, TurnId};
use meerai_common::server_config::{
    CloudflareAccessConfig, ExposureMode, PublicOrigin, ServerAuthMode,
};
use meerai_core::env::now_millis;
use meerai_host::diff::{build_file_diff, list_git_changes, stage_file, unstage_file};
use meerai_host::search::{
    SearchMatch, SearchMode, build_search_preview, discover_workspace_dirs,
    discover_workspace_files, resolve_attached_image_path, resolve_attachment_path,
    resolve_preview_path, search_content, search_files,
};
use meerai_host::{
    ChatGptLoginStatus, HostAction, HostActionContext, HostError, LocalWorkspace, ProjectMemory,
    PromptAttachment, PromptAttachmentKind, RegistryEventKind, SessionOpener, SessionRegistry,
    SubscribeResult, execute_host_action, render_context,
};

use meerai_protocol::{
    ApiError, ApiErrorCode, ApplyDefinitionRequest, ApprovalDecisionRequest, AuthLoginRequest,
    AuthStatusResponse, BackendKind, BlobResponse, BootstrapTokenResponse, BtwSessionRequest,
    ChatGptLoginPasteRequest, ChatGptLoginStartResponse, CleanLlamaServerCacheResponse,
    CommandItemDto, CommandsResponse, CreateSessionRequest, CreateSessionResponse,
    DaemonStatusResponse, DeleteCustomProviderResponse, DeleteHfModelRequest, ForkSessionRequest,
    FsEntryDto, FsEntryKindDto, FsListResponse, FsShortcutDto, HealthResponse, HostActionRequest,
    HostActionResponse, LlamaServerActionResponse, McpAuthActionResponse, McpAuthClearRequest,
    McpAuthStatusResponse, McpAuthStoreRequest, McpOAuthCompleteRequest, McpOAuthStartRequest,
    McpOAuthStartResponse, McpServerInfoDto, MemoriesResponse, MlxServerActionResponse,
    PacksResponse, ProbeProviderModelsResponse, PromptAttachmentDto, PromptAttachmentKindDto,
    QuestionAnswerRequest, ReloadResponse, RemoveLlamaServerModelRequest, RewindRequest,
    RewindResponse, RoutesResponse, RunShellRequest, RunShellResponse, SaveCustomProviderRequest,
    SaveCustomProviderResponse, SaveLlamaServerConfigRequest, SessionEventsResponse,
    SessionHistoryResponse, SetApiKeyRequest, SetHfDownloadDirRequest,
    SetLlamaServerCacheDirRequest, SetModeRequest, SetModelContextWindowRequest, SetModelRequest,
    SetModelResponse, SetProviderBaseUrlRequest, SetSamplingRequest, SetSamplingResponse,
    StartHfDownloadRequest, StartMlxServerRequest, StoredSessionDto, SubmitPromptRequest,
    SubmitPromptResponse, UpdateSettingsRequest, UpsertLlamaServerModelRequest, ViewEvent,
    WorkspaceFilesResponse,
};
use meerai_session::{RequestId, SessionEvent, SessionId};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio_stream::wrappers::ReceiverStream;

use crate::auth::{
    AuthBackoff, BearerToken, BootstrapTokenStore, OriginPolicy, RequestCheckError, ServeAuth,
    SessionCookieStore, ValidatedOrigin, WWW_AUTHENTICATE_VALUE, clear_session_cookie_header,
    has_bearer_auth, is_state_changing, issue_session_cookie_header, log_rejection,
    validate_host_with_policy, validate_mcp_request_for_policy,
    validate_optional_origin_for_policy, validate_state_changing_for_policy, verify_basic_auth,
    verify_bearer_auth,
};
use crate::cloudflare_access::{CloudflareAccessVerifier, CloudflareAuthError};
use crate::mapper;

mod checkpoints;
mod headers;
mod hub;
pub mod hub_instructions;
mod memory;
mod models;
mod prompts;
mod providers;
mod respond;
mod sessions;
mod settings;
mod studio;
mod workspace;

use crate::lock::DaemonLock;
use headers::*;
pub use hub::HUB_SESSION_HEADER;
use memory::*;
use models::*;
use prompts::*;
use providers::*;
use respond::*;
use sessions::*;
use settings::*;
use workspace::*;

const CSP_HEADER: &str = "default-src 'none'; frame-ancestors 'none'";
const MAX_JSON_BODY_BYTES: usize = 32 * 1024 * 1024;
const SSE_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(15);
const SSE_CHANNEL_CAPACITY: usize = 256;

type RespBody = BoxBody<Bytes, Infallible>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DaemonRuntimeInfo {
    pub config_dir: Option<String>,
    pub agent_data_dir: Option<String>,
    pub hub_data_dir: Option<String>,
    pub studio_data_dir: Option<String>,
    pub agent_vault_mode: Option<String>,
    pub hub_vault_mode: Option<String>,
    pub studio_vault_mode: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ServeConfig {
    pub bind_addr: SocketAddr,
    pub exposure: ExposureMode,
    pub public_origins: Vec<PublicOrigin>,
    pub cors_allowed_origins: Vec<PublicOrigin>,
    pub auth: ServeAuth,
    pub bearer_token: Option<BearerToken>,
    pub auth_mode: ServerAuthMode,
    pub cloudflare_access: Option<CloudflareAccessConfig>,
    pub cloudflare_certs_url_override: Option<String>,
    pub lock_dir: Option<PathBuf>,
    pub hub: Option<HubMountConfig>,
    pub studio: Option<StudioMountConfig>,
    pub runtime_info: Option<DaemonRuntimeInfo>,
}

impl ServeConfig {
    pub fn local_loopback(bind_addr: SocketAddr, auth: ServeAuth) -> Self {
        Self {
            bind_addr,
            exposure: ExposureMode::LocalOnly,
            public_origins: Vec::new(),
            cors_allowed_origins: Vec::new(),
            auth,
            bearer_token: None,
            auth_mode: ServerAuthMode::Basic,
            cloudflare_access: None,
            cloudflare_certs_url_override: None,
            lock_dir: None,
            hub: None,
            studio: None,
            runtime_info: None,
        }
    }
}

#[derive(Clone)]
pub struct StudioMountConfig {
    pub engine: meerai_studio::StudioEngine,
    pub opener: Arc<dyn SessionOpener>,
    pub registry: Arc<SessionRegistry>,
}

impl std::fmt::Debug for StudioMountConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StudioMountConfig").finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct HubMountConfig {
    pub engine: meerai_hub::HubEngine,
    pub opener: Arc<dyn SessionOpener>,
    pub registry: Arc<SessionRegistry>,
    pub instructions: Arc<dyn crate::server::hub_instructions::OrchestratorInstructionWriter>,
}

impl std::fmt::Debug for HubMountConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HubMountConfig").finish_non_exhaustive()
    }
}

pub struct RunningServer {
    pub addr: SocketAddr,
    pub shutdown_tx: oneshot::Sender<()>,
    pub handle: JoinHandle<anyhow::Result<()>>,
    bootstrap_tokens: Arc<BootstrapTokenStore>,
    _lock: Option<DaemonLock>,
}

impl RunningServer {
    pub fn issue_bootstrap_token(&self) -> anyhow::Result<String> {
        self.bootstrap_tokens.issue().map_err(anyhow::Error::from)
    }

    pub async fn shutdown(self) -> anyhow::Result<()> {
        let _lock = self._lock;
        let _ = self.shutdown_tx.send(());
        let res = self.handle.await.map_err(anyhow::Error::from)?;
        drop(_lock);
        res
    }
}

struct ActiveOAuthAttempt {
    provider_id: String,
    paste_tx: mpsc::UnboundedSender<String>,
    cancel_tx: Option<oneshot::Sender<()>>,
    registry: Arc<SessionRegistry>,
}

struct AppState {
    bind_addr: SocketAddr,
    exposure: ExposureMode,
    origin_policy: OriginPolicy,
    auth: ServeAuth,
    bearer_token: Option<BearerToken>,
    auth_mode: ServerAuthMode,
    basic_backoff: AuthBackoff,
    bearer_backoff: AuthBackoff,
    cf_backoff: AuthBackoff,
    session_cookies: SessionCookieStore,
    bootstrap_tokens: Arc<BootstrapTokenStore>,
    cloudflare: Option<CloudflareAccessVerifier>,
    started_at_ms: u64,
    runtime_info: Option<DaemonRuntimeInfo>,
    opener: Arc<dyn SessionOpener>,
    registry: Arc<SessionRegistry>,
    shutdown_rx: watch::Receiver<bool>,
    oauth_seq: AtomicU64,
    oauth_attempts: Mutex<HashMap<String, ActiveOAuthAttempt>>,
    hub: Option<Arc<HubMount>>,
    studio: Option<Arc<StudioMount>>,
}

impl AppState {
    pub(super) fn has_operator_auth(&self) -> bool {
        self.auth.is_enabled() || self.bearer_token.is_some() || self.cloudflare.is_some()
    }

    pub(super) fn emit_all_providers_updated(&self) {
        self.registry.emit_providers_updated();
        if let Some(ref hub) = self.hub {
            hub.registry.emit_providers_updated();
        }
        if let Some(ref studio) = self.studio {
            studio.registry.emit_providers_updated();
        }
    }
}

struct HubMount {
    engine: meerai_hub::HubEngine,
    opener: Arc<dyn SessionOpener>,
    registry: Arc<SessionRegistry>,
    instructions: Arc<dyn crate::server::hub_instructions::OrchestratorInstructionWriter>,
}

struct StudioMount {
    engine: meerai_studio::StudioEngine,
    opener: Arc<dyn SessionOpener>,
    registry: Arc<SessionRegistry>,
}

pub fn is_hub_path(path: &str) -> bool {
    path == "/api/hub" || path.starts_with("/api/hub/")
}

pub fn is_studio_path(path: &str) -> bool {
    path == "/api/studio" || path.starts_with("/api/studio/")
}

fn validate_serve_config(config: &ServeConfig) -> anyhow::Result<Option<CloudflareAccessVerifier>> {
    match config.exposure {
        ExposureMode::LocalOnly => {
            if !config.bind_addr.ip().is_loopback() {
                anyhow::bail!(
                    "refusing to bind non-loopback address {}; use 127.0.0.1",
                    config.bind_addr
                );
            }
            if !config.public_origins.is_empty() {
                anyhow::bail!(
                    "public_origins requires exposure mode `local_tunnel` or `remote_server`"
                );
            }
            if !config.cors_allowed_origins.is_empty() {
                anyhow::bail!(
                    "cors_allowed_origins requires exposure mode `local_tunnel` or `remote_server`"
                );
            }
        }
        ExposureMode::LocalTunnel => {
            if !config.bind_addr.ip().is_loopback() {
                anyhow::bail!(
                    "refusing to bind non-loopback address {} under local_tunnel; use 127.0.0.1",
                    config.bind_addr
                );
            }
            if config.public_origins.is_empty() {
                anyhow::bail!("local_tunnel exposure requires at least one https public_origin");
            }
            if let Some(bad) = config.public_origins.iter().find(|o| !o.is_https()) {
                anyhow::bail!(
                    "local_tunnel public_origin `{}` must use https://",
                    bad.as_str()
                );
            }
        }
        ExposureMode::RemoteServer => {
            if config.public_origins.is_empty() {
                anyhow::bail!("remote_server exposure requires at least one https public_origin");
            }
            if let Some(bad) = config.public_origins.iter().find(|o| !o.is_https()) {
                anyhow::bail!(
                    "remote_server public_origin `{}` must use https://",
                    bad.as_str()
                );
            }
        }
    }

    if let Some(bad) = config.cors_allowed_origins.iter().find(|o| !o.is_https()) {
        anyhow::bail!(
            "cors_allowed_origins entry `{}` must use https://",
            bad.as_str()
        );
    }

    if config.exposure != ExposureMode::LocalOnly {
        if config.auth.is_default_secret() {
            anyhow::bail!(
                "refusing to start {} exposure with the default secret; set a strong password, bearer API token, or configure Cloudflare Access",
                config.exposure.as_str()
            );
        }
        if !config.auth.is_enabled()
            && config.bearer_token.is_none()
            && config.cloudflare_access.is_none()
        {
            anyhow::bail!(
                "refusing to start {} exposure without authentication; set a strong password, bearer API token, or configure Cloudflare Access",
                config.exposure.as_str()
            );
        }
    }

    if config.auth_mode.requires_cloudflare_access() && config.cloudflare_access.is_none() {
        anyhow::bail!(
            "auth mode `{}` requires Cloudflare Access configuration",
            config.auth_mode.as_str()
        );
    }

    match config.cloudflare_access.as_ref() {
        Some(cf) => Ok(Some(CloudflareAccessVerifier::new(
            cf,
            config.cloudflare_certs_url_override.clone(),
        )?)),
        None => Ok(None),
    }
}

pub async fn start_server(
    config: ServeConfig,
    opener: Arc<dyn SessionOpener>,
    registry: Arc<SessionRegistry>,
) -> anyhow::Result<RunningServer> {
    start_server_with_lock(config, opener, registry, None).await
}

pub async fn start_server_with_lock(
    config: ServeConfig,
    opener: Arc<dyn SessionOpener>,
    registry: Arc<SessionRegistry>,
    preacquired_lock: Option<DaemonLock>,
) -> anyhow::Result<RunningServer> {
    let cloudflare = validate_serve_config(&config)?;

    let mut lock = match (preacquired_lock, config.lock_dir.as_deref()) {
        (Some(existing), _) => Some(existing),
        (None, Some(dir)) => Some(DaemonLock::acquire(dir, config.bind_addr.port())?),
        (None, None) => None,
    };

    let listener = TcpListener::bind(config.bind_addr).await?;
    let addr = listener.local_addr()?;
    if let Some(ref mut daemon_lock) = lock {
        daemon_lock.update_port(addr.port())?;
    }
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    let (stop_tx, stop_rx) = watch::channel(false);

    let hub = config.hub.map(|mount| {
        Arc::new(HubMount {
            engine: mount.engine,
            opener: mount.opener,
            registry: mount.registry,
            instructions: mount.instructions,
        })
    });
    let studio = config.studio.map(|mount| {
        Arc::new(StudioMount {
            engine: mount.engine,
            opener: mount.opener,
            registry: mount.registry,
        })
    });

    let origin_policy = OriginPolicy::for_exposure(
        config.exposure,
        addr.port(),
        addr.ip(),
        config.public_origins,
    )
    .with_cors_allowed_origins(config.cors_allowed_origins);
    let bootstrap_tokens = Arc::new(BootstrapTokenStore::new());

    let state = Arc::new(AppState {
        bind_addr: addr,
        exposure: config.exposure,
        origin_policy,
        auth: config.auth,
        bearer_token: config.bearer_token,
        auth_mode: config.auth_mode,
        basic_backoff: AuthBackoff::new(),
        bearer_backoff: AuthBackoff::new(),
        cf_backoff: AuthBackoff::new(),
        session_cookies: SessionCookieStore::new(),
        bootstrap_tokens: Arc::clone(&bootstrap_tokens),
        cloudflare,
        started_at_ms: now_millis(),
        runtime_info: config.runtime_info,
        opener,
        registry,
        shutdown_rx: stop_rx.clone(),
        oauth_seq: AtomicU64::new(0),
        oauth_attempts: Mutex::new(HashMap::new()),
        hub,
        studio,
    });

    spawn_file_changes_watcher(&state, stop_rx.clone());
    spawn_mcp_auth_watcher(&state, stop_rx.clone());

    let handle = tokio::spawn(async move {
        let mut conns = JoinSet::new();

        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    let _ = stop_tx.send(true);
                    break;
                }
                accepted = listener.accept() => {
                    let (stream, _) = accepted?;
                    let state = Arc::clone(&state);
                    let mut conn_stop = stop_rx.clone();
                    conns.spawn(async move {
                        let io = TokioIo::new(stream);
                        let service = service_fn(move |req| {
                            let state = Arc::clone(&state);
                            handle_request(state, req)
                        });
                        let mut conn = http1::Builder::new().serve_connection(io, service);
                        tokio::select! {
                            res = &mut conn => {
                                let _ = res;
                            }
                            _ = conn_stop.changed() => {
                                std::pin::Pin::new(&mut conn).graceful_shutdown();
                                let _ = tokio::time::timeout(Duration::from_secs(1), conn).await;
                            }
                        }
                    });
                }
            }
            while conns.try_join_next().is_some() {}
        }

        drop(listener);
        while conns.join_next().await.is_some() {}
        if let Some(hub) = state.hub.as_ref() {
            hub.engine.shutdown_wait().await;
        }
        if let Some(studio) = state.studio.as_ref() {
            studio.engine.shutdown_wait().await;
        }
        Ok(())
    });

    Ok(RunningServer {
        addr,
        shutdown_tx,
        handle,
        bootstrap_tokens,
        _lock: lock,
    })
}

fn spawn_file_changes_watcher(state: &Arc<AppState>, mut stop_rx: watch::Receiver<bool>) {
    let Some(root) = state.opener.workspace_root() else {
        return;
    };
    let registry = Arc::clone(&state.registry);
    tokio::spawn(async move {
        refresh_file_changes_once(&root, &registry).await;
        let SubscribeResult::Replay { mut rx, .. } = registry.subscribe(None) else {
            return;
        };
        let mut poll = tokio::time::interval(std::time::Duration::from_secs(4));
        poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        poll.tick().await;
        loop {
            tokio::select! {
                changed = stop_rx.changed() => {
                    if changed.is_err() || *stop_rx.borrow() {
                        break;
                    }
                }
                _ = poll.tick() => {
                    refresh_file_changes_once(&root, &registry).await;
                }
                ev = rx.recv() => {
                    match ev {
                        Ok(event) if matches!(
                            event.kind,
                            RegistryEventKind::TurnCompleted { .. }
                                | RegistryEventKind::SessionRewound { .. }
                        ) => {
                            refresh_file_changes_once(&root, &registry).await;
                        }
                        Ok(_) => {}
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            refresh_file_changes_once(&root, &registry).await;
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    });
}

async fn refresh_file_changes_once(root: &Path, registry: &SessionRegistry) {
    let root = root.to_path_buf();
    if let Ok(changes) = tokio::task::spawn_blocking(move || list_git_changes(&root)).await {
        registry.emit_file_changes(changes);
    }
}

fn spawn_mcp_auth_watcher(state: &Arc<AppState>, mut stop_rx: watch::Receiver<bool>) {
    let Some(mut rx) = state.opener.subscribe_mcp_auth() else {
        return;
    };
    let state = Arc::clone(state);
    tokio::spawn(async move {
        loop {
            tokio::select! {
                changed = stop_rx.changed() => {
                    if changed.is_err() || *stop_rx.borrow() {
                        break;
                    }
                }
                ev = rx.recv() => {
                    match ev {
                        Ok(auth_event) => {
                            let root = mcp_project_root(&state).await;
                            let servers = state.opener.mcp_servers(&root).await.unwrap_or_default();
                            state.registry.emit_mcp_auth(auth_event, servers);
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    });
}

async fn handle_request(
    state: Arc<AppState>,
    req: Request<Incoming>,
) -> Result<Response<RespBody>, Infallible> {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let resp = dispatch_request(state, req, &method, &path).await;
    Ok(finalize_response(&path, resp))
}

fn hub_not_mounted() -> Response<RespBody> {
    json_error(
        StatusCode::NOT_FOUND,
        ApiErrorCode::NotFound,
        "hub mode is not enabled on this server",
    )
}

fn studio_not_mounted() -> Response<RespBody> {
    json_error(
        StatusCode::NOT_FOUND,
        ApiErrorCode::NotFound,
        "studio mode is not enabled on this server",
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum McpRoute {
    Handle,
    MethodNotAllowed,
    Disabled,
}

fn mcp_route(method: Method, enabled: bool) -> McpRoute {
    if !enabled {
        return McpRoute::Disabled;
    }
    if method == Method::POST {
        McpRoute::Handle
    } else {
        McpRoute::MethodNotAllowed
    }
}

fn apply_cors_headers(mut resp: Response<RespBody>, origin: Option<&str>) -> Response<RespBody> {
    let Some(origin) = origin else {
        return resp;
    };
    let Ok(origin_val) = HeaderValue::from_str(origin) else {
        return resp;
    };
    let headers = resp.headers_mut();
    headers.insert(http::header::ACCESS_CONTROL_ALLOW_ORIGIN, origin_val);
    headers.insert(
        http::header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(
            "Authorization, Content-Type, Last-Event-ID, MCP-Protocol-Version, Mcp-Method, Mcp-Name",
        ),
    );
    headers.insert(http::header::VARY, HeaderValue::from_static("Origin"));
    resp
}

fn cors_preflight_response(origin: &str) -> Response<RespBody> {
    let mut resp = Response::builder()
        .status(StatusCode::NO_CONTENT)
        .body(Full::new(Bytes::new()).boxed())
        .unwrap_or_else(|_| Response::new(Full::new(Bytes::new()).boxed()));
    resp = apply_cors_headers(resp, Some(origin));
    let headers = resp.headers_mut();
    headers.insert(
        http::header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, PATCH, DELETE, OPTIONS"),
    );
    headers.insert(
        http::header::ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static("600"),
    );
    resp
}

async fn dispatch_request(
    state: Arc<AppState>,
    req: Request<Incoming>,
    method: &Method,
    path: &str,
) -> Response<RespBody> {
    let validated = match validate_host_with_policy(req.headers(), &state.origin_policy) {
        Ok(origin) => origin,
        Err(err) => {
            log_rejection(method, path, err.as_str());
            let (status, code) = match err {
                RequestCheckError::MissingHost | RequestCheckError::MultipleHost => {
                    (StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest)
                }
                _ => (StatusCode::FORBIDDEN, ApiErrorCode::Forbidden),
            };
            return json_error(status, code, err.as_str());
        }
    };

    if method == Method::OPTIONS {
        if state.origin_policy.cors_allowed_origins.is_empty() {
            log_rejection(method, path, "OPTIONS not allowed");
            return method_not_allowed();
        }
        return match state
            .origin_policy
            .match_cors_origin(req.headers(), &validated)
        {
            Ok(Some(origin)) => cors_preflight_response(&origin),
            Ok(None) | Err(_) => {
                log_rejection(method, path, RequestCheckError::DisallowedOrigin.as_str());
                json_error(
                    StatusCode::FORBIDDEN,
                    ApiErrorCode::Forbidden,
                    RequestCheckError::DisallowedOrigin.as_str(),
                )
            }
        };
    }

    let cors_origin = match state
        .origin_policy
        .match_cors_origin(req.headers(), &validated)
    {
        Ok(origin) => origin,
        Err(err) => {
            log_rejection(method, path, err.as_str());
            return json_error(StatusCode::FORBIDDEN, ApiErrorCode::Forbidden, err.as_str());
        }
    };

    let resp = dispatch_request_inner(state, req, method, path, validated).await;
    apply_cors_headers(resp, cors_origin.as_deref())
}

async fn dispatch_request_inner(
    state: Arc<AppState>,
    req: Request<Incoming>,
    method: &Method,
    path: &str,
    validated: ValidatedOrigin,
) -> Response<RespBody> {
    if *method == Method::GET && path == "/api/health" {
        return handle_health(&state);
    }

    if *method == Method::POST && meerai_hub::is_webhook_ingest_path(path) {
        let Some(mount) = state.hub.as_ref() else {
            return hub_not_mounted();
        };
        return hub::handle_webhook_ingest(mount, req, path).await;
    }

    if *method == Method::POST && path == "/api/auth/login" {
        return handle_auth_login(&state, req, &validated).await;
    }

    if *method == Method::GET && path == "/api/auth/bootstrap" {
        return handle_auth_bootstrap(&state, &req, &validated);
    }

    if *method == Method::GET && path == "/api/auth/status" {
        return handle_auth_status(&state, req.headers()).await;
    }

    if state.has_operator_auth()
        && let Err(resp) = authenticate_operator(&state, req.headers(), method, path).await
    {
        return resp;
    }

    if path == "/mcp" {
        let Some(mount) = state.hub.as_ref() else {
            return hub_not_mounted();
        };
        return match mcp_route(
            method.clone(),
            mount.engine.runner().runtime().mcp_server_enabled,
        ) {
            McpRoute::Handle => {
                if let Err(err) = validate_mcp_request_for_policy(
                    req.headers(),
                    &validated,
                    &state.origin_policy,
                    method,
                ) {
                    log_rejection(method, path, err.as_str());
                    let (status, code) = match err {
                        RequestCheckError::MissingContentType
                        | RequestCheckError::UnsupportedContentType => {
                            (StatusCode::UNSUPPORTED_MEDIA_TYPE, ApiErrorCode::BadRequest)
                        }
                        _ => (StatusCode::FORBIDDEN, ApiErrorCode::Forbidden),
                    };
                    return json_error(status, code, err.as_str());
                }
                hub::handle_mcp_request(mount, req).await
            }
            McpRoute::MethodNotAllowed => {
                if let Err(err) = validate_optional_origin_for_policy(
                    req.headers(),
                    &validated,
                    &state.origin_policy,
                ) {
                    log_rejection(method, path, err.as_str());
                    return json_error(
                        StatusCode::FORBIDDEN,
                        ApiErrorCode::Forbidden,
                        err.as_str(),
                    );
                }
                let mut resp = method_not_allowed();
                resp.headers_mut()
                    .insert(http::header::ALLOW, HeaderValue::from_static("POST"));
                resp
            }
            McpRoute::Disabled => json_error(
                StatusCode::NOT_FOUND,
                ApiErrorCode::NotFound,
                "mcp endpoint is disabled; set mcp_server_enabled in the hub runtime config",
            ),
        };
    }

    if is_state_changing(method)
        && let Err(err) = validate_state_changing_for_policy(
            req.headers(),
            &validated,
            &state.origin_policy,
            method,
        )
    {
        log_rejection(method, path, err.as_str());
        let (status, code) = match err {
            RequestCheckError::MissingContentType | RequestCheckError::UnsupportedContentType => {
                (StatusCode::UNSUPPORTED_MEDIA_TYPE, ApiErrorCode::BadRequest)
            }
            _ => (StatusCode::FORBIDDEN, ApiErrorCode::Forbidden),
        };
        return json_error(status, code, err.as_str());
    }

    if *method == Method::POST && path == "/api/auth/logout" {
        let resp = handle_auth_logout(&state, &req, &validated);
        drain_body(req.into_body()).await;
        return resp;
    }

    if *method == Method::POST && path == "/api/auth/bootstrap" {
        drain_body(req.into_body()).await;
        return handle_issue_bootstrap(&state, &validated);
    }

    if is_hub_path(path) {
        let Some(mount) = state.hub.as_ref() else {
            return hub_not_mounted();
        };
        return hub::dispatch_hub_api(&state, mount, req, method, path).await;
    }

    if is_studio_path(path) {
        let Some(mount) = state.studio.as_ref() else {
            return studio_not_mounted();
        };
        return studio::dispatch_studio_api(&state, mount, req, method, path).await;
    }

    match *method {
        Method::GET => match path {
            "/api/commands" => handle_commands(),
            "/api/snapshot" => handle_snapshot(&state).await,
            "/api/events" => handle_events(&state, &req),
            _ if !is_api_path(path) => not_found(),
            _ => dispatch_privileged_route(&state, req, method, path).await,
        },
        Method::POST => {
            if path == "/api/sessions" {
                return handle_create_session(&state, req).await;
            }
            match extract_session_action(path, "prompt") {
                Some(raw_id) => handle_submit_prompt(&state, raw_id, req).await,
                None => dispatch_privileged_route(&state, req, method, path).await,
            }
        }
        _ => dispatch_privileged_route(&state, req, method, path).await,
    }
}

async fn authenticate_operator(
    state: &AppState,
    headers: &HeaderMap,
    method: &Method,
    path: &str,
) -> Result<(), Response<RespBody>> {
    if let Some(cf) = state.cloudflare.as_ref()
        && CloudflareAccessVerifier::has_jwt(headers)
    {
        return match cf.verify(headers).await {
            Ok(_) => {
                state.cf_backoff.reset();
                Ok(())
            }
            Err(CloudflareAuthError::EmailNotAllowed) => {
                log_rejection(method, path, CloudflareAuthError::EmailNotAllowed.as_str());
                Err(json_error(
                    StatusCode::FORBIDDEN,
                    ApiErrorCode::Forbidden,
                    CloudflareAuthError::EmailNotAllowed.as_str(),
                ))
            }
            Err(CloudflareAuthError::JwksUnavailable) => {
                log_rejection(method, path, CloudflareAuthError::JwksUnavailable.as_str());
                Err(json_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    ApiErrorCode::Internal,
                    CloudflareAuthError::JwksUnavailable.as_str(),
                ))
            }
            Err(err) => {
                let delay = state.cf_backoff.record_failure();
                log_rejection(method, path, err.as_str());
                tokio::time::sleep(delay).await;
                Err(json_error(
                    StatusCode::UNAUTHORIZED,
                    ApiErrorCode::Unauthorized,
                    err.as_str(),
                ))
            }
        };
    }

    if state.session_cookies.verify_headers(headers) {
        return Ok(());
    }

    if has_bearer_auth(headers) {
        return match state.bearer_token.as_ref() {
            Some(expected) => match verify_bearer_auth(headers, expected) {
                Ok(()) => {
                    state.bearer_backoff.reset();
                    Ok(())
                }
                Err(reason) => {
                    let delay = state.bearer_backoff.record_failure();
                    log_rejection(method, path, reason.as_str());
                    tokio::time::sleep(delay).await;
                    Err(json_error(
                        StatusCode::UNAUTHORIZED,
                        ApiErrorCode::Unauthorized,
                        "invalid bearer API token",
                    ))
                }
            },
            None => {
                let delay = state.bearer_backoff.record_failure();
                log_rejection(method, path, "bearer API token auth is not enabled");
                tokio::time::sleep(delay).await;
                Err(json_error(
                    StatusCode::UNAUTHORIZED,
                    ApiErrorCode::Unauthorized,
                    "bearer API token auth is not enabled",
                ))
            }
        };
    }

    if state.auth.is_enabled() {
        return match verify_basic_auth(headers, &state.auth) {
            Ok(()) => {
                state.basic_backoff.reset();
                Ok(())
            }
            Err(reason) => {
                let delay = state.basic_backoff.record_failure();
                log_rejection(method, path, reason.as_str());
                tokio::time::sleep(delay).await;
                Err(unauthorized_response(reason.as_str()))
            }
        };
    }

    log_rejection(method, path, "Cloudflare Access JWT required");
    Err(json_error(
        StatusCode::UNAUTHORIZED,
        ApiErrorCode::Unauthorized,
        "Cloudflare Access JWT required",
    ))
}

fn auth_status_payload(state: &AppState, authenticated: bool) -> AuthStatusResponse {
    AuthStatusResponse {
        authenticated,
        exposure: state.exposure.as_str().to_string(),
        auth_mode: state.auth_mode.as_str().to_string(),
        cloudflare_access_enabled: state.cloudflare.is_some(),
        public_origins: state
            .origin_policy
            .public_origins
            .iter()
            .map(|o| o.as_str().to_string())
            .collect(),
    }
}

fn handle_commands() -> Response<RespBody> {
    let commands = meerai_commands::COMMANDS
        .iter()
        .filter(|spec| spec.clients.has_app())
        .map(|spec| CommandItemDto {
            group: spec.group.label().to_string(),
            name: spec.name.to_string(),
            args: spec.args.to_string(),
            label: spec.label(),
            insert: spec.insert(),
            description: spec.description(),
            takes_arg: spec.takes_arg,
            alias_of: spec.alias_of.map(str::to_string),
        })
        .collect();
    json_response(StatusCode::OK, &CommandsResponse { commands })
}

fn handle_health(state: &AppState) -> Response<RespBody> {
    json_response(
        StatusCode::OK,
        &HealthResponse {
            status: "ok".to_string(),
            exposure: state.exposure.as_str().to_string(),
            port: state.bind_addr.port(),
            hub_enabled: state.hub.is_some(),
            studio_enabled: state.studio.is_some(),
        },
    )
}

async fn handle_auth_status(state: &AppState, headers: &HeaderMap) -> Response<RespBody> {
    let authenticated = if !state.has_operator_auth() {
        true
    } else if let Some(cf) = state.cloudflare.as_ref()
        && CloudflareAccessVerifier::has_jwt(headers)
    {
        cf.verify(headers).await.is_ok()
    } else if state.session_cookies.verify_headers(headers) {
        true
    } else if has_bearer_auth(headers) {
        state
            .bearer_token
            .as_ref()
            .is_some_and(|expected| verify_bearer_auth(headers, expected).is_ok())
    } else if state.auth.is_enabled() {
        verify_basic_auth(headers, &state.auth).is_ok()
    } else {
        false
    };
    json_response(StatusCode::OK, &auth_status_payload(state, authenticated))
}

async fn handle_auth_login(
    state: &AppState,
    req: Request<Incoming>,
    validated: &ValidatedOrigin,
) -> Response<RespBody> {
    if let Err(err) = validate_state_changing_for_policy(
        req.headers(),
        validated,
        &state.origin_policy,
        &Method::POST,
    ) {
        log_rejection(&Method::POST, "/api/auth/login", err.as_str());
        let (status, code) = match err {
            RequestCheckError::MissingContentType | RequestCheckError::UnsupportedContentType => {
                (StatusCode::UNSUPPORTED_MEDIA_TYPE, ApiErrorCode::BadRequest)
            }
            _ => (StatusCode::FORBIDDEN, ApiErrorCode::Forbidden),
        };
        return json_error(status, code, err.as_str());
    }
    if !state.auth.is_enabled() {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "password login is not enabled on this server",
        );
    }
    let body: AuthLoginRequest = match parse_json(req).await {
        Ok(parsed) => parsed,
        Err(resp) => return resp,
    };
    if let Err(reason) = state
        .auth
        .verify_credentials(body.username.as_deref(), &body.password)
    {
        let delay = state.basic_backoff.record_failure();
        log_rejection(&Method::POST, "/api/auth/login", reason.as_str());
        tokio::time::sleep(delay).await;
        return json_error(
            StatusCode::UNAUTHORIZED,
            ApiErrorCode::Unauthorized,
            reason.as_str(),
        );
    }
    state.basic_backoff.reset();

    let Ok(token) = state.session_cookies.issue() else {
        return internal_error("failed to issue session cookie");
    };
    let cookie = issue_session_cookie_header(&token, !validated.is_loopback);
    let mut resp = json_response(StatusCode::OK, &auth_status_payload(state, true));
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().append(http::header::SET_COOKIE, value);
    }
    resp
}

fn handle_auth_bootstrap(
    state: &AppState,
    req: &Request<Incoming>,
    validated: &ValidatedOrigin,
) -> Response<RespBody> {
    let params = parse_query_params(req.uri().query());
    let Some(token) = params.get("token").map(String::as_str) else {
        return json_error(
            StatusCode::UNAUTHORIZED,
            ApiErrorCode::Unauthorized,
            "missing bootstrap token",
        );
    };
    if !state.bootstrap_tokens.consume(token) {
        return json_error(
            StatusCode::UNAUTHORIZED,
            ApiErrorCode::Unauthorized,
            "invalid or expired bootstrap token",
        );
    }
    let next = params
        .get("next")
        .map(String::as_str)
        .filter(|path| {
            path.starts_with('/') && !path.starts_with("//") && !path.chars().any(char::is_control)
        })
        .unwrap_or("/");
    let Ok(session_token) = state.session_cookies.issue() else {
        return internal_error("failed to issue session cookie");
    };
    let cookie = issue_session_cookie_header(&session_token, !validated.is_loopback);
    let Ok(mut resp) = Response::builder()
        .status(StatusCode::SEE_OTHER)
        .header(http::header::LOCATION, next)
        .header(http::header::SET_COOKIE, cookie)
        .body(Full::new(Bytes::new()).boxed())
    else {
        return internal_error("failed to build bootstrap redirect");
    };
    resp.headers_mut().insert(
        http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    resp
}

fn handle_auth_logout(
    state: &AppState,
    req: &Request<Incoming>,
    validated: &ValidatedOrigin,
) -> Response<RespBody> {
    state.session_cookies.revoke_headers(req.headers());
    let cookie = clear_session_cookie_header(!validated.is_loopback);
    let mut resp = json_response(StatusCode::OK, &auth_status_payload(state, false));
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().append(http::header::SET_COOKIE, value);
    }
    resp
}

fn handle_issue_bootstrap(state: &AppState, validated: &ValidatedOrigin) -> Response<RespBody> {
    if !validated.is_loopback {
        log_rejection(
            &Method::POST,
            "/api/auth/bootstrap",
            "bootstrap tokens can only be issued on loopback",
        );
        return json_error(
            StatusCode::FORBIDDEN,
            ApiErrorCode::Forbidden,
            "bootstrap tokens can only be issued on loopback",
        );
    }
    let Ok(token) = state.bootstrap_tokens.issue() else {
        return internal_error("failed to issue bootstrap token");
    };
    json_response(StatusCode::OK, &BootstrapTokenResponse { token })
}

async fn handle_daemon_status(state: &AppState) -> Response<RespBody> {
    let workspace_root = state
        .opener
        .workspace_root()
        .map(|p| p.display().to_string());
    let runtime = state.runtime_info.as_ref();
    json_response(
        StatusCode::OK,
        &DaemonStatusResponse {
            pid: std::process::id(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            exposure: state.exposure.as_str().to_string(),
            bind_addr: state.bind_addr.to_string(),
            port: state.bind_addr.port(),
            public_origins: state
                .origin_policy
                .public_origins
                .iter()
                .map(|o| o.as_str().to_string())
                .collect(),
            auth_mode: state.auth_mode.as_str().to_string(),
            cloudflare_access_enabled: state.cloudflare.is_some(),
            hub_enabled: state.hub.is_some(),
            studio_enabled: state.studio.is_some(),
            workspace_root,
            started_at_ms: state.started_at_ms,
            config_dir: runtime.and_then(|r| r.config_dir.clone()),
            agent_data_dir: runtime.and_then(|r| r.agent_data_dir.clone()),
            hub_data_dir: runtime.and_then(|r| r.hub_data_dir.clone()),
            studio_data_dir: runtime.and_then(|r| r.studio_data_dir.clone()),
            agent_vault_mode: runtime.and_then(|r| r.agent_vault_mode.clone()),
            hub_vault_mode: runtime.and_then(|r| r.hub_vault_mode.clone()),
            studio_vault_mode: runtime.and_then(|r| r.studio_vault_mode.clone()),
        },
    )
}

const MAX_DRAINED_BODY_BYTES: usize = 64 * 1024;

pub(super) async fn drain_body(mut body: Incoming) {
    let mut drained = 0usize;
    while let Some(frame_res) = body.frame().await {
        let Ok(frame) = frame_res else {
            break;
        };
        if let Some(data) = frame.data_ref() {
            drained = drained.saturating_add(data.len());
            if drained > MAX_DRAINED_BODY_BYTES {
                break;
            }
        }
    }
}

async fn dispatch_privileged_route(
    state: &Arc<AppState>,
    req: Request<Incoming>,
    method: &Method,
    path: &str,
) -> Response<RespBody> {
    if !is_api_path(path) {
        return method_not_allowed();
    }
    if matches!(path, "/api/snapshot" | "/api/events" | "/api/sessions")
        || extract_session_action(path, "prompt").is_some()
    {
        return method_not_allowed();
    }

    if !state.has_operator_auth() {
        return unauthorized_response("authentication required for privileged routes");
    }

    match *method {
        Method::GET => {
            match path {
                "/api/daemon/status" => return handle_daemon_status(state).await,
                "/api/sessions/history" => return handle_sessions_history(state).await,
                "/api/workspace/files" => return handle_workspace_files(state).await,
                "/api/fs/list" => return handle_fs_list(state, &req).await,
                "/api/workspace/search" => return handle_workspace_search(state, &req).await,
                "/api/workspace/preview" => return handle_workspace_preview(state, &req).await,
                "/api/workspace/changes" => return handle_workspace_changes(state).await,
                "/api/workspace/diff" => return handle_workspace_diff(state, &req).await,
                "/api/workspace/reveal" => return handle_workspace_reveal(state).await,
                "/api/providers" => return handle_get_providers(state).await,
                "/api/providers/llama-cpp/server" => {
                    return handle_get_llama_server_status_with(&state.opener).await;
                }
                "/api/providers/mlx/server" => {
                    return handle_get_mlx_server_status_with(&state.opener).await;
                }
                "/api/providers/llama-cpp/config" => {
                    return handle_get_llama_server_config_with(&state.opener).await;
                }
                "/api/providers/llama-cpp/hf-download" | "/api/hf/download" => {
                    return handle_get_hf_download_status_with(&state.opener).await;
                }
                "/api/hf/models" => {
                    return handle_get_hf_models_with(&state.opener).await;
                }
                "/api/memories" => return handle_memories(state, &req).await,
                "/api/routes" => return handle_routes(state).await,
                "/api/packs" => return handle_packs(state).await,
                "/api/definitions/diagnostics" => return handle_definitions(state).await,
                "/api/mcp/auth/status" => return handle_mcp_auth_status(state, &req).await,
                _ => {}
            }
            if let Some(raw_id) = extract_session_action(path, "context") {
                return handle_session_context(state, raw_id);
            }
            if let Some((raw_id, blob_key)) = extract_blob_path(path) {
                return handle_session_blob(state, raw_id, blob_key).await;
            }
            if let Some(raw_id) = extract_single_session_id(path) {
                return handle_session_detail(state, raw_id);
            }
            if let Some(raw_id) = extract_session_action(path, "events") {
                return handle_session_events(state, raw_id).await;
            }
            not_found()
        }
        Method::DELETE => {
            if let Some(raw_id) = extract_single_session_id(path) {
                return handle_delete_session(state, raw_id).await;
            }
            if let Some(raw_id) = extract_single_memory_id(path) {
                return handle_delete_memory(state, raw_id).await;
            }
            if let Some(pid) = extract_provider_action(path, "credential") {
                return handle_remove_credential(state, pid).await;
            }
            if let Some(pid) = extract_single_provider_id(path) {
                return handle_delete_custom_provider(state, pid).await;
            }
            not_found()
        }
        Method::PUT => match path {
            "/api/defaults/model" => {
                handle_set_default_model_with(&state.opener, &state.registry, req).await
            }
            _ => not_found(),
        },
        Method::POST => {
            match path {
                "/api/workspace/stage" => return handle_workspace_stage(state, req).await,
                "/api/actions" => return handle_host_action(state, req).await,
                "/api/settings" => return handle_update_settings(state, req).await,
                "/api/reload" => {
                    drain_body(req.into_body()).await;
                    return handle_reload(state).await;
                }
                "/api/providers/custom" => return handle_save_custom_provider(state, req).await,
                "/api/providers/llama-cpp/config/model" => {
                    let resp =
                        handle_upsert_llama_server_model_with(&state.opener, &state.registry, req)
                            .await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/providers/llama-cpp/config/model/remove" => {
                    let resp =
                        handle_remove_llama_server_model_with(&state.opener, &state.registry, req)
                            .await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/providers/llama-cpp/config" => {
                    let resp =
                        handle_save_llama_server_config_with(&state.opener, &state.registry, req)
                            .await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/providers/llama-cpp/server/start" => {
                    drain_body(req.into_body()).await;
                    let resp = handle_start_llama_server_with(&state.opener, &state.registry).await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/providers/llama-cpp/server/stop" => {
                    drain_body(req.into_body()).await;
                    let resp = handle_stop_llama_server_with(&state.opener, &state.registry).await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/providers/mlx/server/start" => {
                    let resp =
                        handle_start_mlx_server_with(&state.opener, &state.registry, req).await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/providers/mlx/server/stop" => {
                    drain_body(req.into_body()).await;
                    let resp = handle_stop_mlx_server_with(&state.opener, &state.registry).await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/providers/llama-cpp/cache" => {
                    let resp =
                        handle_set_llama_server_cache_dir_with(&state.opener, &state.registry, req)
                            .await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/providers/llama-cpp/cache/clean" => {
                    drain_body(req.into_body()).await;
                    let resp =
                        handle_clean_llama_server_cache_with(&state.opener, &state.registry).await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/providers/llama-cpp/hf-download" | "/api/hf/download" => {
                    let resp =
                        handle_start_hf_download_with(&state.opener, &state.registry, req).await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/providers/llama-cpp/hf-download/cancel" | "/api/hf/download/cancel" => {
                    drain_body(req.into_body()).await;
                    let resp = handle_cancel_hf_download_with(&state.opener, &state.registry).await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/hf/config" => {
                    let resp =
                        handle_set_hf_download_dir_with(&state.opener, &state.registry, req).await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/hf/models/delete" => {
                    let resp =
                        handle_delete_hf_model_with(&state.opener, &state.registry, req).await;
                    if resp.status().is_success() {
                        state.emit_all_providers_updated();
                    }
                    return resp;
                }
                "/api/mcp/auth/start" => return handle_mcp_auth_start(state, req).await,
                "/api/mcp/auth/complete" => return handle_mcp_auth_complete(state, req).await,
                "/api/mcp/auth/credentials" => {
                    return handle_mcp_auth_credentials(state, req).await;
                }
                "/api/mcp/auth/clear" => return handle_mcp_auth_clear(state, req).await,
                _ => {}
            }
            if let Some(raw_id) = extract_session_subaction(path, "approvals") {
                let (raw_id, req_id) = raw_id;
                return handle_approval_decision(state, raw_id, req_id, req).await;
            }
            if let Some((raw_id, req_id)) = extract_session_subaction(path, "questions") {
                return handle_question_answer(state, raw_id, req_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "workspace") {
                return handle_switch_workspace(state, raw_id, req).await;
            }
            if let Some(pid) = extract_provider_action(path, "api-key") {
                return handle_set_api_key(state, pid, req).await;
            }
            if let Some(pid) = extract_provider_action(path, "base-url") {
                let resp = handle_set_base_url(state, pid, req).await;
                if resp.status().is_success() && matches!(pid, "llama-cpp" | "mlx") {
                    state.emit_all_providers_updated();
                }
                return resp;
            }
            if let Some(pid) = extract_provider_action(path, "extension") {
                return handle_set_provider_extension(state, pid, req).await;
            }
            if let Some(pid) = extract_provider_action(path, "context-window") {
                return handle_set_model_context_window(state, pid, req).await;
            }
            if let Some(pid) = extract_provider_action(path, "probe") {
                drain_body(req.into_body()).await;
                let resp =
                    handle_probe_provider_models_with(&state.opener, &state.registry, pid).await;
                if resp.status().is_success() && matches!(pid, "llama-cpp" | "mlx") {
                    state.emit_all_providers_updated();
                }
                return resp;
            }
            if let Some(pid) = extract_provider_action(path, "chatgpt/start") {
                drain_body(req.into_body()).await;
                return handle_chatgpt_start(state, pid).await;
            }
            if let Some((pid, attempt)) = extract_provider_chatgpt_action(path, "paste") {
                return handle_chatgpt_paste(state, pid, attempt, req).await;
            }
            if let Some((pid, attempt)) = extract_provider_chatgpt_action(path, "cancel") {
                drain_body(req.into_body()).await;
                return handle_chatgpt_cancel(state, pid, attempt);
            }
            if let Some(raw_id) = extract_session_action(path, "open") {
                drain_body(req.into_body()).await;
                return handle_open_session(state, raw_id).await;
            }
            if let Some(raw_id) = extract_session_action(path, "activate") {
                drain_body(req.into_body()).await;
                return handle_activate_session(state, raw_id);
            }
            if let Some(raw_id) = extract_session_action(path, "close") {
                drain_body(req.into_body()).await;
                return handle_close_session(state, raw_id).await;
            }
            if let Some(raw_id) = extract_session_action(path, "fork") {
                return handle_fork_session(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "btw") {
                return handle_btw_session(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "steer") {
                return handle_steer_prompt(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "cancel") {
                drain_body(req.into_body()).await;
                return handle_simple_session_cmd(raw_id, |id| state.registry.cancel_turn(id));
            }
            if let Some(raw_id) = extract_session_action(path, "compact-replace") {
                return handle_compact_replace_session(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "compact") {
                return handle_compact_session(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "reset") {
                drain_body(req.into_body()).await;
                return handle_simple_session_cmd(raw_id, |id| state.registry.reset(id));
            }
            if let Some(raw_id) = extract_session_action(path, "rewind") {
                return handle_rewind_session(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "model") {
                return handle_set_model(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "sampling") {
                return handle_set_sampling(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "mode") {
                return handle_set_mode(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "apply-agent") {
                return handle_apply_agent(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "apply-skill") {
                return handle_apply_skill(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_session_action(path, "shell") {
                return handle_user_shell(state, raw_id, req).await;
            }
            if let Some(raw_id) = extract_memory_action(path, "pin") {
                return handle_pin_memory(state, req, raw_id).await;
            }
            not_found()
        }
        _ => not_found(),
    }
}

async fn handle_snapshot(state: &AppState) -> Response<RespBody> {
    let host_info = if state.has_operator_auth() {
        Some(state.opener.host_info().await)
    } else {
        None
    };
    let snapshot = mapper::map_snapshot(state.registry.snapshot(), host_info);
    json_response(StatusCode::OK, &snapshot)
}

fn handle_events(state: &AppState, req: &Request<Incoming>) -> Response<RespBody> {
    let after_seq = match parse_after_seq(req) {
        Ok(seq) => seq,
        Err(msg) => return json_error(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, &msg),
    };

    let subscription = state.registry.subscribe(after_seq);
    let (tx, rx) = mpsc::channel::<Result<Frame<Bytes>, Infallible>>(SSE_CHANNEL_CAPACITY);
    let shutdown_rx = state.shutdown_rx.clone();

    tokio::spawn(async move {
        pump_sse(tx, subscription, shutdown_rx).await;
    });

    let stream = ReceiverStream::new(rx);
    let body = StreamBody::new(stream).boxed();
    match Response::builder()
        .status(StatusCode::OK)
        .header(http::header::CONTENT_TYPE, "text/event-stream")
        .body(body)
    {
        Ok(response) => response,
        Err(_) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            "failed to build event stream response",
        ),
    }
}

fn parse_after_seq(req: &Request<Incoming>) -> Result<Option<u64>, String> {
    if let Some(header) = req.headers().get("last-event-id") {
        let raw = header
            .to_str()
            .map_err(|_| "invalid Last-Event-ID header".to_string())?
            .trim();
        if !raw.is_empty() {
            let seq = raw
                .parse::<u64>()
                .map_err(|_| "Last-Event-ID must be an unsigned integer".to_string())?;
            return Ok(Some(seq));
        }
    }

    if let Some(query) = req.uri().query() {
        for pair in query.split('&') {
            if let Some((key, value)) = pair.split_once('=')
                && key == "after"
                && !value.is_empty()
            {
                let seq = value
                    .parse::<u64>()
                    .map_err(|_| "after query parameter must be an unsigned integer".to_string())?;
                return Ok(Some(seq));
            }
        }
    }

    Ok(None)
}

async fn pump_sse(
    tx: mpsc::Sender<Result<Frame<Bytes>, Infallible>>,
    subscription: SubscribeResult,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let (events, mut broadcast_rx) = match subscription {
        SubscribeResult::Replay { events, rx } => (events, rx),
        SubscribeResult::ResyncRequired { current_seq, .. } => {
            let frame = format_sse_event(Some(current_seq), &ViewEvent::ResyncRequired);
            let _ = tx.send(Ok(Frame::data(Bytes::from(frame)))).await;
            return;
        }
    };

    let mut last_sent_seq = 0u64;
    for event in events {
        if event.seq > last_sent_seq {
            last_sent_seq = event.seq;
            let view_event = mapper::map_view_event(event.kind);
            let frame = format_sse_event(Some(event.seq), &view_event);
            if tx.send(Ok(Frame::data(Bytes::from(frame)))).await.is_err() {
                return;
            }
        }
    }

    let mut keepalive = tokio::time::interval(SSE_KEEPALIVE_INTERVAL);
    keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    keepalive.tick().await;

    loop {
        tokio::select! {
            biased;
            _ = tx.closed() => break,
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    let frame = format_sse_event(None, &ViewEvent::HostDisconnected);
                    let _ = tx.send(Ok(Frame::data(Bytes::from(frame)))).await;
                    break;
                }
            }
            _ = keepalive.tick() => {
                if tx.send(Ok(Frame::data(Bytes::from_static(b": keepalive\n\n")))).await.is_err() {
                    break;
                }
            }
            recv = broadcast_rx.recv() => {
                match recv {
                    Ok(event) => {
                        if event.seq > last_sent_seq {
                            last_sent_seq = event.seq;
                            let view_event = mapper::map_view_event(event.kind);
                            let frame = format_sse_event(Some(event.seq), &view_event);
                            if tx.send(Ok(Frame::data(Bytes::from(frame)))).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let frame = format_sse_event(None, &ViewEvent::ResyncRequired);
                        let _ = tx.send(Ok(Frame::data(Bytes::from(frame)))).await;
                        break;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
}

fn format_sse_event(seq: Option<u64>, event: &ViewEvent) -> String {
    let data = match serde_json::to_string(event) {
        Ok(data) => data,
        Err(_) => return String::new(),
    };
    match seq {
        Some(id) => format!("id: {id}\ndata: {data}\n\n"),
        None => format!("data: {data}\n\n"),
    }
}

fn extract_single_memory_id(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/api/memories/")?;
    if rest.is_empty() || rest.contains('/') {
        None
    } else {
        Some(rest)
    }
}

fn extract_memory_action<'a>(path: &'a str, action: &str) -> Option<&'a str> {
    let rest = path.strip_prefix("/api/memories/")?;
    let suffix = format!("/{action}");
    let id = rest.strip_suffix(&suffix)?;
    if id.is_empty() || id.contains('/') {
        None
    } else {
        Some(id)
    }
}
