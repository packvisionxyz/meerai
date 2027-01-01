use std::sync::{Arc, RwLock};

use anyhow::{Context, Result};
use meerai_common::providers::{
    ModelLoadState, ProbedModelInfo, RuntimeProviderState, canonical_provider_id, resolve_api_key,
};
use meerai_common::secrets::SecretStore;
use meerai_common::settings::EffortLevel;
use reqwest::Url;
use serde_json::Value;

use crate::network::probe_http_client;

pub const DEFAULT_OLLAMA_BASE_URL: &str = "http://127.0.0.1:11434/v1/";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbedServerKind {
    LlamaCpp,
    Ollama,
    OpenAiCompatible,
    Unreachable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProviderProbeResult {
    pub provider_id: String,
    pub reachable: bool,
    pub server_kind: ProbedServerKind,
    pub models: Vec<ProbedModelInfo>,
    pub error: Option<String>,
}

pub fn models_endpoint(base_url: &str) -> Result<Url> {
    let trimmed = base_url.trim();
    let normalized = if trimmed.ends_with('/') {
        trimmed.to_string()
    } else {
        format!("{trimmed}/")
    };
    let parsed =
        Url::parse(&normalized).with_context(|| format!("Invalid base URL '{base_url}'"))?;
    parsed
        .join("models")
        .with_context(|| format!("Failed to build models URL from '{base_url}'"))
}

pub fn props_endpoint(base_url: &str, model: Option<&str>) -> Result<Url> {
    let mut parsed =
        Url::parse(base_url.trim()).with_context(|| format!("Invalid base URL '{base_url}'"))?;
    let trimmed_path = parsed.path().trim_end_matches('/');
    let root_path = trimmed_path
        .strip_suffix("/v1")
        .unwrap_or(trimmed_path)
        .trim_end_matches('/');
    let target_path = if root_path.is_empty() {
        "/props".to_string()
    } else {
        format!("{root_path}/props")
    };
    parsed.set_path(&target_path);
    parsed.set_query(None);
    parsed.set_fragment(None);
    if let Some(model_id) = model.map(str::trim).filter(|id| !id.is_empty()) {
        parsed.query_pairs_mut().append_pair("model", model_id);
    }
    Ok(parsed)
}

pub fn ollama_tags_endpoint(base_url: &str) -> Result<Url> {
    let mut parsed =
        Url::parse(base_url.trim()).with_context(|| format!("Invalid base URL '{base_url}'"))?;
    let trimmed_path = parsed.path().trim_end_matches('/');
    let root_path = trimmed_path
        .strip_suffix("/v1")
        .unwrap_or(trimmed_path)
        .trim_end_matches('/');
    let target_path = if root_path.is_empty() {
        "/api/tags".to_string()
    } else {
        format!("{root_path}/api/tags")
    };
    parsed.set_path(&target_path);
    parsed.set_query(None);
    parsed.set_fragment(None);
    Ok(parsed)
}

fn parse_ctx_from_args(args: &[Value]) -> Option<u64> {
    let mut iter = args.iter().filter_map(Value::as_str);
    while let Some(arg) = iter.next() {
        if matches!(arg, "--ctx-size" | "-c") {
            return iter
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .filter(|&v| v > 0);
        }
        if let Some(val) = arg.strip_prefix("--ctx-size=") {
            return val.parse::<u64>().ok().filter(|&v| v > 0);
        }
    }
    None
}

fn positive_u64(value: Option<&Value>) -> Option<u64> {
    value.and_then(Value::as_u64).filter(|&v| v > 0)
}

pub fn parse_models_response(raw: &str) -> Result<Vec<ProbedModelInfo>> {
    let root: Value = serde_json::from_str(raw).context("failed to parse /v1/models JSON")?;
    let entries = root
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| root.get("models").and_then(Value::as_array))
        .context("models response has no data/models list")?;

    let mut out = Vec::new();
    for entry in entries {
        let Some(id) = entry
            .get("id")
            .and_then(Value::as_str)
            .or_else(|| entry.get("model").and_then(Value::as_str))
            .or_else(|| entry.get("name").and_then(Value::as_str))
            .map(str::trim)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        if out
            .iter()
            .any(|existing: &ProbedModelInfo| existing.id == id)
        {
            continue;
        }
        let n_ctx_train = positive_u64(entry.pointer("/meta/n_ctx_train"));
        let explicit_ctx = positive_u64(entry.get("context_length"))
            .or_else(|| positive_u64(entry.get("max_model_len")));
        let load_state = entry
            .pointer("/status/value")
            .and_then(Value::as_str)
            .map(ModelLoadState::parse)
            .unwrap_or(ModelLoadState::Unknown);
        let arg_ctx = entry
            .pointer("/status/args")
            .and_then(Value::as_array)
            .and_then(|args| parse_ctx_from_args(args));

        out.push(ProbedModelInfo {
            id: id.to_string(),
            load_state,
            context_window: explicit_ctx.or(arg_ctx),
            n_ctx_train,
            ..ProbedModelInfo::default()
        });
    }
    Ok(out)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbedProps {
    pub n_ctx: Option<u64>,
    pub supports_vision: Option<bool>,
    pub supports_tools: Option<bool>,
    pub effort_levels: Option<Vec<EffortLevel>>,
    pub default_temperature: Option<f32>,
    pub default_top_p: Option<f32>,
    pub default_top_k: Option<u32>,
}

pub fn parse_props_response(raw: &str) -> Result<ProbedProps> {
    let root: Value = serde_json::from_str(raw).context("failed to parse /props JSON")?;
    if !root.is_object() {
        anyhow::bail!("/props response is not a JSON object");
    }
    let n_ctx = positive_u64(root.pointer("/default_generation_settings/n_ctx"));
    let supports_vision = root.pointer("/modalities/vision").and_then(Value::as_bool);

    let caps = root.get("chat_template_caps");
    let supports_tools = caps.and_then(|caps| {
        caps.get("supports_tool_calls")
            .and_then(Value::as_bool)
            .or_else(|| caps.get("supports_tools").and_then(Value::as_bool))
    });

    let effort_levels = caps.and_then(|caps| {
        if let Some(arr) = caps
            .get("reasoning_effort_levels")
            .and_then(Value::as_array)
        {
            let mut levels: Vec<EffortLevel> = arr
                .iter()
                .filter_map(Value::as_str)
                .filter_map(EffortLevel::parse)
                .collect();
            if !levels.is_empty() {
                levels.sort();
                levels.dedup();
                return Some(levels);
            }
        }
        match (
            caps.get("supports_reasoning_effort")
                .and_then(Value::as_bool),
            caps.get("supports_preserve_reasoning")
                .and_then(Value::as_bool),
        ) {
            (Some(true), _) => Some(EffortLevel::ALL.to_vec()),
            (Some(false), preserve) if preserve != Some(true) => Some(Vec::new()),
            _ => None,
        }
    });

    let params = root.pointer("/default_generation_settings/params");
    let default_temperature = params
        .and_then(|p| p.get("temperature"))
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .filter(|v| v.is_finite() && (0.0..=2.0).contains(v));
    let default_top_p = params
        .and_then(|p| p.get("top_p"))
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .filter(|v| v.is_finite() && (0.0..=1.0).contains(v));
    let default_top_k = params
        .and_then(|p| p.get("top_k"))
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok());

    Ok(ProbedProps {
        n_ctx,
        supports_vision,
        supports_tools,
        effort_levels,
        default_temperature,
        default_top_p,
        default_top_k,
    })
}

fn merge_props(model: &mut ProbedModelInfo, props: &ProbedProps) {
    if props.n_ctx.is_some() {
        model.context_window = props.n_ctx;
    }
    if props.supports_vision.is_some() {
        model.supports_vision = props.supports_vision;
    }
    if props.supports_tools.is_some() {
        model.supports_tools = props.supports_tools;
    }
    if props.effort_levels.is_some() {
        model.effort_levels = props.effort_levels.clone();
    }
    if props.default_temperature.is_some() {
        model.default_temperature = props.default_temperature;
    }
    if props.default_top_p.is_some() {
        model.default_top_p = props.default_top_p;
    }
    if props.default_top_k.is_some() {
        model.default_top_k = props.default_top_k;
    }
}

fn resolve_optional_bearer(
    runtime: &Arc<RwLock<RuntimeProviderState>>,
    secrets: &Arc<dyn SecretStore>,
    provider_id: &str,
) -> Option<String> {
    let provider = runtime
        .read()
        .ok()
        .map(|state| state.catalog.provider_or_synthesized(provider_id))?;
    resolve_api_key(&provider, secrets.as_ref()).ok().flatten()
}

fn apply_auth(req: reqwest::RequestBuilder, token: Option<&str>) -> reqwest::RequestBuilder {
    match token.map(str::trim).filter(|t| !t.is_empty()) {
        Some(key) => req.bearer_auth(key),
        None => req,
    }
}

fn short_probe_error(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        "Timed out contacting server".to_string()
    } else if err.is_connect() {
        "Server is unreachable".to_string()
    } else {
        format!("Request failed: {err}")
    }
}

async fn fetch_props(
    client: &reqwest::Client,
    base_url: &str,
    model: Option<&str>,
    token: Option<&str>,
) -> Option<ProbedProps> {
    let url = props_endpoint(base_url, model).ok()?;
    let resp = apply_auth(client.get(url), token).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;
    parse_props_response(&body).ok()
}

pub async fn probe_openai_server(
    runtime: &Arc<RwLock<RuntimeProviderState>>,
    secrets: &Arc<dyn SecretStore>,
    provider_id: &str,
    base_url: &str,
) -> Result<ProviderProbeResult> {
    let canonical = canonical_provider_id(provider_id);
    let http = probe_http_client(runtime, secrets, &canonical, base_url)?;
    let _wireguard = &http._wireguard;
    let token = resolve_optional_bearer(runtime, secrets, &canonical);
    let models_url = models_endpoint(base_url)?;

    let response = match apply_auth(http.client.get(models_url), token.as_deref())
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(err) => {
            return Ok(ProviderProbeResult {
                provider_id: canonical,
                reachable: false,
                server_kind: ProbedServerKind::Unreachable,
                models: Vec::new(),
                error: Some(short_probe_error(&err)),
            });
        }
    };

    let status = response.status();
    if !status.is_success() {
        return Ok(ProviderProbeResult {
            provider_id: canonical,
            reachable: false,
            server_kind: ProbedServerKind::Unreachable,
            models: Vec::new(),
            error: Some(format!("/v1/models returned HTTP {}", status.as_u16())),
        });
    }

    let body = response
        .text()
        .await
        .context("failed to read /v1/models response body")?;
    let mut models = match parse_models_response(&body) {
        Ok(parsed) => parsed,
        Err(err) => {
            return Ok(ProviderProbeResult {
                provider_id: canonical,
                reachable: true,
                server_kind: ProbedServerKind::OpenAiCompatible,
                models: Vec::new(),
                error: Some(err.to_string()),
            });
        }
    };

    let global_props = fetch_props(&http.client, base_url, None, token.as_deref()).await;
    let server_kind = if global_props.is_some() {
        ProbedServerKind::LlamaCpp
    } else {
        ProbedServerKind::OpenAiCompatible
    };

    let is_router_mode = models
        .iter()
        .any(|model| model.load_state != ModelLoadState::Unknown);
    if is_router_mode {
        let mut set = tokio::task::JoinSet::new();
        for (idx, model) in models.iter().enumerate() {
            if model.load_state == ModelLoadState::Loaded {
                let client = http.client.clone();
                let base_url = base_url.to_string();
                let model_id = model.id.clone();
                let token = token.clone();
                set.spawn(async move {
                    let props =
                        fetch_props(&client, &base_url, Some(&model_id), token.as_deref()).await;
                    (idx, props)
                });
            }
        }
        while let Some(joined) = set.join_next().await {
            if let Ok((idx, Some(props))) = joined {
                merge_props(&mut models[idx], &props);
            }
        }
    } else if models.len() == 1
        && let Some(ref props) = global_props
    {
        merge_props(&mut models[0], props);
    }

    Ok(ProviderProbeResult {
        provider_id: canonical,
        reachable: true,
        server_kind,
        models,
        error: None,
    })
}

pub async fn probe_ollama_server(
    runtime: &Arc<RwLock<RuntimeProviderState>>,
    secrets: &Arc<dyn SecretStore>,
    provider_id: &str,
    base_url: &str,
) -> Result<ProviderProbeResult> {
    let canonical = canonical_provider_id(provider_id);
    let http = probe_http_client(runtime, secrets, &canonical, base_url)?;
    let _wireguard = &http._wireguard;
    let token = resolve_optional_bearer(runtime, secrets, &canonical);

    let mut first_error = None;
    if let Ok(models_url) = models_endpoint(base_url) {
        match apply_auth(http.client.get(models_url), token.as_deref())
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(body) = resp.text().await
                    && let Ok(models) = parse_models_response(&body)
                {
                    return Ok(ProviderProbeResult {
                        provider_id: canonical,
                        reachable: true,
                        server_kind: ProbedServerKind::Ollama,
                        models,
                        error: None,
                    });
                }
            }
            Ok(resp) => {
                first_error = Some(format!(
                    "/v1/models returned HTTP {}",
                    resp.status().as_u16()
                ));
            }
            Err(err) => {
                first_error = Some(short_probe_error(&err));
            }
        }
    }

    let tags_url = ollama_tags_endpoint(base_url)?;
    match apply_auth(http.client.get(tags_url), token.as_deref())
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body = resp
                .text()
                .await
                .context("failed to read /api/tags response body")?;
            match parse_models_response(&body) {
                Ok(models) => Ok(ProviderProbeResult {
                    provider_id: canonical,
                    reachable: true,
                    server_kind: ProbedServerKind::Ollama,
                    models,
                    error: None,
                }),
                Err(err) => Ok(ProviderProbeResult {
                    provider_id: canonical,
                    reachable: true,
                    server_kind: ProbedServerKind::Ollama,
                    models: Vec::new(),
                    error: Some(err.to_string()),
                }),
            }
        }
        Ok(resp) => Ok(ProviderProbeResult {
            provider_id: canonical,
            reachable: false,
            server_kind: ProbedServerKind::Unreachable,
            models: Vec::new(),
            error: Some(format!(
                "/api/tags returned HTTP {}",
                resp.status().as_u16()
            )),
        }),
        Err(err) => Ok(ProviderProbeResult {
            provider_id: canonical,
            reachable: false,
            server_kind: ProbedServerKind::Unreachable,
            models: Vec::new(),
            error: Some(first_error.unwrap_or_else(|| short_probe_error(&err))),
        }),
    }
}

pub async fn probe_model_props(
    runtime: &Arc<RwLock<RuntimeProviderState>>,
    secrets: &Arc<dyn SecretStore>,
    provider_id: &str,
    base_url: &str,
    model_id: &str,
) -> Result<Option<ProbedModelInfo>> {
    let canonical = canonical_provider_id(provider_id);
    let clean_model = model_id.trim();
    if clean_model.is_empty() {
        return Ok(None);
    }
    let http = probe_http_client(runtime, secrets, &canonical, base_url)?;
    let _wireguard = &http._wireguard;
    let token = resolve_optional_bearer(runtime, secrets, &canonical);
    let Some(props) =
        fetch_props(&http.client, base_url, Some(clean_model), token.as_deref()).await
    else {
        return Ok(None);
    };
    let mut info = ProbedModelInfo {
        id: clean_model.to_string(),
        load_state: ModelLoadState::Loaded,
        ..ProbedModelInfo::default()
    };
    merge_props(&mut info, &props);
    Ok(Some(info))
}
