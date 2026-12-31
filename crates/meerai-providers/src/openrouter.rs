use genai::chat::ChatOptions;
use meerai_common::openrouter::OpenRouterConfig;

pub fn apply_chat_options(config: &OpenRouterConfig, options: &ChatOptions) -> ChatOptions {
    let Some(provider_json) = config.to_request_json() else {
        return options.clone();
    };
    let mut effective = options.clone();
    match effective.extra_body.as_mut() {
        Some(serde_json::Value::Object(map)) => {
            map.insert("provider".to_string(), provider_json);
        }
        _ => {
            effective.extra_body = Some(serde_json::json!({ "provider": provider_json }));
        }
    }
    effective
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, RwLock};

    use genai::chat::{ChatMessage, ChatOptions, ChatRequest};
    use meerai_common::openrouter::{OpenRouterConfig, OpenRouterSort};
    use meerai_common::provider_extension::ProviderExtension;
    use meerai_common::providers::{ProviderAuthKind, ProviderCatalog, RuntimeProviderState};
    use meerai_common::secrets::{MemorySecretStore, SecretStore};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use crate::providers::{apply_provider_chat_options, build_genai_client_for};

    async fn capture_request(
        provider_id: &str,
        adapter: &str,
        model_input: &str,
        extension: Option<ProviderExtension>,
        initial_options: ChatOptions,
        response_body: &'static str,
    ) -> serde_json::Value {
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
            let body: serde_json::Value =
                serde_json::from_slice(&buf[header_end..header_end + content_length]).unwrap();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response_body.len(),
                response_body
            );
            stream.write_all(resp.as_bytes()).await.unwrap();
            body
        });

        let mut catalog = ProviderCatalog::new();
        let mut info = catalog.provider_or_synthesized(provider_id);
        info.display_name = provider_id.to_string();
        info.adapter = adapter.to_string();
        info.default_base_url = Some(format!("http://{addr}/v1/"));
        info.auth = ProviderAuthKind::ApiKey;
        catalog.upsert_provider(info);

        let mut extensions = HashMap::new();
        if let Some(ext) = extension {
            extensions.insert(provider_id.to_string(), ext);
        }
        let runtime = Arc::new(RwLock::new(RuntimeProviderState {
            active_provider: provider_id.to_string(),
            plan_usage: false,
            base_urls: HashMap::from([(provider_id.to_string(), format!("http://{addr}/v1/"))]),
            extensions,
            catalog,
        }));
        let secrets = Arc::new(MemorySecretStore::new());
        secrets.set_key(provider_id, "sk-test").unwrap();

        let client =
            build_genai_client_for(runtime.clone(), secrets, provider_id.to_string()).unwrap();
        let options = apply_provider_chat_options(&runtime, provider_id, &initial_options);
        let req = ChatRequest::new(vec![ChatMessage::user("hi")]);
        let _ = client
            .exec_chat(model_input, req, Some(&options))
            .await
            .unwrap();
        server.await.unwrap()
    }

    #[tokio::test]
    async fn openrouter_extension_injects_provider_object_and_preserves_extra_body() {
        let ok = r#"{"id":"1","object":"chat.completion","model":"anthropic/claude-sonnet-4.5","choices":[{"index":0,"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}"#;
        let base_opts =
            ChatOptions::default().with_extra_body(serde_json::json!({ "service_tier": "flex" }));
        let body = capture_request(
            "openrouter",
            "open_router",
            "anthropic/claude-sonnet-4.5",
            Some(ProviderExtension::OpenRouter(OpenRouterConfig {
                order: vec!["anthropic".to_string(), "together".to_string()],
                only: Vec::new(),
                ignore: Vec::new(),
                allow_fallbacks: Some(true),
                sort: None,
            })),
            base_opts,
            ok,
        )
        .await;
        assert_eq!(
            body.get("provider"),
            Some(&serde_json::json!({
                "order": ["anthropic", "together"],
                "allow_fallbacks": true
            }))
        );
        assert_eq!(body.get("service_tier"), Some(&serde_json::json!("flex")));

        let body = capture_request(
            "openrouter",
            "open_router",
            "anthropic/claude-sonnet-4.5",
            Some(ProviderExtension::OpenRouter(OpenRouterConfig {
                order: vec!["vertex".to_string()],
                only: vec!["vertex".to_string(), "anthropic".to_string()],
                ignore: vec!["azure".to_string()],
                allow_fallbacks: Some(false),
                sort: Some(OpenRouterSort::Latency),
            })),
            ChatOptions::default(),
            ok,
        )
        .await;
        assert_eq!(
            body.get("provider"),
            Some(&serde_json::json!({
                "order": ["vertex"],
                "only": ["vertex", "anthropic"],
                "ignore": ["azure"],
                "allow_fallbacks": false,
                "sort": "latency"
            }))
        );

        let body = capture_request(
            "openrouter",
            "open_router",
            "anthropic/claude-sonnet-4.5",
            Some(ProviderExtension::OpenRouter(OpenRouterConfig::default())),
            ChatOptions::default(),
            ok,
        )
        .await;
        assert!(body.get("provider").is_none());

        let body = capture_request(
            "openai",
            "openai",
            "gpt-5",
            Some(ProviderExtension::OpenRouter(OpenRouterConfig {
                order: vec!["openai".to_string()],
                ..Default::default()
            })),
            ChatOptions::default(),
            ok,
        )
        .await;
        assert!(body.get("provider").is_none());
    }
}
