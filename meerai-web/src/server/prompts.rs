use super::*;

use base64::Engine;

fn hydrate_image_attachment(
    mut item: PromptAttachment,
    workspace_root: Option<&std::path::Path>,
) -> PromptAttachment {
    if item.kind != PromptAttachmentKind::File || item.image_base64.is_some() {
        return item;
    }
    let is_image = [".png", ".jpg", ".jpeg", ".gif", ".webp"]
        .iter()
        .any(|ext| item.path.to_ascii_lowercase().ends_with(ext));
    if !is_image {
        return item;
    }
    let Some(workspace_root) = workspace_root else {
        return item;
    };
    let Some(resolved) = resolve_attachment_path(workspace_root, &item.path) else {
        return item;
    };
    let mime = match resolved.extension().and_then(|ext| ext.to_str()) {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => return item,
    };
    let Ok(bytes) = std::fs::read(&resolved) else {
        return item;
    };
    if bytes.len() > 20 * 1024 * 1024 {
        return item;
    }
    item.image_base64 = Some(base64::engine::general_purpose::STANDARD.encode(bytes));
    item.mime_type = Some(mime.to_string());
    item
}

fn map_prompt_attachments(
    items: Vec<PromptAttachmentDto>,
    workspace_root: Option<&std::path::Path>,
) -> Vec<PromptAttachment> {
    items
        .into_iter()
        .map(|item| {
            let attachment = PromptAttachment {
                path: item.path,
                kind: match item.kind {
                    PromptAttachmentKindDto::File => PromptAttachmentKind::File,
                    PromptAttachmentKindDto::Dir => PromptAttachmentKind::Dir,
                },
                image_base64: item.image_base64,
                mime_type: item.mime_type,
            };
            hydrate_image_attachment(attachment, workspace_root)
        })
        .collect()
}

pub(super) async fn handle_submit_prompt(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let prompt_req: SubmitPromptRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let workspace_root = state.opener.workspace_root();
    let attachments = map_prompt_attachments(prompt_req.attachments, workspace_root.as_deref());
    match state.registry.submit_prompt_with_attachments(
        &session_id,
        prompt_req.prompt,
        prompt_req.display,
        attachments,
    ) {
        Ok(()) => json_response(
            StatusCode::OK,
            &SubmitPromptResponse {
                accepted: true,
                session_id: session_id.to_string(),
            },
        ),
        Err(err) => host_err_response(err),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hydrates_image_attachment_from_workspace_path() {
        let dir =
            std::env::temp_dir().join(format!("meerai-attachment-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shot.png");
        std::fs::write(&path, b"png-bytes").unwrap();
        let attachment = PromptAttachment {
            path: "shot.png".to_string(),
            kind: PromptAttachmentKind::File,
            image_base64: None,
            mime_type: None,
        };
        let hydrated = hydrate_image_attachment(attachment, Some(&dir));
        assert_eq!(hydrated.mime_type.as_deref(), Some("image/png"));
        assert_eq!(
            hydrated.image_base64.as_deref(),
            Some(
                base64::engine::general_purpose::STANDARD
                    .encode(b"png-bytes")
                    .as_str(),
            )
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

pub(super) async fn handle_steer_prompt(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let prompt_req: SubmitPromptRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let workspace_root = state.opener.workspace_root();
    let attachments = map_prompt_attachments(prompt_req.attachments, workspace_root.as_deref());
    match state.registry.steer_prompt_with_attachments(
        &session_id,
        prompt_req.prompt,
        prompt_req.display,
        attachments,
    ) {
        Ok(()) => json_response(
            StatusCode::OK,
            &SubmitPromptResponse {
                accepted: true,
                session_id: session_id.to_string(),
            },
        ),
        Err(err) => host_err_response(err),
    }
}
pub(super) fn handle_simple_session_cmd(
    raw_id: &str,
    op: impl FnOnce(&SessionId) -> Result<(), HostError>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match op(&session_id) {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
        Err(err) => host_err_response(err),
    }
}
pub(super) async fn handle_user_shell(
    state: &AppState,
    raw_id: &str,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let session_id = match parse_session_id(raw_id) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if state
        .registry
        .session_summary(&session_id)
        .is_some_and(|summary| summary.transient)
    {
        return json_error(
            StatusCode::FORBIDDEN,
            ApiErrorCode::Forbidden,
            "btw is read-only",
        );
    }
    let body: RunShellRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let command = body.command.trim().to_string();
    if command.is_empty() {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "shell command must not be empty",
        );
    }
    let run_id = match state
        .registry
        .begin_user_shell(&session_id, &command, body.run_id)
    {
        Ok(id) => id,
        Err(err) => return host_err_response(err),
    };
    let result = state.opener.run_user_shell(&command).await;
    if let Some(root) = state.opener.workspace_root() {
        refresh_file_changes_once(&root, &state.registry).await;
    }
    match result {
        Ok(output) => {
            state
                .registry
                .finish_user_shell(&session_id, &run_id, Ok(output.clone()));
            json_response(StatusCode::OK, &RunShellResponse { output })
        }
        Err(err) => {
            let msg = err.to_string();
            state
                .registry
                .finish_user_shell(&session_id, &run_id, Err(msg.clone()));
            json_error(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, &msg)
        }
    }
}
