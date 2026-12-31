use super::*;

pub(super) async fn handle_get_providers(state: &AppState) -> Response<RespBody> {
    handle_get_providers_with(&state.opener).await
}

pub(super) async fn handle_get_providers_with(
    opener: &Arc<dyn SessionOpener>,
) -> Response<RespBody> {
    match opener.providers_snapshot().await {
        Ok(snapshot) => json_response(StatusCode::OK, &mapper::map_providers(snapshot)),
        Err(err) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &format!("failed to list providers: {err}"),
        ),
    }
}

pub(super) async fn handle_set_api_key(
    state: &AppState,
    provider_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    handle_set_api_key_with(&state.opener, &state.registry, provider_id, req).await
}

pub(super) async fn handle_set_api_key_with(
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
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "apiKey must not be empty",
        );
    }
    match opener.set_api_key(provider_id, body.api_key.trim()).await {
        Ok(()) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &serde_json::json!({ "ok": true }))
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_remove_credential(
    state: &AppState,
    provider_id: &str,
) -> Response<RespBody> {
    handle_remove_credential_with(&state.opener, &state.registry, provider_id).await
}

pub(super) async fn handle_remove_credential_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
) -> Response<RespBody> {
    match opener.remove_credential(provider_id).await {
        Ok(()) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &serde_json::json!({ "ok": true }))
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_set_base_url(
    state: &AppState,
    provider_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    handle_set_base_url_with(&state.opener, &state.registry, provider_id, req).await
}

pub(super) async fn handle_set_base_url_with(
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
            json_response(StatusCode::OK, &serde_json::json!({ "ok": true }))
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_set_provider_extension(
    state: &AppState,
    provider_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    handle_set_provider_extension_with(&state.opener, &state.registry, provider_id, req).await
}

pub(super) async fn handle_set_provider_extension_with(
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
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_set_model_context_window(
    state: &AppState,
    provider_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    handle_set_model_context_window_with(&state.opener, &state.registry, provider_id, req).await
}

pub(super) async fn handle_set_model_context_window_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: SetModelContextWindowRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    match opener
        .set_model_context_window(provider_id, &body.model, body.context_window_tokens)
        .await
    {
        Ok(()) => {
            registry.emit_providers_updated();
            let providers = match opener.providers_snapshot().await {
                Ok(snapshot) => mapper::map_providers(snapshot),
                Err(err) => {
                    return json_error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        ApiErrorCode::Internal,
                        &format!("failed to list providers: {err}"),
                    );
                }
            };
            json_response(StatusCode::OK, &providers)
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_save_custom_provider(
    state: &AppState,
    req: Request<Incoming>,
) -> Response<RespBody> {
    handle_save_custom_provider_with(&state.opener, &state.registry, req).await
}

pub(super) async fn handle_save_custom_provider_with(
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
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &err.to_string(),
            );
        }
    };
    let host_info = if let Some(reload) = outcome.reload {
        registry.emit_reload(&reload);
        Some(mapper::map_host_info(reload.host_info))
    } else {
        None
    };
    registry.emit_providers_updated();
    let providers = match opener.providers_snapshot().await {
        Ok(snapshot) => mapper::map_providers(snapshot),
        Err(err) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::Internal,
                &format!("failed to list providers: {err}"),
            );
        }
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

pub(super) async fn handle_delete_custom_provider(
    state: &AppState,
    provider_id: &str,
) -> Response<RespBody> {
    handle_delete_custom_provider_with(&state.opener, &state.registry, provider_id).await
}

pub(super) async fn handle_delete_custom_provider_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
) -> Response<RespBody> {
    let deleted_id = match opener.delete_custom_provider(provider_id).await {
        Ok(id) => id,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &err.to_string(),
            );
        }
    };
    registry.emit_providers_updated();
    let providers = match opener.providers_snapshot().await {
        Ok(snapshot) => mapper::map_providers(snapshot),
        Err(err) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::Internal,
                &format!("failed to list providers: {err}"),
            );
        }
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

pub(super) async fn handle_chatgpt_start(
    state: &Arc<AppState>,
    provider_id: &str,
) -> Response<RespBody> {
    handle_chatgpt_start_with(state, &state.opener, &state.registry, provider_id).await
}

pub(super) async fn handle_chatgpt_start_with(
    state: &Arc<AppState>,
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
) -> Response<RespBody> {
    let login = match opener.start_chatgpt_login(provider_id).await {
        Ok(login) => login,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &err.to_string(),
            );
        }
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

pub(super) async fn handle_chatgpt_paste(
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
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                "provider mismatch for login attempt",
            );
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

pub(super) fn handle_chatgpt_cancel(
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
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                "provider mismatch for login attempt",
            );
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
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &format!("{err:#}"),
        ),
    }
}

pub(super) async fn handle_probe_provider_models_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    provider_id: &str,
) -> Response<RespBody> {
    let probe = match opener.probe_provider_models(provider_id).await {
        Ok(probe) => probe,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &err.to_string(),
            );
        }
    };
    registry.emit_providers_updated();
    let providers = match opener.providers_snapshot().await {
        Ok(snapshot) => mapper::map_providers(snapshot),
        Err(err) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::Internal,
                &format!("failed to list providers: {err}"),
            );
        }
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

pub(super) async fn handle_get_llama_server_status_with(
    opener: &Arc<dyn SessionOpener>,
) -> Response<RespBody> {
    match opener.llama_server_status().await {
        Ok(status) => json_response(StatusCode::OK, &mapper::map_llama_server_status(status)),
        Err(err) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_get_llama_server_config_with(
    opener: &Arc<dyn SessionOpener>,
) -> Response<RespBody> {
    match opener.llama_server_config().await {
        Ok(cfg) => json_response(StatusCode::OK, &mapper::map_llama_server_config(cfg)),
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_save_llama_server_config_with(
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
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_upsert_llama_server_model_with(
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
    };
    match opener.upsert_llama_server_model(preset).await {
        Ok(cfg) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &mapper::map_llama_server_config(cfg))
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_remove_llama_server_model_with(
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
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_start_llama_server_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
) -> Response<RespBody> {
    let status = match opener.start_llama_server().await {
        Ok(status) => status,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &err.to_string(),
            );
        }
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

pub(super) async fn handle_stop_llama_server_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
) -> Response<RespBody> {
    let status = match opener.stop_llama_server().await {
        Ok(status) => status,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &err.to_string(),
            );
        }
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

pub(super) async fn handle_get_mlx_server_status_with(
    opener: &Arc<dyn SessionOpener>,
) -> Response<RespBody> {
    match opener.mlx_server_status().await {
        Ok(status) => json_response(StatusCode::OK, &mapper::map_mlx_server_status(status)),
        Err(err) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &format!("failed to read mlx_lm.server status: {err}"),
        ),
    }
}

pub(super) async fn handle_start_mlx_server_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: StartMlxServerRequest = match parse_optional_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let status = match opener.start_mlx_server(body.model).await {
        Ok(status) => status,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &err.to_string(),
            );
        }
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

pub(super) async fn handle_stop_mlx_server_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
) -> Response<RespBody> {
    let status = match opener.stop_mlx_server().await {
        Ok(status) => status,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &err.to_string(),
            );
        }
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

pub(super) async fn handle_set_llama_server_cache_dir_with(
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
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_clean_llama_server_cache_with(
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
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_get_hf_download_status_with(
    opener: &Arc<dyn SessionOpener>,
) -> Response<RespBody> {
    match opener.hf_download_status().await {
        Ok(status) => json_response(StatusCode::OK, &mapper::map_hf_download_status(status)),
        Err(err) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_start_hf_download_with(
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
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_cancel_hf_download_with(
    opener: &Arc<dyn SessionOpener>,
    registry: &Arc<SessionRegistry>,
) -> Response<RespBody> {
    match opener.cancel_hf_download().await {
        Ok(status) => {
            registry.emit_providers_updated();
            json_response(StatusCode::OK, &mapper::map_hf_download_status(status))
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_get_hf_models_with(
    opener: &Arc<dyn SessionOpener>,
) -> Response<RespBody> {
    match opener.list_hf_models().await {
        Ok(snapshot) => json_response(StatusCode::OK, &mapper::map_hf_library(snapshot)),
        Err(err) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &err.to_string(),
        ),
    }
}

pub(super) async fn handle_set_hf_download_dir_with(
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
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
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
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "provider and model must not be empty",
        );
    }
    if let Some(temp) = body.temperature
        && (!temp.is_finite() || !(0.0..=2.0).contains(&temp))
    {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "temperature must be between 0.0 and 2.0",
        );
    }
    if let Err(err) = opener.select_model(provider, model).await {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        );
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
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        );
    }
    registry.emit_providers_updated();
    handle_get_providers_with(opener).await
}

pub(super) async fn handle_delete_hf_model_with(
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
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &err.to_string(),
        ),
    }
}
