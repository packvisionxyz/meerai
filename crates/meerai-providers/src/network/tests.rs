use std::sync::Arc;

use futures::StreamExt;
use genai::adapter::AdapterKind;
use genai::chat::{ChatRequest, ChatStreamEvent};
use genai::resolver::{AuthData, Endpoint};
use genai::{ModelIden, ServiceTarget};
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_common::providers::ProviderCatalog;
use meerai_common::secrets::MemorySecretStore;
use meerai_common::settings::AppSettings;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_rustls::{TlsAcceptor, rustls};

use super::*;
use crate::providers::{build_genai_client, build_genai_client_for};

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

#[tokio::test]
async fn connect_carries_both_chat_modes_and_stops_at_redirects() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rt = runtime(&listener, RuntimeProfile::Hub);
    let &LlmNetwork::RequireProxy { proxy, .. } = rt.read().unwrap().catalog.llm_network() else {
        panic!()
    };
    let (tls, root) = certificate();
    let http = proxy_builder(proxy)
        .unwrap()
        .tls_certs_only([root])
        .build()
        .unwrap();
    let client = Client::builder().with_reqwest(http).build().unwrap();
    let serve = async {
        for (status, content_type, body) in [
            (
                "200 OK",
                "application/json",
                r#"{"choices":[{"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}"#,
            ),
            (
                "200 OK",
                "text/event-stream",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n",
            ),
            (
                "307 Temporary Redirect",
                "text/plain\r\nLocation: https://other.invalid/",
                "",
            ),
        ] {
            let mut io = BufReader::new(tls.accept(connect(&listener).await).await.unwrap());
            let request = headers(&mut io).await;
            assert!(request.starts_with("post /v1/chat/completions "));
            assert!(request.contains("authorization: bearer fake-key"));
            let size = request
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
                .unwrap()
                .parse()
                .unwrap();
            let mut payload = vec![0; size];
            io.read_exact(&mut payload).await.unwrap();
            assert!(String::from_utf8(payload).unwrap().contains("test-prompt"));
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            io.get_mut().write_all(response.as_bytes()).await.unwrap();
            io.get_mut().shutdown().await.unwrap();
        }
    };
    let call = async {
        let request = ChatRequest::from_user("test-prompt");
        let reply = client
            .exec_chat(target(), request.clone(), None)
            .await
            .unwrap();
        assert_eq!(reply.first_text(), Some("ok"));
        let mut stream = client
            .exec_chat_stream(target(), request.clone(), None)
            .await
            .unwrap()
            .stream;
        let mut text = String::new();
        while let Some(event) = stream.next().await {
            if let ChatStreamEvent::Chunk(chunk) = event.unwrap() {
                text.push_str(&chunk.content);
            }
        }
        assert_eq!(text, "ok");
        let error = client.exec_chat(target(), request, None).await.unwrap_err();
        assert_eq!(
            error.status(),
            Some(reqwest::StatusCode::TEMPORARY_REDIRECT)
        );
    };
    timeout(Duration::from_secs(5), async { tokio::join!(serve, call) })
        .await
        .unwrap();
}

#[tokio::test]
async fn both_factories_keep_profile_routes_and_reject_untrusted_tls_and_http() {
    let agent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hub = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let agent_rt = runtime(&agent, RuntimeProfile::Agent);
    let hub_rt = runtime(&hub, RuntimeProfile::Hub);
    let secrets = Arc::new(MemorySecretStore::new());
    let first = build_genai_client_for(agent_rt.clone(), secrets.clone(), "openai".into()).unwrap();
    let second = build_genai_client(hub_rt.clone(), secrets).unwrap();
    let (tls, _) = certificate();
    let check = |listener,
                 client: Client,
                 rt: Arc<RwLock<RuntimeProviderState>>,
                 profile: RuntimeProfile| {
        let tls = tls.clone();
        async move {
            let server = async { assert!(tls.accept(connect(listener).await).await.is_err()) };
            let request = ChatRequest::from_user("secret-prompt");
            let call = client.exec_chat(target(), request.clone(), None);
            let (_, result) = tokio::join!(server, call);
            let error = inference_error(&rt, "openai", result.unwrap_err()).to_string();
            assert!(
                error.contains(profile.label()) && error.contains("required proxy"),
                "{error}"
            );
            let mut plain = target();
            plain.endpoint = Endpoint::from_static("http://127.0.0.1:1/secret-path/");
            let error = client.exec_chat(plain, request, None).await.unwrap_err();
            let error = inference_error(&rt, "openai", error);
            assert!(error.is::<InferenceBlocked>());
            let message = error.to_string();
            assert!(
                message.contains("HTTPS") && !message.contains("secret"),
                "{message}"
            );
        }
    };
    timeout(Duration::from_secs(5), async {
        check(&agent, first, agent_rt, RuntimeProfile::Agent).await;
        check(&hub, second, hub_rt, RuntimeProfile::Hub).await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn stalled_connect_times_out_and_closed_proxy_never_reaches_origin() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rt = runtime(&listener, RuntimeProfile::Agent);
    let client = build_genai_client(rt.clone(), Arc::new(MemorySecretStore::new())).unwrap();
    let mut model = target();
    model.endpoint = Endpoint::from_owned(format!("https://{}/", origin.local_addr().unwrap()));
    let request = async {
        let call = client.exec_chat(model.clone(), ChatRequest::from_user("test"), None);
        let (socket, result) = tokio::join!(listener.accept(), call);
        let error = inference_error(&rt, "openai", result.unwrap_err());
        assert!(error.to_string().contains("timed out"), "{error}");
        drop(socket.unwrap());
        drop(listener);
        let result = client
            .exec_chat(model, ChatRequest::from_user("test"), None)
            .await;
        let error = inference_error(&rt, "openai", result.unwrap_err());
        assert!(error.to_string().contains("connection"), "{error}");
    };
    tokio::select! {
        biased;
        _ = origin.accept() => panic!("direct fallback"),
        result = timeout(Duration::from_secs(15), request) => result.unwrap(),
    }
}
