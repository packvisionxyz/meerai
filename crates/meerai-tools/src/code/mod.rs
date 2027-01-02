mod diff;
mod edit_file;
mod glob;
mod grep;
mod inspect_video;
mod list_dir;
pub(crate) mod paths;
mod read_file;
pub(crate) mod shell;
mod write_file;

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

pub(crate) use meerai_core::text::truncate_middle;
use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolObservation, ToolOutput,
    ToolPermissionSpec, ToolRun, Toolset, async_trait,
};

use crate::world::{ExecutionWorld, HostWorld};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CodeTool {
    ReadFile,
    InspectVideo,
    WriteFile,
    EditFile,
    ListDir,
    Grep,
    Glob,
    Shell,
}

impl CodeTool {
    pub const ALL: [Self; 8] = [
        Self::ReadFile,
        Self::InspectVideo,
        Self::WriteFile,
        Self::EditFile,
        Self::ListDir,
        Self::Grep,
        Self::Glob,
        Self::Shell,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadFile => "read_file",
            Self::InspectVideo => "inspect_video",
            Self::WriteFile => "write_file",
            Self::EditFile => "edit_file",
            Self::ListDir => "list_dir",
            Self::Grep => "grep",
            Self::Glob => "glob",
            Self::Shell => "shell",
        }
    }

    pub fn from_bare_name(name: &str) -> Option<Self> {
        match name {
            "read_file" => Some(Self::ReadFile),
            "inspect_video" => Some(Self::InspectVideo),
            "write_file" => Some(Self::WriteFile),
            "edit_file" => Some(Self::EditFile),
            "list_dir" => Some(Self::ListDir),
            "grep" => Some(Self::Grep),
            "glob" => Some(Self::Glob),
            "shell" => Some(Self::Shell),
            _ => None,
        }
    }

    pub const fn effect(self) -> EffectClass {
        match self {
            Self::ReadFile | Self::InspectVideo | Self::ListDir | Self::Grep | Self::Glob => {
                EffectClass::Read
            }
            Self::WriteFile | Self::EditFile => EffectClass::Write,
            Self::Shell => EffectClass::Execute,
        }
    }

    pub const fn permission_spec(self) -> ToolPermissionSpec {
        match self {
            Self::ReadFile | Self::InspectVideo | Self::ListDir | Self::Grep | Self::Glob => {
                ToolPermissionSpec {
                    action: PermissionAction::Read,
                    resource_arg: Some("path"),
                }
            }
            Self::WriteFile | Self::EditFile => ToolPermissionSpec {
                action: PermissionAction::Edit,
                resource_arg: Some("path"),
            },
            Self::Shell => ToolPermissionSpec {
                action: PermissionAction::Shell,
                resource_arg: Some("command"),
            },
        }
    }

    pub const fn should_spill_output(self) -> bool {
        !matches!(self, Self::ReadFile | Self::InspectVideo)
    }
}

pub const TOOL_NAMES: [&str; 8] = [
    CodeTool::ReadFile.as_str(),
    CodeTool::InspectVideo.as_str(),
    CodeTool::WriteFile.as_str(),
    CodeTool::EditFile.as_str(),
    CodeTool::ListDir.as_str(),
    CodeTool::Grep.as_str(),
    CodeTool::Glob.as_str(),
    CodeTool::Shell.as_str(),
];

const TOOLSET_NAME: &str = "code";
pub(crate) const MAX_OUTPUT_BYTES: usize = 64 * 1024;

pub(crate) fn cap_tool_output(text: String, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        text
    } else {
        truncate_middle(&text, max_bytes)
    }
}

#[derive(Clone, Debug)]
pub struct CodeTools {
    workspace_root: PathBuf,
    allowed_tools: Option<Vec<&'static str>>,
    readable_roots: Vec<PathBuf>,
    writable_roots: Vec<PathBuf>,
    dynamic_roots: meerai_core::SharedPathRoots,
    execution_world: Arc<dyn ExecutionWorld>,
    network_policy: meerai_core::network::NetworkPolicy,
    network_policy_resolver: Option<crate::world::SharedNetworkPolicyResolver>,
    env_resolver: Option<crate::world::SharedEnvResolver>,
    sensitive_env_vars: Vec<String>,
    allow_sensitive_files: bool,
    require_sandbox: bool,
    strict_env: bool,
}

impl CodeTools {
    pub fn new(workspace_root: impl Into<PathBuf>) -> Self {
        Self {
            workspace_root: workspace_root.into(),
            allowed_tools: None,
            readable_roots: Vec::new(),
            writable_roots: Vec::new(),
            dynamic_roots: meerai_core::SharedPathRoots::new(),
            execution_world: Arc::new(HostWorld::with_warning(
                "no ExecutionWorld injected; using host execution with path guards only",
            )),
            network_policy: meerai_core::network::NetworkPolicy::Deny,
            network_policy_resolver: None,
            env_resolver: None,
            sensitive_env_vars: Vec::new(),
            allow_sensitive_files: false,
            require_sandbox: false,
            strict_env: false,
        }
    }

    pub fn with_writable_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.writable_roots = roots;
        self
    }

    pub fn with_readable_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.readable_roots = roots;
        self
    }

    pub fn with_sensitive_env_vars(mut self, vars: Vec<String>) -> Self {
        self.sensitive_env_vars = vars
            .into_iter()
            .map(|v| v.trim().to_ascii_uppercase())
            .filter(|v| !v.is_empty())
            .collect();
        self
    }

    pub fn with_allowed_tools(mut self, allowed: impl IntoIterator<Item = &'static str>) -> Self {
        self.allowed_tools = Some(allowed.into_iter().collect());
        self
    }

    pub fn with_allow_sensitive_files(mut self, allow: bool) -> Self {
        self.allow_sensitive_files = allow;
        self
    }

    pub fn with_execution_world(mut self, world: Arc<dyn ExecutionWorld>) -> Self {
        self.execution_world = world;
        self
    }

    pub fn with_require_sandbox(mut self, require: bool) -> Self {
        self.require_sandbox = require;
        self
    }

    pub fn require_sandbox(&self) -> bool {
        self.require_sandbox
    }

    pub fn with_strict_env(mut self, strict: bool) -> Self {
        self.strict_env = strict;
        self
    }

    pub fn strict_env(&self) -> bool {
        self.strict_env
    }

    pub fn with_network_policy(mut self, policy: meerai_core::network::NetworkPolicy) -> Self {
        self.network_policy = policy;
        self
    }

    pub fn network_policy(&self) -> &meerai_core::network::NetworkPolicy {
        &self.network_policy
    }

    pub fn with_network_policy_resolver(
        mut self,
        resolver: crate::world::SharedNetworkPolicyResolver,
    ) -> Self {
        self.network_policy_resolver = Some(resolver);
        self
    }

    pub(crate) fn resolve_network_policy(&self) -> meerai_core::network::NetworkPolicy {
        self.network_policy_resolver
            .as_ref()
            .map(crate::world::SharedNetworkPolicyResolver::resolve)
            .unwrap_or_else(|| self.network_policy.clone())
    }

    pub fn with_env_resolver(mut self, resolver: crate::world::SharedEnvResolver) -> Self {
        self.env_resolver = Some(resolver);
        self
    }

    pub(crate) fn resolve_injected_env(&self) -> std::collections::BTreeMap<String, String> {
        self.env_resolver
            .as_ref()
            .map(crate::world::SharedEnvResolver::resolve)
            .unwrap_or_default()
    }

    fn is_allowed(&self, tool: &str) -> bool {
        self.allowed_tools
            .as_ref()
            .is_none_or(|allowed| allowed.contains(&tool))
    }

    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }

    pub fn writable_roots(&self) -> &[PathBuf] {
        &self.writable_roots
    }

    pub fn readable_roots(&self) -> &[PathBuf] {
        &self.readable_roots
    }

    pub fn effective_readable_roots(&self) -> Vec<PathBuf> {
        self.dynamic_roots.effective_read(&self.readable_roots)
    }

    pub fn effective_writable_roots(&self) -> Vec<PathBuf> {
        self.dynamic_roots.effective_write(&self.writable_roots)
    }

    pub fn set_extra_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.dynamic_roots.replace_extra(read_roots, write_roots);
    }

    pub fn set_policy_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.dynamic_roots.replace_policy(read_roots, write_roots);
    }

    pub fn extra_read_roots(&self) -> Vec<PathBuf> {
        self.dynamic_roots.extra_read_roots()
    }

    pub fn extra_write_roots(&self) -> Vec<PathBuf> {
        self.dynamic_roots.extra_write_roots()
    }

    pub fn extra_roots(&self) -> Vec<PathBuf> {
        self.extra_write_roots()
    }

    pub fn add_extra_read_root(&self, root: &std::path::Path) {
        self.dynamic_roots.add_extra_read(root);
    }

    pub fn add_extra_write_root(&self, root: &std::path::Path) {
        self.dynamic_roots.add_extra_write(root);
    }

    pub fn add_extra_root(&self, root: &std::path::Path) {
        self.add_extra_write_root(root);
    }

    pub fn allow_sensitive_files(&self) -> bool {
        self.allow_sensitive_files
    }

    pub fn execution_world(&self) -> &Arc<dyn ExecutionWorld> {
        &self.execution_world
    }

    pub(crate) fn sensitive_env_vars(&self) -> &[String] {
        &self.sensitive_env_vars
    }
}

fn runtime_name(tool: &str) -> String {
    format!("{TOOLSET_NAME}-{tool}")
}

fn bare_name(fn_name: &str) -> Option<&str> {
    fn_name.strip_prefix(TOOLSET_NAME)?.strip_prefix('-')
}

pub(crate) fn parse_args<T: serde::de::DeserializeOwned>(args: &str) -> Result<T, ToolError> {
    let value = match serde_json::from_str::<serde_json::Value>(args) {
        Ok(value) => value,
        Err(err) => meerai_core::lenient::parse_tool_arguments(args)
            .ok_or(ToolError::WrongArguments(err))?,
    };
    let value = meerai_core::lenient::normalize_tool_arguments(&value);
    serde_json::from_value(value).map_err(ToolError::WrongArguments)
}

pub(crate) fn alias_field(args: &str, keys: &[&str]) -> Option<String> {
    let value = serde_json::from_str::<serde_json::Value>(args)
        .ok()
        .or_else(|| meerai_core::lenient::parse_tool_arguments(args))?;
    let value = meerai_core::lenient::normalize_tool_arguments(&value);
    let obj = value.as_object()?;
    keys.iter()
        .find_map(|key| obj.get(*key).and_then(serde_json::Value::as_str))
        .map(str::to_string)
}

fn push_unique_path(out: &mut Vec<String>, raw: &str) {
    let trimmed = raw.trim();
    if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
        out.push(trimmed.to_string());
    }
}

fn fallback_paths(args: &str, list_keys: &[&str], item_keys: &[&str]) -> Vec<String> {
    let Some(value) = serde_json::from_str::<serde_json::Value>(args)
        .ok()
        .or_else(|| meerai_core::lenient::parse_tool_arguments(args))
    else {
        return Vec::new();
    };
    let value = meerai_core::lenient::normalize_tool_arguments(&value);
    let Some(obj) = value.as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(p) = item_keys
        .iter()
        .find_map(|key| obj.get(*key).and_then(serde_json::Value::as_str))
    {
        push_unique_path(&mut out, p);
    }
    for key in list_keys {
        if let Some(serde_json::Value::Array(items)) = obj.get(*key) {
            for item in items {
                if let Some(p) = item.as_str() {
                    push_unique_path(&mut out, p);
                } else if let Some(p) = item.as_object().and_then(|m| {
                    item_keys
                        .iter()
                        .find_map(|k| m.get(*k).and_then(|v| v.as_str()))
                }) {
                    push_unique_path(&mut out, p);
                }
            }
        }
    }
    out
}

pub(crate) fn definition_for<T: schemars::JsonSchema>(
    name: &str,
    description: &str,
) -> ToolDefinition {
    let settings = schemars::generate::SchemaSettings::draft07().with(|settings| {
        settings.meta_schema = None;
        settings.inline_subschemas = true;
    });
    let mut generator = schemars::generate::SchemaGenerator::new(settings);
    let schema = generator.root_schema_for::<T>();
    let parameters = serde_json::to_value(schema)
        .unwrap_or_else(|_| serde_json::json!({ "type": "object", "properties": {} }));

    ToolDefinition {
        r#type: "function".to_string(),
        name: name.to_string(),
        description: description.to_string(),
        parameters,
    }
}

fn run_from_observation(observation: ToolObservation) -> ToolRun {
    let output = ToolOutput::from(observation.clone());
    ToolRun {
        output,
        observation,
        file_changes: Vec::new(),
        images: Vec::new(),
    }
}

pub(crate) fn success_run(stdout: String) -> ToolRun {
    run_from_observation(ToolObservation::success(stdout))
}

pub(crate) fn failure_run(message: String) -> ToolRun {
    run_from_observation(ToolObservation::error(message))
}

pub(crate) fn refused_run(reason: String) -> ToolRun {
    run_from_observation(ToolObservation::refused(reason))
}

fn cached_definitions() -> &'static [(&'static str, ToolDefinition); 8] {
    static DEFINITIONS: OnceLock<[(&'static str, ToolDefinition); 8]> = OnceLock::new();
    DEFINITIONS.get_or_init(|| {
        [
            (
                "read_file",
                read_file::definition(&runtime_name("read_file")),
            ),
            (
                "inspect_video",
                inspect_video::definition(&runtime_name("inspect_video")),
            ),
            (
                "write_file",
                write_file::definition(&runtime_name("write_file")),
            ),
            (
                "edit_file",
                edit_file::definition(&runtime_name("edit_file")),
            ),
            ("list_dir", list_dir::definition(&runtime_name("list_dir"))),
            ("grep", grep::definition(&runtime_name("grep"))),
            ("glob", glob::definition(&runtime_name("glob"))),
            ("shell", shell::definition(&runtime_name("shell"))),
        ]
    })
}

#[async_trait]
impl Toolset for CodeTools {
    fn name(&self) -> String {
        TOOLSET_NAME.to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        cached_definitions()
            .iter()
            .filter(|(name, _)| self.is_allowed(name))
            .map(|(_, def)| def.clone())
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        bare_name(fn_name).is_some_and(|tool| TOOL_NAMES.contains(&tool) && self.is_allowed(tool))
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        bare_name(fn_name)
            .and_then(CodeTool::from_bare_name)
            .map_or(EffectClass::Read, CodeTool::effect)
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        bare_name(fn_name)
            .and_then(CodeTool::from_bare_name)
            .map(CodeTool::permission_spec)
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        self.permission_resources(fn_name, args).into_iter().next()
    }

    fn permission_resources(&self, fn_name: &str, args: &str) -> Vec<String> {
        let Some(tool) = bare_name(fn_name) else {
            return Vec::new();
        };
        if !self.is_allowed(tool) {
            return Vec::new();
        }
        const PATH_KEYS: &[&str] = &["path", "file", "file_path", "filename"];
        match tool {
            "read_file" => {
                if let Ok(parsed) = read_file::parse_read_args(args) {
                    let mut out = Vec::new();
                    if let Some(p) = parsed.path {
                        push_unique_path(&mut out, &p);
                    }
                    if let Some(files) = parsed.files {
                        for entry in files {
                            push_unique_path(&mut out, &entry.path);
                        }
                    }
                    if !out.is_empty() {
                        return out;
                    }
                }
                fallback_paths(args, &["files", "paths"], PATH_KEYS)
            }
            "inspect_video" => parse_args::<inspect_video::InspectVideoArgs>(args)
                .ok()
                .map(|a| a.path)
                .or_else(|| alias_field(args, PATH_KEYS))
                .into_iter()
                .collect(),
            "write_file" => parse_args::<write_file::WriteFileArgs>(args)
                .ok()
                .map(|a| a.path)
                .or_else(|| alias_field(args, PATH_KEYS))
                .into_iter()
                .collect(),
            "edit_file" => {
                if let Ok(parsed) = parse_args::<edit_file::EditFileArgs>(args) {
                    let mut out = Vec::new();
                    if let Some(p) = parsed.path {
                        push_unique_path(&mut out, &p);
                    }
                    if let Some(edits) = parsed.edits {
                        for op in edits {
                            if let Some(p) = op.path {
                                push_unique_path(&mut out, &p);
                            }
                        }
                    }
                    if !out.is_empty() {
                        return out;
                    }
                }
                fallback_paths(args, &["edits"], PATH_KEYS)
            }
            "list_dir" => parse_args::<list_dir::ListDirArgs>(args)
                .ok()
                .map(|a| a.path.unwrap_or_else(|| ".".to_string()))
                .or_else(|| alias_field(args, &["path", "dir", "directory", "file_path"]))
                .into_iter()
                .collect(),
            "grep" => {
                if let Ok(parsed) = parse_args::<grep::GrepArgs>(args) {
                    let out = grep::collect_raw_paths(&parsed);
                    return if out.is_empty() {
                        vec![String::new()]
                    } else {
                        out
                    };
                }
                let out = fallback_paths(args, &["paths"], &["path", "file", "file_path"]);
                if out.is_empty() {
                    vec![String::new()]
                } else {
                    out
                }
            }
            "glob" => parse_args::<glob::GlobArgs>(args)
                .ok()
                .map(|a| a.path.unwrap_or_default())
                .or_else(|| alias_field(args, &["path", "dir", "file_path"]))
                .into_iter()
                .collect(),
            "shell" => parse_args::<shell::ShellArgs>(args)
                .ok()
                .map(|a| a.command)
                .or_else(|| alias_field(args, &["command", "cmd"]))
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    fn should_spill_output(&self, fn_name: &str) -> bool {
        bare_name(fn_name)
            .and_then(CodeTool::from_bare_name)
            .is_none_or(CodeTool::should_spill_output)
    }

    fn grant_path_root(&self, root: &std::path::Path) {
        self.add_extra_write_root(root);
    }

    fn grant_read_path_root(&self, root: &std::path::Path) {
        self.add_extra_read_root(root);
    }

    fn grant_write_path_root(&self, root: &std::path::Path) {
        self.add_extra_write_root(root);
    }

    fn replace_extra_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.set_extra_path_roots(read_roots, write_roots);
    }

    fn replace_policy_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        self.set_policy_path_roots(read_roots, write_roots);
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        Ok(self.invoke_structured(fn_name, args).await?.output)
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        self.invoke_code_tool(fn_name, args, false).await
    }

    async fn invoke_structured_unsandboxed(
        &self,
        fn_name: &str,
        args: &str,
    ) -> Result<ToolRun, ToolError> {
        self.invoke_code_tool(fn_name, args, true).await
    }
}

impl CodeTools {
    async fn invoke_code_tool(
        &self,
        fn_name: &str,
        args: &str,
        unsandboxed: bool,
    ) -> Result<ToolRun, ToolError> {
        let Some(tool_name) = bare_name(fn_name) else {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        };
        if !self.is_allowed(tool_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        let Some(tool) = CodeTool::from_bare_name(tool_name) else {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        };

        match tool {
            CodeTool::ReadFile => Ok(self.read_file(read_file::parse_read_args(args)?).await),
            CodeTool::InspectVideo => Ok(self.inspect_video(parse_args(args)?).await),
            CodeTool::WriteFile => Ok(self.write_file(parse_args(args)?).await),
            CodeTool::EditFile => Ok(self.edit_file(parse_args(args)?).await),
            CodeTool::ListDir => Ok(self.list_dir(parse_args(args)?).await),
            CodeTool::Grep => Ok(self.grep(parse_args(args)?).await),
            CodeTool::Glob => Ok(self.glob(parse_args(args)?).await),
            CodeTool::Shell => Ok(self.shell(parse_args(args)?, unsandboxed).await),
        }
    }
}
