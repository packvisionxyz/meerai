use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use http::HeaderMap;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use meerai_common::server_config::CloudflareAccessConfig;
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::Mutex;

use crate::auth::extract_cookie;

pub const CF_ACCESS_JWT_HEADER: &str = "cf-access-jwt-assertion";
pub const CF_AUTH_COOKIE: &str = "CF_Authorization";

const JWKS_CACHE_TTL: Duration = Duration::from_secs(15 * 60);
const JWKS_FORCE_REFRESH_COOLDOWN: Duration = Duration::from_secs(30);
const JWKS_FETCH_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudflareIdentity {
    pub email: Option<String>,
    pub subject: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudflareAuthError {
    MissingJwt,
    InvalidJwt,
    JwksUnavailable,
    EmailNotAllowed,
}

impl CloudflareAuthError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MissingJwt => "missing Cloudflare Access JWT",
            Self::InvalidJwt => "invalid Cloudflare Access JWT",
            Self::JwksUnavailable => "Cloudflare Access key set is unavailable",
            Self::EmailNotAllowed => "Cloudflare Access identity is not authorized",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
struct JwkKey {
    kid: Option<String>,
    kty: Option<String>,
    n: Option<String>,
    e: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JwkSet {
    keys: Vec<JwkKey>,
}

#[derive(Default)]
struct JwksState {
    cached: Option<(Instant, Vec<JwkKey>)>,
    last_forced_refresh: Option<Instant>,
}

#[derive(Clone)]
pub struct CloudflareAccessVerifier {
    issuer: String,
    audience: String,
    certs_url: String,
    allowed_emails: Vec<String>,
    client: reqwest::Client,
    jwks: Arc<Mutex<JwksState>>,
}

impl std::fmt::Debug for CloudflareAccessVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloudflareAccessVerifier")
            .field("issuer", &self.issuer)
            .field("audience", &self.audience)
            .field("certs_url", &self.certs_url)
            .field("allowed_emails_count", &self.allowed_emails.len())
            .finish_non_exhaustive()
    }
}

impl CloudflareAccessVerifier {
    pub fn new(
        config: &CloudflareAccessConfig,
        certs_url_override: Option<String>,
    ) -> Result<Self> {
        config.validate()?;
        let issuer = config.issuer()?;
        let is_override = certs_url_override.is_some();
        let certs_url = match certs_url_override {
            Some(url) => url,
            None => config.certs_url()?,
        };
        let allowed_emails = config.normalized_allowed_emails()?;
        let mut builder = reqwest::Client::builder().timeout(JWKS_FETCH_TIMEOUT);
        if is_override {
            builder = builder.no_proxy();
        }
        let client = builder
            .build()
            .context("failed to build Cloudflare JWKS HTTP client")?;
        Ok(Self {
            issuer,
            audience: config.audience.trim().to_string(),
            certs_url,
            allowed_emails,
            client,
            jwks: Arc::new(Mutex::new(JwksState::default())),
        })
    }

    pub fn has_jwt(headers: &HeaderMap) -> bool {
        headers.get(CF_ACCESS_JWT_HEADER).is_some()
            || extract_cookie(headers, CF_AUTH_COOKIE).is_some()
    }

    pub async fn verify(
        &self,
        headers: &HeaderMap,
    ) -> std::result::Result<CloudflareIdentity, CloudflareAuthError> {
        let token = extract_jwt_token(headers)?;
        let header = decode_header(token).map_err(|_| CloudflareAuthError::InvalidJwt)?;
        if header.alg != Algorithm::RS256 {
            return Err(CloudflareAuthError::InvalidJwt);
        }

        let mut keys = self.load_jwks(false).await?;
        if let Some(kid) = header.kid.as_deref()
            && find_rsa_key(&keys, kid).is_none()
        {
            keys = self.load_jwks(true).await?;
        }

        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[self.audience.as_str()]);
        validation.set_issuer(&[self.issuer.as_str()]);
        validation.set_required_spec_claims(&["exp", "iss", "aud"]);
        validation.validate_exp = true;

        let claims = match header.kid.as_deref() {
            Some(kid) => {
                let key = find_rsa_key(&keys, kid).ok_or(CloudflareAuthError::InvalidJwt)?;
                decode::<Value>(token, &key, &validation)
                    .map_err(|_| CloudflareAuthError::InvalidJwt)?
                    .claims
            }
            None => {
                let mut decoded = None;
                for jwk in &keys {
                    let Some(key) = rsa_decoding_key(jwk) else {
                        continue;
                    };
                    if let Ok(token_data) = decode::<Value>(token, &key, &validation) {
                        decoded = Some(token_data.claims);
                        break;
                    }
                }
                decoded.ok_or(CloudflareAuthError::InvalidJwt)?
            }
        };

        let email = claims
            .get("email")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        let subject = claims
            .get("sub")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        if !self.allowed_emails.is_empty() {
            let Some(ref actual_email) = email else {
                return Err(CloudflareAuthError::EmailNotAllowed);
            };
            if !self
                .allowed_emails
                .iter()
                .any(|allowed| allowed == actual_email)
            {
                return Err(CloudflareAuthError::EmailNotAllowed);
            }
        }

        Ok(CloudflareIdentity { email, subject })
    }

    async fn load_jwks(
        &self,
        force: bool,
    ) -> std::result::Result<Vec<JwkKey>, CloudflareAuthError> {
        let mut guard = self.jwks.lock().await;
        if !force
            && let Some((fetched_at, keys)) = guard.cached.as_ref()
            && fetched_at.elapsed() < JWKS_CACHE_TTL
        {
            return Ok(keys.clone());
        }
        if force
            && let Some(last) = guard.last_forced_refresh
            && last.elapsed() < JWKS_FORCE_REFRESH_COOLDOWN
            && let Some((fetched_at, keys)) = guard.cached.as_ref()
            && fetched_at.elapsed() < JWKS_CACHE_TTL
        {
            return Ok(keys.clone());
        }

        if force {
            guard.last_forced_refresh = Some(Instant::now());
        }

        let resp = match self.client.get(&self.certs_url).send().await {
            Ok(resp) => resp,
            Err(_) => return Err(CloudflareAuthError::JwksUnavailable),
        };
        if !resp.status().is_success() {
            return Err(CloudflareAuthError::JwksUnavailable);
        }
        let Ok(parsed) = resp.json::<JwkSet>().await else {
            return Err(CloudflareAuthError::JwksUnavailable);
        };
        if parsed.keys.is_empty() {
            return Err(CloudflareAuthError::JwksUnavailable);
        }
        guard.cached = Some((Instant::now(), parsed.keys.clone()));
        Ok(parsed.keys)
    }
}

fn extract_jwt_token(headers: &HeaderMap) -> std::result::Result<&str, CloudflareAuthError> {
    let mut values = headers.get_all(CF_ACCESS_JWT_HEADER).iter();
    if let Some(first) = values.next() {
        if values.next().is_some() {
            return Err(CloudflareAuthError::InvalidJwt);
        }
        let raw = first
            .to_str()
            .map_err(|_| CloudflareAuthError::InvalidJwt)?
            .trim();
        if raw.is_empty() {
            return Err(CloudflareAuthError::InvalidJwt);
        }
        return Ok(raw);
    }

    extract_cookie(headers, CF_AUTH_COOKIE).ok_or(CloudflareAuthError::MissingJwt)
}

fn rsa_decoding_key(jwk: &JwkKey) -> Option<DecodingKey> {
    if let Some(kty) = jwk.kty.as_deref()
        && kty != "RSA"
    {
        return None;
    }
    let (Some(n), Some(e)) = (jwk.n.as_deref(), jwk.e.as_deref()) else {
        return None;
    };
    DecodingKey::from_rsa_components(n, e).ok()
}

fn find_rsa_key(keys: &[JwkKey], kid: &str) -> Option<DecodingKey> {
    keys.iter()
        .find(|key| key.kid.as_deref() == Some(kid))
        .and_then(rsa_decoding_key)
}
