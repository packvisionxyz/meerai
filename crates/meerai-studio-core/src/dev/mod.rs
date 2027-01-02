pub mod a2a;
pub mod codegen;
pub mod eval;
pub mod mcp_lab;
pub mod otel;
pub mod prompt;

pub use a2a::{A2aAgentCard, A2aSkill, A2aValidationReport, parse_a2a_card, validate_a2a_card};
pub use codegen::{AiSdkTarget, generate_prompt_sdk};
pub use eval::{
    EvalAssertion, EvalCaseResult, EvalModelSummary, EvalRegressionEntry, EvalRegressionStatus,
    EvalRunSummary, EvalSuite, EvalTestCase, compute_pareto_frontier, compute_regression_heatmap,
    evaluate_case_assertions, parse_eval_suite,
};
pub use mcp_lab::{
    McpAppSanitizedPayload, McpBudgetAudit, McpSpec, McpToolBudgetEntry, McpToolSpec,
    audit_mcp_tool_budgets, parse_mcp_spec, sanitize_mcp_app_payload,
};
pub use otel::{
    IdleGapBucket, IdleGapCause, OtelCacheDiagnostics, OtelGenAiSpan, OtelGenAiTrace,
    TraceFlamegraphSummary, analyze_otel_cache_and_errors, export_otel_trace_json,
    parse_otel_trace, summarize_otel_trace,
};
pub use prompt::{
    DiffLine, DiffLineKind, PromptSpec, PromptVariable, RenderedPrompt, SchemaValidationResult,
    compute_line_diff, parse_prompt_yaml, render_prompt, validate_json_schema_basic,
};
