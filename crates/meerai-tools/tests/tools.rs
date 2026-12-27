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

    assert_eq!(definitions.len(), 7);
    assert_eq!(tools.name(), "code");

    let names: Vec<&str> = definitions.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "code-read_file",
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

    assert_eq!(definitions[0].parameters["required"], json!(["path"]));
    assert!(definitions[0].parameters["properties"]["offset"].is_object());
    assert!(definitions[0].parameters["properties"]["limit"].is_object());
    assert_eq!(definitions[6].parameters["required"], json!(["command"]));
    assert!(definitions[6].parameters["properties"]["timeout_ms"].is_object());

    assert!(!tools.contain("read_file"));
    assert!(!tools.contain("code-remove_file"));

    assert_eq!(tools.effect_of("code-read_file"), EffectClass::Read);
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
    use meerai_tools::{NetworkPolicy, SharedNetworkPolicyResolver, WebTools};

    let denied = WebTools::new()
        .with_network_policy_resolver(SharedNetworkPolicyResolver::new(|| NetworkPolicy::Deny));
    let deny_run = denied
        .invoke_structured("web-fetch", r#"{"url":"https://fonts.google.com"}"#)
        .await
        .unwrap();
    assert_eq!(deny_run.observation.status, ObservationStatus::Error);
    assert!(deny_run.observation.hint.as_deref().is_some_and(|h| {
        h.contains("studio_request_permission") && h.contains("hub-request_permission")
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
