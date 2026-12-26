#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use genai::adapter::AdapterKind;
use genai::resolver::{AuthData, Endpoint};
use genai::{ModelIden, ServiceTarget};
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_common::providers::ProviderCatalog;
use meerai_common::settings::AppSettings;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, rustls};

use super::*;

fn runtime(listener: &TcpListener, profile: RuntimeProfile) -> Arc<RwLock<RuntimeProviderState>> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("config.yml"),
        format!(
            "llm_network:\n  mode: require_proxy\n  proxy: {}",
            listener.local_addr().unwrap()
        ),
    )
    .unwrap();
    let paths = RuntimePaths::for_dirs(profile, Some(dir.path().into()), None, None);
    let (catalog, warnings) = ProviderCatalog::load_for_profile_checked(&paths);
    assert!(warnings.is_empty());
    Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &AppSettings {
            active_provider: Some("openai".into()),
            ..Default::default()
        },
        catalog,
    )))
}

fn target() -> ServiceTarget {
    ServiceTarget {
        endpoint: Endpoint::from_static("https://model.invalid/v1/"),
        auth: AuthData::from_single("fake-key"),
        model: ModelIden::new(AdapterKind::OpenAI, "gpt-4o"),
    }
}

async fn headers<S: AsyncRead + Unpin>(io: &mut BufReader<S>) -> String {
    let mut text = String::new();
    while !text.ends_with("\r\n\r\n") {
        assert!(io.read_line(&mut text).await.unwrap() > 0);
    }
    text.to_ascii_lowercase()
}

async fn connect(listener: &TcpListener) -> TcpStream {
    let mut io = BufReader::new(listener.accept().await.unwrap().0);
    let request = headers(&mut io).await;
    assert!(
        request.starts_with("connect model.invalid:443 http/1.1\r\n"),
        "{request}"
    );
    assert!(!request.contains("fake-key"));
    let mut socket = io.into_inner();
    socket
        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .await
        .unwrap();
    socket
}

fn certificate() -> (TlsAcceptor, reqwest::Certificate) {
    let key = rcgen::generate_simple_self_signed(vec!["model.invalid".into()]).unwrap();
    let cert = key.cert.der().clone();
    let root = reqwest::Certificate::from_der(&cert).unwrap();
    let config = rustls::ServerConfig::builder_with_provider(
        rustls::crypto::aws_lc_rs::default_provider().into(),
    )
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![cert],
        rustls::pki_types::PrivatePkcs8KeyDer::from(key.signing_key.serialize_der()).into(),
    )
    .unwrap();
    (TlsAcceptor::from(Arc::new(config)), root)
}
#[derive(Debug)]
struct ChainedError {
    message: &'static str,
    inner: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl std::fmt::Display for ChainedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for ChainedError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.inner
            .as_deref()
            .map(|err| err as &(dyn std::error::Error + 'static))
    }
}

fn default_runtime() -> RwLock<RuntimeProviderState> {
    let paths = RuntimePaths::for_dirs(RuntimeProfile::Agent, None, None, None);
    let (catalog, _) = ProviderCatalog::load_for_profile_checked(&paths);
    RwLock::new(RuntimeProviderState::from_settings(
        &AppSettings {
            active_provider: Some("openai".into()),
            ..Default::default()
        },
        catalog,
    ))
}
#[test]
fn default_network_walks_web_stream_sources_and_keeps_http_errors_intact() {
    let rt = default_runtime();
    let model_iden = ModelIden::new(
        AdapterKind::OpenAIResp,
        "openai_resp::deepseek-v4.1-flash-1214",
    );
    let chained = ChainedError {
        message: "error sending request for url",
        inner: Some(Box::new(ChainedError {
            message: "client error (Connect)",
            inner: Some(Box::new(ChainedError {
                message: "client error (Connect)",
                inner: Some(Box::new(ChainedError {
                    message: "tcp connect error: Connection refused",
                    inner: None,
                })),
            })),
        })),
    };
    let err = genai::Error::WebStream {
        model_iden: model_iden.clone(),
        cause: chained.to_string(),
        error: Box::new(chained),
    };
    let rendered = format!("{:#}", inference_error(&rt, "openai", err));
    assert_eq!(
        rendered,
        "Web stream error for model 'openai_resp::deepseek-v4.1-flash-1214 (adapter: OpenAIResp)'.\nCause: error sending request for url: client error (Connect): tcp connect error: Connection refused"
    );

    let http_err = genai::Error::WebStream {
        model_iden,
        cause: "HTTP error".to_string(),
        error: Box::new(genai::Error::HttpError {
            status: reqwest::StatusCode::UNAUTHORIZED,
            canonical_reason: "Unauthorized".to_string(),
            body: "bad key".to_string(),
            headers: Box::new(reqwest::header::HeaderMap::new()),
        }),
    };
    let wrapped = inference_error(&rt, "openai", http_err);
    assert!(wrapped.downcast_ref::<genai::Error>().is_some());
}

#[tokio::test]
async fn default_http_builder_reuses_http1_keep_alive_connections() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let accepts = Arc::new(AtomicUsize::new(0));
    let accepts_server = Arc::clone(&accepts);

    let server = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            accepts_server.fetch_add(1, Ordering::Relaxed);
            tokio::spawn(async move {
                let mut io = BufReader::new(stream);
                loop {
                    let mut req_head = String::new();
                    let mut closed = false;
                    while !req_head.ends_with("\r\n\r\n") {
                        match io.read_line(&mut req_head).await {
                            Ok(0) | Err(_) => {
                                closed = true;
                                break;
                            }
                            Ok(_) => {}
                        }
                    }
                    if closed {
                        break;
                    }
                    let resp =
                        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: keep-alive\r\n\r\nok";
                    if io.get_mut().write_all(resp.as_bytes()).await.is_err() {
                        break;
                    }
                }
            });
        }
    });

    let client = default_http_builder().build().unwrap();
    for _ in 0..2 {
        let resp = client
            .get(format!("http://{addr}/ping"))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        assert_eq!(resp.text().await.unwrap(), "ok");
    }
    assert_eq!(accepts.load(Ordering::Relaxed), 1);

    drop(client);
    server.abort();
}

fn runtime_with_config(
    config_yml: &str,
    settings: AppSettings,
) -> Arc<RwLock<RuntimeProviderState>> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config.yml"), config_yml).unwrap();
    let paths = RuntimePaths::for_dirs(RuntimeProfile::Agent, Some(dir.path().into()), None, None);
    let (catalog, _) = ProviderCatalog::load_for_profile_checked(&paths);
    Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings, catalog,
    )))
}

#[tokio::test]
async fn local_providers_bypass_require_proxy_and_connect_over_http() {
    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_addr = proxy.local_addr().unwrap();
    let proxy_hits = Arc::new(AtomicUsize::new(0));
    let proxy_hits_task = Arc::clone(&proxy_hits);
    let proxy_server = tokio::spawn(async move {
        while proxy.accept().await.is_ok() {
            proxy_hits_task.fetch_add(1, Ordering::Relaxed);
        }
    });

    let local = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local_addr = local.local_addr().unwrap();
    let local_hits = Arc::new(AtomicUsize::new(0));
    let local_hits_task = Arc::clone(&local_hits);
    let local_server = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = local.accept().await else {
                break;
            };
            local_hits_task.fetch_add(1, Ordering::Relaxed);
            tokio::spawn(async move {
                let mut io = BufReader::new(stream);
                let mut req_head = String::new();
                while !req_head.ends_with("\r\n\r\n") {
                    match io.read_line(&mut req_head).await {
                        Ok(0) | Err(_) => return,
                        Ok(_) => {}
                    }
                }
                let content_length = req_head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                if content_length > 0 {
                    let mut body = vec![0u8; content_length];
                    let _ = tokio::io::AsyncReadExt::read_exact(&mut io, &mut body).await;
                }
                let is_ollama = req_head.starts_with("POST /api/chat ")
                    || req_head.starts_with("POST /v1/api/chat ");
                let json = if is_ollama {
                    r#"{"model":"qwen3:8b","message":{"role":"assistant","content":"ok"},"done":true}"#
                } else {
                    r#"{"id":"chatcmpl-1","object":"chat.completion","created":0,"model":"local","choices":[{"index":0,"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    json.len(),
                    json
                );
                let _ = io.get_mut().write_all(resp.as_bytes()).await;
            });
        }
    });

    let mut settings = AppSettings {
        active_provider: Some("openai".into()),
        ..Default::default()
    };
    settings.set_provider_base_url("llama-cpp", Some(format!("http://{local_addr}/v1/")));
    settings.set_provider_base_url("ollama", Some(format!("http://{local_addr}/v1/")));
    settings.set_provider_base_url("openai", Some(format!("http://{local_addr}/v1/")));
    let rt = runtime_with_config(
        &format!("llm_network:\n  mode: require_proxy\n  proxy: {proxy_addr}\n"),
        settings,
    );
    let secrets: Arc<dyn SecretStore> = Arc::new(meerai_common::secrets::MemorySecretStore::new());
    secrets.set_key("openai", "fake-key").unwrap();

    for (provider, model) in [
        ("llama-cpp", "openai::local-model"),
        ("llamacpp", "openai::local-model"),
        ("ollama", "ollama::qwen3:8b"),
    ] {
        let client = crate::providers::build_genai_client_for(
            Arc::clone(&rt),
            Arc::clone(&secrets),
            provider.to_string(),
        )
        .unwrap();
        let response = client
            .exec_chat(model, genai::chat::ChatRequest::from_user("hi"), None)
            .await
            .unwrap();
        assert_eq!(response.first_text(), Some("ok"), "{provider}");
    }

    assert_eq!(local_hits.load(Ordering::Relaxed), 3);
    assert_eq!(proxy_hits.load(Ordering::Relaxed), 0);

    let remote_client = crate::providers::build_genai_client_for(
        Arc::clone(&rt),
        Arc::clone(&secrets),
        "openai".to_string(),
    )
    .unwrap();
    let remote_err = remote_client
        .exec_chat(
            "openai::gpt-4o",
            genai::chat::ChatRequest::from_user("hi"),
            None,
        )
        .await
        .unwrap_err();
    assert!(inference_error(&rt, "openai", remote_err).is::<InferenceBlocked>());
    assert_eq!(local_hits.load(Ordering::Relaxed), 3);
    assert_eq!(proxy_hits.load(Ordering::Relaxed), 0);

    local_server.abort();
    proxy_server.abort();
}

#[test]
fn local_providers_bypass_wireguard_and_blocked_policies() {
    let secrets: Arc<dyn SecretStore> = Arc::new(meerai_common::secrets::MemorySecretStore::new());
    for config_yml in ["llm_network:\n  mode: wireguard\n", "llm_network: null\n"] {
        let rt = runtime_with_config(
            config_yml,
            AppSettings {
                active_provider: Some("openai".into()),
                ..Default::default()
            },
        );
        let remote_err = inference_builder(&rt, &secrets, Some("openai"))
            .err()
            .expect("remote provider must be blocked");
        assert!(remote_err.is::<InferenceBlocked>(), "{config_yml}");

        for local_provider in ["ollama", "Ollama", "llama-cpp", "llamacpp", "llama-server"] {
            let built = inference_builder(&rt, &secrets, Some(local_provider)).unwrap();
            assert!(built._wireguard.is_none(), "{config_yml}: {local_provider}");
        }
    }
}

#[tokio::test]
async fn local_provider_errors_bypass_policy_wrapping() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    let req_err = reqwest::Client::new()
        .get(format!("http://{addr}/v1/chat/completions"))
        .send()
        .await
        .unwrap_err();
    let req_err_msg = req_err.to_string();

    for config_yml in [
        "llm_network:\n  mode: require_proxy\n  proxy: 127.0.0.1:7890\n",
        "llm_network:\n  mode: wireguard\n",
    ] {
        let rt = runtime_with_config(
            config_yml,
            AppSettings {
                active_provider: Some("openai".into()),
                ..Default::default()
            },
        );

        let remote_err = inference_error(
            &rt,
            "openai",
            genai::Error::WebStream {
                model_iden: ModelIden::new(AdapterKind::OpenAI, "gpt-4o"),
                cause: req_err_msg.clone(),
                error: Box::new(
                    reqwest::Client::new()
                        .get(format!("http://{addr}/v1/chat/completions"))
                        .send()
                        .await
                        .unwrap_err(),
                ),
            },
        );
        assert!(remote_err.is::<InferenceBlocked>(), "{config_yml}");

        for local_provider in ["ollama", "llama-cpp", "llamacpp"] {
            let chained = ChainedError {
                message: "error sending request for url",
                inner: Some(Box::new(ChainedError {
                    message: "tcp connect error: Connection refused",
                    inner: None,
                })),
            };
            let local_err = inference_error(
                &rt,
                local_provider,
                genai::Error::WebStream {
                    model_iden: ModelIden::new(AdapterKind::OpenAI, "local"),
                    cause: chained.to_string(),
                    error: Box::new(chained),
                },
            );
            let rendered = format!("{local_err:#}");
            assert!(!local_err.is::<InferenceBlocked>());
            assert!(!rendered.contains("required proxy"), "{rendered}");
            assert!(!rendered.contains("WireGuard"), "{rendered}");
            assert!(rendered.contains("Connection refused"), "{rendered}");
        }
    }
}
