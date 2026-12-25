use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::config::McpAuthConfig;
use crate::error::{McpError, McpResult};

pub const MCP_PROTOCOL_VERSION: &str = "2026-07-28";
pub const OAUTH_CLIENT_METADATA_URL_ENV: &str = "MEERAI_MCP_OAUTH_CLIENT_METADATA_URL";
const CALLBACK_HOST: &str = "127.0.0.1";
const CALLBACK_PATH: &str = "/oauth/callback";
const OAUTH_USER_AGENT: &str = concat!("meerai/", env!("CARGO_PKG_VERSION"));
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const OAUTH_HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const CALLBACK_READ_TIMEOUT: Duration = Duration::from_secs(5);
const CALLBACK_OK_BODY: &str =
    "<html><body>meerai MCP sign-in is complete. You can close this window.</body></html>";

fn oauth_http_client(timeout: Duration) -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(OAUTH_USER_AGENT)
        .build()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolvedMcpAuth {
    pub bearer_header: Option<(String, String)>,
    pub extra_env: BTreeMap<String, String>,
}

pub type McpAuthResolver = Arc<dyn Fn(&str) -> Option<ResolvedMcpAuth> + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpAuthProbe {
    Ready,
    NeedsAuth {
        resource_metadata_url: Option<String>,
        scope: Option<String>,
        detail: String,
    },
    Unreachable(String),
}

pub async fn check_http_auth_requirement(
    url: &str,
    headers: &BTreeMap<String, String>,
    auth: Option<&ResolvedMcpAuth>,
) -> HttpAuthProbe {
    let client = match oauth_http_client(PROBE_TIMEOUT) {
        Ok(client) => client,
        Err(error) => return HttpAuthProbe::Unreachable(error.to_string()),
    };

    let probe_body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": MCP_PROTOCOL_VERSION,
                "io.modelcontextprotocol/clientInfo": {
                    "name": "meerai",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "io.modelcontextprotocol/clientCapabilities": {},
            }
        }
    })
    .to_string();

    let mut req = client
        .post(url)
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json")
        .header("MCP-Protocol-Version", MCP_PROTOCOL_VERSION)
        .header("Mcp-Method", "server/discover")
        .body(probe_body);

    for (k, v) in headers {
        if let (Ok(name), Ok(val)) = (
            http::HeaderName::from_bytes(k.as_bytes()),
            http::HeaderValue::from_str(v),
        ) {
            req = req.header(name, val);
        }
    }
    if let Some((k, v)) = auth.and_then(|a| a.bearer_header.as_ref())
        && let (Ok(name), Ok(val)) = (
            http::HeaderName::from_bytes(k.as_bytes()),
            http::HeaderValue::from_str(v),
        )
    {
        req = req.header(name, val);
    }

    let resp = match req.send().await {
        Ok(resp) => resp,
        Err(error) => return HttpAuthProbe::Unreachable(error.to_string()),
    };

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        let www_auth = resp
            .headers()
            .get(http::header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        let resource_metadata_url = extract_resource_metadata_url(www_auth);
        let scope = extract_www_auth_param(www_auth, "scope");
        let detail = if www_auth.is_empty() {
            format!("HTTP {status} from MCP endpoint")
        } else {
            format!("HTTP {status}: {www_auth}")
        };
        return HttpAuthProbe::NeedsAuth {
            resource_metadata_url,
            scope,
            detail,
        };
    }

    HttpAuthProbe::Ready
}

pub fn extract_resource_metadata_url(header_value: &str) -> Option<String> {
    extract_www_auth_param(header_value, "resource_metadata")
}

pub fn extract_www_auth_param(header_value: &str, key: &str) -> Option<String> {
    let lower = header_value.to_ascii_lowercase();
    let needle = format!("{}=", key.to_ascii_lowercase());
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find(&needle) {
        let idx = search_from + rel;
        let boundary_ok = idx == 0
            || lower.as_bytes()[idx - 1].is_ascii_whitespace()
            || lower.as_bytes()[idx - 1] == b',';
        if !boundary_ok {
            search_from = idx + needle.len();
            continue;
        }
        let rest = &header_value[idx + needle.len()..];
        let trimmed = rest.trim_start();
        if let Some(quoted) = trimmed.strip_prefix('"') {
            let end = quoted.find('"')?;
            let candidate = quoted[..end].trim();
            return (!candidate.is_empty()).then(|| candidate.to_string());
        }
        let end = trimmed
            .find(|ch: char| ch == ',' || ch.is_whitespace())
            .unwrap_or(trimmed.len());
        let candidate = trimmed[..end].trim();
        return (!candidate.is_empty()).then(|| candidate.to_string());
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthMetadata {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub registration_endpoint: Option<String>,
    pub scopes_supported: Vec<String>,
    #[serde(default)]
    pub grant_types_supported: Vec<String>,
    #[serde(default)]
    pub resource: Option<String>,
    #[serde(default)]
    pub issuer: Option<String>,
    #[serde(default)]
    pub authorization_response_iss_parameter_supported: bool,
    #[serde(default)]
    pub client_id_metadata_document_supported: bool,
}

#[derive(Debug, Deserialize)]
struct ProtectedResourceMetadata {
    #[serde(default)]
    resource: Option<String>,
    #[serde(default)]
    authorization_servers: Vec<String>,
    #[serde(default)]
    scopes_supported: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AuthServerMetadata {
    #[serde(default)]
    issuer: Option<String>,
    authorization_endpoint: Option<String>,
    token_endpoint: Option<String>,
    registration_endpoint: Option<String>,
    #[serde(default)]
    scopes_supported: Vec<String>,
    #[serde(default)]
    grant_types_supported: Vec<String>,
    #[serde(default)]
    authorization_response_iss_parameter_supported: Option<bool>,
    #[serde(default)]
    client_id_metadata_document_supported: Option<bool>,
}

fn push_unique(list: &mut Vec<String>, candidate: String) {
    if !list.iter().any(|existing| existing == &candidate) {
        list.push(candidate);
    }
}

fn uses_comma_separated_scopes(authorization_endpoint: &str) -> bool {
    let Ok(parsed) = url::Url::parse(authorization_endpoint) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    let meta_host = matches!(
        host.as_str(),
        "facebook.com" | "www.facebook.com" | "m.facebook.com" | "web.facebook.com"
    );
    meta_host && parsed.path().contains("/dialog/oauth")
}

fn supports_resource_parameter(endpoint: &str) -> bool {
    let Ok(parsed) = url::Url::parse(endpoint) else {
        return true;
    };
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    !matches!(
        host.as_str(),
        "facebook.com"
            | "www.facebook.com"
            | "m.facebook.com"
            | "web.facebook.com"
            | "graph.facebook.com"
    )
}

fn split_scope_list(raw: &str) -> Vec<String> {
    raw.split(|ch: char| ch.is_whitespace() || ch == ',')
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
        .map(str::to_string)
        .collect()
}

fn merge_requested_scopes(
    configured: &[String],
    probe_scopes: Option<&str>,
    advertised: &[String],
) -> Vec<String> {
    let mut merged = Vec::new();
    for scope in configured {
        push_unique(&mut merged, scope.trim().to_string());
    }
    if let Some(probe) = probe_scopes {
        for scope in split_scope_list(probe) {
            push_unique(&mut merged, scope);
        }
    }
    if merged.is_empty() {
        for scope in advertised {
            push_unique(&mut merged, scope.trim().to_string());
        }
    }
    merged
}

fn describe_oauth_error_body(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return "no response body".to_string();
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return trimmed.to_string();
    };
    let candidates = [
        value.get("error_description"),
        value.get("error").and_then(|v| v.get("message")),
        value.get("message"),
        value.get("error"),
    ];
    for candidate in candidates.into_iter().flatten() {
        if let Some(text) = candidate.as_str() {
            return text.to_string();
        }
    }
    trimmed.to_string()
}

fn classify_oauth_http_body(body: &str) -> String {
    let detail = describe_oauth_error_body(body);
    if detail.contains("Dynamic registration is not available") {
        return format!(
            "{detail}; this provider does not accept dynamic client registration, so set OAuth client_id (for Meta servers, the Meta app ID) in server auth settings"
        );
    }
    detail
}

fn auth_server_metadata_candidates(base: &str) -> Vec<String> {
    let trimmed = base.trim().trim_end_matches('/');
    let mut candidates = Vec::new();
    if let Ok(parsed) = url::Url::parse(trimmed)
        && let Some(host) = parsed.host_str()
    {
        let origin = format!(
            "{}://{}{}",
            parsed.scheme(),
            host,
            parsed.port().map(|p| format!(":{p}")).unwrap_or_default()
        );
        let path = parsed.path().trim_end_matches('/');
        if !path.is_empty() {
            push_unique(
                &mut candidates,
                format!("{origin}/.well-known/oauth-authorization-server{path}"),
            );
            push_unique(
                &mut candidates,
                format!("{origin}/.well-known/openid-configuration{path}"),
            );
            push_unique(
                &mut candidates,
                format!("{origin}{path}/.well-known/openid-configuration"),
            );
        }
        push_unique(
            &mut candidates,
            format!("{origin}/.well-known/oauth-authorization-server"),
        );
        push_unique(
            &mut candidates,
            format!("{origin}/.well-known/openid-configuration"),
        );
        return candidates;
    }
    push_unique(
        &mut candidates,
        format!("{trimmed}/.well-known/oauth-authorization-server"),
    );
    push_unique(
        &mut candidates,
        format!("{trimmed}/.well-known/openid-configuration"),
    );
    candidates
}

pub async fn discover_oauth_metadata(
    server_url: &str,
    resource_metadata_url: Option<&str>,
    overrides: &McpAuthConfig,
) -> McpResult<OAuthMetadata> {
    let (override_auth, override_token, override_scopes) = match overrides {
        McpAuthConfig::OAuth {
            authorization_url,
            token_url,
            scopes,
            ..
        } => (
            authorization_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            token_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            scopes.clone(),
        ),
        _ => (None, None, Vec::new()),
    };

    if let (Some(auth), Some(token)) = (&override_auth, &override_token) {
        return Ok(OAuthMetadata {
            authorization_endpoint: auth.clone(),
            token_endpoint: token.clone(),
            registration_endpoint: None,
            scopes_supported: override_scopes,
            grant_types_supported: Vec::new(),
            resource: Some(server_url.to_string()),
            issuer: None,
            authorization_response_iss_parameter_supported: false,
            client_id_metadata_document_supported: false,
        });
    }

    let client = oauth_http_client(OAUTH_HTTP_TIMEOUT)
        .map_err(|error| McpError::Transport(format!("build OAuth HTTP client: {error}")))?;

    let parsed = url::Url::parse(server_url).map_err(|error| {
        McpError::Config(format!("invalid MCP server URL '{server_url}': {error}"))
    })?;
    let origin = format!(
        "{}://{}{}",
        parsed.scheme(),
        parsed.host_str().unwrap_or_default(),
        parsed.port().map(|p| format!(":{p}")).unwrap_or_default()
    );

    let mut auth_servers = Vec::new();
    let mut resource_scopes = Vec::new();
    let mut resource_id: Option<String> = None;

    let mut prm_candidates = Vec::new();
    if let Some(explicit) = resource_metadata_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Ok(joined) = parsed.join(explicit) {
            push_unique(&mut prm_candidates, joined.to_string());
        } else {
            push_unique(&mut prm_candidates, explicit.to_string());
        }
    }
    let path = parsed.path().trim_end_matches('/');
    if !path.is_empty() {
        push_unique(
            &mut prm_candidates,
            format!("{origin}/.well-known/oauth-protected-resource{path}"),
        );
    }
    push_unique(
        &mut prm_candidates,
        format!("{origin}/.well-known/oauth-protected-resource"),
    );

    for candidate in prm_candidates {
        if let Ok(resp) = client
            .get(&candidate)
            .header(http::header::ACCEPT, "application/json")
            .send()
            .await
            && resp.status().is_success()
            && let Ok(meta) = resp.json::<ProtectedResourceMetadata>().await
        {
            if resource_id.is_none() {
                resource_id = meta
                    .resource
                    .map(|r| r.trim().to_string())
                    .filter(|r| !r.is_empty());
            }
            auth_servers.extend(meta.authorization_servers);
            resource_scopes.extend(meta.scopes_supported);
            break;
        }
    }

    push_unique(&mut auth_servers, server_url.to_string());
    push_unique(&mut auth_servers, origin);

    for base in auth_servers {
        for url in auth_server_metadata_candidates(&base) {
            if let Ok(resp) = client
                .get(&url)
                .header(http::header::ACCEPT, "application/json")
                .send()
                .await
                && resp.status().is_success()
                && let Ok(meta) = resp.json::<AuthServerMetadata>().await
                && let (Some(auth), Some(token)) = (
                    override_auth.clone().or(meta.authorization_endpoint),
                    override_token.clone().or(meta.token_endpoint),
                )
            {
                let mut scopes = if override_scopes.is_empty() {
                    meta.scopes_supported
                } else {
                    override_scopes.clone()
                };
                if scopes.is_empty() {
                    scopes = resource_scopes.clone();
                }
                let issuer = meta
                    .issuer
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty());
                return Ok(OAuthMetadata {
                    authorization_endpoint: auth,
                    token_endpoint: token,
                    registration_endpoint: meta.registration_endpoint,
                    scopes_supported: scopes,
                    grant_types_supported: meta.grant_types_supported,
                    resource: resource_id.or_else(|| Some(server_url.to_string())),
                    issuer,
                    authorization_response_iss_parameter_supported: meta
                        .authorization_response_iss_parameter_supported
                        .unwrap_or(false),
                    client_id_metadata_document_supported: meta
                        .client_id_metadata_document_supported
                        .unwrap_or(false),
                });
            }
        }
    }

    Err(McpError::Protocol(format!(
        "could not discover OAuth 2.1 authorization metadata for '{server_url}'; supply authorization_url and token_url in server auth settings"
    )))
}

#[derive(Debug, Deserialize)]
struct DynamicClientRegistrationResponse {
    client_id: String,
}

pub async fn register_dynamic_client(
    registration_endpoint: &str,
    redirect_uri: &str,
) -> McpResult<String> {
    register_dynamic_client_with_grants(registration_endpoint, redirect_uri, &[]).await
}

async fn register_dynamic_client_with_grants(
    registration_endpoint: &str,
    redirect_uri: &str,
    grant_types_supported: &[String],
) -> McpResult<String> {
    let client = oauth_http_client(OAUTH_HTTP_TIMEOUT).map_err(|error| {
        McpError::Transport(format!("build OAuth registration client: {error}"))
    })?;

    let grant_types: Vec<&str> = if !grant_types_supported.is_empty()
        && !grant_types_supported.iter().any(|g| g == "refresh_token")
    {
        vec!["authorization_code"]
    } else {
        vec!["authorization_code", "refresh_token"]
    };

    let body = serde_json::json!({
        "client_name": "meerai-hub",
        "redirect_uris": [redirect_uri],
        "grant_types": grant_types,
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });

    let resp = client
        .post(registration_endpoint)
        .header(http::header::ACCEPT, "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|error| {
            McpError::Transport(format!("OAuth client registration failed: {error}"))
        })?;

    if !resp.status().is_success() {
        let status = resp.status();
        let detail = classify_oauth_http_body(&resp.text().await.unwrap_or_default());
        if status.is_client_error() {
            return Err(McpError::Protocol(format!(
                "OAuth dynamic registration returned HTTP {status}: {detail}; configure OAuth client_id and redirect_uri in server auth settings"
            )));
        }
        return Err(McpError::Protocol(format!(
            "OAuth dynamic registration returned HTTP {status}: {detail}"
        )));
    }

    let reg = resp
        .json::<DynamicClientRegistrationResponse>()
        .await
        .map_err(|error| {
            McpError::Protocol(format!("invalid OAuth registration response: {error}"))
        })?;
    if reg.client_id.trim().is_empty() {
        return Err(McpError::Protocol(
            "OAuth registration returned empty client_id".to_string(),
        ));
    }
    Ok(reg.client_id)
}

pub struct OAuthCallbackListener {
    listeners: Vec<TcpListener>,
    callback_path: String,
}

impl OAuthCallbackListener {
    async fn accept(&self) -> McpResult<tokio::net::TcpStream> {
        match self.listeners.as_slice() {
            [first] => first
                .accept()
                .await
                .map(|(socket, _)| socket)
                .map_err(|error| McpError::Transport(format!("OAuth callback accept: {error}"))),
            [first, second, ..] => tokio::select! {
                res = first.accept() => res
                    .map(|(socket, _)| socket)
                    .map_err(|error| McpError::Transport(format!("OAuth callback accept: {error}"))),
                res = second.accept() => res
                    .map(|(socket, _)| socket)
                    .map_err(|error| McpError::Transport(format!("OAuth callback accept: {error}"))),
            },
            [] => Err(McpError::Transport(
                "OAuth callback listener has no bound sockets".to_string(),
            )),
        }
    }
}

pub struct PendingMcpOAuth {
    pub authorize_url: String,
    pub state: String,
    pub redirect_uri: String,
    pub code_verifier: String,
    pub client_id: String,
    pub token_endpoint: String,
    pub scopes: Vec<String>,
    pub resource: String,
    pub issuer: Option<String>,
    pub require_iss: bool,
    pub listener: Option<OAuthCallbackListener>,
}

pub fn validate_cimd_client_id_url(candidate: &str) -> McpResult<()> {
    let parsed = url::Url::parse(candidate).map_err(|error| {
        McpError::Config(format!("invalid CIMD client_id URL '{candidate}': {error}"))
    })?;
    if parsed.scheme() != "https" {
        return Err(McpError::Config(format!(
            "CIMD client_id URL '{candidate}' must use https"
        )));
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err(McpError::Config(format!(
            "CIMD client_id URL '{candidate}' must include a host"
        )));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(McpError::Config(format!(
            "CIMD client_id URL '{candidate}' must not contain userinfo"
        )));
    }
    if parsed.fragment().is_some() {
        return Err(McpError::Config(format!(
            "CIMD client_id URL '{candidate}' must not contain a fragment"
        )));
    }
    if parsed.path().len() <= 1 {
        return Err(McpError::Config(format!(
            "CIMD client_id URL '{candidate}' must include a non-root path"
        )));
    }
    Ok(())
}

fn is_url_client_id(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

async fn bind_oauth_redirect(
    configured_redirect_uri: Option<&str>,
) -> McpResult<(String, Option<OAuthCallbackListener>)> {
    let Some(raw) = configured_redirect_uri
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        let listener = TcpListener::bind((CALLBACK_HOST, 0))
            .await
            .map_err(|error| {
                McpError::Transport(format!("bind OAuth callback listener: {error}"))
            })?;
        let port = listener
            .local_addr()
            .map_err(|error| McpError::Transport(format!("read OAuth callback port: {error}")))?
            .port();
        let redirect_uri = format!("http://{CALLBACK_HOST}:{port}{CALLBACK_PATH}");
        return Ok((
            redirect_uri,
            Some(OAuthCallbackListener {
                listeners: vec![listener],
                callback_path: CALLBACK_PATH.to_string(),
            }),
        ));
    };

    let mut parsed = url::Url::parse(raw).map_err(|error| {
        McpError::Config(format!("invalid OAuth redirect_uri '{raw}': {error}"))
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(McpError::Config(
            "OAuth redirect_uri must use http or https".to_string(),
        ));
    }

    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    let is_loopback = parsed.scheme() == "http"
        && matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1");
    if !is_loopback {
        return Ok((raw.to_string(), None));
    }

    let requested_port = parsed.port().ok_or_else(|| {
        McpError::Config(format!(
            "loopback OAuth redirect_uri '{raw}' must include an explicit port"
        ))
    })?;
    let callback_path = if parsed.path().is_empty() {
        "/".to_string()
    } else {
        parsed.path().to_string()
    };

    let mut listeners = Vec::new();
    match host.as_str() {
        "127.0.0.1" => {
            let listener = TcpListener::bind(("127.0.0.1", requested_port))
                .await
                .map_err(|error| {
                    McpError::Transport(format!(
                        "bind OAuth callback listener on 127.0.0.1:{requested_port}: {error}"
                    ))
                })?;
            listeners.push(listener);
        }
        "[::1]" | "::1" => {
            let listener = TcpListener::bind(("::1", requested_port))
                .await
                .map_err(|error| {
                    McpError::Transport(format!(
                        "bind OAuth callback listener on [::1]:{requested_port}: {error}"
                    ))
                })?;
            listeners.push(listener);
        }
        "localhost" => {
            let v4 = TcpListener::bind(("127.0.0.1", requested_port))
                .await
                .map_err(|error| {
                    McpError::Transport(format!(
                        "bind OAuth callback listener on localhost:{requested_port}: {error}"
                    ))
                })?;
            let bound_port = v4
                .local_addr()
                .map_err(|error| McpError::Transport(format!("read OAuth callback port: {error}")))?
                .port();
            listeners.push(v4);
            if let Ok(v6) = TcpListener::bind(("::1", bound_port)).await {
                listeners.push(v6);
            }
        }
        _ => unreachable!(),
    }

    let final_redirect_uri = if requested_port == 0 {
        let actual_port = listeners[0]
            .local_addr()
            .map_err(|error| McpError::Transport(format!("read OAuth callback port: {error}")))?
            .port();
        let _ = parsed.set_port(Some(actual_port));
        parsed.to_string()
    } else {
        raw.to_string()
    };

    Ok((
        final_redirect_uri,
        Some(OAuthCallbackListener {
            listeners,
            callback_path,
        }),
    ))
}

pub async fn start_oauth_flow(
    server_url: &str,
    auth_cfg: &McpAuthConfig,
    resource_metadata_url: Option<&str>,
) -> McpResult<PendingMcpOAuth> {
    start_oauth_flow_with_probe_scopes(server_url, auth_cfg, resource_metadata_url, None).await
}

pub async fn start_oauth_flow_with_probe_scopes(
    server_url: &str,
    auth_cfg: &McpAuthConfig,
    resource_metadata_url: Option<&str>,
    probe_scopes: Option<&str>,
) -> McpResult<PendingMcpOAuth> {
    let metadata = discover_oauth_metadata(server_url, resource_metadata_url, auth_cfg).await?;
    let configured_redirect_uri = match auth_cfg {
        McpAuthConfig::OAuth {
            redirect_uri: Some(uri),
            ..
        } if !uri.trim().is_empty() => Some(uri.trim().to_string()),
        _ => None,
    };
    let (redirect_uri, listener) = bind_oauth_redirect(configured_redirect_uri.as_deref()).await?;

    let configured_client_id = match auth_cfg {
        McpAuthConfig::OAuth {
            client_id: Some(cid),
            ..
        } if !cid.trim().is_empty() => Some(cid.trim().to_string()),
        _ => None,
    };

    let env_cimd_url =
        if configured_client_id.is_none() && metadata.client_id_metadata_document_supported {
            std::env::var(OAUTH_CLIENT_METADATA_URL_ENV)
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        } else {
            None
        };

    let client_id = match configured_client_id {
        Some(cid) => {
            if is_url_client_id(&cid) {
                validate_cimd_client_id_url(&cid)?;
            }
            cid
        }
        None => match env_cimd_url {
            Some(cimd_url) => {
                validate_cimd_client_id_url(&cimd_url)?;
                cimd_url
            }
            None => match metadata.registration_endpoint.as_deref() {
                Some(reg_url) => {
                    register_dynamic_client_with_grants(
                        reg_url,
                        &redirect_uri,
                        &metadata.grant_types_supported,
                    )
                    .await?
                }
                None if metadata.client_id_metadata_document_supported => {
                    return Err(McpError::Config(format!(
                        "MCP server uses Client ID Metadata Documents (CIMD); configure an HTTPS client_id metadata document URL or set {OAUTH_CLIENT_METADATA_URL_ENV}"
                    )));
                }
                None => {
                    return Err(McpError::Config(
                        "MCP server does not support dynamic client registration; configure OAuth client_id"
                            .to_string(),
                    ));
                }
            },
        },
    };

    let configured_scopes = match auth_cfg {
        McpAuthConfig::OAuth { scopes, .. } if !scopes.is_empty() => scopes.clone(),
        _ => Vec::new(),
    };
    let scopes =
        merge_requested_scopes(&configured_scopes, probe_scopes, &metadata.scopes_supported);
    let resource = metadata
        .resource
        .filter(|r| !r.trim().is_empty())
        .unwrap_or_else(|| server_url.to_string());

    let state = random_url_token()?;
    let code_verifier = random_url_token()?;
    let code_challenge = pkce_challenge(&code_verifier);

    let mut auth_url = url::Url::parse(&metadata.authorization_endpoint).map_err(|error| {
        McpError::Protocol(format!(
            "invalid authorization_endpoint '{}': {error}",
            metadata.authorization_endpoint
        ))
    })?;
    let meta_dialect = uses_comma_separated_scopes(&metadata.authorization_endpoint);
    let send_resource = supports_resource_parameter(&metadata.authorization_endpoint);
    {
        let mut query = auth_url.query_pairs_mut();
        query.append_pair("response_type", "code");
        query.append_pair("client_id", &client_id);
        query.append_pair("redirect_uri", &redirect_uri);
        query.append_pair("state", &state);
        query.append_pair("code_challenge", &code_challenge);
        query.append_pair("code_challenge_method", "S256");
        if send_resource {
            query.append_pair("resource", &resource);
        }
        if !scopes.is_empty() {
            let separator = if meta_dialect { "," } else { " " };
            query.append_pair("scope", &scopes.join(separator));
        }
    }

    let require_iss =
        metadata.authorization_response_iss_parameter_supported && metadata.issuer.is_some();

    Ok(PendingMcpOAuth {
        authorize_url: auth_url.to_string(),
        state,
        redirect_uri,
        code_verifier,
        client_id,
        token_endpoint: metadata.token_endpoint,
        scopes,
        resource,
        issuer: metadata.issuer,
        require_iss,
        listener,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthTokenResult {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at_ms: Option<u64>,
    pub scopes: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct TokenEndpointResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
    #[serde(default)]
    scope: Option<String>,
}

pub async fn exchange_oauth_code(
    token_endpoint: &str,
    client_id: &str,
    code: &str,
    code_verifier: &str,
    redirect_uri: &str,
    default_scopes: &[String],
) -> McpResult<OAuthTokenResult> {
    exchange_oauth_code_with_resource(
        token_endpoint,
        client_id,
        code,
        code_verifier,
        redirect_uri,
        default_scopes,
        None,
    )
    .await
}

pub async fn exchange_oauth_code_with_resource(
    token_endpoint: &str,
    client_id: &str,
    code: &str,
    code_verifier: &str,
    redirect_uri: &str,
    default_scopes: &[String],
    resource: Option<&str>,
) -> McpResult<OAuthTokenResult> {
    let client = oauth_http_client(OAUTH_HTTP_TIMEOUT)
        .map_err(|error| McpError::Transport(format!("build OAuth token client: {error}")))?;

    let body = {
        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
        serializer.extend_pairs([
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", client_id),
            ("code_verifier", code_verifier),
        ]);
        if let Some(res) = resource.map(str::trim).filter(|r| !r.is_empty())
            && supports_resource_parameter(token_endpoint)
        {
            serializer.append_pair("resource", res);
        }
        serializer.finish()
    };

    let resp = client
        .post(token_endpoint)
        .header(http::header::ACCEPT, "application/json")
        .header(
            http::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body)
        .send()
        .await
        .map_err(|error| McpError::Transport(format!("OAuth token exchange failed: {error}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let detail = classify_oauth_http_body(&resp.text().await.unwrap_or_default());
        return Err(McpError::AuthRequired(format!(
            "OAuth token exchange returned HTTP {status}: {detail}"
        )));
    }

    parse_token_response(resp, default_scopes).await
}

pub async fn refresh_oauth_token(
    token_endpoint: &str,
    client_id: &str,
    refresh_token: &str,
    default_scopes: &[String],
) -> McpResult<OAuthTokenResult> {
    refresh_oauth_token_with_resource(
        token_endpoint,
        client_id,
        refresh_token,
        default_scopes,
        None,
    )
    .await
}

pub async fn refresh_oauth_token_with_resource(
    token_endpoint: &str,
    client_id: &str,
    refresh_token: &str,
    default_scopes: &[String],
    resource: Option<&str>,
) -> McpResult<OAuthTokenResult> {
    let client = oauth_http_client(OAUTH_HTTP_TIMEOUT)
        .map_err(|error| McpError::Transport(format!("build OAuth refresh client: {error}")))?;

    let body = {
        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
        serializer.extend_pairs([
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
        ]);
        if let Some(res) = resource.map(str::trim).filter(|r| !r.is_empty())
            && supports_resource_parameter(token_endpoint)
        {
            serializer.append_pair("resource", res);
        }
        serializer.finish()
    };

    let resp = client
        .post(token_endpoint)
        .header(http::header::ACCEPT, "application/json")
        .header(
            http::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body)
        .send()
        .await
        .map_err(|error| McpError::Transport(format!("OAuth token refresh failed: {error}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let detail = describe_oauth_error_body(&resp.text().await.unwrap_or_default());
        return Err(McpError::AuthRequired(format!(
            "OAuth token refresh returned HTTP {status}: {detail}"
        )));
    }

    parse_token_response(resp, default_scopes).await
}

async fn parse_token_response(
    resp: reqwest::Response,
    default_scopes: &[String],
) -> McpResult<OAuthTokenResult> {
    let payload = resp
        .json::<TokenEndpointResponse>()
        .await
        .map_err(|error| McpError::Protocol(format!("invalid OAuth token response: {error}")))?;

    if payload.access_token.trim().is_empty() {
        return Err(McpError::Protocol(
            "OAuth token response returned empty access_token".to_string(),
        ));
    }

    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let expires_at_ms = payload
        .expires_in
        .map(|secs| now_ms.saturating_add(secs.saturating_mul(1_000)));
    let scopes = payload
        .scope
        .map(|s| s.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default_scopes.to_vec());

    Ok(OAuthTokenResult {
        access_token: payload.access_token,
        refresh_token: payload.refresh_token,
        expires_at_ms,
        scopes,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthCallbackQuery {
    pub code: String,
    pub state: Option<String>,
    pub iss: Option<String>,
}

pub fn callback_input_is_bare_code(raw: &str) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty() && !trimmed.contains('?') && !trimmed.contains('=')
}

pub fn validate_oauth_callback(
    query: &OAuthCallbackQuery,
    expected_state: &str,
    expected_issuer: Option<&str>,
    require_state: bool,
    require_iss: bool,
) -> McpResult<()> {
    match query.state.as_deref() {
        Some(actual) if actual == expected_state => {}
        Some(_) => {
            return Err(McpError::Protocol(
                "OAuth callback state does not match".to_string(),
            ));
        }
        None if require_state => {
            return Err(McpError::Protocol(
                "OAuth callback is missing required state".to_string(),
            ));
        }
        None => {}
    }

    match query.iss.as_deref() {
        Some(actual_iss) => {
            if let Some(expected) = expected_issuer
                && actual_iss != expected
            {
                return Err(McpError::Protocol(format!(
                    "OAuth callback issuer mismatch: expected '{expected}', got '{actual_iss}'"
                )));
            }
        }
        None if require_iss => {
            return Err(McpError::Protocol(
                "OAuth callback is missing required iss parameter".to_string(),
            ));
        }
        None => {}
    }

    Ok(())
}

pub async fn wait_for_oauth_callback(
    listener: &OAuthCallbackListener,
    expected_state: &str,
) -> McpResult<OAuthCallbackQuery> {
    wait_for_oauth_callback_verified(listener, expected_state, None, false).await
}

pub async fn wait_for_oauth_callback_verified(
    listener: &OAuthCallbackListener,
    expected_state: &str,
    expected_issuer: Option<&str>,
    require_iss: bool,
) -> McpResult<OAuthCallbackQuery> {
    loop {
        let socket = listener.accept().await?;
        if let Some(result) = handle_callback_connection(
            socket,
            &listener.callback_path,
            expected_state,
            expected_issuer,
            require_iss,
        )
        .await
        {
            return result;
        }
    }
}

async fn handle_callback_connection<S>(
    mut socket: S,
    expected_path: &str,
    expected_state: &str,
    expected_issuer: Option<&str>,
    require_iss: bool,
) -> Option<McpResult<OAuthCallbackQuery>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut buffer = [0u8; 8192];
    let read = match tokio::time::timeout(CALLBACK_READ_TIMEOUT, socket.read(&mut buffer)).await {
        Ok(Ok(read)) => read,
        Ok(Err(_)) | Err(_) => return None,
    };
    let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
    let target = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or_default();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != expected_path {
        let body = "<html><body>Waiting for MCP OAuth callback.</body></html>";
        let reply = format!(
            "HTTP/1.1 404 Not Found\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = socket.write_all(reply.as_bytes()).await;
        let _ = socket.shutdown().await;
        return None;
    }

    let parsed = parse_oauth_callback_input(query);
    let outcome = parsed.and_then(|cb| {
        validate_oauth_callback(&cb, expected_state, expected_issuer, true, require_iss)?;
        Ok(cb)
    });

    let reply = match &outcome {
        Ok(_) => format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{CALLBACK_OK_BODY}",
            CALLBACK_OK_BODY.len()
        ),
        Err(err) => {
            let msg = err.to_string().replace('<', "&lt;").replace('>', "&gt;");
            let body = format!("<html><body>MCP sign-in failed: {msg}</body></html>");
            format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        }
    };
    let _ = socket.write_all(reply.as_bytes()).await;
    let _ = socket.shutdown().await;
    Some(outcome)
}

pub fn parse_oauth_callback_input(raw: &str) -> McpResult<OAuthCallbackQuery> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(McpError::Protocol(
            "no OAuth callback or authorization code provided".to_string(),
        ));
    }

    let query = if let Some((_, q)) = trimmed.split_once('?') {
        q
    } else if let Some(q) = trimmed.strip_prefix('?') {
        q
    } else if trimmed.contains('=') {
        trimmed
    } else {
        return Ok(OAuthCallbackQuery {
            code: trimmed.to_string(),
            state: None,
            iss: None,
        });
    };

    let params: BTreeMap<String, String> = url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect();
    if let Some(err) = params.get("error") {
        let desc = params
            .get("error_description")
            .map(String::as_str)
            .unwrap_or("access denied");
        return Err(McpError::AuthRequired(format!("{err}: {desc}")));
    }
    let code = params
        .get("code")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| McpError::Protocol("OAuth callback has no code".to_string()))?;
    Ok(OAuthCallbackQuery {
        code,
        state: params.get("state").cloned(),
        iss: params.get("iss").cloned(),
    })
}

fn random_url_token() -> McpResult<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| McpError::Transport(format!("failed to generate randomness: {error}")))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}
