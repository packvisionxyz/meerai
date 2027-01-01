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
    pub model_draft: Option<String>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n_gpu_layers: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flash_attn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_type_k: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_type_v: Option<String>,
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
            model_draft: preset.model_draft.clone(),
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
            n_gpu_layers: preset.n_gpu_layers.clone().or(defaults_preset.n_gpu_layers),
            flash_attn: preset.flash_attn.clone().or(defaults_preset.flash_attn),
            cache_type_k: preset.cache_type_k.clone().or(defaults_preset.cache_type_k),
            cache_type_v: preset.cache_type_v.clone().or(defaults_preset.cache_type_v),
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
        "model-draft" | "md" | "spec-draft-model" => {
            preset.model_draft = (!value.is_empty()).then(|| value.to_string());
        }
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
        "n-gpu-layers" | "ngl" => {
            preset.n_gpu_layers = (!value.is_empty()).then(|| value.to_string());
        }
        "flash-attn" | "fa" => {
            preset.flash_attn = (!value.is_empty()).then(|| value.to_string());
        }
        "cache-type-k" | "ctk" => {
            preset.cache_type_k = (!value.is_empty()).then(|| value.to_string());
        }
        "cache-type-v" | "ctv" => {
            preset.cache_type_v = (!value.is_empty()).then(|| value.to_string());
        }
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
    if let Some(model_draft) = preset
        .model_draft
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        entries.push(("model-draft", model_draft.to_string()));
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
    if let Some(ngl) = preset
        .n_gpu_layers
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        entries.push(("n-gpu-layers", ngl.to_string()));
    }
    if let Some(fa) = preset
        .flash_attn
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        entries.push(("flash-attn", fa.to_string()));
    }
    if let Some(ctk) = preset
        .cache_type_k
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        entries.push(("cache-type-k", ctk.to_string()));
    }
    if let Some(ctv) = preset
        .cache_type_v
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        entries.push(("cache-type-v", ctv.to_string()));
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

fn strip_load_on_startup_except(text: &str, keep_section: Option<&str>) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut current: Option<&str> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(section) = parse_section_header(trimmed) {
            current = Some(section);
            out.push(line);
            continue;
        }
        let is_comment = trimmed.starts_with('#') || trimmed.starts_with(';');
        if !is_comment
            && current != Some("*")
            && current != keep_section
            && let Some((key, value)) = parse_kv(trimmed)
            && key.eq_ignore_ascii_case("load-on-startup")
            && parse_ini_bool(value) == Some(true)
        {
            continue;
        }
        out.push(line);
    }
    let mut result = out.join("\n");
    result.push('\n');
    result
}

pub fn set_load_on_startup_model(existing: &str, model_id: &str) -> Result<String> {
    let id = model_id.trim();
    validate_preset_id(id)?;
    let parsed = parse_models_ini(existing);
    if !parsed.models.iter().any(|model| model.id == id) {
        return Ok(existing.to_string());
    }
    let stripped = strip_load_on_startup_except(existing, Some(id));
    upsert_model_section(
        &stripped,
        &LlamaCppModelPreset {
            id: id.to_string(),
            load_on_startup: Some(true),
            ..LlamaCppModelPreset::default()
        },
    )
}

pub fn mark_model_load_on_startup(config_dir: &std::path::Path, model_id: &str) -> Result<()> {
    let path = models_ini_path_for_dir(config_dir);
    if !path.is_file() {
        return Ok(());
    }
    let existing = std::fs::read_to_string(&path)
        .map_err(|err| anyhow::anyhow!("failed to read {}: {err}", path.display()))?;
    let updated = set_load_on_startup_model(&existing, model_id)?;
    if updated == existing {
        return Ok(());
    }
    write_models_ini_private(&path, &updated)
}

pub fn write_models_ini_private(path: &std::path::Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| anyhow::anyhow!("failed to create {}: {err}", parent.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    std::fs::write(path, content)
        .map_err(|err| anyhow::anyhow!("failed to write {}: {err}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn upsert_model_section(existing: &str, preset: &LlamaCppModelPreset) -> Result<String> {
    let id = preset.id.trim();
    validate_preset_id(id)?;
    for (key, value) in [
        ("model", preset.model.as_deref()),
        ("model-draft", preset.model_draft.as_deref()),
        ("shard", preset.shard.as_deref()),
        ("mmproj", preset.mmproj.as_deref()),
        ("hf-repo", preset.hf_repo.as_deref()),
        ("hf-file", preset.hf_file.as_deref()),
        ("n-gpu-layers", preset.n_gpu_layers.as_deref()),
        ("flash-attn", preset.flash_attn.as_deref()),
        ("cache-type-k", preset.cache_type_k.as_deref()),
        ("cache-type-v", preset.cache_type_v.as_deref()),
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
    let base = if preset.load_on_startup == Some(true) {
        strip_load_on_startup_except(&base, Some(id))
    } else {
        base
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
                "md" | "spec-draft-model" => "model-draft",
                "ple" => "shard",
                "mm" => "mmproj",
                "hf" | "hfr" => "hf-repo",
                "hff" => "hf-file",
                "c" => "ctx-size",
                "ngl" => "n-gpu-layers",
                "fa" => "flash-attn",
                "ctk" => "cache-type-k",
                "ctv" => "cache-type-v",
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
    fn selecting_a_model_marks_only_that_section_load_on_startup() {
        let existing = "[*]\nngl = 99\nload-on-startup = true\n\n[a]\nmodel = /models/a.gguf\nload-on-startup = true\n\n[b]\nmodel = /models/b.gguf\nload-on-startup = false\n\n[c]\nmodel = /models/c.gguf\nload-on-startup = false\n";
        let updated = set_load_on_startup_model(existing, "b").unwrap();
        let parsed = parse_models_ini(&updated);
        let a = parsed.models.iter().find(|m| m.id == "a").unwrap();
        let b = parsed.models.iter().find(|m| m.id == "b").unwrap();
        let c = parsed.models.iter().find(|m| m.id == "c").unwrap();
        assert_eq!(a.load_on_startup, None);
        assert_eq!(b.load_on_startup, Some(true));
        assert_eq!(c.load_on_startup, Some(false));
        assert_eq!(
            parsed.defaults.get("load-on-startup").map(String::as_str),
            Some("true")
        );
        assert_eq!(parsed.defaults.get("ngl").map(String::as_str), Some("99"));
        assert_eq!(updated.matches("load-on-startup = true").count(), 2);
    }

    #[test]
    fn unknown_model_leaves_content_unchanged() {
        let existing = "[a]\nmodel = /models/a.gguf\n";
        assert_eq!(
            set_load_on_startup_model(existing, "missing").unwrap(),
            existing
        );
    }
}
