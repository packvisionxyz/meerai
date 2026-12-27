use super::*;
use crate::harness::HarnessConfig;
use crate::question::{QUESTION_TOOL, format_answers, parse_questions};
use crate::subagent::{
    ForwardedApproval, ParentPolicySnapshot, SUBAGENT_BRIDGE, SubagentBridge, SubagentBudgetUpdate,
};
use crate::workspace::WORKSPACE_CD_TOOL;
use std::sync::atomic::AtomicU64;

const FAILURE_WINDOW_LEN: usize = 16;
pub(super) const LOOP_RESUME_BUSY: &str =
    "Wait for the current turn to end before resuming the loop.";
pub(super) const DYNAMIC_POLLING_TOOLS: [&str; 4] = [
    "loop-status",
    "hub-observe",
    "hub-follow",
    "lsp-get_diagnostics",
];
const BATCH_CYCLE_WINDOW: usize = 12;
const PAGINATED_READ_NOVEL_CHUNKS: usize = 4;

#[derive(Default)]
struct ToolFailureStreak {
    last: Option<(String, String)>,
    consecutive: usize,
    injected: bool,
    last_error: Option<String>,
    same_error_count: usize,
    same_error_injected: bool,
}

#[derive(Default)]
pub(super) struct FailureTracker {
    per_tool: HashMap<String, ToolFailureStreak>,
    recent: VecDeque<(String, String, String)>,
    recent_identical_injected: HashSet<(String, String, String)>,
    recent_err_injected: HashSet<(String, String)>,
    failing_steps: usize,
    failing_steps_injected: bool,
}

#[derive(Debug, PartialEq)]
enum DiagnosticReason {
    Identical,
    SameToolError(usize),
    ConsecutiveFailingSteps(usize),
}

impl DiagnosticReason {
    fn kind(&self) -> BreakerKind {
        match self {
            DiagnosticReason::Identical => BreakerKind::RepeatedToolFailure,
            DiagnosticReason::SameToolError(_) => BreakerKind::RepeatedSameToolError,
            DiagnosticReason::ConsecutiveFailingSteps(_) => BreakerKind::RepeatedFailingSteps,
        }
    }
}

#[derive(Debug, PartialEq)]
enum BreakerSignal {
    None,
    InjectDiagnostic(DiagnosticReason),
    FailTurn(BreakerKind),
}

enum ReadSignal {
    None,
    Diagnostic,
    Fail,
}

fn normalized_failure(failure: &str) -> String {
    static HEX_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static NUM_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let hex_re = HEX_RE.get_or_init(|| {
        regex::Regex::new(r"\b(?:0x[0-9a-fA-F]+|[0-9a-fA-F]{8,})\b").expect("valid hex regex")
    });
    let num_re =
        NUM_RE.get_or_init(|| regex::Regex::new(r"\b\d+(?:\.\d+)?\b").expect("valid num regex"));
    let collapsed = failure.split_whitespace().collect::<Vec<_>>().join(" ");
    let no_hex = hex_re.replace_all(&collapsed, "<hex>");
    num_re.replace_all(&no_hex, "<n>").into_owned()
}

impl FailureTracker {
    fn record_failure(&mut self, name: &str, args: &str, failure: &str) -> BreakerSignal {
        let norm_args = crate::tool_args::canonical_json_args(args);
        let norm_err = normalized_failure(failure);
        let entry = self.per_tool.entry(name.to_string()).or_default();

        let id_key = (norm_args.clone(), norm_err.clone());
        if entry.last.as_ref() == Some(&id_key) {
            entry.consecutive += 1;
        } else {
            entry.last = Some(id_key);
            entry.consecutive = 1;
            entry.injected = false;
        }

        if entry.last_error.as_ref() == Some(&norm_err) {
            entry.same_error_count += 1;
        } else {
            entry.last_error = Some(norm_err.clone());
            entry.same_error_count = 1;
            entry.same_error_injected = false;
        }

        let window_key = (name.to_string(), norm_args, norm_err.clone());
        if self.recent.len() == FAILURE_WINDOW_LEN {
            self.recent.pop_front();
        }
        self.recent.push_back(window_key.clone());

        let window_identical = self.recent.iter().filter(|k| *k == &window_key).count();
        let window_same_err = self
            .recent
            .iter()
            .filter(|(n, _, e)| n == name && e == &norm_err)
            .count();

        let streak_identical = entry.consecutive.max(window_identical);
        let streak_same_err = entry.same_error_count.max(window_same_err);
        let identical_injected =
            entry.injected || self.recent_identical_injected.contains(&window_key);
        let err_key = (name.to_string(), norm_err);
        let err_injected = entry.same_error_injected || self.recent_err_injected.contains(&err_key);

        if identical_injected && streak_identical > 3 {
            return BreakerSignal::FailTurn(BreakerKind::RepeatedToolFailure);
        }
        if err_injected && streak_same_err > 4 {
            return BreakerSignal::FailTurn(BreakerKind::RepeatedSameToolError);
        }

        if !identical_injected && streak_identical == 3 {
            entry.injected = true;
            self.recent_identical_injected.insert(window_key);
            return BreakerSignal::InjectDiagnostic(DiagnosticReason::Identical);
        }
        if !err_injected && streak_same_err == 4 {
            entry.same_error_injected = true;
            self.recent_err_injected.insert(err_key);
            return BreakerSignal::InjectDiagnostic(DiagnosticReason::SameToolError(
                streak_same_err,
            ));
        }
        BreakerSignal::None
    }

    fn record_step_outcome(&mut self, any_failure: bool, any_success: bool) -> BreakerSignal {
        if any_success || !any_failure {
            self.failing_steps = 0;
            self.failing_steps_injected = false;
            return BreakerSignal::None;
        }
        self.failing_steps += 1;
        if self.failing_steps_injected && self.failing_steps >= 6 {
            return BreakerSignal::FailTurn(BreakerKind::RepeatedFailingSteps);
        }
        if !self.failing_steps_injected && self.failing_steps == 5 {
            self.failing_steps_injected = true;
            return BreakerSignal::InjectDiagnostic(DiagnosticReason::ConsecutiveFailingSteps(
                self.failing_steps,
            ));
        }
        BreakerSignal::None
    }

    fn record_success(&mut self, name: &str) {
        self.per_tool.remove(name);
        self.recent.retain(|(tool_name, _, _)| tool_name != name);
        self.recent_identical_injected
            .retain(|(tool_name, _, _)| tool_name != name);
        self.recent_err_injected
            .retain(|(tool_name, _)| tool_name != name);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ReadDriftSnapshot {
    pub(super) drift_steps: usize,
    pub(super) redundant_steps: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadDriftDiagnosticKind {
    Redundant,
    Exploration,
}

#[derive(Default)]
pub(super) struct ReadTracker {
    seen_exact: HashMap<String, usize>,
    seen_targets: HashMap<String, usize>,
    target_labels: HashMap<String, String>,
    drift_steps: usize,
    redundant_steps: usize,
    drift_diagnosed: bool,
    redundant_diagnosed: bool,
    step_novel_reads: usize,
    step_redundant_reads: usize,
    streak_target_counts: HashMap<String, usize>,
    streak_repeated_reads: usize,
}

impl ReadTracker {
    pub(super) fn begin_step(&mut self) {
        self.step_novel_reads = 0;
        self.step_redundant_reads = 0;
    }

    pub(super) fn record_read(&mut self, name: &str, args: &str) -> usize {
        let exact_key = format!("{name}:{}", crate::tool_args::canonical_json_args(args));
        let exact_count = self.seen_exact.entry(exact_key).or_insert(0);
        *exact_count += 1;
        let exact_count = *exact_count;

        let (target_key, label, is_paginated) = crate::tool_args::read_target_key(name, args);
        let target_count = self.seen_targets.entry(target_key.clone()).or_insert(0);
        *target_count += 1;
        let target_count = *target_count;
        self.target_labels
            .entry(target_key.clone())
            .or_insert(label);

        let novel = exact_count == 1
            && (target_count == 1 || (is_paginated && target_count <= PAGINATED_READ_NOVEL_CHUNKS));
        if novel {
            self.step_novel_reads += 1;
        } else {
            self.step_redundant_reads += 1;
            self.streak_repeated_reads += 1;
        }
        *self.streak_target_counts.entry(target_key).or_insert(0) += 1;

        exact_count
    }

    pub(super) fn invalidate_seen(&mut self) {
        self.seen_exact.clear();
        self.seen_targets.clear();
        self.target_labels.clear();
    }

    pub(super) fn record_step(&mut self, read_only: bool) -> ReadDriftSnapshot {
        if !read_only {
            self.drift_steps = 0;
            self.redundant_steps = 0;
            self.drift_diagnosed = false;
            self.redundant_diagnosed = false;
            self.step_novel_reads = 0;
            self.step_redundant_reads = 0;
            self.streak_target_counts.clear();
            self.streak_repeated_reads = 0;
            return ReadDriftSnapshot {
                drift_steps: 0,
                redundant_steps: 0,
            };
        }
        self.drift_steps += 1;
        if self.step_novel_reads == 0 && self.step_redundant_reads > 0 {
            self.redundant_steps += 1;
        }
        ReadDriftSnapshot {
            drift_steps: self.drift_steps,
            redundant_steps: self.redundant_steps,
        }
    }

    pub(super) fn take_drift_diagnostic(
        &mut self,
        drift_diag_steps: usize,
        redundant_diag_steps: usize,
    ) -> Option<ReadDriftDiagnosticKind> {
        if !self.redundant_diagnosed && self.redundant_steps >= redundant_diag_steps {
            self.redundant_diagnosed = true;
            return Some(ReadDriftDiagnosticKind::Redundant);
        }
        if !self.drift_diagnosed && self.drift_steps >= drift_diag_steps {
            self.drift_diagnosed = true;
            return Some(ReadDriftDiagnosticKind::Exploration);
        }
        None
    }

    pub(super) fn evidence_summary(&self) -> String {
        let unique = self.streak_target_counts.len();
        let repeated = self.streak_repeated_reads;
        let mut top: Vec<(&str, usize)> = self
            .streak_target_counts
            .iter()
            .map(|(key, count)| {
                let label = self
                    .target_labels
                    .get(key)
                    .map(String::as_str)
                    .unwrap_or(key.as_str());
                (label, *count)
            })
            .collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        top.truncate(2);
        let base = format!(
            "{} redundant steps; {unique} unique targets, {repeated} repeated reads",
            self.redundant_steps
        );
        if top.is_empty() {
            base
        } else {
            let formatted = top
                .into_iter()
                .map(|(label, count)| format!("{label} x{count}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{base}; top: {formatted}")
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BatchCycleSignal {
    None,
    DiagnoseIdentical,
    FailIdentical,
    DiagnoseOscillation { period: usize, repetitions: usize },
    FailOscillation { period: usize, repetitions: usize },
}

#[derive(Default)]
pub(super) struct BatchCycleTracker {
    recent: VecDeque<String>,
    consecutive_repeats: usize,
    oscillation_diagnosed: Option<Vec<String>>,
}

impl BatchCycleTracker {
    pub(super) fn reset(&mut self) {
        self.recent.clear();
        self.consecutive_repeats = 0;
        self.oscillation_diagnosed = None;
    }

    pub(super) fn record(
        &mut self,
        signature: String,
        check_oscillation: bool,
        multi_call_batch: bool,
    ) -> BatchCycleSignal {
        if self.recent.back().map(String::as_str) == Some(signature.as_str()) {
            self.consecutive_repeats += 1;
        } else {
            self.consecutive_repeats = 0;
        }
        if self.recent.len() == BATCH_CYCLE_WINDOW {
            self.recent.pop_front();
        }
        self.recent.push_back(signature);

        let fail_threshold = if multi_call_batch { 3 } else { 4 };
        if self.consecutive_repeats >= fail_threshold {
            return BatchCycleSignal::FailIdentical;
        }
        if self.consecutive_repeats == 2 {
            return BatchCycleSignal::DiagnoseIdentical;
        }

        if check_oscillation && self.consecutive_repeats == 0 {
            let len = self.recent.len();
            for period in 2..=3 {
                if len < period * 3 {
                    continue;
                }
                let start = len - period;
                let pattern: Vec<String> = self.recent.range(start..len).cloned().collect();
                if pattern.iter().all(|entry| entry == &pattern[0]) {
                    continue;
                }
                let mut repetitions = 1usize;
                while len >= (repetitions + 1) * period {
                    let block_start = len - (repetitions + 1) * period;
                    let matches = (0..period).all(|offset| {
                        self.recent
                            .get(block_start + offset)
                            .is_some_and(|entry| entry == &pattern[offset])
                    });
                    if matches {
                        repetitions += 1;
                    } else {
                        break;
                    }
                }
                if repetitions >= 4 {
                    return BatchCycleSignal::FailOscillation {
                        period,
                        repetitions,
                    };
                }
                if repetitions == 3 && self.oscillation_diagnosed.as_ref() != Some(&pattern) {
                    self.oscillation_diagnosed = Some(pattern);
                    return BatchCycleSignal::DiagnoseOscillation {
                        period,
                        repetitions,
                    };
                }
            }
        }

        BatchCycleSignal::None
    }
}

impl MultiTurnAgent {
    async fn note_repeated_read(
        &mut self,
        name: &str,
        args: &str,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) -> ReadSignal {
        if DYNAMIC_POLLING_TOOLS.contains(&name) {
            return ReadSignal::None;
        }
        let count = self.read_tracker.record_read(name, args);
        if count >= REPEATED_READ_FAIL_COUNT {
            return ReadSignal::Fail;
        }
        if count == REPEATED_READ_DIAGNOSTIC_COUNT {
            let detail = crate::tool_args::tool_target_preview(args)
                .map(|target| format!("{name} ({target}) x{count}"))
                .unwrap_or_else(|| format!("{name} x{count}"));
            self.emit_circuit_breaker(
                event_tx,
                BreakerKind::RepeatedRead,
                BreakerAction::DiagnosticInjected,
                Some(detail),
            )
            .await;
            return ReadSignal::Diagnostic;
        }
        ReadSignal::None
    }
}

pub(super) fn same_tool_names(left: &[genai::chat::Tool], right: &[genai::chat::Tool]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let left_names: std::collections::BTreeSet<&str> =
        left.iter().map(|tool| tool.name.as_str()).collect();
    let right_names: std::collections::BTreeSet<&str> =
        right.iter().map(|tool| tool.name.as_str()).collect();
    left_names == right_names
}

pub(super) fn permission_check(
    tool_name: &str,
    args: &str,
    effect: EffectClass,
    spec: Option<ToolPermissionSpec>,
    explicit_resource: Option<String>,
) -> PermissionCheck {
    let parsed: Option<serde_json::Value> = serde_json::from_str(args).ok();
    let field = |key: &str| {
        parsed
            .as_ref()
            .and_then(|value| value.get(key))
            .and_then(|value| value.as_str())
            .unwrap_or_default()
            .to_string()
    };

    let (action, resource) = match spec {
        Some(spec) => {
            let mut resource = explicit_resource
                .filter(|resource| !resource.is_empty())
                .or_else(|| spec.resource_arg.map(field))
                .unwrap_or_default();
            if resource.is_empty() && tool_name == "sac-run_script" {
                let lang = field("language");
                let script = field("script");
                resource = if !script.is_empty() {
                    let preview: String = script
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(80)
                        .collect();
                    if lang.is_empty() {
                        preview
                    } else {
                        format!("{lang}: {preview}")
                    }
                } else {
                    lang
                };
            }
            (spec.action, resource)
        }
        None => {
            let action = match effect {
                EffectClass::Read => PermissionAction::Read,
                EffectClass::Write => PermissionAction::Edit,
                EffectClass::Execute => PermissionAction::Shell,
                EffectClass::External => PermissionAction::WebFetch,
            };
            let resource = parsed
                .as_ref()
                .and_then(|value| value.as_object())
                .and_then(|object| object.values().find_map(|value| value.as_str()))
                .map(str::to_string)
                .unwrap_or_else(|| args.to_string());
            (action, resource)
        }
    };

    PermissionCheck {
        action,
        resource,
        effect,
        tool_name: tool_name.to_string(),
    }
}

#[derive(Clone, Debug)]
pub(super) enum OutsideRoot {
    Read(PathBuf),
    Write(PathBuf),
}

impl OutsideRoot {
    fn for_action(action: meerai_core::PermissionAction, path: PathBuf) -> Self {
        if action == meerai_core::PermissionAction::Read {
            Self::Read(path)
        } else {
            Self::Write(path)
        }
    }
}

#[derive(Debug, Default)]
struct PathGrant {
    read: Option<GrantScope>,
    write: Option<GrantScope>,
}

#[derive(Debug, Default)]
pub(super) struct OutsideGrants {
    entries: HashMap<PathBuf, PathGrant>,
}

impl OutsideGrants {
    pub(super) fn is_granted(
        &self,
        action: meerai_core::PermissionAction,
        path: &std::path::Path,
    ) -> bool {
        self.entries.iter().any(|(root, grant)| {
            (path == root || path.starts_with(root))
                && match action {
                    meerai_core::PermissionAction::Read => {
                        grant.read.is_some() || grant.write.is_some()
                    }
                    _ => grant.write.is_some(),
                }
        })
    }

    pub(super) fn grant(
        &mut self,
        action: meerai_core::PermissionAction,
        path: &std::path::Path,
        scope: GrantScope,
    ) {
        let entry = self.entries.entry(path.to_path_buf()).or_default();
        if action == meerai_core::PermissionAction::Read {
            entry.read = Some(scope);
        } else {
            entry.write = Some(scope);
        }
    }

    pub(super) fn retain_scope(&mut self, mut keep: impl FnMut(GrantScope) -> bool) {
        self.entries.retain(|_, grant| {
            grant.read = grant.read.filter(|scope| keep(*scope));
            grant.write = grant.write.filter(|scope| keep(*scope));
            grant.read.is_some() || grant.write.is_some()
        });
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(super) fn sync_to(&self, tools: &[Box<dyn Toolset>], temp: &[OutsideRoot]) {
        let mut read_roots = Vec::new();
        let mut write_roots = Vec::new();
        for (root, grant) in &self.entries {
            if grant.read.is_some() && !read_roots.contains(root) {
                read_roots.push(root.clone());
            }
            if grant.write.is_some() && !write_roots.contains(root) {
                write_roots.push(root.clone());
            }
        }
        for item in temp {
            match item {
                OutsideRoot::Read(root) if !read_roots.contains(root) => {
                    read_roots.push(root.clone());
                }
                OutsideRoot::Write(root) if !write_roots.contains(root) => {
                    write_roots.push(root.clone());
                }
                _ => {}
            }
        }
        for tool in tools {
            tool.replace_extra_path_roots(&read_roots, &write_roots);
        }
    }
}

#[derive(Debug)]
enum Authorization {
    Allowed,
    AllowedOnce(OutsideRoot),
    Refused(String),
    Cancelled,
}

const LSP_DIAGNOSTICS_TOOL: &str = "lsp-get_diagnostics";
const LSP_DIAGNOSTICS_TIMEOUT: Duration = Duration::from_secs(5);
const LSP_DIAGNOSTICS_MAX_BYTES: usize = 4096;
const SHELL_TOOL: &str = "code-shell";

fn shell_command_raw(args: &str) -> Option<String> {
    let value = serde_json::from_str::<serde_json::Value>(args).ok()?;
    value
        .get("command")
        .or_else(|| value.get("cmd"))
        .and_then(serde_json::Value::as_str)
        .map(|cmd| cmd.trim().to_string())
        .filter(|cmd| !cmd.is_empty())
}

fn shell_command_text(args: &str) -> String {
    let command = shell_command_raw(args).unwrap_or_else(|| args.to_string());
    let mut text: String = command.chars().take(500).collect();
    if command.chars().count() > 500 {
        text.push('…');
    }
    text
}

fn with_sandbox_hint(mut run: ToolRun, hint: &str) -> ToolRun {
    run.observation.hint = Some(hint.to_string());
    if let ToolOutput::Text(text) | ToolOutput::Fail(text) = &mut run.output {
        text.push_str("\nHint: ");
        text.push_str(hint);
    }
    run
}

pub(super) struct StepChannel<'a> {
    pub(super) event_tx: &'a mpsc::UnboundedSender<AgentEvent>,
    pub(super) cancel: &'a CancellationToken,
    pub(super) inbox: Option<&'a mut mpsc::UnboundedReceiver<AgentCommand>>,
}

struct ToolCallEnv<'a> {
    tools: &'a [Box<dyn Toolset>],
    timeout_ms: Option<u64>,
    max_retries: usize,
    clock: &'a mut TurnClock,
}

async fn request_sandbox_escape(
    ctx: &mut DecisionCtx<'_>,
    fn_name: &str,
    args: &str,
    run: ToolRun,
    turn_id: &TurnId,
    channel: StepChannel<'_>,
    env: ToolCallEnv<'_>,
) -> (ToolRun, Option<GrantScope>) {
    let ToolCallEnv {
        tools,
        timeout_ms,
        max_retries,
        clock,
    } = env;
    let StepChannel {
        event_tx,
        cancel,
        inbox,
    } = channel;
    let mut inbox = inbox;
    if inbox.is_none() {
        return (run, None);
    }
    let Some(harness) = ctx.harness.as_ref() else {
        return (run, None);
    };
    if harness.policy.mode() == ApprovalMode::Plan {
        return (run, None);
    }

    let request_id = RequestId::new();
    let request = ApprovalRequest {
        request_id: request_id.clone(),
        turn_id: turn_id.clone(),
        kind: ApprovalKind::SandboxEscape,
        preview: ApprovalPreview {
            title: "Run outside the OS sandbox".to_string(),
            detail: format!(
                "command: {}\nblocked: {}\nAccept runs this command once. Turn and session grants also let this exact command run without the sandbox later.",
                shell_command_text(args),
                run.observation
                    .stderr
                    .lines()
                    .next()
                    .unwrap_or("write access denied")
            ),
        },
        effect: Some(EffectClass::External),
    };
    let _ = event_tx.send(AgentEvent::ApprovalRequested {
        request: request.clone(),
    });
    if let Some(harness) = ctx.harness.as_ref() {
        let _ = harness
            .session
            .append(SessionEvent::ApprovalRequested {
                request_id: request_id.clone(),
                kind: request.kind,
                preview: request.preview.clone(),
            })
            .await;
    }

    if let Some(tracker) = ctx.turn_activity.as_mut() {
        tracker.enter(
            TurnPhase::WaitingApproval,
            Some(fn_name.to_string()),
            event_tx,
        );
    }
    let outcome = ctx
        .await_decision(&request_id, event_tx, cancel, inbox.as_deref_mut(), clock)
        .await;

    match outcome.decision {
        ApprovalDecision::Accept | ApprovalDecision::AcceptForSession => {
            if let Some(tracker) = ctx.turn_activity.as_mut() {
                tracker.enter(TurnPhase::RunningTools, Some(fn_name.to_string()), event_tx);
            }
            let rerun = run_with_bridge(
                ctx,
                event_tx,
                cancel,
                inbox,
                clock,
                run_tool_from(
                    tools,
                    ToolRunLimits {
                        timeout_ms,
                        max_retries,
                    },
                    fn_name,
                    args,
                    EffectClass::Execute,
                    true,
                    cancel,
                ),
            )
            .await
            .unwrap_or_else(|()| Ok(tool_budget_exceeded(clock.max_secs)));
            match rerun {
                Ok(rerun) => (rerun, outcome.scope),
                Err(_) => (run, outcome.scope),
            }
        }
        ApprovalDecision::Decline => (
            with_sandbox_hint(run, "the user declined the sandbox escape"),
            None,
        ),
        ApprovalDecision::DeclineWithReason(reason) => (
            with_sandbox_hint(
                run,
                &format!("the user declined the sandbox escape: {reason}"),
            ),
            None,
        ),
        ApprovalDecision::Cancel => {
            cancel.cancel();
            (run, None)
        }
    }
}

pub(super) async fn collect_post_edit_diagnostics(
    tools: &[Box<dyn Toolset>],
    path: &str,
) -> Option<String> {
    let tool = tools
        .iter()
        .find(|tool| tool.contain(LSP_DIAGNOSTICS_TOOL))?;
    let args = serde_json::json!({ "path": path }).to_string();
    let run = tokio::time::timeout(
        LSP_DIAGNOSTICS_TIMEOUT,
        tool.invoke_structured(LSP_DIAGNOSTICS_TOOL, &args),
    )
    .await
    .ok()?
    .ok()?;
    let ToolOutput::Text(text) = run.output else {
        return None;
    };
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let end = floor_char_boundary(text, LSP_DIAGNOSTICS_MAX_BYTES);
    Some(crate::screen::screen_untrusted_text(
        "lsp_diagnostics",
        &text[..end],
    ))
}

const POST_EDIT_DIAGNOSTIC_TOOLS: [&str; 2] = ["code-edit_file", "code-write_file"];

fn should_collect_post_edit_diagnostics(
    enabled: bool,
    status: ItemStatus,
    tool_name: &str,
    path: Option<&str>,
    policy_allowed: bool,
) -> bool {
    enabled
        && status == ItemStatus::Succeeded
        && POST_EDIT_DIAGNOSTIC_TOOLS.contains(&tool_name)
        && path.is_some()
        && policy_allowed
}

#[cfg(test)]
mod post_edit_diagnostics_tests {
    use super::should_collect_post_edit_diagnostics;
    use crate::events::ItemStatus;

    #[test]
    fn collects_after_a_policy_allowed_edit() {
        assert!(should_collect_post_edit_diagnostics(
            true,
            ItemStatus::Succeeded,
            "code-edit_file",
            Some("src/lib.rs"),
            true
        ));
        assert!(should_collect_post_edit_diagnostics(
            true,
            ItemStatus::Succeeded,
            "code-write_file",
            Some("src/lib.rs"),
            true
        ));
    }

    #[test]
    fn skips_when_the_setting_is_disabled() {
        assert!(!should_collect_post_edit_diagnostics(
            false,
            ItemStatus::Succeeded,
            "code-edit_file",
            Some("src/lib.rs"),
            true
        ));
    }

    #[test]
    fn skips_when_the_tool_did_not_succeed() {
        for status in [
            ItemStatus::Proposed,
            ItemStatus::Pending,
            ItemStatus::InProgress,
            ItemStatus::Failed,
            ItemStatus::Stopped,
            ItemStatus::Denied,
            ItemStatus::Cancelled,
        ] {
            assert!(!should_collect_post_edit_diagnostics(
                true,
                status,
                "code-edit_file",
                Some("src/lib.rs"),
                true
            ));
        }
    }

    #[test]
    fn skips_tools_that_do_not_write_files() {
        assert!(!should_collect_post_edit_diagnostics(
            true,
            ItemStatus::Succeeded,
            "code-read_file",
            Some("src/lib.rs"),
            true
        ));
    }

    #[test]
    fn skips_when_the_call_has_no_path() {
        assert!(!should_collect_post_edit_diagnostics(
            true,
            ItemStatus::Succeeded,
            "code-edit_file",
            None,
            true
        ));
    }

    #[test]
    fn skips_when_policy_denies_the_read() {
        assert!(!should_collect_post_edit_diagnostics(
            true,
            ItemStatus::Succeeded,
            "code-edit_file",
            Some("src/lib.rs"),
            false
        ));
    }
}

pub(super) struct ApprovalOutcome {
    pub(super) decision: ApprovalDecision,
    pub(super) scope: Option<GrantScope>,
}

impl ApprovalOutcome {
    fn new(decision: ApprovalDecision, scope: Option<GrantScope>) -> Self {
        let scope = effective_scope(&decision, scope);
        Self { decision, scope }
    }
}

fn effective_scope(decision: &ApprovalDecision, scope: Option<GrantScope>) -> Option<GrantScope> {
    match decision {
        ApprovalDecision::AcceptForSession => Some(GrantScope::Session),
        ApprovalDecision::Accept => scope,
        ApprovalDecision::Decline
        | ApprovalDecision::DeclineWithReason(_)
        | ApprovalDecision::Cancel => None,
    }
}

enum CallOutcome {
    Run(ToolRun),
    Failed(anyhow::Error),
}

struct CallPlan {
    tool_call: ToolCall,
    args: String,
    effect: EffectClass,
    item_id: ItemId,
    authorization: Authorization,
    outcome: Option<CallOutcome>,
}

impl CallPlan {
    fn authorized(&self) -> bool {
        matches!(
            self.authorization,
            Authorization::Allowed | Authorization::AllowedOnce(_)
        )
    }

    fn oneshot_outside(&self) -> Option<&OutsideRoot> {
        match &self.authorization {
            Authorization::AllowedOnce(root) => Some(root),
            _ => None,
        }
    }
}

pub(super) struct StepExecutionSummary {
    pub(super) stop_reason: Option<String>,
    pub(super) had_mutating_call: bool,
    pub(super) succeeded_mutating_delegation: bool,
    pub(super) succeeded_non_file_action: bool,
    pub(super) attempted_file_edit: bool,
    pub(super) attempted_execute_or_external: bool,
}

impl MultiTurnAgent {
    pub(super) async fn execute_tool_calls(
        &mut self,
        tool_calls: &[ToolCall],
        turn_id: &TurnId,
        step_index: usize,
        channel: StepChannel<'_>,
        clock: &mut TurnClock,
    ) -> Result<StepExecutionSummary, TurnError> {
        let StepChannel {
            event_tx,
            cancel,
            inbox,
        } = channel;
        let mut inbox = inbox;
        self.file_changes_this_step = 0;
        self.read_tracker.begin_step();
        let mut plans: Vec<CallPlan> = Vec::with_capacity(tool_calls.len());

        for tc in tool_calls {
            if cancel.is_cancelled() {
                return Ok(StepExecutionSummary {
                    stop_reason: None,
                    had_mutating_call: false,
                    succeeded_mutating_delegation: false,
                    succeeded_non_file_action: false,
                    attempted_file_edit: false,
                    attempted_execute_or_external: false,
                });
            }

            let normalized_args = normalized_tool_args(&tc.fn_arguments);
            let args_str = coerce_tool_args(&self.tools, &tc.fn_name, &normalized_args);
            let effect = self
                .tools
                .iter()
                .find(|tool| tool.contain(&tc.fn_name))
                .map(|tool| tool.effect_of_call(&tc.fn_name, &args_str))
                .unwrap_or(EffectClass::Read);
            let item_id = ItemId::new();

            let _ = event_tx.send(AgentEvent::ItemStarted {
                item: tool_call_item(&item_id, tc, &args_str, effect, ItemStatus::Proposed, None),
            });

            let call_id = CallId::from_raw(tc.call_id.clone());
            self.log_event(
                event_tx,
                SessionEvent::ToolCall {
                    call_id,
                    name: tc.fn_name.clone(),
                    args: args_str.clone(),
                },
            )
            .await;

            let authorization = if self.harness.is_some() {
                let spec = self
                    .tools
                    .iter()
                    .find(|tool| tool.contain(&tc.fn_name))
                    .and_then(|tool| tool.permission_spec(&tc.fn_name));
                let resource = self
                    .tools
                    .iter()
                    .find(|tool| tool.contain(&tc.fn_name))
                    .and_then(|tool| tool.permission_resource(&tc.fn_name, &args_str));
                let check = permission_check(&tc.fn_name, &args_str, effect, spec, resource);
                self.authorize(
                    &check,
                    &args_str,
                    &item_id,
                    turn_id,
                    StepChannel {
                        event_tx,
                        cancel,
                        inbox: inbox.as_deref_mut(),
                    },
                    clock,
                )
                .await
            } else {
                Authorization::Allowed
            };

            if matches!(
                authorization,
                Authorization::Allowed | Authorization::AllowedOnce(_)
            ) {
                let _ = event_tx.send(AgentEvent::ItemDelta {
                    item_id: item_id.clone(),
                    delta: ItemDelta::StatusChanged(ItemStatus::InProgress),
                });
            }

            plans.push(CallPlan {
                tool_call: tc.clone(),
                args: args_str,
                effect,
                item_id,
                authorization,
                outcome: None,
            });
        }

        let authorized_count = plans.iter().filter(|plan| plan.authorized()).count();
        if let Some(tracker) = &mut self.turn_activity {
            tracker.record_tool_calls(authorized_count);
        }

        let questions_registered = self.tools.iter().any(|tool| tool.contain(QUESTION_TOOL));
        for plan in plans.iter_mut() {
            if questions_registered && plan.authorized() && plan.tool_call.fn_name == QUESTION_TOOL
            {
                let run = self
                    .ask_questions(
                        &plan.tool_call,
                        turn_id,
                        event_tx,
                        cancel,
                        inbox.as_deref_mut(),
                        clock,
                    )
                    .await;
                plan.outcome = Some(CallOutcome::Run(run));
            }
        }

        let workspace_registered = self
            .tools
            .iter()
            .any(|tool| tool.contain(WORKSPACE_CD_TOOL));
        for plan in plans.iter_mut() {
            if workspace_registered
                && plan.authorized()
                && plan.tool_call.fn_name == WORKSPACE_CD_TOOL
            {
                let run = self
                    .change_workspace(&plan.args, turn_id, event_tx, cancel, inbox.as_deref_mut())
                    .await;
                plan.outcome = Some(CallOutcome::Run(run));
            }
        }

        let (workspace, snapshots) = match self.harness.as_ref() {
            Some(harness) => (
                Some(harness.policy.workspace_root().to_path_buf()),
                harness.session.snapshot_store(),
            ),
            None => (None, None),
        };

        if let Some(workspace) = workspace.as_deref() {
            for plan in plans.iter().filter(|plan| plan.authorized()) {
                let tool_plan = ToolPlan {
                    turn_id,
                    step_index,
                    tool_name: &plan.tool_call.fn_name,
                    call_id: &plan.tool_call.call_id,
                    args: &plan.args,
                    effect: plan.effect,
                };
                let context = ToolContext {
                    workspace,
                    snapshots: snapshots.as_ref(),
                };
                for event in self.run_before_tool(&tool_plan, &context).await {
                    self.log_event(event_tx, event).await;
                }
            }
        }

        let tools = &self.tools;
        let outside_grants = &self.outside_grants;
        let timeout_ms = self
            .harness
            .as_ref()
            .map(|harness| harness.config.tool_timeout_ms);
        let max_retries = self.config.max_retries;
        let mut ctx = DecisionCtx {
            harness: &mut self.harness,
            tools: &self.tools,
            hooks: &mut self.hooks,
            pending_steers: &mut self.pending_steers,
            pending_compact: &mut self.pending_compact,
            projection_overrides: &mut self.projection_overrides,
            chat_history: &mut self.chat_history,
            model: &mut self.model,
            shared_model: &self.shared_model,
            cumulative_usage: &mut self.cumulative_usage,
            cumulative_cost_usd: &mut self.cumulative_cost_usd,
            shared_used_tokens: self.token_counter.used().clone(),
            turn_activity: &mut self.turn_activity,
        };
        let mut halted = false;
        let mut cursor = 0;
        let mut pending_escapes: Vec<(String, GrantScope)> = Vec::new();

        while cursor < plans.len() && !halted {
            if cancel.is_cancelled() {
                break;
            }

            if plans[cursor].outcome.is_some() {
                cursor += 1;
                continue;
            }

            if !plans[cursor].authorized() || plans[cursor].effect != EffectClass::Read {
                if plans[cursor].authorized() {
                    let fn_name = plans[cursor].tool_call.fn_name.clone();
                    let args = plans[cursor].args.clone();
                    let effect = plans[cursor].effect;
                    let cmd_key = (fn_name == SHELL_TOOL)
                        .then(|| shell_command_raw(&args))
                        .flatten();
                    let unsandboxed = cmd_key.as_deref().is_some_and(|cmd| {
                        self.sandbox_escape_grants.contains_key(cmd)
                            || pending_escapes.iter().any(|(granted, _)| granted == cmd)
                    });
                    if let Some(tracker) = ctx.turn_activity.as_mut() {
                        tracker.enter(TurnPhase::RunningTools, Some(fn_name.clone()), event_tx);
                    }
                    let temp_outside = plans[cursor].oneshot_outside().cloned();
                    if let Some(ref root) = temp_outside {
                        outside_grants.sync_to(tools, std::slice::from_ref(root));
                    }
                    let result = {
                        run_with_bridge(
                            &mut ctx,
                            event_tx,
                            cancel,
                            inbox.as_deref_mut(),
                            clock,
                            run_tool_from(
                                tools,
                                ToolRunLimits {
                                    timeout_ms,
                                    max_retries,
                                },
                                &fn_name,
                                &args,
                                effect,
                                unsandboxed,
                                cancel,
                            ),
                        )
                        .await
                        .unwrap_or_else(|()| Ok(tool_budget_exceeded(clock.max_secs)))
                    };
                    let result = match result {
                        Ok(run) if fn_name == SHELL_TOOL && run.observation.sandbox_denied() => {
                            let (run, scope) = request_sandbox_escape(
                                &mut ctx,
                                &fn_name,
                                &args,
                                run,
                                turn_id,
                                StepChannel {
                                    event_tx,
                                    cancel,
                                    inbox: inbox.as_deref_mut(),
                                },
                                ToolCallEnv {
                                    tools,
                                    timeout_ms,
                                    max_retries,
                                    clock,
                                },
                            )
                            .await;
                            if let (Some(cmd), Some(scope)) = (cmd_key, scope) {
                                pending_escapes.push((cmd, scope));
                            }
                            Ok(run)
                        }
                        other => other,
                    };
                    if temp_outside.is_some() {
                        outside_grants.sync_to(tools, &[]);
                    }
                    halted =
                        matches!(&result, Ok(run) if matches!(run.output, ToolOutput::Stop(_)));
                    plans[cursor].outcome = Some(match result {
                        Ok(run) => CallOutcome::Run(run),
                        Err(error) => CallOutcome::Failed(error),
                    });
                }
                cursor += 1;
                continue;
            }

            let mut end = cursor;
            while end < plans.len()
                && plans[end].outcome.is_none()
                && plans[end].authorized()
                && plans[end].effect == EffectClass::Read
            {
                end += 1;
            }

            let count = end - cursor;
            let batch_detail = if count <= 1 {
                plans[cursor].tool_call.fn_name.clone()
            } else {
                format!("{} (+{})", plans[cursor].tool_call.fn_name, count - 1)
            };
            if let Some(tracker) = ctx.turn_activity.as_mut() {
                tracker.enter(TurnPhase::RunningTools, Some(batch_detail), event_tx);
            }
            let temp_reads: Vec<OutsideRoot> = plans[cursor..end]
                .iter()
                .filter_map(|plan| plan.oneshot_outside().cloned())
                .collect();
            if !temp_reads.is_empty() {
                outside_grants.sync_to(tools, &temp_reads);
            }
            let results = {
                let reads = (cursor..end).map(|index| {
                    let fn_name = &plans[index].tool_call.fn_name;
                    let args = &plans[index].args;
                    async move {
                        let result = run_tool_from(
                            tools,
                            ToolRunLimits {
                                timeout_ms,
                                max_retries,
                            },
                            fn_name,
                            args,
                            EffectClass::Read,
                            false,
                            cancel,
                        )
                        .await;
                        (index, result)
                    }
                });
                run_with_bridge(
                    &mut ctx,
                    event_tx,
                    cancel,
                    inbox.as_deref_mut(),
                    clock,
                    join_all(reads),
                )
                .await
            };
            if !temp_reads.is_empty() {
                outside_grants.sync_to(tools, &[]);
            }
            let results = match results {
                Ok(results) => results,
                Err(()) => {
                    let timeout = tool_budget_exceeded(clock.max_secs);
                    for plan in plans.iter_mut().take(end).skip(cursor) {
                        plan.outcome = Some(CallOutcome::Run(timeout.clone()));
                    }
                    cursor = end;
                    continue;
                }
            };
            for (index, result) in results {
                halted = halted
                    || matches!(&result, Ok(run) if matches!(run.output, ToolOutput::Stop(_)));
                plans[index].outcome = Some(match result {
                    Ok(run) => CallOutcome::Run(run),
                    Err(error) => CallOutcome::Failed(error),
                });
            }
            cursor = end;
        }

        for (cmd, scope) in pending_escapes {
            let entry = self.sandbox_escape_grants.entry(cmd).or_insert(scope);
            if scope == GrantScope::Session {
                *entry = GrantScope::Session;
            }
        }

        let mut stop_reason: Option<String> = None;
        let mut had_mutating_call = false;
        let mut succeeded_mutating_delegation = false;
        let mut succeeded_non_file_action = false;
        let mut attempted_file_edit = false;
        let mut attempted_execute_or_external = false;
        let mut batch_notes: Vec<String> = Vec::new();
        let mut step_any_failure = false;
        let mut step_any_success = false;
        let mut step_last_failure: Option<(String, String)> = None;

        for plan in plans.iter_mut() {
            let call_id = CallId::from_raw(plan.tool_call.call_id.clone());
            let tool_call = plan.tool_call.clone();
            let args_str = plan.args.clone();
            let effect = plan.effect;
            let item_id = plan.item_id.clone();

            let (status, item_output, model_text, observation, run, failure) = match &plan
                .authorization
            {
                Authorization::Cancelled => {
                    let observation = ToolObservation::refused("approval cancelled");
                    let text = observation.render();
                    (
                        ItemStatus::Cancelled,
                        text.clone(),
                        text,
                        observation,
                        None,
                        None,
                    )
                }
                Authorization::Refused(reason) => {
                    let observation = ToolObservation::refused(reason.clone());
                    let text = observation.render();
                    (
                        ItemStatus::Denied,
                        text.clone(),
                        text.clone(),
                        observation,
                        None,
                        Some(text),
                    )
                }
                Authorization::Allowed | Authorization::AllowedOnce(_)
                    if stop_reason.is_some() && plan.outcome.is_none() =>
                {
                    let observation = ToolObservation::error(NOT_EXECUTED_STOPPED);
                    let text = observation.render();
                    (
                        ItemStatus::Cancelled,
                        text.clone(),
                        text,
                        observation,
                        None,
                        None,
                    )
                }
                Authorization::Allowed | Authorization::AllowedOnce(_) => match plan.outcome.take()
                {
                    Some(CallOutcome::Run(mut run)) => {
                        let secrets = self.current_secret_values();
                        redact_run_with_secrets(&mut run, &secrets);
                        crate::screen::screen_run(&mut run);
                        run.observation = self
                            .spill_observation(
                                &tool_call.fn_name,
                                run.observation,
                                &call_id,
                                event_tx,
                            )
                            .await;
                        let observation = run.observation.clone();
                        let mut failure = None;
                        let (status, item_output, model_text) = match &run.output {
                            ToolOutput::Text(_) => (
                                ItemStatus::Succeeded,
                                observation.stdout.clone(),
                                observation.stdout.clone(),
                            ),
                            ToolOutput::Fail(text) => {
                                failure = Some(text.clone());
                                (
                                    ItemStatus::Failed,
                                    text.clone(),
                                    format!("Tool failed: {text}"),
                                )
                            }
                            ToolOutput::Stop(_) => (
                                ItemStatus::Stopped,
                                observation.stdout.clone(),
                                observation.stdout.clone(),
                            ),
                        };
                        if matches!(run.output, ToolOutput::Stop(_)) {
                            stop_reason = Some(observation.stdout.clone());
                        }
                        (
                            status,
                            item_output,
                            model_text,
                            observation,
                            Some(run),
                            failure,
                        )
                    }
                    Some(CallOutcome::Failed(error)) => {
                        let secrets = self.current_secret_values();
                        let redacted =
                            redact_text_with_secrets(&format!("Tool error: {error:#}"), &secrets);
                        let text = crate::screen::screen_untrusted_text("tool_output", &redacted);
                        (
                            ItemStatus::Failed,
                            text.clone(),
                            text.clone(),
                            ToolObservation::error(text.clone()),
                            None,
                            Some(text),
                        )
                    }
                    None => {
                        let observation = ToolObservation::error(NOT_EXECUTED_STOPPED);
                        let text = observation.render();
                        (
                            ItemStatus::Cancelled,
                            text.clone(),
                            text,
                            observation,
                            None,
                            None,
                        )
                    }
                },
            };

            let outcome = ToolOutcome {
                turn_id: turn_id.clone(),
                step_index,
                tool_name: tool_call.fn_name.clone(),
                call_id: tool_call.call_id.clone(),
                status,
                observation: observation.clone(),
            };
            batch_notes.extend(self.run_after_tool(&outcome));

            let hook_event = if matches!(status, ItemStatus::Succeeded | ItemStatus::Stopped) {
                HookEvent::PostToolUse
            } else {
                HookEvent::PostToolUseFailure
            };
            let report = self
                .run_hook(
                    hook_event,
                    HookArgs {
                        turn_id: Some(turn_id),
                        tool_name: Some(&tool_call.fn_name),
                        tool_input: Some(&args_str),
                        tool_output: Some(&item_output),
                        ..HookArgs::default()
                    },
                    event_tx,
                )
                .await;
            if matches!(
                report.decision,
                crate::hooks::HookDecision::Deny | crate::hooks::HookDecision::Block
            ) {
                batch_notes.push(report.reason().unwrap_or("blocked by hook").to_string());
            }

            let repair_hint = argument_repair_hint(&self.tools, &tool_call.fn_name, &observation);
            self.log_event(
                event_tx,
                SessionEvent::ToolResult {
                    call_id,
                    output: observation,
                },
            )
            .await;

            if let Some(hint) = repair_hint {
                batch_notes.push(hint);
            }

            if effect == EffectClass::Read && matches!(status, ItemStatus::Succeeded) {
                match self
                    .note_repeated_read(&tool_call.fn_name, &args_str, event_tx)
                    .await
                {
                    ReadSignal::None => {}
                    ReadSignal::Diagnostic => batch_notes.push(REPEATED_READ_NOTICE.to_string()),
                    ReadSignal::Fail => {
                        let detail = crate::tool_args::tool_target_preview(&args_str)
                            .map(|target| format!("{} ({target})", tool_call.fn_name))
                            .unwrap_or_else(|| tool_call.fn_name.clone());
                        self.emit_circuit_breaker(
                            event_tx,
                            BreakerKind::RepeatedRead,
                            BreakerAction::TurnFailed,
                            Some(detail),
                        )
                        .await;
                        return Err(TurnError::loop_detected(anyhow!(
                            "loop detected: repeated identical read ({})",
                            tool_call.fn_name
                        )));
                    }
                }
            }

            if self.post_edit_diagnostics
                && matches!(status, ItemStatus::Succeeded)
                && POST_EDIT_DIAGNOSTIC_TOOLS.contains(&tool_call.fn_name.as_str())
                && let Some(path) = crate::tool_args::tool_write_path(&args_str)
                && should_collect_post_edit_diagnostics(
                    self.post_edit_diagnostics,
                    status,
                    &tool_call.fn_name,
                    Some(&path),
                    self.diagnostics_allowed(&path),
                )
                && let Some(text) = collect_post_edit_diagnostics(&self.tools, &path).await
            {
                batch_notes.push(format!("diagnostics for {path}:\n{text}"));
            }

            let response = ToolResponse::from_tool_call(&tool_call, model_text.clone())
                .with_fn_name(&tool_call.fn_name);
            self.chat_history.push(ChatMessage::from(response));

            let _ = event_tx.send(AgentEvent::ItemCompleted {
                item: tool_call_item(
                    &item_id,
                    &tool_call,
                    &args_str,
                    effect,
                    status,
                    Some(item_output),
                ),
            });

            if let Some(run) = run
                && !run.file_changes.is_empty()
            {
                let real_changes = run
                    .file_changes
                    .iter()
                    .filter(|diff| !diff.unified_diff.is_empty())
                    .count();
                self.file_changes_this_step =
                    self.file_changes_this_step.saturating_add(real_changes);
                let status = if matches!(run.output, ToolOutput::Text(_)) {
                    ItemStatus::Succeeded
                } else {
                    ItemStatus::Failed
                };
                let change_id = ItemId::new();
                let _ = event_tx.send(AgentEvent::ItemStarted {
                    item: SessionItem::FileChange {
                        id: change_id.clone(),
                        changes: run.file_changes.clone(),
                        status: ItemStatus::InProgress,
                    },
                });
                let _ = event_tx.send(AgentEvent::ItemCompleted {
                    item: SessionItem::FileChange {
                        id: change_id,
                        changes: run.file_changes,
                        status,
                    },
                });
            }

            let call_succeeded = matches!(status, ItemStatus::Succeeded | ItemStatus::Stopped);
            if plan.authorized() && effect != EffectClass::Read {
                had_mutating_call = true;
            }
            if matches!(tool_call.fn_name.as_str(), "subagent-run" | "acp-run") {
                if plan.authorized() && call_succeeded && effect != EffectClass::Read {
                    succeeded_mutating_delegation = true;
                }
            } else if matches!(
                tool_call.fn_name.as_str(),
                "code-edit_file" | "code-write_file"
            ) {
                if plan.authorized() {
                    attempted_file_edit = true;
                }
            } else if matches!(effect, EffectClass::Write | EffectClass::External)
                && plan.authorized()
                && call_succeeded
            {
                succeeded_non_file_action = true;
            } else if matches!(effect, EffectClass::Execute | EffectClass::External)
                && plan.authorized()
                && !call_succeeded
            {
                attempted_execute_or_external = true;
            }

            if plan.authorized()
                && let Some(content) = self.scoped_instructions(&args_str).await
            {
                batch_notes.push(content);
            }

            if self.harness.is_some() {
                match &failure {
                    Some(failure) => {
                        step_any_failure = true;
                        step_last_failure = Some((tool_call.fn_name.clone(), failure.clone()));
                        match self.failure_tracker.record_failure(
                            &tool_call.fn_name,
                            &args_str,
                            failure,
                        ) {
                            BreakerSignal::None => {}
                            BreakerSignal::InjectDiagnostic(reason) => {
                                self.emit_circuit_breaker(
                                    event_tx,
                                    reason.kind(),
                                    BreakerAction::DiagnosticInjected,
                                    Some(tool_call.fn_name.clone()),
                                )
                                .await;
                                let notice = match reason {
                                    DiagnosticReason::Identical => format!(
                                        "tool {} failed identically 3 times with {failure}; \
                                         stop retrying the same call; try a different approach \
                                         or end the turn",
                                        tool_call.fn_name
                                    ),
                                    DiagnosticReason::SameToolError(count) => format!(
                                        "tool {} failed {count} times in a row with {failure}; \
                                         stop retrying similar failing calls; inspect the target or \
                                         end the turn",
                                        tool_call.fn_name
                                    ),
                                    DiagnosticReason::ConsecutiveFailingSteps(count) => format!(
                                        "{count} consecutive steps failed all tool calls \
                                         (latest: {} with {failure}); stop retrying and diagnose \
                                         the blocker or end the turn",
                                        tool_call.fn_name
                                    ),
                                };
                                batch_notes.push(notice);
                            }
                            BreakerSignal::FailTurn(kind) => {
                                self.emit_circuit_breaker(
                                    event_tx,
                                    kind,
                                    BreakerAction::TurnFailed,
                                    Some(tool_call.fn_name.clone()),
                                )
                                .await;
                                let msg = match kind {
                                    BreakerKind::RepeatedToolFailure => {
                                        format!("{LOOP_DETECTED} ({})", tool_call.fn_name)
                                    }
                                    BreakerKind::RepeatedSameToolError => format!(
                                        "loop detected: repeated failing tool error ({})",
                                        tool_call.fn_name
                                    ),
                                    _ => format!(
                                        "loop detected: repeated tool failures ({})",
                                        tool_call.fn_name
                                    ),
                                };
                                return Err(TurnError::loop_detected(anyhow!(msg)));
                            }
                        }
                    }
                    None => {
                        if matches!(status, ItemStatus::Succeeded | ItemStatus::Stopped) {
                            step_any_success = true;
                            self.failure_tracker.record_success(&tool_call.fn_name);
                        }
                    }
                }
            }
        }

        if self.harness.is_some() {
            match self
                .failure_tracker
                .record_step_outcome(step_any_failure, step_any_success)
            {
                BreakerSignal::None => {}
                BreakerSignal::InjectDiagnostic(DiagnosticReason::ConsecutiveFailingSteps(
                    count,
                )) => {
                    let detail_name = step_last_failure
                        .as_ref()
                        .map(|(name, _)| format!("{count} steps (latest: {name})"))
                        .unwrap_or_else(|| format!("{count} steps"));
                    self.emit_circuit_breaker(
                        event_tx,
                        BreakerKind::RepeatedFailingSteps,
                        BreakerAction::DiagnosticInjected,
                        Some(detail_name),
                    )
                    .await;
                    let detail = match &step_last_failure {
                        Some((name, failure)) => format!(" (latest: {name} with {failure})"),
                        None => String::new(),
                    };
                    batch_notes.push(format!(
                        "{count} consecutive steps failed all tool calls{detail}; \
                         stop retrying and diagnose the blocker or end the turn"
                    ));
                }
                BreakerSignal::InjectDiagnostic(_) => {}
                BreakerSignal::FailTurn(kind) => {
                    let name = step_last_failure
                        .as_ref()
                        .map(|(name, _)| name.as_str())
                        .unwrap_or("tool");
                    self.emit_circuit_breaker(
                        event_tx,
                        kind,
                        BreakerAction::TurnFailed,
                        Some(name.to_string()),
                    )
                    .await;
                    return Err(TurnError::loop_detected(anyhow!(
                        "loop detected: consecutive failing tool steps ({name})"
                    )));
                }
            }
        }

        if !batch_notes.is_empty() {
            self.log_event(
                event_tx,
                SessionEvent::UserMessage {
                    source: InputSource::RuntimeContext,
                    content: batch_notes.into_iter().map(ContentBlock::Text).collect(),
                },
            )
            .await;
        }

        let stop_reason = if cancel.is_cancelled() {
            None
        } else {
            stop_reason
        };

        Ok(StepExecutionSummary {
            stop_reason,
            had_mutating_call,
            succeeded_mutating_delegation,
            succeeded_non_file_action,
            attempted_file_edit,
            attempted_execute_or_external,
        })
    }

    fn diagnostics_allowed(&self, path: &str) -> bool {
        let Some(harness) = self.harness.as_ref() else {
            return false;
        };
        let action = self
            .tools
            .iter()
            .find(|tool| tool.contain(LSP_DIAGNOSTICS_TOOL))
            .and_then(|tool| tool.permission_spec(LSP_DIAGNOSTICS_TOOL))
            .map_or(PermissionAction::Read, |spec| spec.action);
        let check = PermissionCheck {
            action,
            resource: path.to_string(),
            effect: EffectClass::Read,
            tool_name: LSP_DIAGNOSTICS_TOOL.to_string(),
        };
        matches!(harness.policy.decide(&check), Decision::Allow)
    }

    async fn change_workspace(
        &mut self,
        args: &str,
        turn_id: &TurnId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: &CancellationToken,
        inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
    ) -> ToolRun {
        let request = match crate::workspace::parse_workspace_cd(args) {
            Ok(request) => request,
            Err(error) => {
                return ToolRun::from_output(ToolOutput::Fail(format!(
                    "invalid workspace-cd arguments: {error}"
                )));
            }
        };
        let resolved = match request.path.canonicalize() {
            Ok(path) if path.is_dir() => path,
            Ok(_) => {
                return ToolRun::from_output(ToolOutput::Fail(format!(
                    "not a directory: {}",
                    request.path.display()
                )));
            }
            Err(error) => {
                return ToolRun::from_output(ToolOutput::Fail(format!(
                    "cannot resolve {}: {error}",
                    request.path.display()
                )));
            }
        };
        let request = crate::workspace::WorkspaceCd {
            path: resolved,
            action: request.action,
        };
        let action = if request.action == crate::workspace::WorkspaceAction::Carry {
            let prompts = crate::workspace::decision_question(&request.path);
            let request_id = RequestId::new();
            let question = QuestionRequest {
                request_id: request_id.clone(),
                turn_id: turn_id.clone(),
                questions: prompts.clone(),
            };
            let _ = event_tx.send(AgentEvent::QuestionAsked {
                request: question.clone(),
            });
            self.log_event(
                event_tx,
                SessionEvent::QuestionAsked {
                    request_id: request_id.clone(),
                    questions: prompts,
                },
            )
            .await;
            let answers = self
                .await_answer(&request_id, event_tx, cancel, inbox)
                .await;
            let _ = event_tx.send(AgentEvent::QuestionResolved {
                request_id: request_id.clone(),
            });
            self.log_event(
                event_tx,
                SessionEvent::QuestionAnswered {
                    request_id,
                    answers: answers.clone(),
                },
            )
            .await;
            match answers.as_deref().and_then(|list| list.first()) {
                Some(answer) => match crate::workspace::action_from_answer(answer) {
                    Some(action) => action,
                    None => {
                        return ToolRun::from_output(ToolOutput::Text(
                            "workspace unchanged; the user kept the current directory".to_string(),
                        ));
                    }
                },
                None => {
                    return ToolRun::from_output(ToolOutput::Text(
                        "workspace unchanged; the user cancelled".to_string(),
                    ));
                }
            }
        } else {
            request.action
        };
        ToolRun::from_output(ToolOutput::Text(crate::workspace::format_decision(
            action,
            &request.path,
        )))
    }

    async fn ask_questions(
        &mut self,
        tool_call: &ToolCall,
        turn_id: &TurnId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: &CancellationToken,
        inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
        clock: &mut TurnClock,
    ) -> ToolRun {
        if self.question_cancels >= 2 {
            return ToolRun::from_output(ToolOutput::Fail(
                "question-ask is disabled after repeated cancellations; ask in plain text or proceed with a stated assumption"
                    .to_string(),
            ));
        }
        let args = normalized_tool_args(&tool_call.fn_arguments);
        let questions = match parse_questions(&args) {
            Ok(questions) => questions,
            Err(error) => {
                return ToolRun::from_output(ToolOutput::Fail(format!(
                    "invalid question arguments: {error}"
                )));
            }
        };
        let request_id = RequestId::new();
        let request = QuestionRequest {
            request_id: request_id.clone(),
            turn_id: turn_id.clone(),
            questions: questions.clone(),
        };
        let _ = event_tx.send(AgentEvent::QuestionAsked {
            request: request.clone(),
        });
        self.log_event(
            event_tx,
            SessionEvent::QuestionAsked {
                request_id: request_id.clone(),
                questions,
            },
        )
        .await;

        self.enter_activity_phase(
            TurnPhase::WaitingQuestion,
            Some(QUESTION_TOOL.to_string()),
            event_tx,
        );
        let waiting_since = Instant::now();
        let answers = self
            .await_answer(&request_id, event_tx, cancel, inbox)
            .await;
        clock.pause(waiting_since.elapsed());

        let _ = event_tx.send(AgentEvent::QuestionResolved {
            request_id: request_id.clone(),
        });
        self.log_event(
            event_tx,
            SessionEvent::QuestionAnswered {
                request_id,
                answers: answers.clone(),
            },
        )
        .await;

        match answers {
            Some(answers) => {
                self.question_cancels = 0;
                ToolRun::from_output(ToolOutput::Text(format_answers(&answers)))
            }
            None => {
                self.question_cancels += 1;
                ToolRun::from_output(ToolOutput::Fail(
                    "question cancelled by the user".to_string(),
                ))
            }
        }
    }

    async fn authorize(
        &mut self,
        check: &PermissionCheck,
        args: &str,
        item_id: &ItemId,
        turn_id: &TurnId,
        channel: StepChannel<'_>,
        clock: &mut TurnClock,
    ) -> Authorization {
        let StepChannel {
            event_tx,
            cancel,
            inbox,
        } = channel;
        let outside = self
            .tools
            .iter()
            .find(|tool| tool.contain(&check.tool_name))
            .and_then(|tool| tool.permission_spec(&check.tool_name))
            .filter(|spec| {
                matches!(
                    spec.action,
                    meerai_core::PermissionAction::Read | meerai_core::PermissionAction::Edit
                )
            })
            .and(self.harness.as_ref())
            .and_then(|harness| {
                outside_workspace(
                    &harness.policy.workspace_roots_for(check.action),
                    &check.resource,
                )
            });
        let outside = outside.as_deref();

        let (mode, matched, mut decision, ext_effect) = {
            let Some(harness) = self.harness.as_ref() else {
                return Authorization::Allowed;
            };
            let mode = harness.policy.mode();
            let matched = harness.policy.matched_effect(check);
            let ext_effect =
                outside.and_then(|path| harness.policy.external_directory_effect(path));
            (mode, matched, harness.policy.decide(check), ext_effect)
        };
        let plan_denies = self
            .harness
            .as_ref()
            .is_some_and(|harness| harness.policy.plan_denies(check));
        let mut denied_by_rule = !plan_denies
            && matched == Some(meerai_policy::Effect::Deny)
            && matches!(decision, Decision::Deny { .. });
        let mut denied_by_external_rule = false;

        if auto_approve_safe_shell(check, &decision, matched, mode) {
            decision = Decision::Allow;
        }
        if let Some(path) = outside {
            if !plan_denies && ext_effect == Some(meerai_policy::Effect::Deny) {
                decision = Decision::Deny {
                    reason: "denied by permission rule".to_string(),
                };
                denied_by_rule = true;
                denied_by_external_rule = true;
            } else if !matches!(decision, Decision::Deny { .. })
                && ext_effect != Some(meerai_policy::Effect::Allow)
                && !self.outside_grants.is_granted(check.action, path)
            {
                decision = Decision::Ask;
            }
        }
        let outside_forced = outside.is_some() && ext_effect != Some(meerai_policy::Effect::Allow);

        let report = self
            .run_hook(
                HookEvent::PreToolUse,
                HookArgs {
                    turn_id: Some(turn_id),
                    tool_name: Some(&check.tool_name),
                    tool_input: Some(args),
                    ..HookArgs::default()
                },
                event_tx,
            )
            .await;
        decision = apply_hook_decision(decision, matched, mode, outside_forced, &report);
        if matches!(decision, Decision::Ask) {
            let report = self
                .run_hook(
                    HookEvent::PermissionRequest,
                    HookArgs {
                        turn_id: Some(turn_id),
                        tool_name: Some(&check.tool_name),
                        tool_input: Some(args),
                        ..HookArgs::default()
                    },
                    event_tx,
                )
                .await;
            decision = apply_hook_decision(decision, matched, mode, outside_forced, &report);
        }

        if matches!(decision, Decision::Allow)
            && mode == meerai_policy::ApprovalMode::Auto
            && matched.is_none()
            && matches!(check.effect, EffectClass::Execute | EffectClass::External)
            && !self.auto_approved_notified
        {
            self.auto_approved_notified = true;
            let _ = event_tx.send(AgentEvent::AutoApproved {
                tool: check.tool_name.clone(),
                effect: check.effect,
            });
        }

        match decision {
            Decision::Allow => {
                match outside.filter(|path| !self.outside_grants.is_granted(check.action, path)) {
                    Some(path) => Authorization::AllowedOnce(OutsideRoot::for_action(
                        check.action,
                        path.to_path_buf(),
                    )),
                    None => Authorization::Allowed,
                }
            }
            Decision::Deny { reason } => {
                let message = if (denied_by_rule && outside.is_none()) || denied_by_external_rule {
                    format!(
                        "{reason}: no approval can override a deny rule for this resource; change the policy rule to allow it"
                    )
                } else {
                    reason
                };
                Authorization::Refused(message)
            }
            Decision::Ask => {
                let has_channel = inbox.is_some();
                let request_id = RequestId::new();
                let mut preview = approval_preview_for(check);
                if let Some(path) = outside {
                    preview
                        .detail
                        .push_str(&format!("\noutside workspace: {}", path.display()));
                }
                let request = ApprovalRequest {
                    request_id: request_id.clone(),
                    turn_id: turn_id.clone(),
                    kind: ApprovalKind::ToolCall,
                    preview,
                    effect: Some(check.effect),
                };
                let _ = event_tx.send(AgentEvent::ItemDelta {
                    item_id: item_id.clone(),
                    delta: ItemDelta::StatusChanged(ItemStatus::Pending),
                });
                let _ = event_tx.send(AgentEvent::ApprovalRequested {
                    request: request.clone(),
                });
                self.log_event(
                    event_tx,
                    SessionEvent::ApprovalRequested {
                        request_id: request_id.clone(),
                        kind: request.kind,
                        preview: request.preview,
                    },
                )
                .await;

                self.enter_activity_phase(
                    TurnPhase::WaitingApproval,
                    Some(check.tool_name.clone()),
                    event_tx,
                );
                let outcome = self
                    .await_decision(&request_id, event_tx, cancel, inbox, clock)
                    .await;

                match outcome.decision {
                    ApprovalDecision::Accept | ApprovalDecision::AcceptForSession => {
                        if let Some(scope) = outcome.scope
                            && let Some(harness) = &self.harness
                        {
                            harness.policy.record_grant(meerai_policy::Grant {
                                action: check.action,
                                resource: check.resource.clone(),
                                scope,
                            });
                        }
                        if let Some(path) = outside {
                            if let Some(scope) = outcome.scope {
                                self.outside_grants.grant(check.action, path, scope);
                                self.outside_grants.sync_to(&self.tools, &[]);
                                Authorization::Allowed
                            } else {
                                Authorization::AllowedOnce(OutsideRoot::for_action(
                                    check.action,
                                    path.to_path_buf(),
                                ))
                            }
                        } else {
                            Authorization::Allowed
                        }
                    }
                    ApprovalDecision::Decline => {
                        let reason = if has_channel {
                            USER_DECLINED.to_string()
                        } else {
                            NO_APPROVAL_CHANNEL.to_string()
                        };
                        Authorization::Refused(reason)
                    }
                    ApprovalDecision::DeclineWithReason(reason) => Authorization::Refused(reason),
                    ApprovalDecision::Cancel => {
                        cancel.cancel();
                        Authorization::Cancelled
                    }
                }
            }
        }
    }

    pub(super) async fn await_decision(
        &mut self,
        request_id: &RequestId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: &CancellationToken,
        inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
        clock: &mut TurnClock,
    ) -> ApprovalOutcome {
        self.decision_ctx()
            .await_decision(request_id, event_tx, cancel, inbox, clock)
            .await
    }

    pub(super) async fn await_answer(
        &mut self,
        request_id: &RequestId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: &CancellationToken,
        inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
    ) -> Option<Vec<crate::events::QuestionAnswer>> {
        self.decision_ctx()
            .await_answer(request_id, event_tx, cancel, inbox)
            .await
    }

    pub(super) async fn handle_live_command(
        &mut self,
        command: AgentCommand,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        if matches!(command, AgentCommand::InspectContext) {
            self.emit_context_updated(event_tx);
            return;
        }
        self.decision_ctx()
            .handle_live_command(command, event_tx)
            .await;
    }

    fn decision_ctx(&mut self) -> DecisionCtx<'_> {
        DecisionCtx {
            harness: &mut self.harness,
            tools: &self.tools,
            hooks: &mut self.hooks,
            pending_steers: &mut self.pending_steers,
            pending_compact: &mut self.pending_compact,
            projection_overrides: &mut self.projection_overrides,
            chat_history: &mut self.chat_history,
            model: &mut self.model,
            shared_model: &self.shared_model,
            cumulative_usage: &mut self.cumulative_usage,
            cumulative_cost_usd: &mut self.cumulative_cost_usd,
            shared_used_tokens: self.token_counter.used().clone(),
            turn_activity: &mut self.turn_activity,
        }
    }

    async fn spill_observation(
        &self,
        tool_name: &str,
        mut observation: ToolObservation,
        call_id: &CallId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) -> ToolObservation {
        let Some(harness) = &self.harness else {
            return observation;
        };
        let should_spill = self
            .tools
            .iter()
            .find(|tool| tool.contain(tool_name))
            .is_none_or(|tool| tool.should_spill_output(tool_name));
        if !should_spill {
            return observation;
        }
        let Some(blobs) = harness.session.blob_store() else {
            return observation;
        };
        let max_inline_tokens = harness.config.spill_max_inline_tokens;

        if estimate_tokens(&observation.stdout) > max_inline_tokens
            && let Some(retained) = self
                .spill_stream(
                    &observation.stdout,
                    max_inline_tokens,
                    &blobs,
                    call_id,
                    event_tx,
                )
                .await
        {
            observation.stdout = retained;
        }
        if estimate_tokens(&observation.stderr) > max_inline_tokens
            && let Some(retained) = self
                .spill_stream(
                    &observation.stderr,
                    max_inline_tokens,
                    &blobs,
                    call_id,
                    event_tx,
                )
                .await
        {
            observation.stderr = retained;
        }
        observation
    }

    async fn spill_stream(
        &self,
        text: &str,
        max_inline_tokens: u64,
        blobs: &meerai_session::BlobStore,
        call_id: &CallId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) -> Option<String> {
        let outcome = apply_spill(text, max_inline_tokens, blobs).await;
        if let Some(warning) = outcome.warning {
            self.log_event(
                event_tx,
                SessionEvent::Error {
                    code: ErrorCode::Internal,
                    message: warning,
                    retryable: false,
                },
            )
            .await;
            return None;
        }
        let blob_key = outcome.blob_key?;
        self.log_event(
            event_tx,
            SessionEvent::SpillApplied {
                call_id: call_id.clone(),
                bytes_omitted: outcome.bytes_omitted,
                blob_key,
            },
        )
        .await;
        Some(outcome.retained)
    }
}

struct DecisionCtx<'a> {
    harness: &'a mut Option<AgentHarness>,
    tools: &'a [Box<dyn Toolset>],
    hooks: &'a mut Arc<HookEngine>,
    pending_steers: &'a mut VecDeque<String>,
    pending_compact: &'a mut Option<PendingCompaction>,
    projection_overrides: &'a mut ProjectionOverrides,
    chat_history: &'a mut Vec<ChatMessage>,
    model: &'a mut String,
    shared_model: &'a Arc<std::sync::RwLock<String>>,
    cumulative_usage: &'a mut Usage,
    cumulative_cost_usd: &'a mut Option<f64>,
    shared_used_tokens: Arc<AtomicU64>,
    turn_activity: &'a mut Option<super::activity::TurnActivityTracker>,
}

impl DecisionCtx<'_> {
    async fn await_decision(
        &mut self,
        request_id: &RequestId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: &CancellationToken,
        inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
        clock: &mut TurnClock,
    ) -> ApprovalOutcome {
        let Some(receiver) = inbox else {
            self.resolve_approval(request_id, ApprovalDecision::Decline, None, event_tx)
                .await;
            return ApprovalOutcome::new(ApprovalDecision::Decline, None);
        };

        let waiting_since = Instant::now();
        loop {
            let command = tokio::select! {
                _ = cancel.cancelled() => {
                    clock.pause(waiting_since.elapsed());
                    self.resolve_approval(
                        request_id,
                        ApprovalDecision::Cancel,
                        None,
                        event_tx,
                    )
                    .await;
                    return ApprovalOutcome::new(ApprovalDecision::Cancel, None);
                }
                command = receiver.recv() => command,
            };
            let Some(command) = command else {
                clock.pause(waiting_since.elapsed());
                cancel.cancel();
                self.resolve_approval(request_id, ApprovalDecision::Cancel, None, event_tx)
                    .await;
                return ApprovalOutcome::new(ApprovalDecision::Cancel, None);
            };

            match command {
                AgentCommand::Approve {
                    request_id: id,
                    decision,
                    scope,
                } => {
                    if &id != request_id {
                        continue;
                    }
                    clock.pause(waiting_since.elapsed());
                    self.resolve_approval(request_id, decision.clone(), scope, event_tx)
                        .await;
                    return ApprovalOutcome::new(decision, scope);
                }
                AgentCommand::Cancel | AgentCommand::Quit => {
                    clock.pause(waiting_since.elapsed());
                    cancel.cancel();
                    self.resolve_approval(request_id, ApprovalDecision::Cancel, None, event_tx)
                        .await;
                    return ApprovalOutcome::new(ApprovalDecision::Cancel, None);
                }
                AgentCommand::Steer(_)
                | AgentCommand::SetPermissionMode(_)
                | AgentCommand::UpdatePolicy { .. }
                | AgentCommand::SetBudget { .. }
                | AgentCommand::Compact { .. }
                | AgentCommand::SetProjectionOverrides { .. }
                | AgentCommand::SetTurnPinned { .. }
                | AgentCommand::InspectContext
                | AgentCommand::ApplyAgent { .. }
                | AgentCommand::ApplySkill { .. }
                | AgentCommand::SetSampling { .. }
                | AgentCommand::Reload { .. }
                | AgentCommand::SetHooks(_)
                | AgentCommand::ResumeLoop => {
                    self.handle_live_command(command, event_tx).await;
                }
                AgentCommand::AnswerQuestion { .. }
                | AgentCommand::Rewind { .. }
                | AgentCommand::SubmitPrompt(_)
                | AgentCommand::SubmitPromptWithImages { .. }
                | AgentCommand::SetModel { .. }
                | AgentCommand::SetPlanUsage { .. }
                | AgentCommand::SpawnSubagent { .. }
                | AgentCommand::CancelSubagent { .. }
                | AgentCommand::Reset => {}
            }
        }
    }

    async fn await_answer(
        &mut self,
        request_id: &RequestId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: &CancellationToken,
        inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
    ) -> Option<Vec<crate::events::QuestionAnswer>> {
        let receiver = inbox?;

        loop {
            let command = tokio::select! {
                _ = cancel.cancelled() => return None,
                command = receiver.recv() => command,
            };
            let Some(command) = command else {
                cancel.cancel();
                return None;
            };

            match command {
                AgentCommand::AnswerQuestion {
                    request_id: id,
                    answers,
                } => {
                    if &id == request_id {
                        return answers;
                    }
                }
                AgentCommand::Cancel | AgentCommand::Quit => {
                    cancel.cancel();
                    return None;
                }
                AgentCommand::Approve { .. }
                | AgentCommand::Rewind { .. }
                | AgentCommand::SubmitPrompt(_)
                | AgentCommand::SubmitPromptWithImages { .. }
                | AgentCommand::SetModel { .. }
                | AgentCommand::SetPlanUsage { .. }
                | AgentCommand::SpawnSubagent { .. }
                | AgentCommand::CancelSubagent { .. }
                | AgentCommand::Reset => {}
                AgentCommand::Steer(_)
                | AgentCommand::SetPermissionMode(_)
                | AgentCommand::UpdatePolicy { .. }
                | AgentCommand::SetBudget { .. }
                | AgentCommand::Compact { .. }
                | AgentCommand::SetProjectionOverrides { .. }
                | AgentCommand::SetTurnPinned { .. }
                | AgentCommand::InspectContext
                | AgentCommand::ApplyAgent { .. }
                | AgentCommand::ApplySkill { .. }
                | AgentCommand::SetSampling { .. }
                | AgentCommand::Reload { .. }
                | AgentCommand::ResumeLoop
                | AgentCommand::SetHooks(_) => {
                    self.handle_live_command(command, event_tx).await;
                }
            }
        }
    }

    pub(super) async fn handle_live_command(
        &mut self,
        command: AgentCommand,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        match command {
            AgentCommand::Steer(text) => self.pending_steers.push_back(text),
            AgentCommand::SetPermissionMode(mode) => {
                if let Some(harness) = self.harness.as_mut() {
                    harness.policy.set_mode(mode);
                    let _ = harness.session.set_approval_mode(mode.label()).await;
                    let _ = harness
                        .session
                        .append(SessionEvent::UserMessage {
                            source: InputSource::RuntimeContext,
                            content: vec![ContentBlock::Text(format!(
                                "Approval mode changed to {}.",
                                mode.label()
                            ))],
                        })
                        .await;
                }
            }
            AgentCommand::UpdatePolicy {
                extra_workspace_roots,
                dir_rules,
                tool_rules,
                capability_allows,
                agent_rules,
            } => {
                let mut policy_read_roots = Vec::new();
                let mut policy_write_roots = Vec::new();
                if let Some(harness) = self.harness.as_ref() {
                    if !dir_rules.is_empty() {
                        if let Some(dir) = harness.session.dir() {
                            policy_read_roots.push(dir.to_path_buf());
                        }
                        for rule in &dir_rules {
                            if rule.level != meerai_policy::DirAccessLevel::None
                                && !policy_read_roots.contains(&rule.path)
                            {
                                policy_read_roots.push(rule.path.clone());
                            }
                            if rule.level == meerai_policy::DirAccessLevel::ReadWrite
                                && !policy_write_roots.contains(&rule.path)
                            {
                                policy_write_roots.push(rule.path.clone());
                            }
                        }
                    } else {
                        let ws = harness.policy.workspace_root().to_path_buf();
                        policy_read_roots.push(ws.clone());
                        policy_write_roots.push(ws);
                        if let Some(dir) = harness.session.dir()
                            && !policy_read_roots.contains(&dir.to_path_buf())
                        {
                            policy_read_roots.push(dir.to_path_buf());
                        }
                        for root in &extra_workspace_roots {
                            if !policy_read_roots.contains(root) {
                                policy_read_roots.push(root.clone());
                            }
                            if !policy_write_roots.contains(root) {
                                policy_write_roots.push(root.clone());
                            }
                        }
                    }
                }
                for tool in self.tools {
                    tool.replace_policy_path_roots(&policy_read_roots, &policy_write_roots);
                }
                if let Some(harness) = self.harness.as_mut() {
                    harness.policy.update_live_policy(
                        extra_workspace_roots,
                        dir_rules,
                        tool_rules,
                        capability_allows,
                        agent_rules,
                    );
                }
            }
            AgentCommand::SetBudget {
                max_session_tokens,
                max_cost_usd,
            } => {
                let mut parts = Vec::new();
                if let Some(tokens) = max_session_tokens {
                    parts.push(format!("max_session_tokens={tokens}"));
                }
                if let Some(cost) = max_cost_usd {
                    parts.push(format!("max_cost_usd=${cost:.4}"));
                }
                let detail = if parts.is_empty() {
                    "unchanged".to_string()
                } else {
                    parts.join(", ")
                };
                if let Some(harness) = self.harness.as_mut() {
                    if let Some(tokens) = max_session_tokens {
                        harness.config.max_session_tokens = Some(tokens);
                    }
                    if let Some(cost) = max_cost_usd {
                        if let Some(routing) = harness.routing.as_ref() {
                            routing.set_cap(Some(cost));
                        }
                        if cost.is_finite() && cost > 0.0 {
                            if let Some(route) =
                                harness.config.routing.routes.iter_mut().find(|r| {
                                    r.task_type == meerai_common::settings::TaskType::Default
                                })
                            {
                                route.max_cost_usd = Some(cost);
                            } else {
                                harness.config.routing.routes.push(
                                    meerai_common::settings::ModelRoute {
                                        task_type: meerai_common::settings::TaskType::Default,
                                        provider: crate::routing::provider_of(self.model),
                                        model: self.model.clone(),
                                        effort: None,
                                        max_tokens_per_turn: None,
                                        max_cost_usd: Some(cost),
                                        max_concurrency: None,
                                    },
                                );
                            }
                        }
                    }
                    let _ = harness
                        .session
                        .append(SessionEvent::UserMessage {
                            source: InputSource::RuntimeContext,
                            content: vec![ContentBlock::Text(format!(
                                "Run budget updated: {detail}."
                            ))],
                        })
                        .await;
                }
            }
            AgentCommand::Compact {
                focus,
                from_turn_id,
            } => {
                *self.pending_compact = Some(PendingCompaction {
                    focus,
                    from_turn_id,
                });
            }
            AgentCommand::SetProjectionOverrides {
                verbatim_window_turns,
                reasoning_pruning,
                clear_old_tool_results,
                pin_turns,
            } => {
                let previous = self
                    .projection_overrides
                    .pinned_turns
                    .clone()
                    .unwrap_or_default();
                if verbatim_window_turns.is_some() {
                    self.projection_overrides.verbatim_window_turns = verbatim_window_turns;
                }
                if reasoning_pruning.is_some() {
                    self.projection_overrides.reasoning_pruning = reasoning_pruning;
                }
                if clear_old_tool_results.is_some() {
                    self.projection_overrides.clear_old_tool_results = clear_old_tool_results;
                }
                if pin_turns.is_some() {
                    self.projection_overrides.pinned_turns = pin_turns;
                }
                let next = self
                    .projection_overrides
                    .pinned_turns
                    .clone()
                    .unwrap_or_default();
                for turn in previous.iter().filter(|turn| !next.contains(turn)) {
                    log_harness_event(
                        self.harness.as_ref(),
                        event_tx,
                        SessionEvent::ContextTurnPinned {
                            turn_id: turn.clone(),
                            pinned: false,
                        },
                    )
                    .await;
                }
                for turn in next.iter().filter(|turn| !previous.contains(turn)) {
                    log_harness_event(
                        self.harness.as_ref(),
                        event_tx,
                        SessionEvent::ContextTurnPinned {
                            turn_id: turn.clone(),
                            pinned: true,
                        },
                    )
                    .await;
                }
            }
            AgentCommand::InspectContext => {}
            AgentCommand::SetTurnPinned { turn_id, pinned } => {
                let mut pinned_turns = self
                    .projection_overrides
                    .pinned_turns
                    .clone()
                    .unwrap_or_default();
                if pinned {
                    if !pinned_turns.contains(&turn_id) {
                        pinned_turns.push(turn_id.clone());
                    }
                } else {
                    pinned_turns.retain(|turn| turn != &turn_id);
                }
                self.projection_overrides.pinned_turns = Some(pinned_turns);
                log_harness_event(
                    self.harness.as_ref(),
                    event_tx,
                    SessionEvent::ContextTurnPinned { turn_id, pinned },
                )
                .await;
            }
            AgentCommand::ApplyAgent {
                name,
                instructions,
                model,
                context_window_tokens,
                effort_levels,
            } => {
                self.apply_instructions(
                    format!("Agent instructions ({name}):\n\n{instructions}"),
                    model,
                    context_window_tokens,
                    effort_levels,
                    event_tx,
                )
                .await;
            }
            AgentCommand::ApplySkill { name, instructions } => {
                self.apply_instructions(
                    format!("Skill instructions ({name}):\n\n{instructions}"),
                    None,
                    None,
                    None,
                    event_tx,
                )
                .await;
            }
            AgentCommand::Reload { .. } => {}
            AgentCommand::SetHooks(entries) => {
                *self.hooks = Arc::new(HookEngine::new(entries));
            }
            AgentCommand::SetPlanUsage { plan_usage } => {
                if let Some(harness) = self.harness.as_mut() {
                    harness.config.plan_usage = plan_usage;
                }
            }
            AgentCommand::SetSampling {
                effort,
                temperature,
            } => {
                if let Some(harness) = self.harness.as_mut() {
                    if let Some(effort) = effort {
                        harness.config.effort = Some(effort);
                    }
                    harness.config.temperature = temperature.and_then(|value| {
                        meerai_common::settings::Temperature::new(value).effective()
                    });
                }
            }
            AgentCommand::ResumeLoop => {
                let _ = event_tx.send(AgentEvent::Error {
                    code: ErrorCode::Internal,
                    message: LOOP_RESUME_BUSY.to_string(),
                });
            }
            AgentCommand::Approve { .. }
            | AgentCommand::AnswerQuestion { .. }
            | AgentCommand::Rewind { .. }
            | AgentCommand::SubmitPrompt(_)
            | AgentCommand::SubmitPromptWithImages { .. }
            | AgentCommand::SetModel { .. }
            | AgentCommand::SpawnSubagent { .. }
            | AgentCommand::CancelSubagent { .. }
            | AgentCommand::Reset
            | AgentCommand::Cancel
            | AgentCommand::Quit => {}
        }
    }

    async fn apply_instructions(
        &mut self,
        text: String,
        model: Option<String>,
        context_window_tokens: Option<u64>,
        effort_levels: Option<Vec<EffortLevel>>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        let text = crate::screen::screen_untrusted_text("definition_instructions", &text);
        log_harness_event(
            self.harness.as_ref(),
            event_tx,
            SessionEvent::UserMessage {
                source: InputSource::System,
                content: vec![ContentBlock::Text(text.clone())],
            },
        )
        .await;
        self.chat_history.push(ChatMessage::user(text));
        if let Some(model) = model {
            *self.model = model.clone();
            *self
                .shared_model
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = model;
            if let Some(tokens) = context_window_tokens
                && let Some(harness) = self.harness.as_mut()
            {
                harness.config.context_window_tokens = tokens;
            }
            if let Some(harness) = self.harness.as_mut() {
                harness.config.effort_levels = effort_levels;
            }
        }
    }

    async fn resolve_approval(
        &self,
        request_id: &RequestId,
        decision: ApprovalDecision,
        scope: Option<GrantScope>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        let scope = effective_scope(&decision, scope);
        log_harness_event(
            self.harness.as_ref(),
            event_tx,
            SessionEvent::ApprovalDecided {
                request_id: request_id.clone(),
                decision,
                scope,
            },
        )
        .await;
        let _ = event_tx.send(AgentEvent::ApprovalResolved {
            request_id: request_id.clone(),
        });
    }
}

async fn log_harness_event(
    harness: Option<&AgentHarness>,
    event_tx: &mpsc::UnboundedSender<AgentEvent>,
    event: SessionEvent,
) {
    let Some(harness) = harness else {
        return;
    };
    if let Err(error) = harness.session.append(event).await {
        let _ = event_tx.send(AgentEvent::Error {
            code: ErrorCode::Internal,
            message: format!("failed to append session event: {error:#}"),
        });
    }
}

fn record_child_usage(
    usage: Usage,
    est_cost_usd: Option<f64>,
    cumulative_usage: &mut Usage,
    cumulative_cost_usd: &mut Option<f64>,
    event_tx: &mpsc::UnboundedSender<AgentEvent>,
) {
    cumulative_usage.add(usage);
    let total = super::accumulate_cost(cumulative_cost_usd, est_cost_usd);
    let _ = event_tx.send(AgentEvent::UsageUpdated {
        usage,
        cumulative: *cumulative_usage,
        est_cost_usd: total,
        tokens_per_sec: None,
    });
}

fn drain_child_usage(
    usage_rx: &mut mpsc::UnboundedReceiver<(Usage, Option<f64>)>,
    cumulative_usage: &mut Usage,
    cumulative_cost_usd: &mut Option<f64>,
    event_tx: &mpsc::UnboundedSender<AgentEvent>,
) {
    while let Ok((usage, est_cost_usd)) = usage_rx.try_recv() {
        record_child_usage(
            usage,
            est_cost_usd,
            cumulative_usage,
            cumulative_cost_usd,
            event_tx,
        );
    }
}

fn drain_child_harness_updates(
    grant_rx: &mut mpsc::UnboundedReceiver<meerai_policy::Grant>,
    budget_rx: &mut mpsc::UnboundedReceiver<SubagentBudgetUpdate>,
    harness: Option<&mut AgentHarness>,
) {
    let Some(harness) = harness else {
        return;
    };
    while let Ok(grant) = grant_rx.try_recv() {
        harness.policy.record_grant(grant);
    }
    while let Ok(update) = budget_rx.try_recv() {
        match update {
            SubagentBudgetUpdate::Unlimited => harness.config.max_session_tokens = None,
            SubagentBudgetUpdate::Increase(delta) => {
                if let Some(cap) = harness.config.max_session_tokens {
                    harness.config.max_session_tokens = Some(cap.saturating_add(delta));
                }
            }
        }
    }
}

async fn run_with_bridge<F, T>(
    ctx: &mut DecisionCtx<'_>,
    event_tx: &mpsc::UnboundedSender<AgentEvent>,
    cancel: &CancellationToken,
    mut inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
    clock: &mut TurnClock,
    fut: F,
) -> std::result::Result<T, ()>
where
    F: std::future::Future<Output = T>,
{
    if clock.max_secs != 0 && clock.remaining().is_none() {
        return Err(());
    }

    let (approval_tx, mut approval_rx) = mpsc::unbounded_channel::<ForwardedApproval>();
    let (usage_tx, mut usage_rx) = mpsc::unbounded_channel::<(Usage, Option<f64>)>();
    let (grant_tx, mut grant_rx) = mpsc::unbounded_channel::<meerai_policy::Grant>();
    let (budget_tx, mut budget_rx) = mpsc::unbounded_channel::<SubagentBudgetUpdate>();
    let bridge_cancel = cancel.child_token();
    let remaining = clock.remaining();
    let turn_deadline = remaining.map(|left| Instant::now() + left);
    let bridge = SubagentBridge {
        parent_agent_id: ctx.harness.as_ref().and_then(|h| h.agent_id.clone()),
        parent_session: ctx.harness.as_ref().map(|h| h.session.clone()),
        event_tx: event_tx.clone(),
        approval_tx,
        usage_tx,
        grant_tx,
        budget_tx,
        cancel: bridge_cancel.clone(),
        turn_deadline,
        policy: ctx.harness.as_ref().map_or_else(
            || ParentPolicySnapshot::empty(PathBuf::from(".")),
            |h| ParentPolicySnapshot::from_policy(&h.policy),
        ),
        parent_harness_config: ctx
            .harness
            .as_ref()
            .map_or_else(HarnessConfig::default, |h| h.config.clone()),
        routing: ctx.harness.as_ref().and_then(|h| h.routing.clone()),
        parent_used_tokens: ctx
            .cumulative_usage
            .total_tokens
            .map(|tokens| tokens.max(0) as u64)
            .unwrap_or(0),
        shared_used_tokens: Arc::clone(&ctx.shared_used_tokens),
    };

    let mut scoped = std::pin::pin!(SUBAGENT_BRIDGE.scope(bridge, fut));
    let has_deadline = clock.max_secs != 0;
    let deadline = remaining
        .map(|left| tokio::time::Instant::now() + left)
        .unwrap_or_else(tokio::time::Instant::now);
    let sleep = tokio::time::sleep_until(deadline);
    tokio::pin!(sleep);

    let mut approval_open = true;
    let mut usage_open = true;

    let result = loop {
        tokio::select! {
            res = &mut scoped => break Ok(res),
            _ = &mut sleep, if has_deadline => {
                bridge_cancel.cancel();
                let shutdown = async {
                    loop {
                        tokio::select! {
                            _ = &mut scoped => break,
                            maybe_req = approval_rx.recv(), if approval_open => {
                                match maybe_req {
                                    Some(req) => {
                                        let _ = req.reply.send((ApprovalDecision::Cancel, None));
                                    }
                                    None => approval_open = false,
                                }
                            }
                        }
                    }
                };
                let _ = tokio::time::timeout(Duration::from_secs(2), shutdown).await;
                break Err(());
            }
            maybe_req = approval_rx.recv(), if approval_open => {
                match maybe_req {
                    Some(req) => {
                        let _ = event_tx.send(AgentEvent::ApprovalRequested {
                            request: req.request.clone(),
                        });
                        log_harness_event(
                            ctx.harness.as_ref(),
                            event_tx,
                            SessionEvent::ApprovalRequested {
                                request_id: req.request.request_id.clone(),
                                kind: req.request.kind,
                                preview: req.request.preview.clone(),
                            },
                        )
                        .await;
                        let outcome = ctx
                            .await_decision(
                                &req.request.request_id,
                                event_tx,
                                cancel,
                                inbox.as_deref_mut(),
                                clock,
                            )
                            .await;
                        let _ = req.reply.send((outcome.decision, outcome.scope));
                        drain_child_usage(
                            &mut usage_rx,
                            ctx.cumulative_usage,
                            ctx.cumulative_cost_usd,
                            event_tx,
                        );
                    }
                    None => approval_open = false,
                }
            }
            maybe_usage = usage_rx.recv(), if usage_open => {
                match maybe_usage {
                    Some((usage, est_cost_usd)) => {
                        record_child_usage(
                            usage,
                            est_cost_usd,
                            ctx.cumulative_usage,
                            ctx.cumulative_cost_usd,
                            event_tx,
                        )
                    }
                    None => usage_open = false,
                }
            }
        }
    };

    drain_child_usage(
        &mut usage_rx,
        ctx.cumulative_usage,
        ctx.cumulative_cost_usd,
        event_tx,
    );
    drain_child_harness_updates(&mut grant_rx, &mut budget_rx, ctx.harness.as_mut());
    result
}

fn unknown_tool_error(tools: &[Box<dyn Toolset>], name: &str) -> anyhow::Error {
    let mut names: Vec<String> = tools
        .iter()
        .flat_map(|tool| tool.definition())
        .map(|definition| definition.name)
        .collect();
    names.sort();
    names.dedup();

    let suffix = name.rsplit(['-', '_']).next().unwrap_or(name);
    let closest = names.iter().find(|candidate| {
        candidate
            .rsplit(['-', '_'])
            .next()
            .is_some_and(|candidate_suffix| candidate_suffix == suffix)
    });

    let mut message = format!("Tool not found: {name}");
    if let Some(closest) = closest {
        message.push_str(&format!(". Did you mean {closest}?"));
    }
    let available: Vec<&str> = names.iter().take(24).map(String::as_str).collect();
    if !available.is_empty() {
        message.push_str(&format!(". Available tools: {}", available.join(", ")));
    }
    anyhow!(message)
}

#[derive(Clone, Copy)]
struct ToolRunLimits {
    timeout_ms: Option<u64>,
    max_retries: usize,
}

async fn run_tool_from(
    tools: &[Box<dyn Toolset>],
    limits: ToolRunLimits,
    name: &str,
    args: &str,
    effect: EffectClass,
    unsandboxed: bool,
    cancel: &CancellationToken,
) -> Result<ToolRun> {
    let ToolRunLimits {
        timeout_ms,
        max_retries,
    } = limits;
    let tool = tools
        .iter()
        .find(|tool| tool.contain(name))
        .ok_or_else(|| unknown_tool_error(tools, name))?;

    let max_attempts = if effect == EffectClass::Read {
        max_retries.max(1)
    } else {
        1
    };
    let effective_timeout = if name.starts_with("subagent-")
        || name == "acp-run"
        || matches!(
            name,
            "hub-env_get"
                | "hub-env_set"
                | "hub-request_permission"
                | "hub-request_network"
                | "hub-request_binary"
        ) {
        None
    } else {
        timeout_ms.filter(|&ms| ms > 0)
    };

    for attempt in 1..=max_attempts {
        if cancel.is_cancelled() {
            return Err(anyhow!("Tool execution cancelled"));
        }

        let invocation = async {
            if unsandboxed {
                tool.invoke_structured_unsandboxed(name, args).await
            } else {
                tool.invoke_structured(name, args).await
            }
        };
        tokio::pin!(invocation);
        let limit = effective_timeout.map(Duration::from_millis);
        let invoked = async {
            match limit {
                Some(limit) => tokio::time::timeout(limit, &mut invocation).await,
                None => Ok::<_, tokio::time::error::Elapsed>((&mut invocation).await),
            }
        };
        let result = tokio::select! {
            _ = cancel.cancelled() => return Err(anyhow!("Tool execution cancelled")),
            result = invoked => result,
        };
        let result = match result {
            Ok(result) => result,
            Err(_) => {
                let ms = effective_timeout.unwrap_or(0);
                return Ok(ToolRun::from_output(ToolOutput::Fail(format!(
                    "tool timed out after {ms}ms"
                ))));
            }
        };

        match result {
            Ok(run) => return Ok(run),
            Err(err @ meerai_core::ToolError::WrongArguments(_))
            | Err(err @ meerai_core::ToolError::InvalidFunctionName(_)) => {
                return Err(anyhow!("Failed to invoke tool '{name}': {err}"));
            }
            Err(err) if attempt == max_attempts => {
                return Err(anyhow!(
                    "Failed to invoke tool '{name}' after {max_attempts} attempts: {err}"
                ));
            }
            Err(_) => {
                tokio::select! {
                    _ = cancel.cancelled() => return Err(anyhow!("Tool execution cancelled")),
                    _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                }
            }
        }
    }

    unreachable!("loop always returns on final attempt")
}

fn outside_workspace(
    workspaces: &[&std::path::Path],
    resource: &str,
) -> Option<std::path::PathBuf> {
    use std::path::{Component, Path, PathBuf};

    let workspace = *workspaces.first()?;
    let raw = resource.trim();
    if raw.is_empty() {
        return None;
    }
    let path = Path::new(raw);
    let has_parent = path
        .components()
        .any(|component| matches!(component, Component::ParentDir));
    if !path.is_absolute() && !has_parent {
        return None;
    }
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        workspace.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    if workspaces.iter().any(|root| normalized.starts_with(root)) {
        None
    } else {
        Some(normalized)
    }
}

#[cfg(test)]
mod outside_tests {
    use std::path::Path;

    use super::outside_workspace;

    #[test]
    fn detects_paths_outside_the_workspace() {
        let workspace = Path::new("/tmp/work");
        let roots = [workspace];
        assert!(outside_workspace(&roots, "src/main.rs").is_none());
        assert!(outside_workspace(&roots, "./src/main.rs").is_none());
        assert_eq!(
            outside_workspace(&roots, "../secret.txt"),
            Some(Path::new("/tmp/secret.txt").to_path_buf())
        );
        assert_eq!(
            outside_workspace(&roots, "/etc/passwd"),
            Some(Path::new("/etc/passwd").to_path_buf())
        );
    }

    #[test]
    fn a_declared_extra_root_is_inside_the_workspace() {
        let workspace = Path::new("/tmp/work");
        let shared = Path::new("/tmp/shared");
        let roots = [workspace, shared];
        assert!(
            outside_workspace(&roots, "/tmp/shared/libs/lib.rs").is_none(),
            "a workspace directory declared read or edit is not outside the workspace"
        );
        assert!(
            outside_workspace(&roots, "../shared/libs/lib.rs").is_none(),
            "a parent-relative path that lands in a declared root is inside it"
        );
        assert!(
            outside_workspace(&roots, "/tmp/elsewhere/lib.rs").is_some(),
            "an undeclared root is still outside"
        );
    }
}

fn auto_approve_safe_shell(
    check: &PermissionCheck,
    decision: &Decision,
    rule_effect: Option<meerai_policy::Effect>,
    mode: meerai_policy::ApprovalMode,
) -> bool {
    matches!(decision, Decision::Ask)
        && rule_effect.is_none()
        && mode != meerai_policy::ApprovalMode::Plan
        && check.tool_name == SHELL_TOOL
        && check.action == meerai_core::PermissionAction::Shell
        && crate::shell_safety::command_is_safe(&check.resource)
}

fn apply_hook_decision(
    decision: Decision,
    matched: Option<meerai_policy::Effect>,
    mode: ApprovalMode,
    outside_forced: bool,
    report: &HookReport,
) -> Decision {
    if matches!(decision, Decision::Deny { .. }) {
        return decision;
    }
    if mode == ApprovalMode::Plan {
        return match report.decision {
            crate::hooks::HookDecision::Deny | crate::hooks::HookDecision::Block => {
                Decision::Deny {
                    reason: report.reason().unwrap_or("blocked by hook").to_string(),
                }
            }
            _ => decision,
        };
    }
    match report.decision {
        crate::hooks::HookDecision::Deny | crate::hooks::HookDecision::Block => Decision::Deny {
            reason: report.reason().unwrap_or("blocked by hook").to_string(),
        },
        crate::hooks::HookDecision::Ask => match decision {
            Decision::Allow => Decision::Ask,
            other => other,
        },
        crate::hooks::HookDecision::Allow => match decision {
            Decision::Ask if matched.is_none() && !outside_forced => Decision::Allow,
            other => other,
        },
        crate::hooks::HookDecision::Pass => decision,
    }
}

#[cfg(test)]
mod hook_decision_tests {
    use super::apply_hook_decision;
    use crate::hooks::{HookDecision, HookReport};
    use meerai_policy::{ApprovalMode, Decision, Effect};

    fn report(decision: HookDecision) -> HookReport {
        HookReport {
            decision,
            firings: Vec::new(),
        }
    }

    #[test]
    fn hook_allow_does_not_override_outside_workspace() {
        let decision = apply_hook_decision(
            Decision::Ask,
            None,
            ApprovalMode::Ask,
            true,
            &report(HookDecision::Allow),
        );
        assert_eq!(decision, Decision::Ask);
    }

    #[test]
    fn plan_mode_hook_denies_a_read() {
        let decision = apply_hook_decision(
            Decision::Allow,
            None,
            ApprovalMode::Plan,
            false,
            &report(HookDecision::Deny),
        );
        assert!(matches!(decision, Decision::Deny { .. }));
    }

    #[test]
    fn hook_allow_overrides_only_tier_default_ask() {
        let decision = apply_hook_decision(
            Decision::Ask,
            None,
            ApprovalMode::Ask,
            false,
            &report(HookDecision::Allow),
        );
        assert_eq!(decision, Decision::Allow);
    }

    #[test]
    fn explicit_ask_rule_is_not_loosened() {
        let decision = apply_hook_decision(
            Decision::Ask,
            Some(Effect::Ask),
            ApprovalMode::Ask,
            false,
            &report(HookDecision::Allow),
        );
        assert_eq!(decision, Decision::Ask);
    }
}

#[cfg(test)]
mod auto_approve_tests {
    use super::auto_approve_safe_shell;
    use meerai_core::{EffectClass, PermissionAction};
    use meerai_policy::{ApprovalMode, Decision, Effect, PermissionCheck};

    fn check(command: &str) -> PermissionCheck {
        PermissionCheck {
            action: PermissionAction::Shell,
            resource: command.to_string(),
            effect: EffectClass::Execute,
            tool_name: "code-shell".to_string(),
        }
    }

    #[test]
    fn auto_approves_safe_shell_only_without_an_explicit_rule() {
        let safe = check("git status && git diff");
        assert!(auto_approve_safe_shell(
            &safe,
            &Decision::Ask,
            None,
            ApprovalMode::Ask
        ));
        assert!(!auto_approve_safe_shell(
            &safe,
            &Decision::Ask,
            Some(Effect::Ask),
            ApprovalMode::Ask
        ));
        assert!(!auto_approve_safe_shell(
            &safe,
            &Decision::Ask,
            None,
            ApprovalMode::Plan
        ));
        assert!(!auto_approve_safe_shell(
            &check("cargo test"),
            &Decision::Ask,
            None,
            ApprovalMode::Ask
        ));
        assert!(!auto_approve_safe_shell(
            &safe,
            &Decision::Deny { reason: "x".into() },
            None,
            ApprovalMode::Ask
        ));
    }

    #[test]
    fn sac_inline_permission_check_populates_resource_preview() {
        let check = super::permission_check(
            "sac-run_script",
            r#"{"language":"python","script":"print(1)\nprint(2)"}"#,
            meerai_core::EffectClass::Execute,
            Some(meerai_core::ToolPermissionSpec {
                action: meerai_core::PermissionAction::Shell,
                resource_arg: Some("path"),
            }),
            None,
        );
        assert_eq!(check.resource, "python: print(1)");
    }

    #[test]
    fn an_explicit_permission_resource_wins_over_resource_arg() {
        let check = super::permission_check(
            "mcp__github__search_issues",
            r#"{"query":"x"}"#,
            meerai_core::EffectClass::External,
            Some(meerai_core::ToolPermissionSpec {
                action: meerai_core::PermissionAction::Mcp,
                resource_arg: Some("query"),
            }),
            Some("github/search_issues".to_string()),
        );
        assert_eq!(check.action, meerai_core::PermissionAction::Mcp);
        assert_eq!(check.resource, "github/search_issues");
    }

    #[test]
    fn an_empty_explicit_resource_falls_back_to_resource_arg() {
        let check = super::permission_check(
            "code-read_file",
            r#"{"path":"src/main.rs"}"#,
            meerai_core::EffectClass::Read,
            Some(meerai_core::ToolPermissionSpec {
                action: meerai_core::PermissionAction::Read,
                resource_arg: Some("path"),
            }),
            Some(String::new()),
        );
        assert_eq!(check.resource, "src/main.rs");
    }
}

fn normalized_tool_args(value: &serde_json::Value) -> String {
    meerai_core::lenient::normalize_tool_arguments(value).to_string()
}

fn coerce_tool_args(tools: &[Box<dyn Toolset>], fn_name: &str, args: &str) -> String {
    let Some(tool) = tools.iter().find(|tool| tool.contain(fn_name)) else {
        return args.to_string();
    };
    let Some(definition) = tool
        .definition()
        .into_iter()
        .find(|definition| definition.name == fn_name)
    else {
        return args.to_string();
    };
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(args) else {
        return args.to_string();
    };
    if meerai_core::lenient::coerce_to_schema(&mut value, &definition.parameters) {
        value.to_string()
    } else {
        args.to_string()
    }
}

fn argument_repair_hint(
    tools: &[Box<dyn Toolset>],
    fn_name: &str,
    observation: &ToolObservation,
) -> Option<String> {
    if observation.status != ObservationStatus::Error {
        return None;
    }
    let message = if observation.stderr.is_empty() {
        observation.stdout.as_str()
    } else {
        observation.stderr.as_str()
    };
    let looks_like_arguments = message.contains("arguments for tool failed to parse")
        || message.contains("invalid type")
        || message.contains("missing field")
        || message.contains("unknown field");
    if !looks_like_arguments {
        return None;
    }
    let schema = tools
        .iter()
        .find(|tool| tool.contain(fn_name))?
        .definition()
        .into_iter()
        .find(|definition| definition.name == fn_name)?
        .parameters
        .to_string();
    let schema = &schema[..floor_char_boundary(&schema, 4_096)];
    let error = &message[..floor_char_boundary(message, 2_048)];
    Some(format!(
        "Tool '{fn_name}' rejected its arguments. Retry the same tool with corrected JSON. Use this parameter schema (truncated to 4 KiB):\n{schema}\nError: {error}"
    ))
}

#[cfg(test)]
mod cancel_tests {
    use std::time::Duration;

    use meerai_core::{EffectClass, ToolDefinition, ToolError, ToolOutput, Toolset, async_trait};
    use tokio_util::sync::CancellationToken;

    use super::{ToolRunLimits, run_tool_from};

    struct SlowTool;

    #[async_trait]
    impl Toolset for SlowTool {
        fn name(&self) -> String {
            "slow".to_string()
        }

        fn definition(&self) -> Vec<ToolDefinition> {
            Vec::new()
        }

        fn contain(&self, fn_name: &str) -> bool {
            fn_name == "slow-run"
        }

        async fn invoke(&self, _fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
            tokio::time::sleep(Duration::from_secs(60)).await;
            Ok(ToolOutput::Text("done".to_string()))
        }
    }

    #[tokio::test]
    async fn cancel_stops_an_in_flight_tool() {
        let tools: Vec<Box<dyn Toolset>> = vec![Box::new(SlowTool)];
        let cancel = CancellationToken::new();
        let token = cancel.clone();
        let task = tokio::spawn(async move {
            run_tool_from(
                &tools,
                ToolRunLimits {
                    timeout_ms: Some(60_000),
                    max_retries: 1,
                },
                "slow-run",
                "{}",
                EffectClass::Read,
                false,
                &cancel,
            )
            .await
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        token.cancel();
        let result = tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("tool did not stop after cancel")
            .expect("task panicked");
        let error = result.expect_err("cancelled tool should fail");
        assert!(error.to_string().contains("cancelled"), "{error:#}");
    }
}

#[cfg(test)]
mod breaker_tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use meerai_core::{EffectClass, ToolDefinition, ToolError, ToolOutput, Toolset, async_trait};
    use meerai_session::BreakerKind;
    use tokio_util::sync::CancellationToken;

    use super::{
        BatchCycleSignal, BatchCycleTracker, BreakerSignal, DiagnosticReason, FailureTracker,
        ReadDriftDiagnosticKind, ReadTracker, ToolRunLimits, normalized_failure, run_tool_from,
        unknown_tool_error,
    };

    struct NamedTool;

    #[async_trait]
    impl Toolset for NamedTool {
        fn name(&self) -> String {
            "demo".to_string()
        }

        fn definition(&self) -> Vec<ToolDefinition> {
            vec![ToolDefinition {
                r#type: "function".to_string(),
                name: "demo-read_file".to_string(),
                description: "reads a file".to_string(),
                parameters: serde_json::json!({ "type": "object" }),
            }]
        }

        fn contain(&self, fn_name: &str) -> bool {
            fn_name == "demo-read_file"
        }

        async fn invoke(&self, _fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
            Ok(ToolOutput::Text("ok".to_string()))
        }
    }

    #[test]
    fn failure_text_normalization_collapses_whitespace() {
        assert_eq!(
            normalized_failure("error:  missing\n field   path"),
            "error: missing field path"
        );
        assert_ne!(
            normalized_failure("first failure"),
            normalized_failure("second failure")
        );
    }

    #[test]
    fn unknown_tool_error_suggests_the_closest_name() {
        let tools: Vec<Box<dyn Toolset>> = vec![Box::new(NamedTool)];
        let message = unknown_tool_error(&tools, "read_file").to_string();
        assert!(message.contains("Tool not found: read_file"), "{message}");
        assert!(
            message.contains("Did you mean demo-read_file?"),
            "{message}"
        );
        assert!(
            message.contains("Available tools: demo-read_file"),
            "{message}"
        );
    }

    #[test]
    fn failure_tracker_catches_interleaved_tools_and_normalizes_numbers_and_hex() {
        assert_eq!(
            normalized_failure("pid 4219 failed at 0xdeadbeef1234 with code 500"),
            "pid <n> failed at <hex> with code <n>"
        );

        let mut tracker = FailureTracker::default();
        assert_eq!(
            tracker.record_failure("tool-a", "{\"p\":1}", "timeout at 0x11111111"),
            BreakerSignal::None
        );
        tracker.record_success("other-read");
        assert_eq!(
            tracker.record_failure("tool-b", "{\"p\":2}", "other failure"),
            BreakerSignal::None
        );
        assert_eq!(
            tracker.record_failure("tool-a", "{\"p\":1}", "timeout at 0x22222222"),
            BreakerSignal::None
        );
        assert_eq!(
            tracker.record_failure("tool-a", "{\"p\":1}", "timeout at 0x33333333"),
            BreakerSignal::InjectDiagnostic(DiagnosticReason::Identical)
        );
        assert_eq!(
            tracker.record_failure("tool-a", "{\"p\":1}", "timeout at 0x44444444"),
            BreakerSignal::FailTurn(BreakerKind::RepeatedToolFailure)
        );
    }

    #[test]
    fn canonical_args_and_target_preview_normalize_paths_and_keys() {
        let a = crate::tool_args::canonical_json_args(r#"{"b":2,"a":{"y":1,"x":0}}"#);
        let b = crate::tool_args::canonical_json_args(r#"{"a":{"x":0,"y":1},"b":2}"#);
        assert_eq!(a, b);

        let (key_a, label_a, paginated_a) =
            crate::tool_args::read_target_key("code-read_file", r#"{"path":"./src/a.rs"}"#);
        let (key_b, label_b, paginated_b) =
            crate::tool_args::read_target_key("code-read_file", r#"{"path":"src/a.rs"}"#);
        assert_eq!(key_a, key_b);
        assert_eq!(label_a, "code-read_file(src/a.rs)");
        assert_eq!(label_a, label_b);
        assert!(!paginated_a && !paginated_b);

        let (_, _, paginated) = crate::tool_args::read_target_key(
            "code-read_file",
            r#"{"path":"src/a.rs","offset":1,"limit":100}"#,
        );
        assert!(paginated);

        assert_eq!(
            crate::tool_args::tool_target_preview(r#"{"path":"./src/main.rs"}"#).as_deref(),
            Some("src/main.rs")
        );
        assert_eq!(
            crate::tool_args::tool_target_preview(r#"{"pattern":"TODO","path":"src/"}"#).as_deref(),
            Some("TODO in src")
        );
        let long = "a".repeat(120);
        let preview = crate::tool_args::tool_target_preview(
            &serde_json::json!({ "command": long }).to_string(),
        )
        .unwrap();
        assert!(preview.ends_with("..."));
        assert!(preview.chars().count() <= 80);
    }

    #[test]
    fn read_tracker_distinguishes_novel_paginated_and_redundant_reads() {
        let mut tracker = ReadTracker::default();
        for chunk in 0..4 {
            tracker.begin_step();
            let offset = chunk * 100 + 1;
            tracker.record_read(
                "code-read_file",
                &format!(r#"{{"path":"src/big.rs","offset":{offset},"limit":100}}"#),
            );
            let snap = tracker.record_step(true);
            assert_eq!(snap.redundant_steps, 0);
        }
        tracker.begin_step();
        tracker.record_read(
            "code-read_file",
            r#"{"path":"src/big.rs","offset":401,"limit":100}"#,
        );
        let snap = tracker.record_step(true);
        assert_eq!(snap.drift_steps, 5);
        assert_eq!(snap.redundant_steps, 1);

        tracker.begin_step();
        tracker.record_read("code-read_file", r#"{"path":"./src/big.rs"}"#);
        let snap = tracker.record_step(true);
        assert_eq!(snap.redundant_steps, 2);

        assert_eq!(
            tracker.take_drift_diagnostic(10, 2),
            Some(ReadDriftDiagnosticKind::Redundant)
        );
        let summary = tracker.evidence_summary();
        assert!(summary.contains("2 redundant steps"), "{summary}");
        assert!(summary.contains("1 unique targets"), "{summary}");
        assert!(summary.contains("2 repeated reads"), "{summary}");
        assert!(
            summary.contains("code-read_file(src/big.rs) x6"),
            "{summary}"
        );
    }

    #[test]
    fn batch_cycle_tracker_detects_period_2_and_period_3_oscillations() {
        let mut p2 = BatchCycleTracker::default();
        let mut signals = Vec::new();
        for i in 0..8 {
            let sig = if i % 2 == 0 { "A" } else { "B" }.to_string();
            signals.push(p2.record(sig, true, false));
        }
        assert_eq!(
            signals[5],
            BatchCycleSignal::DiagnoseOscillation {
                period: 2,
                repetitions: 3
            }
        );
        assert_eq!(
            signals[7],
            BatchCycleSignal::FailOscillation {
                period: 2,
                repetitions: 4
            }
        );

        let mut p3 = BatchCycleTracker::default();
        let mut signals3 = Vec::new();
        for i in 0..12 {
            let sig = ["A", "B", "C"][i % 3].to_string();
            signals3.push(p3.record(sig, true, false));
        }
        assert_eq!(
            signals3[8],
            BatchCycleSignal::DiagnoseOscillation {
                period: 3,
                repetitions: 3
            }
        );
        assert_eq!(
            signals3[11],
            BatchCycleSignal::FailOscillation {
                period: 3,
                repetitions: 4
            }
        );
    }

    struct FlakyToolset {
        attempts: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl Toolset for FlakyToolset {
        fn name(&self) -> String {
            "flaky".to_string()
        }

        fn definition(&self) -> Vec<ToolDefinition> {
            vec![ToolDefinition {
                r#type: "function".to_string(),
                name: "flaky-op".to_string(),
                description: "flaky".to_string(),
                parameters: serde_json::json!({ "type": "object" }),
            }]
        }

        fn contain(&self, fn_name: &str) -> bool {
            fn_name == "flaky-op"
        }

        async fn invoke(&self, _fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
            self.attempts.fetch_add(1, Ordering::SeqCst);
            Err(ToolError::Unknown(anyhow::anyhow!("timeout")))
        }
    }

    struct OkToolset;

    #[async_trait]
    impl Toolset for OkToolset {
        fn name(&self) -> String {
            "ok".to_string()
        }

        fn definition(&self) -> Vec<ToolDefinition> {
            vec![ToolDefinition {
                r#type: "function".to_string(),
                name: "ok-read".to_string(),
                description: "ok".to_string(),
                parameters: serde_json::json!({ "type": "object" }),
            }]
        }

        fn contain(&self, fn_name: &str) -> bool {
            fn_name == "ok-read"
        }

        async fn invoke(&self, _fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
            Ok(ToolOutput::Text("ok".to_string()))
        }
    }

    #[tokio::test]
    async fn run_tool_from_only_retries_reads_and_ignores_zero_timeout() {
        let cancel = CancellationToken::new();
        let ok_tools: Vec<Box<dyn Toolset>> = vec![Box::new(OkToolset)];
        let run = run_tool_from(
            &ok_tools,
            ToolRunLimits {
                timeout_ms: Some(0),
                max_retries: 1,
            },
            "ok-read",
            "{}",
            EffectClass::Read,
            false,
            &cancel,
        )
        .await
        .expect("zero timeout must not immediately time out");
        assert_eq!(run.output, ToolOutput::Text("ok".to_string()));

        let write_attempts = Arc::new(AtomicUsize::new(0));
        let write_tools: Vec<Box<dyn Toolset>> = vec![Box::new(FlakyToolset {
            attempts: Arc::clone(&write_attempts),
        })];
        let err = run_tool_from(
            &write_tools,
            ToolRunLimits {
                timeout_ms: None,
                max_retries: 3,
            },
            "flaky-op",
            "{}",
            EffectClass::Write,
            false,
            &cancel,
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("timeout"));
        assert_eq!(write_attempts.load(Ordering::SeqCst), 1);

        let read_attempts = Arc::new(AtomicUsize::new(0));
        let read_tools: Vec<Box<dyn Toolset>> = vec![Box::new(FlakyToolset {
            attempts: Arc::clone(&read_attempts),
        })];
        let _ = run_tool_from(
            &read_tools,
            ToolRunLimits {
                timeout_ms: None,
                max_retries: 3,
            },
            "flaky-op",
            "{}",
            EffectClass::Read,
            false,
            &cancel,
        )
        .await
        .unwrap_err();
        assert_eq!(read_attempts.load(Ordering::SeqCst), 3);
    }
}
