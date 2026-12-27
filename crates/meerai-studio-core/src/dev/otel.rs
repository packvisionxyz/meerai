use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtelGenAiSpan {
    pub trace_id: String,
    pub span_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_span_id: Option<String>,
    pub name: String,
    pub start_time_ms: u64,
    pub end_time_ms: u64,
    #[serde(default)]
    pub attributes: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtelGenAiTrace {
    pub trace_id: String,
    #[serde(default)]
    pub spans: Vec<OtelGenAiSpan>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TraceFlamegraphSummary {
    pub trace_id: String,
    pub span_count: usize,
    pub total_duration_ms: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_hit_pct: f64,
    pub models_used: Vec<String>,
}

pub fn parse_otel_trace(raw: &str) -> Result<OtelGenAiTrace, KernelError> {
    let trace: OtelGenAiTrace = parse_jsonc(raw)?;
    if trace.trace_id.trim().is_empty() {
        return Err(KernelError::Validation(
            "OTel trace_id must not be empty".to_string(),
        ));
    }
    Ok(trace)
}

pub fn summarize_otel_trace(trace: &OtelGenAiTrace) -> TraceFlamegraphSummary {
    let mut min_start = u64::MAX;
    let mut max_end = 0u64;
    let mut input_tokens = 0u64;
    let mut output_tokens = 0u64;
    let mut cache_read_tokens = 0u64;
    let mut models = Vec::new();
    for span in &trace.spans {
        min_start = min_start.min(span.start_time_ms);
        max_end = max_end.max(span.end_time_ms);
        if let Some(v) = span
            .attributes
            .get("gen_ai.usage.input_tokens")
            .and_then(|s| s.parse::<u64>().ok())
        {
            input_tokens += v;
        }
        if let Some(v) = span
            .attributes
            .get("gen_ai.usage.output_tokens")
            .and_then(|s| s.parse::<u64>().ok())
        {
            output_tokens += v;
        }
        if let Some(v) = span
            .attributes
            .get("gen_ai.usage.cache_read_input_tokens")
            .and_then(|s| s.parse::<u64>().ok())
        {
            cache_read_tokens += v;
        }
        if let Some(model) = span.attributes.get("gen_ai.request.model")
            && !models.contains(model)
        {
            models.push(model.clone());
        }
    }
    let total_duration_ms = if trace.spans.is_empty() {
        0
    } else {
        max_end.saturating_sub(min_start)
    };
    let denom = input_tokens + cache_read_tokens;
    let cache_hit_pct = if denom > 0 {
        ((cache_read_tokens as f64 / denom as f64) * 10000.0).round() / 100.0
    } else {
        0.0
    };
    TraceFlamegraphSummary {
        trace_id: trace.trace_id.clone(),
        span_count: trace.spans.len(),
        total_duration_ms,
        input_tokens,
        output_tokens,
        cache_read_tokens,
        cache_hit_pct,
        models_used: models,
    }
}

pub fn export_otel_trace_json(trace: &OtelGenAiTrace) -> Result<String, KernelError> {
    serde_json::to_string_pretty(trace).map_err(|err| KernelError::Parse(err.to_string()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdleGapCause {
    SleepPoll,
    TestRun,
    GitCommit,
    AgentWait,
    UserMessage,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdleGapBucket {
    pub cause: IdleGapCause,
    pub count: usize,
    pub total_gap_ms: u64,
    pub rewritten_input_tokens: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtelCacheDiagnostics {
    pub idle_threshold_ms: u64,
    pub total_idle_gaps: usize,
    pub total_rewritten_input_tokens: u64,
    pub by_cause: Vec<IdleGapBucket>,
    pub repeated_error_patterns: Vec<(String, usize)>,
}

fn classify_idle_gap_cause(prev: &OtelGenAiSpan) -> IdleGapCause {
    let mut haystack = prev.name.to_ascii_lowercase();
    for key in ["tool.name", "gen_ai.operation.name", "command", "role"] {
        if let Some(val) = prev.attributes.get(key) {
            haystack.push(' ');
            haystack.push_str(&val.to_ascii_lowercase());
        }
    }
    if haystack.contains("sleep") {
        IdleGapCause::SleepPoll
    } else if haystack.contains("cargo test")
        || haystack.contains("pytest")
        || haystack.contains("vitest")
        || haystack.contains("test")
    {
        IdleGapCause::TestRun
    } else if haystack.contains("git commit") {
        IdleGapCause::GitCommit
    } else if haystack.contains("subagent")
        || haystack.contains("worker")
        || haystack.contains("agent")
        || haystack.contains("wait")
    {
        IdleGapCause::AgentWait
    } else if haystack.contains("user") {
        IdleGapCause::UserMessage
    } else {
        IdleGapCause::Other
    }
}

fn normalize_error_pattern(raw: &str) -> String {
    let first_line = raw.lines().next().unwrap_or("").trim();
    if first_line.is_empty() {
        return String::new();
    }
    let bytes = first_line.as_bytes();
    let mut out = String::with_capacity(first_line.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_hexdigit() {
            let start = i;
            let mut has_alpha_hex = false;
            while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                if bytes[i].is_ascii_alphabetic() {
                    has_alpha_hex = true;
                }
                i += 1;
            }
            let len = i - start;
            if len >= 6 && has_alpha_hex {
                out.push('H');
            } else if bytes[start..i].iter().all(u8::is_ascii_digit) {
                out.push('N');
            } else {
                out.push_str(&first_line[start..i]);
            }
        } else {
            let ch = first_line[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

pub fn analyze_otel_cache_and_errors(
    trace: &OtelGenAiTrace,
    idle_threshold_ms: u64,
) -> OtelCacheDiagnostics {
    let mut spans: Vec<&OtelGenAiSpan> = trace.spans.iter().collect();
    spans.sort_by_key(|s| (s.start_time_ms, s.end_time_ms));

    let mut buckets: BTreeMap<IdleGapCause, IdleGapBucket> = BTreeMap::new();
    let mut total_idle_gaps = 0usize;
    let mut total_rewritten_input_tokens = 0u64;

    for pair in spans.windows(2) {
        let prev = pair[0];
        let next = pair[1];
        let gap_ms = next.start_time_ms.saturating_sub(prev.end_time_ms);
        if gap_ms > idle_threshold_ms {
            let cause = classify_idle_gap_cause(prev);
            let input_tokens = next
                .attributes
                .get("gen_ai.usage.input_tokens")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let entry = buckets.entry(cause).or_insert(IdleGapBucket {
                cause,
                count: 0,
                total_gap_ms: 0,
                rewritten_input_tokens: 0,
            });
            entry.count += 1;
            entry.total_gap_ms += gap_ms;
            entry.rewritten_input_tokens += input_tokens;
            total_idle_gaps += 1;
            total_rewritten_input_tokens += input_tokens;
        }
    }

    let mut err_counts: BTreeMap<String, usize> = BTreeMap::new();
    for span in &spans {
        for key in ["error.message", "error.type", "exception.message"] {
            if let Some(raw) = span.attributes.get(key) {
                let norm = normalize_error_pattern(raw);
                if !norm.is_empty() {
                    *err_counts.entry(norm).or_insert(0) += 1;
                }
            }
        }
    }
    let mut repeated_error_patterns: Vec<(String, usize)> = err_counts.into_iter().collect();
    repeated_error_patterns.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    repeated_error_patterns.truncate(10);

    let mut by_cause: Vec<IdleGapBucket> = buckets.into_values().collect();
    by_cause.sort_by(|a, b| {
        b.rewritten_input_tokens
            .cmp(&a.rewritten_input_tokens)
            .then_with(|| b.count.cmp(&a.count))
    });

    OtelCacheDiagnostics {
        idle_threshold_ms,
        total_idle_gaps,
        total_rewritten_input_tokens,
        by_cause,
        repeated_error_patterns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_summarizes_and_exports_gen_ai_trace() {
        let raw = r#"{
            "trace_id": "tr-1",
            "spans": [
                {
                    "trace_id": "tr-1",
                    "span_id": "sp-1",
                    "name": "gen_ai.chat",
                    "start_time_ms": 1000,
                    "end_time_ms": 1450,
                    "attributes": {
                        "gen_ai.request.model": "gpt-5",
                        "gen_ai.usage.input_tokens": "800",
                        "gen_ai.usage.output_tokens": "120",
                        "gen_ai.usage.cache_read_input_tokens": "200"
                    }
                }
            ]
        }"#;
        let trace = parse_otel_trace(raw).unwrap();
        let summary = summarize_otel_trace(&trace);
        assert_eq!(summary.total_duration_ms, 450);
        assert_eq!(summary.input_tokens, 800);
        assert_eq!(summary.output_tokens, 120);
        assert_eq!(summary.cache_read_tokens, 200);
        assert!((summary.cache_hit_pct - 20.0).abs() < 0.01);
        let exported = export_otel_trace_json(&trace).unwrap();
        assert!(exported.contains("gen_ai.request.model"));
    }

    #[test]
    fn analyzes_idle_gap_causes_and_normalizes_error_patterns() {
        let raw = r#"{
            "trace_id": "tr-2",
            "spans": [
                {
                    "trace_id": "tr-2",
                    "span_id": "s1",
                    "name": "cargo test --workspace",
                    "start_time_ms": 0,
                    "end_time_ms": 1000,
                    "attributes": { "error.message": "timeout after 30s on id deadbeef12" }
                },
                {
                    "trace_id": "tr-2",
                    "span_id": "s2",
                    "name": "gen_ai.chat",
                    "start_time_ms": 400000,
                    "end_time_ms": 401000,
                    "attributes": {
                        "gen_ai.usage.input_tokens": "1500",
                        "error.message": "timeout after 45s on id 0123abcdef"
                    }
                },
                {
                    "trace_id": "tr-2",
                    "span_id": "s3",
                    "name": "user.turn",
                    "start_time_ms": 402000,
                    "end_time_ms": 402100,
                    "attributes": {}
                },
                {
                    "trace_id": "tr-2",
                    "span_id": "s4",
                    "name": "gen_ai.chat",
                    "start_time_ms": 800000,
                    "end_time_ms": 801000,
                    "attributes": { "gen_ai.usage.input_tokens": "900" }
                }
            ]
        }"#;
        let trace = parse_otel_trace(raw).unwrap();
        let diag = analyze_otel_cache_and_errors(&trace, 300_000);
        assert_eq!(diag.total_idle_gaps, 2);
        assert_eq!(diag.total_rewritten_input_tokens, 2400);
        assert_eq!(diag.by_cause[0].cause, IdleGapCause::TestRun);
        assert_eq!(diag.by_cause[0].rewritten_input_tokens, 1500);
        assert_eq!(diag.by_cause[1].cause, IdleGapCause::UserMessage);
        assert_eq!(
            diag.repeated_error_patterns[0],
            ("timeout after Ns on id H".to_string(), 2)
        );
    }
}
