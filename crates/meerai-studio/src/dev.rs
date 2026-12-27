use std::collections::BTreeMap;

use meerai_core::env::now_millis;
use meerai_store::{CreateStudioEvalRun, StudioEvalRun, StudioEvalStatus};
use meerai_studio_core::dev::{
    A2aValidationReport, AiSdkTarget, DiffLine, EvalCaseResult, EvalModelSummary, EvalRunSummary,
    McpAppSanitizedPayload, McpBudgetAudit, McpSpec, McpToolSpec, OtelCacheDiagnostics,
    OtelGenAiTrace, TraceFlamegraphSummary, analyze_otel_cache_and_errors, audit_mcp_tool_budgets,
    compute_line_diff, compute_pareto_frontier, compute_regression_heatmap,
    evaluate_case_assertions, export_otel_trace_json, generate_prompt_sdk, parse_a2a_card,
    parse_eval_suite, parse_mcp_spec, parse_otel_trace, parse_prompt_yaml, render_prompt,
    sanitize_mcp_app_payload, summarize_otel_trace, validate_a2a_card, validate_json_schema_basic,
};
use meerai_studio_core::kernel::sha256_hex;

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;

const MAX_ARENA_MODELS: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct ArenaModelTarget {
    pub provider: String,
    pub model: String,
    pub estimated_cost_usd: f64,
    pub mock_output: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArenaRunInput {
    pub asset_id: Option<String>,
    pub raw_prompt_yaml: Option<String>,
    pub variables: BTreeMap<String, String>,
    pub models: Vec<ArenaModelTarget>,
    pub max_eval_cost_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArenaModelOutput {
    pub provider: String,
    pub model: String,
    pub output_text: String,
    pub schema_valid: Option<bool>,
    pub schema_errors: Vec<String>,
    pub diff_from_baseline: Vec<DiffLine>,
    pub ttft_ms: u64,
    pub latency_ms: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cost_usd: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArenaRunResult {
    pub prompt_id: String,
    pub rendered_system: String,
    pub rendered_user: String,
    pub total_cost_usd: f64,
    pub budget_stopped: bool,
    pub outputs: Vec<ArenaModelOutput>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EvalRunInput {
    pub suite_asset_id: Option<String>,
    pub raw_suite: Option<String>,
    pub git_ref: Option<String>,
    pub models: Vec<ArenaModelTarget>,
    pub max_eval_cost_usd: Option<f64>,
    pub mock_outputs: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OtelTraceInspection {
    pub trace: OtelGenAiTrace,
    pub summary: TraceFlamegraphSummary,
    pub cache_diagnostics: OtelCacheDiagnostics,
    pub exported_json: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpLabProbeInput {
    pub asset_id: Option<String>,
    pub server: Option<String>,
    pub token_budget: Option<usize>,
    pub tools: Vec<McpToolSpec>,
    pub app_payload: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpLabProbeResult {
    pub budget_audit: McpBudgetAudit,
    pub sanitized_app: Option<McpAppSanitizedPayload>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiSdkPreview {
    pub target: AiSdkTarget,
    pub prompt_id: String,
    pub code: String,
}

impl StudioEngine {
    pub async fn run_prompt_arena(
        &self,
        project_id: &str,
        input: ArenaRunInput,
    ) -> Result<ArenaRunResult, StudioError> {
        let _ = self.get_project(project_id)?;
        if input.models.is_empty() || input.models.len() > MAX_ARENA_MODELS {
            return Err(StudioError::InvalidInput(format!(
                "arena requires between 1 and {MAX_ARENA_MODELS} models"
            )));
        }
        let raw_yaml = self.load_asset_or_raw(
            project_id,
            input.asset_id.as_deref(),
            input.raw_prompt_yaml.as_deref(),
            "prompt spec",
        )?;
        let spec = parse_prompt_yaml(&raw_yaml)?;
        let rendered = render_prompt(&spec, &input.variables)?;

        let mut total_cost = 0.0f64;
        let mut budget_stopped = false;
        let mut outputs: Vec<ArenaModelOutput> = Vec::with_capacity(input.models.len());

        for (idx, target) in input.models.iter().enumerate() {
            let est_cost = target.estimated_cost_usd.max(0.0);
            if let Some(cap) = input.max_eval_cost_usd
                && total_cost + est_cost > cap + 1e-9
            {
                budget_stopped = true;
                break;
            }
            let (
                output_text,
                ttft_ms,
                latency_ms,
                input_tokens,
                output_tokens,
                cache_read_tokens,
                model_cost,
            ) = if let Some(mock) = target.mock_output.as_ref() {
                let in_tok = ((rendered.system.len() + rendered.user.len()) / 4).max(1) as u64;
                let out_tok = (mock.len() / 4).max(1) as u64;
                (mock.clone(), 0u64, 0u64, in_tok, out_tok, 0u64, est_cost)
            } else {
                let completion = self
                    .opener()
                    .complete_prompt(
                        &target.provider,
                        &target.model,
                        &rendered.system,
                        &rendered.user,
                    )
                    .await
                    .map_err(|err| {
                        StudioError::InvalidInput(format!(
                            "arena completion failed for {}/{}: {err}",
                            target.provider, target.model
                        ))
                    })?;
                let cost = if completion.cost_usd > 0.0 {
                    completion.cost_usd
                } else {
                    est_cost
                };
                (
                    completion.text,
                    completion.ttft_ms,
                    completion.latency_ms,
                    completion.input_tokens,
                    completion.output_tokens,
                    completion.cache_read_tokens,
                    cost,
                )
            };
            let (schema_valid, schema_errors) = match &spec.output_schema {
                Some(schema) => {
                    let res = validate_json_schema_basic(&output_text, schema);
                    (Some(res.valid), res.errors)
                }
                None => (None, Vec::new()),
            };
            let diff_from_baseline = if idx == 0 || outputs.is_empty() {
                Vec::new()
            } else {
                compute_line_diff(&outputs[0].output_text, &output_text)
            };
            total_cost += model_cost;

            outputs.push(ArenaModelOutput {
                provider: target.provider.clone(),
                model: target.model.clone(),
                output_text,
                schema_valid,
                schema_errors,
                diff_from_baseline,
                ttft_ms,
                latency_ms,
                input_tokens,
                output_tokens,
                cache_read_tokens,
                cost_usd: model_cost,
            });
        }

        Ok(ArenaRunResult {
            prompt_id: spec.id,
            rendered_system: rendered.system,
            rendered_user: rendered.user,
            total_cost_usd: total_cost,
            budget_stopped,
            outputs,
        })
    }

    pub async fn run_eval_suite(
        &self,
        project_id: &str,
        input: EvalRunInput,
    ) -> Result<StudioEvalRun, StudioError> {
        let _ = self.get_project(project_id)?;
        let raw_suite = self.load_asset_or_raw(
            project_id,
            input.suite_asset_id.as_deref(),
            input.raw_suite.as_deref(),
            "eval suite",
        )?;
        let suite = parse_eval_suite(&raw_suite)?;
        if input.models.is_empty() {
            return Err(StudioError::InvalidInput(
                "eval suite requires at least one model".to_string(),
            ));
        }

        let effective_cap = input.max_eval_cost_usd.or(suite.max_eval_cost_usd);
        let prior_cases: Vec<EvalCaseResult> = self
            .store()
            .studio()
            .list_eval_runs(project_id, 5)?
            .into_iter()
            .find(|r| r.suite_asset_id == input.suite_asset_id)
            .and_then(|r| serde_json::from_str::<EvalRunSummary>(&r.summary_json).ok())
            .map(|s| s.cases)
            .unwrap_or_default();

        let mut total_cost = 0.0f64;
        let mut budget_stopped = false;
        let mut cases = Vec::new();
        let mut model_summaries = Vec::new();

        for target in &input.models {
            let model_id = format!("{}/{}", target.provider, target.model);
            let mut model_cases = Vec::new();
            let mut model_cost = 0.0f64;
            let mut model_latency = 0u64;
            for case in &suite.tests {
                let est = target.estimated_cost_usd.max(0.0);
                if let Some(cap) = effective_cap
                    && total_cost + est > cap + 1e-9
                {
                    budget_stopped = true;
                    break;
                }
                let key = format!("{model_id}:{}", case.id);
                let explicit_mock = input
                    .mock_outputs
                    .get(&key)
                    .or_else(|| input.mock_outputs.get(&case.id))
                    .or(target.mock_output.as_ref());
                let (out_text, latency_ms, case_cost) = if let Some(mock) = explicit_mock {
                    (mock.clone(), 0u64, est)
                } else {
                    let completion = self
                        .opener()
                        .complete_prompt(&target.provider, &target.model, "", &case.prompt)
                        .await
                        .map_err(|err| {
                            StudioError::InvalidInput(format!(
                                "eval completion failed for {model_id}: {err}"
                            ))
                        })?;
                    let cost = if completion.cost_usd > 0.0 {
                        completion.cost_usd
                    } else {
                        est
                    };
                    (completion.text, completion.latency_ms, cost)
                };
                let res =
                    evaluate_case_assertions(case, &model_id, &out_text, latency_ms, case_cost);
                total_cost += case_cost;
                model_cost += case_cost;
                model_latency += latency_ms;
                model_cases.push(res.clone());
                cases.push(res);
            }
            if !model_cases.is_empty() {
                let total_cases = model_cases.len();
                let passed_cases = model_cases.iter().filter(|c| c.passed).count();
                let avg_score =
                    model_cases.iter().map(|c| c.score).sum::<f64>() / total_cases as f64;
                model_summaries.push(EvalModelSummary {
                    model_id,
                    pass_rate: passed_cases as f64 / total_cases as f64,
                    avg_score,
                    avg_latency_ms: model_latency as f64 / total_cases as f64,
                    total_cost_usd: model_cost,
                    total_cases,
                    passed_cases,
                });
            }
            if budget_stopped {
                break;
            }
        }

        let passed_all = cases.iter().filter(|c| c.passed).count();
        let pass_rate = if cases.is_empty() {
            0.0
        } else {
            passed_all as f64 / cases.len() as f64
        };
        let regressions = compute_regression_heatmap(&prior_cases, &cases);
        let pareto_frontier = compute_pareto_frontier(&model_summaries);
        let summary = EvalRunSummary {
            suite_id: suite.id,
            pass_rate,
            total_cost_usd: total_cost,
            budget_stopped,
            models: model_summaries,
            cases,
            regressions,
            pareto_frontier,
        };
        let summary_json = serde_json::to_string(&summary)
            .map_err(|err| StudioError::Internal(err.to_string()))?;
        let now = now_millis() as i64;
        let run_id = format!(
            "seval_{}",
            &sha256_hex(format!("{project_id}:{now}:{total_cost}").as_bytes())[..16]
        );
        let record = self.store().studio().create_eval_run(CreateStudioEvalRun {
            id: run_id.clone(),
            project_id: project_id.to_string(),
            suite_asset_id: input.suite_asset_id,
            git_ref: input.git_ref,
            models: input
                .models
                .into_iter()
                .map(|m| format!("{}/{}", m.provider, m.model))
                .collect(),
            status: StudioEvalStatus::Completed,
            summary_json,
            total_cost_usd: Some(total_cost),
            completed_at_ms: Some(now),
        })?;
        self.emit(StudioEvent::EvalRunUpdated {
            project_id: project_id.to_string(),
            run_id,
            status: StudioEvalStatus::Completed.as_str().to_string(),
        });
        Ok(record)
    }

    pub fn list_eval_runs(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<Vec<StudioEvalRun>, StudioError> {
        let _ = self.get_project(project_id)?;
        Ok(self.store().studio().list_eval_runs(project_id, limit)?)
    }

    pub fn get_eval_run(
        &self,
        project_id: &str,
        run_id: &str,
    ) -> Result<StudioEvalRun, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store()
            .studio()
            .get_eval_run(run_id)?
            .filter(|r| r.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio eval run '{run_id}'")))
    }

    pub fn inspect_otel_trace(
        &self,
        project_id: &str,
        asset_id: &str,
    ) -> Result<OtelTraceInspection, StudioError> {
        let doc = self.read_asset_document(project_id, asset_id)?;
        let trace = parse_otel_trace(&doc.content)?;
        let summary = summarize_otel_trace(&trace);
        let cache_diagnostics = analyze_otel_cache_and_errors(&trace, 300_000);
        let exported_json = export_otel_trace_json(&trace)?;
        Ok(OtelTraceInspection {
            trace,
            summary,
            cache_diagnostics,
            exported_json,
        })
    }

    pub fn validate_a2a_card(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        raw_card: Option<&str>,
    ) -> Result<A2aValidationReport, StudioError> {
        let _ = self.get_project(project_id)?;
        let raw = self.load_asset_or_raw(project_id, asset_id, raw_card, "a2a agent card")?;
        let card = parse_a2a_card(&raw)?;
        Ok(validate_a2a_card(&card))
    }

    pub fn probe_mcp_lab(
        &self,
        project_id: &str,
        input: McpLabProbeInput,
    ) -> Result<McpLabProbeResult, StudioError> {
        let _ = self.get_project(project_id)?;
        let spec = if let Some(asset_id) = input.asset_id.as_deref() {
            let doc = self.read_asset_document(project_id, asset_id)?;
            parse_mcp_spec(&doc.content)?
        } else {
            McpSpec {
                server: input.server.unwrap_or_else(|| "inline".to_string()),
                token_budget: input.token_budget.unwrap_or(4000),
                tools: input.tools,
            }
        };
        let budget_audit = audit_mcp_tool_budgets(&spec);
        let sanitized_app = input.app_payload.as_deref().map(sanitize_mcp_app_payload);
        Ok(McpLabProbeResult {
            budget_audit,
            sanitized_app,
        })
    }

    pub fn generate_ai_sdk_preview(
        &self,
        project_id: &str,
        target: AiSdkTarget,
        asset_id: Option<&str>,
        raw_prompt_yaml: Option<&str>,
    ) -> Result<AiSdkPreview, StudioError> {
        let _ = self.get_project(project_id)?;
        let raw = self.load_asset_or_raw(project_id, asset_id, raw_prompt_yaml, "prompt spec")?;
        let spec = parse_prompt_yaml(&raw)?;
        let code = generate_prompt_sdk(&spec, target);
        Ok(AiSdkPreview {
            target,
            prompt_id: spec.id,
            code,
        })
    }

    fn load_asset_or_raw(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        raw: Option<&str>,
        label: &str,
    ) -> Result<String, StudioError> {
        if let Some(id) = asset_id {
            return Ok(self.read_asset_document(project_id, id)?.content);
        }
        if let Some(content) = raw {
            return Ok(content.to_string());
        }
        Err(StudioError::InvalidInput(format!(
            "missing asset_id or raw content for {label}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};
    use anyhow::Result;
    use async_trait::async_trait;
    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;
    use std::fs;
    use std::sync::Arc;

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> Result<bool> {
            Ok(false)
        }
    }

    fn test_engine() -> StudioEngine {
        let store = Store::open(":memory:").unwrap();
        StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn arena_runs_3_models_and_stops_cleanly_at_cost_cap() {
        let tmp = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let project = engine
            .create_project(CreateStudioProjectInput {
                name: "AI Lab".to_string(),
                root_path: tmp.path().join("ai_lab"),
                template_id: "dev".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let yaml = r#"
id: classifier
user: "Classify {{msg}}"
variables:
  - name: msg
    required: true
output_schema:
  type: object
  required: [label]
"#;
        let mut vars = BTreeMap::new();
        vars.insert("msg".to_string(), "hello".to_string());
        let res = engine
            .run_prompt_arena(
                &project.id,
                ArenaRunInput {
                    asset_id: None,
                    raw_prompt_yaml: Some(yaml.to_string()),
                    variables: vars,
                    models: vec![
                        ArenaModelTarget {
                            provider: "openai".to_string(),
                            model: "gpt-5".to_string(),
                            estimated_cost_usd: 0.04,
                            mock_output: Some(r#"{"label":"greeting"}"#.to_string()),
                        },
                        ArenaModelTarget {
                            provider: "anthropic".to_string(),
                            model: "claude-sonnet".to_string(),
                            estimated_cost_usd: 0.04,
                            mock_output: Some(r#"{"label":"salutation"}"#.to_string()),
                        },
                        ArenaModelTarget {
                            provider: "google".to_string(),
                            model: "gemini-2.5".to_string(),
                            estimated_cost_usd: 0.04,
                            mock_output: Some(r#"{"label":"hi"}"#.to_string()),
                        },
                    ],
                    max_eval_cost_usd: Some(0.09),
                },
            )
            .await
            .unwrap();
        assert!(res.budget_stopped);
        assert_eq!(res.outputs.len(), 2);
        assert_eq!(res.outputs[0].schema_valid, Some(true));
        assert!(!res.outputs[1].diff_from_baseline.is_empty());
    }

    #[tokio::test]
    async fn eval_trace_a2a_mcp_lab_and_sdk_codegen_work_end_to_end() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("ai_e2e");
        fs::create_dir_all(proj_dir.join("assets/ai")).unwrap();
        fs::write(
            proj_dir.join("assets/ai/sample.otel.json"),
            r#"{"trace_id":"t1","spans":[{"trace_id":"t1","span_id":"s1","name":"chat","start_time_ms":0,"end_time_ms":250,"attributes":{"gen_ai.request.model":"gpt-5","gen_ai.usage.input_tokens":"100","gen_ai.usage.output_tokens":"25"}}]}"#,
        )
        .unwrap();

        let engine = test_engine();
        let project = engine
            .create_project(CreateStudioProjectInput {
                name: "AI E2E".to_string(),
                root_path: proj_dir,
                template_id: "dev".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let _ = engine.reindex_project(&project.id).unwrap();
        let trace_asset = engine
            .list_assets(&project.id, None)
            .unwrap()
            .into_iter()
            .find(|a| a.rel_path.ends_with("sample.otel.json"))
            .unwrap();
        let inspection = engine
            .inspect_otel_trace(&project.id, &trace_asset.id)
            .unwrap();
        assert_eq!(inspection.summary.total_duration_ms, 250);

        let eval = engine
            .run_eval_suite(
                &project.id,
                EvalRunInput {
                    suite_asset_id: None,
                    raw_suite: Some(
                        r#"{"id":"s1","tests":[{"id":"c1","prompt":"say hi","assertions":[{"type":"contains","value":"hi"}]}]}"#
                            .to_string(),
                    ),
                    git_ref: Some("HEAD".to_string()),
                    models: vec![ArenaModelTarget {
                        provider: "openai".to_string(),
                        model: "gpt-5".to_string(),
                        estimated_cost_usd: 0.01,
                        mock_output: Some("hi there".to_string()),
                    }],
                    max_eval_cost_usd: Some(0.5),
                    mock_outputs: BTreeMap::new(),
                },
            )
            .await
            .unwrap();
        assert_eq!(eval.status, StudioEvalStatus::Completed);
        assert_eq!(engine.list_eval_runs(&project.id, 10).unwrap().len(), 1);

        let a2a = engine
            .validate_a2a_card(
                &project.id,
                None,
                Some(r#"{"name":"Helper","url":"https://example.com/a2a","version":"1.0","skills":[{"id":"s","name":"S"}]}"#),
            )
            .unwrap();
        assert!(a2a.valid);

        let mcp = engine
            .probe_mcp_lab(
                &project.id,
                McpLabProbeInput {
                    asset_id: None,
                    server: Some("demo".to_string()),
                    token_budget: Some(100),
                    tools: vec![McpToolSpec {
                        name: "big".to_string(),
                        description: "a".repeat(200),
                        schema_json: "{}".to_string(),
                    }],
                    app_payload: Some("<script>x()</script><p>ok</p>".to_string()),
                },
            )
            .unwrap();
        assert!(!mcp.budget_audit.within_budget);
        assert!(!mcp.sanitized_app.unwrap().sanitized.contains("<script"));

        let sdk = engine
            .generate_ai_sdk_preview(
                &project.id,
                AiSdkTarget::TypeScript,
                None,
                Some("id: p1\nuser: 'Hi {{name}}'\nvariables: [{ name: name, required: true }]\n"),
            )
            .unwrap();
        assert!(sdk.code.contains("GENERATED BY MEERAI STUDIO"));
    }

    #[tokio::test]
    async fn ac19_prompt_arena_and_eval_call_real_opener_and_fail_without_mock_echo() {
        struct StubCompletionOpener;

        #[async_trait]
        impl SessionOpener for StubCompletionOpener {
            async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
                Ok(Vec::new())
            }
            async fn open_session(&self, _id: &SessionId) -> Result<OpenedSession> {
                Err(anyhow::anyhow!("not implemented"))
            }
            async fn create_session(&self) -> Result<OpenedSession> {
                Err(anyhow::anyhow!("not implemented"))
            }
            async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> Result<OpenedSession> {
                Err(anyhow::anyhow!("not implemented"))
            }
            async fn delete_session(&self, _id: &SessionId) -> Result<bool> {
                Ok(false)
            }
            async fn complete_prompt(
                &self,
                provider: &str,
                model: &str,
                _system: &str,
                _user: &str,
            ) -> Result<meerai_host::HostPromptCompletion> {
                Ok(meerai_host::HostPromptCompletion {
                    text: format!("real:{provider}/{model}"),
                    ttft_ms: 42,
                    latency_ms: 111,
                    input_tokens: 17,
                    output_tokens: 9,
                    cache_read_tokens: 4,
                    cost_usd: 0.012,
                })
            }
        }

        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(":memory:").unwrap();
        let real_engine = StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::new(StubCompletionOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let proj = real_engine
            .create_project(CreateStudioProjectInput {
                name: "AC19 Real".to_string(),
                root_path: tmp.path().join("ac19"),
                template_id: "dev".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let arena = real_engine
            .run_prompt_arena(
                &proj.id,
                ArenaRunInput {
                    asset_id: None,
                    raw_prompt_yaml: Some("id: p1\nuser: 'hello'\n".to_string()),
                    variables: BTreeMap::new(),
                    models: vec![ArenaModelTarget {
                        provider: "openai".to_string(),
                        model: "gpt-4o".to_string(),
                        estimated_cost_usd: 0.05,
                        mock_output: None,
                    }],
                    max_eval_cost_usd: Some(1.0),
                },
            )
            .await
            .unwrap();
        assert_eq!(arena.outputs[0].output_text, "real:openai/gpt-4o");
        assert_eq!(arena.outputs[0].ttft_ms, 42);
        assert_eq!(arena.outputs[0].latency_ms, 111);
        assert_eq!(arena.outputs[0].input_tokens, 17);
        assert!((arena.outputs[0].cost_usd - 0.012).abs() < 1e-6);

        let eval = real_engine
            .run_eval_suite(
                &proj.id,
                EvalRunInput {
                    suite_asset_id: None,
                    raw_suite: Some(
                        r#"{"id":"s","tests":[{"id":"c1","prompt":"hello","assertions":[{"type":"contains","value":"real:openai/gpt-4o"}]}]}"#
                            .to_string(),
                    ),
                    git_ref: None,
                    models: vec![ArenaModelTarget {
                        provider: "openai".to_string(),
                        model: "gpt-4o".to_string(),
                        estimated_cost_usd: 0.05,
                        mock_output: None,
                    }],
                    max_eval_cost_usd: Some(1.0),
                    mock_outputs: BTreeMap::new(),
                },
            )
            .await
            .unwrap();
        assert_eq!(eval.status, StudioEvalStatus::Completed);

        let dummy_engine = test_engine();
        let dummy_proj = dummy_engine
            .create_project(CreateStudioProjectInput {
                name: "AC19 Fail".to_string(),
                root_path: tmp.path().join("ac19_fail"),
                template_id: "dev".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let err = dummy_engine
            .run_prompt_arena(
                &dummy_proj.id,
                ArenaRunInput {
                    asset_id: None,
                    raw_prompt_yaml: Some("id: p1\nuser: 'hello'\n".to_string()),
                    variables: BTreeMap::new(),
                    models: vec![ArenaModelTarget {
                        provider: "openai".to_string(),
                        model: "gpt-4o".to_string(),
                        estimated_cost_usd: 0.01,
                        mock_output: None,
                    }],
                    max_eval_cost_usd: Some(1.0),
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(err, StudioError::InvalidInput(_)), "got {err:?}");
    }
}
