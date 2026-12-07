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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use aws_lc_rs::rand::SystemRandom;
    use aws_lc_rs::rsa::{KeyPair, KeySize};
    use aws_lc_rs::signature::{KeyPair as _, RSA_PKCS1_SHA256};
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use http::{HeaderValue, header};
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn sign_rs256_jwt(keypair: &KeyPair, kid: &str, claims: &Value) -> String {
        let header = json!({
            "alg": "RS256",
            "typ": "JWT",
            "kid": kid,
        });
        let header_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&header).unwrap());
        let claims_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(claims).unwrap());
        let signing_input = format!("{header_b64}.{claims_b64}");
        let mut sig = vec![0u8; keypair.public_modulus_len()];
        keypair
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                signing_input.as_bytes(),
                &mut sig,
            )
            .unwrap();
        let sig_b64 = URL_SAFE_NO_PAD.encode(&sig);
        format!("{signing_input}.{sig_b64}")
    }

    fn jwk_json(keypair: &KeyPair, kid: &str) -> Value {
        let pub_key = keypair.public_key();
        let n = URL_SAFE_NO_PAD.encode(pub_key.modulus().big_endian_without_leading_zero());
        let e = URL_SAFE_NO_PAD.encode(pub_key.exponent().big_endian_without_leading_zero());
        json!({
            "kty": "RSA",
            "alg": "RS256",
            "use": "sig",
            "kid": kid,
            "n": n,
            "e": e,
        })
    }

    async fn spawn_jwks_server(
        keys: Arc<tokio::sync::Mutex<Vec<Value>>>,
    ) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = Arc::clone(&hits);
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let keys = Arc::clone(&keys);
                let hits = Arc::clone(&hits_clone);
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf).await;
                    hits.fetch_add(1, Ordering::SeqCst);
                    let body = serde_json::to_vec(&json!({ "keys": *keys.lock().await })).unwrap();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.write_all(&body).await;
                    let _ = stream.shutdown().await;
                });
            }
        });
        (format!("http://{addr}/cdn-cgi/access/certs"), hits)
    }

    fn future_exp(offset_secs: i64) -> i64 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        now + offset_secs
    }

    #[tokio::test]
    async fn verifies_rs256_jwt_claims_cookie_rotation_and_email_allowlist() {
        let key1 = KeyPair::generate(KeySize::Rsa2048).unwrap();
        let key2 = KeyPair::generate(KeySize::Rsa2048).unwrap();
        let keys = Arc::new(tokio::sync::Mutex::new(vec![jwk_json(&key1, "kid-1")]));
        let (certs_url, hits) = spawn_jwks_server(Arc::clone(&keys)).await;

        let cfg = CloudflareAccessConfig {
            team_domain: "example.cloudflareaccess.com".to_string(),
            audience: "aud-123".to_string(),
            allowed_emails: vec!["Alice@Example.com".to_string()],
        };
        let verifier = CloudflareAccessVerifier::new(&cfg, Some(certs_url)).unwrap();

        let valid_claims = json!({
            "iss": "https://example.cloudflareaccess.com",
            "aud": ["aud-123"],
            "sub": "user-1",
            "email": "alice@example.com",
            "exp": future_exp(300),
        });
        let jwt = sign_rs256_jwt(&key1, "kid-1", &valid_claims);

        let mut headers = HeaderMap::new();
        headers.insert(CF_ACCESS_JWT_HEADER, HeaderValue::from_str(&jwt).unwrap());
        let id = verifier.verify(&headers).await.unwrap();
        assert_eq!(id.email.as_deref(), Some("alice@example.com"));
        assert_eq!(id.subject.as_deref(), Some("user-1"));
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        let mut cookie_headers = HeaderMap::new();
        cookie_headers.insert(
            header::COOKIE,
            HeaderValue::from_str(&format!("{CF_AUTH_COOKIE}={jwt}")).unwrap(),
        );
        assert!(verifier.verify(&cookie_headers).await.is_ok());
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        let wrong_email_jwt = sign_rs256_jwt(
            &key1,
            "kid-1",
            &json!({
                "iss": "https://example.cloudflareaccess.com",
                "aud": "aud-123",
                "email": "mallory@example.com",
                "exp": future_exp(300),
            }),
        );
        headers.insert(
            CF_ACCESS_JWT_HEADER,
            HeaderValue::from_str(&wrong_email_jwt).unwrap(),
        );
        assert_eq!(
            verifier.verify(&headers).await,
            Err(CloudflareAuthError::EmailNotAllowed)
        );

        let wrong_aud_jwt = sign_rs256_jwt(
            &key1,
            "kid-1",
            &json!({
                "iss": "https://example.cloudflareaccess.com",
                "aud": "other-aud",
                "email": "alice@example.com",
                "exp": future_exp(300),
            }),
        );
        headers.insert(
            CF_ACCESS_JWT_HEADER,
            HeaderValue::from_str(&wrong_aud_jwt).unwrap(),
        );
        assert_eq!(
            verifier.verify(&headers).await,
            Err(CloudflareAuthError::InvalidJwt)
        );

        let expired_jwt = sign_rs256_jwt(
            &key1,
            "kid-1",
            &json!({
                "iss": "https://example.cloudflareaccess.com",
                "aud": "aud-123",
                "email": "alice@example.com",
                "exp": future_exp(-300),
            }),
        );
        headers.insert(
            CF_ACCESS_JWT_HEADER,
            HeaderValue::from_str(&expired_jwt).unwrap(),
        );
        assert_eq!(
            verifier.verify(&headers).await,
            Err(CloudflareAuthError::InvalidJwt)
        );

        *keys.lock().await = vec![jwk_json(&key2, "kid-2")];
        let rotated_jwt = sign_rs256_jwt(&key2, "kid-2", &valid_claims);
        headers.insert(
            CF_ACCESS_JWT_HEADER,
            HeaderValue::from_str(&rotated_jwt).unwrap(),
        );
        assert!(verifier.verify(&headers).await.is_ok());
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn unreachable_jwks_fails_closed() {
        let key1 = KeyPair::generate(KeySize::Rsa2048).unwrap();
        let cfg = CloudflareAccessConfig {
            team_domain: "example.cloudflareaccess.com".to_string(),
            audience: "aud-123".to_string(),
            allowed_emails: Vec::new(),
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_addr = listener.local_addr().unwrap();
        drop(listener);

        let verifier = CloudflareAccessVerifier::new(
            &cfg,
            Some(format!("http://{closed_addr}/cdn-cgi/access/certs")),
        )
        .unwrap();
        let jwt = sign_rs256_jwt(
            &key1,
            "kid-1",
            &json!({
                "iss": "https://example.cloudflareaccess.com",
                "aud": "aud-123",
                "exp": future_exp(300),
            }),
        );
        let mut headers = HeaderMap::new();
        headers.insert(CF_ACCESS_JWT_HEADER, HeaderValue::from_str(&jwt).unwrap());
        assert_eq!(
            verifier.verify(&headers).await,
            Err(CloudflareAuthError::JwksUnavailable)
        );
    }
}
