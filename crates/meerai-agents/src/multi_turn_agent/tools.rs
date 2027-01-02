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
pub(super) const DYNAMIC_POLLING_TOOLS: [&str; 7] = [
    "loop-status",
    "hub-observe",
    "hub-follow",
    "lsp-get_diagnostics",
    "studio-check_worker",
    "studio-list_board",
    "studio-list_services",
];
const BATCH_CYCLE_WINDOW: usize = 16;
const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;
const PAGINATED_READ_NOVEL_CHUNKS: usize = 16;
const MAX_TOOL_IMAGES_PER_STEP: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct FailureEntry {
    tool: String,
    args: String,
    error: String,
    epoch: u64,
}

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
    recent: VecDeque<FailureEntry>,
    recent_identical_injected: HashSet<(String, String, String)>,
    recent_err_injected: HashSet<(String, String)>,
    identical_injected_this_step: HashSet<(String, String, String)>,
    err_injected_this_step: HashSet<(String, String)>,
    workspace_epoch: u64,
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
    fn begin_step(&mut self) {
        self.identical_injected_this_step.clear();
        self.err_injected_this_step.clear();
    }

    fn record_workspace_change(&mut self) {
        self.workspace_epoch = self.workspace_epoch.saturating_add(1);
        for entry in self.per_tool.values_mut() {
            entry.last = None;
            entry.consecutive = 0;
            entry.injected = false;
        }
        self.recent_identical_injected.clear();
        self.identical_injected_this_step.clear();
    }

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

        let recent_entry = FailureEntry {
            tool: name.to_string(),
            args: norm_args,
            error: norm_err.clone(),
            epoch: self.workspace_epoch,
        };
        if self.recent.len() == FAILURE_WINDOW_LEN {
            self.recent.pop_front();
        }
        self.recent.push_back(recent_entry.clone());

        let window_identical = self.recent.iter().filter(|k| *k == &recent_entry).count();
        let window_same_err = self
            .recent
            .iter()
            .filter(|k| k.tool == name && k.error == norm_err)
            .count();
        let window_key = (recent_entry.tool, recent_entry.args, recent_entry.error);

        let streak_identical = entry.consecutive.max(window_identical);
        let streak_same_err = entry.same_error_count.max(window_same_err);
        let identical_injected =
            entry.injected || self.recent_identical_injected.contains(&window_key);
        let err_key = (name.to_string(), norm_err);
        let err_injected = entry.same_error_injected || self.recent_err_injected.contains(&err_key);

        if self.identical_injected_this_step.contains(&window_key)
            || self.err_injected_this_step.contains(&err_key)
        {
            return BreakerSignal::None;
        }
        if identical_injected && streak_identical > 3 {
            return BreakerSignal::FailTurn(BreakerKind::RepeatedToolFailure);
        }
        if err_injected && streak_same_err > 4 {
            return BreakerSignal::FailTurn(BreakerKind::RepeatedSameToolError);
        }

        if !identical_injected && streak_identical >= 3 {
            entry.injected = true;
            self.recent_identical_injected.insert(window_key.clone());
            self.identical_injected_this_step.insert(window_key);
            return BreakerSignal::InjectDiagnostic(DiagnosticReason::Identical);
        }
        if !err_injected && streak_same_err >= 4 {
            entry.same_error_injected = true;
            self.recent_err_injected.insert(err_key.clone());
            self.err_injected_this_step.insert(err_key);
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
        self.recent.retain(|entry| entry.tool != name);
        self.recent_identical_injected
            .retain(|(tool_name, _, _)| tool_name != name);
        self.recent_err_injected
            .retain(|(tool_name, _)| tool_name != name);
        self.identical_injected_this_step
            .retain(|(tool_name, _, _)| tool_name != name);
        self.err_injected_this_step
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
    seen_exact: HashMap<String, (u64, usize)>,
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

    pub(super) fn record_read(&mut self, name: &str, args: &str, outcome_hash: u64) -> usize {
        let exact_key = format!("{name}:{}", crate::tool_args::canonical_json_args(args));
        let (exact_count, outcome_changed) = match self.seen_exact.get_mut(&exact_key) {
            Some((last_hash, count)) if *last_hash == outcome_hash => {
                *count += 1;
                (*count, false)
            }
            Some((last_hash, count)) => {
                *last_hash = outcome_hash;
                *count = 1;
                (1, true)
            }
            None => {
                self.seen_exact.insert(exact_key, (outcome_hash, 1));
                (1, false)
            }
        };

        let (target_key, label, is_paginated) = crate::tool_args::read_target_key(name, args);
        let target_count = self.seen_targets.entry(target_key.clone()).or_insert(0);
        *target_count += 1;
        let target_count = *target_count;
        self.target_labels
            .entry(target_key.clone())
            .or_insert(label);

        let novel = outcome_changed
            || (exact_count == 1
                && (target_count == 1
                    || (is_paginated && target_count <= PAGINATED_READ_NOVEL_CHUNKS)));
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
pub(super) enum BatchStepKind {
    ReadOnly,
    Polling,
    Mutating,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RepeatMode {
    SameOutcome,
    VaryingOutcome,
    WindowRepeat,
}

impl RepeatMode {
    pub(super) const fn detail_label(self) -> &'static str {
        match self {
            Self::SameOutcome => "unchanged result",
            Self::VaryingOutcome => "varying results",
            Self::WindowRepeat => "repeated in recent window",
        }
    }
}

pub(super) struct BatchStepInput {
    pub(super) signature: String,
    pub(super) tool_names: Vec<String>,
    pub(super) outcome_hash: u64,
    pub(super) kind: BatchStepKind,
    pub(super) repeat_weight: usize,
    pub(super) all_failed: bool,
    pub(super) failure_diagnostic_injected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum BatchCycleSignal {
    None,
    DiagnoseIdentical {
        offender: String,
        count: usize,
        mode: RepeatMode,
    },
    FailIdentical {
        offender: String,
        count: usize,
        mode: RepeatMode,
    },
    DiagnoseOscillation {
        offender: String,
        period: usize,
        repetitions: usize,
    },
    FailOscillation {
        offender: String,
        period: usize,
        repetitions: usize,
    },
}

struct BatchStepRecord {
    signature: String,
    tool_names: Vec<String>,
    outcome_hash: u64,
    epoch: u64,
    kind: BatchStepKind,
    weight: usize,
}

#[derive(Default)]
pub(super) struct BatchCycleTracker {
    recent: VecDeque<BatchStepRecord>,
    workspace_epoch: u64,
    consecutive_same_sig: usize,
    consecutive_same_outcome: usize,
    diagnosed_identical: HashSet<(String, u64)>,
    diagnosed_varying: HashSet<(String, u64)>,
    oscillation_diagnosed: Option<Vec<String>>,
}

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for &byte in bytes {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

fn is_volatile_json_key(key: &str) -> bool {
    matches!(
        key,
        "timestamp"
            | "timestamp_ms"
            | "ts"
            | "ts_ms"
            | "now_ms"
            | "elapsed_ms"
            | "duration_ms"
            | "latency_ms"
            | "request_id"
            | "trace_id"
    ) || key.ends_with("_at")
        || key.ends_with("_at_ms")
        || key.ends_with("_timestamp")
        || key.ends_with("_timestamp_ms")
}

fn strip_volatile_json(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut sorted = std::collections::BTreeMap::new();
            for (k, v) in map {
                if !is_volatile_json_key(k) {
                    sorted.insert(k.clone(), strip_volatile_json(v));
                }
            }
            serde_json::Value::Object(sorted.into_iter().collect())
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(strip_volatile_json).collect())
        }
        other => other.clone(),
    }
}

fn hash_observation_text(hash: &mut u64, text: &str) {
    let trimmed = text.trim();
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed)
    {
        let normalized = serde_json::to_string(&strip_volatile_json(&val))
            .unwrap_or_else(|_| trimmed.to_string());
        fnv1a_update(hash, normalized.as_bytes());
        return;
    }
    let mut first = true;
    for token in trimmed.split_whitespace() {
        if !first {
            fnv1a_update(hash, b" ");
        }
        first = false;
        fnv1a_update(hash, token.as_bytes());
    }
}

fn hash_tool_observation(fn_name: &str, observation: &ToolObservation) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    fnv1a_update(&mut hash, fn_name.as_bytes());
    fnv1a_update(&mut hash, b"\0");
    let status_byte = match observation.status {
        ObservationStatus::Success => 0u8,
        ObservationStatus::Error => 1u8,
        ObservationStatus::Refused => 2u8,
        ObservationStatus::Stopped => 3u8,
    };
    fnv1a_update(&mut hash, &[status_byte]);
    if let Some(code) = observation.exit_code {
        fnv1a_update(&mut hash, &code.to_le_bytes());
    }
    fnv1a_update(&mut hash, b"\0");
    hash_observation_text(&mut hash, &observation.stdout);
    fnv1a_update(&mut hash, b"\0");
    hash_observation_text(&mut hash, &observation.stderr);
    hash
}

fn is_rotation(a: &[String], b: &[String]) -> bool {
    a.len() == b.len()
        && !a.is_empty()
        && (0..a.len()).any(|shift| {
            a.iter()
                .enumerate()
                .all(|(i, s)| s == &b[(i + shift) % b.len()])
        })
}

fn summarize_tool_names(names: &[String]) -> String {
    let mut unique: Vec<&str> = names.iter().map(String::as_str).collect();
    unique.sort_unstable();
    unique.dedup();
    match unique.len() {
        0 => String::new(),
        1 => unique[0].to_string(),
        2..=3 => unique.join(", "),
        count => format!("{} (+{} more)", unique[0], count - 1),
    }
}

impl BatchCycleTracker {
    pub(super) fn reset(&mut self) {
        self.recent.clear();
        self.consecutive_same_sig = 0;
        self.consecutive_same_outcome = 0;
        self.diagnosed_identical.clear();
        self.diagnosed_varying.clear();
        self.oscillation_diagnosed = None;
    }

    pub(super) fn record_workspace_change(&mut self) {
        self.workspace_epoch = self.workspace_epoch.saturating_add(1);
        self.consecutive_same_sig = 0;
        self.consecutive_same_outcome = 0;
        self.diagnosed_identical.clear();
        self.diagnosed_varying.clear();
        self.oscillation_diagnosed = None;
    }

    pub(super) fn record(&mut self, input: BatchStepInput) -> BatchCycleSignal {
        let weight = input.repeat_weight.max(1);
        let (prev_same_sig, prev_same_outcome) = match self.recent.back() {
            Some(prev) => {
                let same_sig =
                    prev.signature == input.signature && prev.epoch == self.workspace_epoch;
                let same_outcome = same_sig && prev.outcome_hash == input.outcome_hash;
                (same_sig, same_outcome)
            }
            None => (false, false),
        };
        if prev_same_sig {
            self.consecutive_same_sig = self.consecutive_same_sig.saturating_add(weight);
        } else {
            self.consecutive_same_sig = weight;
        }
        if prev_same_outcome {
            self.consecutive_same_outcome = self.consecutive_same_outcome.saturating_add(weight);
        } else {
            self.consecutive_same_outcome = weight;
        }

        if self.recent.len() == BATCH_CYCLE_WINDOW {
            self.recent.pop_front();
        }
        let offender = summarize_tool_names(&input.tool_names);
        let diag_key = (input.signature.clone(), self.workspace_epoch);
        let outcome_hash = input.outcome_hash;
        let kind = input.kind;
        let all_failed = input.all_failed;
        let failure_diagnostic_injected = input.failure_diagnostic_injected;
        self.recent.push_back(BatchStepRecord {
            signature: input.signature,
            tool_names: input.tool_names,
            outcome_hash,
            epoch: self.workspace_epoch,
            kind,
            weight,
        });

        let mut oscillation_active = false;
        if !prev_same_sig {
            let len = self.recent.len();
            for period in 2..=4 {
                if len < period * 3 {
                    continue;
                }
                let start = len - period;
                let pattern_vec: Vec<&BatchStepRecord> = self.recent.range(start..len).collect();
                if pattern_vec
                    .iter()
                    .all(|entry| entry.signature == pattern_vec[0].signature)
                {
                    continue;
                }
                if !pattern_vec
                    .iter()
                    .any(|entry| entry.kind == BatchStepKind::Mutating)
                {
                    continue;
                }
                if pattern_vec
                    .iter()
                    .any(|entry| entry.epoch != self.workspace_epoch)
                {
                    continue;
                }
                let mut repetitions = 1usize;
                while len >= (repetitions + 1) * period {
                    let block_start = len - (repetitions + 1) * period;
                    let matches = (0..period).all(|offset| {
                        self.recent.get(block_start + offset).is_some_and(|entry| {
                            let expected = pattern_vec[offset];
                            entry.signature == expected.signature
                                && entry.epoch == expected.epoch
                                && (expected.kind != BatchStepKind::Polling
                                    || entry.outcome_hash == expected.outcome_hash)
                        })
                    });
                    if matches {
                        repetitions += 1;
                    } else {
                        break;
                    }
                }
                if repetitions >= 3 {
                    oscillation_active = true;
                    let pattern_sigs: Vec<String> = pattern_vec
                        .iter()
                        .map(|entry| entry.signature.clone())
                        .collect();
                    let all_names: Vec<String> = pattern_vec
                        .iter()
                        .flat_map(|entry| entry.tool_names.iter().cloned())
                        .collect();
                    let osc_offender = summarize_tool_names(&all_names);
                    let already_diagnosed = self
                        .oscillation_diagnosed
                        .as_deref()
                        .is_some_and(|diag| is_rotation(diag, &pattern_sigs));
                    if repetitions >= 4 && already_diagnosed {
                        return BatchCycleSignal::FailOscillation {
                            offender: osc_offender,
                            period,
                            repetitions,
                        };
                    }
                    if !already_diagnosed && !failure_diagnostic_injected {
                        self.oscillation_diagnosed = Some(pattern_sigs);
                        return BatchCycleSignal::DiagnoseOscillation {
                            offender: osc_offender,
                            period,
                            repetitions,
                        };
                    }
                }
            }
        }

        if kind == BatchStepKind::Mutating && !all_failed && !oscillation_active {
            let window_same_outcome: usize = self
                .recent
                .iter()
                .filter(|record| {
                    record.signature == diag_key.0
                        && record.outcome_hash == outcome_hash
                        && record.epoch == self.workspace_epoch
                })
                .map(|record| record.weight)
                .sum();
            let identical_diagnosed = self.diagnosed_identical.contains(&diag_key);
            if identical_diagnosed
                && (self.consecutive_same_outcome >= 4 || window_same_outcome >= 5)
            {
                let (count, mode) = if self.consecutive_same_outcome >= 4 {
                    (self.consecutive_same_outcome, RepeatMode::SameOutcome)
                } else {
                    (window_same_outcome, RepeatMode::WindowRepeat)
                };
                return BatchCycleSignal::FailIdentical {
                    offender,
                    count,
                    mode,
                };
            }
            if !identical_diagnosed && !failure_diagnostic_injected {
                if self.consecutive_same_outcome >= 3 {
                    self.diagnosed_identical.insert(diag_key);
                    return BatchCycleSignal::DiagnoseIdentical {
                        offender,
                        count: self.consecutive_same_outcome,
                        mode: RepeatMode::SameOutcome,
                    };
                }
                if window_same_outcome >= 4 {
                    self.diagnosed_identical.insert(diag_key);
                    return BatchCycleSignal::DiagnoseIdentical {
                        offender,
                        count: window_same_outcome,
                        mode: RepeatMode::WindowRepeat,
                    };
                }
            }

            let varying_diagnosed = self.diagnosed_varying.contains(&diag_key);
            if varying_diagnosed && self.consecutive_same_sig >= 7 {
                return BatchCycleSignal::FailIdentical {
                    offender,
                    count: self.consecutive_same_sig,
                    mode: RepeatMode::VaryingOutcome,
                };
            }
            if !varying_diagnosed && !failure_diagnostic_injected && self.consecutive_same_sig >= 5
            {
                self.diagnosed_varying.insert(diag_key);
                return BatchCycleSignal::DiagnoseIdentical {
                    offender,
                    count: self.consecutive_same_sig,
                    mode: RepeatMode::VaryingOutcome,
                };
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
        outcome_hash: u64,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) -> ReadSignal {
        if DYNAMIC_POLLING_TOOLS.contains(&name) {
            return ReadSignal::None;
        }
        let count = self.read_tracker.record_read(name, args, outcome_hash);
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
    AllowedOnce(Vec<OutsideRoot>),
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

fn sandbox_denial_summary(stderr: &str) -> &str {
    const MARKERS: [&str; 6] = [
        "operation not permitted",
        "read-only file system",
        "permission denied",
        "eperm",
        "eacces",
        "erofs",
    ];
    stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .find(|line| {
            let lower = line.to_ascii_lowercase();
            MARKERS.iter().any(|marker| lower.contains(marker))
        })
        .or_else(|| stderr.lines().map(str::trim).find(|line| !line.is_empty()))
        .unwrap_or("write access denied")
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
                sandbox_denial_summary(&run.observation.stderr)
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
            .unwrap_or_else(|()| Ok(tool_budget_exceeded(clock.limit_secs())));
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

    fn oneshot_outside(&self) -> &[OutsideRoot] {
        match &self.authorization {
            Authorization::AllowedOnce(roots) => roots.as_slice(),
            _ => &[],
        }
    }
}

pub(super) struct StepBatchSummary {
    pub(super) signature: String,
    pub(super) tool_names: Vec<String>,
    pub(super) outcome_hash: u64,
    pub(super) kind: BatchStepKind,
    pub(super) repeat_weight: usize,
    pub(super) edit_batch: bool,
    pub(super) workspace_changed: bool,
    pub(super) all_failed: bool,
    pub(super) failure_diagnostic_injected: bool,
}

pub(super) struct StepExecutionSummary {
    pub(super) batch: Option<StepBatchSummary>,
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
                    batch: None,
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
                let tool = self.tools.iter().find(|tool| tool.contain(&tc.fn_name));
                let spec = tool.and_then(|tool| tool.permission_spec(&tc.fn_name));
                let resources = tool
                    .map(|tool| tool.permission_resources(&tc.fn_name, &args_str))
                    .unwrap_or_default();
                if resources.len() > 1 {
                    self.authorize_batch(
                        &tc.fn_name,
                        &args_str,
                        effect,
                        spec,
                        &resources,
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
                    let resource = resources.into_iter().next();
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
                }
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
            projection_cache: &mut self.projection_cache,
            chat_history: &mut self.chat_history,
            provider: &mut self.provider,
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
                    let temp_outside = plans[cursor].oneshot_outside().to_vec();
                    if !temp_outside.is_empty() {
                        outside_grants.sync_to(tools, &temp_outside);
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
                        .unwrap_or_else(|()| Ok(tool_budget_exceeded(clock.limit_secs())))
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
                    if !temp_outside.is_empty() {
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
                .flat_map(|plan| plan.oneshot_outside().iter().cloned())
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
                    let timeout = tool_budget_exceeded(clock.limit_secs());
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
        let mut batch_images: Vec<ToolImage> = Vec::new();
        let mut step_any_failure = false;
        let mut step_any_success = false;
        let mut step_last_failure: Option<(String, String)> = None;
        let mut step_call_records: Vec<(String, u64)> = Vec::with_capacity(plans.len());
        let mut call_counts: HashMap<String, usize> = HashMap::new();
        let mut step_tool_names: Vec<String> = Vec::with_capacity(plans.len());
        let mut step_all_read = true;
        let mut step_has_polling = false;
        let mut step_edit_batch = !plans.is_empty();
        let mut workspace_cd_succeeded = false;
        let mut failure_diagnostic_injected = false;
        self.failure_tracker.begin_step();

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

            let workspace_root = self.harness.as_ref().map(|h| h.policy.workspace_root());
            let repair_hint = argument_repair_hint(
                &self.tools,
                &tool_call.fn_name,
                &args_str,
                &observation,
                workspace_root,
            );
            let obs_hash = hash_tool_observation(&tool_call.fn_name, &observation);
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
            let sig_part = format!(
                "{}:{}",
                tool_call.fn_name,
                crate::tool_args::canonical_json_args(&args_str)
            );
            *call_counts.entry(sig_part.clone()).or_insert(0) += 1;
            step_call_records.push((sig_part, obs_hash));
            step_tool_names.push(tool_call.fn_name.clone());
            if effect != EffectClass::Read {
                step_all_read = false;
            }
            if DYNAMIC_POLLING_TOOLS.contains(&tool_call.fn_name.as_str()) {
                step_has_polling = true;
            }
            if !matches!(
                tool_call.fn_name.as_str(),
                "code-edit_file" | "code-write_file"
            ) {
                step_edit_batch = false;
            }

            if effect == EffectClass::Read && matches!(status, ItemStatus::Succeeded) {
                match self
                    .note_repeated_read(&tool_call.fn_name, &args_str, obs_hash, event_tx)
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
            {
                for path in crate::tool_args::tool_write_paths(&args_str) {
                    if should_collect_post_edit_diagnostics(
                        self.post_edit_diagnostics,
                        status,
                        &tool_call.fn_name,
                        Some(&path),
                        self.diagnostics_allowed(&path),
                    ) && let Some(text) = collect_post_edit_diagnostics(&self.tools, &path).await
                    {
                        batch_notes.push(format!("diagnostics for {path}:\n{text}"));
                    }
                }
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

            if let Some(mut run) = run {
                if matches!(status, ItemStatus::Succeeded | ItemStatus::Stopped)
                    && !run.images.is_empty()
                {
                    let remaining = MAX_TOOL_IMAGES_PER_STEP.saturating_sub(batch_images.len());
                    if remaining > 0 {
                        batch_images.extend(run.images.drain(..run.images.len().min(remaining)));
                    }
                }
                if !run.file_changes.is_empty() {
                    let real_changes = run
                        .file_changes
                        .iter()
                        .filter(|diff| !diff.unified_diff.is_empty())
                        .count();
                    self.file_changes_this_step =
                        self.file_changes_this_step.saturating_add(real_changes);
                    if real_changes > 0 {
                        self.failure_tracker.record_workspace_change();
                    }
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
                                failure_diagnostic_injected = true;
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
                            if tool_call.fn_name == WORKSPACE_CD_TOOL
                                && matches!(status, ItemStatus::Succeeded)
                            {
                                workspace_cd_succeeded = true;
                                self.failure_tracker.record_workspace_change();
                            }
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
                    failure_diagnostic_injected = true;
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

        if !batch_images.is_empty() && !self.active_model_supports_vision() {
            for image in batch_images.drain(..) {
                let label = image.name.as_deref().unwrap_or("image");
                batch_notes.push(format!(
                    "[image {label} omitted: active model '{}' does not support vision; switch worker/critic to a vision-capable model]",
                    self.model
                ));
            }
        }

        if !batch_notes.is_empty() || !batch_images.is_empty() {
            if let Some(harness) = &self.harness {
                let mut content: Vec<ContentBlock> =
                    batch_notes.into_iter().map(ContentBlock::Text).collect();
                if !batch_images.is_empty() {
                    if content.is_empty() {
                        content.push(ContentBlock::Text(
                            "Attached image(s) returned by tool call:".to_string(),
                        ));
                    }
                    for image in batch_images {
                        let label = image.name.as_deref().unwrap_or("image");
                        let Some(mime_type) = ImageMime::parse(&image.mime_type) else {
                            content.push(ContentBlock::Text(format!(
                                "[image {label} was not attached: unsupported type {}]",
                                image.mime_type
                            )));
                            continue;
                        };
                        match harness
                            .session
                            .put_image(image.data_base64, mime_type)
                            .await
                        {
                            Ok(blob_key) => content.push(ContentBlock::Image(ImageRef {
                                blob_key,
                                mime_type,
                                name: image.name,
                            })),
                            Err(error) => {
                                let _ = event_tx.send(AgentEvent::Error {
                                    code: ErrorCode::Internal,
                                    message: format!(
                                        "failed to store tool image {label}: {error:#}"
                                    ),
                                });
                                content.push(ContentBlock::Text(format!(
                                    "[image {label} could not be stored and was not sent]"
                                )));
                            }
                        }
                    }
                }
                self.log_event(
                    event_tx,
                    SessionEvent::UserMessage {
                        source: InputSource::RuntimeContext,
                        content,
                    },
                )
                .await;
            } else if !batch_images.is_empty() {
                let mut parts: Vec<genai::chat::ContentPart> = batch_notes
                    .into_iter()
                    .map(genai::chat::ContentPart::Text)
                    .collect();
                if parts.is_empty() {
                    parts.push(genai::chat::ContentPart::Text(
                        "Attached image(s) returned by tool call:".to_string(),
                    ));
                }
                for image in batch_images {
                    parts.push(genai::chat::ContentPart::from_binary_base64(
                        image.mime_type,
                        image.data_base64,
                        image.name,
                    ));
                }
                self.chat_history
                    .push(ChatMessage::user(genai::chat::MessageContent::from_parts(
                        parts,
                    )));
            }
        }

        let stop_reason = if cancel.is_cancelled() {
            None
        } else {
            stop_reason
        };

        let batch = if step_call_records.is_empty() {
            None
        } else {
            let mut sig_parts: Vec<String> = step_call_records
                .iter()
                .map(|(sig, _)| sig.clone())
                .collect();
            sig_parts.sort();
            sig_parts.dedup();
            let signature = sig_parts.join("|");
            step_call_records.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            step_call_records.dedup();
            let mut outcome_hash = FNV_OFFSET_BASIS;
            for (sig, obs_hash) in &step_call_records {
                fnv1a_update(&mut outcome_hash, sig.as_bytes());
                fnv1a_update(&mut outcome_hash, b"\0");
                fnv1a_update(&mut outcome_hash, &obs_hash.to_le_bytes());
                fnv1a_update(&mut outcome_hash, b"\0");
            }
            let kind = if step_all_read {
                if step_has_polling {
                    BatchStepKind::Polling
                } else {
                    BatchStepKind::ReadOnly
                }
            } else {
                BatchStepKind::Mutating
            };
            let repeat_weight = call_counts.values().copied().max().unwrap_or(1);
            Some(StepBatchSummary {
                signature,
                tool_names: step_tool_names,
                outcome_hash,
                kind,
                repeat_weight,
                edit_batch: step_edit_batch,
                workspace_changed: self.file_changes_this_step > 0 || workspace_cd_succeeded,
                all_failed: step_any_failure && !step_any_success,
                failure_diagnostic_injected,
            })
        };

        Ok(StepExecutionSummary {
            batch,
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
                    Some(path) => Authorization::AllowedOnce(vec![OutsideRoot::for_action(
                        check.action,
                        path.to_path_buf(),
                    )]),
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
                                Authorization::AllowedOnce(vec![OutsideRoot::for_action(
                                    check.action,
                                    path.to_path_buf(),
                                )])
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

    #[allow(clippy::too_many_arguments)]
    async fn authorize_batch(
        &mut self,
        fn_name: &str,
        args: &str,
        effect: EffectClass,
        spec: Option<ToolPermissionSpec>,
        raw_resources: &[String],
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

        let Some(harness) = self.harness.as_ref() else {
            return Authorization::Allowed;
        };
        let mode = harness.policy.mode();
        let checks_outside = spec.is_some_and(|s| {
            matches!(
                s.action,
                meerai_core::PermissionAction::Read | meerai_core::PermissionAction::Edit
            )
        });

        let mut resources: Vec<String> = Vec::with_capacity(raw_resources.len());
        for raw in raw_resources {
            if !resources.iter().any(|existing| existing == raw) {
                resources.push(raw.clone());
            }
        }

        struct BatchEntry {
            check: PermissionCheck,
            outside: Option<PathBuf>,
            outside_forced: bool,
            matched: Option<meerai_policy::Effect>,
            decision: Decision,
            denied_by_rule: bool,
            denied_by_external_rule: bool,
        }

        let mut entries: Vec<BatchEntry> = Vec::with_capacity(resources.len());
        for resource in resources {
            let check = permission_check(fn_name, args, effect, spec, Some(resource));
            let outside = checks_outside
                .then(|| {
                    outside_workspace(
                        &harness.policy.workspace_roots_for(check.action),
                        &check.resource,
                    )
                })
                .flatten();
            let matched = harness.policy.matched_effect(&check);
            let ext_effect = outside
                .as_deref()
                .and_then(|path| harness.policy.external_directory_effect(path));
            let mut decision = harness.policy.decide(&check);
            let plan_denies = harness.policy.plan_denies(&check);
            let mut denied_by_rule = !plan_denies
                && matched == Some(meerai_policy::Effect::Deny)
                && matches!(decision, Decision::Deny { .. });
            let mut denied_by_external_rule = false;

            if auto_approve_safe_shell(&check, &decision, matched, mode) {
                decision = Decision::Allow;
            }
            if let Some(path) = outside.as_deref() {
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
            let outside_forced =
                outside.is_some() && ext_effect != Some(meerai_policy::Effect::Allow);
            entries.push(BatchEntry {
                check,
                outside,
                outside_forced,
                matched,
                decision,
                denied_by_rule,
                denied_by_external_rule,
            });
        }

        let pre_report = self
            .run_hook(
                HookEvent::PreToolUse,
                HookArgs {
                    turn_id: Some(turn_id),
                    tool_name: Some(fn_name),
                    tool_input: Some(args),
                    ..HookArgs::default()
                },
                event_tx,
            )
            .await;
        for entry in &mut entries {
            entry.decision = apply_hook_decision(
                entry.decision.clone(),
                entry.matched,
                mode,
                entry.outside_forced,
                &pre_report,
            );
        }

        if entries
            .iter()
            .any(|entry| matches!(entry.decision, Decision::Ask))
        {
            let perm_report = self
                .run_hook(
                    HookEvent::PermissionRequest,
                    HookArgs {
                        turn_id: Some(turn_id),
                        tool_name: Some(fn_name),
                        tool_input: Some(args),
                        ..HookArgs::default()
                    },
                    event_tx,
                )
                .await;
            for entry in &mut entries {
                if matches!(entry.decision, Decision::Ask) {
                    entry.decision = apply_hook_decision(
                        entry.decision.clone(),
                        entry.matched,
                        mode,
                        entry.outside_forced,
                        &perm_report,
                    );
                }
            }
        }

        for entry in &entries {
            if let Decision::Deny { reason } = &entry.decision {
                let target = if entry.check.resource.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", entry.check.resource)
                };
                let message = if (entry.denied_by_rule && entry.outside.is_none())
                    || entry.denied_by_external_rule
                {
                    format!(
                        "{reason}{target}: no approval can override a deny rule for this resource; change the policy rule to allow it"
                    )
                } else {
                    format!("{reason}{target}")
                };
                return Authorization::Refused(message);
            }
        }

        if mode == meerai_policy::ApprovalMode::Auto
            && !self.auto_approved_notified
            && entries.iter().any(|entry| {
                matches!(entry.decision, Decision::Allow)
                    && entry.matched.is_none()
                    && matches!(
                        entry.check.effect,
                        EffectClass::Execute | EffectClass::External
                    )
            })
        {
            self.auto_approved_notified = true;
            let _ = event_tx.send(AgentEvent::AutoApproved {
                tool: fn_name.to_string(),
                effect,
            });
        }

        let mut allowed_once: Vec<OutsideRoot> = Vec::new();
        let mut ask_indices: Vec<usize> = Vec::new();
        for (idx, entry) in entries.iter().enumerate() {
            match entry.decision {
                Decision::Allow => {
                    if let Some(path) = entry
                        .outside
                        .as_deref()
                        .filter(|path| !self.outside_grants.is_granted(entry.check.action, path))
                    {
                        allowed_once.push(OutsideRoot::for_action(
                            entry.check.action,
                            path.to_path_buf(),
                        ));
                    }
                }
                Decision::Ask => ask_indices.push(idx),
                Decision::Deny { .. } => {}
            }
        }

        if ask_indices.is_empty() {
            return if allowed_once.is_empty() {
                Authorization::Allowed
            } else {
                Authorization::AllowedOnce(allowed_once)
            };
        }

        let has_channel = inbox.is_some();
        let request_id = RequestId::new();
        let first_preview = approval_preview_for(&entries[ask_indices[0]].check);
        let title = if ask_indices.len() == 1 {
            first_preview.title
        } else {
            format!("{} ({} paths)", fn_name, ask_indices.len())
        };
        let mut detail_lines: Vec<String> = Vec::new();
        for &idx in &ask_indices {
            let entry = &entries[idx];
            let label = if entry.check.resource.is_empty() {
                ".".to_string()
            } else {
                entry.check.resource.clone()
            };
            if let Some(path) = entry.outside.as_deref() {
                detail_lines.push(format!("{label}\noutside workspace: {}", path.display()));
            } else {
                detail_lines.push(label);
            }
        }
        let preview = ApprovalPreview {
            title,
            detail: detail_lines.join("\n"),
        };
        let request = ApprovalRequest {
            request_id: request_id.clone(),
            turn_id: turn_id.clone(),
            kind: ApprovalKind::ToolCall,
            preview,
            effect: Some(effect),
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
            Some(fn_name.to_string()),
            event_tx,
        );
        let outcome = self
            .await_decision(&request_id, event_tx, cancel, inbox, clock)
            .await;

        match outcome.decision {
            ApprovalDecision::Accept | ApprovalDecision::AcceptForSession => {
                if let Some(scope) = outcome.scope {
                    if let Some(harness) = &self.harness {
                        for &idx in &ask_indices {
                            let entry = &entries[idx];
                            harness.policy.record_grant(meerai_policy::Grant {
                                action: entry.check.action,
                                resource: entry.check.resource.clone(),
                                scope,
                            });
                            if let Some(path) = entry.outside.as_deref() {
                                self.outside_grants.grant(entry.check.action, path, scope);
                            }
                        }
                    }
                    self.outside_grants.sync_to(&self.tools, &[]);
                } else {
                    for &idx in &ask_indices {
                        let entry = &entries[idx];
                        if let Some(path) = entry.outside.as_deref() {
                            allowed_once.push(OutsideRoot::for_action(
                                entry.check.action,
                                path.to_path_buf(),
                            ));
                        }
                    }
                }
                if allowed_once.is_empty() {
                    Authorization::Allowed
                } else {
                    Authorization::AllowedOnce(allowed_once)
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
            projection_cache: &mut self.projection_cache,
            chat_history: &mut self.chat_history,
            provider: &mut self.provider,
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
        match apply_spill(text, max_inline_tokens, blobs).await {
            meerai_session::SpillOutcome::Unchanged { .. } => None,
            meerai_session::SpillOutcome::Failed { warning, .. } => {
                self.log_event(
                    event_tx,
                    SessionEvent::Error {
                        code: ErrorCode::Internal,
                        message: warning,
                        retryable: false,
                    },
                )
                .await;
                None
            }
            meerai_session::SpillOutcome::Spilled {
                retained,
                bytes_omitted,
                blob_key,
            } => {
                self.log_event(
                    event_tx,
                    SessionEvent::SpillApplied {
                        call_id: call_id.clone(),
                        bytes_omitted,
                        blob_key,
                    },
                )
                .await;
                Some(retained)
            }
        }
    }
}

struct DecisionCtx<'a> {
    harness: &'a mut Option<AgentHarness>,
    tools: &'a [Box<dyn Toolset>],
    hooks: &'a mut Arc<HookEngine>,
    pending_steers: &'a mut VecDeque<String>,
    pending_compact: &'a mut Option<PendingCompaction>,
    projection_overrides: &'a mut ProjectionOverrides,
    projection_cache: &'a mut Option<ProjectionCache>,
    chat_history: &'a mut Vec<ChatMessage>,
    provider: &'a mut Option<String>,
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
                *self.projection_cache = None;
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
                    let next_effort = harness.config.effort;
                    let next_temp = harness.config.temperature;
                    let _ = harness
                        .session
                        .set_sampling(next_effort.map(|e| e.wire().to_string()), next_temp)
                        .await;
                    let _ = event_tx.send(AgentEvent::SamplingUpdated {
                        effort: next_effort,
                        temperature: next_temp,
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
            if let Some(harness) = self.harness.as_mut() {
                if let Some(tokens) = context_window_tokens {
                    harness.config.context_window_tokens = tokens;
                }
                harness.config.effort_levels = effort_levels;
                let bare = self
                    .model
                    .rsplit_once("::")
                    .map(|(_, bare)| bare)
                    .unwrap_or(self.model.as_str());
                let _ = harness.session.set_model(bare.to_string()).await;
                if let Some(provider) = self.provider.as_deref() {
                    let _ = harness.session.set_provider(provider.to_string()).await;
                }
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
    if clock.has_deadline() && clock.remaining().is_none() {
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
        parent_provider: ctx.provider.clone(),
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
    let has_deadline = clock.has_deadline();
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

fn is_non_file_url(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    [
        "http://", "https://", "ws://", "wss://", "about:", "data:", "blob:",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}

fn outside_workspace(
    workspaces: &[&std::path::Path],
    resource: &str,
) -> Option<std::path::PathBuf> {
    use std::path::{Component, Path, PathBuf};

    let workspace = *workspaces.first()?;
    let raw = resource.trim();
    if raw.is_empty() || is_non_file_url(raw) {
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

fn args_contain_xml_markup(args: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(args) else {
        return false;
    };
    let Some(map) = value.as_object() else {
        return false;
    };
    for (key, val) in map {
        let Some(text) = val.as_str() else {
            continue;
        };
        let lower = text.to_ascii_lowercase();
        if lower.contains("</parameter")
            || lower.contains("</invoke")
            || lower.contains("</function")
        {
            return true;
        }
        if matches!(
            key.as_str(),
            "path" | "file" | "file_path" | "dir" | "directory" | "root"
        ) && text.trim_start().starts_with('>')
        {
            return true;
        }
    }
    false
}

fn parse_missing_module_error(message: &str) -> Option<(String, Option<String>)> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r#"Cannot find module ['"]([^'"]+)['"](?:\s+from\s+['"]([^'"]+)['"])?"#)
            .expect("valid missing module regex")
    });
    let caps = re.captures(message)?;
    let spec = caps.get(1)?.as_str().trim().to_string();
    if spec.is_empty() {
        return None;
    }
    let from = caps.get(2).map(|m| m.as_str().trim().to_string());
    Some((spec, from))
}

fn normalized_module_suffix(spec: &str) -> String {
    let mut s = spec.trim().replace('\\', "/");
    while let Some(rest) = s
        .strip_prefix("./")
        .or_else(|| s.strip_prefix("../"))
        .or_else(|| s.strip_prefix('/'))
    {
        s = rest.to_string();
    }
    for ext in [".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"] {
        if let Some(stripped) = s.strip_suffix(ext) {
            s = stripped.to_string();
            break;
        }
    }
    s.trim_end_matches("/index").to_string()
}

fn relative_import_path(from_dir: &Path, target: &Path) -> Option<String> {
    let from_parts: Vec<_> = from_dir.components().collect();
    let target_parts: Vec<_> = target.components().collect();
    let mut common = 0usize;
    while common < from_parts.len()
        && common < target_parts.len()
        && from_parts[common] == target_parts[common]
    {
        common += 1;
    }
    let mut rel = String::new();
    let up = from_parts.len().saturating_sub(common);
    if up == 0 {
        rel.push_str("./");
    } else {
        for _ in 0..up {
            rel.push_str("../");
        }
    }
    for (idx, part) in target_parts[common..].iter().enumerate() {
        if idx > 0 {
            rel.push('/');
        }
        rel.push_str(&part.as_os_str().to_string_lossy());
    }
    (!rel.is_empty()).then_some(rel)
}

fn find_matching_module_files(
    workspace_root: &Path,
    spec: &str,
    from_file: Option<&str>,
) -> Vec<String> {
    const MAX_DEPTH: usize = 8;
    const MAX_VISITED: usize = 2_000;
    const MAX_RESULTS: usize = 5;
    let Ok(canonical_root) = std::fs::canonicalize(workspace_root) else {
        return Vec::new();
    };
    let suffix = normalized_module_suffix(spec).to_ascii_lowercase();
    let target_stem = suffix
        .rsplit('/')
        .next()
        .unwrap_or(suffix.as_str())
        .to_string();
    if target_stem.is_empty() {
        return Vec::new();
    }
    let from_dir = from_file.and_then(|raw| {
        let p = Path::new(raw);
        let candidate = if p.is_absolute() {
            p.to_path_buf()
        } else {
            canonical_root.join(p)
        };
        let parent = candidate.parent()?;
        let canonical_parent = std::fs::canonicalize(parent).ok()?;
        canonical_parent
            .starts_with(&canonical_root)
            .then_some(canonical_parent)
    });

    let mut stack = vec![(canonical_root.clone(), 0usize)];
    let mut visited = 0usize;
    let mut matches: Vec<(u8, String, PathBuf)> = Vec::new();
    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_DEPTH || visited >= MAX_VISITED {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited >= MAX_VISITED {
                break;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            let path = entry.path();
            if ft.is_dir() {
                if matches!(
                    name_str.as_ref(),
                    ".git"
                        | "node_modules"
                        | "target"
                        | "dist"
                        | "build"
                        | ".meerai"
                        | ".next"
                        | ".cache"
                        | "out"
                ) {
                    continue;
                }
                stack.push((path, depth + 1));
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let Ok(rel_path) = path.strip_prefix(&canonical_root) else {
                continue;
            };
            let rel_str = rel_path.to_string_lossy().replace('\\', "/");
            let rel_no_ext = normalized_module_suffix(&rel_str).to_ascii_lowercase();
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let rank = if !suffix.is_empty() && rel_no_ext.ends_with(&suffix) {
                Some(0)
            } else if stem == target_stem {
                Some(1)
            } else if target_stem.len() >= 2 && stem.contains(&target_stem) {
                Some(2)
            } else {
                None
            };
            if let Some(rank) = rank {
                matches.push((rank, rel_str, path));
            }
        }
    }
    matches.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    matches.truncate(MAX_RESULTS);
    matches
        .into_iter()
        .map(|(_, rel_str, abs_path)| {
            if let Some(ref fd) = from_dir
                && let Some(imp) = relative_import_path(fd, &abs_path)
            {
                format!("{imp} ({rel_str})")
            } else {
                rel_str
            }
        })
        .collect()
}

fn missing_module_hint(
    fn_name: &str,
    message: &str,
    workspace_root: Option<&Path>,
) -> Option<String> {
    if !matches!(fn_name, "code-shell" | "sac-run_script") {
        return None;
    }
    let (spec, from_file) = parse_missing_module_error(message)?;
    let from_clause = from_file
        .as_deref()
        .map(|f| format!(" (from '{f}')"))
        .unwrap_or_default();
    if let Some(root) = workspace_root {
        let suggestions = find_matching_module_files(root, &spec, from_file.as_deref());
        if !suggestions.is_empty() {
            return Some(format!(
                "Module '{spec}' was not found{from_clause}. Matching workspace file(s): {}",
                suggestions.join(", ")
            ));
        }
    }
    Some(format!(
        "Module '{spec}' was not found{from_clause}. No matching file exists in the workspace — verify the path or list the directory before retrying."
    ))
}

fn extract_missing_path(message: &str) -> Option<&str> {
    if let Some(rest) = message
        .split_once("path does not exist:")
        .map(|(_, tail)| tail)
    {
        let cleaned = rest
            .split(" (workspace root:")
            .next()
            .unwrap_or(rest)
            .trim();
        return (!cleaned.is_empty()).then_some(cleaned);
    }
    if let Some(rest) = message
        .split_once("file does not exist:")
        .map(|(_, tail)| tail)
    {
        let cleaned = rest.lines().next().unwrap_or(rest).trim();
        return (!cleaned.is_empty()).then_some(cleaned);
    }
    if let Some(rest) = message
        .split_once("script file not found:")
        .map(|(_, tail)| tail)
    {
        let cleaned = rest.lines().next().unwrap_or(rest).trim();
        return (!cleaned.is_empty()).then_some(cleaned);
    }
    None
}

fn common_tool_repair_hint(
    fn_name: &str,
    message: &str,
    workspace_root: Option<&Path>,
) -> Option<String> {
    if let Some(hint) = missing_module_hint(fn_name, message, workspace_root) {
        return Some(hint);
    }
    if matches!(fn_name, "code-shell" | "sac-run_script") {
        if let Some(rest) = message
            .split_once("ModuleNotFoundError: No module named ")
            .map(|(_, tail)| tail)
        {
            let module = rest
                .trim_start()
                .trim_start_matches(['\'', '"'])
                .split(['\'', '"', '\n', ' '])
                .next()
                .unwrap_or("")
                .trim();
            if !module.is_empty() {
                if fn_name == "sac-run_script" {
                    return Some(format!(
                        "Python module '{module}' was not found under `sac-run_script` (`python3 -I -B` runs in isolated mode without user site-packages or the workspace directory on `sys.path`). Use the standard library, insert the local path into `sys.path`, or run with the project's python/venv via `code-shell`."
                    ));
                }
                return Some(format!(
                    "Python module '{module}' is not installed in the active environment. Check which python/venv/uv environment has it before retrying."
                ));
            }
        }
        if fn_name == "code-shell" {
            let lower = message.to_ascii_lowercase();
            if lower.contains("command not found")
                || lower.contains("not recognized as an internal or external command")
            {
                return Some(
                    "The requested executable was not found on PATH. Verify availability with `command -v <name>` (or use the project's bundled binary / runner) instead of retrying the same command."
                        .to_string(),
                );
            }
            return None;
        }
    }
    if let Some(path) = message
        .split_once("path is a directory:")
        .map(|(_, tail)| tail.lines().next().unwrap_or(tail).trim())
        .filter(|s| !s.is_empty())
    {
        return Some(format!(
            "'{path}' is a directory, not a file. Use `code-list_dir(path: \"{path}\")` or `code-glob(path: \"{path}\")` instead."
        ));
    }
    if let Some(path) = message
        .split_once("path is not a directory:")
        .map(|(_, tail)| tail.lines().next().unwrap_or(tail).trim())
        .filter(|s| !s.is_empty())
    {
        return Some(format!(
            "'{path}' is a file, not a directory. Use `code-read_file(path: \"{path}\")` or `code-grep(path: \"{path}\", pattern: \"...\")` instead."
        ));
    }
    if fn_name == "code-grep" && message.contains("invalid pattern:") {
        return Some(
            "The regex pattern failed to compile. Escape regex metacharacters (such as `(`, `)`, `[`, `]`, `.`, `{`, `}`, `*`, `+`, `?`, `|`) or use a simpler literal pattern."
                .to_string(),
        );
    }
    if (fn_name == "code-grep"
        && (message.contains("invalid include glob:") || message.contains("invalid exclude glob:")))
        || (fn_name == "code-glob"
            && (message.contains("invalid glob pattern:")
                || message.contains("invalid exclude glob:")))
    {
        return Some(
            "The glob pattern is invalid. Use a standard glob such as `\"*.ts\"`, `\"**/*.rs\"`, or `\"src/**\"`."
                .to_string(),
        );
    }
    if let Some(missing) = extract_missing_path(message) {
        if let Some(root) = workspace_root {
            let suggestions = find_matching_module_files(root, missing, None);
            if !suggestions.is_empty() {
                return Some(format!(
                    "Path '{missing}' does not exist. Matching workspace file(s): {}. Retry `{fn_name}` with the exact path.",
                    suggestions.join(", ")
                ));
            }
        }
        return Some(format!(
            "Path '{missing}' does not exist. No matching file exists in the workspace — call `code-glob` or `code-list_dir` to find the correct path before retrying `{fn_name}`."
        ));
    }
    None
}

fn argument_repair_hint(
    tools: &[Box<dyn Toolset>],
    fn_name: &str,
    args: &str,
    observation: &ToolObservation,
    workspace_root: Option<&Path>,
) -> Option<String> {
    if observation.status != ObservationStatus::Error {
        return None;
    }
    let combined;
    let message = if observation.stderr.is_empty() {
        observation.stdout.as_str()
    } else if observation.stdout.is_empty() {
        observation.stderr.as_str()
    } else {
        combined = format!("{}\n{}", observation.stderr, observation.stdout);
        combined.as_str()
    };
    if args_contain_xml_markup(args) {
        let error = &message[..floor_char_boundary(message, 2_048)];
        return Some(format!(
            "Tool '{fn_name}' received stray XML markup in its arguments (for example a leading '>' or closing '</parameter>' tag). Retry with clean JSON values and plain relative paths.\nError: {error}"
        ));
    }
    if let Some(hint) = common_tool_repair_hint(fn_name, message, workspace_root) {
        return Some(hint);
    }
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
mod tests {
    use super::*;

    #[test]
    fn workspace_path_hints_and_outside_workspace_detection() {
        let dir = tempfile::tempdir().unwrap();
        let probe_dir = dir.path().join(".meerai/tmp");
        let rules_dir = dir.path().join("src/rules");
        std::fs::create_dir_all(&probe_dir).unwrap();
        std::fs::create_dir_all(&rules_dir).unwrap();
        std::fs::write(rules_dir.join("m13-defense.ts"), "export const x = 1;").unwrap();
        let probe = probe_dir.join("pan-probe.ts");
        std::fs::write(&probe, "").unwrap();

        let err = format!(
            "command failed with exit code 1 error: Cannot find module '../../src/rules/m13' from '{}'",
            probe.display()
        );
        let found = missing_module_hint("code-shell", &err, Some(dir.path())).unwrap();
        assert!(found.contains("../../src/rules/m13-defense.ts (src/rules/m13-defense.ts)"));
        let missing_err = format!(
            "Cannot find module '../../src/rules/does-not-exist' from '{}'",
            probe.display()
        );
        let absent = missing_module_hint("code-shell", &missing_err, Some(dir.path())).unwrap();
        assert!(absent.contains("No matching file exists in the workspace"));
        let missing_path_hint = common_tool_repair_hint(
            "code-read_file",
            "path does not exist: src/rules/m13.ts (workspace root: /repo)",
            Some(dir.path()),
        )
        .unwrap();
        assert!(missing_path_hint.contains("src/rules/m13-defense.ts"));
        let is_dir =
            common_tool_repair_hint("code-read_file", "path is a directory: src", None).unwrap();
        assert!(is_dir.contains("code-list_dir(path: \"src\")"));
        let not_dir =
            common_tool_repair_hint("code-list_dir", "path is not a directory: src/a.ts", None)
                .unwrap();
        assert!(not_dir.contains("code-read_file(path: \"src/a.ts\")"));
        let cmd_nf =
            common_tool_repair_hint("code-shell", "bash: foo: command not found", None).unwrap();
        assert!(cmd_nf.contains("command -v"));
        let bad_re =
            common_tool_repair_hint("code-grep", "invalid pattern: unclosed group", None).unwrap();
        assert!(bad_re.contains("Escape regex metacharacters"));
        let sac_py = common_tool_repair_hint(
            "sac-run_script",
            "script failed with exit code 1\nModuleNotFoundError: No module named 'yaml'",
            None,
        )
        .unwrap();
        assert!(sac_py.contains("python3 -I -B"));
        let sac_missing = common_tool_repair_hint(
            "sac-run_script",
            "script file not found: src/rules/m13.ts",
            Some(dir.path()),
        )
        .unwrap();
        assert!(sac_missing.contains("src/rules/m13-defense.ts"));

        let workspace = Path::new("/repo");
        let roots = [workspace];
        for allowed in [
            "dist",
            "http://127.0.0.1:5173/",
            "http://127.0.0.1:5173/a/../b",
            "https://example.com/x/../y",
        ] {
            assert_eq!(outside_workspace(&roots, allowed), None, "for {allowed}");
        }
        assert!(outside_workspace(&roots, "/").is_some());
        assert!(outside_workspace(&roots, "../outside").is_some());
    }

    #[test]
    fn failure_streak_batch_cycle_and_read_trackers() {
        let mut fail_tracker = FailureTracker::default();
        let fail_args = r#"{"language":"python","path":"probe.py"}"#;
        let fail_err = "script failed with exit code 1\nAssertionError: line 12";
        assert_eq!(
            fail_tracker.record_failure("sac-run_script", fail_args, fail_err),
            BreakerSignal::None
        );
        assert_eq!(
            fail_tracker.record_failure("sac-run_script", fail_args, fail_err),
            BreakerSignal::None
        );
        assert_eq!(
            fail_tracker.record_failure("sac-run_script", fail_args, fail_err),
            BreakerSignal::InjectDiagnostic(DiagnosticReason::Identical)
        );
        fail_tracker.record_workspace_change();
        fail_tracker.begin_step();
        assert_eq!(
            fail_tracker.record_failure("sac-run_script", fail_args, fail_err),
            BreakerSignal::InjectDiagnostic(DiagnosticReason::SameToolError(4))
        );
        fail_tracker.begin_step();
        assert_eq!(
            fail_tracker.record_failure("sac-run_script", fail_args, fail_err),
            BreakerSignal::FailTurn(BreakerKind::RepeatedSameToolError)
        );

        let obs1 = ToolObservation::success(
            r#"{"subtask":{"id":"st1","status":"completed","updated_at_ms":1000,"completed_at_ms":1000}}"#,
        );
        let obs2 = ToolObservation::success(
            r#"{"subtask":{"id":"st1","status":"completed","updated_at_ms":2000,"completed_at_ms":2000}}"#,
        );
        let obs_changed = ToolObservation::success(
            r#"{"subtask":{"id":"st1","status":"pending","updated_at_ms":3000,"completed_at_ms":null}}"#,
        );
        let h1 = hash_tool_observation("studio-update_subtask", &obs1);
        let h2 = hash_tool_observation("studio-update_subtask", &obs2);
        let h_changed = hash_tool_observation("studio-update_subtask", &obs_changed);
        assert_eq!(h1, h2);
        assert_ne!(h1, h_changed);

        let input =
            |sig: &str, tool: &str, outcome_hash: u64, kind: BatchStepKind| BatchStepInput {
                signature: sig.to_string(),
                tool_names: vec![tool.to_string()],
                outcome_hash,
                kind,
                repeat_weight: 1,
                all_failed: false,
                failure_diagnostic_injected: false,
            };
        let mut cycle_tracker = BatchCycleTracker::default();
        for expected in [
            BatchCycleSignal::None,
            BatchCycleSignal::None,
            BatchCycleSignal::DiagnoseIdentical {
                offender: "studio-update_subtask".to_string(),
                count: 3,
                mode: RepeatMode::SameOutcome,
            },
            BatchCycleSignal::FailIdentical {
                offender: "studio-update_subtask".to_string(),
                count: 4,
                mode: RepeatMode::SameOutcome,
            },
        ] {
            assert_eq!(
                cycle_tracker.record(input(
                    "u:a",
                    "studio-update_subtask",
                    h1,
                    BatchStepKind::Mutating
                )),
                expected
            );
        }

        let mut interleaved = BatchCycleTracker::default();
        let mut signals = Vec::new();
        for step in 0..5 {
            signals.push(interleaved.record(input(
                "u:a",
                "studio-update_subtask",
                h1,
                BatchStepKind::Mutating,
            )));
            if step < 4 {
                interleaved.record(input(
                    &format!("r:{step}"),
                    "code-read_file",
                    step as u64,
                    BatchStepKind::ReadOnly,
                ));
            }
        }
        assert_eq!(signals[0], BatchCycleSignal::None);
        assert_eq!(signals[1], BatchCycleSignal::None);
        assert_eq!(signals[2], BatchCycleSignal::None);
        assert_eq!(
            signals[3],
            BatchCycleSignal::DiagnoseIdentical {
                offender: "studio-update_subtask".to_string(),
                count: 4,
                mode: RepeatMode::WindowRepeat,
            }
        );
        assert_eq!(
            signals[4],
            BatchCycleSignal::FailIdentical {
                offender: "studio-update_subtask".to_string(),
                count: 5,
                mode: RepeatMode::WindowRepeat,
            }
        );

        let mut varying = BatchCycleTracker::default();
        for i in 1u64..=7 {
            let sig = varying.record(input(
                "u:a",
                "studio-update_subtask",
                i,
                BatchStepKind::Mutating,
            ));
            match i {
                5 => assert_eq!(
                    sig,
                    BatchCycleSignal::DiagnoseIdentical {
                        offender: "studio-update_subtask".to_string(),
                        count: 5,
                        mode: RepeatMode::VaryingOutcome,
                    }
                ),
                7 => assert_eq!(
                    sig,
                    BatchCycleSignal::FailIdentical {
                        offender: "studio-update_subtask".to_string(),
                        count: 7,
                        mode: RepeatMode::VaryingOutcome,
                    }
                ),
                _ => assert_eq!(sig, BatchCycleSignal::None),
            }
        }

        let mut epoched = BatchCycleTracker::default();
        for _ in 0..5 {
            assert_eq!(
                epoched.record(input("run:test", "code-shell", 42, BatchStepKind::Mutating)),
                BatchCycleSignal::None
            );
            epoched.record_workspace_change();
        }

        let mut osc2 = BatchCycleTracker::default();
        for cycle in 0..4 {
            osc2.record(input("m:a", "tool-a", 1, BatchStepKind::Mutating));
            let s = osc2.record(input("m:b", "tool-b", 2, BatchStepKind::Mutating));
            match cycle {
                2 => assert_eq!(
                    s,
                    BatchCycleSignal::DiagnoseOscillation {
                        offender: "tool-a, tool-b".to_string(),
                        period: 2,
                        repetitions: 3,
                    }
                ),
                3 => assert_eq!(
                    s,
                    BatchCycleSignal::FailOscillation {
                        offender: "tool-a, tool-b".to_string(),
                        period: 2,
                        repetitions: 4,
                    }
                ),
                _ => assert_eq!(s, BatchCycleSignal::None),
            }
        }

        let mut osc4 = BatchCycleTracker::default();
        let mut osc4_signals = Vec::new();
        for cycle in 0..4 {
            for (sig, tool) in [("m:1", "t1"), ("m:2", "t2"), ("m:3", "t3"), ("m:4", "t4")] {
                let s = osc4.record(input(sig, tool, 1, BatchStepKind::Mutating));
                if s != BatchCycleSignal::None {
                    osc4_signals.push((cycle, s));
                }
            }
        }
        assert_eq!(
            osc4_signals,
            vec![
                (
                    2,
                    BatchCycleSignal::DiagnoseOscillation {
                        offender: "t1 (+3 more)".to_string(),
                        period: 4,
                        repetitions: 3,
                    }
                ),
                (
                    3,
                    BatchCycleSignal::FailOscillation {
                        offender: "t1 (+3 more)".to_string(),
                        period: 4,
                        repetitions: 4,
                    }
                ),
            ]
        );

        let mut polling_osc = BatchCycleTracker::default();
        for cycle in 0u64..5 {
            assert_eq!(
                polling_osc.record(input("m:a", "tool-a", 100 + cycle, BatchStepKind::Mutating)),
                BatchCycleSignal::None
            );
            assert_eq!(
                polling_osc.record(input(
                    "p:status",
                    "studio-check_worker",
                    cycle,
                    BatchStepKind::Polling
                )),
                BatchCycleSignal::None
            );
        }

        let mut stuck_polling_osc = BatchCycleTracker::default();
        for cycle in 0u64..4 {
            assert_eq!(
                stuck_polling_osc.record(input(
                    "m:a",
                    "tool-a",
                    100 + cycle,
                    BatchStepKind::Mutating
                )),
                BatchCycleSignal::None
            );
            let s = stuck_polling_osc.record(input(
                "p:status",
                "studio-check_worker",
                0,
                BatchStepKind::Polling,
            ));
            match cycle {
                2 => assert_eq!(
                    s,
                    BatchCycleSignal::DiagnoseOscillation {
                        offender: "studio-check_worker, tool-a".to_string(),
                        period: 2,
                        repetitions: 3,
                    }
                ),
                3 => assert_eq!(
                    s,
                    BatchCycleSignal::FailOscillation {
                        offender: "studio-check_worker, tool-a".to_string(),
                        period: 2,
                        repetitions: 4,
                    }
                ),
                _ => assert_eq!(s, BatchCycleSignal::None),
            }
        }

        for kind in [BatchStepKind::ReadOnly, BatchStepKind::Polling] {
            let mut skipped = BatchCycleTracker::default();
            for _ in 0..5 {
                assert_eq!(
                    skipped.record(input("k:1", "tool", 1, kind)),
                    BatchCycleSignal::None
                );
            }
        }
        let mut skipped_failed = BatchCycleTracker::default();
        for _ in 0..5 {
            assert_eq!(
                skipped_failed.record(BatchStepInput {
                    signature: "m:fail".to_string(),
                    tool_names: vec!["code-shell".to_string()],
                    outcome_hash: 9,
                    kind: BatchStepKind::Mutating,
                    repeat_weight: 1,
                    all_failed: true,
                    failure_diagnostic_injected: false,
                }),
                BatchCycleSignal::None
            );
        }

        let mut read_tracker = ReadTracker::default();
        for (idx, args) in [
            r#"{"pattern":"foo","path":"src","output_mode":"files_only"}"#,
            r#"{"pattern":"foo","path":"src","output_mode":"content"}"#,
            r#"{"pattern":"foo","path":"src","include":"*.rs"}"#,
            r#"{"pattern":"foo","path":"src","exclude":"*_test.rs"}"#,
            r#"{"pattern":"foo","path":"src","context_lines":3}"#,
        ]
        .into_iter()
        .enumerate()
        {
            read_tracker.begin_step();
            assert_eq!(read_tracker.record_read("code-grep", args, idx as u64), 1);
            assert_eq!(read_tracker.record_step(true).redundant_steps, 0);
        }
        read_tracker.begin_step();
        assert_eq!(
            read_tracker.record_read(
                "code-grep",
                r#"{"pattern":"foo","path":"./src/","glob":"*.rs"}"#,
                10,
            ),
            1
        );
        assert_eq!(read_tracker.record_step(true).redundant_steps, 1);

        let mut filter_tracker = ReadTracker::default();
        for (name, args) in [
            ("code-glob", r#"{"pattern":"**/*.rs","exclude":"target"}"#),
            ("code-glob", r#"{"pattern":"**/*.rs","exclude":"dist"}"#),
            ("code-list_dir", r#"{"path":"crates","depth":1}"#),
            ("code-list_dir", r#"{"path":"crates","depth":2}"#),
        ] {
            filter_tracker.begin_step();
            assert_eq!(filter_tracker.record_read(name, args, 1), 1);
            assert_eq!(filter_tracker.record_step(true).redundant_steps, 0);
        }
        filter_tracker.begin_step();
        assert_eq!(
            filter_tracker
                .record_read("code-list_dir", r#"{"path":"./crates/","max_depth":2}"#, 1,),
            1
        );
        assert_eq!(filter_tracker.record_step(true).redundant_steps, 1);

        let mut page_tracker = ReadTracker::default();
        for chunk in 0..8 {
            page_tracker.begin_step();
            let offset = chunk * 100 + 1;
            let args = format!(r#"{{"path":"src/lib.rs","offset":{offset},"limit":100}}"#);
            assert_eq!(
                page_tracker.record_read("code-read_file", &args, chunk as u64),
                1
            );
            assert_eq!(page_tracker.record_step(true).redundant_steps, 0);
        }
        page_tracker.begin_step();
        assert_eq!(
            page_tracker.record_read(
                "code-read_file",
                r#"{"path":"src/lib.rs","offset":1,"limit":100}"#,
                0,
            ),
            2
        );
        assert_eq!(page_tracker.record_step(true).redundant_steps, 1);

        let mut outcome_tracker = ReadTracker::default();
        let same_args = r#"{"path":"status.json"}"#;
        for hash in 1u64..=5 {
            outcome_tracker.begin_step();
            assert_eq!(
                outcome_tracker.record_read("code-read_file", same_args, hash),
                1
            );
            assert_eq!(outcome_tracker.record_step(true).redundant_steps, 0);
        }
        for expected in 2..=REPEATED_READ_FAIL_COUNT {
            outcome_tracker.begin_step();
            assert_eq!(
                outcome_tracker.record_read("code-read_file", same_args, 5),
                expected
            );
            assert!(outcome_tracker.record_step(true).redundant_steps >= 1);
        }
        assert_eq!(
            outcome_tracker.record_read("code-read_file", same_args, 5),
            REPEATED_READ_FAIL_COUNT + 1
        );
    }
}
