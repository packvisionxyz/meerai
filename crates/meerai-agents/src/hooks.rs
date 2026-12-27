use std::io::ErrorKind;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use futures::future::join_all;
use meerai_common::hooks::{HookEntry, HookEvent};
use meerai_core::text::floor_char_boundary;
use meerai_session::{HookDetail, SessionEvent};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{ChildStdin, Command};

use crate::events::TurnId;

pub const DEFAULT_HOOK_TIMEOUT_MS: u64 = 10_000;
pub use meerai_common::hooks::MAX_HOOK_TIMEOUT_MS;
pub const MAX_HOOK_OUTPUT_BYTES: usize = 64 * 1024;
pub const MAX_HOOK_REASON_CHARS: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HookDecision {
    #[default]
    Pass,
    Allow,
    Ask,
    Deny,
    Block,
}

impl HookDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            HookDecision::Pass => "pass",
            HookDecision::Allow => "allow",
            HookDecision::Ask => "ask",
            HookDecision::Deny => "deny",
            HookDecision::Block => "block",
        }
    }

    fn priority(self) -> u8 {
        match self {
            HookDecision::Pass => 0,
            HookDecision::Allow => 1,
            HookDecision::Ask => 2,
            HookDecision::Block => 3,
            HookDecision::Deny => 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookFiring {
    pub event: HookEvent,
    pub decision: HookDecision,
    pub tool: Option<String>,
    pub reason: Option<String>,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<u64>,
    pub fail_closed: Option<bool>,
}

impl HookFiring {
    pub fn into_session_event(self) -> SessionEvent {
        SessionEvent::HookFired {
            event: self.event.as_str().to_string(),
            decision: self.decision.as_str().to_string(),
            detail: Some(HookDetail {
                tool: self.tool,
                reason: self.reason,
                exit_code: self.exit_code,
                duration_ms: self.duration_ms,
                fail_closed: self.fail_closed,
            }),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HookReport {
    pub decision: HookDecision,
    pub firings: Vec<HookFiring>,
}

impl HookReport {
    pub fn reason(&self) -> Option<&str> {
        self.firings
            .iter()
            .filter(|firing| firing.decision == self.decision)
            .find_map(|firing| firing.reason.as_deref())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HookContext<'a> {
    pub session_id: &'a str,
    pub turn_id: Option<&'a TurnId>,
    pub tool_name: Option<&'a str>,
    pub tool_input: Option<&'a str>,
    pub tool_output: Option<&'a str>,
    pub prompt: Option<&'a str>,
    pub error: Option<&'a str>,
    pub cwd: &'a Path,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HookArgs<'a> {
    pub turn_id: Option<&'a TurnId>,
    pub tool_name: Option<&'a str>,
    pub tool_input: Option<&'a str>,
    pub tool_output: Option<&'a str>,
    pub prompt: Option<&'a str>,
    pub error: Option<&'a str>,
}

impl<'a> HookArgs<'a> {
    pub fn turn(turn_id: Option<&'a TurnId>) -> Self {
        Self {
            turn_id,
            ..Self::default()
        }
    }

    pub fn tool(turn_id: Option<&'a TurnId>, name: &'a str, input: &'a str) -> Self {
        Self {
            turn_id,
            tool_name: Some(name),
            tool_input: Some(input),
            ..Self::default()
        }
    }

    pub fn tool_output(
        turn_id: Option<&'a TurnId>,
        name: &'a str,
        input: &'a str,
        output: &'a str,
    ) -> Self {
        Self {
            turn_id,
            tool_name: Some(name),
            tool_input: Some(input),
            tool_output: Some(output),
            ..Self::default()
        }
    }

    pub fn prompt(prompt: &'a str) -> Self {
        Self {
            prompt: Some(prompt),
            ..Self::default()
        }
    }

    pub fn with_error(mut self, error: &'a str) -> Self {
        self.error = Some(error);
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct HookEngine {
    entries: Vec<HookEntry>,
}

impl HookEngine {
    pub fn new(entries: Vec<HookEntry>) -> Self {
        Self { entries }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[HookEntry] {
        &self.entries
    }

    pub async fn run(&self, event: HookEvent, ctx: &HookContext<'_>) -> HookReport {
        let firings = join_all(
            self.entries
                .iter()
                .filter(|entry| entry.event == event && entry_matches(entry, ctx))
                .map(|entry| fire(entry, ctx)),
        )
        .await;
        let decision = firings.iter().fold(HookDecision::Pass, |combined, firing| {
            if firing.decision.priority() > combined.priority() {
                firing.decision
            } else {
                combined
            }
        });
        HookReport { decision, firings }
    }
}

#[derive(Serialize)]
struct HookPayload<'a> {
    event: &'static str,
    session_id: &'a str,
    turn_id: Option<&'a str>,
    tool_name: Option<&'a str>,
    tool_input: Option<&'a str>,
    tool_output: Option<&'a str>,
    prompt: Option<&'a str>,
    error: Option<&'a str>,
    cwd: &'a str,
}

#[derive(Deserialize)]
struct PreToolUseDocument {
    #[serde(rename = "hookSpecificOutput")]
    hook_specific_output: Option<PreToolUseOutput>,
}

#[derive(Deserialize)]
struct PreToolUseOutput {
    #[serde(rename = "permissionDecision")]
    permission_decision: Option<String>,
    reason: Option<String>,
}

#[derive(Deserialize)]
struct StopDocument {
    decision: Option<String>,
    reason: Option<String>,
}

struct HookOutput {
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn entry_matches(entry: &HookEntry, ctx: &HookContext<'_>) -> bool {
    matcher_matches(entry.matcher.as_deref(), ctx.tool_name)
        && pattern_matches(entry.if_pattern.as_deref(), ctx.tool_input)
}

fn matcher_matches(matcher: Option<&str>, tool_name: Option<&str>) -> bool {
    match matcher {
        None => true,
        Some("*") => true,
        Some(pattern) => tool_name.is_some_and(|name| wildcard_match(pattern, name)),
    }
}

fn pattern_matches(pattern: Option<&str>, tool_input: Option<&str>) -> bool {
    match pattern {
        None => true,
        Some(pattern) => tool_input.is_some_and(|input| input.contains(pattern)),
    }
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0, 0);
    let mut star = None;
    let mut resume = 0;

    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            resume = t;
            p += 1;
        } else if let Some(star_index) = star {
            p = star_index + 1;
            resume += 1;
            t = resume;
        } else {
            return false;
        }
    }

    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

async fn fire(entry: &HookEntry, ctx: &HookContext<'_>) -> HookFiring {
    let started = Instant::now();
    let timeout_ms = entry
        .timeout_ms
        .unwrap_or(DEFAULT_HOOK_TIMEOUT_MS)
        .clamp(1, MAX_HOOK_TIMEOUT_MS);
    let outcome =
        tokio::time::timeout(Duration::from_millis(timeout_ms), execute(entry, ctx)).await;
    let duration_ms = started.elapsed().as_millis() as u64;

    let (decision, reason, exit_code) = match outcome {
        Ok(Ok(output)) => {
            let (decision, reason) = interpret(entry, &output);
            (decision, reason, output.exit_code)
        }
        Ok(Err(reason)) => (failure_decision(entry), Some(reason), None),
        Err(_) => (
            failure_decision(entry),
            Some(format!("hook timed out after {timeout_ms}ms")),
            None,
        ),
    };

    HookFiring {
        event: entry.event,
        decision,
        tool: ctx.tool_name.map(str::to_string),
        reason: reason.map(truncate_reason),
        exit_code,
        duration_ms: Some(duration_ms),
        fail_closed: entry.fail_closed,
    }
}

struct ProcessGroupGuard {
    #[cfg(any(unix, windows))]
    pid: Option<u32>,
}

impl Drop for ProcessGroupGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = self.pid.filter(|&pid| pid > 0) {
            unsafe {
                libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
            }
        }
        #[cfg(windows)]
        if let Some(pid) = self.pid.filter(|&pid| pid > 0) {
            let _ = std::process::Command::new("taskkill")
                .args(["/T", "/F", "/PID", &pid.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

async fn execute(entry: &HookEntry, ctx: &HookContext<'_>) -> Result<HookOutput, String> {
    let payload = payload_bytes(entry.event, ctx)?;
    let mut child = shell_command(&entry.command, ctx.cwd)
        .spawn()
        .map_err(|error| format!("hook spawn failed: {error}"))?;
    let mut pgid_guard = ProcessGroupGuard {
        #[cfg(any(unix, windows))]
        pid: child.id(),
    };
    let writer = tokio::spawn(write_payload(child.stdin.take(), payload));
    let (stdout, stderr, status) = tokio::join!(
        read_capped(child.stdout.take()),
        read_capped(child.stderr.take()),
        child.wait(),
    );
    let status = status.map_err(|error| format!("hook wait failed: {error}"))?;
    #[cfg(any(unix, windows))]
    {
        pgid_guard.pid = None;
    }
    #[cfg(not(any(unix, windows)))]
    let _ = &mut pgid_guard;
    match writer.await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return Err(format!("hook stdin failed: {error}")),
        Err(error) => return Err(format!("hook stdin task failed: {error}")),
    }
    let stdout = stdout.map_err(|error| format!("hook stdout failed: {error}"))?;
    let stderr = stderr.map_err(|error| format!("hook stderr failed: {error}"))?;
    Ok(HookOutput {
        exit_code: status.code(),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}

async fn read_capped<R>(reader: Option<R>) -> std::io::Result<Vec<u8>>
where
    R: AsyncRead + Unpin,
{
    let Some(mut reader) = reader else {
        return Ok(Vec::new());
    };
    let mut captured = Vec::new();
    let mut chunk = [0u8; 8 * 1024];
    loop {
        let read = reader.read(&mut chunk).await?;
        if read == 0 {
            return Ok(captured);
        }
        let remaining = MAX_HOOK_OUTPUT_BYTES.saturating_sub(captured.len());
        captured.extend_from_slice(&chunk[..read.min(remaining)]);
    }
}

async fn write_payload(stdin: Option<ChildStdin>, payload: Vec<u8>) -> std::io::Result<()> {
    let Some(mut stdin) = stdin else {
        return Ok(());
    };
    if let Err(error) = stdin.write_all(&payload).await {
        if error.kind() == ErrorKind::BrokenPipe {
            return Ok(());
        }
        return Err(error);
    }
    match stdin.shutdown().await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        Err(error) => Err(error),
    }
}

fn payload_bytes(event: HookEvent, ctx: &HookContext<'_>) -> Result<Vec<u8>, String> {
    let cwd = ctx.cwd.to_string_lossy();
    let payload = HookPayload {
        event: event.as_str(),
        session_id: ctx.session_id,
        turn_id: ctx.turn_id.map(TurnId::as_str),
        tool_name: ctx.tool_name,
        tool_input: ctx.tool_input,
        tool_output: ctx.tool_output,
        prompt: ctx.prompt,
        error: ctx.error,
        cwd: cwd.as_ref(),
    };
    serde_json::to_vec(&payload).map_err(|error| format!("hook payload failed: {error}"))
}

fn shell_command(command: &str, cwd: &Path) -> Command {
    #[cfg(windows)]
    let mut child = {
        let mut child = Command::new("cmd");
        child.arg("/C").arg(command);
        child
    };
    #[cfg(unix)]
    let mut child = {
        let mut child = Command::new("sh");
        child.arg("-c").arg(command);
        child.process_group(0);
        child
    };
    child
        .current_dir(cwd)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for name in meerai_core::redact::sensitive_env_names(&[]) {
        child.env_remove(name);
    }
    child
}

fn interpret(entry: &HookEntry, output: &HookOutput) -> (HookDecision, Option<String>) {
    if entry.baseline_file.is_some() {
        return baseline_decision(entry, output);
    }
    match output.exit_code {
        Some(0) => parse_stdout(entry.event, &output.stdout),
        Some(2) => (HookDecision::Block, Some(block_reason(&output.stderr))),
        Some(code) => (HookDecision::Pass, Some(format!("exit code {code}"))),
        None => (
            HookDecision::Pass,
            Some("hook terminated without an exit code".to_string()),
        ),
    }
}

fn baseline_decision(entry: &HookEntry, output: &HookOutput) -> (HookDecision, Option<String>) {
    let Some(path) = entry.baseline_file.as_deref() else {
        return (HookDecision::Pass, None);
    };
    if output.exit_code == Some(0) {
        let _ = std::fs::remove_file(path);
        return (HookDecision::Pass, None);
    }
    let current = extract_failures(output);
    let Some(baseline) = read_baseline(path) else {
        write_baseline(path, &current);
        return (
            HookDecision::Pass,
            Some("verify baseline recorded; run again to compare".to_string()),
        );
    };
    let new: Vec<&str> = current
        .iter()
        .map(String::as_str)
        .filter(|name| !baseline.iter().any(|known| known == name))
        .collect();
    if new.is_empty() {
        write_baseline(path, &current);
        return (HookDecision::Pass, None);
    }
    (
        HookDecision::Block,
        Some(format!("new verify failures: {}", new.join(", "))),
    )
}

fn extract_failures(output: &HookOutput) -> Vec<String> {
    let text = format!("{}\n{}", output.stdout, output.stderr);
    let mut failures = Vec::new();
    let mut in_failures = false;
    for line in text.lines() {
        let trimmed = line.trim_end();
        if trimmed.trim() == "failures:" {
            in_failures = true;
            continue;
        }
        if in_failures {
            if trimmed.trim().is_empty() {
                in_failures = false;
                continue;
            }
            let candidate = trimmed.trim();
            if trimmed.starts_with("    ")
                && !candidate.starts_with("----")
                && candidate
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '-' | '.' | '/'))
            {
                failures.push(candidate.to_string());
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("FAILED ") {
            let name = rest.split(" - ").next().unwrap_or(rest).trim();
            failures.push(name.to_string());
        }
    }
    failures.sort();
    failures.dedup();
    if failures.is_empty() {
        failures.push("command failed".to_string());
    }
    failures
}

fn read_baseline(path: &std::path::Path) -> Option<Vec<String>> {
    let raw = std::fs::read_to_string(path).ok()?;
    Some(
        raw.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

fn write_baseline(path: &std::path::Path, failures: &[String]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut content = failures.join("\n");
    if !content.is_empty() {
        content.push('\n');
    }
    let _ = std::fs::write(path, content);
}

fn parse_stdout(event: HookEvent, stdout: &str) -> (HookDecision, Option<String>) {
    let stdout = &stdout[..floor_char_boundary(stdout, MAX_HOOK_OUTPUT_BYTES)];
    match event {
        HookEvent::PreToolUse => parse_permission(stdout),
        HookEvent::Stop => parse_stop(stdout),
        _ => (HookDecision::Pass, None),
    }
}

fn parse_permission(stdout: &str) -> (HookDecision, Option<String>) {
    let Ok(document) = serde_json::from_str::<PreToolUseDocument>(stdout) else {
        return (HookDecision::Pass, None);
    };
    let Some(output) = document.hook_specific_output else {
        return (HookDecision::Pass, None);
    };
    let decision = match output.permission_decision.as_deref() {
        Some("allow") => HookDecision::Allow,
        Some("ask") => HookDecision::Ask,
        Some("deny") => HookDecision::Deny,
        _ => HookDecision::Pass,
    };
    (decision, output.reason)
}

fn parse_stop(stdout: &str) -> (HookDecision, Option<String>) {
    let Ok(document) = serde_json::from_str::<StopDocument>(stdout) else {
        return (HookDecision::Pass, None);
    };
    if document.decision.as_deref() == Some("block") {
        (HookDecision::Block, document.reason)
    } else {
        (HookDecision::Pass, None)
    }
}

fn block_reason(stderr: &str) -> String {
    let trimmed = stderr.trim();
    if trimmed.is_empty() {
        "hook blocked".to_string()
    } else {
        trimmed.to_string()
    }
}

fn failure_decision(entry: &HookEntry) -> HookDecision {
    if entry.fail_closed == Some(true) {
        HookDecision::Deny
    } else {
        HookDecision::Pass
    }
}

fn truncate_reason(reason: String) -> String {
    if reason.chars().count() <= MAX_HOOK_REASON_CHARS {
        return reason;
    }
    reason.chars().take(MAX_HOOK_REASON_CHARS).collect()
}
