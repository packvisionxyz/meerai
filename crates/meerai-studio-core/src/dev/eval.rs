use std::collections::BTreeMap;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dev::prompt::validate_json_schema_basic;
use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EvalAssertion {
    Contains { value: String },
    NotContains { value: String },
    Equals { value: String },
    Regex { pattern: String },
    IsJson,
    JsonSchema { schema: Value },
    MaxLatencyMs { value: u64 },
    MaxCostUsd { value: f64 },
    LlmRubric { value: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvalTestCase {
    pub id: String,
    #[serde(default)]
    pub vars: BTreeMap<String, String>,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub assertions: Vec<EvalAssertion>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvalSuite {
    pub id: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tests: Vec<EvalTestCase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_eval_cost_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvalAssertionOutcome {
    pub assertion_type: String,
    pub passed: bool,
    pub score: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvalCaseResult {
    pub case_id: String,
    pub model_id: String,
    pub passed: bool,
    pub score: f64,
    pub latency_ms: u64,
    pub cost_usd: f64,
    pub outcomes: Vec<EvalAssertionOutcome>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvalModelSummary {
    pub model_id: String,
    pub pass_rate: f64,
    pub avg_score: f64,
    pub avg_latency_ms: f64,
    pub total_cost_usd: f64,
    pub total_cases: usize,
    pub passed_cases: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvalRegressionStatus {
    Regressed,
    Improved,
    Unchanged,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvalRegressionEntry {
    pub case_id: String,
    pub model_id: String,
    pub baseline_score: f64,
    pub candidate_score: f64,
    pub delta: f64,
    pub status: EvalRegressionStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvalRunSummary {
    pub suite_id: String,
    pub pass_rate: f64,
    pub total_cost_usd: f64,
    pub budget_stopped: bool,
    pub models: Vec<EvalModelSummary>,
    pub cases: Vec<EvalCaseResult>,
    pub regressions: Vec<EvalRegressionEntry>,
    pub pareto_frontier: Vec<String>,
}

pub fn parse_eval_suite(raw: &str) -> Result<EvalSuite, KernelError> {
    let trimmed = raw.trim();
    let suite: EvalSuite = if trimmed.starts_with('{') {
        parse_jsonc(trimmed)?
    } else {
        serde_yaml::from_str(trimmed).map_err(|err| KernelError::Parse(err.to_string()))?
    };
    if suite.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "eval suite id must not be empty".to_string(),
        ));
    }
    Ok(suite)
}

pub fn evaluate_case_assertions(
    case: &EvalTestCase,
    model_id: &str,
    output: &str,
    latency_ms: u64,
    cost_usd: f64,
) -> EvalCaseResult {
    let mut outcomes = Vec::with_capacity(case.assertions.len());
    for assertion in &case.assertions {
        let outcome = match assertion {
            EvalAssertion::Contains { value } => {
                let ok = output.contains(value.as_str());
                EvalAssertionOutcome {
                    assertion_type: "contains".to_string(),
                    passed: ok,
                    score: if ok { 1.0 } else { 0.0 },
                    detail: if ok {
                        None
                    } else {
                        Some(format!("missing substring '{value}'"))
                    },
                }
            }
            EvalAssertion::NotContains { value } => {
                let ok = !output.contains(value.as_str());
                EvalAssertionOutcome {
                    assertion_type: "not_contains".to_string(),
                    passed: ok,
                    score: if ok { 1.0 } else { 0.0 },
                    detail: if ok {
                        None
                    } else {
                        Some(format!("unexpected substring '{value}'"))
                    },
                }
            }
            EvalAssertion::Equals { value } => {
                let ok = output.trim() == value.trim();
                EvalAssertionOutcome {
                    assertion_type: "equals".to_string(),
                    passed: ok,
                    score: if ok { 1.0 } else { 0.0 },
                    detail: if ok {
                        None
                    } else {
                        Some("output did not equal expected value".to_string())
                    },
                }
            }
            EvalAssertion::Regex { pattern } => match Regex::new(pattern) {
                Ok(re) => {
                    let ok = re.is_match(output);
                    EvalAssertionOutcome {
                        assertion_type: "regex".to_string(),
                        passed: ok,
                        score: if ok { 1.0 } else { 0.0 },
                        detail: if ok {
                            None
                        } else {
                            Some(format!("did not match /{pattern}/"))
                        },
                    }
                }
                Err(err) => EvalAssertionOutcome {
                    assertion_type: "regex".to_string(),
                    passed: false,
                    score: 0.0,
                    detail: Some(format!("invalid regex: {err}")),
                },
            },
            EvalAssertion::IsJson => {
                let ok = serde_json::from_str::<Value>(output).is_ok();
                EvalAssertionOutcome {
                    assertion_type: "is_json".to_string(),
                    passed: ok,
                    score: if ok { 1.0 } else { 0.0 },
                    detail: if ok {
                        None
                    } else {
                        Some("output is not valid JSON".to_string())
                    },
                }
            }
            EvalAssertion::JsonSchema { schema } => {
                let res = validate_json_schema_basic(output, schema);
                EvalAssertionOutcome {
                    assertion_type: "json_schema".to_string(),
                    passed: res.valid,
                    score: if res.valid { 1.0 } else { 0.0 },
                    detail: if res.valid {
                        None
                    } else {
                        Some(res.errors.join("; "))
                    },
                }
            }
            EvalAssertion::MaxLatencyMs { value } => {
                let ok = latency_ms <= *value;
                EvalAssertionOutcome {
                    assertion_type: "max_latency_ms".to_string(),
                    passed: ok,
                    score: if ok { 1.0 } else { 0.0 },
                    detail: if ok {
                        None
                    } else {
                        Some(format!("latency {latency_ms}ms > {value}ms"))
                    },
                }
            }
            EvalAssertion::MaxCostUsd { value } => {
                let ok = cost_usd <= *value;
                EvalAssertionOutcome {
                    assertion_type: "max_cost_usd".to_string(),
                    passed: ok,
                    score: if ok { 1.0 } else { 0.0 },
                    detail: if ok {
                        None
                    } else {
                        Some(format!("cost {cost_usd:.4} > {value:.4}"))
                    },
                }
            }
            EvalAssertion::LlmRubric { value } => {
                let words: Vec<&str> = value.split_whitespace().filter(|w| w.len() > 3).collect();
                let lower = output.to_ascii_lowercase();
                let hits = words
                    .iter()
                    .filter(|w| lower.contains(&w.to_ascii_lowercase()))
                    .count();
                let score = if words.is_empty() {
                    1.0
                } else {
                    (hits as f64) / (words.len() as f64)
                };
                let ok = score >= 0.5;
                EvalAssertionOutcome {
                    assertion_type: "llm_rubric".to_string(),
                    passed: ok,
                    score,
                    detail: if ok {
                        None
                    } else {
                        Some(format!("heuristic rubric score {score:.2} < 0.50"))
                    },
                }
            }
        };
        outcomes.push(outcome);
    }
    let passed = outcomes.iter().all(|o| o.passed);
    let score = if outcomes.is_empty() {
        1.0
    } else {
        outcomes.iter().map(|o| o.score).sum::<f64>() / outcomes.len() as f64
    };
    EvalCaseResult {
        case_id: case.id.clone(),
        model_id: model_id.to_string(),
        passed,
        score,
        latency_ms,
        cost_usd,
        outcomes,
    }
}

pub fn compute_regression_heatmap(
    baseline: &[EvalCaseResult],
    candidate: &[EvalCaseResult],
) -> Vec<EvalRegressionEntry> {
    let base_map: BTreeMap<(&str, &str), f64> = baseline
        .iter()
        .map(|c| ((c.case_id.as_str(), c.model_id.as_str()), c.score))
        .collect();
    let mut entries = Vec::with_capacity(candidate.len());
    for c in candidate {
        let base_score = base_map
            .get(&(c.case_id.as_str(), c.model_id.as_str()))
            .copied()
            .unwrap_or(c.score);
        let delta = ((c.score - base_score) * 1000.0).round() / 1000.0;
        let status = if delta < -0.001 {
            EvalRegressionStatus::Regressed
        } else if delta > 0.001 {
            EvalRegressionStatus::Improved
        } else {
            EvalRegressionStatus::Unchanged
        };
        entries.push(EvalRegressionEntry {
            case_id: c.case_id.clone(),
            model_id: c.model_id.clone(),
            baseline_score: base_score,
            candidate_score: c.score,
            delta,
            status,
        });
    }
    entries
}

pub fn compute_pareto_frontier(models: &[EvalModelSummary]) -> Vec<String> {
    let mut frontier = Vec::new();
    for cand in models {
        let dominated = models.iter().any(|other| {
            other.model_id != cand.model_id
                && other.avg_score >= cand.avg_score
                && other.total_cost_usd <= cand.total_cost_usd
                && (other.avg_score > cand.avg_score || other.total_cost_usd < cand.total_cost_usd)
        });
        if !dominated {
            frontier.push(cand.model_id.clone());
        }
    }
    frontier.sort();
    frontier
}
