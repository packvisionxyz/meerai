use super::*;

pub(super) async fn handle_workspace_files(state: &AppState) -> Response<RespBody> {
    let Some(ws) = state.opener.workspace_query() else {
        return json_response(
            StatusCode::OK,
            &WorkspaceFilesResponse {
                files: Vec::new(),
                dirs: Vec::new(),
            },
        );
    };
    let (files, dirs) = tokio::task::spawn_blocking(move || {
        (
            discover_workspace_files(ws.as_ref()),
            discover_workspace_dirs(ws.as_ref()),
        )
    })
    .await
    .unwrap_or_default();
    json_response(StatusCode::OK, &WorkspaceFilesResponse { files, dirs })
}

fn home_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_dir())
}

fn path_text(path: &std::path::Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let Some(rest) = text.strip_prefix("//?/") else {
        return text;
    };
    match rest.strip_prefix("UNC/") {
        Some(unc) => format!("//{unc}"),
        None => rest.to_string(),
    }
}

fn fs_shortcuts(home: Option<&std::path::Path>) -> Vec<FsShortcutDto> {
    let mut shortcuts = Vec::new();
    if let Some(home) = home {
        let mut candidates = vec![("Home".to_string(), home.to_path_buf())];
        for label in ["Documents", "Downloads", "Desktop"] {
            let direct = home.join(label);
            let redirected = home.join("OneDrive").join(label);
            let path = if direct.is_dir() {
                direct
            } else if redirected.is_dir() {
                redirected
            } else {
                continue;
            };
            candidates.push((label.to_string(), path));
        }
        shortcuts.extend(
            candidates
                .into_iter()
                .filter(|(_, path)| path.is_dir())
                .map(|(label, path)| FsShortcutDto {
                    label,
                    path: path_text(&std::fs::canonicalize(&path).unwrap_or(path)),
                }),
        );
    }
    shortcuts.extend(drive_roots());
    shortcuts
}

fn drive_roots() -> Vec<FsShortcutDto> {
    if !cfg!(windows) {
        return Vec::new();
    }
    (b'A'..=b'Z')
        .map(|letter| format!("{}:/", letter as char))
        .filter(|root| std::path::Path::new(root).is_dir())
        .map(|root| FsShortcutDto {
            label: root.trim_end_matches('/').to_string(),
            path: root,
        })
        .collect()
}

fn resolve_fs_target(
    requested: Option<&str>,
    home: Option<&std::path::Path>,
    workspace_root: Option<&std::path::Path>,
) -> std::path::PathBuf {
    let fallback = || {
        workspace_root
            .map(std::path::Path::to_path_buf)
            .or_else(|| home.map(std::path::Path::to_path_buf))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| std::path::PathBuf::from("/"))
    };
    let Some(raw) = requested.map(str::trim).filter(|text| !text.is_empty()) else {
        return fallback();
    };
    if raw == "~" {
        return home
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(fallback);
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\"))
        && let Some(home) = home
    {
        return home.join(rest);
    }
    let path = std::path::Path::new(raw);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    if let Some(drive) = drive_relative(raw) {
        return drive;
    }
    workspace_root
        .map(|root| root.join(path))
        .unwrap_or_else(|| path.to_path_buf())
}

fn drive_relative(raw: &str) -> Option<std::path::PathBuf> {
    let bytes = raw.as_bytes();
    if bytes.len() < 2 || bytes[1] != b':' || !bytes[0].is_ascii_alphabetic() {
        return None;
    }
    let rest = &raw[2..];
    if !rest.is_empty() && !rest.starts_with(['/', '\\']) {
        return None;
    }
    let drive = format!("{}:/", &raw[..1]);
    let joined = format!("{drive}{}", rest.trim_start_matches(['/', '\\']));
    Some(std::path::PathBuf::from(joined))
}

fn list_fs_entries(current: &std::path::Path) -> Result<Vec<FsEntryDto>, String> {
    let read_dir =
        std::fs::read_dir(current).map_err(|err| format!("cannot read directory: {err}"))?;
    let mut entries = Vec::new();
    for entry_res in read_dir {
        let Ok(entry) = entry_res else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.is_empty() {
            continue;
        }
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        let kind = if file_type.is_dir() {
            FsEntryKindDto::Dir
        } else if file_type.is_file() {
            FsEntryKindDto::File
        } else if file_type.is_symlink() {
            let target = entry.path();
            if target.is_dir() {
                FsEntryKindDto::Dir
            } else if target.is_file() {
                FsEntryKindDto::File
            } else {
                continue;
            }
        } else {
            continue;
        };
        entries.push(FsEntryDto {
            name,
            path: path_text(&entry.path()),
            kind,
        });
    }
    entries.sort_by(|a, b| {
        let a_dir = a.kind == FsEntryKindDto::Dir;
        let b_dir = b.kind == FsEntryKindDto::Dir;
        b_dir
            .cmp(&a_dir)
            .then_with(|| a.name.starts_with('.').cmp(&b.name.starts_with('.')))
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
    });
    entries.truncate(500);
    Ok(entries)
}

pub(super) async fn handle_fs_list(
    state: &AppState,
    req: &Request<Incoming>,
) -> Response<RespBody> {
    let params = parse_query_params(req.uri().query());
    let requested = params.get("path").cloned();
    let workspace_root = state.opener.workspace_root();
    let listing = tokio::task::spawn_blocking(move || {
        let home = home_dir();
        let target = resolve_fs_target(
            requested.as_deref(),
            home.as_deref(),
            workspace_root.as_deref(),
        );
        let resolved = if target.is_dir() {
            target
        } else {
            target
                .ancestors()
                .find(|path| path.is_dir())
                .map(std::path::Path::to_path_buf)
                .or_else(|| home.clone())
                .unwrap_or(target)
        };
        let current = std::fs::canonicalize(&resolved).unwrap_or(resolved);
        let entries = list_fs_entries(&current)?;
        Ok::<FsListResponse, String>(FsListResponse {
            parent_path: current.parent().map(path_text),
            home_path: home
                .as_ref()
                .map(|path| std::fs::canonicalize(path).unwrap_or_else(|_| path.clone()))
                .map(|path| path_text(&path)),
            shortcuts: fs_shortcuts(home.as_deref()),
            current_path: path_text(&current),
            entries,
        })
    })
    .await;
    match listing {
        Ok(Ok(response)) => json_response(StatusCode::OK, &response),
        Ok(Err(message)) => json_error(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, &message),
        Err(_) => internal_error("directory listing task failed"),
    }
}

pub(super) async fn handle_workspace_search(
    state: &AppState,
    req: &Request<Incoming>,
) -> Response<RespBody> {
    let params = parse_query_params(req.uri().query());
    let mode = match params.get("mode").map(String::as_str) {
        Some("content") => SearchMode::Content,
        _ => SearchMode::Files,
    };
    let query = params.get("q").cloned().unwrap_or_default();
    let Some(ws) = state.opener.workspace_query() else {
        return json_response(
            StatusCode::OK,
            &mapper::map_search_results(mode, query, Vec::new()),
        );
    };
    let q_clone = query.clone();
    let matches = tokio::task::spawn_blocking(move || {
        let files = discover_workspace_files(ws.as_ref());
        match mode {
            SearchMode::Files => search_files(&files, &q_clone),
            SearchMode::Content => search_content(ws.as_ref(), &files, &q_clone),
        }
    })
    .await
    .unwrap_or_default();
    json_response(
        StatusCode::OK,
        &mapper::map_search_results(mode, query, matches),
    )
}
pub(super) async fn handle_workspace_preview(
    state: &AppState,
    req: &Request<Incoming>,
) -> Response<RespBody> {
    let params = parse_query_params(req.uri().query());
    let Some(path) = params.get("path").cloned().filter(|p| !p.trim().is_empty()) else {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "missing path parameter",
        );
    };
    let Some(root) = state.opener.workspace_root() else {
        return json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            "workspace root unavailable",
        );
    };
    if resolve_preview_path(&root, &path).is_none() && Path::new(&path).is_absolute() {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "path must be relative to workspace",
        );
    }
    let line = params.get("line").and_then(|v| v.parse::<usize>().ok());
    let height = params
        .get("height")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(40)
        .clamp(6, 200);
    match tokio::task::spawn_blocking(move || {
        let item = SearchMatch {
            path,
            line,
            column: None,
            snippet: String::new(),
        };
        build_search_preview(&root, &item, height)
    })
    .await
    {
        Ok(preview) => json_response(StatusCode::OK, &mapper::map_search_preview(preview)),
        Err(_) => internal_error("search preview task failed"),
    }
}
pub(super) async fn handle_workspace_changes(state: &AppState) -> Response<RespBody> {
    let Some(root) = state.opener.workspace_root() else {
        return json_response(
            StatusCode::OK,
            &Vec::<meerai_web_protocol::FileChangeDto>::new(),
        );
    };
    let changes = tokio::task::spawn_blocking(move || list_git_changes(&root))
        .await
        .unwrap_or_default();
    state.registry.emit_file_changes(changes.clone());
    let mapped: Vec<_> = changes.into_iter().map(mapper::map_file_change).collect();
    json_response(StatusCode::OK, &mapped)
}
pub(super) async fn handle_workspace_stage(
    state: &AppState,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: meerai_web_protocol::WorkspaceStageRequest = match parse_json(req).await {
        Ok(body) => body,
        Err(resp) => return resp,
    };
    if !body.path.split(" -> ").all(is_safe_relative_workspace_spec) {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "invalid stage path",
        );
    }
    let Some(root) = state.opener.workspace_root() else {
        return json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            "workspace root unavailable",
        );
    };
    let path = body.path;
    let stage = body.stage;
    let result = tokio::task::spawn_blocking(move || {
        if stage {
            stage_file(&root, &path)?;
        } else {
            unstage_file(&root, &path)?;
        }
        Ok::<_, String>(list_git_changes(&root))
    })
    .await;
    let changes = match result {
        Ok(Ok(changes)) => changes,
        Ok(Err(err)) => {
            return json_error(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, &err);
        }
        Err(err) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::Internal,
                &err.to_string(),
            );
        }
    };
    state.registry.emit_file_changes(changes.clone());
    let mapped: Vec<_> = changes.into_iter().map(mapper::map_file_change).collect();
    json_response(StatusCode::OK, &mapped)
}
pub(super) async fn handle_workspace_diff(
    state: &AppState,
    req: &Request<Incoming>,
) -> Response<RespBody> {
    let params = parse_query_params(req.uri().query());
    let Some(path) = params.get("path").cloned().filter(|p| !p.trim().is_empty()) else {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "missing path parameter",
        );
    };
    if !is_safe_relative_workspace_spec(&path) {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "invalid diff path",
        );
    }
    let status = params
        .get("status")
        .cloned()
        .unwrap_or_else(|| "M".to_string());
    let Some(root) = state.opener.workspace_root() else {
        return json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            "workspace root unavailable",
        );
    };
    let diff =
        match tokio::task::spawn_blocking(move || build_file_diff(&root, &path, &status)).await {
            Ok(diff) => diff,
            Err(_) => return internal_error("diff task failed"),
        };
    json_response(StatusCode::OK, &mapper::map_file_diff(diff))
}
pub(super) async fn handle_host_action(
    state: &AppState,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: HostActionRequest = match parse_json(req).await {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    let Some(action) = meerai_host::parse_host_action(&body.command) else {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "unsupported host command",
        );
    };
    let snapshot = state.registry.snapshot();
    let session_id = snapshot.active_session_id;
    let cmd_tx = session_id.as_ref().and_then(|id| state.registry.cmd_tx(id));
    let context = session_id
        .as_ref()
        .and_then(|id| state.registry.context_for(id));
    let project_root = state
        .opener
        .workspace_root()
        .unwrap_or_else(|| PathBuf::from("."));
    let mcp_project_root = state
        .opener
        .project_root_for(session_id.as_ref())
        .await
        .unwrap_or_else(|_| project_root.clone());
    let touches_mcp = action.touches_mcp();
    let result = if matches!(action, HostAction::InspectContext) {
        if let Some(cmd_tx) = &cmd_tx {
            let _ = cmd_tx.send(AgentCommand::InspectContext);
        }
        Ok(render_context(context.as_ref()))
    } else {
        execute_host_action(
            HostActionContext {
                opener: state.opener.as_ref(),
                project_root: &project_root,
                mcp_project_root: &mcp_project_root,
                session_id: session_id.as_ref(),
                cmd_tx: cmd_tx.as_ref(),
            },
            action,
        )
        .await
    };
    match result {
        Ok(text) => {
            let mcp_servers = if touches_mcp {
                mcp_server_rows(state, &mcp_project_root).await
            } else {
                None
            };
            json_response(StatusCode::OK, &HostActionResponse { text, mcp_servers })
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &format!("{err:#}"),
        ),
    }
}

pub(super) async fn handle_workspace_reveal(state: &AppState) -> Response<RespBody> {
    let Some(root) = state.opener.workspace_root() else {
        return json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            "workspace root unavailable",
        );
    };
    match meerai_host::reveal_in_file_manager(&root) {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &format!("{err:#}"),
        ),
    }
}

pub(super) async fn mcp_project_root(state: &AppState) -> PathBuf {
    let active_session_id = state.registry.snapshot().active_session_id;
    let project_root = state
        .opener
        .workspace_root()
        .unwrap_or_else(|| PathBuf::from("."));
    state
        .opener
        .project_root_for(active_session_id.as_ref())
        .await
        .unwrap_or(project_root)
}

async fn mcp_server_rows(state: &AppState, project_root: &Path) -> Option<Vec<McpServerInfoDto>> {
    let servers = state.opener.mcp_servers(project_root).await.ok()?;
    Some(
        servers
            .into_iter()
            .map(mapper::map_mcp_server_info)
            .collect(),
    )
}

pub(super) async fn handle_mcp_auth_status(
    state: &AppState,
    req: &Request<Incoming>,
) -> Response<RespBody> {
    let params = parse_query_params(req.uri().query());
    let server = params.get("server").cloned();
    let refresh = params
        .get("refresh")
        .map(|val| !matches!(val.as_str(), "false" | "0"))
        .unwrap_or(true);
    let root = mcp_project_root(state).await;
    match state
        .opener
        .mcp_auth_status(&root, server.as_deref(), refresh)
        .await
    {
        Ok(items) => {
            let mcp_servers = mcp_server_rows(state, &root).await.unwrap_or_default();
            json_response(
                StatusCode::OK,
                &McpAuthStatusResponse {
                    servers: items.into_iter().map(mapper::map_mcp_auth_status).collect(),
                    mcp_servers,
                },
            )
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &format!("{err:#}"),
        ),
    }
}

pub(super) async fn handle_mcp_auth_start(
    state: &AppState,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: McpOAuthStartRequest = match parse_json(req).await {
        Ok(body) => body,
        Err(resp) => return resp,
    };
    let root = mcp_project_root(state).await;
    match state.opener.mcp_auth_start(&root, &body.server).await {
        Ok(started) => json_response(
            StatusCode::OK,
            &McpOAuthStartResponse {
                server: started.server,
                authorize_url: started.authorize_url,
                callback_url: started.callback_url,
                state: started.state,
            },
        ),
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &format!("{err:#}"),
        ),
    }
}

pub(super) async fn handle_mcp_auth_complete(
    state: &AppState,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: McpOAuthCompleteRequest = match parse_json(req).await {
        Ok(body) => body,
        Err(resp) => return resp,
    };
    let root = mcp_project_root(state).await;
    match state
        .opener
        .mcp_auth_complete(&root, &body.server, &body.callback_input)
        .await
    {
        Ok(status) => {
            let mcp_servers = mcp_server_rows(state, &root).await.unwrap_or_default();
            json_response(
                StatusCode::OK,
                &McpAuthActionResponse {
                    server: mapper::map_mcp_auth_status(status),
                    mcp_servers,
                },
            )
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &format!("{err:#}"),
        ),
    }
}

pub(super) async fn handle_mcp_auth_credentials(
    state: &AppState,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: McpAuthStoreRequest = match parse_json(req).await {
        Ok(body) => body,
        Err(resp) => return resp,
    };
    let root = mcp_project_root(state).await;
    let res = if let Some(token) = body
        .bearer_token
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        state
            .opener
            .mcp_auth_store_bearer(&root, &body.server, token)
            .await
    } else if !body.env.is_empty() {
        state
            .opener
            .mcp_auth_store_env(&root, &body.server, body.env)
            .await
    } else {
        return json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            "provide bearerToken or non-empty env values",
        );
    };
    match res {
        Ok(status) => {
            let mcp_servers = mcp_server_rows(state, &root).await.unwrap_or_default();
            json_response(
                StatusCode::OK,
                &McpAuthActionResponse {
                    server: mapper::map_mcp_auth_status(status),
                    mcp_servers,
                },
            )
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &format!("{err:#}"),
        ),
    }
}

pub(super) async fn handle_mcp_auth_clear(
    state: &AppState,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let body: McpAuthClearRequest = match parse_json(req).await {
        Ok(body) => body,
        Err(resp) => return resp,
    };
    let root = mcp_project_root(state).await;
    match state.opener.mcp_auth_clear(&root, &body.server).await {
        Ok(status) => {
            let mcp_servers = mcp_server_rows(state, &root).await.unwrap_or_default();
            json_response(
                StatusCode::OK,
                &McpAuthActionResponse {
                    server: mapper::map_mcp_auth_status(status),
                    mcp_servers,
                },
            )
        }
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            &format!("{err:#}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("meerai-fs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn resolve_fs_target_accepts_absolute_home_and_relative_paths() {
        let home = std::path::Path::new("/home/dev");
        let workspace = std::path::Path::new("/repo/demo");
        assert_eq!(
            resolve_fs_target(Some("/etc"), Some(home), Some(workspace)),
            std::path::PathBuf::from("/etc")
        );
        assert_eq!(
            resolve_fs_target(Some("~"), Some(home), Some(workspace)),
            std::path::PathBuf::from("/home/dev")
        );
        assert_eq!(
            resolve_fs_target(Some("~/Documents"), Some(home), Some(workspace)),
            std::path::PathBuf::from("/home/dev/Documents")
        );
        assert_eq!(
            resolve_fs_target(Some("src/lib"), Some(home), Some(workspace)),
            std::path::PathBuf::from("/repo/demo/src/lib")
        );
        assert_eq!(
            resolve_fs_target(None, Some(home), Some(workspace)),
            std::path::PathBuf::from("/repo/demo")
        );
    }

    #[test]
    fn resolve_fs_target_accepts_windows_drive_and_unc_paths() {
        let home = std::path::Path::new("/home/dev");
        let workspace = std::path::Path::new("/repo/demo");
        assert_eq!(
            resolve_fs_target(Some("C:/Users/dev"), Some(home), Some(workspace)),
            std::path::PathBuf::from("C:/Users/dev")
        );
        assert_eq!(
            resolve_fs_target(Some("D:"), Some(home), Some(workspace)),
            std::path::PathBuf::from("D:/")
        );
        assert_eq!(
            resolve_fs_target(Some("D:\\"), Some(home), Some(workspace)),
            std::path::PathBuf::from("D:/")
        );
        assert_eq!(
            resolve_fs_target(Some("//server/share"), Some(home), Some(workspace)),
            std::path::PathBuf::from("//server/share")
        );
    }

    #[test]
    fn drive_relative_ignores_names_that_only_look_like_drives() {
        assert_eq!(drive_relative("C:"), Some(std::path::PathBuf::from("C:/")));
        assert_eq!(
            drive_relative("C:/Users"),
            Some(std::path::PathBuf::from("C:/Users"))
        );
        assert_eq!(
            drive_relative("C:\\Users"),
            Some(std::path::PathBuf::from("C:/Users"))
        );
        assert_eq!(drive_relative("src/lib"), None);
        assert_eq!(drive_relative("cargo"), None);
        assert_eq!(drive_relative("1:/x"), None);
    }

    #[test]
    fn path_text_strips_windows_verbatim_prefixes() {
        assert_eq!(path_text(std::path::Path::new("/repo/demo")), "/repo/demo");
        assert_eq!(
            path_text(std::path::Path::new("//?/C:/Users/dev")),
            "C:/Users/dev"
        );
        assert_eq!(
            path_text(std::path::Path::new("//?/UNC/server/share")),
            "//server/share"
        );
    }

    #[test]
    fn list_fs_entries_sorts_directories_first_and_skips_hidden_last() {
        let dir = temp_dir("list");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("README.md"), "hi").unwrap();
        std::fs::write(dir.join(".env.example"), "x").unwrap();

        let entries = list_fs_entries(&dir).unwrap();
        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["src", "README.md", ".env.example"]);
        assert_eq!(entries[0].kind, FsEntryKindDto::Dir);
        assert_eq!(entries[1].kind, FsEntryKindDto::File);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fs_shortcuts_only_include_existing_directories() {
        let home = temp_dir("shortcuts");
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        let shortcuts = fs_shortcuts(Some(&home));
        let labels: Vec<&str> = shortcuts.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, vec!["Home", "Documents"]);
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn fs_shortcuts_fall_back_to_onedrive_redirected_folders() {
        let home = temp_dir("shortcuts-onedrive");
        std::fs::create_dir_all(home.join("OneDrive").join("Documents")).unwrap();
        let shortcuts = fs_shortcuts(Some(&home));
        let documents = shortcuts
            .iter()
            .find(|item| item.label == "Documents")
            .expect("Documents shortcut");
        assert!(documents.path.ends_with("/OneDrive/Documents"));
        std::fs::remove_dir_all(&home).unwrap();
    }
}
