use meerai_protocol::studio::{
    CopyStudioProvidersResponse, CreateStudioProjectRequest, StudioManifestResponse,
    StudioProjectDto, StudioProjectsResponse, StudioSseEvent, StudioTemplateDto,
    StudioTemplatesResponse, UpdateStudioManifestRequest, UpdateStudioModulesRequest,
};
use meerai_store::{StudioKind, StudioModule, StudioProject};
use meerai_studio::{CreateStudioProjectInput, StudioError, StudioEvent, StudioTemplateCategory};
use tokio::sync::{broadcast, mpsc, watch};

use super::*;

pub(super) async fn dispatch_studio_api(
    state: &Arc<AppState>,
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    method: &Method,
    path: &str,
) -> Response<RespBody> {
    match *method {
        Method::GET => dispatch_get(state, mount, req, path).await,
        Method::POST => dispatch_post(state, mount, req, path).await,
        Method::PUT => dispatch_put(mount, req, path).await,
        Method::DELETE => dispatch_delete(mount, req, path).await,
        _ => method_not_allowed(),
    }
}

async fn dispatch_get(
    state: &Arc<AppState>,
    mount: &Arc<StudioMount>,
    _req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    match path {
        "/api/studio/templates" => {
            let templates = mount
                .engine
                .list_templates()
                .into_iter()
                .map(|t| StudioTemplateDto {
                    id: t.id,
                    name: t.name,
                    tagline: t.tagline,
                    description: t.description,
                    studio_kind: t.studio_kind.as_str().to_string(),
                    modules: t
                        .modules
                        .into_iter()
                        .map(|m| m.as_str().to_string())
                        .collect(),
                    target_runtime: t.target_runtime,
                    category: match t.category {
                        StudioTemplateCategory::Flagship => "flagship",
                        StudioTemplateCategory::Extended => "extended",
                        StudioTemplateCategory::Hybrid => "hybrid",
                    }
                    .to_string(),
                    asset_roots: t.asset_roots,
                })
                .collect();
            json_response(StatusCode::OK, &StudioTemplatesResponse { templates })
        }
        "/api/studio/projects" => match mount.engine.list_projects() {
            Ok(projects) => json_response(
                StatusCode::OK,
                &StudioProjectsResponse {
                    projects: projects.into_iter().map(map_project).collect(),
                },
            ),
            Err(err) => studio_err_response(err),
        },
        "/api/studio/providers" => providers::handle_get_providers_with(&mount.opener).await,
        "/api/studio/events" => handle_events(state, mount),
        _ => {
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/manifest") {
                return match mount.engine.read_manifest(id) {
                    Ok(doc) => json_response(
                        StatusCode::OK,
                        &StudioManifestResponse {
                            project_id: doc.project_id,
                            rel_path: doc.rel_path,
                            content: doc.content,
                            sha256: doc.sha256,
                            studio_kind: doc.manifest.studio_kind.as_str().to_string(),
                            modules: doc
                                .manifest
                                .modules
                                .into_iter()
                                .map(|m| m.as_str().to_string())
                                .collect(),
                            target_runtime: doc.manifest.target_runtime,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_single_id(path, "/api/studio/projects/") {
                return match mount.engine.get_project(id) {
                    Ok(project) => json_response(StatusCode::OK, &map_project(project)),
                    Err(err) => studio_err_response(err),
                };
            }
            not_found()
        }
    }
}

async fn dispatch_post(
    state: &Arc<AppState>,
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    match path {
        "/api/studio/projects" => {
            let body: CreateStudioProjectRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let studio_kind = match body.studio_kind.as_deref() {
                Some(raw) => match StudioKind::parse(raw) {
                    Ok(kind) => Some(kind),
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &err.to_string(),
                        );
                    }
                },
                None => None,
            };
            let modules = match body.modules {
                Some(raw_list) => match parse_modules(&raw_list) {
                    Ok(parsed) => Some(parsed),
                    Err(msg) => {
                        return json_error(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, &msg);
                    }
                },
                None => None,
            };
            match mount.engine.create_project(CreateStudioProjectInput {
                name: body.name,
                root_path: PathBuf::from(body.root_path),
                template_id: body.template_id,
                studio_kind,
                modules,
                target_runtime: body.target_runtime,
                scaffold: body.scaffold,
            }) {
                Ok(project) => json_response(StatusCode::CREATED, &map_project(project)),
                Err(err) => studio_err_response(err),
            }
        }
        "/api/studio/providers/copy-from-agent" => {
            super::drain_body(req.into_body()).await;
            let entries = match state.opener.list_vault_provider_credentials().await {
                Ok(entries) => entries,
                Err(err) => return studio_err_response(StudioError::Internal(err.to_string())),
            };
            match mount.opener.import_provider_credentials(entries).await {
                Ok((copied, skipped)) => {
                    mount.registry.emit_providers_updated();
                    json_response(
                        StatusCode::OK,
                        &CopyStudioProvidersResponse { copied, skipped },
                    )
                }
                Err(err) => studio_err_response(StudioError::Internal(err.to_string())),
            }
        }
        "/api/studio/providers/custom" => {
            providers::handle_save_custom_provider_with(&mount.opener, &mount.registry, req).await
        }
        "/api/studio/providers/reset-vault" => {
            super::drain_body(req.into_body()).await;
            providers::handle_reset_vault_with(&mount.opener, &mount.registry).await
        }
        _ => {
            if let Some(provider_id) = extract_segment(path, "/api/studio/providers/", "/probe") {
                return providers::handle_probe_provider_models_with(
                    &mount.opener,
                    &mount.registry,
                    provider_id,
                )
                .await;
            }
            if let Some(provider_id) =
                extract_segment(path, "/api/studio/providers/", "/oauth/chatgpt/start")
            {
                super::drain_body(req.into_body()).await;
                return providers::handle_chatgpt_start_with(
                    state,
                    &mount.opener,
                    &mount.registry,
                    provider_id,
                )
                .await;
            }
            if let Some((provider_id, attempt_id)) = extract_oauth_attempt(path, "/paste") {
                return providers::handle_chatgpt_paste(state, provider_id, attempt_id, req).await;
            }
            if let Some((provider_id, attempt_id)) = extract_oauth_attempt(path, "/cancel") {
                super::drain_body(req.into_body()).await;
                return providers::handle_chatgpt_cancel(state, provider_id, attempt_id);
            }
            not_found()
        }
    }
}

async fn dispatch_put(
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    if let Some(id) = extract_segment(path, "/api/studio/projects/", "/manifest") {
        let body: UpdateStudioManifestRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount
            .engine
            .update_manifest(id, &body.content, body.base_sha256.as_deref())
        {
            Ok(doc) => json_response(
                StatusCode::OK,
                &StudioManifestResponse {
                    project_id: doc.project_id,
                    rel_path: doc.rel_path,
                    content: doc.content,
                    sha256: doc.sha256,
                    studio_kind: doc.manifest.studio_kind.as_str().to_string(),
                    modules: doc
                        .manifest
                        .modules
                        .into_iter()
                        .map(|m| m.as_str().to_string())
                        .collect(),
                    target_runtime: doc.manifest.target_runtime,
                },
            ),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(id) = extract_segment(path, "/api/studio/projects/", "/modules") {
        let body: UpdateStudioModulesRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let modules = match parse_modules(&body.modules) {
            Ok(parsed) => parsed,
            Err(msg) => {
                return json_error(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, &msg);
            }
        };
        return match mount
            .engine
            .update_modules(id, modules, body.base_sha256.as_deref())
        {
            Ok(project) => json_response(StatusCode::OK, &map_project(project)),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(provider_id) = extract_segment(path, "/api/studio/providers/", "/key") {
        return providers::handle_set_api_key_with(
            &mount.opener,
            &mount.registry,
            provider_id,
            req,
        )
        .await;
    }
    if let Some(provider_id) = extract_segment(path, "/api/studio/providers/", "/base-url") {
        return providers::handle_set_base_url_with(
            &mount.opener,
            &mount.registry,
            provider_id,
            req,
        )
        .await;
    }
    if let Some(provider_id) = extract_segment(path, "/api/studio/providers/", "/context-window") {
        return providers::handle_set_model_context_window_with(
            &mount.opener,
            &mount.registry,
            provider_id,
            req,
        )
        .await;
    }
    not_found()
}

async fn dispatch_delete(
    mount: &Arc<StudioMount>,
    _req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    if let Some(id) = extract_single_id(path, "/api/studio/projects/") {
        return match mount.engine.delete_project(id) {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "deleted": true })),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(provider_id) = extract_segment(path, "/api/studio/providers/", "/key") {
        return providers::handle_remove_credential_with(
            &mount.opener,
            &mount.registry,
            provider_id,
        )
        .await;
    }
    if let Some(provider_id) = extract_single_id(path, "/api/studio/providers/")
        && !matches!(provider_id, "custom" | "copy-from-agent" | "reset-vault")
    {
        return providers::handle_delete_custom_provider_with(
            &mount.opener,
            &mount.registry,
            provider_id,
        )
        .await;
    }
    not_found()
}

fn handle_events(state: &Arc<AppState>, mount: &Arc<StudioMount>) -> Response<RespBody> {
    let mut studio_rx = mount.engine.subscribe();
    let mut stop_rx: watch::Receiver<bool> = state.shutdown_rx.clone();
    let (tx, rx) = mpsc::channel::<Result<Frame<Bytes>, Infallible>>(SSE_CHANNEL_CAPACITY);
    let mut seq = 0u64;

    tokio::spawn(async move {
        let mut keepalive = tokio::time::interval(SSE_KEEPALIVE_INTERVAL);
        keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = stop_rx.changed() => break,
                _ = keepalive.tick() => {
                    if tx.send(Ok(Frame::data(Bytes::from_static(b": keepalive\n\n")))).await.is_err() {
                        break;
                    }
                }
                ev = studio_rx.recv() => {
                    match ev {
                        Ok(event) => {
                            let dto = match event {
                                StudioEvent::ProjectUpdated { project_id } => {
                                    StudioSseEvent::ProjectUpdated { project_id }
                                }
                                StudioEvent::ProjectRemoved { project_id } => {
                                    StudioSseEvent::ProjectRemoved { project_id }
                                }
                            };
                            let Ok(json) = serde_json::to_string(&dto) else {
                                continue;
                            };
                            seq += 1;
                            let frame = format!("id: {seq}\ndata: {json}\n\n");
                            if tx.send(Ok(Frame::data(Bytes::from(frame)))).await.is_err() {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    });

    Response::builder()
        .status(StatusCode::OK)
        .header(
            http::header::CONTENT_TYPE,
            "text/event-stream; charset=utf-8",
        )
        .header(http::header::CACHE_CONTROL, "no-store")
        .header("X-Accel-Buffering", "no")
        .body(BoxBody::new(StreamBody::new(ReceiverStream::new(rx))))
        .unwrap_or_else(|_| internal_error("failed to build studio SSE stream"))
}

fn map_project(project: StudioProject) -> StudioProjectDto {
    StudioProjectDto {
        id: project.id,
        root_path: project.root_path,
        name: project.name,
        studio_kind: project.studio_kind.as_str().to_string(),
        modules: project
            .modules
            .into_iter()
            .map(|m| m.as_str().to_string())
            .collect(),
        target_runtime: project.target_runtime,
        manifest_sha256: project.manifest_sha256,
        last_indexed_at_ms: project.last_indexed_at_ms,
        created_at_ms: project.created_at_ms,
        updated_at_ms: project.updated_at_ms,
    }
}

fn parse_modules(raw_list: &[String]) -> Result<Vec<StudioModule>, String> {
    raw_list
        .iter()
        .map(|item| StudioModule::parse(item).map_err(|err| err.to_string()))
        .collect()
}

fn studio_err_response(err: StudioError) -> Response<RespBody> {
    let (status, code) = match &err {
        StudioError::NotFound(_) => (StatusCode::NOT_FOUND, ApiErrorCode::NotFound),
        StudioError::InvalidInput(_) => (StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest),
        StudioError::AlreadyExists(_) | StudioError::Conflict(_) => {
            (StatusCode::CONFLICT, ApiErrorCode::ConflictStale)
        }
        StudioError::Io(_) | StudioError::Internal(_) => {
            (StatusCode::INTERNAL_SERVER_ERROR, ApiErrorCode::Internal)
        }
    };
    let message = match &err {
        StudioError::Io(_) | StudioError::Internal(_) => "studio internal error".to_string(),
        other => other.to_string(),
    };
    json_error(status, code, &message)
}

fn extract_segment<'a>(path: &'a str, prefix: &str, suffix: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(prefix)?;
    let id = rest.strip_suffix(suffix)?;
    if id.is_empty() || id.contains('/') {
        None
    } else {
        Some(id)
    }
}

fn extract_single_id<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    let id = path.strip_prefix(prefix)?;
    if id.is_empty() || id.contains('/') {
        None
    } else {
        Some(id)
    }
}

fn extract_oauth_attempt<'a>(path: &'a str, suffix: &str) -> Option<(&'a str, &'a str)> {
    let rest = path.strip_prefix("/api/studio/providers/")?;
    let trimmed = rest.strip_suffix(suffix)?;
    let (provider_id, attempt_id) = trimmed.split_once("/oauth/chatgpt/")?;
    if provider_id.is_empty()
        || attempt_id.is_empty()
        || provider_id.contains('/')
        || attempt_id.contains('/')
    {
        None
    } else {
        Some((provider_id, attempt_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use meerai_common::secrets::{Credential, MemorySecretStore};
    use meerai_host::OpenedSession;
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;
    use meerai_studio::{StudioEngine, StudioEngineConfig};

    struct TestOpener {
        creds: Mutex<Vec<(String, Credential)>>,
    }

    impl TestOpener {
        fn new(initial: Vec<(String, Credential)>) -> Self {
            Self {
                creds: Mutex::new(initial),
            }
        }
    }

    #[async_trait]
    impl SessionOpener for TestOpener {
        async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(
            &self,
            _id: &SessionId,
            _turn: &TurnId,
        ) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
            Ok(false)
        }
        async fn list_vault_provider_credentials(
            &self,
        ) -> anyhow::Result<Vec<(String, Credential)>> {
            Ok(self.creds.lock().unwrap().clone())
        }
        async fn import_provider_credentials(
            &self,
            entries: Vec<(String, Credential)>,
        ) -> anyhow::Result<(usize, usize)> {
            let mut guard = self.creds.lock().unwrap();
            let mut copied = 0usize;
            let mut skipped = 0usize;
            for (k, v) in entries {
                if guard.iter().any(|(ek, _)| ek == &k) {
                    skipped += 1;
                } else {
                    guard.push((k, v));
                    copied += 1;
                }
            }
            Ok((copied, skipped))
        }
    }

    #[tokio::test]
    async fn studio_routes_serve_health_templates_projects_manifest_lock_and_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(":memory:").unwrap();
        let agent_opener: Arc<dyn SessionOpener> = Arc::new(TestOpener::new(vec![(
            "openai".to_string(),
            Credential::ApiKey("sk-agent".to_string()),
        )]));
        let studio_opener: Arc<dyn SessionOpener> = Arc::new(TestOpener::new(Vec::new()));
        let studio_registry = SessionRegistry::new();
        let engine = StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::clone(&studio_opener),
            Arc::clone(&studio_registry),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();

        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.studio = Some(StudioMountConfig {
            engine,
            opener: studio_opener,
            registry: studio_registry,
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let client = reqwest::Client::new();

        let health: HealthResponse = client
            .get(format!("{base}/api/health"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(health.studio_enabled);
        assert!(!health.hub_enabled);

        let templates: StudioTemplatesResponse = client
            .get(format!("{base}/api/studio/templates"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(templates.templates.len() >= 10);

        let origin = format!("http://{}", server.addr);
        let create_resp = client
            .post(format!("{base}/api/studio/projects"))
            .header("Origin", &origin)
            .json(&CreateStudioProjectRequest {
                name: "Demo".to_string(),
                root_path: tmp.path().join("demo").to_string_lossy().to_string(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec!["game".to_string(), "audio".to_string()]),
                target_runtime: None,
                scaffold: true,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(create_resp.status(), StatusCode::CREATED);
        let project: StudioProjectDto = create_resp.json().await.unwrap();
        assert_eq!(project.modules, vec!["game", "audio"]);

        let stale = client
            .put(format!(
                "{base}/api/studio/projects/{}/manifest",
                project.id
            ))
            .header("Origin", &origin)
            .json(&UpdateStudioManifestRequest {
                content: r#"{"project_name":"Demo","studio_kind":"game","modules":["game"]}"#
                    .to_string(),
                base_sha256: Some("stale".to_string()),
            })
            .send()
            .await
            .unwrap();
        assert_eq!(stale.status(), StatusCode::CONFLICT);

        let copied: CopyStudioProvidersResponse = client
            .post(format!("{base}/api/studio/providers/copy-from-agent"))
            .header("Origin", &origin)
            .json(&serde_json::json!({}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(copied.copied, 1);

        let del = client
            .delete(format!("{base}/api/studio/projects/{}", project.id))
            .header("Origin", &origin)
            .send()
            .await
            .unwrap();
        assert_eq!(del.status(), StatusCode::OK);
        assert!(tmp.path().join("demo/.meerai/studio.jsonc").is_file());

        server.shutdown().await.unwrap();
    }
}
