mod client;
mod uri;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use lsp_types::{
    Diagnostic, DiagnosticSeverity, DocumentDiagnosticParams, DocumentDiagnosticReport,
    DocumentDiagnosticReportResult, GotoDefinitionParams, GotoDefinitionResponse, Location,
    PartialResultParams, Position, ReferenceContext, ReferenceParams, TextDocumentPositionParams,
    WorkDoneProgressParams,
};
use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    ToolRun, Toolset, async_trait,
};
use tokio::sync::Mutex as AsyncMutex;

use crate::code::paths::display_path;
use crate::code::{CodeTools, alias_field, definition_for, failure_run, parse_args, success_run};
use client::LspClient;
use uri::{path_to_uri, uri_to_path};

const TOOLSET_NAME: &str = "lsp";
const TOOL_GO_TO_DEFINITION: &str = "lsp-go_to_definition";
const TOOL_FIND_REFERENCES: &str = "lsp-find_references";
const TOOL_GET_DIAGNOSTICS: &str = "lsp-get_diagnostics";

#[derive(Clone, Copy, Debug)]
struct BuiltinLspSpec {
    language_id: &'static str,
    group: &'static str,
    command: &'static str,
    args: &'static [&'static str],
}

impl BuiltinLspSpec {
    const fn for_ext(ext: &str) -> Option<Self> {
        match ext.as_bytes() {
            b"rs" => Some(Self {
                language_id: "rust",
                group: "rust",
                command: "rust-analyzer",
                args: &[],
            }),
            b"ts" | b"mts" | b"cts" => Some(Self {
                language_id: "typescript",
                group: "typescript",
                command: "typescript-language-server",
                args: &["--stdio"],
            }),
            b"tsx" => Some(Self {
                language_id: "typescriptreact",
                group: "typescript",
                command: "typescript-language-server",
                args: &["--stdio"],
            }),
            b"js" | b"mjs" | b"cjs" => Some(Self {
                language_id: "javascript",
                group: "typescript",
                command: "typescript-language-server",
                args: &["--stdio"],
            }),
            b"jsx" => Some(Self {
                language_id: "javascriptreact",
                group: "typescript",
                command: "typescript-language-server",
                args: &["--stdio"],
            }),
            b"go" => Some(Self {
                language_id: "go",
                group: "go",
                command: "gopls",
                args: &[],
            }),
            b"dart" => Some(Self {
                language_id: "dart",
                group: "dart",
                command: "dart",
                args: &["language-server", "--protocol=lsp"],
            }),
            b"py" | b"pyi" => Some(Self {
                language_id: "python",
                group: "python",
                command: "pyright-langserver",
                args: &["--stdio"],
            }),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
struct ServerSpec {
    command: String,
    args: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ClientKey {
    workspace: PathBuf,
    server_key: String,
}

#[derive(Clone, Debug)]
pub struct LspToolset {
    workspace_root: PathBuf,
    readable_roots: Vec<PathBuf>,
    dynamic_roots: meerai_core::SharedPathRoots,
    overrides: HashMap<String, ServerSpec>,
    clients: Arc<AsyncMutex<HashMap<ClientKey, Arc<LspClient>>>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct GoToDefinitionArgs {
    #[schemars(
        description = "Path to the source file (workspace-relative or absolute inside workspace)."
    )]
    #[serde(alias = "file", alias = "file_path")]
    path: String,
    #[schemars(description = "1-based line number.")]
    #[serde(alias = "line_number")]
    #[serde(deserialize_with = "meerai_core::lenient::u32_value")]
    line: u32,
    #[schemars(description = "1-based character (column) offset.")]
    #[serde(alias = "column")]
    #[serde(deserialize_with = "meerai_core::lenient::u32_value")]
    character: u32,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct FindReferencesArgs {
    #[schemars(
        description = "Path to the source file (workspace-relative or absolute inside workspace)."
    )]
    #[serde(alias = "file", alias = "file_path")]
    path: String,
    #[schemars(description = "1-based line number.")]
    #[serde(alias = "line_number")]
    #[serde(deserialize_with = "meerai_core::lenient::u32_value")]
    line: u32,
    #[schemars(description = "1-based character (column) offset.")]
    #[serde(alias = "column")]
    #[serde(deserialize_with = "meerai_core::lenient::u32_value")]
    character: u32,
    #[schemars(description = "Include the declaration itself in references (defaults to true).")]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_bool_value")]
    include_declaration: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct GetDiagnosticsArgs {
    #[schemars(
        description = "Path to the source file (workspace-relative or absolute inside workspace)."
    )]
    #[serde(alias = "file", alias = "file_path")]
    path: String,
}

impl LspToolset {
    pub fn new(workspace_root: impl Into<PathBuf>) -> Self {
        Self {
            workspace_root: workspace_root.into(),
            readable_roots: Vec::new(),
            dynamic_roots: meerai_core::SharedPathRoots::new(),
            overrides: HashMap::new(),
            clients: Arc::new(AsyncMutex::new(HashMap::new())),
        }
    }

    pub fn with_readable_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.readable_roots = roots;
        self
    }

    pub fn with_server_override(
        mut self,
        ext_or_lang: impl Into<String>,
        command: impl Into<String>,
        args: Vec<String>,
    ) -> Self {
        let key = ext_or_lang
            .into()
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase();
        if !key.is_empty() {
            self.overrides.insert(
                key,
                ServerSpec {
                    command: command.into(),
                    args,
                },
            );
        }
        self
    }

    fn resolve_server(&self, path: &Path) -> Result<(String, String, ServerSpec), String> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();

        let Some(builtin) = BuiltinLspSpec::for_ext(&ext) else {
            if let Some(spec) = self.overrides.get(&ext)
                && !ext.is_empty()
            {
                return Ok((ext.clone(), ext, spec.clone()));
            }
            return Err(format!(
                "no language server configured for file: {}",
                path.display()
            ));
        };

        if let Some(spec) = self.overrides.get(&ext) {
            return Ok((builtin.language_id.to_string(), ext, spec.clone()));
        }
        if let Some(spec) = self.overrides.get(builtin.language_id) {
            return Ok((
                builtin.language_id.to_string(),
                builtin.language_id.to_string(),
                spec.clone(),
            ));
        }
        if let Some(spec) = self.overrides.get(builtin.group) {
            return Ok((
                builtin.language_id.to_string(),
                builtin.group.to_string(),
                spec.clone(),
            ));
        }

        Ok((
            builtin.language_id.to_string(),
            builtin.group.to_string(),
            ServerSpec {
                command: builtin.command.to_string(),
                args: builtin.args.iter().map(|s| (*s).to_string()).collect(),
            },
        ))
    }

    async fn client_for(
        &self,
        workspace: &Path,
        server_key: &str,
        spec: &ServerSpec,
    ) -> Result<Arc<LspClient>, String> {
        let key = ClientKey {
            workspace: workspace.to_path_buf(),
            server_key: server_key.to_string(),
        };

        let mut guard = self.clients.lock().await;
        if let Some(existing) = guard.get(&key)
            && existing.is_alive()
        {
            return Ok(Arc::clone(existing));
        }
        guard.remove(&key);

        let spawned = LspClient::spawn_and_initialize(&spec.command, &spec.args, workspace).await;
        let client = spawned?;
        guard.insert(key, Arc::clone(&client));
        Ok(client)
    }

    async fn prepare_document(
        &self,
        raw_path: &str,
    ) -> Result<(PathBuf, PathBuf, lsp_types::Uri, Arc<LspClient>, bool), Box<ToolRun>> {
        let roots = self
            .dynamic_roots
            .effective_read_or_write(&self.readable_roots);
        let guard = CodeTools::new(&self.workspace_root).with_readable_roots(roots);
        let resolved = guard
            .resolve_for_read(raw_path)
            .await
            .map_err(|issue| Box::new(issue.into_run()))?;

        let workspace = guard.canonical_workspace_root().await;
        let (language_id, server_key, spec) = match self.resolve_server(&resolved) {
            Ok(info) => info,
            Err(err) => return Err(Box::new(failure_run(err))),
        };

        let content = match tokio::fs::read_to_string(&resolved).await {
            Ok(text) => text,
            Err(err) => {
                return Err(Box::new(failure_run(format!(
                    "failed to read {}: {err}",
                    resolved.display()
                ))));
            }
        };

        let doc_uri = match path_to_uri(&resolved) {
            Ok(u) => u,
            Err(err) => return Err(Box::new(failure_run(err))),
        };

        let client = match self.client_for(&workspace, &server_key, &spec).await {
            Ok(client) => client,
            Err(err) => return Err(Box::new(failure_run(err))),
        };

        let changed = match client.sync_document(&doc_uri, &language_id, &content).await {
            Ok(changed) => changed,
            Err(err) => return Err(Box::new(failure_run(err))),
        };

        Ok((workspace, resolved, doc_uri, client, changed))
    }

    async fn go_to_definition(&self, args: GoToDefinitionArgs) -> ToolRun {
        let Some(position) = to_lsp_position(args.line, args.character) else {
            return failure_run("line and character are 1-based and must be >= 1".to_string());
        };

        let (workspace, _, doc_uri, client, _) = match self.prepare_document(&args.path).await {
            Ok(ok) => ok,
            Err(run) => return *run,
        };

        let params = GotoDefinitionParams {
            text_document_position_params: TextDocumentPositionParams {
                text_document: LspClient::text_document_identifier(&doc_uri),
                position,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        };

        let response: Option<GotoDefinitionResponse> =
            match client.request("textDocument/definition", params).await {
                Ok(resp) => resp,
                Err(err) => return failure_run(err),
            };

        let locations: Vec<Location> = match response {
            None => Vec::new(),
            Some(GotoDefinitionResponse::Scalar(loc)) => vec![loc],
            Some(GotoDefinitionResponse::Array(locs)) => locs,
            Some(GotoDefinitionResponse::Link(links)) => links
                .into_iter()
                .map(|link| Location {
                    uri: link.target_uri,
                    range: link.target_selection_range,
                })
                .collect(),
        };

        if locations.is_empty() {
            return success_run("No definition found.".to_string());
        }

        let lines: Vec<String> = locations
            .iter()
            .map(|loc| format_location(&workspace, loc))
            .collect();
        success_run(lines.join("\n"))
    }

    async fn find_references(&self, args: FindReferencesArgs) -> ToolRun {
        let Some(position) = to_lsp_position(args.line, args.character) else {
            return failure_run("line and character are 1-based and must be >= 1".to_string());
        };

        let (workspace, _, doc_uri, client, _) = match self.prepare_document(&args.path).await {
            Ok(ok) => ok,
            Err(run) => return *run,
        };

        let params = ReferenceParams {
            text_document_position: TextDocumentPositionParams {
                text_document: LspClient::text_document_identifier(&doc_uri),
                position,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: ReferenceContext {
                include_declaration: args.include_declaration.unwrap_or(true),
            },
        };

        let response: Option<Vec<Location>> =
            match client.request("textDocument/references", params).await {
                Ok(resp) => resp,
                Err(err) => return failure_run(err),
            };

        let locations = response.unwrap_or_default();
        if locations.is_empty() {
            return success_run("No references found.".to_string());
        }

        let lines: Vec<String> = locations
            .iter()
            .map(|loc| format_location(&workspace, loc))
            .collect();
        success_run(lines.join("\n"))
    }

    async fn get_diagnostics(&self, args: GetDiagnosticsArgs) -> ToolRun {
        let (workspace, resolved, doc_uri, client, changed) =
            match self.prepare_document(&args.path).await {
                Ok(ok) => ok,
                Err(run) => return *run,
            };

        let mut diagnostics = client
            .published_diagnostics(&doc_uri, changed)
            .await
            .unwrap_or_default();

        if diagnostics.is_empty() && client.supports_pull_diagnostics() {
            let params = DocumentDiagnosticParams {
                text_document: LspClient::text_document_identifier(&doc_uri),
                identifier: None,
                previous_result_id: None,
                work_done_progress_params: WorkDoneProgressParams::default(),
                partial_result_params: PartialResultParams::default(),
            };
            if let Ok(DocumentDiagnosticReportResult::Report(DocumentDiagnosticReport::Full(
                report,
            ))) = client.request("textDocument/diagnostic", params).await
            {
                diagnostics = report.full_document_diagnostic_report.items;
            }
        }

        let shown_path = display_path(&workspace, &resolved);
        if diagnostics.is_empty() {
            return success_run(format!("No diagnostics for {shown_path}."));
        }

        let lines: Vec<String> = diagnostics
            .iter()
            .map(|diag| format_diagnostic(&shown_path, diag))
            .collect();
        success_run(lines.join("\n"))
    }
}

fn to_lsp_position(line: u32, character: u32) -> Option<Position> {
    if line == 0 || character == 0 {
        return None;
    }
    Some(Position {
        line: line - 1,
        character: character - 1,
    })
}

fn format_location(workspace: &Path, loc: &Location) -> String {
    let path_str = match uri_to_path(&loc.uri) {
        Some(path) => display_path(workspace, &path),
        None => loc.uri.as_str().to_string(),
    };
    let line = loc.range.start.line + 1;
    let col = loc.range.start.character + 1;
    format!("{path_str}:{line}:{col}")
}

fn format_diagnostic(path: &str, diag: &Diagnostic) -> String {
    let severity = match diag.severity {
        Some(DiagnosticSeverity::ERROR) => "error",
        Some(DiagnosticSeverity::WARNING) => "warning",
        Some(DiagnosticSeverity::INFORMATION) => "info",
        Some(DiagnosticSeverity::HINT) => "hint",
        _ => "diagnostic",
    };
    let line = diag.range.start.line + 1;
    let col = diag.range.start.character + 1;
    let source = diag
        .source
        .as_deref()
        .map(|s| format!(" [{s}]"))
        .unwrap_or_default();
    format!("{path}:{line}:{col}: {severity}{source}: {}", diag.message)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LspTool {
    GoToDefinition,
    FindReferences,
    GetDiagnostics,
}

impl LspTool {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            TOOL_GO_TO_DEFINITION => Some(Self::GoToDefinition),
            TOOL_FIND_REFERENCES => Some(Self::FindReferences),
            TOOL_GET_DIAGNOSTICS => Some(Self::GetDiagnostics),
            _ => None,
        }
    }
}

#[async_trait]
impl Toolset for LspToolset {
    fn name(&self) -> String {
        TOOLSET_NAME.to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        static DEFINITIONS: OnceLock<Vec<ToolDefinition>> = OnceLock::new();
        DEFINITIONS
            .get_or_init(|| {
                vec![
                    definition_for::<GoToDefinitionArgs>(
                        TOOL_GO_TO_DEFINITION,
                        "Resolve the definition location(s) of a symbol at a 1-based line and character.",
                    ),
                    definition_for::<FindReferencesArgs>(
                        TOOL_FIND_REFERENCES,
                        "Find all reference locations of a symbol at a 1-based line and character.",
                    ),
                    definition_for::<GetDiagnosticsArgs>(
                        TOOL_GET_DIAGNOSTICS,
                        "Get language server diagnostics (errors/warnings) for a file.",
                    ),
                ]
            })
            .clone()
    }

    fn contain(&self, fn_name: &str) -> bool {
        LspTool::from_name(fn_name).is_some()
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Read
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        self.contain(fn_name).then_some(ToolPermissionSpec {
            action: PermissionAction::Read,
            resource_arg: Some("path"),
        })
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        match LspTool::from_name(fn_name)? {
            LspTool::GoToDefinition => parse_args::<GoToDefinitionArgs>(args)
                .ok()
                .map(|a| a.path)
                .or_else(|| alias_field(args, &["path", "file", "file_path"])),
            LspTool::FindReferences => parse_args::<FindReferencesArgs>(args)
                .ok()
                .map(|a| a.path)
                .or_else(|| alias_field(args, &["path", "file", "file_path"])),
            LspTool::GetDiagnostics => parse_args::<GetDiagnosticsArgs>(args)
                .ok()
                .map(|a| a.path)
                .or_else(|| alias_field(args, &["path", "file", "file_path"])),
        }
    }

    fn should_spill_output(&self, _fn_name: &str) -> bool {
        true
    }

    fn grant_read_path_root(&self, root: &Path) {
        self.dynamic_roots.add_extra_read(root);
    }

    fn grant_path_root(&self, root: &Path) {
        self.grant_read_path_root(root);
    }

    fn replace_extra_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.dynamic_roots.replace_extra(read_roots, write_roots);
    }

    fn replace_policy_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.dynamic_roots.replace_policy(read_roots, write_roots);
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        Ok(self.invoke_structured(fn_name, args).await?.output)
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        match LspTool::from_name(fn_name) {
            Some(LspTool::GoToDefinition) => Ok(self.go_to_definition(parse_args(args)?).await),
            Some(LspTool::FindReferences) => Ok(self.find_references(parse_args(args)?).await),
            Some(LspTool::GetDiagnostics) => Ok(self.get_diagnostics(parse_args(args)?).await),
            None => Err(ToolError::InvalidFunctionName(fn_name.to_string())),
        }
    }
}
