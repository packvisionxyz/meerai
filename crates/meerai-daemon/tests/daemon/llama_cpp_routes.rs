use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use meerai_agents::TurnId;
use meerai_common::llama_cpp::{
    LlamaCppModelPreset, LlamaServerRunState, LlamaServerStatus, default_models_ini,
    remove_model_section, upsert_model_section, validate_models_ini,
};
use meerai_common::providers::{ModelLoadState, ProbedModelInfo};
use meerai_daemon::server::hub_instructions::StaticInstructionWriter;
use meerai_daemon::{HubMountConfig, ServeAuth, ServeConfig, ServeSecret, start_server};
use meerai_host::{
    HostLlamaServerConfig, HostProviderProbe, OpenedSession, SessionOpener, SessionRegistry,
};
use meerai_hub::{HubEngine, HubEngineConfig, HubRuntimeConfig};
use meerai_session::{SessionId, SessionSummary};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const TEST_SECRET: &str = "test-secret-at-least-16-chars";

struct MockLlamaOpener {
    label: String,
    ini_content: Mutex<String>,
    cache_override: Mutex<Option<String>>,
}

impl MockLlamaOpener {
    fn new(label: &str) -> Self {
        Self {
            label: label.to_string(),
            ini_content: Mutex::new(default_models_ini()),
            cache_override: Mutex::new(None),
        }
    }
}

#[async_trait]
impl SessionOpener for MockLlamaOpener {
    async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
        Ok(Vec::new())
    }

    async fn open_session(&self, id: &SessionId) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("not implemented: {id}")
    }

    async fn create_session(&self) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("not implemented")
    }

    async fn fork_session(&self, id: &SessionId, _turn: &TurnId) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("not implemented: {id}")
    }

    async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
        Ok(false)
    }

    async fn probe_provider_models(&self, provider_id: &str) -> anyhow::Result<HostProviderProbe> {
        Ok(HostProviderProbe {
            provider_id: provider_id.to_string(),
            reachable: true,
            models: vec![ProbedModelInfo {
                id: format!("{}-model", self.label),
                load_state: ModelLoadState::Loaded,
                context_window: Some(131_072),
                supports_vision: Some(true),
                supports_tools: Some(true),
                ..Default::default()
            }],
            error: None,
        })
    }

    async fn llama_server_status(&self) -> anyhow::Result<LlamaServerStatus> {
        let ov = self.cache_override.lock().unwrap().clone();
        let (cache_dir, cache_source) = match ov.as_deref() {
            Some(dir) => (
                dir.to_string(),
                meerai_common::llama_cpp::LlamaCacheSource::Override,
            ),
            None => (
                format!("/tmp/{}-cache", self.label),
                meerai_common::llama_cpp::LlamaCacheSource::LlamaCache,
            ),
        };
        Ok(LlamaServerStatus {
            state: LlamaServerRunState::Stopped,
            base_url: "http://127.0.0.1:9931/v1/".to_string(),
            config_path: Some(format!("/tmp/{}/llama-cpp/models.ini", self.label)),
            config_exists: true,
            binary_found: true,
            pid: None,
            last_error: None,
            recent_logs: vec![format!(
                "[meerai] model cache: {cache_dir} ({})",
                cache_source.display_label()
            )],
            cache_dir: Some(cache_dir),
            cache_source: Some(cache_source),
            cache_dir_override: ov,
        })
    }

    async fn set_llama_server_cache_dir(
        &self,
        cache_dir: Option<String>,
    ) -> anyhow::Result<LlamaServerStatus> {
        let normalized =
            meerai_common::llama_cpp::validate_cache_dir_override(cache_dir.as_deref())?;
        *self.cache_override.lock().unwrap() = normalized;
        self.llama_server_status().await
    }

    async fn clean_llama_server_cache(
        &self,
    ) -> anyhow::Result<meerai_common::llama_cpp::LlamaCacheCleanupResult> {
        let ov = self.cache_override.lock().unwrap().clone();
        let path = ov.unwrap_or_else(|| format!("/tmp/{}-cache", self.label));
        Ok(meerai_common::llama_cpp::LlamaCacheCleanupResult {
            path,
            removed_entries: 2,
            freed_bytes: 1024,
        })
    }

    async fn hf_download_status(&self) -> anyhow::Result<meerai_common::hf::HfDownloadStatus> {
        Ok(meerai_common::hf::HfDownloadStatus {
            state: meerai_common::hf::HfDownloadState::Idle,
            binary_found: true,
            binary_name: Some("hf".to_string()),
            download_root: Some(format!("/tmp/{}-hf-home", self.label)),
            download_root_source: Some(meerai_common::hf::HfDownloadDirSource::HfHome),
            ..Default::default()
        })
    }

    async fn start_hf_download(
        &self,
        request: meerai_common::hf::HfDownloadRequest,
    ) -> anyhow::Result<meerai_common::hf::HfDownloadStatus> {
        let validated = meerai_common::hf::validate_hf_download_request(&request)?;
        Ok(meerai_common::hf::HfDownloadStatus {
            state: meerai_common::hf::HfDownloadState::Running,
            binary_found: true,
            binary_name: Some("hf".to_string()),
            repo_id: Some(validated.repo_id),
            include: validated.include,
            download_root: Some(format!("/tmp/{}-hf-home", self.label)),
            download_root_source: Some(meerai_common::hf::HfDownloadDirSource::HfHome),
            ..Default::default()
        })
    }

    async fn cancel_hf_download(&self) -> anyhow::Result<meerai_common::hf::HfDownloadStatus> {
        Ok(meerai_common::hf::HfDownloadStatus {
            state: meerai_common::hf::HfDownloadState::Cancelled,
            binary_found: true,
            binary_name: Some("hf".to_string()),
            download_root: Some(format!("/tmp/{}-hf-home", self.label)),
            download_root_source: Some(meerai_common::hf::HfDownloadDirSource::HfHome),
            ..Default::default()
        })
    }

    async fn list_hf_models(&self) -> anyhow::Result<meerai_common::hf::HfLibrarySnapshot> {
        Ok(meerai_common::hf::HfLibrarySnapshot {
            download_root: Some(format!("/tmp/{}-hf-home", self.label)),
            download_root_source: Some(meerai_common::hf::HfDownloadDirSource::HfHome),
            download_dir_override: None,
            models: vec![meerai_common::hf::HfLocalModel {
                id: format!("org/{}-model:Q4_K_M", self.label),
                repo_id: format!("org/{}-model", self.label),
                quant: Some("Q4_K_M".to_string()),
                ollama_ref: format!("hf.co/org/{}-model:Q4_K_M", self.label),
                source: meerai_common::hf::HfModelSource::LocalDir,
                local_dir: format!("/tmp/{}-hf-home/local-models/org--model", self.label),
                model_path: format!(
                    "/tmp/{}-hf-home/local-models/org--model/model-Q4_K_M.gguf",
                    self.label
                ),
                shards: Vec::new(),
                mmproj_path: None,
                size_bytes: 2048,
            }],
        })
    }

    async fn set_hf_download_dir(
        &self,
        download_dir: Option<String>,
    ) -> anyhow::Result<meerai_common::hf::HfDownloadStatus> {
        let normalized = meerai_common::hf::validate_dir_override(download_dir.as_deref())?;
        Ok(meerai_common::hf::HfDownloadStatus {
            state: meerai_common::hf::HfDownloadState::Idle,
            binary_found: true,
            binary_name: Some("hf".to_string()),
            download_root: normalized.or_else(|| Some(format!("/tmp/{}-hf-home", self.label))),
            download_root_source: Some(meerai_common::hf::HfDownloadDirSource::ConfigOverride),
            ..Default::default()
        })
    }

    async fn delete_hf_model(
        &self,
        repo_id: &str,
    ) -> anyhow::Result<meerai_common::hf::HfLibrarySnapshot> {
        let _ = meerai_common::hf::normalize_hf_repo_id(repo_id)?;
        Ok(meerai_common::hf::HfLibrarySnapshot {
            download_root: Some(format!("/tmp/{}-hf-home", self.label)),
            download_root_source: Some(meerai_common::hf::HfDownloadDirSource::HfHome),
            download_dir_override: None,
            models: Vec::new(),
        })
    }

    async fn remove_llama_server_model(
        &self,
        model_id: &str,
    ) -> anyhow::Result<HostLlamaServerConfig> {
        let existing = self.ini_content.lock().unwrap().clone();
        let updated = remove_model_section(&existing, model_id)?;
        let parsed = validate_models_ini(&updated)?;
        *self.ini_content.lock().unwrap() = updated.clone();
        Ok(HostLlamaServerConfig {
            path: format!("/tmp/{}/llama-cpp/models.ini", self.label),
            exists: true,
            content: updated,
            models: parsed.models,
        })
    }

    async fn llama_server_config(&self) -> anyhow::Result<HostLlamaServerConfig> {
        let content = self.ini_content.lock().unwrap().clone();
        let models = meerai_common::llama_cpp::parse_models_ini(&content).models;
        Ok(HostLlamaServerConfig {
            path: format!("/tmp/{}/llama-cpp/models.ini", self.label),
            exists: true,
            content,
            models,
        })
    }

    async fn save_llama_server_config(
        &self,
        content: String,
    ) -> anyhow::Result<HostLlamaServerConfig> {
        let parsed = validate_models_ini(&content)?;
        *self.ini_content.lock().unwrap() = content.clone();
        Ok(HostLlamaServerConfig {
            path: format!("/tmp/{}/llama-cpp/models.ini", self.label),
            exists: true,
            content,
            models: parsed.models,
        })
    }

    async fn upsert_llama_server_model(
        &self,
        preset: LlamaCppModelPreset,
    ) -> anyhow::Result<HostLlamaServerConfig> {
        let existing = self.ini_content.lock().unwrap().clone();
        let updated = upsert_model_section(&existing, &preset)?;
        let parsed = validate_models_ini(&updated)?;
        *self.ini_content.lock().unwrap() = updated.clone();
        Ok(HostLlamaServerConfig {
            path: format!("/tmp/{}/llama-cpp/models.ini", self.label),
            exists: true,
            content: updated,
            models: parsed.models,
        })
    }
}

async fn send(
    addr: SocketAddr,
    method: &str,
    path: &str,
    host: &str,
    auth: &str,
    body: Option<&str>,
) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let payload = body.unwrap_or("");
    let origin = format!("http://{host}");
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: {auth}\r\nConnection: close\r\n"
    );
    if method == "POST" {
        req.push_str(&format!(
            "Origin: {origin}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        ));
    }
    req.push_str("\r\n");
    req.push_str(payload);
    stream.write_all(req.as_bytes()).await.unwrap();

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body_part) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    (status, body_part.to_string())
}

#[tokio::test]
async fn agent_and_hub_llama_cpp_routes_work_and_stay_isolated() {
    let tmp = tempfile::tempdir().unwrap();
    let store = meerai_store::Store::open(tmp.path().join("hub.db")).unwrap();
    let hub_registry = SessionRegistry::new();
    let hub_opener: Arc<dyn SessionOpener> = Arc::new(MockLlamaOpener::new("hub"));
    let secrets: Arc<dyn meerai_common::secrets::SecretStore> =
        Arc::new(meerai_common::secrets::MemorySecretStore::new());
    let hub_engine = HubEngine::new(
        HubEngineConfig {
            config_dir: Some(tmp.path().join("config")),
            data_dir: Some(tmp.path().join("data")),
            runtime: HubRuntimeConfig::default(),
        },
        store,
        Arc::clone(&hub_opener),
        Arc::clone(&hub_registry),
        secrets,
    )
    .unwrap();

    let mut cfg = ServeConfig::local_loopback(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        ServeAuth::from_parts(
            Some("meerai".to_string()),
            Some(ServeSecret::validate(TEST_SECRET).unwrap()),
        ),
    );
    cfg.hub = Some(HubMountConfig {
        engine: hub_engine,
        opener: hub_opener,
        registry: hub_registry,
        instructions: Arc::new(StaticInstructionWriter),
    });

    let agent_opener: Arc<dyn SessionOpener> = Arc::new(MockLlamaOpener::new("agent"));
    let server = start_server(cfg, agent_opener, SessionRegistry::new())
        .await
        .unwrap();
    let host = format!("127.0.0.1:{}", server.addr.port());
    let auth = format!("Basic {}", STANDARD.encode(format!("meerai:{TEST_SECRET}")));

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/providers/llama-cpp/probe",
        &host,
        &auth,
        Some("{}"),
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("agent-model"), "{body}");

    let (st, body) = send(
        server.addr,
        "GET",
        "/api/providers/llama-cpp/server",
        &host,
        &auth,
        None,
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("/tmp/agent/llama-cpp/models.ini"), "{body}");
    assert!(body.contains("recentLogs"), "{body}");
    assert!(body.contains("/tmp/agent-cache"), "{body}");
    assert!(body.contains("\"cacheSource\":\"llama_cache\""), "{body}");

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/providers/llama-cpp/config",
        &host,
        &auth,
        Some(r#"{"content":"[*]\nnot valid line"}"#),
    )
    .await;
    assert_eq!(st, 400, "{body}");

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/providers/llama-cpp/config/model",
        &host,
        &auth,
        Some(r#"{"id":"muse:IQ3_S","ctxSize":131072}"#),
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("[muse:IQ3_S]"), "{body}");

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/hub/providers/llama-cpp/probe",
        &host,
        &auth,
        Some("{}"),
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("hub-model"), "{body}");
    assert!(!body.contains("agent-model"), "{body}");

    let (st, body) = send(
        server.addr,
        "GET",
        "/api/hub/providers/llama-cpp/config",
        &host,
        &auth,
        None,
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("/tmp/hub/llama-cpp/models.ini"), "{body}");
    assert!(!body.contains("[muse:IQ3_S]"), "{body}");

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/providers/llama-cpp/cache",
        &host,
        &auth,
        Some(r#"{"cacheDir":"/tmp/agent-override"}"#),
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(
        body.contains("\"cacheDir\":\"/tmp/agent-override\""),
        "{body}"
    );
    assert!(body.contains("\"cacheSource\":\"override\""), "{body}");
    assert!(
        body.contains("\"cacheDirOverride\":\"/tmp/agent-override\""),
        "{body}"
    );

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/providers/llama-cpp/cache/clean",
        &host,
        &auth,
        Some("{}"),
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("\"path\":\"/tmp/agent-override\""), "{body}");
    assert!(body.contains("\"removedEntries\":2"), "{body}");
    assert!(body.contains("\"freedBytes\":1024"), "{body}");

    let (st, body) = send(
        server.addr,
        "GET",
        "/api/hub/providers/llama-cpp/server",
        &host,
        &auth,
        None,
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("/tmp/hub-cache"), "{body}");
    assert!(!body.contains("/tmp/agent-override"), "{body}");

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/hub/providers/llama-cpp/cache",
        &host,
        &auth,
        Some(r#"{"cacheDir":"/tmp/hub-override"}"#),
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(
        body.contains("\"cacheDir\":\"/tmp/hub-override\""),
        "{body}"
    );

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/hub/providers/llama-cpp/cache/clean",
        &host,
        &auth,
        Some("{}"),
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("\"path\":\"/tmp/hub-override\""), "{body}");

    let (st, body) = send(
        server.addr,
        "GET",
        "/api/providers/llama-cpp/hf-download",
        &host,
        &auth,
        None,
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("\"state\":\"idle\""), "{body}");
    assert!(body.contains("/tmp/agent-hf-home"), "{body}");

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/providers/llama-cpp/hf-download",
        &host,
        &auth,
        Some(r#"{"repoId":"-bad/repo"}"#),
    )
    .await;
    assert_eq!(st, 400, "{body}");

    let (st, body) = send(
        server.addr,
        "GET",
        "/api/hub/providers/llama-cpp/hf-download",
        &host,
        &auth,
        None,
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("/tmp/hub-hf-home"), "{body}");
    assert!(!body.contains("/tmp/agent-hf-home"), "{body}");

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/hub/providers/llama-cpp/hf-download",
        &host,
        &auth,
        Some(r#"{"repoId":"-bad/repo"}"#),
    )
    .await;
    assert_eq!(st, 400, "{body}");

    let (st, body) = send(server.addr, "GET", "/api/hf/models", &host, &auth, None).await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("hf.co/org/agent-model:Q4_K_M"), "{body}");
    assert!(!body.contains("hub-model"), "{body}");

    let (st, body) = send(server.addr, "GET", "/api/hub/hf/models", &host, &auth, None).await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("hf.co/org/hub-model:Q4_K_M"), "{body}");
    assert!(!body.contains("agent-model"), "{body}");

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/hf/config",
        &host,
        &auth,
        Some(r#"{"downloadDir":"/tmp/custom-hf-shared"}"#),
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("/tmp/custom-hf-shared"), "{body}");

    let (st, body) = send(
        server.addr,
        "GET",
        "/api/hub/hf/download",
        &host,
        &auth,
        None,
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("/tmp/hub-hf-home"), "{body}");
    assert!(!body.contains("/tmp/agent-hf-home"), "{body}");

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/providers/llama-cpp/config/model/remove",
        &host,
        &auth,
        Some(r#"{"id":"muse:IQ3_S"}"#),
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(!body.contains("[muse:IQ3_S]"), "{body}");

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/hub/hf/models/delete",
        &host,
        &auth,
        Some(r#"{"repoId":"org/hub-model"}"#),
    )
    .await;
    assert_eq!(st, 200, "{body}");
    assert!(body.contains("/tmp/hub-hf-home"), "{body}");
    assert!(!body.contains("/tmp/agent-hf-home"), "{body}");
    assert!(body.contains("\"models\":[]"), "{body}");

    let (st, body) = send(
        server.addr,
        "POST",
        "/api/hub/hf/models/delete",
        &host,
        &auth,
        Some(r#"{"repoId":"-bad/repo"}"#),
    )
    .await;
    assert_eq!(st, 400, "{body}");

    server.shutdown().await.unwrap();
}
