use super::*;

pub(super) async fn handle_set_model(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body: SetModelRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let resolved = match state
        .opener
        .select_model(body.provider.trim(), body.model.trim())
        .await
    {
        Ok(res) => res,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &format!("failed to select model: {err}"),
            );
        }
    };
    let provider = resolved.provider.clone();
    let display_model = resolved.display_model.clone();
    match state.registry.set_model(
        &session_id,
        provider.clone(),
        display_model.clone(),
        resolved.command_model,
        resolved.context_window_tokens,
        meerai_host::registry::ModelSampling {
            effort: None,
            effort_levels: resolved.effort_levels,
            temperature: None,
        },
    ) {
        Ok(()) => {
            if let Err(err) = state
                .opener
                .confirm_model_selection(&provider, &display_model)
                .await
            {
                eprintln!("failed to mark llama-cpp model load-on-startup: {err:#}");
            }
            state.registry.emit_providers_updated();
            let Some(summary) = state.registry.session_summary(&session_id) else {
                return not_found();
            };
            json_response(
                StatusCode::OK,
                &SetModelResponse {
                    session: mapper::map_summary(summary),
                },
            )
        }
        Err(err) => host_err_response(err),
    }
}
pub(super) async fn handle_set_sampling(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body: SetSamplingRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let temperature = body
        .temperature
        .filter(|value| value.is_finite())
        .map(meerai_common::settings::Temperature::new);
    match state.registry.set_sampling_with_clear(
        &session_id,
        body.effort.map(mapper::unmap_effort),
        temperature,
        body.clear_temperature,
    ) {
        Ok(()) => {
            let Some(summary) = state.registry.session_summary(&session_id) else {
                return not_found();
            };
            json_response(
                StatusCode::OK,
                &SetSamplingResponse {
                    session: mapper::map_summary(summary),
                },
            )
        }
        Err(err) => host_err_response(err),
    }
}

pub(super) async fn handle_set_mode(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body: SetModeRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let mode = mapper::unmap_approval_mode(body.mode);
    if let Some(hub) = &state.hub
        && hub.engine.runner().owns_session(session_id.as_str())
    {
        return match hub
            .engine
            .runner()
            .set_session_mode(session_id.as_str(), mode.label())
            .await
        {
            Ok(()) => {
                let summary = hub
                    .registry
                    .session_summary(&session_id)
                    .or_else(|| state.registry.session_summary(&session_id));
                let Some(summary) = summary else {
                    return not_found();
                };
                json_response(
                    StatusCode::OK,
                    &SetModelResponse {
                        session: mapper::map_summary(summary),
                    },
                )
            }
            Err(err) => hub::hub_err_response(err),
        };
    }
    match state.registry.set_approval_mode(&session_id, mode) {
        Ok(()) => {
            let Some(summary) = state.registry.session_summary(&session_id) else {
                return not_found();
            };
            json_response(
                StatusCode::OK,
                &SetModelResponse {
                    session: mapper::map_summary(summary),
                },
            )
        }
        Err(err) => host_err_response(err),
    }
}
pub(super) async fn handle_apply_agent(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body: ApplyDefinitionRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let Some(summary) = state.registry.session_summary(&session_id) else {
        return host_err_response(HostError::SessionNotFound(session_id));
    };
    let resolved = match state
        .opener
        .resolve_agent_application(body.name.trim(), &summary.provider)
        .await
    {
        Ok(app) => app,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &err.to_string(),
            );
        }
    };
    match state.registry.apply_agent(&session_id, resolved) {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
        Err(err) => host_err_response(err),
    }
}
pub(super) async fn handle_apply_skill(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body: ApplyDefinitionRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let resolved = match state
        .opener
        .resolve_skill_application(body.name.trim())
        .await
    {
        Ok(app) => app,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &err.to_string(),
            );
        }
    };
    match state.registry.apply_skill(&session_id, resolved) {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
        Err(err) => host_err_response(err),
    }
}
