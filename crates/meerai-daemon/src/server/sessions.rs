use super::*;

pub(super) async fn handle_create_session(
    state: &AppState,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let create_req: CreateSessionRequest = match parse_optional_json(req).await {
        Ok(parsed) => parsed,
        Err(resp) => return resp,
    };

    let opened = match create_req.backend {
        Some(BackendKind::Acp { preset, .. }) => {
            if !state.has_operator_auth() {
                return unauthorized_response("authentication required for ACP sessions");
            }
            match create_req.cwd {
                Some(cwd) => {
                    let path = std::path::PathBuf::from(cwd);
                    let Ok(target) = path.canonicalize() else {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            "cwd is not a directory",
                        );
                    };
                    if !target.is_dir() {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            "cwd is not a directory",
                        );
                    }
                    state.opener.create_acp_session_at(&target, &preset).await
                }
                None => state.opener.create_acp_session(&preset).await,
            }
        }
        None | Some(BackendKind::Native) => match create_req.cwd {
            Some(cwd) => {
                let path = std::path::PathBuf::from(cwd);
                let Ok(target) = path.canonicalize() else {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        "cwd is not a directory",
                    );
                };
                if !target.is_dir() {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        "cwd is not a directory",
                    );
                }
                // A session root outside the launched workspace is a new trust
                // boundary, so it needs the same authenticated consent an ACP
                // session does.
                if !state.has_operator_auth() && !known_session_root(state, &target) {
                    return unauthorized_response(
                        "authentication required to open a session outside the workspace",
                    );
                }
                state.opener.create_session_at(&target).await
            }
            None => state.opener.create_session().await,
        },
    };

    let opened = match opened {
        Ok(opened) => opened,
        Err(err) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::Internal,
                &format!("failed to create session: {err}"),
            );
        }
    };
    let summary = state.registry.register_opened_active(opened);
    let resp = CreateSessionResponse {
        session: mapper::map_summary(summary),
    };
    json_response(StatusCode::CREATED, &resp)
}
pub(super) async fn handle_switch_workspace(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body: serde_json::Value = match parse_json(req).await {
        Ok(body) => body,
        Err(resp) => return resp,
    };
    let Some(path) = body.get("path").and_then(|value| value.as_str()) else {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "path is required",
        );
    };
    let path = std::path::PathBuf::from(path);
    if !path.is_dir() {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "path is not a directory",
        );
    }
    let _ = state.registry.close_and_wait_session(&session_id).await;
    let opened = match state.opener.switch_workspace(&session_id, &path).await {
        Ok(opened) => opened,
        Err(err) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::Internal,
                &format!("failed to switch workspace: {err}"),
            );
        }
    };
    let summary = state.registry.register_opened_active(opened);
    let resp = CreateSessionResponse {
        session: mapper::map_summary(summary),
    };
    json_response(StatusCode::OK, &resp)
}
/// A root that the host already owns: the launched workspace or any project it
/// covers. A browser move to one of these does not widen the trust boundary.
fn known_session_root(state: &AppState, target: &Path) -> bool {
    let Some(root) = state.opener.workspace_root() else {
        return false;
    };
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    target == root || target.starts_with(&root)
}

pub(super) async fn handle_sessions_history(state: &AppState) -> Response<RespBody> {
    let stored = match state.opener.list_sessions().await {
        Ok(list) => list,
        Err(err) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::Internal,
                &format!("failed to list sessions: {err}"),
            );
        }
    };
    let mut set = tokio::task::JoinSet::new();
    let mut sessions: Vec<Option<StoredSessionDto>> = vec![None; stored.len()];
    for (idx, s) in stored.into_iter().enumerate() {
        let is_open = state.registry.has_session(&s.id);
        let opener = state.opener.clone();
        set.spawn(async move {
            let held_by = if is_open {
                None
            } else {
                opener.session_lock_holder(&s.id).await
            };
            (
                idx,
                StoredSessionDto {
                    is_open,
                    id: s.id.to_string(),
                    title: s.title,
                    model: s.model,
                    created_at_ms: s.created_at_ms,
                    updated_at_ms: s.updated_at_ms,
                    bytes: s.bytes,
                    is_child: s.parent_session_id.is_some(),
                    held_by,
                    cwd: (!s.cwd.as_os_str().is_empty())
                        .then(|| s.cwd.to_string_lossy().into_owned()),
                },
            )
        });
    }
    while let Some(joined) = set.join_next().await {
        if let Ok((idx, dto)) = joined {
            sessions[idx] = Some(dto);
        }
    }
    let sessions = sessions.into_iter().flatten().collect();
    json_response(StatusCode::OK, &SessionHistoryResponse { sessions })
}
pub(super) fn handle_session_detail(state: &AppState, raw_id: &str) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let Some(detail) = state.registry.session_detail(&session_id) else {
        return json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            "session not found",
        );
    };
    json_response(StatusCode::OK, &mapper::map_detail(detail))
}
pub(super) async fn handle_session_events(state: &AppState, raw_id: &str) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if let Some(detail) = state.registry.session_detail(&session_id) {
        let mapped = mapper::map_detail(detail);
        return json_response(
            StatusCode::OK,
            &SessionEventsResponse {
                session_id: session_id.to_string(),
                entries: mapped.entries,
                usage: mapped.usage,
                metrics: mapped.metrics,
            },
        );
    }
    match state.opener.read_session_events(&session_id).await {
        Ok(events) => {
            let (entries, usage, metrics) = mapper::map_stored_events(&events);
            json_response(
                StatusCode::OK,
                &SessionEventsResponse {
                    session_id: session_id.to_string(),
                    entries,
                    usage,
                    metrics,
                },
            )
        }
        Err(err) => json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            &format!("failed to read session events: {err}"),
        ),
    }
}
pub(super) async fn handle_open_session(state: &AppState, raw_id: &str) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if let Some(summary) = state.registry.session_summary(&session_id) {
        let _ = state.registry.set_active_session(&session_id);
        return json_response(
            StatusCode::OK,
            &CreateSessionResponse {
                session: mapper::map_summary(summary),
            },
        );
    }
    let opened = match state.opener.open_session(&session_id).await {
        Ok(opened) => opened,
        Err(err) => {
            return json_error(
                StatusCode::CONFLICT,
                ApiErrorCode::ConflictStale,
                &format!("failed to open session: {err}"),
            );
        }
    };
    let summary = state.registry.register_opened_active(opened);
    json_response(
        StatusCode::OK,
        &CreateSessionResponse {
            session: mapper::map_summary(summary),
        },
    )
}
pub(super) fn handle_activate_session(state: &AppState, raw_id: &str) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.registry.set_active_session(&session_id) {
        Ok(()) => {
            let Some(summary) = state.registry.session_summary(&session_id) else {
                return not_found();
            };
            json_response(
                StatusCode::OK,
                &CreateSessionResponse {
                    session: mapper::map_summary(summary),
                },
            )
        }
        Err(err) => host_err_response(err),
    }
}
pub(super) async fn handle_close_session(state: &AppState, raw_id: &str) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.registry.close_and_wait_session(&session_id).await {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "closed": true })),
        Err(err) => host_err_response(err),
    }
}
pub(super) async fn handle_delete_session(state: &AppState, raw_id: &str) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if state.registry.has_session(&session_id) {
        let _ = state.registry.close_and_wait_session(&session_id).await;
    }
    match state.opener.delete_session(&session_id).await {
        Ok(deleted) => json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted })),
        Err(err) => json_error(
            StatusCode::CONFLICT,
            ApiErrorCode::ConflictStale,
            &format!("failed to delete session: {err}"),
        ),
    }
}
pub(super) async fn handle_fork_session(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let fork_req: ForkSessionRequest = match parse_optional_json(req).await {
        Ok(parsed) => parsed,
        Err(resp) => return resp,
    };
    let turn_id = match fork_req.turn_id {
        Some(raw) if !raw.trim().is_empty() => TurnId::from_raw(raw.trim()),
        _ => match state.opener.read_session_events(&session_id).await {
            Ok(events) => match events
                .into_iter()
                .rev()
                .find_map(|logged| match logged.event {
                    SessionEvent::TurnEnded { turn_id, .. } => Some(turn_id),
                    _ => None,
                }) {
                Some(turn_id) => turn_id,
                None => {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        "session has no closed turns to fork",
                    );
                }
            },
            Err(err) => {
                return json_error(
                    StatusCode::BAD_REQUEST,
                    ApiErrorCode::BadRequest,
                    &format!("failed to inspect source session for fork: {err}"),
                );
            }
        },
    };

    match state.opener.fork_session(&session_id, &turn_id).await {
        Ok(opened) => {
            let summary = state.registry.register_opened_active(opened);
            json_response(
                StatusCode::CREATED,
                &CreateSessionResponse {
                    session: mapper::map_summary(summary),
                },
            )
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &format!("failed to fork session: {err}"),
        ),
    }
}
pub(super) async fn handle_btw_session(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let btw_req: BtwSessionRequest = match parse_optional_json(req).await {
        Ok(parsed) => parsed,
        Err(resp) => return resp,
    };
    let opened = match state.opener.btw_session(&session_id).await {
        Ok(opened) => opened,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                &format!("failed to open btw session: {err}"),
            );
        }
    };
    let btw_id = opened.session_id.clone();
    let summary = state.registry.register_opened_active(opened);
    if let Some(text) = btw_req.text.filter(|text| !text.trim().is_empty())
        && let Err(err) = state.registry.submit_prompt(&btw_id, text, None)
    {
        return host_err_response(err);
    }
    json_response(
        StatusCode::CREATED,
        &CreateSessionResponse {
            session: mapper::map_summary(summary),
        },
    )
}
pub(super) async fn handle_compact_session(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body: meerai_protocol::CompactSessionRequest = match parse_optional_json(req).await {
        Ok(body) => body,
        Err(resp) => return resp,
    };
    let focus = body.focus.filter(|f| !f.trim().is_empty());
    match state.registry.compact_with_focus(&session_id, focus) {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "accepted": true })),
        Err(err) => host_err_response(err),
    }
}
pub(super) async fn handle_compact_replace_session(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body: meerai_protocol::CompactReplaceSessionRequest = match parse_optional_json(req).await {
        Ok(body) => body,
        Err(resp) => return resp,
    };
    let focus = body
        .focus
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty());

    let (old_cwd, old_title) = if let Some(summary) = state.registry.session_summary(&session_id) {
        (summary.cwd.map(std::path::PathBuf::from), summary.title)
    } else {
        match state.opener.open_session(&session_id).await {
            Ok(opened) => {
                let cwd = opened.cwd.clone();
                let title = opened.title.clone();
                let _ = state.registry.register_opened(opened);
                (Some(cwd), title)
            }
            Err(err) => {
                return json_error(
                    StatusCode::NOT_FOUND,
                    ApiErrorCode::NotFound,
                    &format!("session not found: {err}"),
                );
            }
        }
    };

    let label = old_title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(session_id.as_str());
    let memory_summary = meerai_host::compact_session_and_extract_memory(
        &state.registry,
        &state.opener,
        &session_id,
        focus,
        old_title.as_deref(),
    )
    .await
    .ok()
    .flatten();

    let project_root = old_cwd
        .as_ref()
        .map(|p| p.display().to_string())
        .or_else(|| {
            state
                .opener
                .workspace_root()
                .map(|p| p.display().to_string())
        })
        .unwrap_or_default();
    let memory_saved =
        if let (Some(summary), false) = (memory_summary.as_deref(), project_root.is_empty()) {
            meerai_host::persist_handoff_memory(
                &state.opener,
                &project_root,
                &session_id,
                label,
                summary,
            )
            .await
        } else {
            false
        };

    let created = match old_cwd.as_deref() {
        Some(cwd) if cwd.is_dir() => state.opener.create_session_at(cwd).await,
        _ => state.opener.create_session().await,
    };
    let created = match created {
        Ok(opened) => opened,
        Err(err) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::Internal,
                &format!("failed to create replacement session: {err}"),
            );
        }
    };
    let new_sid = created.session_id.clone();
    drop(created);

    if let Some(summary) = memory_summary.as_deref()
        && let Err(err) =
            meerai_host::seed_session_with_compaction_memory(&state.opener, &new_sid, summary).await
    {
        return json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            &format!("failed to seed compacted memory: {err}"),
        );
    }

    let reopened = match state.opener.open_session(&new_sid).await {
        Ok(opened) => opened,
        Err(err) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::Internal,
                &format!("failed to reopen replacement session: {err}"),
            );
        }
    };
    let new_summary = state.registry.register_opened_active(reopened);

    if state.registry.has_session(&session_id) {
        let _ = state.registry.close_and_wait_session(&session_id).await;
    }
    let _ = state.opener.delete_session(&session_id).await;

    json_response(
        StatusCode::CREATED,
        &meerai_protocol::CompactReplaceSessionResponse {
            session: mapper::map_summary(new_summary),
            memory_summary,
            memory_saved,
        },
    )
}
pub(super) async fn handle_rewind_session(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let rewind_req: RewindRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let turn_id = TurnId::from_raw(rewind_req.turn_id.trim());
    let scope = mapper::unmap_rewind_scope(rewind_req.scope);
    match state.registry.rewind(&session_id, turn_id, scope) {
        Ok(restored_prompt) => json_response(
            StatusCode::OK,
            &RewindResponse {
                accepted: true,
                restored_prompt,
            },
        ),
        Err(err) => host_err_response(err),
    }
}
pub(super) async fn handle_approval_decision(
    state: &AppState,
    raw_id: &str,
    raw_req_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body: ApprovalDecisionRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let request_id = RequestId::from_raw(raw_req_id);
    let decision = mapper::unmap_approval_decision(body.decision);
    let scope = body.scope.map(mapper::unmap_grant_scope);
    match state
        .registry
        .decide_approval(&session_id, request_id, decision, scope)
    {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
        Err(err) => host_err_response(err),
    }
}
pub(super) async fn handle_question_answer(
    state: &AppState,
    raw_id: &str,
    raw_req_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body: QuestionAnswerRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let request_id = RequestId::from_raw(raw_req_id);
    let answers = (!body.cancel).then(|| mapper::unmap_question_answers(body.answers));
    match state
        .registry
        .answer_question(&session_id, request_id, answers)
    {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
        Err(err) => host_err_response(err),
    }
}
pub(super) fn handle_session_context(state: &AppState, raw_id: &str) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.registry.context_for(&session_id) {
        Some(breakdown) => json_response(StatusCode::OK, &mapper::map_context_breakdown(breakdown)),
        None => json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            "no context report for this session yet",
        ),
    }
}
pub(super) async fn handle_session_blob(
    state: &AppState,
    raw_id: &str,
    blob_key: &str,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.opener.read_session_blob(&session_id, blob_key).await {
        Ok(content) => json_response(StatusCode::OK, &BlobResponse { content }),
        Err(err) => json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            &format!("failed to read blob: {err:#}"),
        ),
    }
}
pub(super) fn extract_blob_path(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("/api/sessions/")?;
    let (id, rest) = rest.split_once("/blobs/")?;
    (!id.is_empty() && !rest.is_empty()).then_some((id, rest))
}
