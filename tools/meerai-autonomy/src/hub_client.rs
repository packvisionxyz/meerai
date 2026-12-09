use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use reqwest::Client;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HOST, ORIGIN};
use serde::{Deserialize, Serialize};

use crate::config::AutonomyConfig;
use crate::error::{AutonomyError, Result};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HubHealth {
    pub status: String,
    pub workspaces: usize,
    pub agents: usize,
    pub active_sessions: usize,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct HubRunSummary {
    pub id: String,
    pub agent_id: String,
    pub state: String,
    pub started_at_ms: u64,
    #[serde(default)]
    pub est_cost_usd: Option<f64>,
}

impl HubRunSummary {
    pub fn is_active(&self) -> bool {
        matches!(self.state.as_str(), "running" | "queued")
    }

    pub fn is_broken(&self) -> bool {
        matches!(self.state.as_str(), "interrupted" | "failed" | "cancelled")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HubAgentSummary {
    pub id: String,
    pub name: String,
    pub workspace: String,
    pub role: String,
    pub state: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RunStarted {
    pub session_id: String,
}

#[derive(Clone, Debug)]
pub struct HubClient {
    http: Client,
    base_url: String,
    host_header: String,
    origin_header: String,
    basic_auth_header: String,
}

impl HubClient {
    pub fn from_config(config: &AutonomyConfig) -> Result<Self> {
        Self::new(
            config.web_port,
            &config.serve_user,
            config.serve_secret.expose(),
        )
    }

    pub fn new(port: u16, user: &str, secret: &str) -> Result<Self> {
        let http = Client::builder()
            .no_proxy()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|err| AutonomyError::HubHttp {
                status: None,
                message: format!("failed to build HTTP client: {err}"),
            })?;
        let host_header = format!("127.0.0.1:{port}");
        let origin_header = format!("http://{host_header}");
        let encoded = STANDARD.encode(format!("{user}:{secret}"));
        Ok(Self {
            http,
            base_url: origin_header.clone(),
            host_header,
            origin_header,
            basic_auth_header: format!("Basic {encoded}"),
        })
    }

    pub async fn health(&self) -> Result<HubHealth> {
        self.get_json("/api/hub/health").await
    }

    pub async fn list_runs(&self, workspace: Option<&str>) -> Result<Vec<HubRunSummary>> {
        let target = self.url_with_workspace("/api/hub/runs", workspace)?;
        let req = self
            .http
            .get(target)
            .header(AUTHORIZATION, &self.basic_auth_header)
            .header(HOST, &self.host_header);
        send_json(req).await
    }

    pub async fn list_agents(&self, workspace: Option<&str>) -> Result<Vec<HubAgentSummary>> {
        let target = self.url_with_workspace("/api/hub/agents", workspace)?;
        let req = self
            .http
            .get(target)
            .header(AUTHORIZATION, &self.basic_auth_header)
            .header(HOST, &self.host_header);
        send_json(req).await
    }

    fn url_with_workspace(&self, path: &str, workspace: Option<&str>) -> Result<url::Url> {
        let mut target = url::Url::parse(&format!("{}{}", self.base_url, path)).map_err(|err| {
            AutonomyError::HubHttp {
                status: None,
                message: format!("invalid hub URL: {err}"),
            }
        })?;
        if let Some(ws) = workspace {
            target.query_pairs_mut().append_pair("workspace", ws);
        }
        Ok(target)
    }

    pub async fn pause_agent(&self, agent_id: &str) -> Result<()> {
        let path = format!("/api/hub/agents/{agent_id}/pause");
        self.post_empty(&path).await
    }

    pub async fn resume_agent(&self, agent_id: &str) -> Result<()> {
        let path = format!("/api/hub/agents/{agent_id}/resume");
        self.post_empty(&path).await
    }

    pub async fn run_agent(
        &self,
        agent_id: &str,
        prompt: &str,
        new_thread: bool,
    ) -> Result<RunStarted> {
        #[derive(Serialize)]
        struct Body<'a> {
            prompt: &'a str,
            new_thread: bool,
        }
        let path = format!("/api/hub/agents/{agent_id}/run");
        self.post_json(&path, &Body { prompt, new_thread }).await
    }

    pub async fn create_task(
        &self,
        workspace: &str,
        title: &str,
        goal: &str,
        summary: Option<&str>,
    ) -> Result<()> {
        #[derive(Serialize)]
        struct Body<'a> {
            workspace: &'a str,
            title: &'a str,
            goal: &'a str,
            status: &'static str,
            summary: Option<&'a str>,
        }
        let _: serde_json::Value = self
            .post_json(
                "/api/hub/tasks",
                &Body {
                    workspace,
                    title,
                    goal,
                    status: "blocked",
                    summary,
                },
            )
            .await?;
        Ok(())
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        let req = self
            .http
            .get(format!("{}{}", self.base_url, path))
            .header(AUTHORIZATION, &self.basic_auth_header)
            .header(HOST, &self.host_header);
        send_json(req).await
    }

    async fn post_empty(&self, path: &str) -> Result<()> {
        let _: serde_json::Value = self.post_json(path, &serde_json::json!({})).await?;
        Ok(())
    }

    async fn post_json<B: Serialize, T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T> {
        let req = self
            .http
            .post(format!("{}{}", self.base_url, path))
            .header(AUTHORIZATION, &self.basic_auth_header)
            .header(HOST, &self.host_header)
            .header(ORIGIN, &self.origin_header)
            .header(CONTENT_TYPE, "application/json")
            .json(body);
        send_json(req).await
    }
}

async fn send_json<T: serde::de::DeserializeOwned>(req: reqwest::RequestBuilder) -> Result<T> {
    let resp = req.send().await.map_err(|err| AutonomyError::HubHttp {
        status: None,
        message: err.to_string(),
    })?;
    let status = resp.status();
    let bytes = resp.bytes().await.map_err(|err| AutonomyError::HubHttp {
        status: Some(status.as_u16()),
        message: err.to_string(),
    })?;
    if !status.is_success() {
        let detail = String::from_utf8_lossy(&bytes).trim().to_string();
        return Err(AutonomyError::HubHttp {
            status: Some(status.as_u16()),
            message: detail,
        });
    }
    serde_json::from_slice(&bytes).map_err(|err| AutonomyError::HubHttp {
        status: Some(status.as_u16()),
        message: format!("invalid JSON response: {err}"),
    })
}

pub fn daily_spend_usd(runs: &[HubRunSummary], utc_day_start_ms: u64) -> f64 {
    runs.iter()
        .filter(|run| run.started_at_ms >= utc_day_start_ms)
        .filter_map(|run| run.est_cost_usd)
        .filter(|cost| cost.is_finite() && *cost > 0.0)
        .sum()
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::sync::{Arc, Mutex};

    use bytes::Bytes;
    use http::{Method, Request, Response, StatusCode};
    use http_body_util::{BodyExt, Full};
    use hyper::body::Incoming;
    use hyper::server::conn::http1;
    use hyper::service::service_fn;
    use hyper_util::rt::TokioIo;
    use tokio::net::TcpListener;

    use super::*;

    #[derive(Debug, Clone)]
    struct RecordedReq {
        method: String,
        path: String,
        auth: Option<String>,
        host: Option<String>,
        origin: Option<String>,
        content_type: Option<String>,
    }

    async fn spawn_mock_hub() -> (u16, Arc<Mutex<Vec<RecordedReq>>>) {
        let listener = match TcpListener::bind("127.0.0.1:0").await {
            Ok(listener) => listener,
            Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                eprintln!("skipping: the sandbox denies loopback bind ({err})");
                return (0, Arc::new(Mutex::new(Vec::new())));
            }
            Err(err) => panic!("bind loopback listener: {err}"),
        };
        let port = listener.local_addr().unwrap().port();
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let rec_clone = Arc::clone(&recorded);
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let rec = Arc::clone(&rec_clone);
                tokio::spawn(async move {
                    let io = TokioIo::new(stream);
                    let svc = service_fn(move |req: Request<Incoming>| {
                        let rec = Arc::clone(&rec);
                        async move {
                            let method = req.method().clone();
                            let path = req.uri().path().to_string();
                            let headers = req.headers().clone();
                            let _ = req.into_body().collect().await;
                            rec.lock().unwrap().push(RecordedReq {
                                method: method.to_string(),
                                path: path.clone(),
                                auth: headers
                                    .get(AUTHORIZATION)
                                    .and_then(|v| v.to_str().ok())
                                    .map(str::to_string),
                                host: headers
                                    .get(HOST)
                                    .and_then(|v| v.to_str().ok())
                                    .map(str::to_string),
                                origin: headers
                                    .get(ORIGIN)
                                    .and_then(|v| v.to_str().ok())
                                    .map(str::to_string),
                                content_type: headers
                                    .get(CONTENT_TYPE)
                                    .and_then(|v| v.to_str().ok())
                                    .map(str::to_string),
                            });
                            let body = match (method, path.as_str()) {
                                (Method::GET, "/api/hub/health") => {
                                    r#"{"status":"ok","workspaces":1,"agents":1,"active_sessions":0}"#
                                }
                                (Method::GET, "/api/hub/runs") => {
                                    r#"[{"id":"r1","agent_id":"a1","state":"done","started_at_ms":1000,"est_cost_usd":0.5}]"#
                                }
                                (Method::POST, p) if p.ends_with("/run") => {
                                    r#"{"session_id":"s1"}"#
                                }
                                _ => r#"{"ok":true}"#,
                            };
                            Ok::<_, Infallible>(
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .body(Full::new(Bytes::from(body)))
                                    .unwrap(),
                            )
                        }
                    });
                    let _ = http1::Builder::new().serve_connection(io, svc).await;
                });
            }
        });
        (port, recorded)
    }

    #[tokio::test]
    async fn client_sends_required_auth_host_origin_and_json_headers() {
        let (port, recorded) = spawn_mock_hub().await;
        if port == 0 {
            return;
        }
        let client = HubClient::new(port, "meerai", "secret123").unwrap();

        let health = client.health().await.unwrap();
        assert_eq!(health.status, "ok");
        let runs = client.list_runs(Some("/tmp/ws")).await.unwrap();
        assert_eq!(runs.len(), 1);
        client.pause_agent("a1").await.unwrap();
        client.resume_agent("a1").await.unwrap();
        let started = client.run_agent("a1", "wake up", false).await.unwrap();
        assert_eq!(started.session_id, "s1");
        client
            .create_task("/tmp/ws", "title", "goal", Some("detail"))
            .await
            .unwrap();

        let log = recorded.lock().unwrap();
        assert_eq!(log.len(), 6);
        let expected_auth = format!("Basic {}", STANDARD.encode("meerai:secret123"));
        let expected_host = format!("127.0.0.1:{port}");
        let expected_origin = format!("http://127.0.0.1:{port}");
        for entry in log.iter() {
            assert!(entry.path.starts_with("/api/hub/"));
            assert_eq!(entry.auth.as_deref(), Some(expected_auth.as_str()));
            assert_eq!(entry.host.as_deref(), Some(expected_host.as_str()));
            if entry.method == "POST" {
                assert_eq!(entry.origin.as_deref(), Some(expected_origin.as_str()));
                assert_eq!(entry.content_type.as_deref(), Some("application/json"));
            }
        }
    }

    #[test]
    fn daily_spend_sums_only_runs_since_utc_day_start() {
        let day_start = 1_700_000_000_000;
        let runs = vec![
            HubRunSummary {
                id: "old".into(),
                agent_id: "a".into(),
                state: "done".into(),
                started_at_ms: day_start - 1,
                est_cost_usd: Some(9.99),
            },
            HubRunSummary {
                id: "today1".into(),
                agent_id: "a".into(),
                state: "done".into(),
                started_at_ms: day_start,
                est_cost_usd: Some(1.25),
            },
            HubRunSummary {
                id: "today2".into(),
                agent_id: "a".into(),
                state: "running".into(),
                started_at_ms: day_start + 500,
                est_cost_usd: Some(0.75),
            },
        ];
        assert!((daily_spend_usd(&runs, day_start) - 2.0).abs() < 1e-9);
    }
}
