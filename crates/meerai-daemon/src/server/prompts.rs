use super::*;

use base64::Engine;

const MAX_ATTACHMENT_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

fn image_mime_for(path: &std::path::Path) -> Option<&'static str> {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("png") => Some("image/png"),
        Some("jpg") | Some("jpeg") => Some("image/jpeg"),
        Some("gif") => Some("image/gif"),
        Some("webp") => Some("image/webp"),
        _ => None,
    }
}

fn hydrate_image_attachment(
    mut item: PromptAttachment,
    workspace_root: Option<&std::path::Path>,
) -> (PromptAttachment, Option<String>) {
    if item.kind != PromptAttachmentKind::File || item.image_base64.is_some() {
        return (item, None);
    }
    let is_image = [".png", ".jpg", ".jpeg", ".gif", ".webp"]
        .iter()
        .any(|ext| item.path.to_ascii_lowercase().ends_with(ext));
    if !is_image {
        return (item, None);
    }
    let attached = item.path.clone();
    let notice = move |reason: &str| {
        Some(format!(
            "Attached image {attached} was not sent: {reason}. The agent can still read it with a tool call, which asks for approval."
        ))
    };
    let resolved = workspace_root
        .and_then(|root| resolve_attachment_path(root, &item.path))
        .or_else(|| resolve_attached_image_path(&item.path));
    let Some(resolved) = resolved else {
        return (item, notice("the file was not found"));
    };
    let Some(mime) = image_mime_for(&resolved) else {
        return (item, notice("the image type is not supported"));
    };
    match std::fs::metadata(&resolved) {
        Ok(meta) if meta.len() > MAX_ATTACHMENT_IMAGE_BYTES => {
            return (item, notice("the file is larger than 20 MB"));
        }
        Ok(_) => {}
        Err(_) => return (item, notice("the file could not be read")),
    }
    let Ok(bytes) = std::fs::read(&resolved) else {
        return (item, notice("the file could not be read"));
    };
    item.image_base64 = Some(base64::engine::general_purpose::STANDARD.encode(bytes));
    item.mime_type = Some(mime.to_string());
    (item, None)
}

pub(super) fn map_prompt_attachments(
    items: Vec<PromptAttachmentDto>,
    workspace_root: Option<&std::path::Path>,
) -> (Vec<PromptAttachment>, Vec<String>) {
    let mut notices = Vec::new();
    let attachments = items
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
            let (hydrated, notice) = hydrate_image_attachment(attachment, workspace_root);
            notices.extend(notice);
            hydrated
        })
        .collect();
    (attachments, notices)
}

fn steer_image_notices(attachments: &[PromptAttachment]) -> Vec<String> {
    attachments
        .iter()
        .filter(|item| item.image_base64.is_some())
        .map(|item| {
            format!(
                "Attached image {} was not sent: images cannot be added while the agent is running. Send it again after the turn ends.",
                item.path
            )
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
    let (attachments, attachment_notices) =
        map_prompt_attachments(prompt_req.attachments, workspace_root.as_deref());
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
                attachment_notices,
            },
        ),
        Err(err) => host_err_response(err),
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
    let (attachments, mut attachment_notices) =
        map_prompt_attachments(prompt_req.attachments, workspace_root.as_deref());
    attachment_notices.extend(steer_image_notices(&attachments));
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
                attachment_notices,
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
        let (hydrated, notice) = hydrate_image_attachment(attachment, Some(&dir));
        assert_eq!(notice, None);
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

    #[test]
    fn hydrates_image_attachment_from_absolute_path_outside_the_workspace() {
        let workspace =
            std::env::temp_dir().join(format!("meerai-attachment-ws-{}", std::process::id()));
        let outside =
            std::env::temp_dir().join(format!("meerai-attachment-outside-{}", std::process::id()));
        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let path = outside.join("shot.png");
        std::fs::write(&path, b"png-bytes").unwrap();
        let attachment = PromptAttachment {
            path: path.to_string_lossy().to_string(),
            kind: PromptAttachmentKind::File,
            image_base64: None,
            mime_type: None,
        };
        let (hydrated, notice) = hydrate_image_attachment(attachment, Some(&workspace));
        assert_eq!(notice, None);
        assert_eq!(hydrated.mime_type.as_deref(), Some("image/png"));
        assert_eq!(
            hydrated.image_base64.as_deref(),
            Some(
                base64::engine::general_purpose::STANDARD
                    .encode(b"png-bytes")
                    .as_str(),
            )
        );
        std::fs::remove_dir_all(&workspace).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
    }

    #[test]
    fn hydrates_image_attachment_without_a_workspace_root() {
        let dir =
            std::env::temp_dir().join(format!("meerai-attachment-noroot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shot.png");
        std::fs::write(&path, b"png-bytes").unwrap();
        let attachment = PromptAttachment {
            path: path.to_string_lossy().to_string(),
            kind: PromptAttachmentKind::File,
            image_base64: None,
            mime_type: None,
        };
        let (hydrated, notice) = hydrate_image_attachment(attachment, None);
        assert_eq!(notice, None);
        assert_eq!(hydrated.mime_type.as_deref(), Some("image/png"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn steering_reports_each_image_that_is_not_sent() {
        let attachments = vec![
            PromptAttachment {
                path: "Screenshot.png".to_string(),
                kind: PromptAttachmentKind::File,
                image_base64: Some("iVBORw0KGgo=".to_string()),
                mime_type: Some("image/png".to_string()),
            },
            PromptAttachment {
                path: "src/lib.rs".to_string(),
                kind: PromptAttachmentKind::File,
                image_base64: None,
                mime_type: None,
            },
        ];
        assert_eq!(
            steer_image_notices(&attachments),
            vec![
                "Attached image Screenshot.png was not sent: images cannot be added while the agent is running. Send it again after the turn ends."
                    .to_string()
            ]
        );
    }

    #[test]
    fn leaves_relative_image_paths_unresolved_outside_the_workspace() {
        let attachment = PromptAttachment {
            path: "Desktop/shot.png".to_string(),
            kind: PromptAttachmentKind::File,
            image_base64: None,
            mime_type: None,
        };
        let (hydrated, notice) = hydrate_image_attachment(attachment, None);
        assert_eq!(hydrated.mime_type, None);
        assert_eq!(hydrated.image_base64, None);
        let notice = notice.expect("a dropped image must report a notice");
        assert!(notice.contains("Desktop/shot.png"), "{notice}");
        assert!(notice.contains("not found"), "{notice}");
    }

    #[test]
    fn reports_a_notice_when_an_attached_image_is_missing() {
        let attachment = PromptAttachment {
            path: "/nonexistent/meerai/shot.png".to_string(),
            kind: PromptAttachmentKind::File,
            image_base64: None,
            mime_type: None,
        };
        let (hydrated, notice) = hydrate_image_attachment(attachment, None);
        assert_eq!(hydrated.image_base64, None);
        let notice = notice.expect("a missing image must report a notice");
        assert!(notice.contains("not found"), "{notice}");
    }

    #[test]
    fn reports_a_notice_when_an_attached_image_is_too_large() {
        let dir =
            std::env::temp_dir().join(format!("meerai-attachment-large-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("big.png");
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_ATTACHMENT_IMAGE_BYTES + 1).unwrap();
        drop(file);
        let attachment = PromptAttachment {
            path: path.to_string_lossy().to_string(),
            kind: PromptAttachmentKind::File,
            image_base64: None,
            mime_type: None,
        };
        let (hydrated, notice) = hydrate_image_attachment(attachment, None);
        assert_eq!(hydrated.image_base64, None);
        let notice = notice.expect("an oversized image must report a notice");
        assert!(notice.contains("larger than 20 MB"), "{notice}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn non_image_attachments_stay_silent_and_keep_their_path() {
        let (attachments, notices) = map_prompt_attachments(
            vec![PromptAttachmentDto {
                path: "/Users/someone/Desktop/notes.md".to_string(),
                kind: PromptAttachmentKindDto::File,
                image_base64: None,
                mime_type: None,
            }],
            None,
        );
        assert!(notices.is_empty(), "{notices:?}");
        assert_eq!(attachments.len(), 1);
        assert_eq!(attachments[0].path, "/Users/someone/Desktop/notes.md");
        assert_eq!(attachments[0].image_base64, None);
    }
}
