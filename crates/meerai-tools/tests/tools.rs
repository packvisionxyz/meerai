use std::path::{Path, PathBuf};

use meerai_core::{
    EffectClass, FileChangeKind, ObservationStatus, ToolError, ToolOutput, ToolRun, Toolset,
};
use meerai_tools::CodeTools;
use serde_json::{Value, json};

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

    fn write(&self, relative: &str, content: &str) {
        let path = self.root().join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, content).unwrap();
    }

    fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.root().join(relative)).unwrap()
    }
}

async fn call(tools: &CodeTools, tool: &str, args: Value) -> ToolRun {
    tools
        .invoke_structured(&format!("code-{tool}"), &args.to_string())
        .await
        .unwrap()
}

fn failure_text(run: &ToolRun) -> String {
    match &run.output {
        ToolOutput::Fail(text) => text.clone(),
        other => panic!("expected failure output, got {other:?}"),
    }
}

fn text(run: &ToolRun) -> String {
    match &run.output {
        ToolOutput::Text(text) => text.clone(),
        other => panic!("expected text output, got {other:?}"),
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
