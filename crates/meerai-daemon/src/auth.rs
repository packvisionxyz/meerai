use std::fmt;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use http::{HeaderMap, HeaderValue, Method};
use meerai_common::server_config::{ExposureMode, PublicOrigin};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use thiserror::Error;

pub const BASIC_USERNAME: &str = "meerai";
pub const DEFAULT_SERVE_PORT: u16 = 28860;
pub const DEFAULT_SERVE_SECRET: &str = "12345678";
pub const MIN_SECRET_CHARS: usize = 8;
pub const WWW_AUTHENTICATE_VALUE: &str = "Basic realm=\"meerai\", charset=\"UTF-8\"";
pub const SESSION_COOKIE_NAME: &str = "meerai_session";

const GENERATED_SECRET_BYTES: usize = 24;
const SESSION_TOKEN_BYTES: usize = 32;
const SESSION_COOKIE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_SESSION_COOKIES: usize = 64;
const BOOTSTRAP_TOKEN_TTL: Duration = Duration::from_secs(60);
const MAX_BOOTSTRAP_TOKENS: usize = 16;
const BACKOFF_BASE_MS: u64 = 50;
const BACKOFF_MAX_MS: u64 = 1_000;
const BACKOFF_MAX_SHIFT: u32 = 5;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SecretError {
    #[error("serve secret must be at least {MIN_SECRET_CHARS} characters")]
    TooShort,
    #[error("serve secret must not be empty or contain control characters")]
    InvalidCharacters,
    #[error("default serve secret is not allowed for bearer API tokens")]
    DefaultSecretNotAllowed,
    #[error("failed to generate random secret from OS CSPRNG")]
    RandomUnavailable,
}

#[derive(Clone)]
pub struct BearerToken {
    hash: [u8; 32],
}

impl BearerToken {
    pub fn from_raw(raw: &str) -> Result<Self, SecretError> {
        let secret = ServeSecret::validate(raw)?;
        if ct_str_eq(secret.expose(), DEFAULT_SERVE_SECRET) {
            return Err(SecretError::DefaultSecretNotAllowed);
        }
        Ok(Self {
            hash: hash_token(secret.expose()),
        })
    }

    pub fn verify(&self, candidate: &str) -> bool {
        let candidate_hash = hash_token(candidate);
        bool::from(self.hash.ct_eq(&candidate_hash))
    }
}

impl fmt::Debug for BearerToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BearerToken([REDACTED])")
    }
}

#[derive(Clone)]
pub struct ServeSecret {
    inner: String,
}

impl ServeSecret {
    pub fn validate(raw: impl Into<String>) -> Result<Self, SecretError> {
        let raw = raw.into();
        if raw.chars().count() < MIN_SECRET_CHARS {
            return Err(SecretError::TooShort);
        }
        if raw.trim().is_empty() || raw.chars().any(char::is_control) {
            return Err(SecretError::InvalidCharacters);
        }
        Ok(Self { inner: raw })
    }

    pub fn generate() -> Result<Self, SecretError> {
        let mut bytes = [0u8; GENERATED_SECRET_BYTES];
        getrandom::fill(&mut bytes).map_err(|_| SecretError::RandomUnavailable)?;
        Ok(Self {
            inner: URL_SAFE_NO_PAD.encode(bytes),
        })
    }

    pub fn expose(&self) -> &str {
        &self.inner
    }
}

impl fmt::Debug for ServeSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ServeSecret([REDACTED])")
    }
}

#[derive(Clone, Debug, Default)]
pub enum ServeAuth {
    #[default]
    None,
    Basic {
        username: Option<String>,
        secret: Option<ServeSecret>,
    },
}

impl ServeAuth {
    pub fn from_parts(username: Option<String>, secret: Option<ServeSecret>) -> Self {
        let username = username
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());
        if username.is_none() && secret.is_none() {
            Self::None
        } else {
            Self::Basic { username, secret }
        }
    }

    pub fn is_enabled(&self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn is_default_secret(&self) -> bool {
        match self {
            Self::None => false,
            Self::Basic {
                secret: Some(secret),
                ..
            } => ct_str_eq(secret.expose(), DEFAULT_SERVE_SECRET),
            Self::Basic { secret: None, .. } => false,
        }
    }

    pub fn verify_credentials(
        &self,
        username: Option<&str>,
        secret: &str,
    ) -> Result<(), AuthFailureReason> {
        let Self::Basic {
            username: expected_user,
            secret: expected_secret,
        } = self
        else {
            return Ok(());
        };

        let user_ok = match (expected_user.as_deref(), username) {
            (Some(expected), Some(actual)) => ct_str_eq(actual, expected),
            (Some(_), None) => false,
            (None, _) => true,
        };
        let secret_ok = match expected_secret.as_ref() {
            Some(expected) => ct_str_eq(secret, expected.expose()),
            None => ct_str_eq(secret, ""),
        };
        if user_ok & secret_ok {
            Ok(())
        } else {
            Err(AuthFailureReason::InvalidCredentials)
        }
    }
}

#[derive(Debug, Default)]
pub struct AuthBackoff {
    failures: Mutex<u32>,
}

impl AuthBackoff {
    pub fn new() -> Self {
        Self {
            failures: Mutex::new(0),
        }
    }

    pub fn record_failure(&self) -> Duration {
        let Ok(mut guard) = self.failures.lock() else {
            return backoff_duration(u32::MAX);
        };
        *guard = guard.saturating_add(1);
        backoff_duration(*guard)
    }

    pub fn reset(&self) {
        let Ok(mut guard) = self.failures.lock() else {
            return;
        };
        *guard = 0;
    }
}

fn backoff_duration(failures: u32) -> Duration {
    if failures == 0 {
        return Duration::ZERO;
    }
    let exp = failures.saturating_sub(1).min(BACKOFF_MAX_SHIFT);
    let ms = BACKOFF_BASE_MS
        .saturating_mul(1u64 << exp)
        .min(BACKOFF_MAX_MS);
    Duration::from_millis(ms)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthFailureReason {
    MissingHeader,
    InvalidScheme,
    InvalidBase64,
    InvalidUtf8,
    MissingSeparator,
    InvalidCredentials,
}

impl AuthFailureReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MissingHeader => "missing Authorization header",
            Self::InvalidScheme => "invalid Authorization scheme",
            Self::InvalidBase64 => "invalid Basic auth base64",
            Self::InvalidUtf8 => "invalid Basic auth UTF-8",
            Self::MissingSeparator => "invalid Basic auth format",
            Self::InvalidCredentials => "invalid Basic auth credentials",
        }
    }
}

pub fn has_bearer_auth(headers: &HeaderMap) -> bool {
    headers
        .get_all(http::header::AUTHORIZATION)
        .iter()
        .any(|h| {
            h.to_str()
                .ok()
                .and_then(|raw| raw.split_once(' '))
                .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        })
}

pub fn verify_bearer_auth(
    headers: &HeaderMap,
    expected: &BearerToken,
) -> Result<(), AuthFailureReason> {
    let mut values = headers.get_all(http::header::AUTHORIZATION).iter();
    let Some(header) = values.next() else {
        return Err(AuthFailureReason::MissingHeader);
    };
    if values.next().is_some() {
        return Err(AuthFailureReason::InvalidScheme);
    }
    let Ok(raw) = header.to_str() else {
        return Err(AuthFailureReason::InvalidScheme);
    };
    let Some((scheme, token)) = raw.split_once(' ') else {
        return Err(AuthFailureReason::InvalidScheme);
    };
    if !scheme.eq_ignore_ascii_case("bearer") {
        return Err(AuthFailureReason::InvalidScheme);
    }
    let token = token.trim();
    if token.is_empty() || !expected.verify(token) {
        return Err(AuthFailureReason::InvalidCredentials);
    }
    Ok(())
}

pub fn verify_basic_auth(
    headers: &HeaderMap,
    expected: &ServeAuth,
) -> Result<(), AuthFailureReason> {
    if !expected.is_enabled() {
        return Ok(());
    }

    let mut values = headers.get_all(http::header::AUTHORIZATION).iter();
    let Some(header) = values.next() else {
        return Err(AuthFailureReason::MissingHeader);
    };
    if values.next().is_some() {
        return Err(AuthFailureReason::InvalidScheme);
    }
    let Ok(raw) = header.to_str() else {
        return Err(AuthFailureReason::InvalidScheme);
    };
    let Some((scheme, encoded)) = raw.split_once(' ') else {
        return Err(AuthFailureReason::InvalidScheme);
    };
    if !scheme.eq_ignore_ascii_case("basic") {
        return Err(AuthFailureReason::InvalidScheme);
    }
    let Ok(decoded) = STANDARD.decode(encoded.trim()) else {
        return Err(AuthFailureReason::InvalidBase64);
    };
    let Ok(creds) = std::str::from_utf8(&decoded) else {
        return Err(AuthFailureReason::InvalidUtf8);
    };
    let Some((user, secret)) = creds.split_once(':') else {
        return Err(AuthFailureReason::MissingSeparator);
    };

    expected.verify_credentials(Some(user), secret)
}

pub fn extract_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    for header in headers.get_all(http::header::COOKIE) {
        let Ok(raw) = header.to_str() else {
            continue;
        };
        for part in raw.split(';') {
            let trimmed = part.trim();
            let Some((k, v)) = trimmed.split_once('=') else {
                continue;
            };
            if k.trim() == name {
                let value = v.trim();
                if !value.is_empty() {
                    return Some(value);
                }
            }
        }
    }
    None
}

#[derive(Debug, Default)]
pub struct SessionCookieStore {
    entries: Mutex<Vec<([u8; 32], Instant)>>,
}

impl SessionCookieStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn issue(&self) -> Result<String, SecretError> {
        let mut bytes = [0u8; SESSION_TOKEN_BYTES];
        getrandom::fill(&mut bytes).map_err(|_| SecretError::RandomUnavailable)?;
        let token = URL_SAFE_NO_PAD.encode(bytes);
        let hash = hash_token(&token);
        let now = Instant::now();
        let expires_at = now + SESSION_COOKIE_TTL;
        if let Ok(mut guard) = self.entries.lock() {
            guard.retain(|(_, exp)| *exp > now);
            while guard.len() >= MAX_SESSION_COOKIES {
                guard.remove(0);
            }
            guard.push((hash, expires_at));
        }
        Ok(token)
    }

    pub fn verify_headers(&self, headers: &HeaderMap) -> bool {
        let Some(token) = extract_cookie(headers, SESSION_COOKIE_NAME) else {
            return false;
        };
        self.verify_token(token)
    }

    pub fn verify_token(&self, token: &str) -> bool {
        let hash = hash_token(token);
        let now = Instant::now();
        let Ok(mut guard) = self.entries.lock() else {
            return false;
        };
        guard.retain(|(_, exp)| *exp > now);
        guard
            .iter()
            .any(|(stored, _)| bool::from(stored.ct_eq(&hash)))
    }

    pub fn revoke_headers(&self, headers: &HeaderMap) {
        let Some(token) = extract_cookie(headers, SESSION_COOKIE_NAME) else {
            return;
        };
        let hash = hash_token(token);
        if let Ok(mut guard) = self.entries.lock() {
            guard.retain(|(stored, _)| !bool::from(stored.ct_eq(&hash)));
        }
    }
}

#[derive(Debug, Default)]
pub struct BootstrapTokenStore {
    entries: Mutex<Vec<([u8; 32], Instant)>>,
}

impl BootstrapTokenStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn issue(&self) -> Result<String, SecretError> {
        let mut bytes = [0u8; GENERATED_SECRET_BYTES];
        getrandom::fill(&mut bytes).map_err(|_| SecretError::RandomUnavailable)?;
        let token = URL_SAFE_NO_PAD.encode(bytes);
        let hash = hash_token(&token);
        let now = Instant::now();
        let expires_at = now + BOOTSTRAP_TOKEN_TTL;
        if let Ok(mut guard) = self.entries.lock() {
            guard.retain(|(_, exp)| *exp > now);
            while guard.len() >= MAX_BOOTSTRAP_TOKENS {
                guard.remove(0);
            }
            guard.push((hash, expires_at));
        }
        Ok(token)
    }

    pub fn consume(&self, token: &str) -> bool {
        let hash = hash_token(token);
        let now = Instant::now();
        let Ok(mut guard) = self.entries.lock() else {
            return false;
        };
        guard.retain(|(_, exp)| *exp > now);
        if let Some(pos) = guard
            .iter()
            .position(|(stored, _)| bool::from(stored.ct_eq(&hash)))
        {
            guard.remove(pos);
            true
        } else {
            false
        }
    }
}

fn hash_token(token: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hasher.finalize().into()
}

pub fn issue_session_cookie_header(token: &str, secure: bool) -> String {
    let max_age = SESSION_COOKIE_TTL.as_secs();
    if secure {
        format!(
            "{SESSION_COOKIE_NAME}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}; Secure"
        )
    } else {
        format!("{SESSION_COOKIE_NAME}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}")
    }
}

pub fn clear_session_cookie_header(secure: bool) -> String {
    if secure {
        format!("{SESSION_COOKIE_NAME}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0; Secure")
    } else {
        format!("{SESSION_COOKIE_NAME}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0")
    }
}

fn ct_str_eq(a: &str, b: &str) -> bool {
    bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestCheckError {
    MissingHost,
    MultipleHost,
    DisallowedHost,
    MissingOrigin,
    DisallowedOrigin,
    MissingContentType,
    UnsupportedContentType,
}

impl RequestCheckError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MissingHost => "missing Host header",
            Self::MultipleHost => "multiple Host headers",
            Self::DisallowedHost => "disallowed Host header",
            Self::MissingOrigin => "missing Origin header",
            Self::DisallowedOrigin => "disallowed Origin header",
            Self::MissingContentType => "missing Content-Type header",
            Self::UnsupportedContentType => "Content-Type must be application/json",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedOrigin {
    pub host: String,
    pub origin: String,
    pub is_loopback: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OriginPolicy {
    pub allow_loopback: bool,
    pub port: u16,
    pub public_origins: Vec<PublicOrigin>,
    pub cors_allowed_origins: Vec<PublicOrigin>,
}

impl OriginPolicy {
    pub fn loopback(port: u16) -> Self {
        Self {
            allow_loopback: true,
            port,
            public_origins: Vec::new(),
            cors_allowed_origins: Vec::new(),
        }
    }

    pub fn for_exposure(
        exposure: ExposureMode,
        port: u16,
        bind_addr: IpAddr,
        public_origins: Vec<PublicOrigin>,
    ) -> Self {
        let allow_loopback = exposure != ExposureMode::RemoteServer || bind_addr.is_loopback();
        Self {
            allow_loopback,
            port,
            public_origins,
            cors_allowed_origins: Vec::new(),
        }
    }

    pub fn with_cors_allowed_origins(mut self, origins: Vec<PublicOrigin>) -> Self {
        self.cors_allowed_origins = origins;
        self
    }

    pub fn match_cors_origin(
        &self,
        headers: &HeaderMap,
        validated: &ValidatedOrigin,
    ) -> Result<Option<String>, RequestCheckError> {
        if self.cors_allowed_origins.is_empty() {
            return Ok(None);
        }
        let mut origins = headers.get_all(http::header::ORIGIN).iter();
        let Some(origin) = origins.next() else {
            return Ok(None);
        };
        if origins.next().is_some() {
            return Err(RequestCheckError::DisallowedOrigin);
        }
        let Ok(origin_str) = origin.to_str() else {
            return Err(RequestCheckError::DisallowedOrigin);
        };
        let trimmed = origin_str.trim();
        if trimmed.eq_ignore_ascii_case(&validated.origin) {
            return Ok(None);
        }
        if let Some(allowed) = self
            .cors_allowed_origins
            .iter()
            .find(|entry| trimmed.eq_ignore_ascii_case(entry.as_str()))
        {
            return Ok(Some(allowed.as_str().to_string()));
        }
        Err(RequestCheckError::DisallowedOrigin)
    }
}

pub fn validate_host_with_policy(
    headers: &HeaderMap,
    policy: &OriginPolicy,
) -> Result<ValidatedOrigin, RequestCheckError> {
    let mut values = headers.get_all(http::header::HOST).iter();
    let Some(header) = values.next() else {
        return Err(RequestCheckError::MissingHost);
    };
    if values.next().is_some() {
        return Err(RequestCheckError::MultipleHost);
    }
    let Ok(host) = header.to_str() else {
        return Err(RequestCheckError::DisallowedHost);
    };
    let host = host.trim();

    if policy.allow_loopback {
        let expected_ip = format!("127.0.0.1:{}", policy.port);
        let expected_local = format!("localhost:{}", policy.port);
        if host == expected_ip {
            return Ok(ValidatedOrigin {
                origin: format!("http://{expected_ip}"),
                host: expected_ip,
                is_loopback: true,
            });
        }
        if host.eq_ignore_ascii_case(&expected_local) {
            return Ok(ValidatedOrigin {
                origin: format!("http://{expected_local}"),
                host: expected_local,
                is_loopback: true,
            });
        }
    }

    for public_origin in &policy.public_origins {
        if public_origin.matches_host(host) {
            return Ok(ValidatedOrigin {
                host: host.to_string(),
                origin: public_origin.as_str().to_string(),
                is_loopback: false,
            });
        }
    }

    Err(RequestCheckError::DisallowedHost)
}

pub fn validate_host(headers: &HeaderMap, port: u16) -> Result<String, RequestCheckError> {
    validate_host_with_policy(headers, &OriginPolicy::loopback(port)).map(|v| v.host)
}

pub fn is_state_changing(method: &Method) -> bool {
    matches!(
        method,
        &Method::POST | &Method::PUT | &Method::PATCH | &Method::DELETE
    )
}

pub fn validate_state_changing(
    headers: &HeaderMap,
    validated_host: &str,
) -> Result<(), RequestCheckError> {
    validate_state_changing_with_method(headers, validated_host, &Method::POST)
}

pub fn validate_state_changing_with_method(
    headers: &HeaderMap,
    validated_host: &str,
    method: &Method,
) -> Result<(), RequestCheckError> {
    let validated = ValidatedOrigin {
        host: validated_host.to_string(),
        origin: format!("http://{validated_host}"),
        is_loopback: true,
    };
    validate_state_changing_for_origin(headers, &validated, method)
}

pub fn validate_state_changing_for_origin(
    headers: &HeaderMap,
    validated: &ValidatedOrigin,
    method: &Method,
) -> Result<(), RequestCheckError> {
    let policy = OriginPolicy::loopback(0);
    validate_state_changing_for_policy(headers, validated, &policy, method)
}

pub fn validate_state_changing_for_policy(
    headers: &HeaderMap,
    validated: &ValidatedOrigin,
    policy: &OriginPolicy,
    method: &Method,
) -> Result<(), RequestCheckError> {
    let mut origins = headers.get_all(http::header::ORIGIN).iter();
    let Some(origin) = origins.next() else {
        return Err(RequestCheckError::MissingOrigin);
    };
    if origins.next().is_some() {
        return Err(RequestCheckError::DisallowedOrigin);
    }
    let Ok(origin_str) = origin.to_str() else {
        return Err(RequestCheckError::DisallowedOrigin);
    };
    let trimmed = origin_str.trim();
    let origin_allowed = trimmed.eq_ignore_ascii_case(&validated.origin)
        || policy
            .cors_allowed_origins
            .iter()
            .any(|allowed| trimmed.eq_ignore_ascii_case(allowed.as_str()));
    if !origin_allowed {
        return Err(RequestCheckError::DisallowedOrigin);
    }

    if !method_expects_json_body(method) {
        return Ok(());
    }

    let mut content_types = headers.get_all(http::header::CONTENT_TYPE).iter();
    let Some(content_type) = content_types.next() else {
        return Err(RequestCheckError::MissingContentType);
    };
    if content_types.next().is_some() {
        return Err(RequestCheckError::UnsupportedContentType);
    }
    if !is_json_content_type(content_type) {
        return Err(RequestCheckError::UnsupportedContentType);
    }
    Ok(())
}

pub fn validate_optional_origin_for_policy(
    headers: &HeaderMap,
    validated: &ValidatedOrigin,
    policy: &OriginPolicy,
) -> Result<(), RequestCheckError> {
    let mut origins = headers.get_all(http::header::ORIGIN).iter();
    let Some(origin) = origins.next() else {
        return Ok(());
    };
    if origins.next().is_some() {
        return Err(RequestCheckError::DisallowedOrigin);
    }
    let Ok(origin_str) = origin.to_str() else {
        return Err(RequestCheckError::DisallowedOrigin);
    };
    let trimmed = origin_str.trim();
    let origin_allowed = trimmed.eq_ignore_ascii_case(&validated.origin)
        || policy
            .cors_allowed_origins
            .iter()
            .any(|allowed| trimmed.eq_ignore_ascii_case(allowed.as_str()));
    if !origin_allowed {
        return Err(RequestCheckError::DisallowedOrigin);
    }
    Ok(())
}

pub fn validate_mcp_request_for_policy(
    headers: &HeaderMap,
    validated: &ValidatedOrigin,
    policy: &OriginPolicy,
    method: &Method,
) -> Result<(), RequestCheckError> {
    validate_optional_origin_for_policy(headers, validated, policy)?;
    if *method == Method::POST {
        let mut content_types = headers.get_all(http::header::CONTENT_TYPE).iter();
        let Some(content_type) = content_types.next() else {
            return Err(RequestCheckError::MissingContentType);
        };
        if content_types.next().is_some() {
            return Err(RequestCheckError::UnsupportedContentType);
        }
        if !is_json_content_type(content_type) {
            return Err(RequestCheckError::UnsupportedContentType);
        }
    }
    Ok(())
}

pub fn method_expects_json_body(method: &Method) -> bool {
    matches!(method, &Method::POST | &Method::PUT | &Method::PATCH)
}

fn is_json_content_type(value: &HeaderValue) -> bool {
    let Ok(raw) = value.to_str() else {
        return false;
    };
    let media_type = raw.split(';').next().unwrap_or("").trim();
    media_type.eq_ignore_ascii_case("application/json")
}

pub fn log_rejection(method: &Method, path: &str, reason: &str) {
    use std::io::Write;
    let _ = writeln!(
        std::io::stderr(),
        "meerai-daemon rejected {method} {path}: {reason}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_validation_and_redacted_debug() {
        assert_eq!(
            ServeSecret::validate("short").unwrap_err(),
            SecretError::TooShort
        );
        assert_eq!(
            ServeSecret::validate("7-chars").unwrap_err(),
            SecretError::TooShort
        );
        assert_eq!(
            ServeSecret::validate("        ").unwrap_err(),
            SecretError::InvalidCharacters
        );
        assert_eq!(
            ServeSecret::validate("secret-with-line\nbreak").unwrap_err(),
            SecretError::InvalidCharacters
        );

        let raw = "01234567";
        let secret = ServeSecret::validate(raw).unwrap();
        assert_eq!(secret.expose(), raw);
        let debug = format!("{secret:?}");
        assert_eq!(debug, "ServeSecret([REDACTED])");
        assert!(!debug.contains(raw));

        let generated = ServeSecret::generate().unwrap();
        assert!(generated.expose().len() >= 32);
        assert!(!format!("{generated:?}").contains(generated.expose()));
    }

    #[test]
    fn bearer_token_hashes_redacts_and_rejects_weak_or_default() {
        assert_eq!(
            BearerToken::from_raw("short").unwrap_err(),
            SecretError::TooShort
        );
        assert_eq!(
            BearerToken::from_raw(DEFAULT_SERVE_SECRET).unwrap_err(),
            SecretError::DefaultSecretNotAllowed
        );
        let raw = "strong-api-token-12345";
        let token = BearerToken::from_raw(raw).unwrap();
        assert_eq!(format!("{token:?}"), "BearerToken([REDACTED])");
        assert!(token.verify(raw));
        assert!(!token.verify("wrong-api-token-12345"));

        let mut headers = HeaderMap::new();
        assert!(!has_bearer_auth(&headers));
        headers.insert(
            http::header::AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {raw}")).unwrap(),
        );
        assert!(has_bearer_auth(&headers));
        assert_eq!(verify_bearer_auth(&headers, &token), Ok(()));

        headers.insert(
            http::header::AUTHORIZATION,
            HeaderValue::from_static("Bearer wrong-api-token"),
        );
        assert_eq!(
            verify_bearer_auth(&headers, &token),
            Err(AuthFailureReason::InvalidCredentials)
        );
    }

    #[test]
    fn match_cors_origin_allows_only_listed_cross_origins() {
        let policy = OriginPolicy::for_exposure(
            ExposureMode::LocalTunnel,
            28860,
            IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
            vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
        )
        .with_cors_allowed_origins(vec![
            PublicOrigin::parse("https://remote.example.com").unwrap(),
        ]);
        let validated = ValidatedOrigin {
            host: "hub.example.com".to_string(),
            origin: "https://hub.example.com".to_string(),
            is_loopback: false,
        };

        let mut headers = HeaderMap::new();
        assert_eq!(policy.match_cors_origin(&headers, &validated), Ok(None));

        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("https://hub.example.com"),
        );
        assert_eq!(policy.match_cors_origin(&headers, &validated), Ok(None));

        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("https://remote.example.com"),
        );
        assert_eq!(
            policy.match_cors_origin(&headers, &validated),
            Ok(Some("https://remote.example.com".to_string()))
        );

        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("https://evil.example.com"),
        );
        assert_eq!(
            policy.match_cors_origin(&headers, &validated),
            Err(RequestCheckError::DisallowedOrigin)
        );
    }

    #[test]
    fn backoff_is_bounded_and_resets() {
        let backoff = AuthBackoff::new();
        assert_eq!(backoff.record_failure(), Duration::from_millis(50));
        assert_eq!(backoff.record_failure(), Duration::from_millis(100));
        assert_eq!(backoff.record_failure(), Duration::from_millis(200));
        assert_eq!(backoff.record_failure(), Duration::from_millis(400));
        assert_eq!(backoff.record_failure(), Duration::from_millis(800));
        assert_eq!(backoff.record_failure(), Duration::from_millis(1000));
        assert_eq!(backoff.record_failure(), Duration::from_millis(1000));
        backoff.reset();
        assert_eq!(backoff.record_failure(), Duration::from_millis(50));
    }

    #[test]
    fn basic_auth_verification_supports_optional_username_and_secret() {
        let secret = ServeSecret::validate("super-secret").unwrap();
        let auth_with_user =
            ServeAuth::from_parts(Some("meerai".to_string()), Some(secret.clone()));
        let mut headers = HeaderMap::new();
        assert_eq!(
            verify_basic_auth(&headers, &auth_with_user),
            Err(AuthFailureReason::MissingHeader)
        );
        assert_eq!(verify_basic_auth(&headers, &ServeAuth::None), Ok(()));

        let good = STANDARD.encode("meerai:super-secret");
        headers.insert(
            http::header::AUTHORIZATION,
            HeaderValue::from_str(&format!("Basic {good}")).unwrap(),
        );
        assert_eq!(verify_basic_auth(&headers, &auth_with_user), Ok(()));

        let wrong_user = STANDARD.encode("admin:super-secret");
        headers.insert(
            http::header::AUTHORIZATION,
            HeaderValue::from_str(&format!("Basic {wrong_user}")).unwrap(),
        );
        assert_eq!(
            verify_basic_auth(&headers, &auth_with_user),
            Err(AuthFailureReason::InvalidCredentials)
        );

        let secret_only = ServeAuth::from_parts(None, Some(secret));
        assert_eq!(verify_basic_auth(&headers, &secret_only), Ok(()));
        let empty_user = STANDARD.encode(":super-secret");
        headers.insert(
            http::header::AUTHORIZATION,
            HeaderValue::from_str(&format!("Basic {empty_user}")).unwrap(),
        );
        assert_eq!(verify_basic_auth(&headers, &secret_only), Ok(()));

        let wrong_secret = STANDARD.encode("meerai:wrong-secret");
        headers.insert(
            http::header::AUTHORIZATION,
            HeaderValue::from_str(&format!("Basic {wrong_secret}")).unwrap(),
        );
        assert_eq!(
            verify_basic_auth(&headers, &auth_with_user),
            Err(AuthFailureReason::InvalidCredentials)
        );
        assert_eq!(
            verify_basic_auth(&headers, &secret_only),
            Err(AuthFailureReason::InvalidCredentials)
        );
    }

    #[test]
    fn host_and_origin_validation() {
        let mut headers = HeaderMap::new();
        headers.insert(
            http::header::HOST,
            HeaderValue::from_static("127.0.0.1:4321"),
        );
        let host = validate_host(&headers, 4321).unwrap();
        assert_eq!(host, "127.0.0.1:4321");

        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:4321"),
        );
        headers.insert(
            http::header::CONTENT_TYPE,
            HeaderValue::from_static("application/json; charset=utf-8"),
        );
        assert_eq!(validate_state_changing(&headers, &host), Ok(()));

        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("http://localhost:4321"),
        );
        assert_eq!(
            validate_state_changing(&headers, &host),
            Err(RequestCheckError::DisallowedOrigin)
        );

        headers.insert(
            http::header::HOST,
            HeaderValue::from_static("evil.example:4321"),
        );
        assert_eq!(
            validate_host(&headers, 4321),
            Err(RequestCheckError::DisallowedHost)
        );
    }

    #[test]
    fn delete_without_a_body_needs_no_content_type() {
        let mut headers = HeaderMap::new();
        headers.insert(
            http::header::HOST,
            HeaderValue::from_static("127.0.0.1:4321"),
        );
        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:4321"),
        );
        let host = validate_host(&headers, 4321).unwrap();

        assert_eq!(
            validate_state_changing_with_method(&headers, &host, &Method::DELETE),
            Ok(()),
            "a body-less DELETE must not require Content-Type"
        );
        assert_eq!(
            validate_state_changing_with_method(&headers, &host, &Method::POST),
            Err(RequestCheckError::MissingContentType),
            "a POST with a body still requires Content-Type"
        );
        assert_eq!(
            validate_state_changing_with_method(&headers, &host, &Method::PUT),
            Err(RequestCheckError::MissingContentType)
        );
        assert_eq!(
            validate_state_changing_with_method(&headers, &host, &Method::PATCH),
            Err(RequestCheckError::MissingContentType)
        );

        headers.insert(
            http::header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain"),
        );
        assert_eq!(
            validate_state_changing_with_method(&headers, &host, &Method::DELETE),
            Ok(()),
            "DELETE ignores Content-Type entirely"
        );
        assert_eq!(
            validate_state_changing_with_method(&headers, &host, &Method::POST),
            Err(RequestCheckError::UnsupportedContentType)
        );
    }

    #[test]
    fn public_origin_policy_allows_https_and_blocks_downgrades() {
        let origin = PublicOrigin::parse("https://hub.example.com").unwrap();
        let policy = OriginPolicy::for_exposure(
            ExposureMode::LocalTunnel,
            28860,
            std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
            vec![origin],
        );

        let mut headers = HeaderMap::new();
        headers.insert(
            http::header::HOST,
            HeaderValue::from_static("hub.example.com"),
        );
        let validated = validate_host_with_policy(&headers, &policy).unwrap();
        assert!(!validated.is_loopback);
        assert_eq!(validated.origin, "https://hub.example.com");

        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("https://hub.example.com"),
        );
        headers.insert(
            http::header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        assert_eq!(
            validate_state_changing_for_origin(&headers, &validated, &Method::POST),
            Ok(())
        );

        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("http://hub.example.com"),
        );
        assert_eq!(
            validate_state_changing_for_origin(&headers, &validated, &Method::POST),
            Err(RequestCheckError::DisallowedOrigin)
        );

        headers.insert(
            http::header::HOST,
            HeaderValue::from_static("127.0.0.1:28860"),
        );
        let loopback = validate_host_with_policy(&headers, &policy).unwrap();
        assert!(loopback.is_loopback);

        let remote_policy = OriginPolicy::for_exposure(
            ExposureMode::RemoteServer,
            28860,
            std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED),
            vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
        );
        assert_eq!(
            validate_host_with_policy(&headers, &remote_policy),
            Err(RequestCheckError::DisallowedHost)
        );
    }

    #[test]
    fn session_cookie_and_bootstrap_token_stores() {
        let auth = ServeAuth::from_parts(
            Some(BASIC_USERNAME.to_string()),
            Some(ServeSecret::validate(DEFAULT_SERVE_SECRET).unwrap()),
        );
        assert!(auth.is_default_secret());

        let cookies = SessionCookieStore::new();
        let token = cookies.issue().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            http::header::COOKIE,
            HeaderValue::from_str(&format!("foo=bar; {SESSION_COOKIE_NAME}={token}")).unwrap(),
        );
        assert!(cookies.verify_headers(&headers));
        cookies.revoke_headers(&headers);
        assert!(!cookies.verify_headers(&headers));

        let bootstrap = BootstrapTokenStore::new();
        let one_time = bootstrap.issue().unwrap();
        assert!(bootstrap.consume(&one_time));
        assert!(!bootstrap.consume(&one_time));
    }

    #[test]
    fn mcp_origin_is_optional_but_validated_when_present() {
        let policy = OriginPolicy::loopback(28860);
        let validated = ValidatedOrigin {
            host: "127.0.0.1:28860".to_string(),
            origin: "http://127.0.0.1:28860".to_string(),
            is_loopback: true,
        };

        let mut headers = HeaderMap::new();
        headers.insert(
            http::header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        assert_eq!(
            validate_mcp_request_for_policy(&headers, &validated, &policy, &Method::POST),
            Ok(())
        );

        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:28860"),
        );
        assert_eq!(
            validate_mcp_request_for_policy(&headers, &validated, &policy, &Method::POST),
            Ok(())
        );

        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("https://evil.example"),
        );
        assert_eq!(
            validate_mcp_request_for_policy(&headers, &validated, &policy, &Method::POST),
            Err(RequestCheckError::DisallowedOrigin)
        );

        headers.append(
            http::header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:28860"),
        );
        assert_eq!(
            validate_mcp_request_for_policy(&headers, &validated, &policy, &Method::POST),
            Err(RequestCheckError::DisallowedOrigin)
        );

        let mut bad_ct = HeaderMap::new();
        bad_ct.insert(
            http::header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain"),
        );
        assert_eq!(
            validate_mcp_request_for_policy(&bad_ct, &validated, &policy, &Method::POST),
            Err(RequestCheckError::UnsupportedContentType)
        );
    }
}
