use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use genai::adapter::AdapterKind;
use genai::chat::ChatOptions;
use genai::resolver::{AuthData, Endpoint};
use genai::{Client, ModelIden};
pub use meerai_common::providers::*;
pub use meerai_core::env::{MEERAI_USER_AGENT, generate_opencode_session_id, session_headers};

use crate::network::inference_builder;
pub use crate::network::inference_error;
use meerai_common::secrets::{Credential, SecretStore};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

const KEYLESS_PLACEHOLDER_KEY: &str = "meerai-local";

fn keyless_auth(provider: &ProviderInfo) -> Option<AuthData> {
    match LocalServerKind::for_provider(provider) {
        Some(LocalServerKind::Ollama) => None,
        _ => Some(AuthData::from_single(KEYLESS_PLACEHOLDER_KEY)),
    }
}

pub fn resolve_auth_data(
    provider: &ProviderInfo,
    secrets: &dyn SecretStore,
) -> std::result::Result<Option<AuthData>, String> {
    let credential = resolve_credential(provider, secrets).map_err(|err| {
        format!(
            "Failed to read credentials for provider '{}': {err:#}",
            provider.id
        )
    })?;
    match credential {
        Some(Credential::ApiKey(key)) => Ok(Some(AuthData::from_single(key))),
        Some(Credential::OAuth(oauth)) => {
            if oauth.needs_relogin {
                return Err(format!(
                    "ChatGPT plan credential for '{}' needs sign-in. Run `meerai auth login {} --chatgpt`.",
                    provider.id, provider.id
                ));
            }
            if oauth.access.trim().is_empty() || oauth.expires <= now_ms() {
                return Err(format!(
                    "ChatGPT plan credential for '{}' is expired. Run `meerai auth login {} --chatgpt`.",
                    provider.id, provider.id
                ));
            }
            Ok(Some(AuthData::from_single(oauth.access)))
        }
        None
        | Some(Credential::Webhook(_))
        | Some(Credential::Mcp(_))
        | Some(Credential::Env(_))
            if !provider.auth.requires_credential() =>
        {
            Ok(keyless_auth(provider))
        }
        None
        | Some(Credential::Webhook(_))
        | Some(Credential::Mcp(_))
        | Some(Credential::Env(_)) => Err(format!(
            "No credential configured for provider '{}'. Use /connect to sign in or save a key.",
            provider.id
        )),
    }
}

pub fn adapter_kind_for(adapter: &str) -> AdapterKind {
    AdapterKind::from_lower_str(&parse_adapter(Some(adapter))).unwrap_or(AdapterKind::OpenAI)
}

pub fn resolve_wire_model_iden(provider: &ProviderInfo, raw: &str) -> ModelIden {
    let adapter_kind = adapter_kind_for(&provider.adapter);
    let mut rest = raw.trim();
    let mut saw_zai_coding = false;
    let canonical_provider = canonical_provider_id(&provider.id);
    while let Some((ns, tail)) = rest.split_once("::") {
        let ns = ns.trim();
        let tail = tail.trim();
        if tail.is_empty() {
            break;
        }
        let lower = ns.to_ascii_lowercase();
        if lower == "zai_coding" || lower == "zai-coding" {
            saw_zai_coding = true;
        }
        let stripped = strip_model_namespace(&provider.id, &provider.adapter, rest);
        if stripped != rest {
            rest = stripped;
            continue;
        }
        if AdapterKind::from_lower_str(&lower).is_some()
            || ns.eq_ignore_ascii_case(&provider.id)
            || canonical_provider_id(ns) == canonical_provider
        {
            rest = tail;
            continue;
        }
        break;
    }
    let wire_name =
        if adapter_kind == AdapterKind::Zai && (provider.id == "zai-coding" || saw_zai_coding) {
            format!("zai_coding::{rest}")
        } else {
            rest.to_string()
        };
    ModelIden::new(adapter_kind, wire_name)
}

pub fn apply_provider_chat_options(
    runtime: &Arc<RwLock<RuntimeProviderState>>,
    provider_id: &str,
    options: &ChatOptions,
) -> ChatOptions {
    let extension = runtime.read().ok().and_then(|state| {
        let canonical = canonical_provider_id(provider_id);
        let provider = state.catalog.provider_or_synthesized(&canonical);
        state.effective_extension(&provider).cloned()
    });
    let Some(extension) = extension else {
        return options.clone();
    };
    match extension {
        meerai_common::provider_extension::ProviderExtension::OpenRouter(config) => {
            crate::openrouter::apply_chat_options(&config, options)
        }
    }
}

pub fn build_genai_client_for(
    runtime: Arc<RwLock<RuntimeProviderState>>,
    secrets: Arc<dyn SecretStore>,
    provider_id: String,
) -> Result<Client> {
    let transport = inference_builder(&runtime, &secrets, Some(&provider_id))?;
    let wireguard = transport._wireguard;
    let mapper_runtime = runtime.clone();
    let auth_runtime = runtime.clone();
    let auth_secrets = secrets.clone();
    let target_runtime = runtime;
    let target_secrets = secrets;
    let mapper_provider = provider_id.clone();
    let auth_provider = provider_id.clone();
    let target_provider = provider_id;
    let default_session_id = generate_opencode_session_id();
    let default_headers = session_headers(Some(&auth_provider), None, &default_session_id);

    let client = transport
        .builder
        .with_chat_options(ChatOptions::default().with_extra_headers(default_headers))
        .with_model_mapper_fn(move |model_iden: ModelIden| {
            let state = mapper_runtime
                .read()
                .map(|guard| guard.clone())
                .map_err(|_| genai::resolver::Error::Custom("mapper runtime poisoned".into()))?;
            let provider = state.catalog.provider_or_synthesized(&mapper_provider);
            Ok(resolve_wire_model_iden(
                &provider,
                model_iden.model_name.as_str(),
            ))
        })
        .with_auth_resolver_fn(move |_model_iden: ModelIden| {
            let _wireguard = &wireguard;
            let state = auth_runtime
                .read()
                .map(|guard| guard.clone())
                .map_err(|_| genai::resolver::Error::Custom("auth runtime poisoned".into()))?;
            let provider = state.catalog.provider_or_synthesized(&auth_provider);
            resolve_auth_data(&provider, auth_secrets.as_ref())
                .map_err(genai::resolver::Error::Custom)
        })
        .with_service_target_resolver_fn(move |mut target: genai::ServiceTarget| {
            let state = target_runtime
                .read()
                .map(|guard| guard.clone())
                .map_err(|_| genai::resolver::Error::Custom("target runtime poisoned".into()))?;
            let provider = state.catalog.provider_or_synthesized(&target_provider);
            let plan_usage = matches!(
                resolve_credential(&provider, target_secrets.as_ref())
                    .ok()
                    .flatten(),
                Some(Credential::OAuth(_))
            );
            if let Some(url) = state.effective_base_url_with_plan(&provider, plan_usage) {
                let normalized = if url.ends_with('/') {
                    url
                } else {
                    format!("{url}/")
                };
                target.endpoint = Endpoint::from_owned(normalized);
            }
            Ok(target)
        })
        .build()?;

    Ok(client)
}

pub fn build_genai_client(
    runtime: Arc<RwLock<RuntimeProviderState>>,
    secrets: Arc<dyn SecretStore>,
) -> Result<Client> {
    let transport = inference_builder(&runtime, &secrets, None)?;
    let wireguard = transport._wireguard;
    let mapper_runtime = runtime.clone();
    let auth_runtime = runtime.clone();
    let auth_secrets = secrets;
    let target_runtime = runtime;
    let default_session_id = generate_opencode_session_id();
    let active_provider = auth_runtime
        .read()
        .ok()
        .map(|state| state.active_provider_info().id);
    let default_headers = session_headers(active_provider.as_deref(), None, &default_session_id);

    let client = transport
        .builder
        .with_chat_options(ChatOptions::default().with_extra_headers(default_headers))
        .with_model_mapper_fn(move |model_iden: ModelIden| {
            let state = mapper_runtime
                .read()
                .map(|guard| guard.clone())
                .map_err(|_| genai::resolver::Error::Custom("mapper runtime poisoned".into()))?;
            let provider = state.active_provider_info();
            Ok(resolve_wire_model_iden(
                &provider,
                model_iden.model_name.as_str(),
            ))
        })
        .with_auth_resolver_fn(move |_model_iden: ModelIden| {
            let _wireguard = &wireguard;
            let state = auth_runtime
                .read()
                .map(|guard| guard.clone())
                .map_err(|_| genai::resolver::Error::Custom("auth runtime poisoned".into()))?;
            let provider = state.active_provider_info();
            resolve_auth_data(&provider, auth_secrets.as_ref())
                .map_err(genai::resolver::Error::Custom)
        })
        .with_service_target_resolver_fn(move |mut target: genai::ServiceTarget| {
            let state = target_runtime
                .read()
                .map(|guard| guard.clone())
                .map_err(|_| genai::resolver::Error::Custom("target runtime poisoned".into()))?;
            let provider = state.active_provider_info();
            if let Some(url) = state.effective_base_url(&provider) {
                let normalized = if url.ends_with('/') {
                    url
                } else {
                    format!("{url}/")
                };
                target.endpoint = Endpoint::from_owned(normalized);
            }
            Ok(target)
        })
        .build()?;

    Ok(client)
}

#[cfg(test)]
mod tests {
    use super::*;
    use genai::chat::{ChatMessage, ChatRequest};
    use meerai_common::secrets::MemorySecretStore;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn capture_request(
        adapter: &str,
        model_input: &str,
        response_body: &'static str,
    ) -> (String, serde_json::Value) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let header_end = loop {
                let n = stream.read(&mut chunk).await.unwrap();
                assert!(n > 0);
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
            };
            let header_text = String::from_utf8_lossy(&buf[..header_end]).to_string();
            let content_length = header_text
                .lines()
                .find_map(|line| {
                    let (k, v) = line.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse::<usize>().ok())
                        .flatten()
                })
                .unwrap_or(0);
            while buf.len() < header_end + content_length {
                let n = stream.read(&mut chunk).await.unwrap();
                assert!(n > 0);
                buf.extend_from_slice(&chunk[..n]);
            }
            let path = header_text
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("")
                .to_string();
            let body: serde_json::Value =
                serde_json::from_slice(&buf[header_end..header_end + content_length]).unwrap();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response_body.len(),
                response_body
            );
            stream.write_all(resp.as_bytes()).await.unwrap();
            (path, body)
        });

        let mut catalog = ProviderCatalog::new();
        let mut info = catalog.provider_or_synthesized("openkodo");
        info.display_name = "OpenKodo".to_string();
        info.adapter = adapter.to_string();
        info.default_base_url = Some(format!("http://{addr}/v1/"));
        info.auth = ProviderAuthKind::ApiKey;
        catalog.upsert_provider(info);

        let runtime = Arc::new(RwLock::new(RuntimeProviderState {
            active_provider: "openkodo".to_string(),
            plan_usage: false,
            base_urls: std::collections::HashMap::from([(
                "openkodo".to_string(),
                format!("http://{addr}/v1/"),
            )]),
            extensions: std::collections::HashMap::new(),
            catalog,
        }));
        let secrets = Arc::new(MemorySecretStore::new());
        secrets.set_key("openkodo", "sk-test").unwrap();

        let client = build_genai_client_for(runtime, secrets, "openkodo".to_string()).unwrap();
        let req = ChatRequest::new(vec![ChatMessage::user("hi")]);
        let _ = client.exec_chat(model_input, req, None).await.unwrap();
        server.await.unwrap()
    }

    #[tokio::test]
    async fn custom_provider_strips_adapter_namespaces_and_uses_configured_adapter() {
        let openai_ok = r#"{"id":"1","object":"chat.completion","model":"deepseek-v4.1-flash-1214","choices":[{"index":0,"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}"#;
        for input in [
            "openai::deepseek-v4.1-flash-1214",
            "openkodo::openai::deepseek-v4.1-flash-1214",
            "deepseek-v4.1-flash-1214",
        ] {
            let (path, body) = capture_request("openai", input, openai_ok).await;
            assert_eq!(path, "/v1/chat/completions", "for input {input}");
            assert_eq!(
                body.get("model").and_then(serde_json::Value::as_str),
                Some("deepseek-v4.1-flash-1214"),
                "for input {input}"
            );
        }

        let anthropic_ok = r#"{"id":"msg_1","type":"message","role":"assistant","model":"deepseek-v4.1-flash-1214","content":[{"type":"text","text":"ok"}],"stop_reason":"end_turn","usage":{"input_tokens":1,"output_tokens":1}}"#;
        for input in [
            "openai::deepseek-v4.1-flash-1214",
            "openkodo::openai::deepseek-v4.1-flash-1214",
            "deepseek-v4.1-flash-1214",
        ] {
            let (path, body) = capture_request("anthropic", input, anthropic_ok).await;
            assert_eq!(path, "/v1/messages", "for input {input}");
            assert_eq!(
                body.get("model").and_then(serde_json::Value::as_str),
                Some("deepseek-v4.1-flash-1214"),
                "for input {input}"
            );
        }
    }

    #[tokio::test]
    async fn fireworks_provider_routes_full_and_short_model_ids() {
        let ok = r#"{"id":"1","object":"chat.completion","model":"accounts/fireworks/models/deepseek-v4p1-flash","choices":[{"index":0,"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}"#;
        for (input, expected_model) in [
            (
                "fireworks::accounts/fireworks/models/deepseek-v4p1-flash",
                "accounts/fireworks/models/deepseek-v4p1-flash",
            ),
            (
                "fireworks::llama-v3p1-8b-instruct",
                "accounts/fireworks/models/llama-v3p1-8b-instruct",
            ),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let header_end = loop {
                    let n = stream.read(&mut chunk).await.unwrap();
                    assert!(n > 0);
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };
                let header_text = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let content_length = header_text
                    .lines()
                    .find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                while buf.len() < header_end + content_length {
                    let n = stream.read(&mut chunk).await.unwrap();
                    assert!(n > 0);
                    buf.extend_from_slice(&chunk[..n]);
                }
                let path = header_text
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("")
                    .to_string();
                let auth = header_text.lines().find_map(|line| {
                    let (k, v) = line.split_once(':')?;
                    k.eq_ignore_ascii_case("authorization")
                        .then(|| v.trim().to_string())
                });
                let body: serde_json::Value =
                    serde_json::from_slice(&buf[header_end..header_end + content_length]).unwrap();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    ok.len(),
                    ok
                );
                stream.write_all(resp.as_bytes()).await.unwrap();
                (path, auth, body)
            });

            let runtime = Arc::new(RwLock::new(RuntimeProviderState {
                active_provider: "fireworks".to_string(),
                plan_usage: false,
                base_urls: std::collections::HashMap::from([(
                    "fireworks".to_string(),
                    format!("http://{addr}/inference/v1/"),
                )]),
                extensions: std::collections::HashMap::new(),
                catalog: ProviderCatalog::new(),
            }));
            let secrets = Arc::new(MemorySecretStore::new());
            secrets.set_key("fireworks", "fw_test_key").unwrap();

            let client = build_genai_client_for(runtime, secrets, "fireworks".to_string()).unwrap();
            let req = ChatRequest::new(vec![ChatMessage::user("hi")]);
            let _ = client.exec_chat(input, req, None).await.unwrap();
            let (path, auth, body) = server.await.unwrap();

            assert_eq!(path, "/inference/v1/chat/completions", "for input {input}");
            assert_eq!(auth.as_deref(), Some("Bearer fw_test_key"));
            assert_eq!(
                body.get("model").and_then(serde_json::Value::as_str),
                Some(expected_model),
                "for input {input}"
            );
        }
    }
}
