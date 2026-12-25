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
}
