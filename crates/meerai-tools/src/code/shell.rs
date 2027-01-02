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
                let execution = SandboxExecution::from_flags(
                    self.execution_world().is_sandboxed(),
                    unsandboxed,
                );
                let succeeded = run.observation.status == ObservationStatus::Success;
                let run =
                    apply_network_hints(run, &effective_network, &blocked_network_hosts, execution);
                if run.observation.hint.is_none()
                    && execution.is_enforced()
                    && !self.require_sandbox()
                    && looks_like_sandbox_denial(&run.observation.stderr, succeeded)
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

fn contains_ascii_word(haystack: &str, needle: &str) -> bool {
    let bytes = haystack.as_bytes();
    let needle_bytes = needle.as_bytes();
    let mut start = 0;
    while let Some(offset) = haystack[start..].find(needle) {
        let idx = start + offset;
        let end = idx + needle_bytes.len();
        let before_ok =
            idx == 0 || (!bytes[idx - 1].is_ascii_alphanumeric() && bytes[idx - 1] != b'_');
        let after_ok =
            end == bytes.len() || (!bytes[end].is_ascii_alphanumeric() && bytes[end] != b'_');
        if before_ok && after_ok {
            return true;
        }
        start = idx + 1;
    }
    false
}

fn looks_like_sandbox_denial(stderr: &str, succeeded: bool) -> bool {
    if succeeded || stderr.trim().is_empty() {
        return false;
    }
    const PHRASES: [&str; 3] = [
        "operation not permitted",
        "read-only file system",
        "permission denied",
    ];
    const ERRNO_TOKENS: [&str; 3] = ["eperm", "eacces", "erofs"];
    let lowered = stderr.to_ascii_lowercase();
    PHRASES.iter().any(|marker| lowered.contains(marker))
        || ERRNO_TOKENS
            .iter()
            .any(|token| contains_ascii_word(&lowered, token))
}

fn mark_sandbox_denial(run: ToolRun) -> ToolRun {
    append_network_hint(run, meerai_core::SANDBOX_DENIED_HINT.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SandboxExecution {
    Host,
    Sandboxed,
    UnsandboxedOverride,
}

impl SandboxExecution {
    pub const fn from_flags(sandboxed: bool, unsandboxed: bool) -> Self {
        if unsandboxed {
            Self::UnsandboxedOverride
        } else if sandboxed {
            Self::Sandboxed
        } else {
            Self::Host
        }
    }

    pub const fn is_enforced(self) -> bool {
        matches!(self, Self::Sandboxed)
    }
}

pub(crate) fn apply_network_hints(
    run: ToolRun,
    effective_network: &meerai_core::network::NetworkPolicy,
    blocked_network_hosts: &[String],
    execution: SandboxExecution,
) -> ToolRun {
    let succeeded = run.observation.status == ObservationStatus::Success;
    if !blocked_network_hosts.is_empty() {
        mark_blocked_network_hosts(run, blocked_network_hosts)
    } else if execution.is_enforced()
        && effective_network.is_denied()
        && looks_like_network_denial(&run.observation.stdout, &run.observation.stderr, succeeded)
    {
        mark_network_denied(run)
    } else if !succeeded
        && looks_like_network_inaccessible(&run.observation.stdout, &run.observation.stderr)
    {
        mark_network_inaccessible(run)
    } else {
        run
    }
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

fn looks_like_network_inaccessible(stdout: &str, stderr: &str) -> bool {
    const MARKERS: [&str; 17] = [
        "could not resolve host",
        "temporary failure in name resolution",
        "nodename nor servname provided",
        "name or service not known",
        "getaddrinfo failed",
        "network is unreachable",
        "connection refused",
        "connection timed out",
        "failed to connect",
        "econnrefused",
        "etimedout",
        "enotfound",
        "eai_noname",
        "eai_again",
        "failed to resolve",
        "blocked by sandbox network allowlist",
        "ssl certificate",
    ];
    let lowered = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    MARKERS.iter().any(|marker| lowered.contains(marker))
}

pub(crate) fn append_network_hint(mut run: ToolRun, hint: String) -> ToolRun {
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
    let suggested = meerai_core::network::suggest_network_url_pattern(first)
        .unwrap_or_else(|_| first.to_string());
    let hint = format!(
        "Blocked outbound network egress to: {list}. In Studio, request whitelisting via studio_request_permission (kind=\"network\", target=\"{suggested}\") or call studio_escalate if this blocks the task. In Hub, use hub-request_permission (kind=\"network\", target=\"{suggested}\", level=\"allow\") or hub-request_network."
    );
    append_network_hint(run, hint)
}

fn mark_network_denied(run: ToolRun) -> ToolRun {
    let hint = "Outbound network egress is disabled by the sandbox network policy. In Studio, call studio_request_permission (kind=\"network\", target=\"<host-or-url>\") or studio_escalate. In Hub, use hub-request_permission (kind=\"network\", target=\"<host-or-url>\", level=\"allow\") or hub-request_network.".to_string();
    append_network_hint(run, hint)
}

fn mark_network_inaccessible(run: ToolRun) -> ToolRun {
    let hint = "A URL or host appears inaccessible. If it is blocked or required to finish the task, escalate: in Studio call studio_request_permission (kind=\"network\", target=\"<host-or-url>\") or studio_escalate; in Hub call hub-request_permission (kind=\"network\", target=\"<host-or-url>\", level=\"allow\") or hub-request_network.".to_string();
    append_network_hint(run, hint)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn sandbox_denial_detection_ignores_stdout_and_substrings() {
        assert!(!looks_like_sandbox_denial("", false));
        assert!(!looks_like_sandbox_denial("Permission denied", true));
        assert!(!looks_like_sandbox_denial(
            "error: failed to open a file",
            false
        ));
        assert!(!looks_like_sandbox_denial(
            "unknown symbol superm_id",
            false
        ));
        assert!(!looks_like_sandbox_denial(
            "symbol deperm_flag missing",
            false
        ));
        assert!(looks_like_sandbox_denial(
            "sh: foo: Operation not permitted",
            false
        ));
        assert!(looks_like_sandbox_denial("open failed: EACCES", false));
        assert!(looks_like_sandbox_denial(
            "write failed: Permission denied",
            false
        ));
        assert!(looks_like_sandbox_denial(
            "touch: Read-only file system",
            false
        ));
    }
}
