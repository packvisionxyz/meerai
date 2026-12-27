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

#[cfg(test)]
mod tests {
    use super::*;
    use meerai_common::settings::Temperature;

    fn usage(prompt: i32, cached: i32, completion: i32) -> meerai_session::Usage {
        meerai_session::Usage {
            prompt_tokens: Some(prompt),
            completion_tokens: Some(completion),
            total_tokens: Some(prompt + completion),
            cached_tokens: Some(cached),
            cache_creation_tokens: None,
        }
    }

    #[test]
    fn cached_prompt_tokens_are_billed_at_the_cache_read_price() {
        let pricing = TokenPricing {
            input_per_mtok: 0.15,
            output_per_mtok: 0.6,
            cache_read_per_mtok: Some(0.003),
            cache_write_per_mtok: None,
        };
        let cost = pricing.cost_usd(usage(1_000_000, 900_000, 0));
        let expected = 100_000.0 / 1_000_000.0 * 0.15 + 900_000.0 / 1_000_000.0 * 0.003;
        assert!(
            (cost - expected).abs() < 1e-12,
            "cached tokens must use the cache read price, got {cost} want {expected}"
        );
        assert!(
            cost < 0.02,
            "a 90% cache hit must not cost the full input price, got {cost}"
        );
    }

    #[test]
    fn a_missing_cache_read_price_falls_back_to_the_input_price() {
        let pricing = TokenPricing {
            input_per_mtok: 3.0,
            output_per_mtok: 15.0,
            cache_read_per_mtok: None,
            cache_write_per_mtok: None,
        };
        let cost = pricing.cost_usd(usage(1_000_000, 500_000, 0));
        assert!((cost - 3.0).abs() < 1e-12, "got {cost}");
    }

    #[test]
    fn output_tokens_are_billed_at_the_output_price() {
        let pricing = TokenPricing {
            input_per_mtok: 0.15,
            output_per_mtok: 0.6,
            cache_read_per_mtok: Some(0.003),
            cache_write_per_mtok: None,
        };
        let cost = pricing.cost_usd(usage(0, 0, 1_000_000));
        assert!((cost - 0.6).abs() < 1e-12, "got {cost}");
    }

    #[test]
    fn cached_tokens_above_the_prompt_count_never_produce_a_negative_charge() {
        let pricing = TokenPricing {
            input_per_mtok: 0.15,
            output_per_mtok: 0.6,
            cache_read_per_mtok: Some(0.003),
            cache_write_per_mtok: None,
        };
        let cost = pricing.cost_usd(usage(100, 500, 0));
        assert!(cost >= 0.0, "got {cost}");
        assert!(
            (cost - 500.0 / 1_000_000.0 * 0.003).abs() < 1e-12,
            "got {cost}"
        );
    }

    #[test]
    fn cache_write_tokens_are_billed_at_the_cache_write_price() {
        let pricing = TokenPricing {
            input_per_mtok: 3.0,
            output_per_mtok: 15.0,
            cache_read_per_mtok: Some(0.3),
            cache_write_per_mtok: Some(3.75),
        };
        let usage = meerai_session::Usage {
            prompt_tokens: Some(1_000_000),
            completion_tokens: Some(0),
            total_tokens: Some(1_000_000),
            cached_tokens: Some(400_000),
            cache_creation_tokens: Some(200_000),
        };
        let cost = pricing.cost_usd(usage);
        let expected = 400_000.0 / 1_000_000.0 * 3.0
            + 400_000.0 / 1_000_000.0 * 0.3
            + 200_000.0 / 1_000_000.0 * 3.75;
        assert!(
            (cost - expected).abs() < 1e-12,
            "cache writes must use the cache write price, got {cost} want {expected}"
        );
    }

    #[test]
    fn a_missing_cache_write_price_falls_back_to_the_input_price() {
        let pricing = TokenPricing {
            input_per_mtok: 3.0,
            output_per_mtok: 15.0,
            cache_read_per_mtok: Some(0.3),
            cache_write_per_mtok: None,
        };
        let usage = meerai_session::Usage {
            prompt_tokens: Some(1_000_000),
            completion_tokens: Some(0),
            total_tokens: Some(1_000_000),
            cached_tokens: Some(0),
            cache_creation_tokens: Some(1_000_000),
        };
        let cost = pricing.cost_usd(usage);
        assert!((cost - 3.0).abs() < 1e-12, "got {cost}");
    }

    #[test]
    fn context_temperature_flows_into_the_harness() {
        let config = HarnessConfig::from_context_settings(Some(&ContextSettings {
            temperature: Some(Temperature::new(0.7)),
            ..ContextSettings::default()
        }));
        assert_eq!(config.temperature, Some(0.7));

        let config = HarnessConfig::from_context_settings(Some(&ContextSettings {
            temperature: Some(Temperature::new(5.0)),
            ..ContextSettings::default()
        }));
        assert_eq!(config.temperature, Some(DEFAULT_TEMPERATURE));
        assert_eq!(config.effort, Some(EffortLevel::Medium));

        let high = HarnessConfig::from_context_settings(Some(&ContextSettings {
            effort: Some(EffortLevel::High),
            ..ContextSettings::default()
        }));
        assert_eq!(high.effort, Some(EffortLevel::High));
        assert_eq!(high.temperature, Some(0.5));
    }

    #[test]
    fn step_budget_defaults_to_unlimited_and_caps_flow_from_settings() {
        assert_eq!(HarnessConfig::default().max_steps_per_turn, 0);
        assert_eq!(HarnessConfig::default().step_limit_continuations, 2);

        let capped = HarnessConfig::from_context_settings(Some(&ContextSettings {
            max_steps_per_turn: Some(7),
            ..ContextSettings::default()
        }));
        assert_eq!(capped.max_steps_per_turn, 7);

        let unlimited = HarnessConfig::from_context_settings(Some(&ContextSettings {
            max_steps_per_turn: Some(0),
            ..ContextSettings::default()
        }));
        assert_eq!(unlimited.max_steps_per_turn, 0);

        let no_continuations = HarnessConfig::from_context_settings(Some(&ContextSettings {
            step_limit_continuations: Some(0),
            ..ContextSettings::default()
        }));
        assert_eq!(no_continuations.step_limit_continuations, 0);
    }

    #[test]
    fn plan_usage_defaults_off() {
        assert!(!HarnessConfig::default().plan_usage);
        assert!(!HarnessConfig::from_context_settings(None).plan_usage);
    }

    #[test]
    fn no_progress_limit_flows_from_context_settings() {
        assert_eq!(HarnessConfig::default().no_progress_fail_steps, 12);
        let config = HarnessConfig::from_context_settings(Some(&ContextSettings {
            no_progress_fail_steps: Some(30),
            ..ContextSettings::default()
        }));
        assert_eq!(config.no_progress_fail_steps, 30);
    }

    #[test]
    fn no_progress_limit_keeps_room_for_the_diagnostic() {
        for requested in [0, 1, 2] {
            let config = HarnessConfig::from_context_settings(Some(&ContextSettings {
                no_progress_fail_steps: Some(requested),
                ..ContextSettings::default()
            }));
            assert_eq!(config.no_progress_fail_steps, 3, "requested {requested}");
        }
    }

    #[test]
    fn read_only_drift_limits_default_and_flow_from_context_settings() {
        let defaults = HarnessConfig::default();
        assert_eq!(defaults.read_only_drift_fail_steps, 40);
        assert_eq!(defaults.redundant_read_fail_steps, 10);

        let custom = HarnessConfig::from_context_settings(Some(&ContextSettings {
            read_only_drift_fail_steps: Some(60),
            redundant_read_fail_steps: Some(14),
            ..ContextSettings::default()
        }));
        assert_eq!(custom.read_only_drift_fail_steps, 60);
        assert_eq!(custom.redundant_read_fail_steps, 14);

        for requested in [0, 1, 2] {
            let clamped = HarnessConfig::from_context_settings(Some(&ContextSettings {
                read_only_drift_fail_steps: Some(requested),
                redundant_read_fail_steps: Some(requested),
                ..ContextSettings::default()
            }));
            assert_eq!(clamped.read_only_drift_fail_steps, 3);
            assert_eq!(clamped.redundant_read_fail_steps, 3);
        }
    }

    #[test]
    fn service_tier_defaults_to_standard_and_flows_from_context_settings() {
        assert_eq!(HarnessConfig::default().service_tier, ServiceTier::Standard);
        assert_eq!(
            HarnessConfig::from_context_settings(None).service_tier,
            ServiceTier::Standard
        );

        let flex = HarnessConfig::from_context_settings(Some(&ContextSettings {
            service_tier: Some(ServiceTier::Flex),
            ..ContextSettings::default()
        }));
        assert_eq!(flex.service_tier, ServiceTier::Flex);
    }
}
