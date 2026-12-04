use std::collections::HashSet;

use meerai_web_protocol::ProvidersResponse;

use super::providers::{filtered_models_sorted, filtered_providers_sorted, is_recent_model};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComboOption {
    pub value: String,
    pub label: String,
    pub meta: Option<String>,
    pub badge: Option<String>,
    pub badge_tone: Option<&'static str>,
    pub keywords: String,
    pub is_reset: bool,
}

impl ComboOption {
    pub fn reset(label: impl Into<String>) -> Self {
        Self {
            value: String::new(),
            label: label.into(),
            meta: None,
            badge: None,
            badge_tone: None,
            keywords: "default inherit reset none clear all".to_owned(),
            is_reset: true,
        }
    }
}

pub fn provider_combo_options(
    providers: Option<&ProvidersResponse>,
    active_provider: Option<&str>,
    reset_label: Option<&str>,
) -> Vec<ComboOption> {
    let mut out = Vec::new();
    if let Some(label) = reset_label {
        out.push(ComboOption::reset(label));
    }
    for provider in filtered_providers_sorted(providers, active_provider, "") {
        let meta = (provider.display_name != provider.id).then(|| provider.id.clone());
        let badge_tone = if provider.configured { "ok" } else { "muted" };
        out.push(ComboOption {
            keywords: format!(
                "{} {} {} {}",
                provider.id, provider.display_name, provider.adapter, provider.status_badge
            ),
            value: provider.id,
            label: provider.display_name,
            meta,
            badge: Some(provider.status_badge),
            badge_tone: Some(badge_tone),
            is_reset: false,
        });
    }
    out
}

pub fn model_combo_options(
    providers: Option<&ProvidersResponse>,
    effective_provider: Option<&str>,
    reset_label: Option<&str>,
) -> Vec<ComboOption> {
    let mut out = Vec::new();
    if let Some(label) = reset_label {
        out.push(ComboOption::reset(label));
    }
    let default_models: std::collections::HashMap<&str, &str> = providers
        .map(|resp| {
            resp.providers
                .iter()
                .filter_map(|p| p.default_model.as_deref().map(|m| (p.id.as_str(), m)))
                .collect()
        })
        .unwrap_or_default();

    for model in filtered_models_sorted(providers, effective_provider, effective_provider, "") {
        let label = if model.display_name.trim().is_empty() {
            model.id.clone()
        } else {
            model.display_name.clone()
        };
        let meta = match effective_provider {
            None => {
                if label != model.id {
                    Some(format!("{} · {}", model.provider, model.id))
                } else {
                    Some(model.provider.clone())
                }
            }
            Some(_) => (label != model.id).then(|| model.id.clone()),
        };
        let is_recent = is_recent_model(providers, &model.provider, &model.id);
        let is_default = default_models
            .get(model.provider.as_str())
            .is_some_and(|d| *d == model.id);
        let (badge, badge_tone) = if is_recent {
            (Some("recent".to_owned()), Some("info"))
        } else if is_default {
            (Some("default".to_owned()), Some("ok"))
        } else {
            (None, None)
        };
        out.push(ComboOption {
            keywords: format!(
                "{} {} {}/{}",
                model.id, model.display_name, model.provider, model.id
            ),
            value: model.id,
            label,
            meta,
            badge,
            badge_tone,
            is_reset: false,
        });
    }
    out
}

pub fn context_model_spec_options(providers: Option<&ProvidersResponse>) -> Vec<ComboOption> {
    let Some(resp) = providers else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let adapter_for = |provider_id: &str| -> String {
        resp.providers
            .iter()
            .find(|p| p.id == provider_id)
            .map(|p| p.adapter.clone())
            .unwrap_or_else(|| provider_id.to_owned())
    };
    for model in &resp.models {
        let adapter = adapter_for(&model.provider);
        let spec = format!("{adapter}::{}", model.id);
        if seen.insert(spec.clone()) {
            let meta = (model.display_name != model.id).then(|| model.display_name.clone());
            out.push(ComboOption {
                keywords: format!(
                    "{} {} {} {} {}",
                    spec, model.provider, adapter, model.id, model.display_name
                ),
                value: spec.clone(),
                label: spec,
                meta,
                badge: None,
                badge_tone: None,
                is_reset: false,
            });
        }
    }
    for (provider_id, recent) in &resp.recent_models {
        let adapter = adapter_for(provider_id);
        for model_id in recent {
            let spec = format!("{adapter}::{model_id}");
            if seen.insert(spec.clone()) {
                out.push(ComboOption {
                    keywords: format!("{spec} {provider_id} {adapter} {model_id}"),
                    value: spec.clone(),
                    label: spec,
                    meta: None,
                    badge: Some("recent".to_owned()),
                    badge_tone: Some("info"),
                    is_reset: false,
                });
            }
        }
    }
    out
}

pub fn filter_combo_options(options: &[ComboOption], query: &str) -> Vec<ComboOption> {
    let trimmed = query.trim().to_ascii_lowercase();
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if tokens.is_empty() {
        return options.to_vec();
    }

    let mut ranked: Vec<(u8, u8, usize, ComboOption)> = options
        .iter()
        .enumerate()
        .filter_map(|(idx, option)| {
            let val_l = option.value.to_ascii_lowercase();
            let label_l = option.label.to_ascii_lowercase();
            let meta_l = option
                .meta
                .as_deref()
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            let badge_l = option
                .badge
                .as_deref()
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            let kw_l = option.keywords.to_ascii_lowercase();

            let all_match = tokens.iter().all(|tok| {
                val_l.contains(tok)
                    || label_l.contains(tok)
                    || meta_l.contains(tok)
                    || badge_l.contains(tok)
                    || kw_l.contains(tok)
            });
            if !all_match {
                return None;
            }

            let match_tier = if val_l == trimmed || label_l == trimmed {
                0
            } else if val_l.starts_with(&trimmed) || label_l.starts_with(&trimmed) {
                1
            } else if val_l.contains(&trimmed) || label_l.contains(&trimmed) {
                2
            } else {
                3
            };
            let reset_rank = u8::from(option.is_reset);
            Some((reset_rank, match_tier, idx, option.clone()))
        })
        .collect();

    ranked.sort_by_key(|(reset_rank, match_tier, idx, _)| (*reset_rank, *match_tier, *idx));
    ranked.into_iter().map(|(_, _, _, opt)| opt).collect()
}

pub fn custom_combo_candidate(
    query: &str,
    options: &[ComboOption],
    allow_custom: bool,
) -> Option<String> {
    if !allow_custom {
        return None;
    }
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    if options
        .iter()
        .any(|opt| !opt.is_reset && opt.value == trimmed)
    {
        return None;
    }
    Some(trimmed.to_owned())
}

pub fn blur_combo_commit_value(
    query: &str,
    filtered: &[ComboOption],
    options: &[ComboOption],
    allow_custom: bool,
    commit_custom_on_blur: bool,
) -> Option<String> {
    if !commit_custom_on_blur {
        return None;
    }
    let trimmed = query.trim();
    if let Some(exact) = options.iter().find(|opt| {
        !opt.is_reset
            && (opt.value.eq_ignore_ascii_case(trimmed) || opt.label.eq_ignore_ascii_case(trimmed))
    }) {
        return Some(exact.value.clone());
    }
    let has_non_reset_match = filtered.iter().any(|opt| !opt.is_reset);
    if !has_non_reset_match {
        return custom_combo_candidate(query, options, allow_custom);
    }
    None
}

pub fn combo_display_text(value: &str, options: &[ComboOption]) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(found) = options
        .iter()
        .find(|opt| !opt.is_reset && opt.value == trimmed)
    {
        found.label.clone()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meerai_web_protocol::{AuthKindDto, ModelItemDto, ProviderItemDto};
    use std::collections::BTreeMap;

    fn sample_providers() -> ProvidersResponse {
        ProvidersResponse {
            default_provider: Some("gemini".to_owned()),
            providers: vec![
                ProviderItemDto {
                    id: "opencode-go".to_owned(),
                    display_name: "OpenCode Go".to_owned(),
                    adapter: "openai".to_owned(),
                    auth_kind: AuthKindDto::ApiKey,
                    configured: true,
                    status_badge: "saved".to_owned(),
                    env_vars: Vec::new(),
                    default_model: Some("deepseek-v4.1-flash".to_owned()),
                    base_url: None,
                    is_custom: false,
                },
                ProviderItemDto {
                    id: "gemini".to_owned(),
                    display_name: "Google Gemini".to_owned(),
                    adapter: "gemini".to_owned(),
                    auth_kind: AuthKindDto::ApiKey,
                    configured: true,
                    status_badge: "active".to_owned(),
                    env_vars: Vec::new(),
                    default_model: Some("gemini-4-neon".to_owned()),
                    base_url: None,
                    is_custom: false,
                },
            ],
            models: vec![
                ModelItemDto {
                    id: "deepseek-v4.1-flash".to_owned(),
                    provider: "opencode-go".to_owned(),
                    display_name: "DeepSeek V4.1 Flash".to_owned(),
                    context_window_tokens: None,
                    max_output_tokens: None,
                    supports_reasoning: true,
                    supports_vision: false,
                    supports_tools: true,
                    is_custom: false,
                },
                ModelItemDto {
                    id: "gemini-4-neon".to_owned(),
                    provider: "gemini".to_owned(),
                    display_name: "Gemini 4 Neon".to_owned(),
                    context_window_tokens: None,
                    max_output_tokens: None,
                    supports_reasoning: true,
                    supports_vision: false,
                    supports_tools: true,
                    is_custom: false,
                },
            ],
            recent_models: BTreeMap::from([(
                "opencode-go".to_owned(),
                vec!["qwen4-max".to_owned()],
            )]),
        }
    }

    #[test]
    fn provider_combo_options_prepend_reset_and_match_tokens() {
        let resp = sample_providers();
        let opts = provider_combo_options(Some(&resp), Some("gemini"), Some("Inherit Hub default"));
        assert_eq!(opts[0].value, "");
        assert!(opts[0].is_reset);
        assert_eq!(opts[1].value, "gemini");
        assert_eq!(opts[2].value, "opencode-go");

        let filtered = filter_combo_options(&opts, "open saved");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].value, "opencode-go");

        let reset_filtered = filter_combo_options(&opts, "inherit");
        assert_eq!(reset_filtered.len(), 1);
        assert!(reset_filtered[0].is_reset);
    }

    #[test]
    fn model_combo_options_include_recent_and_custom_candidate() {
        let resp = sample_providers();
        let opts = model_combo_options(Some(&resp), Some("opencode-go"), Some("Provider default"));
        assert!(
            opts.iter()
                .any(|o| o.value == "qwen4-max" && o.badge.as_deref() == Some("recent"))
        );
        assert!(opts.iter().any(|o| o.value == "deepseek-v4.1-flash"));

        assert_eq!(
            custom_combo_candidate("qwen4-max", &opts, true),
            None,
            "known option must not produce a duplicate custom row"
        );
        assert_eq!(
            custom_combo_candidate("custom-model-v2", &opts, true).as_deref(),
            Some("custom-model-v2")
        );
        assert_eq!(
            custom_combo_candidate("custom-model-v2", &opts, false),
            None
        );
    }

    #[test]
    fn blur_commit_matches_exact_id_or_unmatched_custom_only() {
        let resp = sample_providers();
        let opts = model_combo_options(Some(&resp), Some("opencode-go"), Some("Provider default"));

        let partial = filter_combo_options(&opts, "deep");
        assert_eq!(
            blur_combo_commit_value("deep", &partial, &opts, true, true),
            None
        );

        let exact = filter_combo_options(&opts, "deepseek-v4.1-flash");
        assert_eq!(
            blur_combo_commit_value("deepseek-v4.1-flash", &exact, &opts, true, true).as_deref(),
            Some("deepseek-v4.1-flash")
        );

        let custom = filter_combo_options(&opts, "my-custom-id");
        assert_eq!(
            blur_combo_commit_value("my-custom-id", &custom, &opts, true, true).as_deref(),
            Some("my-custom-id")
        );
    }

    #[test]
    fn context_model_specs_build_adapter_qualified_options() {
        let resp = sample_providers();
        let opts = context_model_spec_options(Some(&resp));
        assert!(
            opts.iter()
                .any(|o| o.value == "openai::deepseek-v4.1-flash")
        );
        assert!(opts.iter().any(|o| o.value == "openai::qwen4-max"));
        assert!(opts.iter().any(|o| o.value == "gemini::gemini-4-neon"));
    }
}
