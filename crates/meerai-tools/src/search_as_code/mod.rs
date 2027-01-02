use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    ToolRun, Toolset, async_trait,
};

use crate::code::paths::PathIssue;
use crate::code::{CodeTools, alias_field, definition_for, failure_run, parse_args};
use crate::exec::{complete, ensure_workspace_root, require_sandbox_refusal};
use crate::world::{ExecutionWorld, HostWorld, SandboxPolicy, WorldCommand, WorldExecOutcome};

const TOOLSET_NAME: &str = "sac";
const RUN_SCRIPT_TOOL: &str = "sac-run_script";
const DEFAULT_TIMEOUT_MS: u64 = 15_000;
const MAX_TIMEOUT_MS: u64 = 60_000;
const MAX_OUTPUT_BYTES: usize = 64 * 1024;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum ScriptLanguage {
    Python,
    Javascript,
}

pub type ScriptRuntime = ScriptLanguage;

impl ScriptLanguage {
    pub fn as_str(self) -> &'static str {
        match self {
            ScriptLanguage::Python => "python",
            ScriptLanguage::Javascript => "javascript",
        }
    }

    pub fn runtime(self) -> ScriptRuntime {
        self
    }

    pub fn language(self) -> ScriptLanguage {
        self
    }

    pub fn program(self) -> &'static str {
        match self {
            ScriptLanguage::Python => "python3",
            ScriptLanguage::Javascript => "node",
        }
    }

    pub fn detect() -> Option<Self> {
        static DETECTED: OnceLock<Option<ScriptLanguage>> = OnceLock::new();
        *DETECTED.get_or_init(|| {
            let probe = |program: &str| {
                std::process::Command::new(program)
                    .arg("--version")
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .is_ok_and(|status| status.success())
            };
            if probe("python3") {
                Some(ScriptLanguage::Python)
            } else if probe("node") {
                Some(ScriptLanguage::Javascript)
            } else {
                None
            }
        })
    }

    pub async fn detect_async() -> Option<Self> {
        tokio::task::spawn_blocking(Self::detect)
            .await
            .ok()
            .flatten()
    }
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct RunScriptArgs {
    #[schemars(
        description = "Script runtime language: `python` (`python3 -I -c`) or `javascript` (`node -e`)."
    )]
    #[serde(default, alias = "lang")]
    language: Option<ScriptLanguage>,
    #[schemars(description = "Inline script source. Provide exactly one of `script` or `path`.")]
    #[serde(alias = "code", default)]
    script: Option<String>,
    #[schemars(
        description = "Path to an existing script file, relative to the workspace root or absolute. Provide exactly one of `script` or `path`."
    )]
    #[serde(alias = "file", alias = "script_path", default)]
    path: Option<String>,
    #[schemars(
        range(min = 1, max = 60000),
        description = "Timeout in milliseconds (default 15000, max 60000)."
    )]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_u64_value")]
    timeout_ms: Option<u64>,
}

enum ScriptSource {
    Inline(String),
    File(PathBuf),
}

fn node_permission_flag() -> Option<&'static str> {
    static FLAG: OnceLock<Option<&'static str>> = OnceLock::new();
    *FLAG.get_or_init(|| {
        let probe_dir = std::env::temp_dir();
        let allow_arg = format!("--allow-fs-read={}", probe_dir.display());
        for flag in ["--permission", "--experimental-permission"] {
            let ok = std::process::Command::new("node")
                .args([flag, &allow_arg, "-e", "process.exit(0)"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success());
            if ok {
                return Some(flag);
            }
        }
        None
    })
}

#[derive(Clone, Debug)]
pub struct SearchAsCodeToolset {
    workspace_root: PathBuf,
    sensitive_env_vars: Vec<String>,
    execution_world: Arc<dyn ExecutionWorld>,
    runtime: Option<ScriptRuntime>,
    require_sandbox: bool,
    strict_env: bool,
    network_policy: meerai_core::network::NetworkPolicy,
    network_policy_resolver: Option<crate::world::SharedNetworkPolicyResolver>,
    env_resolver: Option<crate::world::SharedEnvResolver>,
}

impl SearchAsCodeToolset {
    pub fn new(workspace_root: impl Into<PathBuf>) -> Self {
        Self {
            workspace_root: workspace_root.into(),
            sensitive_env_vars: Vec::new(),
            execution_world: Arc::new(HostWorld::with_warning(
                "no ExecutionWorld injected; using host execution with path guards only",
            )),
            runtime: None,
            require_sandbox: false,
            strict_env: false,
            network_policy: meerai_core::network::NetworkPolicy::Deny,
            network_policy_resolver: None,
            env_resolver: None,
        }
    }

    pub fn with_runtime(mut self, runtime: ScriptRuntime) -> Self {
        self.runtime = Some(runtime);
        self
    }

    pub fn runtime(&self) -> Option<ScriptRuntime> {
        self.runtime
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

    pub fn with_env_resolver(mut self, resolver: crate::world::SharedEnvResolver) -> Self {
        self.env_resolver = Some(resolver);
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

    pub fn with_execution_world(mut self, world: Arc<dyn ExecutionWorld>) -> Self {
        self.execution_world = world;
        self
    }

    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }

    pub fn execution_world(&self) -> &Arc<dyn ExecutionWorld> {
        &self.execution_world
    }

    async fn run_script(&self, args: RunScriptArgs) -> ToolRun {
        if self.require_sandbox
            && let Some(refusal) =
                require_sandbox_refusal("sac-run_script", self.execution_world.as_ref())
        {
            return refusal;
        }

        let cwd = CodeTools::new(&self.workspace_root)
            .canonical_workspace_root()
            .await;
        if let Some(failure) = ensure_workspace_root(&cwd).await {
            return failure;
        }

        let timeout_ms = args
            .timeout_ms
            .unwrap_or(DEFAULT_TIMEOUT_MS)
            .clamp(1, MAX_TIMEOUT_MS);

        let language = match (args.language, self.runtime) {
            (Some(lang), Some(runtime)) if lang != runtime.language() => {
                return failure_run(format!(
                    "{} is not available at startup; use language=\"{}\" instead",
                    lang.program(),
                    runtime.as_str()
                ));
            }
            (Some(lang), _) => lang,
            (None, Some(runtime)) => runtime.language(),
            (None, None) => {
                return failure_run(
                    "missing required field `language` (`python` or `javascript`)".to_string(),
                );
            }
        };

        let source = match (args.script, args.path) {
            (Some(script), None) if !script.trim().is_empty() => ScriptSource::Inline(script),
            (None, Some(path)) if !path.trim().is_empty() => {
                let trimmed = path.trim();
                let candidate = match CodeTools::new(&self.workspace_root)
                    .resolve_for_read(trimmed)
                    .await
                {
                    Ok(resolved) => resolved,
                    Err(PathIssue::Missing(_)) => {
                        return failure_run(format!("script file not found: {trimmed}"));
                    }
                    Err(issue) => return issue.into_run(),
                };
                match tokio::fs::metadata(&candidate).await {
                    Ok(meta) if meta.is_file() => ScriptSource::File(candidate),
                    _ => {
                        return failure_run(format!(
                            "script file not found: {}",
                            candidate.display()
                        ));
                    }
                }
            }
            (Some(_), Some(_)) => {
                return failure_run("provide exactly one of `script` or `path`".to_string());
            }
            _ => return failure_run("provide `script` or `path`".to_string()),
        };

        let (program, argv): (&str, Vec<String>) = match (language, &source) {
            (ScriptLanguage::Python, ScriptSource::Inline(script)) => (
                "python3",
                vec![
                    "-I".to_string(),
                    "-B".to_string(),
                    "-c".to_string(),
                    script.clone(),
                ],
            ),
            (ScriptLanguage::Python, ScriptSource::File(path)) => (
                "python3",
                vec![
                    "-I".to_string(),
                    "-B".to_string(),
                    path.to_string_lossy().into_owned(),
                ],
            ),
            (ScriptLanguage::Javascript, ScriptSource::Inline(script)) => {
                let mut argv = Vec::new();
                if let Some(flag) = node_permission_flag() {
                    argv.push(flag.to_string());
                    argv.push(format!("--allow-fs-read={}", cwd.display()));
                }
                argv.push("-e".to_string());
                argv.push(script.clone());
                ("node", argv)
            }
            (ScriptLanguage::Javascript, ScriptSource::File(path)) => {
                let mut argv = Vec::new();
                if let Some(flag) = node_permission_flag() {
                    argv.push(flag.to_string());
                    argv.push(format!("--allow-fs-read={}", cwd.display()));
                }
                argv.push(path.to_string_lossy().into_owned());
                ("node", argv)
            }
        };

        let command = WorldCommand {
            program: program.to_string(),
            args: argv,
            cwd: cwd.clone(),
            removed_env_vars: self.sensitive_env_vars.clone(),
            env_allowlist: self.strict_env().then(crate::world::strict_env_allowlist),
            injected_env: self
                .env_resolver
                .as_ref()
                .map(crate::world::SharedEnvResolver::resolve)
                .unwrap_or_default(),
        };
        let effective_network = self
            .network_policy_resolver
            .as_ref()
            .map(crate::world::SharedNetworkPolicyResolver::resolve)
            .unwrap_or_else(|| self.network_policy.clone());
        let policy = SandboxPolicy::ReadOnly {
            workspace_root: cwd.clone(),
            network: effective_network.clone(),
        };

        match self
            .execution_world
            .spawn_command(&command, &policy, Duration::from_millis(timeout_ms))
            .await
        {
            Ok(WorldExecOutcome::TimedOut) => {
                let mut run = failure_run(format!(
                    "script timed out after {timeout_ms} ms and was killed"
                ));
                run.observation.hint =
                    Some("Narrow the script scope, or raise timeout_ms (up to 60000).".to_string());
                run
            }
            Ok(WorldExecOutcome::Output {
                output,
                blocked_network_hosts,
            }) => {
                let run = complete(output, MAX_OUTPUT_BYTES, "script");
                crate::code::shell::apply_network_hints(
                    run,
                    &effective_network,
                    &blocked_network_hosts,
                    crate::code::shell::SandboxExecution::from_flags(
                        self.execution_world.is_sandboxed(),
                        false,
                    ),
                )
            }
            Err(error) => failure_run(format!("cannot start {program}: {error}")),
        }
    }
}

#[async_trait]
impl Toolset for SearchAsCodeToolset {
    fn name(&self) -> String {
        TOOLSET_NAME.to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        static PY_DEF: OnceLock<ToolDefinition> = OnceLock::new();
        static JS_DEF: OnceLock<ToolDefinition> = OnceLock::new();
        static ANY_DEF: OnceLock<ToolDefinition> = OnceLock::new();
        let def = match self.runtime {
            Some(ScriptRuntime::Python) => PY_DEF.get_or_init(|| {
                let mut d = definition_for::<RunScriptArgs>(
                    RUN_SCRIPT_TOOL,
                    "Run a short Python analysis script inline or from a file, with secrets scrubbed.",
                );
                if let Some(lang) = d.parameters.pointer_mut("/properties/language") {
                    *lang = serde_json::json!({
                        "type": "string",
                        "enum": ["python"],
                        "default": "python",
                        "description": "Script runtime language (`python`)."
                    });
                }
                d
            }),
            Some(ScriptRuntime::Javascript) => JS_DEF.get_or_init(|| {
                let mut d = definition_for::<RunScriptArgs>(
                    RUN_SCRIPT_TOOL,
                    "Run a short JavaScript analysis script inline or from a file, with secrets scrubbed.",
                );
                if let Some(lang) = d.parameters.pointer_mut("/properties/language") {
                    *lang = serde_json::json!({
                        "type": "string",
                        "enum": ["javascript"],
                        "default": "javascript",
                        "description": "Script runtime language (`javascript`)."
                    });
                }
                d
            }),
            None => ANY_DEF.get_or_init(|| {
                let mut d = definition_for::<RunScriptArgs>(
                    RUN_SCRIPT_TOOL,
                    "Run a short Python or JavaScript analysis script inline or from a file, with secrets scrubbed.",
                );
                if let Some(obj) = d.parameters.as_object_mut() {
                    obj.insert("required".to_string(), serde_json::json!(["language"]));
                }
                d
            }),
        };
        vec![def.clone()]
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == RUN_SCRIPT_TOOL
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Execute
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        (fn_name == RUN_SCRIPT_TOOL).then_some(ToolPermissionSpec {
            action: PermissionAction::Shell,
            resource_arg: Some("path"),
        })
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        if fn_name != RUN_SCRIPT_TOOL {
            return None;
        }
        if let Ok(parsed) = parse_args::<RunScriptArgs>(args) {
            if let Some(path) = parsed.path.filter(|p| !p.trim().is_empty()) {
                return Some(path);
            }
            let lang = parsed
                .language
                .or(self.runtime)
                .map(ScriptLanguage::as_str)
                .unwrap_or("script");
            if let Some(script) = parsed.script.filter(|s| !s.trim().is_empty()) {
                let preview: String = script
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(80)
                    .collect();
                return Some(format!("{lang}: {preview}"));
            }
            return Some(lang.to_string());
        }
        alias_field(args, &["path", "file", "script_path"])
            .or_else(|| alias_field(args, &["script", "code"]))
    }

    fn should_spill_output(&self, _fn_name: &str) -> bool {
        true
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        Ok(self.invoke_structured(fn_name, args).await?.output)
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        if fn_name != RUN_SCRIPT_TOOL {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        Ok(self.run_script(parse_args(args)?).await)
    }
}
