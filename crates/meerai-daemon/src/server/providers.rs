use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ProviderRouteStyle {
    Agent,
    Hub,
    Studio,
}

impl ProviderRouteStyle {
    fn prefix(self) -> &'static str {
        match self {
            Self::Agent => "/api",
            Self::Hub => "/api/hub",
            Self::Studio => "/api/studio",
        }
    }

    fn emit_all_on_local_change(self) -> bool {
        matches!(self, Self::Agent)
    }
}

fn ok_json() -> Response<RespBody> {
    json_response(StatusCode::OK, &serde_json::json!({ "ok": true }))
}

fn ok_or_bad_req<T: Serialize, E: std::fmt::Display>(res: Result<T, E>) -> Response<RespBody> {
    match res {
        Ok(val) => json_response(StatusCode::OK, &val),
        Err(err) => bad_req(err),
    }
}

fn internal_err(msg: impl std::fmt::Display) -> Response<RespBody> {
    json_error(
        StatusCode::INTERNAL_SERVER_ERROR,
        ApiErrorCode::Internal,
        &msg.to_string(),
    )
}

async fn providers_snapshot_or_500(
    opener: &Arc<dyn SessionOpener>,
) -> ApiResult<meerai_protocol::ProvidersResponse> {
    opener
        .providers_snapshot()
        .await
        .map(mapper::map_providers)
        .map_err(|err| internal_err(format!("failed to list providers: {err}")))
}

fn emit_local_change(
    style: ProviderRouteStyle,
    state: &AppState,
    resp: Response<RespBody>,
) -> Response<RespBody> {
    if style.emit_all_on_local_change() && resp.status().is_success() {
        state.emit_all_providers_updated();
    }
    resp
}

fn extract_action<'a>(subpath: &'a str, suffix: &str) -> Option<&'a str> {
    let rest = subpath.strip_prefix("/providers/")?;
    let id = rest.strip_suffix(&format!("/{suffix}"))?;
    (!id.is_empty() && !id.contains('/')).then_some(id)
}

fn extract_single_id<'a>(subpath: &'a str, exclude: &[&str]) -> Option<&'a str> {
    let rest = subpath.strip_prefix("/providers/")?;
    (!rest.is_empty() && !rest.contains('/') && !exclude.contains(&rest)).then_some(rest)
}

fn extract_chatgpt_attempt<'a>(
    subpath: &'a str,
    marker: &str,
    action: &str,
) -> Option<(&'a str, &'a str)> {
    let rest = subpath.strip_prefix("/providers/")?;
    let (id, tail) = rest.split_once(marker)?;
    let attempt = tail.strip_suffix(&format!("/{action}"))?;
    (!id.is_empty() && !id.contains('/') && !attempt.is_empty() && !attempt.contains('/'))
        .then_some((id, attempt))
}

#[allow(clippy::result_large_err)]
pub(super) async fn try_dispatch_provider_route(
    state: &Arc<AppState>,
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    style: ProviderRouteStyle,
    method: &Method,
    path: &str,
    req: Request<Incoming>,
) -> Result<Response<RespBody>, Request<Incoming>> {
    let Some(subpath) = path.strip_prefix(style.prefix()) else {
        return Err(req);
    };
    match *method {
        Method::GET => match subpath {
            "/providers" => Ok(handle_get_providers_with(opener).await),
            "/providers/llama-cpp/server" => Ok(handle_get_llama_server_status_with(opener).await),
            "/providers/mlx/server" => Ok(handle_get_mlx_server_status_with(opener).await),
            "/providers/llama-cpp/config" => Ok(handle_get_llama_server_config_with(opener).await),
            "/providers/llama-cpp/hf-download" | "/hf/download" => {
                Ok(handle_get_hf_download_status_with(opener).await)
            }
            "/hf/models" => Ok(handle_get_hf_models_with(opener).await),
            "/system/hardware" => Ok(handle_probe_system_hardware_with(opener).await),
            _ => Err(req),
        },
        Method::PUT => {
            if style != ProviderRouteStyle::Studio && subpath == "/defaults/model" {
                return Ok(handle_set_default_model_with(opener, registry, req).await);
            }
            if style == ProviderRouteStyle::Studio {
                if let Some(pid) = extract_action(subpath, "key") {
                    return Ok(handle_set_api_key_with(opener, registry, pid, req).await);
                }
                if let Some(pid) = extract_action(subpath, "base-url") {
                    return Ok(handle_set_base_url_with(opener, registry, pid, req).await);
                }
                if let Some(pid) = extract_action(subpath, "extension") {
                    return Ok(
                        handle_set_provider_extension_with(opener, registry, pid, req).await,
                    );
                }
                if let Some(pid) = extract_action(subpath, "context-window") {
                    return Ok(
                        handle_set_model_context_window_with(opener, registry, pid, req).await,
                    );
                }
            }
            Err(req)
        }
        Method::DELETE => {
            let cred_suffix = if style == ProviderRouteStyle::Studio {
                "key"
            } else {
                "credential"
            };
            if let Some(pid) = extract_action(subpath, cred_suffix) {
                return Ok(handle_remove_credential_with(opener, registry, pid).await);
            }
            let exclude: &[&str] = match style {
                ProviderRouteStyle::Agent => &["custom"],
                ProviderRouteStyle::Hub => &["custom", "copy-from-agent"],
                ProviderRouteStyle::Studio => &["custom", "copy-from-agent", "reset-vault"],
            };
            if let Some(pid) = extract_single_id(subpath, exclude) {
                return Ok(handle_delete_custom_provider_with(opener, registry, pid).await);
            }
            Err(req)
        }
        Method::POST => {
            match subpath {
                "/providers/custom" => {
                    return Ok(handle_save_custom_provider_with(opener, registry, req).await);
                }
                "/providers/reset-vault" if style == ProviderRouteStyle::Studio => {
                    drain_body(req.into_body()).await;
                    return Ok(handle_reset_vault_with(opener, registry).await);
                }
                "/providers/llama-cpp/config/model" => {
                    let resp = handle_upsert_llama_server_model_with(opener, registry, req).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/providers/llama-cpp/config/model/remove" => {
                    let resp = handle_remove_llama_server_model_with(opener, registry, req).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/providers/llama-cpp/config" => {
                    let resp = handle_save_llama_server_config_with(opener, registry, req).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/providers/llama-cpp/server/start" => {
                    drain_body(req.into_body()).await;
                    let resp =
                        handle_llama_action(opener, registry, LocalServerAction::Start).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/providers/llama-cpp/server/stop" => {
                    drain_body(req.into_body()).await;
                    let resp = handle_llama_action(opener, registry, LocalServerAction::Stop).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/providers/mlx/server/start" => {
                    let body: StartMlxServerRequest = match parse_optional_json(req).await {
                        Ok(req) => req,
                        Err(resp) => return Ok(resp),
                    };
                    let options = body.options.map(mapper::unmap_mlx_server_options);
                    let resp = handle_mlx_action(
                        opener,
                        registry,
                        MlxServerAction::Start {
                            model: body.model,
                            options,
                        },
                    )
                    .await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/providers/mlx/config" => {
                    let resp = handle_set_mlx_server_options_with(opener, registry, req).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/providers/mlx/server/stop" => {
                    drain_body(req.into_body()).await;
                    let resp = handle_mlx_action(opener, registry, MlxServerAction::Stop).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/providers/llama-cpp/cache" => {
                    let resp = handle_set_llama_server_cache_dir_with(opener, registry, req).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/providers/llama-cpp/cache/clean" => {
                    drain_body(req.into_body()).await;
                    let resp = handle_clean_llama_server_cache_with(opener, registry).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/providers/llama-cpp/hf-download" | "/hf/download" => {
                    let resp = handle_start_hf_download_with(opener, registry, req).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/providers/llama-cpp/hf-download/cancel" | "/hf/download/cancel" => {
                    drain_body(req.into_body()).await;
                    let resp = handle_cancel_hf_download_with(opener, registry).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/hf/config" => {
                    let resp = handle_set_hf_download_dir_with(opener, registry, req).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/hf/models/delete" => {
                    let resp = handle_delete_hf_model_with(opener, registry, req).await;
                    return Ok(emit_local_change(style, state, resp));
                }
                "/hf/inspect" => {
                    return Ok(handle_inspect_hf_repo_with(opener, req).await);
                }
                _ => {}
            }
            if style != ProviderRouteStyle::Studio {
                if let Some(pid) = extract_action(subpath, "api-key") {
                    return Ok(handle_set_api_key_with(opener, registry, pid, req).await);
                }
                if let Some(pid) = extract_action(subpath, "base-url") {
                    let resp = handle_set_base_url_with(opener, registry, pid, req).await;
                    return Ok(if matches!(pid, "llama-cpp" | "mlx") {
                        emit_local_change(style, state, resp)
                    } else {
                        resp
                    });
                }
                if let Some(pid) = extract_action(subpath, "extension") {
                    return Ok(
                        handle_set_provider_extension_with(opener, registry, pid, req).await,
                    );
                }
                if let Some(pid) = extract_action(subpath, "context-window") {
                    return Ok(
                        handle_set_model_context_window_with(opener, registry, pid, req).await,
                    );
                }
            }
            if let Some(pid) = extract_action(subpath, "probe") {
                if style != ProviderRouteStyle::Studio {
                    drain_body(req.into_body()).await;
                }
                let resp = handle_probe_provider_models_with(opener, registry, pid).await;
                return Ok(if matches!(pid, "llama-cpp" | "mlx") {
                    emit_local_change(style, state, resp)
                } else {
                    resp
                });
            }
            let (start_suffix, attempt_marker) = if style == ProviderRouteStyle::Studio {
                ("oauth/chatgpt/start", "/oauth/chatgpt/")
            } else {
                ("chatgpt/start", "/chatgpt/")
            };
            if let Some(pid) = extract_action(subpath, start_suffix) {
                drain_body(req.into_body()).await;
                return Ok(handle_chatgpt_start_with(state, opener, registry, pid).await);
            }
            if let Some((pid, attempt)) = extract_chatgpt_attempt(subpath, attempt_marker, "paste")
            {
                return Ok(handle_chatgpt_paste(state, pid, attempt, req).await);
            }
            if let Some((pid, attempt)) = extract_chatgpt_attempt(subpath, attempt_marker, "cancel")
            {
                drain_body(req.into_body()).await;
                return Ok(handle_chatgpt_cancel(state, pid, attempt));
            }
            Err(req)
        }
        _ => Err(req),
    }
}

pub(super) async fn handle_get_providers_with(
    opener: &Arc<dyn SessionOpener>,
) -> Response<RespBody> {
    match providers_snapshot_or_500(opener).await {
        Ok(providers) => json_response(StatusCode::OK, &providers),
        Err(resp) => resp,
    }
}

async fn handle_set_api_key_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: SetApiKeyRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    if body.api_key.trim().is_empty() {
        return bad_req("apiKey must not be empty");
    }
    match opener.set_api_key(provider_id, body.api_key.trim()).await {
        Ok(()) => {
            registry.emit_providers_updated();
            ok_json()
        }
        Err(err) => bad_req(err),
    }
}

async fn handle_remove_credential_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
) -> Response<RespBody> {
    match opener.remove_credential(provider_id).await {
        Ok(()) => {
            registry.emit_providers_updated();
            ok_json()
        }
        Err(err) => bad_req(err),
    }
}

async fn handle_set_base_url_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: SetProviderBaseUrlRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    match opener
        .set_provider_base_url(provider_id, body.base_url)
        .await
    {
        Ok(()) => {
            registry.emit_providers_updated();
            ok_json()
        }
        Err(err) => bad_req(err),
    }
}

async fn handle_set_provider_extension_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: meerai_protocol::SetProviderExtensionRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let extension = body.extension.map(mapper::unmap_provider_extension);
    match opener.set_provider_extension(provider_id, extension).await {
        Ok(()) => {
            registry.emit_providers_updated();
            handle_get_providers_with(opener).await
        }
        Err(err) => bad_req(err),
    }
}

async fn handle_set_model_context_window_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: SetModelContextWindowRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    if let Err(err) = opener
        .set_model_context_window(provider_id, &body.model, body.context_window_tokens)
        .await
    {
        return bad_req(err);
    }
    registry.emit_providers_updated();
    handle_get_providers_with(opener).await
}

async fn handle_save_custom_provider_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: SaveCustomProviderRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let host_req = meerai_host::HostCustomProviderRequest {
        id: body.id,
        display_name: body.display_name,
        adapter: body.adapter,
        base_url: body.base_url,
        api_key: body.api_key,
        requires_api_key: body.requires_api_key,
        model: body.model,
        context_window_tokens: body.context_window_tokens,
        effort: body.effort.map(mapper::unmap_effort),
        temperature: body.temperature,
    };
    let outcome = match opener.save_custom_provider(host_req).await {
        Ok(outcome) => outcome,
        Err(err) => return bad_req(err),
    };
    let host_info = outcome.reload.map(|reload| {
        registry.emit_reload(&reload);
        mapper::map_host_info(reload.host_info)
    });
    registry.emit_providers_updated();
    let providers = match providers_snapshot_or_500(opener).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    json_response(
        StatusCode::OK,
        &SaveCustomProviderResponse {
            provider_id: outcome.provider_id,
            display_model: outcome.display_model,
            context_window_tokens: outcome.context_window_tokens,
            effort: outcome.effort.map(mapper::map_effort),
            temperature: outcome.temperature,
            providers,
            host_info,
        },
    )
}

async fn handle_delete_custom_provider_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
) -> Response<RespBody> {
    let deleted_id = match opener.delete_custom_provider(provider_id).await {
        Ok(id) => id,
        Err(err) => return bad_req(err),
    };
    registry.emit_providers_updated();
    let providers = match providers_snapshot_or_500(opener).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    json_response(
        StatusCode::OK,
        &DeleteCustomProviderResponse {
            deleted: true,
            provider_id: deleted_id,
            providers,
        },
    )
}

async fn handle_chatgpt_start_with(
    state: &Arc<AppState>,
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
) -> Response<RespBody> {
    let login = match opener.start_chatgpt_login(provider_id).await {
        Ok(login) => login,
        Err(err) => return bad_req(err),
    };
    let seq = state.oauth_seq.fetch_add(1, Ordering::Relaxed) + 1;
    let attempt_id = format!("oauth-{seq}");
    let url = login.url;
    {
        let Ok(mut guard) = state.oauth_attempts.lock() else {
            return internal_error("oauth attempt registry was poisoned");
        };
        guard.insert(
            attempt_id.clone(),
            ActiveOAuthAttempt {
                provider_id: provider_id.to_string(),
                paste_tx: login.paste_tx,
                cancel_tx: Some(login.cancel_tx),
                registry: Arc::clone(registry),
            },
        );
    }

    registry.emit_chatgpt_login(ChatGptLoginStatus::Started {
        attempt_id: attempt_id.clone(),
        provider_id: provider_id.to_string(),
        url: url.clone(),
    });

    let state_bg = Arc::clone(state);
    let registry_bg = Arc::clone(registry);
    let attempt_bg = attempt_id.clone();
    let provider_bg = provider_id.to_string();
    tokio::spawn(async move {
        let res = login.result_rx.await;
        let still_present = state_bg
            .oauth_attempts
            .lock()
            .map(|mut guard| guard.remove(&attempt_bg))
            .unwrap_or(None)
            .is_some();
        if !still_present {
            return;
        }
        match res {
            Ok(Ok(outcome)) => {
                registry_bg.emit_chatgpt_login(ChatGptLoginStatus::Completed {
                    attempt_id: attempt_bg,
                    provider_id: outcome.provider_id,
                    account: outcome.account,
                });
                registry_bg.emit_providers_updated();
            }
            Ok(Err(err)) => {
                registry_bg.emit_chatgpt_login(ChatGptLoginStatus::Failed {
                    attempt_id: attempt_bg,
                    provider_id: provider_bg,
                    message: err.to_string(),
                });
            }
            Err(_) => {
                registry_bg.emit_chatgpt_login(ChatGptLoginStatus::Cancelled {
                    attempt_id: attempt_bg,
                    provider_id: provider_bg,
                });
            }
        }
    });

    json_response(
        StatusCode::CREATED,
        &ChatGptLoginStartResponse {
            attempt_id,
            provider_id: provider_id.to_string(),
            url,
        },
    )
}

async fn handle_chatgpt_paste(
    state: &AppState,
    provider_id: &str,
    attempt_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: ChatGptLoginPasteRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let paste_tx = {
        let Ok(guard) = state.oauth_attempts.lock() else {
            return internal_error("oauth attempt registry was poisoned");
        };
        let Some(entry) = guard.get(attempt_id) else {
            return json_error(
                StatusCode::NOT_FOUND,
                ApiErrorCode::NotFound,
                "OAuth login attempt not found or already finished",
            );
        };
        if entry.provider_id != provider_id {
            return bad_req("provider mismatch for login attempt");
        }
        entry.paste_tx.clone()
    };
    if paste_tx.send(body.input).is_err() {
        return json_error(
            StatusCode::CONFLICT,
            ApiErrorCode::ConflictStale,
            "OAuth login attempt is no longer active",
        );
    }
    json_response(StatusCode::OK, &serde_json::json!({ "accepted": true }))
}

fn handle_chatgpt_cancel(
    state: &AppState,
    provider_id: &str,
    attempt_id: &str,
) -> Response<RespBody> {
    let removed = {
        let Ok(mut guard) = state.oauth_attempts.lock() else {
            return internal_error("oauth attempt registry was poisoned");
        };
        let Some(entry) = guard.get(attempt_id) else {
            return json_error(
                StatusCode::NOT_FOUND,
                ApiErrorCode::NotFound,
                "OAuth login attempt not found",
            );
        };
        if entry.provider_id != provider_id {
            return bad_req("provider mismatch for login attempt");
        }
        guard
            .remove(attempt_id)
            .map(|mut entry| (entry.cancel_tx.take(), entry.registry))
    };
    if let Some((cancel_tx, registry)) = removed {
        if let Some(tx) = cancel_tx {
            let _ = tx.send(());
        }
        registry.emit_chatgpt_login(ChatGptLoginStatus::Cancelled {
            attempt_id: attempt_id.to_string(),
            provider_id: provider_id.to_string(),
        });
    }
    json_response(StatusCode::OK, &serde_json::json!({ "cancelled": true }))
}

pub(super) async fn handle_reset_vault_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
) -> Response<RespBody> {
    match opener.reset_vault().await {
        Ok(cleared) => {
            registry.emit_providers_updated();
            json_response(
                StatusCode::OK,
                &serde_json::json!({ "ok": true, "cleared": cleared }),
            )
        }
        Err(err) => bad_req(format!("{err:#}")),
    }
}

async fn handle_probe_provider_models_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
) -> Response<RespBody> {
    let probe = match opener.probe_provider_models(provider_id).await {
        Ok(probe) => probe,
        Err(err) => return bad_req(err),
    };
    registry.emit_providers_updated();
    let providers = match providers_snapshot_or_500(opener).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    json_response(
        StatusCode::OK,
        &ProbeProviderModelsResponse {
            provider_id: probe.provider_id,
            reachable: probe.reachable,
            models: probe
                .models
                .into_iter()
                .map(mapper::map_probed_model)
                .collect(),
            error: probe.error,
            providers,
        },
    )
}

async fn handle_get_llama_server_status_with(
    opener: &Arc<dyn SessionOpener>,
) -> Response<RespBody> {
    match opener.llama_server_status().await {
        Ok(status) => json_response(StatusCode::OK, &mapper::map_llama_server_status(status)),
        Err(err) => internal_err(err),
    }
}

async fn handle_get_llama_server_config_with(
    opener: &Arc<dyn SessionOpener>,
) -> Response<RespBody> {
    ok_or_bad_req(
        opener
            .llama_server_config()
            .await
            .map(mapper::map_llama_server_config),
    )
}

async fn handle_save_llama_server_config_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: SaveLlamaServerConfigRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    match opener.save_llama_server_config(body.content).await {
        Ok(cfg) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &mapper::map_llama_server_config(cfg))
        }
        Err(err) => bad_req(err),
    }
}

async fn handle_upsert_llama_server_model_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: UpsertLlamaServerModelRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let preset = meerai_common::llama_cpp::LlamaCppModelPreset {
        id: body.id,
        model: body.model,
        model_draft: body.model_draft,
        shard: body.shard,
        mmproj: body.mmproj,
        hf_repo: body.hf_repo,
        hf_file: body.hf_file,
        load_on_startup: body.load_on_startup,
        ctx_size: body.ctx_size,
        image_max_tokens: body.image_max_tokens,
        temp: body.temp,
        top_p: body.top_p,
        top_k: body.top_k,
        n_gpu_layers: body.n_gpu_layers,
        flash_attn: body.flash_attn,
        cache_type_k: body.cache_type_k,
        cache_type_v: body.cache_type_v,
    };
    match opener.upsert_llama_server_model(preset).await {
        Ok(cfg) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &mapper::map_llama_server_config(cfg))
        }
        Err(err) => bad_req(err),
    }
}

async fn handle_remove_llama_server_model_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: RemoveLlamaServerModelRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    match opener.remove_llama_server_model(&body.id).await {
        Ok(cfg) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &mapper::map_llama_server_config(cfg))
        }
        Err(err) => bad_req(err),
    }
}

enum LocalServerAction {
    Start,
    Stop,
}

enum MlxServerAction {
    Start {
        model: Option<String>,
        options: Option<meerai_common::mlx::MlxServerOptions>,
    },
    Stop,
}

async fn handle_llama_action(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    action: LocalServerAction,
) -> Response<RespBody> {
    let res = match action {
        LocalServerAction::Start => opener.start_llama_server().await,
        LocalServerAction::Stop => opener.stop_llama_server().await,
    };
    let status = match res {
        Ok(status) => status,
        Err(err) => return bad_req(err),
    };
    registry.emit_providers_updated();
    let providers = opener
        .providers_snapshot()
        .await
        .ok()
        .map(mapper::map_providers);
    json_response(
        StatusCode::OK,
        &LlamaServerActionResponse {
            status: mapper::map_llama_server_status(status),
            providers,
        },
    )
}

async fn handle_get_mlx_server_status_with(opener: &Arc<dyn SessionOpener>) -> Response<RespBody> {
    match opener.mlx_server_status().await {
        Ok(status) => json_response(StatusCode::OK, &mapper::map_mlx_server_status(status)),
        Err(err) => internal_err(format!("failed to read mlx_lm.server status: {err}")),
    }
}

async fn handle_mlx_action(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    action: MlxServerAction,
) -> Response<RespBody> {
    let res = match action {
        MlxServerAction::Start { model, options } => opener.start_mlx_server(model, options).await,
        MlxServerAction::Stop => opener.stop_mlx_server().await,
    };
    let status = match res {
        Ok(status) => status,
        Err(err) => return bad_req(err),
    };
    registry.emit_providers_updated();
    let providers = opener
        .providers_snapshot()
        .await
        .ok()
        .map(mapper::map_providers);
    json_response(
        StatusCode::OK,
        &MlxServerActionResponse {
            status: mapper::map_mlx_server_status(status),
            providers,
        },
    )
}

async fn handle_set_mlx_server_options_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: meerai_protocol::SaveMlxServerOptionsRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let options = mapper::unmap_mlx_server_options(body.options);
    match opener.set_mlx_server_options(options).await {
        Ok(status) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &mapper::map_mlx_server_status(status))
        }
        Err(err) => bad_req(err),
    }
}

async fn handle_probe_system_hardware_with(opener: &Arc<dyn SessionOpener>) -> Response<RespBody> {
    match opener.probe_system_hardware().await {
        Ok(hw) => json_response(StatusCode::OK, &mapper::map_system_hardware(hw)),
        Err(err) => internal_err(format!("failed to probe hardware: {err}")),
    }
}

async fn handle_inspect_hf_repo_with(
    opener: &Arc<dyn SessionOpener>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: meerai_protocol::InspectHfRepoRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    match opener
        .inspect_hf_repo(&body.repo_id, body.revision.as_deref())
        .await
    {
        Ok(info) => json_response(StatusCode::OK, &mapper::map_hf_repo_inspection(info)),
        Err(err) => bad_req(err),
    }
}

async fn handle_set_llama_server_cache_dir_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: SetLlamaServerCacheDirRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    match opener.set_llama_server_cache_dir(body.cache_dir).await {
        Ok(status) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &mapper::map_llama_server_status(status))
        }
        Err(err) => bad_req(err),
    }
}

async fn handle_clean_llama_server_cache_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
) -> Response<RespBody> {
    match opener.clean_llama_server_cache().await {
        Ok(res) => {
            registry.emit_providers_updated();
            json_response(
                StatusCode::OK,
                &CleanLlamaServerCacheResponse {
                    path: res.path,
                    removed_entries: res.removed_entries,
                    freed_bytes: res.freed_bytes,
                },
            )
        }
        Err(err) => bad_req(err),
    }
}

async fn handle_get_hf_download_status_with(opener: &Arc<dyn SessionOpener>) -> Response<RespBody> {
    match opener.hf_download_status().await {
        Ok(status) => json_response(StatusCode::OK, &mapper::map_hf_download_status(status)),
        Err(err) => internal_err(err),
    }
}

async fn handle_start_hf_download_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: StartHfDownloadRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let request = meerai_common::hf::HfDownloadRequest {
        repo_id: body.repo_id,
        include: body.include,
        revision: body.revision,
        target_dir: body.target_dir,
    };
    match opener.start_hf_download(request).await {
        Ok(status) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &mapper::map_hf_download_status(status))
        }
        Err(err) => bad_req(err),
    }
}

async fn handle_cancel_hf_download_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
) -> Response<RespBody> {
    match opener.cancel_hf_download().await {
        Ok(status) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &mapper::map_hf_download_status(status))
        }
        Err(err) => bad_req(err),
    }
}

async fn handle_get_hf_models_with(opener: &Arc<dyn SessionOpener>) -> Response<RespBody> {
    match opener.list_hf_models().await {
        Ok(snapshot) => json_response(StatusCode::OK, &mapper::map_hf_library(snapshot)),
        Err(err) => internal_err(err),
    }
}

async fn handle_set_hf_download_dir_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: SetHfDownloadDirRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    match opener.set_hf_download_dir(body.download_dir).await {
        Ok(status) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &mapper::map_hf_download_status(status))
        }
        Err(err) => bad_req(err),
    }
}

pub(super) async fn handle_set_default_model_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: meerai_protocol::SetDefaultModelRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let provider = body.provider.trim();
    let model = body.model.trim();
    if provider.is_empty() || model.is_empty() {
        return bad_req("provider and model must not be empty");
    }
    if let Some(temp) = body.temperature
        && (!temp.is_finite() || !(0.0..=2.0).contains(&temp))
    {
        return bad_req("temperature must be between 0.0 and 2.0");
    }
    if let Err(err) = opener.select_model(provider, model).await {
        return bad_req(err);
    }
    if let Err(err) = opener.confirm_model_selection(provider, model).await {
        eprintln!("failed to mark llama-cpp model load-on-startup: {err:#}");
    }
    let sampling_update = meerai_host::HostDefaultSamplingUpdate {
        effort: if body.clear_effort {
            meerai_host::SamplingFieldPatch::Clear
        } else if let Some(effort) = body.effort {
            meerai_host::SamplingFieldPatch::Set(mapper::unmap_effort(effort))
        } else {
            meerai_host::SamplingFieldPatch::Unchanged
        },
        temperature: if body.clear_temperature {
            meerai_host::SamplingFieldPatch::Clear
        } else if let Some(temp) = body.temperature {
            meerai_host::SamplingFieldPatch::Set(temp)
        } else {
            meerai_host::SamplingFieldPatch::Unchanged
        },
    };
    if (sampling_update.effort != meerai_host::SamplingFieldPatch::Unchanged
        || sampling_update.temperature != meerai_host::SamplingFieldPatch::Unchanged)
        && let Err(err) = opener.set_default_sampling(sampling_update).await
    {
        return bad_req(err);
    }
    registry.emit_providers_updated();
    handle_get_providers_with(opener).await
}

async fn handle_delete_hf_model_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: DeleteHfModelRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    match opener.delete_hf_model(&body.repo_id).await {
        Ok(snapshot) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &mapper::map_hf_library(snapshot))
        }
        Err(err) => bad_req(err),
    }
}
