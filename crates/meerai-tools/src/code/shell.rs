use std::time::Duration;

use meerai_core::{ObservationStatus, ToolDefinition, ToolOutput, ToolRun};

use crate::code::paths::canonicalize_or_keep;
use crate::code::{CodeTools, failure_run, refused_run};
use crate::exec::{complete, ensure_workspace_root, require_sandbox_refusal};
use crate::world::{SandboxPolicy, WorldCommand, WorldExecOutcome};

const DEFAULT_TIMEOUT_MS: u64 = 120_000;
const MAX_OUTPUT_BYTES: usize = 32 * 1024;

#[cfg(unix)]
const SHELL_PROGRAM: &str = "sh";
#[cfg(unix)]
const SHELL_ARGS: [&str; 1] = ["-c"];
#[cfg(unix)]
const SHELL_DESCRIPTION: &str = "(`sh -c`)";

#[cfg(windows)]
const SHELL_PROGRAM: &str = "cmd";
#[cfg(windows)]
const SHELL_ARGS: [&str; 1] = ["/C"];
#[cfg(windows)]
const SHELL_DESCRIPTION: &str = "(`cmd /C`)";

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub(crate) struct ShellArgs {
    #[cfg_attr(
        unix,
        schemars(
            description = "Shell command to run with `sh -c`, using the workspace root as cwd."
        )
    )]
    #[cfg_attr(
        windows,
        schemars(
            description = "Shell command to run with `cmd /C`, using the workspace root as cwd."
        )
    )]
    #[serde(alias = "cmd")]
    pub(crate) command: String,

    #[schemars(description = "Timeout in milliseconds. Defaults to 120000.")]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_u64_value")]
    timeout_ms: Option<u64>,
}

pub(crate) fn definition(name: &str) -> ToolDefinition {
    crate::code::definition_for::<ShellArgs>(
        name,
        &format!(
            "Run a shell command {SHELL_DESCRIPTION} in the workspace root. Returns capped stdout/stderr and the exit code."
        ),
    )
}

fn shell_invocation(command: &str) -> (&'static str, Vec<String>) {
    let mut args: Vec<String> = SHELL_ARGS.iter().map(|arg| (*arg).to_string()).collect();
    args.push(command.to_string());
    (SHELL_PROGRAM, args)
}

#[cfg(test)]
fn is_sensitive_env(name: &str) -> bool {
    meerai_core::redact::is_sensitive_env_with(name, &[])
}

pub(crate) fn scrub_command_env(cmd: &mut tokio::process::Command, extra_sensitive: &[String]) {
    for name in meerai_core::redact::sensitive_env_names(extra_sensitive) {
        cmd.env_remove(name);
    }
}

impl CodeTools {
    pub(crate) async fn shell(&self, args: ShellArgs, unsandboxed: bool) -> ToolRun {
        if self.require_sandbox()
            && let Some(refusal) =
                require_sandbox_refusal("code-shell", self.execution_world().as_ref())
        {
            return refusal;
        }

        let cwd = self.canonical_workspace_root().await;
        if let Some(failure) = ensure_workspace_root(&cwd).await {
            return failure;
        }

        let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS).max(1);
        let (program, argv) = shell_invocation(&args.command);
        let command = WorldCommand {
            program: program.to_string(),
            args: argv,
            cwd: cwd.clone(),
            removed_env_vars: self.sensitive_env_vars().to_vec(),
            env_allowlist: self.strict_env().then(crate::world::strict_env_allowlist),
            injected_env: self.resolve_injected_env(),
        };

        let effective_writable = self.effective_writable_roots();
        let mut writable_roots = Vec::with_capacity(effective_writable.len() + 1);
        for root in effective_writable {
            writable_roots.push(canonicalize_or_keep(&root).await);
        }
        let effective_network = self.resolve_network_policy();
        let policy = if unsandboxed {
            if self.require_sandbox() {
                return refused_run(
                    "sandbox escape is not allowed while sandbox.require_for_shell is set"
                        .to_string(),
                );
            }
            SandboxPolicy::Unrestricted
        } else {
            SandboxPolicy::WorkspaceWrite {
                workspace_root: cwd,
                writable_roots,
                network: effective_network.clone(),
            }
        };

        match self
            .execution_world()
            .spawn_command(&command, &policy, Duration::from_millis(timeout_ms))
            .await
        {
            Ok(WorldExecOutcome::TimedOut) => {
                let mut run = failure_run(format!(
                    "command timed out after {timeout_ms} ms and was killed: {}",
                    args.command
                ));
                run.observation.hint =
                    Some("Narrow the command, or raise timeout_ms and retry.".to_string());
                run
            }
            Ok(WorldExecOutcome::Output {
                output,
                blocked_network_hosts,
            }) => {
                let run = complete(output, MAX_OUTPUT_BYTES, "command");
                let sandboxed = self.execution_world().is_sandboxed();
                let succeeded = run.observation.status == ObservationStatus::Success;
                if !blocked_network_hosts.is_empty() {
                    mark_blocked_network_hosts(run, &blocked_network_hosts)
                } else if sandboxed
                    && !unsandboxed
                    && effective_network.is_denied()
                    && looks_like_network_denial(
                        &run.observation.stdout,
                        &run.observation.stderr,
                        succeeded,
                    )
                {
                    mark_network_denied(run)
                } else if sandboxed
                    && !unsandboxed
                    && !self.require_sandbox()
                    && looks_like_sandbox_denial(
                        &run.observation.stdout,
                        &run.observation.stderr,
                        succeeded,
                    )
                {
                    mark_sandbox_denial(run)
                } else {
                    run
                }
            }
            Err(error) => failure_run(format!("cannot start {SHELL_PROGRAM} shell: {error}")),
        }
    }
}

fn looks_like_sandbox_denial(stdout: &str, stderr: &str, succeeded: bool) -> bool {
    if succeeded {
        return false;
    }
    const STRONG: [&str; 4] = [
        "operation not permitted",
        "read-only file system",
        "failed to open a file",
        "read/write permissions",
    ];
    const WEAK: [&str; 4] = ["permission denied", "eperm", "eacces", "erofs"];
    let lowered = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    STRONG.iter().any(|marker| lowered.contains(marker))
        || WEAK.iter().any(|marker| lowered.contains(marker))
}

fn mark_sandbox_denial(mut run: ToolRun) -> ToolRun {
    run.observation.hint = Some(meerai_core::SANDBOX_DENIED_HINT.to_string());
    match &mut run.output {
        ToolOutput::Text(text) | ToolOutput::Fail(text) => {
            text.push_str("\nHint: ");
            text.push_str(meerai_core::SANDBOX_DENIED_HINT);
        }
        ToolOutput::Stop(_) => {}
    }
    run
}

fn looks_like_network_denial(stdout: &str, stderr: &str, succeeded: bool) -> bool {
    if succeeded {
        return false;
    }
    const MARKERS: [&str; 11] = [
        "could not resolve host",
        "temporary failure in name resolution",
        "nodename nor servname provided",
        "name or service not known",
        "getaddrinfo failed",
        "network is unreachable",
        "enotfound",
        "eai_noname",
        "eai_again",
        "failed to resolve",
        "blocked by sandbox network allowlist",
    ];
    let lowered = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    MARKERS.iter().any(|marker| lowered.contains(marker))
}

fn append_network_hint(mut run: ToolRun, hint: String) -> ToolRun {
    run.observation.hint = Some(hint.clone());
    match &mut run.output {
        ToolOutput::Text(text) | ToolOutput::Fail(text) => {
            text.push_str("\nHint: ");
            text.push_str(&hint);
        }
        ToolOutput::Stop(_) => {}
    }
    run
}

fn mark_blocked_network_hosts(run: ToolRun, hosts: &[String]) -> ToolRun {
    let list = hosts.join(", ");
    let first = hosts.first().map(String::as_str).unwrap_or("<host>");
    let hint = format!(
        "Blocked outbound network egress to: {list}. In Studio, request whitelisting via studio_request_permission (kind=\"network\", target=\"{first}\") or ask the operator to update Project Settings -> Network & Binaries. In Hub, use hub-request_permission (kind=\"network\", target=\"{first}\", level=\"allow\") or hub-request_network."
    );
    append_network_hint(run, hint)
}

fn mark_network_denied(run: ToolRun) -> ToolRun {
    let hint = "Outbound network egress is disabled by the sandbox network policy. In Studio, call studio_request_permission (kind=\"network\", target=\"<host>\") or ask the operator to update Project Settings -> Network & Binaries. In Hub, use hub-request_permission (kind=\"network\", target=\"<host>\", level=\"allow\") or hub-request_network.".to_string();
    append_network_hint(run, hint)
}

#[cfg(test)]
mod tests {
    use std::process::Output;

    use super::*;
    use meerai_core::Toolset;

    #[test]
    fn sensitive_env_names_match_known_provider_keys() {
        for name in [
            "MEERAI_API_KEY",
            "OPENAI_API_KEY",
            "OPENROUTER_API_KEY",
            "OPEN_ROUTER_API_KEY",
            "GEMINI_API_KEY",
            "ANTHROPIC_API_KEY",
            "DEEPSEEK_API_KEY",
            "XAI_API_KEY",
            "MISTRAL_API_KEY",
            "GROQ_API_KEY",
            "AZURE_OPENAI_API_KEY",
        ] {
            assert!(is_sensitive_env(name), "{name}");
        }
    }

    #[test]
    fn sensitive_env_names_match_secret_suffixes() {
        for name in [
            "CUSTOM_API_KEY",
            "AWS_SECRET_ACCESS_KEY",
            "AWS_ACCESS_KEY_ID",
            "GITHUB_TOKEN",
            "GH_TOKEN",
            "SERVICE_API_TOKEN",
            "GITHUB_ACCESS_TOKEN",
            "OAUTH_AUTH_TOKEN",
            "APP_SECRET",
            "APP_SECRET_KEY",
            "OAUTH_CLIENT_SECRET",
            "DEPLOY_PRIVATE_KEY",
            "DB_PASSWORD",
            "ADMIN_PASSWD",
            "SERVICE_CREDENTIALS",
        ] {
            assert!(is_sensitive_env(name), "{name}");
        }
    }

    #[test]
    fn sensitive_env_names_match_regardless_of_case() {
        for name in [
            "Openai_Api_Key",
            "openrouter_api_key",
            "my_secret",
            "App_Secret_Key",
            "deploy_private_key",
        ] {
            assert!(is_sensitive_env(name), "{name}");
        }
    }

    #[test]
    fn sensitive_env_names_reject_normal_variables() {
        for name in [
            "PATH",
            "HOME",
            "CARGO_HOME",
            "CARGO_PKG_NAME",
            "SECRETS_DIR",
            "API_KEY_PATH",
            "path",
            "cargo_home",
        ] {
            assert!(!is_sensitive_env(name), "{name}");
        }
    }

    #[test]
    fn sandbox_denial_markers_cover_macos_linux_and_flutter() {
        assert!(looks_like_sandbox_denial(
            "",
            "touch: /Users/u/flutter/cache/lockfile: Operation not permitted",
            false
        ));
        assert!(looks_like_sandbox_denial(
            "",
            "touch: cannot touch '/tmp/x': Read-only file system",
            false
        ));
        assert!(looks_like_sandbox_denial(
            "Flutter failed to open a file at \"/Users/u/flutter/bin/cache/lockfile\".\nPlease ensure that the SDK and/or project is installed in a location that has read/write permissions for the current user.",
            "",
            false
        ));
        assert!(!looks_like_sandbox_denial(
            "Operation not permitted",
            "",
            true
        ));
        assert!(!looks_like_sandbox_denial(
            "the tool logged permission denied but exited 0",
            "",
            true
        ));
        assert!(!looks_like_sandbox_denial(
            "",
            "error[E0425]: cannot find value `x` in this scope",
            false
        ));
    }

    #[test]
    fn shell_schema_hides_the_sandbox_escape_flag() {
        let schema = definition("code-shell").parameters;
        let text = schema.to_string();
        assert!(!text.contains("unsandboxed"), "{text}");
        assert!(text.contains("command"), "{text}");
    }

    #[cfg(unix)]
    #[test]
    fn shell_invocation_uses_sh_dash_c() {
        let (program, argv) = shell_invocation("echo hi");

        assert_eq!(program, "sh");
        assert_eq!(argv, vec!["-c".to_string(), "echo hi".to_string()]);
    }

    #[tokio::test]
    async fn shell_delegates_to_configured_execution_world_with_workspace_write_policy() {
        use std::os::unix::process::ExitStatusExt;
        use std::sync::{Arc, Mutex};

        use meerai_core::async_trait;

        use crate::world::{ExecutionWorld, SandboxPolicy, WorldCommand, WorldExecOutcome};

        #[derive(Debug, Default)]
        struct RecordingWorld {
            recorded: Mutex<Vec<(WorldCommand, SandboxPolicy)>>,
        }

        #[async_trait]
        impl ExecutionWorld for RecordingWorld {
            fn kind(&self) -> &'static str {
                "recording"
            }

            fn is_sandboxed(&self) -> bool {
                true
            }

            async fn spawn_command(
                &self,
                command: &WorldCommand,
                policy: &SandboxPolicy,
                _timeout: Duration,
            ) -> std::io::Result<WorldExecOutcome> {
                self.recorded
                    .lock()
                    .unwrap()
                    .push((command.clone(), policy.clone()));
                Ok(WorldExecOutcome::Output {
                    output: Output {
                        status: std::process::ExitStatus::from_raw(0),
                        stdout: b"from-world".to_vec(),
                        stderr: Vec::new(),
                    },
                    blocked_network_hosts: Vec::new(),
                })
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let extra_write = tempfile::tempdir().unwrap();
        let world = Arc::new(RecordingWorld::default());
        let tools = CodeTools::new(dir.path())
            .with_writable_roots(vec![extra_write.path().to_path_buf()])
            .with_sensitive_env_vars(vec!["CUSTOM_SECRET".to_string()])
            .with_execution_world(world.clone());

        let run = tools
            .shell(
                ShellArgs {
                    command: "echo test".to_string(),
                    timeout_ms: Some(2500),
                },
                false,
            )
            .await;
        assert_eq!(run.observation.status, ObservationStatus::Success);
        assert_eq!(run.observation.stdout, "from-world");

        let recorded = {
            let calls = world.recorded.lock().unwrap();
            calls.clone()
        };
        assert_eq!(recorded.len(), 1);
        assert_eq!(
            recorded[0].0.removed_env_vars,
            vec!["CUSTOM_SECRET".to_string()]
        );
        match &recorded[0].1 {
            SandboxPolicy::WorkspaceWrite {
                workspace_root,
                writable_roots,
                network,
                ..
            } => {
                assert_eq!(workspace_root, &dir.path().canonicalize().unwrap());
                assert_eq!(
                    writable_roots,
                    &[extra_write.path().canonicalize().unwrap()]
                );
                assert_eq!(network, &meerai_core::network::NetworkPolicy::Deny);
            }
            other => panic!("expected WorkspaceWrite policy, got {other:?}"),
        }

        let run = tools
            .invoke_structured(
                "code-shell",
                r#"{"command":"echo sneaky","unsandboxed":true}"#,
            )
            .await
            .unwrap();
        assert_eq!(run.observation.status, ObservationStatus::Success);
        let recorded = {
            let calls = world.recorded.lock().unwrap();
            calls.clone()
        };
        assert_eq!(recorded.len(), 2);
        assert!(matches!(
            recorded[1].1,
            SandboxPolicy::WorkspaceWrite { .. }
        ));

        let run = tools
            .invoke_structured_unsandboxed("code-shell", r#"{"command":"echo escape"}"#)
            .await
            .unwrap();
        assert_eq!(run.observation.status, ObservationStatus::Success);
        let recorded = {
            let calls = world.recorded.lock().unwrap();
            calls.clone()
        };
        assert_eq!(recorded.len(), 3);
        assert!(matches!(recorded[2].1, SandboxPolicy::Unrestricted));
    }

    #[tokio::test]
    async fn shell_refuses_host_world_when_require_sandbox_is_enabled() {
        let dir = tempfile::tempdir().unwrap();
        let tools = CodeTools::new(dir.path()).with_require_sandbox(true);
        assert!(tools.require_sandbox());

        let run = tools
            .shell(
                ShellArgs {
                    command: "echo hi".to_string(),
                    timeout_ms: None,
                },
                false,
            )
            .await;
        assert_eq!(run.observation.status, ObservationStatus::Refused);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn shell_uses_dynamic_network_resolver_and_emits_egress_hints() {
        use std::os::unix::process::ExitStatusExt;
        use std::sync::{Arc, Mutex};

        use meerai_core::async_trait;
        use meerai_core::network::NetworkPolicy;

        use crate::world::{
            ExecutionWorld, SandboxPolicy, SharedNetworkPolicyResolver, WorldCommand,
            WorldExecOutcome,
        };

        #[derive(Debug)]
        struct NetworkStubWorld {
            policies: Mutex<Vec<NetworkPolicy>>,
            exit_code: i32,
            stderr: &'static [u8],
            blocked: Vec<String>,
        }

        #[async_trait]
        impl ExecutionWorld for NetworkStubWorld {
            fn kind(&self) -> &'static str {
                "seatbelt"
            }

            fn is_sandboxed(&self) -> bool {
                true
            }

            async fn spawn_command(
                &self,
                _command: &WorldCommand,
                policy: &SandboxPolicy,
                _timeout: Duration,
            ) -> std::io::Result<WorldExecOutcome> {
                self.policies
                    .lock()
                    .unwrap()
                    .push(policy.network_policy().clone());
                Ok(WorldExecOutcome::Output {
                    output: Output {
                        status: std::process::ExitStatus::from_raw(self.exit_code << 8),
                        stdout: Vec::new(),
                        stderr: self.stderr.to_vec(),
                    },
                    blocked_network_hosts: self.blocked.clone(),
                })
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let current_policy = Arc::new(Mutex::new(NetworkPolicy::Deny));
        let resolver_state = Arc::clone(&current_policy);
        let resolver =
            SharedNetworkPolicyResolver::new(move || resolver_state.lock().unwrap().clone());

        let deny_world = Arc::new(NetworkStubWorld {
            policies: Mutex::new(Vec::new()),
            exit_code: 6,
            stderr: b"curl: (6) Could not resolve host: graph.facebook.com",
            blocked: Vec::new(),
        });
        let tools = CodeTools::new(dir.path())
            .with_network_policy_resolver(resolver.clone())
            .with_execution_world(deny_world.clone());
        let deny_run = tools
            .shell(
                ShellArgs {
                    command: "curl https://graph.facebook.com".to_string(),
                    timeout_ms: None,
                },
                false,
            )
            .await;
        assert!(
            deny_run
                .observation
                .hint
                .as_deref()
                .is_some_and(|h| h.contains("Outbound network egress is disabled"))
        );

        *current_policy.lock().unwrap() =
            NetworkPolicy::allow_hosts(vec![r"^pypi\.org$".to_string()]);
        let blocked_world = Arc::new(NetworkStubWorld {
            policies: Mutex::new(Vec::new()),
            exit_code: 56,
            stderr: b"CONNECT tunnel failed, response 403",
            blocked: vec!["graph.facebook.com".to_string()],
        });
        let tools = CodeTools::new(dir.path())
            .with_network_policy_resolver(resolver)
            .with_execution_world(blocked_world.clone());
        let blocked_run = tools
            .shell(
                ShellArgs {
                    command: "curl https://graph.facebook.com".to_string(),
                    timeout_ms: None,
                },
                false,
            )
            .await;
        assert_eq!(
            blocked_world.policies.lock().unwrap()[0],
            NetworkPolicy::allow_hosts(vec![r"^pypi\.org$".to_string()])
        );
        assert!(
            blocked_run
                .observation
                .hint
                .as_deref()
                .is_some_and(|h| h.contains("graph.facebook.com"))
        );
    }
}
