use super::*;

#[derive(serde::Deserialize)]
struct PinMemoryRequest {
    pinned: bool,
}

fn memory_project_root(state: &AppState) -> String {
    state
        .opener
        .workspace_root()
        .map(|path| {
            meerai_common::settings::find_project_root(&path)
                .display()
                .to_string()
        })
        .unwrap_or_default()
}

#[allow(clippy::result_large_err)]
fn decode_memory_id(raw_id: &str) -> Result<String, Response<RespBody>> {
    let Some(decoded) = meerai_core::text::percent_decode_strict(raw_id) else {
        return Err(json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "invalid memory id",
        ));
    };
    if decoded.trim().is_empty() || decoded.contains('/') || decoded.contains('\0') {
        return Err(json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "invalid memory id",
        ));
    }
    Ok(decoded)
}

pub(super) async fn handle_memories(
    state: &AppState,
    req: &Request<Incoming>,
) -> Response<RespBody> {
    let params = parse_query_params(req.uri().query());
    let project_root = memory_project_root(state);
    let result: anyhow::Result<Vec<ProjectMemory>> = match params
        .get("query")
        .map(String::as_str)
        .filter(|query| !query.trim().is_empty())
    {
        Some(query) => state.opener.search_memories(&project_root, query).await,
        None => state.opener.list_memories(&project_root).await,
    };
    match result {
        Ok(memories) => json_response(
            StatusCode::OK,
            &MemoriesResponse {
                memories: memories.into_iter().map(mapper::map_memory).collect(),
            },
        ),
        Err(err) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &format!("failed to list memories: {err:#}"),
        ),
    }
}

pub(super) async fn handle_delete_memory(state: &AppState, raw_id: &str) -> Response<RespBody> {
    let id = match decode_memory_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let project_root = memory_project_root(state);
    match state.opener.delete_memory(&project_root, &id).await {
        Ok(true) => json_response(StatusCode::OK, &serde_json::json!({ "deleted": true })),
        Ok(false) => json_response(
            StatusCode::NOT_FOUND,
            &serde_json::json!({ "deleted": false }),
        ),
        Err(err) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &format!("failed to delete memory: {err:#}"),
        ),
    }
}

pub(super) async fn handle_pin_memory(
    state: &AppState,
    req: Request<Incoming>,
    raw_id: &str,
) -> Response<RespBody> {
    let id = match decode_memory_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body: PinMemoryRequest = match parse_json(req).await {
        Ok(parsed) => parsed,
        Err(resp) => return resp,
    };
    let project_root = memory_project_root(state);
    match state
        .opener
        .set_memory_pinned(&project_root, &id, body.pinned)
        .await
    {
        Ok(Some(memory)) => json_response(StatusCode::OK, &mapper::map_memory(memory)),
        Ok(None) => json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            "memory not found",
        ),
        Err(err) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &format!("failed to update memory pin: {err:#}"),
        ),
    }
}
pub(super) async fn handle_routes(state: &AppState) -> Response<RespBody> {
    match state.opener.routes().await {
        Ok(routes) => json_response(
            StatusCode::OK,
            &RoutesResponse {
                routes: routes.routes.into_iter().map(mapper::map_route).collect(),
            },
        ),
        Err(err) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &format!("failed to list routes: {err:#}"),
        ),
    }
}
pub(super) async fn handle_packs(state: &AppState) -> Response<RespBody> {
    match state.opener.list_packs().await {
        Ok(packs) => json_response(
            StatusCode::OK,
            &PacksResponse {
                packs: packs.into_iter().map(mapper::map_pack).collect(),
            },
        ),
        Err(err) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &format!("failed to list packs: {err:#}"),
        ),
    }
}
pub(super) async fn handle_definitions(state: &AppState) -> Response<RespBody> {
    match state.opener.definitions_diagnostics().await {
        Ok(diagnostics) => json_response(StatusCode::OK, &mapper::map_definitions(diagnostics)),
        Err(err) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &format!("failed to inspect definitions: {err:#}"),
        ),
    }
}
