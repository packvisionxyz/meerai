use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::profile::RuntimePaths;

pub const DEFAULT_LLAMA_CPP_HOST: &str = "127.0.0.1";
pub const DEFAULT_LLAMA_CPP_PORT: u16 = 9931;
pub const DEFAULT_LLAMA_CPP_BASE_URL: &str = "http://127.0.0.1:9931/v1/";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlamaServerRunState {
    #[default]
    Stopped,
    Starting,
    RunningManaged,
    RunningExternal,
    Failed,
}

impl LlamaServerRunState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::RunningManaged => "running_managed",
            Self::RunningExternal => "running_external",
            Self::Failed => "failed",
        }
    }

    pub fn is_running(self) -> bool {
        matches!(self, Self::RunningManaged | Self::RunningExternal)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlamaCacheSource {
    Override,
    LlamaCache,
    HfHubCache,
    HfHome,
    Default,
}

impl LlamaCacheSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Override => "override",
            Self::LlamaCache => "llama_cache",
            Self::HfHubCache => "hf_hub_cache",
            Self::HfHome => "hf_home",
            Self::Default => "default",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Override => "override",
            Self::LlamaCache => "LLAMA_CACHE",
            Self::HfHubCache => "HF_HUB_CACHE",
            Self::HfHome => "HF_HOME",
            Self::Default => "default",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlamaCacheCleanupResult {
    pub path: String,
    pub removed_entries: usize,
    pub freed_bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlamaServerStatus {
    pub state: LlamaServerRunState,
    pub base_url: String,
    pub config_path: Option<String>,
    pub config_exists: bool,
    pub binary_found: bool,
    pub pid: Option<u32>,
    pub last_error: Option<String>,
    pub recent_logs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_source: Option<LlamaCacheSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_dir_override: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LlamaCppModelPreset {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shard: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmproj: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hf_repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hf_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_on_startup: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ctx_size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_max_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temp: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LlamaCppPresetFile {
    pub defaults: BTreeMap<String, String>,
    pub models: Vec<LlamaCppModelPreset>,
}

impl LlamaCppPresetFile {
    pub fn effective_preset(&self, preset: &LlamaCppModelPreset) -> LlamaCppModelPreset {
        let mut defaults_preset = LlamaCppModelPreset::default();
        for (key, value) in &self.defaults {
            apply_preset_kv(&mut defaults_preset, key, value);
        }
        LlamaCppModelPreset {
            id: preset.id.clone(),
            model: preset.model.clone(),
            shard: preset.shard.clone(),
            mmproj: preset.mmproj.clone(),
            hf_repo: preset.hf_repo.clone(),
            hf_file: preset.hf_file.clone(),
            load_on_startup: preset.load_on_startup.or(defaults_preset.load_on_startup),
            ctx_size: preset.ctx_size.or(defaults_preset.ctx_size),
            image_max_tokens: preset.image_max_tokens.or(defaults_preset.image_max_tokens),
            temp: preset.temp.or(defaults_preset.temp),
            top_p: preset.top_p.or(defaults_preset.top_p),
            top_k: preset.top_k.or(defaults_preset.top_k),
        }
    }
}

pub fn models_ini_path_for_dir(config_dir: &std::path::Path) -> PathBuf {
    config_dir.join("llama-cpp").join("models.ini")
}

pub fn models_ini_path(paths: &RuntimePaths) -> Option<PathBuf> {
    paths.config_dir.as_deref().map(models_ini_path_for_dir)
}

pub fn resolve_llama_cache_dir() -> (Option<PathBuf>, LlamaCacheSource) {
    resolve_llama_cache_dir_with(|key| std::env::var(key).ok())
}

pub fn resolve_llama_cache_dir_with_override(
    override_dir: Option<&str>,
) -> (Option<PathBuf>, LlamaCacheSource) {
    if let Some(trimmed) = override_dir.map(str::trim).filter(|v| !v.is_empty()) {
        return (Some(PathBuf::from(trimmed)), LlamaCacheSource::Override);
    }
    resolve_llama_cache_dir()
}

pub fn validate_cache_dir_override(raw: Option<&str>) -> Result<Option<String>> {
    crate::hf::validate_dir_override(raw)
}

fn non_empty_env(env: &impl Fn(&str) -> Option<String>, key: &str) -> Option<String> {
    env(key)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn resolve_llama_cache_dir_with(
    env: impl Fn(&str) -> Option<String>,
) -> (Option<PathBuf>, LlamaCacheSource) {
    if let Some(v) = non_empty_env(&env, "LLAMA_CACHE") {
        return (Some(PathBuf::from(v)), LlamaCacheSource::LlamaCache);
    }
    if let Some(v) = non_empty_env(&env, "HF_HUB_CACHE") {
        return (Some(PathBuf::from(v)), LlamaCacheSource::HfHubCache);
    }
    if let Some(v) = non_empty_env(&env, "HF_HOME") {
        return (Some(PathBuf::from(v).join("hub")), LlamaCacheSource::HfHome);
    }
    if let Some(v) = non_empty_env(&env, "XDG_CACHE_HOME") {
        return (
            Some(PathBuf::from(v).join("huggingface").join("hub")),
            LlamaCacheSource::Default,
        );
    }
    #[cfg(windows)]
    let home = non_empty_env(&env, "HOME").or_else(|| non_empty_env(&env, "USERPROFILE"));
    #[cfg(not(windows))]
    let home = non_empty_env(&env, "HOME");
    let path = home.map(|h| {
        PathBuf::from(h)
            .join(".cache")
            .join("huggingface")
            .join("hub")
    });
    (path, LlamaCacheSource::Default)
}

fn validate_preset_id(id: &str) -> Result<()> {
    if id.is_empty() {
        bail!("Model id is required for models.ini");
    }
    if id == "*" || id.contains('[') || id.contains(']') || id.chars().any(char::is_control) {
        bail!("Model id contains invalid section header characters");
    }
    Ok(())
}

fn validate_preset_value(key: &str, value: &str) -> Result<()> {
    if value.chars().any(char::is_control) {
        bail!("{key} cannot contain control characters");
    }
    Ok(())
}

pub fn default_models_ini() -> String {
    "[*]\nngl = 99\nnp = 1\nfa = on\nctk = q8_0\nctv = q8_0\nfit-target = 3072\n".to_string()
}

pub fn is_loopback_host(host: &str) -> bool {
    let clean = host.trim_matches(|c| c == '[' || c == ']');
    matches!(clean, "127.0.0.1" | "localhost" | "::1")
}

pub fn loopback_bind_target(base_url: Option<&str>) -> Result<(String, u16)> {
    let raw = base_url
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_LLAMA_CPP_BASE_URL);
    let parsed = url::Url::parse(raw)
        .map_err(|err| anyhow::anyhow!("Invalid llama.cpp base URL '{raw}': {err}"))?;
    if parsed.scheme() != "http" {
        bail!("Managed llama-server requires an http:// loopback base URL");
    }
    let Some(host_str) = parsed.host_str() else {
        bail!("Managed llama-server base URL is missing a host");
    };
    if !is_loopback_host(host_str) {
        bail!("Managed llama-server only binds to loopback hosts (127.0.0.1, localhost, ::1)");
    }
    let port = parsed.port().unwrap_or(DEFAULT_LLAMA_CPP_PORT);
    let host = host_str.trim_matches(|c| c == '[' || c == ']').to_string();
    Ok((host, port))
}

fn parse_section_header(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix('[')?.strip_suffix(']')?.trim();
    (!inner.is_empty()).then_some(inner)
}

fn parse_kv(line: &str) -> Option<(&str, &str)> {
    let (key, val) = line.split_once('=')?;
    let key = key.trim();
    let val = val.trim();
    (!key.is_empty()).then_some((key, val))
}

fn parse_ini_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn apply_preset_kv(preset: &mut LlamaCppModelPreset, key: &str, value: &str) {
    match key.to_ascii_lowercase().as_str() {
        "model" | "m" => preset.model = (!value.is_empty()).then(|| value.to_string()),
        "shard" | "ple" => preset.shard = (!value.is_empty()).then(|| value.to_string()),
        "mmproj" | "mm" => preset.mmproj = (!value.is_empty()).then(|| value.to_string()),
        "hf-repo" | "hf" | "hfr" => preset.hf_repo = (!value.is_empty()).then(|| value.to_string()),
        "hf-file" | "hff" => preset.hf_file = (!value.is_empty()).then(|| value.to_string()),
        "load-on-startup" => preset.load_on_startup = parse_ini_bool(value),
        "ctx-size" | "c" => preset.ctx_size = value.parse::<u64>().ok().filter(|&v| v > 0),
        "image-max-tokens" => preset.image_max_tokens = value.parse::<u64>().ok(),
        "temp" | "temperature" => {
            preset.temp = value
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && (0.0..=2.0).contains(v));
        }
        "top-p" => {
            preset.top_p = value
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && (0.0..=1.0).contains(v));
        }
        "top-k" => preset.top_k = value.parse::<u32>().ok(),
        _ => {}
    }
}

pub fn parse_models_ini(raw: &str) -> LlamaCppPresetFile {
    let mut file = LlamaCppPresetFile::default();
    let mut current_section: Option<String> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if let Some(section) = parse_section_header(trimmed) {
            if section != "*" && !file.models.iter().any(|model| model.id == section) {
                file.models.push(LlamaCppModelPreset {
                    id: section.to_string(),
                    ..LlamaCppModelPreset::default()
                });
            }
            current_section = Some(section.to_string());
            continue;
        }
        let Some((key, value)) = parse_kv(trimmed) else {
            continue;
        };
        match current_section.as_deref() {
            Some("*") | None => {
                file.defaults.insert(key.to_string(), value.to_string());
            }
            Some(section) => {
                if let Some(model) = file.models.iter_mut().find(|model| model.id == section) {
                    apply_preset_kv(model, key, value);
                }
            }
        }
    }
    file
}

pub fn validate_models_ini(raw: &str) -> Result<LlamaCppPresetFile> {
    if raw.trim().is_empty() {
        bail!("models.ini cannot be empty");
    }
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if parse_section_header(trimmed).is_some() || parse_kv(trimmed).is_some() {
            continue;
        }
        bail!(
            "Invalid models.ini line {}: expected [section] or key = value",
            idx + 1
        );
    }
    Ok(parse_models_ini(raw))
}

fn preset_entries(preset: &LlamaCppModelPreset) -> Vec<(&'static str, String)> {
    let mut entries = Vec::new();
    if let Some(model) = preset
        .model
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        entries.push(("model", model.to_string()));
    }
    if let Some(shard) = preset
        .shard
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        entries.push(("shard", shard.to_string()));
    }
    if let Some(mmproj) = preset
        .mmproj
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        entries.push(("mmproj", mmproj.to_string()));
    }
    if let Some(hf_repo) = preset
        .hf_repo
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        entries.push(("hf-repo", hf_repo.to_string()));
    }
    if let Some(hf_file) = preset
        .hf_file
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        entries.push(("hf-file", hf_file.to_string()));
    }
    if let Some(load) = preset.load_on_startup {
        entries.push((
            "load-on-startup",
            if load { "true" } else { "false" }.to_string(),
        ));
    }
    if let Some(ctx) = preset.ctx_size {
        entries.push(("ctx-size", ctx.to_string()));
    }
    if let Some(img) = preset.image_max_tokens {
        entries.push(("image-max-tokens", img.to_string()));
    }
    if let Some(temp) = preset.temp {
        entries.push(("temp", format_float(temp)));
    }
    if let Some(top_p) = preset.top_p {
        entries.push(("top-p", format_float(top_p)));
    }
    if let Some(top_k) = preset.top_k {
        entries.push(("top-k", top_k.to_string()));
    }
    entries
}

fn format_float(value: f32) -> String {
    let rendered = format!("{value:.4}");
    let trimmed = rendered.trim_end_matches('0');
    if trimmed.ends_with('.') {
        format!("{trimmed}0")
    } else {
        trimmed.to_string()
    }
}

pub fn upsert_model_section(existing: &str, preset: &LlamaCppModelPreset) -> Result<String> {
    let id = preset.id.trim();
    validate_preset_id(id)?;
    for (key, value) in [
        ("model", preset.model.as_deref()),
        ("shard", preset.shard.as_deref()),
        ("mmproj", preset.mmproj.as_deref()),
        ("hf-repo", preset.hf_repo.as_deref()),
        ("hf-file", preset.hf_file.as_deref()),
    ] {
        if let Some(val) = value {
            validate_preset_value(key, val)?;
        }
    }
    if preset.ctx_size == Some(0) {
        bail!("ctx-size must be greater than 0");
    }
    if let Some(temp) = preset.temp
        && (!temp.is_finite() || !(0.0..=2.0).contains(&temp))
    {
        bail!("temp must be between 0.0 and 2.0");
    }
    if let Some(top_p) = preset.top_p
        && (!top_p.is_finite() || !(0.0..=1.0).contains(&top_p))
    {
        bail!("top-p must be between 0.0 and 1.0");
    }

    let base = if existing.trim().is_empty() {
        default_models_ini()
    } else {
        existing.to_string()
    };
    let updates = preset_entries(preset);
    let sets_local_model = preset
        .model
        .as_deref()
        .map(str::trim)
        .is_some_and(|v| !v.is_empty());
    let sets_hf_repo = preset
        .hf_repo
        .as_deref()
        .map(str::trim)
        .is_some_and(|v| !v.is_empty());
    let mut handled: BTreeMap<&'static str, bool> =
        updates.iter().map(|(k, _)| (*k, false)).collect();

    let mut out_lines: Vec<String> = Vec::new();
    let mut in_target = false;
    let mut found_target = false;

    for line in base.lines() {
        let trimmed = line.trim();
        if let Some(section) = parse_section_header(trimmed) {
            if in_target {
                for (k, v) in &updates {
                    if !handled.get(k).copied().unwrap_or(false) {
                        out_lines.push(format!("{k} = {v}"));
                        handled.insert(k, true);
                    }
                }
            }
            in_target = section == id;
            if in_target {
                found_target = true;
            }
            out_lines.push(line.to_string());
            continue;
        }
        if in_target
            && !trimmed.starts_with('#')
            && !trimmed.starts_with(';')
            && let Some((key, _)) = parse_kv(trimmed)
        {
            let lower = key.to_ascii_lowercase();
            let canonical_key = match lower.as_str() {
                "m" => "model",
                "ple" => "shard",
                "mm" => "mmproj",
                "hf" | "hfr" => "hf-repo",
                "hff" => "hf-file",
                "c" => "ctx-size",
                other => other,
            };
            if sets_local_model && !sets_hf_repo && matches!(canonical_key, "hf-repo" | "hf-file") {
                continue;
            }
            if sets_hf_repo && !sets_local_model && canonical_key == "model" {
                continue;
            }
            if let Some((target_key, val)) = updates.iter().find(|(k, _)| *k == canonical_key) {
                out_lines.push(format!("{target_key} = {val}"));
                handled.insert(*target_key, true);
                continue;
            }
        }
        out_lines.push(line.to_string());
    }

    if in_target {
        for (k, v) in &updates {
            if !handled.get(k).copied().unwrap_or(false) {
                out_lines.push(format!("{k} = {v}"));
            }
        }
    }

    if !found_target {
        if !out_lines.is_empty() && !out_lines.last().is_some_and(|line| line.trim().is_empty()) {
            out_lines.push(String::new());
        }
        out_lines.push(format!("[{id}]"));
        for (k, v) in &updates {
            out_lines.push(format!("{k} = {v}"));
        }
    }

    let mut result = out_lines.join("\n");
    result.push('\n');
    Ok(result)
}

pub fn remove_model_section(existing: &str, section_id: &str) -> Result<String> {
    let target = section_id.trim();
    validate_preset_id(target)?;

    let mut kept: Vec<&str> = Vec::new();
    let mut skipping = false;
    for raw in existing.lines() {
        let trimmed = raw.trim();
        if let Some(section) = parse_section_header(trimmed) {
            skipping = section == target;
            if skipping {
                continue;
            }
        }
        if !skipping {
            kept.push(raw);
        }
    }

    let mut cleaned: Vec<&str> = Vec::new();
    for line in kept {
        if line.trim().is_empty()
            && (cleaned.is_empty() || cleaned.last().is_some_and(|prev| prev.trim().is_empty()))
        {
            continue;
        }
        cleaned.push(line);
    }
    while cleaned.last().is_some_and(|line| line.trim().is_empty()) {
        cleaned.pop();
    }
    if cleaned.is_empty() {
        return Ok(default_models_ini());
    }
    let mut out = cleaned.join("\n");
    out.push('\n');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defaults_and_model_presets_and_applies_effective_defaults() {
        let raw = r#"
# user config
[*]
ngl = 99
np = 1
fa = on
ctk = q8_0
ctv = q8_0
fit-target = 3072
ctx-size = 32768
temp = 0.6

[org/model-a:IQ3_S]
ctx-size = 131072
image-max-tokens = 4096
temp = 1.0
top-p = 0.95
top-k = 64

[second-model]
c = 65536

[third-model]
model = /models/third.gguf
"#;
        let parsed = parse_models_ini(raw);
        assert_eq!(parsed.defaults.get("ngl").map(String::as_str), Some("99"));
        assert_eq!(
            parsed.defaults.get("fit-target").map(String::as_str),
            Some("3072")
        );
        assert_eq!(parsed.models.len(), 3);
        assert_eq!(parsed.models[0].ctx_size, Some(131_072));
        assert_eq!(parsed.models[0].image_max_tokens, Some(4096));
        assert_eq!(parsed.models[0].temp, Some(1.0));
        assert_eq!(parsed.models[0].top_p, Some(0.95));
        assert_eq!(parsed.models[0].top_k, Some(64));
        assert_eq!(parsed.models[1].ctx_size, Some(65_536));

        let eff_third = parsed.effective_preset(&parsed.models[2]);
        assert_eq!(eff_third.ctx_size, Some(32_768));
        assert_eq!(eff_third.temp, Some(0.6));
        assert_eq!(eff_third.model.as_deref(), Some("/models/third.gguf"));

        let eff_first = parsed.effective_preset(&parsed.models[0]);
        assert_eq!(eff_first.ctx_size, Some(131_072));
        assert_eq!(eff_first.temp, Some(1.0));
    }

    #[test]
    fn upsert_adds_and_updates_sections_while_preserving_comments() {
        let initial = "# header\n[*]\nngl = 99\n\n[other]\nctx-size = 8192\n";
        let added = upsert_model_section(
            initial,
            &LlamaCppModelPreset {
                id: "org/model:Q4_K_M".to_string(),
                ctx_size: Some(32_768),
                temp: Some(0.7),
                ..LlamaCppModelPreset::default()
            },
        )
        .unwrap();
        assert!(added.contains("# header"));
        assert!(added.contains("[other]\nctx-size = 8192"));
        assert!(added.contains("[org/model:Q4_K_M]\nctx-size = 32768\ntemp = 0.7"));

        let updated = upsert_model_section(
            &added,
            &LlamaCppModelPreset {
                id: "org/model:Q4_K_M".to_string(),
                ctx_size: Some(131_072),
                top_k: Some(64),
                ..LlamaCppModelPreset::default()
            },
        )
        .unwrap();
        assert!(updated.contains("ctx-size = 131072"));
        assert!(updated.contains("temp = 0.7"));
        assert!(updated.contains("top-k = 64"));
        assert!(!updated.contains("ctx-size = 32768"));
    }

    #[test]
    fn remove_model_section_preserves_other_models_and_comments() {
        let ini = "# top comment\n[*]\nngl = 99\n\n[model-a:Q4_K_M]\nctx-size = 32768\n\n[model-b:IQ3_S]\nctx-size = 65536\n";
        let removed = remove_model_section(ini, "model-a:Q4_K_M").unwrap();
        assert!(removed.contains("# top comment"));
        assert!(removed.contains("[*]\nngl = 99"));
        assert!(!removed.contains("[model-a:Q4_K_M]"));
        assert!(removed.contains("[model-b:IQ3_S]\nctx-size = 65536"));
        assert!(remove_model_section(ini, "*").is_err());
        assert!(remove_model_section(ini, "").is_err());
        assert_eq!(
            remove_model_section("[only]\nctx-size = 4096\n", "only").unwrap(),
            default_models_ini()
        );
    }

    #[test]
    fn validates_models_ini_and_rejects_bad_lines() {
        assert!(validate_models_ini(&default_models_ini()).is_ok());
        assert!(validate_models_ini("").is_err());
        assert!(validate_models_ini("[*]\nnot a pair").is_err());
    }

    #[test]
    fn loopback_bind_target_allows_loopback_and_rejects_remote_or_wildcard() {
        assert_eq!(
            loopback_bind_target(None).unwrap(),
            ("127.0.0.1".to_string(), 9931)
        );
        assert_eq!(
            loopback_bind_target(Some("http://localhost:8080/v1/")).unwrap(),
            ("localhost".to_string(), 8080)
        );
        assert_eq!(
            loopback_bind_target(Some("http://[::1]:9000/v1")).unwrap(),
            ("::1".to_string(), 9000)
        );
        assert!(loopback_bind_target(Some("http://0.0.0.0:9931/v1/")).is_err());
        assert!(loopback_bind_target(Some("http://192.168.1.5:9931/v1/")).is_err());
        assert!(loopback_bind_target(Some("https://127.0.0.1:9931/v1/")).is_err());
    }

    #[test]
    fn resolve_llama_cache_dir_follows_precedence() {
        let make_env = |pairs: &[(&str, &str)]| {
            let map: BTreeMap<String, String> = pairs
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect();
            move |key: &str| map.get(key).cloned()
        };

        assert_eq!(
            resolve_llama_cache_dir_with(make_env(&[
                ("LLAMA_CACHE", "/custom/llama"),
                ("HF_HUB_CACHE", "/custom/hf-hub"),
                ("HF_HOME", "/custom/hf"),
                ("XDG_CACHE_HOME", "/custom/xdg"),
                ("HOME", "/home/user"),
            ])),
            (
                Some(PathBuf::from("/custom/llama")),
                LlamaCacheSource::LlamaCache
            )
        );
        assert_eq!(
            resolve_llama_cache_dir_with(make_env(&[
                ("LLAMA_CACHE", "  "),
                ("HF_HUB_CACHE", "/custom/hf-hub"),
                ("HF_HOME", "/custom/hf"),
            ])),
            (
                Some(PathBuf::from("/custom/hf-hub")),
                LlamaCacheSource::HfHubCache
            )
        );
        assert_eq!(
            resolve_llama_cache_dir_with(make_env(&[
                ("HF_HOME", "/custom/hf"),
                ("XDG_CACHE_HOME", "/custom/xdg"),
            ])),
            (
                Some(PathBuf::from("/custom/hf/hub")),
                LlamaCacheSource::HfHome
            )
        );
        assert_eq!(
            resolve_llama_cache_dir_with(make_env(&[
                ("XDG_CACHE_HOME", "/custom/xdg"),
                ("HOME", "/home/user"),
            ])),
            (
                Some(PathBuf::from("/custom/xdg/huggingface/hub")),
                LlamaCacheSource::Default
            )
        );
        assert_eq!(
            resolve_llama_cache_dir_with(make_env(&[("HOME", "/home/user")])),
            (
                Some(PathBuf::from("/home/user/.cache/huggingface/hub")),
                LlamaCacheSource::Default
            )
        );
        assert_eq!(
            resolve_llama_cache_dir_with(make_env(&[])),
            (None, LlamaCacheSource::Default)
        );
    }

    #[test]
    fn resolve_llama_cache_dir_prefers_override() {
        assert_eq!(
            resolve_llama_cache_dir_with_override(Some(" /custom/override ")),
            (
                Some(PathBuf::from("/custom/override")),
                LlamaCacheSource::Override
            )
        );
        assert_eq!(
            resolve_llama_cache_dir_with_override(Some("   ")).0,
            resolve_llama_cache_dir().0
        );
    }

    #[test]
    fn parses_and_upserts_model_source_keys_and_aliases() {
        let raw = r#"
[sample]
m = /models/sample.gguf
ple = /models/ngram.gguf
mm = /models/mmproj.gguf
hfr = org/sample-gguf
hff = sample.gguf
load-on-startup = true
c = 65536
"#;
        let parsed = parse_models_ini(raw);
        assert_eq!(parsed.models.len(), 1);
        let m = &parsed.models[0];
        assert_eq!(m.model.as_deref(), Some("/models/sample.gguf"));
        assert_eq!(m.shard.as_deref(), Some("/models/ngram.gguf"));
        assert_eq!(m.mmproj.as_deref(), Some("/models/mmproj.gguf"));
        assert_eq!(m.hf_repo.as_deref(), Some("org/sample-gguf"));
        assert_eq!(m.hf_file.as_deref(), Some("sample.gguf"));
        assert_eq!(m.load_on_startup, Some(true));
        assert_eq!(m.ctx_size, Some(65_536));

        let updated = upsert_model_section(
            raw,
            &LlamaCppModelPreset {
                id: "sample".to_string(),
                model: Some("/new/sample.gguf".to_string()),
                shard: Some("/new/ngram.gguf".to_string()),
                mmproj: Some("/new/mmproj.gguf".to_string()),
                load_on_startup: Some(false),
                ..LlamaCppModelPreset::default()
            },
        )
        .unwrap();
        assert!(updated.contains("model = /new/sample.gguf"));
        assert!(updated.contains("shard = /new/ngram.gguf"));
        assert!(updated.contains("mmproj = /new/mmproj.gguf"));
        assert!(updated.contains("load-on-startup = false"));
        assert!(!updated.contains("m = /models/sample.gguf"));
        assert!(!updated.contains("ple = /models/ngram.gguf"));
        assert!(!updated.contains("mm = /models/mmproj.gguf"));
        assert!(!updated.contains("hfr ="));
        assert!(!updated.contains("hff ="));
    }

    #[test]
    fn upsert_replaces_conflicting_source_keys() {
        let existing = r#"[*]
ngl = 99

[org/model:Q3_K]
hf-repo = org/model:Q3_K
hf-file = model.gguf
load-on-startup = true
ctx-size = 262144
temp = 1.0
"#;
        let local_updated = upsert_model_section(
            existing,
            &LlamaCppModelPreset {
                id: "org/model:Q3_K".to_string(),
                model: Some("/tmp/hf-cache/model.gguf".to_string()),
                shard: Some("/tmp/hf-cache/ngram.gguf".to_string()),
                mmproj: Some("/tmp/hf-cache/mmproj.gguf".to_string()),
                ..LlamaCppModelPreset::default()
            },
        )
        .unwrap();
        assert!(!local_updated.contains("hf-repo ="));
        assert!(!local_updated.contains("hf-file ="));
        assert!(local_updated.contains("model = /tmp/hf-cache/model.gguf"));
        assert!(local_updated.contains("shard = /tmp/hf-cache/ngram.gguf"));
        assert!(local_updated.contains("mmproj = /tmp/hf-cache/mmproj.gguf"));
        assert!(local_updated.contains("load-on-startup = true"));
        assert!(local_updated.contains("ctx-size = 262144"));
        assert!(local_updated.contains("temp = 1.0"));

        let hf_updated = upsert_model_section(
            &local_updated,
            &LlamaCppModelPreset {
                id: "org/model:Q3_K".to_string(),
                hf_repo: Some("org/model:Q3_K".to_string()),
                ..LlamaCppModelPreset::default()
            },
        )
        .unwrap();
        assert!(!hf_updated.contains("model ="));
        assert!(hf_updated.contains("hf-repo = org/model:Q3_K"));
    }
}
