use std::sync::Arc;

use meerai_common::settings::{
    ContextSettings, DEFAULT_TEMPERATURE, EffortLevel, RoutingSettings, ServiceTier, TaskType,
    Temperature,
};
use meerai_policy::PolicyEngine;
use meerai_session::Session;

use crate::routing::RoutingCoordinator;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TokenPricing {
    pub input_per_mtok: f64,
    pub output_per_mtok: f64,
    pub cache_read_per_mtok: Option<f64>,
    pub cache_write_per_mtok: Option<f64>,
}

impl TokenPricing {
    pub fn cost_usd(&self, usage: meerai_session::Usage) -> f64 {
        let prompt = usage.prompt_tokens.unwrap_or(0).max(0) as f64;
        let cached = usage.cached_tokens.unwrap_or(0).max(0) as f64;
        let written = usage.cache_creation_tokens.unwrap_or(0).max(0) as f64;
        let uncached = (prompt - cached - written).max(0.0);
        let completion = usage.completion_tokens.unwrap_or(0).max(0) as f64;
        let cache_read = self.cache_read_per_mtok.unwrap_or(self.input_per_mtok);
        let cache_write = self.cache_write_per_mtok.unwrap_or(self.input_per_mtok);
        (uncached * self.input_per_mtok
            + cached * cache_read
            + written * cache_write
            + completion * self.output_per_mtok)
            / 1_000_000.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadOnlyDriftPolicy {
    #[default]
    Enforce,
    Exempt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HarnessConfig {
    pub context_window_tokens: u64,
    pub high_watermark_pct: u8,
    pub spill_max_inline_tokens: u64,
    pub verbatim_window_turns: usize,
    pub reasoning_pruning: bool,
    pub prompt_caching: bool,
    pub service_tier: ServiceTier,
    pub plan_usage: bool,
    pub rollback_on_verify_failure: bool,
    pub recovery_model: Option<String>,
    pub max_steps_per_turn: usize,
    pub no_progress_fail_steps: usize,
    pub read_only_drift: ReadOnlyDriftPolicy,
    pub read_only_drift_fail_steps: usize,
    pub redundant_read_fail_steps: usize,
    pub step_limit_continuations: usize,
    pub auto_memory: bool,
    pub auto_title: bool,
    pub tool_timeout_ms: u64,
    pub max_session_tokens: Option<u64>,
    pub max_turn_secs: u64,
    pub summarizer_model: Option<String>,
    pub temperature: Option<f32>,
    pub effort: Option<EffortLevel>,
    pub effort_levels: Option<Vec<EffortLevel>>,
    pub token_pricing: Option<TokenPricing>,
    pub routing: RoutingSettings,
}

impl Default for HarnessConfig {
    fn default() -> Self {
        Self {
            context_window_tokens: 128_000,
            high_watermark_pct: 75,
            spill_max_inline_tokens: 12_500,
            verbatim_window_turns: 4,
            reasoning_pruning: true,
            prompt_caching: true,
            service_tier: ServiceTier::Standard,
            plan_usage: false,
            rollback_on_verify_failure: false,
            recovery_model: None,
            max_steps_per_turn: 0,
            no_progress_fail_steps: 12,
            read_only_drift: ReadOnlyDriftPolicy::Enforce,
            read_only_drift_fail_steps: 40,
            redundant_read_fail_steps: 10,
            step_limit_continuations: 2,
            auto_memory: true,
            auto_title: false,
            tool_timeout_ms: 120_000,
            max_session_tokens: None,
            max_turn_secs: 1_800,
            summarizer_model: None,
            temperature: Some(DEFAULT_TEMPERATURE),
            effort: Some(EffortLevel::Medium),
            effort_levels: None,
            token_pricing: None,
            routing: RoutingSettings::default(),
        }
    }
}

impl HarnessConfig {
    pub fn from_context_settings(context: Option<&ContextSettings>) -> Self {
        let mut cfg = Self::default();
        let Some(context) = context else {
            return cfg;
        };
        if let Some(value) = context.context_window_tokens {
            cfg.context_window_tokens = value;
        }
        if let Some(value) = context.high_watermark_pct {
            cfg.high_watermark_pct = value;
        }
        if let Some(value) = context.spill_max_inline_tokens {
            cfg.spill_max_inline_tokens = value;
        }
        if let Some(value) = context.verbatim_window_turns {
            cfg.verbatim_window_turns = value;
        }
        if let Some(value) = context.reasoning_pruning {
            cfg.reasoning_pruning = value;
        }
        if let Some(value) = context.prompt_caching {
            cfg.prompt_caching = value;
        }
        if let Some(value) = context.service_tier {
            cfg.service_tier = value;
        }
        if let Some(value) = context.rollback_on_verify_failure {
            cfg.rollback_on_verify_failure = value;
        }
        if let Some(value) = &context.recovery_model {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                cfg.recovery_model = Some(trimmed.to_string());
            }
        }
        if let Some(value) = context.no_progress_fail_steps {
            // The diagnostic notice must still fire before the turn fails.
            cfg.no_progress_fail_steps = value.max(3);
        }
        if let Some(value) = context.read_only_drift_fail_steps {
            cfg.read_only_drift_fail_steps = value.max(3);
        }
        if let Some(value) = context.redundant_read_fail_steps {
            cfg.redundant_read_fail_steps = value.max(3);
        }
        if let Some(value) = context.max_steps_per_turn {
            cfg.max_steps_per_turn = value;
        }
        if let Some(value) = context.step_limit_continuations {
            cfg.step_limit_continuations = value;
        }
        if let Some(value) = context.auto_memory {
            cfg.auto_memory = value;
        }
        if let Some(value) = context.tool_timeout_ms {
            cfg.tool_timeout_ms = value;
        }
        if let Some(value) = context.max_session_tokens {
            cfg.max_session_tokens = Some(value);
        }
        if let Some(value) = context.max_turn_secs {
            cfg.max_turn_secs = value;
        }
        if let Some(value) = &context.summarizer_model {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                cfg.summarizer_model = Some(trimmed.to_string());
            }
        }
        let effort = context.effort.unwrap_or_default();
        cfg.effort = Some(effort);
        cfg.temperature = context
            .temperature
            .and_then(Temperature::effective)
            .or_else(|| Temperature::new(effort.default_temperature()).effective());
        cfg
    }

    pub fn with_routing(mut self, routing: RoutingSettings) -> Self {
        self.routing = routing;
        self
    }

    pub fn route_model(&self, task: &TaskType, fallback: &str) -> String {
        crate::routing::route_model(&self.routing, task, fallback)
    }
}

pub struct AgentHarness {
    pub session: Session,
    pub policy: PolicyEngine,
    pub config: HarnessConfig,
    pub routing: Option<Arc<RoutingCoordinator>>,
    pub agent_id: Option<String>,
}

impl AgentHarness {
    pub fn new(session: Session, policy: PolicyEngine) -> Self {
        Self {
            session,
            policy,
            config: HarnessConfig::default(),
            routing: None,
            agent_id: None,
        }
    }

    pub fn set_sampling(
        &mut self,
        effort: Option<meerai_common::settings::EffortLevel>,
        temperature: Option<f32>,
    ) {
        if let Some(effort) = effort {
            self.config.effort = Some(effort);
        }
        self.config.temperature = temperature
            .and_then(|value| meerai_common::settings::Temperature::new(value).effective());
    }
}

impl std::fmt::Debug for AgentHarness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentHarness")
            .field("session", self.session.id())
            .field("policy", &self.policy)
            .field("config", &self.config)
            .finish()
    }
}
