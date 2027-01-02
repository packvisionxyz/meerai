use std::path::{Path, PathBuf};

use meerai_core::{EffectClass, ObservationStatus, ToolError, ToolOutput, ToolRun, Toolset};
use meerai_tools::CodeTools;
use serde_json::json;

struct Workspace {
    directory: tempfile::TempDir,
}

impl Workspace {
    fn new() -> Self {
        Self {
            directory: tempfile::tempdir().unwrap(),
        }
    }

    fn root(&self) -> &Path {
        self.directory.path()
    }

    fn tools(&self) -> CodeTools {
        CodeTools::new(self.root())
    }
}

fn failure_text(run: &ToolRun) -> String {
    match &run.output {
        ToolOutput::Fail(text) => text.clone(),
        other => panic!("expected failure output, got {other:?}"),
    }
}

#[test]
fn exposes_workspace_configuration() {
    let tools = CodeTools::new("/tmp/workspace")
        .with_writable_roots(vec![PathBuf::from("/tmp/extra")])
        .with_readable_roots(vec![PathBuf::from("/tmp/blobs")]);

    assert_eq!(tools.workspace_root(), Path::new("/tmp/workspace"));
    assert_eq!(tools.writable_roots(), [PathBuf::from("/tmp/extra")]);
    assert_eq!(tools.readable_roots(), [PathBuf::from("/tmp/blobs")]);
}

#[test]
fn definitions_and_effect_classes_cover_all_tools() {
    let workspace = Workspace::new();
    let tools = workspace.tools();
    let definitions = tools.definition();

    assert_eq!(definitions.len(), 8);
    assert_eq!(tools.name(), "code");

    let names: Vec<&str> = definitions.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "code-read_file",
            "code-inspect_video",
            "code-write_file",
            "code-edit_file",
            "code-list_dir",
            "code-grep",
            "code-glob",
            "code-shell",
        ]
    );

    for definition in &definitions {
        assert!(tools.contain(&definition.name));
        assert!(!definition.description.is_empty());
        assert_eq!(definition.r#type, "function");
        assert_eq!(definition.parameters["type"], "object");
        assert!(
            !definition.parameters["properties"]
                .as_object()
                .unwrap()
                .is_empty()
        );
    }

    assert!(definitions[0].parameters["properties"]["path"].is_object());
    assert!(definitions[0].parameters["properties"]["files"].is_object());
    assert!(definitions[0].parameters["properties"]["offset"].is_object());
    assert!(definitions[0].parameters["properties"]["limit"].is_object());
    assert_eq!(definitions[1].parameters["required"], json!(["path"]));
    assert!(definitions[1].parameters["properties"]["max_frames"].is_object());
    assert!(definitions[3].parameters["properties"]["edits"].is_object());
    assert!(definitions[4].parameters["properties"]["depth"].is_object());
    assert!(definitions[5].parameters["properties"]["output_mode"].is_object());
    assert!(definitions[5].parameters["properties"]["context"].is_object());
    assert!(definitions[5].parameters["properties"]["paths"].is_object());
    assert!(definitions[6].parameters["properties"]["patterns"].is_object());
    assert_eq!(definitions[7].parameters["required"], json!(["command"]));
    assert!(definitions[7].parameters["properties"]["timeout_ms"].is_object());

    assert!(!tools.contain("read_file"));
    assert!(!tools.contain("code-remove_file"));

    assert_eq!(tools.effect_of("code-read_file"), EffectClass::Read);
    assert_eq!(tools.effect_of("code-inspect_video"), EffectClass::Read);
    assert_eq!(tools.effect_of("code-list_dir"), EffectClass::Read);
    assert_eq!(tools.effect_of("code-grep"), EffectClass::Read);
    assert_eq!(tools.effect_of("code-glob"), EffectClass::Read);
    assert_eq!(tools.effect_of("code-write_file"), EffectClass::Write);
    assert_eq!(tools.effect_of("code-edit_file"), EffectClass::Write);
    assert_eq!(tools.effect_of("code-shell"), EffectClass::Execute);
    assert_eq!(tools.effect_of("code-unknown"), EffectClass::Read);
}

#[tokio::test]
async fn unknown_tools_and_malformed_arguments_are_typed_errors() {
    let workspace = Workspace::new();
    let tools = workspace.tools();

    let error = tools.invoke("code-remove_file", "{}").await.unwrap_err();
    assert!(matches!(error, ToolError::InvalidFunctionName(name) if name == "code-remove_file"));

    let error = tools.invoke("read_file", "{}").await.unwrap_err();
    assert!(matches!(error, ToolError::InvalidFunctionName(name) if name == "read_file"));

    let error = tools
        .invoke("code-read_file", "{ not json")
        .await
        .unwrap_err();
    assert!(matches!(error, ToolError::WrongArguments(_)));

    let error = tools
        .invoke("code-shell", json!({ "command": 42 }).to_string().as_str())
        .await
        .unwrap_err();
    assert!(matches!(error, ToolError::WrongArguments(_)));
}

#[tokio::test]
async fn web_tools_enforce_network_policy_and_emit_escalation_hint() {
    use meerai_tools::{
        NetworkPolicy, SharedNetworkPolicyResolver, WebEscalationProfile, WebTools,
    };

    let denied = WebTools::new()
        .with_network_policy_resolver(SharedNetworkPolicyResolver::new(|| NetworkPolicy::Deny));
    let deny_run = denied
        .invoke_structured("web-fetch", r#"{"url":"https://fonts.google.com"}"#)
        .await
        .unwrap();
    assert_eq!(deny_run.observation.status, ObservationStatus::Error);
    assert!(deny_run.observation.hint.as_deref().is_some_and(|h| {
        h.contains("blocked or inaccessible") && !h.contains("studio-") && !h.contains("hub-")
    }));
    let studio_denied = WebTools::new()
        .with_escalation_profile(WebEscalationProfile::Studio)
        .with_network_policy_resolver(SharedNetworkPolicyResolver::new(|| NetworkPolicy::Deny));
    let studio_run = studio_denied
        .invoke_structured("web-fetch", r#"{"url":"https://fonts.google.com"}"#)
        .await
        .unwrap();
    assert!(studio_run.observation.hint.as_deref().is_some_and(|h| {
        h.contains("studio-request_permission") && !h.contains("hub-request_permission")
    }));
    let hub_denied = WebTools::new()
        .with_escalation_profile(WebEscalationProfile::Hub)
        .with_network_policy_resolver(SharedNetworkPolicyResolver::new(|| NetworkPolicy::Deny));
    let hub_run = hub_denied
        .invoke_structured("web-fetch", r#"{"url":"https://fonts.google.com"}"#)
        .await
        .unwrap();
    assert!(hub_run.observation.hint.as_deref().is_some_and(|h| {
        h.contains("hub-request_permission") && !h.contains("studio-request_permission")
    }));
    let deny_search = denied
        .invoke_structured("web-search", r#"{"query":"google fonts"}"#)
        .await
        .unwrap();
    assert_eq!(deny_search.observation.status, ObservationStatus::Error);
    assert!(deny_search.observation.hint.is_some());

    let allowlist =
        WebTools::new().with_network_policy_resolver(SharedNetworkPolicyResolver::new(|| {
            NetworkPolicy::allow_hosts(vec![r"^fonts\.google\.com$".to_string()])
        }));
    let blocked_run = allowlist
        .invoke_structured("web-fetch", r#"{"url":"https://blocked.example.com"}"#)
        .await
        .unwrap();
    assert_eq!(blocked_run.observation.status, ObservationStatus::Error);
    assert!(failure_text(&blocked_run).contains("not in the network allowlist"));
    assert!(
        blocked_run
            .observation
            .hint
            .as_deref()
            .is_some_and(|h| h.contains("blocked.example.com"))
    );
}

#[tokio::test]
async fn read_file_loads_webp_image_and_rejects_corrupt_header() {
    use base64::Engine as _;

    let workspace = Workspace::new();
    let webp_bytes = b"RIFF\x0c\x00\x00\x00WEBPVP8 \x00\x00\x00\x00";
    let valid_path = workspace.root().join("preview.WEBP");
    std::fs::write(&valid_path, webp_bytes).unwrap();
    let corrupt_path = workspace.root().join("bad.webp");
    std::fs::write(&corrupt_path, b"not a webp image").unwrap();

    let tools = workspace.tools();
    let ok_run = tools
        .invoke_structured("code-read_file", r#"{"path":"preview.WEBP"}"#)
        .await
        .unwrap();
    assert!(matches!(ok_run.output, ToolOutput::Text(_)));
    assert_eq!(ok_run.images.len(), 1);
    assert_eq!(ok_run.images[0].mime_type, "image/webp");
    assert_eq!(
        ok_run.images[0].data_base64,
        base64::engine::general_purpose::STANDARD.encode(webp_bytes)
    );

    let bad_run = tools
        .invoke_structured("code-read_file", r#"{"path":"bad.webp"}"#)
        .await
        .unwrap();
    assert!(matches!(bad_run.output, ToolOutput::Fail(_)));
    assert!(bad_run.images.is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn inspect_video_and_read_file_sample_frames_via_workspace_bin() {
    use std::os::unix::fs::PermissionsExt;

    let ts =
        meerai_tools::video::compute_sample_timestamps(Some(10.0), Some(0.0), None, 20).unwrap();
    assert_eq!(ts.len(), meerai_tools::video::MAX_VIDEO_FRAMES_CAP);
    assert!(
        meerai_tools::video::compute_sample_timestamps(Some(10.0), Some(5.0), Some(2.0), 4)
            .is_err()
    );

    let workspace = Workspace::new();
    let bin_dir = workspace.root().join(".meerai/bin");
    std::fs::create_dir_all(&bin_dir).unwrap();

    let ffprobe = bin_dir.join("ffprobe");
    std::fs::write(
        &ffprobe,
        "#!/bin/sh\nprintf '%s' '{\"format\":{\"format_name\":\"mov,mp4\",\"duration\":\"4.0\"},\"streams\":[{\"codec_type\":\"video\",\"codec_name\":\"h264\",\"width\":1280,\"height\":720,\"avg_frame_rate\":\"30/1\",\"pix_fmt\":\"yuv420p\"},{\"codec_type\":\"audio\",\"codec_name\":\"aac\",\"sample_rate\":\"48000\",\"channels\":2}]}'\n",
    )
    .unwrap();
    std::fs::set_permissions(&ffprobe, std::fs::Permissions::from_mode(0o755)).unwrap();

    let ffmpeg = bin_dir.join("ffmpeg");
    std::fs::write(
        &ffmpeg,
        "#!/bin/sh\nprintf '\\377\\330\\377\\340\\000\\020JFIF\\000'\n",
    )
    .unwrap();
    std::fs::set_permissions(&ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();

    std::fs::write(workspace.root().join("clip.mp4"), b"fake-mp4-bytes").unwrap();

    let tools = workspace.tools();
    let inspected = tools
        .invoke_structured(
            "code-inspect_video",
            r#"{"path":"clip.mp4","start_sec":0,"end_sec":4,"max_frames":3}"#,
        )
        .await
        .unwrap();
    let ToolOutput::Text(ref json_text) = inspected.output else {
        panic!("expected text output, got {:?}", inspected.output);
    };
    let parsed: serde_json::Value = serde_json::from_str(json_text).unwrap();
    assert_eq!(parsed["videoCodec"], "h264");
    assert_eq!(parsed["width"], 1280);
    assert_eq!(parsed["framesExtracted"], 3);
    assert_eq!(inspected.images.len(), 3);
    assert!(
        inspected
            .images
            .iter()
            .all(|img| img.mime_type == "image/jpeg")
    );

    let read_run = tools
        .invoke_structured("code-read_file", r#"{"path":"clip.mp4"}"#)
        .await
        .unwrap();
    assert!(matches!(read_run.output, ToolOutput::Text(ref s) if s.contains("Sampled 6 frame(s)")));
    assert_eq!(read_run.images.len(), 6);
}

#[tokio::test]
async fn batch_tools_read_edit_grep_list_and_glob() {
    let workspace = Workspace::new();
    let root = workspace.root();
    std::fs::create_dir_all(root.join("src/nested")).unwrap();
    std::fs::write(root.join("src/a.rs"), "line1\nalpha (lit)\nline3\nline4\n").unwrap();
    std::fs::write(root.join("src/b.rs"), "beta1\nbeta2\nalpha (lit)\n").unwrap();
    std::fs::write(root.join("src/nested/c.ts"), "export const v = 1;\n").unwrap();
    std::fs::write(root.join(".env"), "SECRET=nope\n").unwrap();

    let tools = workspace.tools();

    assert_eq!(
        tools.permission_resources(
            "code-read_file",
            r#"{"files":["src/a.rs",{"path":"src/b.rs"}]}"#,
        ),
        vec!["src/a.rs", "src/b.rs"]
    );
    assert_eq!(
        tools.permission_resources(
            "code-edit_file",
            r#"{"edits":[{"path":"src/a.rs","old_string":"x","new_string":"y"},{"path":"src/b.rs","old_string":"x","new_string":"y"}]}"#,
        ),
        vec!["src/a.rs", "src/b.rs"]
    );

    let batch_read = tools
        .invoke_structured(
            "code-read_file",
            r#"{"files":[{"path":"src/a.rs","offset":1,"limit":2},"src/b.rs"]}"#,
        )
        .await
        .unwrap();
    let ToolOutput::Text(read_text) = batch_read.output else {
        panic!("expected batch read success");
    };
    assert!(read_text.contains("=== src/a.rs (lines 1-2) ==="));
    assert!(read_text.contains("1:line1"));
    assert!(read_text.contains("=== src/b.rs ==="));
    assert!(read_text.contains("1:beta1"));

    let refused_read = tools
        .invoke_structured("code-read_file", r#"{"files":["src/a.rs",".env"]}"#)
        .await
        .unwrap();
    assert_eq!(refused_read.observation.status, ObservationStatus::Refused);

    let failed_edit = tools
        .invoke_structured(
            "code-edit_file",
            r#"{"edits":[{"path":"src/a.rs","old_string":"line1","new_string":"CHANGED"},{"path":"src/b.rs","old_string":"DOES_NOT_EXIST","new_string":"NO"}]}"#,
        )
        .await
        .unwrap();
    assert_eq!(failed_edit.observation.status, ObservationStatus::Error);
    assert!(
        std::fs::read_to_string(root.join("src/a.rs"))
            .unwrap()
            .starts_with("line1")
    );

    let ok_edit = tools
        .invoke_structured(
            "code-edit_file",
            r#"{"edits":[{"path":"src/a.rs","old_string":"line1","new_string":"ONE"},{"path":"src/a.rs","old_string":"line4","new_string":"FOUR"},{"path":"src/b.rs","old_string":"beta1","new_string":"BETA1"}]}"#,
        )
        .await
        .unwrap();
    assert_eq!(ok_edit.observation.status, ObservationStatus::Success);
    assert_eq!(ok_edit.file_changes.len(), 2);
    assert!(
        std::fs::read_to_string(root.join("src/a.rs"))
            .unwrap()
            .contains("ONE")
    );
    assert!(
        std::fs::read_to_string(root.join("src/a.rs"))
            .unwrap()
            .contains("FOUR")
    );
    assert!(
        std::fs::read_to_string(root.join("src/b.rs"))
            .unwrap()
            .contains("BETA1")
    );

    let grep_ctx = tools
        .invoke_structured(
            "code-grep",
            r#"{"pattern":"alpha (lit)","fixed_strings":true,"context":1,"exclude":"*b.rs","paths":["src"]}"#,
        )
        .await
        .unwrap();
    let ToolOutput::Text(ctx_text) = grep_ctx.output else {
        panic!("expected grep context success");
    };
    assert!(ctx_text.contains("src/a.rs-1-ONE"));
    assert!(ctx_text.contains("src/a.rs:2:alpha (lit)"));
    assert!(ctx_text.contains("src/a.rs-3-line3"));
    assert!(!ctx_text.contains("src/b.rs"));

    let grep_files = tools
        .invoke_structured(
            "code-grep",
            r#"{"pattern":"alpha","output_mode":"files_only"}"#,
        )
        .await
        .unwrap();
    assert_eq!(grep_files.observation.stdout, "src/a.rs\nsrc/b.rs");

    let grep_count = tools
        .invoke_structured("code-grep", r#"{"pattern":"alpha","output_mode":"count"}"#)
        .await
        .unwrap();
    assert_eq!(grep_count.observation.stdout, "src/a.rs:1\nsrc/b.rs:1");

    let listed = tools
        .invoke_structured("code-list_dir", r#"{"path":"src","depth":2}"#)
        .await
        .unwrap();
    assert!(listed.observation.stdout.contains("f nested/c.ts"));

    let globbed = tools
        .invoke_structured(
            "code-glob",
            r#"{"patterns":["**/*.rs","**/*.ts"],"exclude":"**/b.rs"}"#,
        )
        .await
        .unwrap();
    assert_eq!(globbed.observation.stdout, "src/a.rs\nsrc/nested/c.ts");
}
