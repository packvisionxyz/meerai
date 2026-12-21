use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub const HF_METADATA_FILE_NAME: &str = ".meerai-hf.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HfDownloadState {
    #[default]
    Idle,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl HfDownloadState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn is_running(self) -> bool {
        matches!(self, Self::Running)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HfDownloadDirSource {
    RequestOverride,
    ConfigOverride,
    HfHome,
    HfHubCache,
    LlamaCache,
    Default,
}

impl HfDownloadDirSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RequestOverride => "request_override",
            Self::ConfigOverride => "config_override",
            Self::HfHome => "hf_home",
            Self::HfHubCache => "hf_hub_cache",
            Self::LlamaCache => "llama_cache",
            Self::Default => "default",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::RequestOverride => "custom",
            Self::ConfigOverride => "settings",
            Self::HfHome => "HF_HOME",
            Self::HfHubCache => "HF_HUB_CACHE",
            Self::LlamaCache => "LLAMA_CACHE",
            Self::Default => "default",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HfModelSource {
    #[default]
    LocalDir,
    HubCache,
}

impl HfModelSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LocalDir => "local_dir",
            Self::HubCache => "hub_cache",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfLocalModel {
    pub id: String,
    pub repo_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quant: Option<String>,
    pub ollama_ref: String,
    #[serde(default)]
    pub source: HfModelSource,
    pub local_dir: String,
    pub model_path: String,
    #[serde(default)]
    pub shards: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmproj_path: Option<String>,
    #[serde(default)]
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfLibrarySnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_root_source: Option<HfDownloadDirSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_dir_override: Option<String>,
    #[serde(default)]
    pub models: Vec<HfLocalModel>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfRepoMetadata {
    pub repo_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfDownloadRequest {
    pub repo_id: String,
    #[serde(default)]
    pub include: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_dir: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfDownloadDetectedFiles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default)]
    pub shards: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmproj: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfDownloadProgress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transferred: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eta: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_line: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfDownloadStatus {
    pub state: HfDownloadState,
    pub binary_found: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_id: Option<String>,
    #[serde(default)]
    pub include: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_root_source: Option<HfDownloadDirSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default)]
    pub recent_logs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected: Option<HfDownloadDetectedFiles>,
    #[serde(default)]
    pub registered_preset: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<HfDownloadProgress>,
    #[serde(default)]
    pub discovered_models: Vec<HfLocalModel>,
}

pub fn validate_dir_override(raw: Option<&str>) -> Result<Option<String>> {
    validate_dir_override_with(raw, |key| std::env::var(key).ok())
}

pub(crate) fn validate_dir_override_with(
    raw: Option<&str>,
    env: impl Fn(&str) -> Option<String>,
) -> Result<Option<String>> {
    let Some(trimmed) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if trimmed.chars().any(char::is_control) {
        bail!("Directory path cannot contain control characters");
    }
    let expanded = if trimmed == "~" {
        let Some(home) = home_dir_with(&env) else {
            bail!("Cannot expand '~' because HOME is not set");
        };
        home
    } else if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        let Some(home) = home_dir_with(&env) else {
            bail!("Cannot expand '~/' because HOME is not set");
        };
        PathBuf::from(home).join(rest).display().to_string()
    } else {
        trimmed.to_string()
    };
    if !Path::new(&expanded).is_absolute() {
        bail!("Directory override must be an absolute path (or start with '~/')");
    }
    Ok(Some(expanded))
}

fn home_dir_with(env: &impl Fn(&str) -> Option<String>) -> Option<String> {
    #[cfg(windows)]
    let home = non_empty_env(env, "HOME").or_else(|| non_empty_env(env, "USERPROFILE"));
    #[cfg(not(windows))]
    let home = non_empty_env(env, "HOME");
    home
}

fn non_empty_env(env: &impl Fn(&str) -> Option<String>, key: &str) -> Option<String> {
    env(key)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub fn resolve_hf_download_root(
    request_dir_override: Option<&str>,
    config_dir_override: Option<&str>,
) -> (Option<PathBuf>, HfDownloadDirSource) {
    resolve_hf_download_root_with(request_dir_override, config_dir_override, |key| {
        std::env::var(key).ok()
    })
}

fn resolve_hf_download_root_with(
    request_dir_override: Option<&str>,
    config_dir_override: Option<&str>,
    env: impl Fn(&str) -> Option<String>,
) -> (Option<PathBuf>, HfDownloadDirSource) {
    if let Some(trimmed) = request_dir_override
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        return (
            Some(PathBuf::from(trimmed)),
            HfDownloadDirSource::RequestOverride,
        );
    }
    if let Some(trimmed) = config_dir_override.map(str::trim).filter(|v| !v.is_empty()) {
        return (
            Some(PathBuf::from(trimmed)),
            HfDownloadDirSource::ConfigOverride,
        );
    }
    if let Some(v) = non_empty_env(&env, "HF_HOME") {
        return (Some(PathBuf::from(v)), HfDownloadDirSource::HfHome);
    }
    if let Some(v) = non_empty_env(&env, "HF_HUB_CACHE") {
        return (Some(PathBuf::from(v)), HfDownloadDirSource::HfHubCache);
    }
    if let Some(v) = non_empty_env(&env, "LLAMA_CACHE") {
        return (Some(PathBuf::from(v)), HfDownloadDirSource::LlamaCache);
    }
    if let Some(v) = non_empty_env(&env, "XDG_CACHE_HOME") {
        return (
            Some(PathBuf::from(v).join("huggingface").join("hub")),
            HfDownloadDirSource::Default,
        );
    }
    let path = home_dir_with(&env).map(|h| {
        PathBuf::from(h)
            .join(".cache")
            .join("huggingface")
            .join("hub")
    });
    (path, HfDownloadDirSource::Default)
}

pub fn hf_local_model_dir(root: &Path, normalized_repo_id: &str) -> PathBuf {
    root.join("local-models")
        .join(normalized_repo_id.replace('/', "--"))
}

pub fn hf_metadata_file_name() -> &'static str {
    HF_METADATA_FILE_NAME
}

pub fn ollama_hf_ref(repo_id: &str, quant: Option<&str>) -> String {
    match quant.map(str::trim).filter(|q| !q.is_empty()) {
        Some(q) => format!("hf.co/{repo_id}:{q}"),
        None => format!("hf.co/{repo_id}"),
    }
}

pub fn normalize_hf_repo_id(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Hugging Face repo ID is required");
    }
    if trimmed.chars().any(char::is_control) {
        bail!("Hugging Face repo ID cannot contain control characters");
    }
    let stripped = if let Some(rest) = trimmed.strip_prefix("https://huggingface.co/") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("http://huggingface.co/") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("huggingface.co/") {
        rest
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        bail!("Only huggingface.co URLs or owner/repo IDs are supported");
    } else {
        trimmed
    };
    let no_frag = stripped.split('#').next().unwrap_or(stripped);
    let no_query = no_frag.split('?').next().unwrap_or(no_frag);
    let parts: Vec<&str> = no_query.trim_matches('/').split('/').collect();
    if parts.len() < 2 {
        bail!("Expected Hugging Face repo ID in owner/repo format");
    }
    let is_url = stripped.len() != trimmed.len();
    if !is_url && parts.len() != 2 {
        bail!("Expected Hugging Face repo ID in owner/repo format");
    }
    let owner = parts[0];
    let repo = parts[1];
    for segment in [owner, repo] {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.starts_with('-')
            || !segment
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            bail!("Invalid Hugging Face repo segment '{segment}'");
        }
    }
    Ok(format!("{owner}/{repo}"))
}

pub fn validate_hf_download_request(req: &HfDownloadRequest) -> Result<HfDownloadRequest> {
    let repo_id = normalize_hf_repo_id(&req.repo_id)?;
    let mut include = Vec::new();
    for raw in &req.include {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('-') {
            bail!("Include pattern cannot start with '-': '{trimmed}'");
        }
        if trimmed.contains("..") {
            bail!("Include pattern cannot contain '..': '{trimmed}'");
        }
        if trimmed.chars().any(char::is_control) {
            bail!("Include pattern cannot contain control characters");
        }
        include.push(trimmed.to_string());
    }
    if include.len() > 32 {
        bail!("Too many include patterns (maximum 32)");
    }
    let revision = match req
        .revision
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        Some(rev) => {
            if rev.starts_with('-')
                || rev.contains("..")
                || rev.chars().any(|c| c.is_control() || c.is_whitespace())
            {
                bail!("Invalid Hugging Face revision '{rev}'");
            }
            Some(rev.to_string())
        }
        None => None,
    };
    let target_dir = validate_dir_override(req.target_dir.as_deref())?;
    Ok(HfDownloadRequest {
        repo_id,
        include,
        revision,
        target_dir,
    })
}

const KNOWN_QUANT_TAGS: &[&str] = &[
    "IQ3_XXS",
    "IQ2_XXS",
    "MXFP4_MOE",
    "Q2_K_XL",
    "Q3_K_XL",
    "Q4_K_XL",
    "Q5_K_XL",
    "Q6_K_XL",
    "Q8_K_XL",
    "IQ4_KSS",
    "IQ1_BN",
    "IQ2_XS",
    "IQ3_XS",
    "IQ4_XS",
    "IQ4_NL",
    "IQ4_KS",
    "Q2_K_L",
    "Q2_K_S",
    "Q3_K_L",
    "Q3_K_M",
    "Q3_K_S",
    "Q4_K_L",
    "Q4_K_M",
    "Q4_K_S",
    "Q5_K_L",
    "Q5_K_M",
    "Q5_K_S",
    "Q6_K_L",
    "IQ1_S",
    "IQ1_M",
    "IQ2_S",
    "IQ2_M",
    "IQ2_K",
    "IQ3_S",
    "IQ3_M",
    "IQ3_K",
    "IQ4_K",
    "MXFP4",
    "TQ1_0",
    "TQ2_0",
    "Q2_K",
    "Q3_K",
    "Q4_K",
    "Q5_K",
    "Q6_K",
    "Q4_0",
    "Q4_1",
    "Q5_0",
    "Q5_1",
    "Q8_0",
    "BF16",
    "F16",
    "F32",
];

fn split_base_stem(lower_name: &str) -> Option<&str> {
    let stem = lower_name.strip_suffix(".gguf")?;
    let bytes = stem.as_bytes();
    if bytes.len() < 15 {
        return None;
    }
    let tail = &bytes[bytes.len() - 15..];
    if tail[0] != b'-' || &tail[6..10] != b"-of-" {
        return None;
    }
    let idx_bytes = &tail[1..6];
    let total_bytes = &tail[10..15];
    if !idx_bytes.iter().all(u8::is_ascii_digit) || !total_bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(&stem[..bytes.len() - 15])
}

fn is_split_continuation(lower_name: &str) -> bool {
    let Some(stem) = lower_name.strip_suffix(".gguf") else {
        return false;
    };
    let bytes = stem.as_bytes();
    if bytes.len() < 15 {
        return false;
    }
    let tail = &bytes[bytes.len() - 15..];
    if tail[0] != b'-' || &tail[6..10] != b"-of-" {
        return false;
    }
    let idx_bytes = &tail[1..6];
    let total_bytes = &tail[10..15];
    if !idx_bytes.iter().all(u8::is_ascii_digit) || !total_bytes.iter().all(u8::is_ascii_digit) {
        return false;
    }
    let Ok(idx_str) = std::str::from_utf8(idx_bytes) else {
        return false;
    };
    let Ok(idx) = idx_str.parse::<u32>() else {
        return false;
    };
    idx > 1
}

fn is_shard_gguf(rel_slash_lower: &str, lower_name: &str) -> bool {
    rel_slash_lower.starts_with("ngram/")
        || rel_slash_lower.contains("/ngram/")
        || lower_name.contains("ngram")
        || lower_name.contains("-ple-")
        || lower_name.contains("_ple_")
        || lower_name.contains("-mtp-")
        || lower_name.contains("_mtp_")
}

fn glob_match_ci(pattern: &str, text: &str) -> bool {
    let p: Vec<u8> = pattern.to_ascii_lowercase().bytes().collect();
    let t: Vec<u8> = text.to_ascii_lowercase().bytes().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

fn matches_any_include(include: &[String], rel_slash: &str, name: &str) -> bool {
    include
        .iter()
        .any(|pat| glob_match_ci(pat, rel_slash) || glob_match_ci(pat, name))
}

pub fn infer_quant_tag(file_path: &str) -> Option<&'static str> {
    let file_name = Path::new(file_path).file_name().and_then(|n| n.to_str())?;
    let stem = file_name
        .strip_suffix(".gguf")
        .or_else(|| file_name.strip_suffix(".GGUF"))
        .unwrap_or(file_name);
    let upper = stem.to_ascii_uppercase();
    let bytes = upper.as_bytes();
    for tag in KNOWN_QUANT_TAGS {
        let tb = tag.as_bytes();
        let mut offset = 0usize;
        while let Some(pos) = upper[offset..].find(tag) {
            let start = offset + pos;
            let end = start + tb.len();
            let before_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
            let after_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
            if before_ok && after_ok {
                return Some(*tag);
            }
            offset = start + 1;
        }
    }
    None
}

fn file_size_bytes(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn collect_gguf_files(root: &Path, dir: &Path, out: &mut Vec<(String, String, PathBuf, u64)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name_os = entry.file_name();
        let name = name_os.to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_dir() {
            collect_gguf_files(root, &path, out);
            continue;
        }
        let is_file_like = meta.file_type().is_file()
            || (meta.file_type().is_symlink()
                && std::fs::metadata(&path).is_ok_and(|m| m.is_file()));
        if !is_file_like || !name.to_ascii_lowercase().ends_with(".gguf") {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .ok()
            .map(|p| {
                p.components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_else(|| name.clone());
        let size = file_size_bytes(&path);
        out.push((rel, name, path, size));
    }
}

fn filter_bucket(
    mut items: Vec<(String, String, PathBuf, u64)>,
    include: &[String],
) -> Vec<(String, String, PathBuf, u64)> {
    items.sort_by(|a, b| a.0.cmp(&b.0));
    if include.is_empty() {
        return items;
    }
    let filtered: Vec<_> = items
        .iter()
        .filter(|(rel, name, _, _)| matches_any_include(include, rel, name))
        .cloned()
        .collect();
    if filtered.is_empty() { items } else { filtered }
}

pub fn detect_downloaded_gguf_files(
    local_dir: &Path,
    repo_id: &str,
    include: &[String],
) -> HfDownloadDetectedFiles {
    let mut all = Vec::new();
    collect_gguf_files(local_dir, local_dir, &mut all);

    let mut primary = Vec::new();
    let mut mmproj = Vec::new();
    let mut shards = Vec::new();

    for item in all {
        let rel_lower = item.0.to_ascii_lowercase();
        let name_lower = item.1.to_ascii_lowercase();
        if name_lower.contains("mmproj") {
            mmproj.push(item);
        } else if is_shard_gguf(&rel_lower, &name_lower) {
            shards.push(item);
        } else if is_split_continuation(&name_lower) {
            continue;
        } else {
            primary.push(item);
        }
    }

    let primary = filter_bucket(primary, include);
    let mmproj = filter_bucket(mmproj, include);
    let shards = filter_bucket(shards, include);

    let model = primary.first().map(|(_, _, p, _)| p.display().to_string());
    let mmproj_path = mmproj.first().map(|(_, _, p, _)| p.display().to_string());
    let shard_paths: Vec<String> = shards
        .into_iter()
        .map(|(_, _, p, _)| p.display().to_string())
        .collect();

    let preset_id = model.as_ref().and_then(|m| {
        let base = repo_id.trim();
        if base.is_empty() {
            return None;
        }
        match infer_quant_tag(m) {
            Some(tag) => Some(format!("{base}:{tag}")),
            None => Some(base.to_string()),
        }
    });

    HfDownloadDetectedFiles {
        preset_id,
        model,
        shards: shard_paths,
        mmproj: mmproj_path,
    }
}

pub fn discover_models_in_dir(
    dir: &Path,
    repo_id: &str,
    source: HfModelSource,
) -> Vec<HfLocalModel> {
    let Ok(clean_repo) = normalize_hf_repo_id(repo_id) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    collect_gguf_files(dir, dir, &mut all);
    if all.is_empty() {
        return Vec::new();
    }

    let mut primary = Vec::new();
    let mut continuations = Vec::new();
    let mut mmproj = Vec::new();
    let mut shards = Vec::new();

    for item in all {
        let rel_lower = item.0.to_ascii_lowercase();
        let name_lower = item.1.to_ascii_lowercase();
        if name_lower.contains("mmproj") {
            mmproj.push(item);
        } else if is_shard_gguf(&rel_lower, &name_lower) {
            shards.push(item);
        } else if is_split_continuation(&name_lower) {
            continuations.push(item);
        } else {
            primary.push(item);
        }
    }

    primary.sort_by(|a, b| a.0.cmp(&b.0));
    mmproj.sort_by(|a, b| a.0.cmp(&b.0));
    shards.sort_by(|a, b| a.0.cmp(&b.0));

    let mmproj_path = mmproj.first().map(|(_, _, p, _)| p.display().to_string());
    let mmproj_bytes = mmproj.first().map(|(_, _, _, s)| *s).unwrap_or(0);
    let shard_paths: Vec<String> = shards
        .iter()
        .map(|(_, _, p, _)| p.display().to_string())
        .collect();
    let shard_bytes: u64 = shards.iter().map(|(_, _, _, s)| *s).sum();

    let local_dir_str = dir.display().to_string();
    let multi_primary = primary.len() > 1;
    let mut seen_ids = BTreeSet::new();
    let mut out = Vec::new();

    for (_, name, path, size) in primary {
        let model_path = path.display().to_string();
        let lower_name = name.to_ascii_lowercase();
        let split_size: u64 = match split_base_stem(&lower_name) {
            Some(base) => continuations
                .iter()
                .filter(|(_, cont_name, _, _)| {
                    split_base_stem(&cont_name.to_ascii_lowercase()) == Some(base)
                })
                .map(|(_, _, _, s)| *s)
                .sum(),
            None => 0,
        };
        let quant = infer_quant_tag(&model_path).map(str::to_string);
        let stem = name
            .strip_suffix(".gguf")
            .or_else(|| name.strip_suffix(".GGUF"))
            .unwrap_or(&name);
        let candidate_id = if let Some(ref q) = quant {
            format!("{clean_repo}:{q}")
        } else if multi_primary {
            format!("{clean_repo}:{stem}")
        } else {
            clean_repo.clone()
        };
        let id = if seen_ids.contains(&candidate_id) {
            format!("{clean_repo}:{stem}")
        } else {
            candidate_id
        };
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        let ollama_ref = ollama_hf_ref(&clean_repo, quant.as_deref());
        let size_bytes = size
            .saturating_add(split_size)
            .saturating_add(shard_bytes)
            .saturating_add(mmproj_bytes);

        out.push(HfLocalModel {
            id,
            repo_id: clean_repo.clone(),
            quant,
            ollama_ref,
            source,
            local_dir: local_dir_str.clone(),
            model_path,
            shards: shard_paths.clone(),
            mmproj_path: mmproj_path.clone(),
            size_bytes,
        });
    }

    out
}

fn read_repo_metadata(dir: &Path) -> Option<HfRepoMetadata> {
    let raw = std::fs::read_to_string(dir.join(HF_METADATA_FILE_NAME)).ok()?;
    serde_json::from_str(&raw).ok()
}

fn parse_hub_cache_repo_id(dir_name: &str) -> Option<String> {
    let rest = dir_name.strip_prefix("models--")?;
    let candidate = rest.replacen("--", "/", 1);
    normalize_hf_repo_id(&candidate).ok()
}

pub fn discover_local_hf_models(root: &Path) -> Vec<HfLocalModel> {
    let mut models = Vec::new();
    let mut seen_ids = BTreeSet::new();

    let local_models_dir = root.join("local-models");
    if let Ok(entries) = std::fs::read_dir(&local_models_dir) {
        let mut dirs: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let meta = std::fs::symlink_metadata(&path).ok()?;
                if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                    return None;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    return None;
                }
                Some((name, path))
            })
            .collect();
        dirs.sort_by(|a, b| a.0.cmp(&b.0));

        for (dir_name, dir_path) in dirs {
            let repo_id = read_repo_metadata(&dir_path)
                .map(|m| m.repo_id)
                .unwrap_or_else(|| dir_name.replacen("--", "/", 1));
            for model in discover_models_in_dir(&dir_path, &repo_id, HfModelSource::LocalDir) {
                if seen_ids.insert(model.id.clone()) {
                    models.push(model);
                }
            }
        }
    }

    for hub_base in [root.to_path_buf(), root.join("hub")] {
        let Ok(entries) = std::fs::read_dir(&hub_base) else {
            continue;
        };
        let mut dirs: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.starts_with("models--") {
                    return None;
                }
                let path = entry.path();
                let meta = std::fs::symlink_metadata(&path).ok()?;
                if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                    return None;
                }
                Some((name, path))
            })
            .collect();
        dirs.sort_by(|a, b| a.0.cmp(&b.0));

        for (dir_name, repo_dir) in dirs {
            let Some(repo_id) = parse_hub_cache_repo_id(&dir_name) else {
                continue;
            };
            let snapshots_dir = repo_dir.join("snapshots");
            let Ok(snap_entries) = std::fs::read_dir(&snapshots_dir) else {
                continue;
            };
            let mut snaps: Vec<PathBuf> = snap_entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    let meta = std::fs::symlink_metadata(&p).ok()?;
                    (!meta.file_type().is_symlink() && meta.file_type().is_dir()).then_some(p)
                })
                .collect();
            snaps.sort();
            if let Some(latest_snap) = snaps.pop() {
                for model in discover_models_in_dir(&latest_snap, &repo_id, HfModelSource::HubCache)
                {
                    if seen_ids.insert(model.id.clone()) {
                        models.push(model);
                    }
                }
            }
        }
    }

    models.sort_by(|a, b| a.id.cmp(&b.id));
    models
}

pub fn delete_local_hf_repo(root: &Path, repo_id: &str) -> Result<bool> {
    let normalized = normalize_hf_repo_id(repo_id)?;
    let local_models_dir = root.join("local-models");
    let target = hf_local_model_dir(root, &normalized);
    let meta = match std::fs::symlink_metadata(&target) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => {
            return Err(err).with_context(|| format!("failed to inspect {}", target.display()));
        }
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        bail!(
            "Refusing to delete non-directory or symlink model path: {}",
            target.display()
        );
    }
    let canonical_parent = std::fs::canonicalize(&local_models_dir)
        .with_context(|| format!("failed to resolve {}", local_models_dir.display()))?;
    let canonical_target = std::fs::canonicalize(&target)
        .with_context(|| format!("failed to resolve {}", target.display()))?;
    if canonical_target.parent() != Some(canonical_parent.as_path()) {
        bail!(
            "Refusing to delete path outside local-models: {}",
            canonical_target.display()
        );
    }
    std::fs::remove_dir_all(&canonical_target)
        .with_context(|| format!("failed to remove {}", canonical_target.display()))?;
    Ok(true)
}

pub fn parse_hf_progress_from_logs(logs: &[String]) -> Option<HfDownloadProgress> {
    let mut fallback: Option<HfDownloadProgress> = None;
    for raw in logs.iter().rev() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with("[meerai]") {
            continue;
        }
        let Some(progress) = parse_hf_progress_line(trimmed) else {
            continue;
        };
        if progress.transferred.as_deref().is_some_and(has_byte_unit) {
            return Some(progress);
        }
        if fallback.is_none() {
            fallback = Some(progress);
        }
    }
    fallback
}

fn has_byte_unit(token: &str) -> bool {
    let lower = token.trim().to_ascii_lowercase();
    let Some(last_digit_end) = lower.find(|c: char| !c.is_ascii_digit() && c != '.') else {
        return false;
    };
    if last_digit_end == 0 {
        return false;
    }
    let unit = lower[last_digit_end..].trim();
    matches!(
        unit,
        "b" | "k" | "kb" | "kib" | "m" | "mb" | "mib" | "g" | "gb" | "gib" | "t" | "tb" | "tib"
    )
}

fn parse_percent_before_bar(line: &str) -> Option<(u8, &str)> {
    let pos = line.find("%|")?;
    let prefix = line[..pos].trim_end();
    let digit_start = prefix
        .rfind(|c: char| !c.is_ascii_digit())
        .map(|i| i + 1)
        .unwrap_or(0);
    let digits = &prefix[digit_start..];
    if digits.is_empty() {
        return None;
    }
    let pct = digits.parse::<u8>().ok().filter(|&v| v <= 100)?;
    Some((pct, prefix[..digit_start].trim_end()))
}

fn parse_hf_progress_line(line: &str) -> Option<HfDownloadProgress> {
    let has_bar = line.contains("%|");
    let has_rate = line.contains("B/s")
        || line.contains("b/s")
        || line.contains("it/s")
        || line.contains("s/it");
    if !has_bar && !has_rate {
        return None;
    }

    let (percent, label_src) = match parse_percent_before_bar(line) {
        Some((pct, before)) => (Some(pct), before),
        None => {
            let before = line.split('|').next().unwrap_or("");
            (None, before.trim_end())
        }
    };

    let current_file = label_src
        .rsplit_once(':')
        .map(|(name, _)| name.trim())
        .or_else(|| {
            let stripped = label_src.trim().trim_end_matches(':').trim();
            (!stripped.is_empty()).then_some(stripped)
        })
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let after_bar = line.rsplit_once('|').map(|(_, rest)| rest.trim());
    let (transferred, total, eta, speed) = match after_bar {
        Some(rest) => parse_progress_tail(rest),
        None => (None, None, None, None),
    };

    if percent.is_none() && transferred.is_none() && speed.is_none() {
        return None;
    }

    Some(HfDownloadProgress {
        percent,
        transferred,
        total,
        speed,
        eta,
        current_file,
        summary_line: Some(line.to_string()),
    })
}

fn parse_progress_tail(
    tail: &str,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    let (metrics_part, bracket_part) = match tail.find('[') {
        Some(idx) => {
            let inside = tail[idx + 1..].split(']').next().unwrap_or("");
            (tail[..idx].trim(), Some(inside))
        }
        None => (tail.trim(), None),
    };

    let mut transferred = None;
    let mut total = None;
    let mut speed = None;
    let mut eta = None;

    let normalized_slash = metrics_part.replace(" / ", "/");
    for token in normalized_slash.split(|c: char| c.is_whitespace() || c == ',') {
        let tok = token.trim();
        if tok.is_empty() {
            continue;
        }
        if tok.contains("/s") || tok.contains("s/it") {
            speed = Some(tok.to_string());
            continue;
        }
        if transferred.is_none()
            && let Some((left, right)) = tok.split_once('/')
            && !left.is_empty()
            && !right.is_empty()
            && left.chars().next().is_some_and(|c| c.is_ascii_digit())
            && right.chars().next().is_some_and(|c| c.is_ascii_digit())
        {
            transferred = Some(left.to_string());
            total = Some(right.to_string());
            continue;
        }
        if transferred.is_none() && has_byte_unit(tok) {
            transferred = Some(tok.to_string());
        }
    }

    if let Some(inside) = bracket_part {
        if let Some((_, right)) = inside.split_once('<') {
            let candidate = right.split(',').next().unwrap_or("").trim();
            if !candidate.is_empty() && !candidate.contains('?') {
                eta = Some(candidate.to_string());
            }
        }
        if speed.is_none() {
            for part in inside.split(',') {
                let p = part.trim();
                if p.contains("/s") || p.contains("s/it") {
                    speed = Some(p.to_string());
                    break;
                }
            }
        }
    }

    (transferred, total, eta, speed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(name: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "meerai_hf_{name}_{}_{}",
                std::process::id(),
                nanos
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn normalize_hf_repo_id_and_validate_request_reject_injection() {
        assert_eq!(
            normalize_hf_repo_id("org/Sample-Model-GGUF").unwrap(),
            "org/Sample-Model-GGUF"
        );
        assert_eq!(
            normalize_hf_repo_id("https://huggingface.co/org/Sample-Model-GGUF#images").unwrap(),
            "org/Sample-Model-GGUF"
        );
        assert_eq!(
            normalize_hf_repo_id("huggingface.co/org/Sample-Model-GGUF/tree/main?tab=files")
                .unwrap(),
            "org/Sample-Model-GGUF"
        );
        assert!(normalize_hf_repo_id("-bad/repo").is_err());
        assert!(normalize_hf_repo_id("org/../evil").is_err());
        assert!(normalize_hf_repo_id("https://example.com/org/repo").is_err());
        assert!(normalize_hf_repo_id("only-one-segment").is_err());

        assert!(
            validate_hf_download_request(&HfDownloadRequest {
                repo_id: "org/repo".to_string(),
                include: vec!["--token".to_string()],
                ..HfDownloadRequest::default()
            })
            .is_err()
        );
        assert!(
            validate_hf_download_request(&HfDownloadRequest {
                repo_id: "org/repo".to_string(),
                include: vec!["../secret".to_string()],
                ..HfDownloadRequest::default()
            })
            .is_err()
        );
        assert!(
            validate_hf_download_request(&HfDownloadRequest {
                repo_id: "org/repo".to_string(),
                revision: Some("-evil".to_string()),
                ..HfDownloadRequest::default()
            })
            .is_err()
        );
        let ok = validate_hf_download_request(&HfDownloadRequest {
            repo_id: "https://huggingface.co/org/Sample-Model-GGUF#images".to_string(),
            include: vec![
                " *Q4_K_M*.gguf ".to_string(),
                String::new(),
                "ngram/*BF16*".to_string(),
            ],
            ..HfDownloadRequest::default()
        })
        .unwrap();
        assert_eq!(ok.repo_id, "org/Sample-Model-GGUF");
        assert_eq!(ok.include, vec!["*Q4_K_M*.gguf", "ngram/*BF16*"]);
    }

    #[test]
    fn resolve_hf_download_root_follows_decoupled_precedence() {
        let make_env = |pairs: &[(&str, &str)]| {
            let map: BTreeMap<String, String> = pairs
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect();
            move |key: &str| map.get(key).cloned()
        };

        assert_eq!(
            resolve_hf_download_root_with(
                Some("/req/dir"),
                Some("/cfg/hf"),
                make_env(&[("HF_HOME", "/env/hf"), ("LLAMA_CACHE", "/env/llama")]),
            ),
            (
                Some(PathBuf::from("/req/dir")),
                HfDownloadDirSource::RequestOverride
            )
        );
        assert_eq!(
            resolve_hf_download_root_with(
                None,
                Some("/cfg/hf"),
                make_env(&[("HF_HOME", "/env/hf"), ("LLAMA_CACHE", "/env/llama")]),
            ),
            (
                Some(PathBuf::from("/cfg/hf")),
                HfDownloadDirSource::ConfigOverride
            )
        );
        assert_eq!(
            resolve_hf_download_root_with(
                None,
                None,
                make_env(&[
                    ("HF_HOME", "/env/hf"),
                    ("HF_HUB_CACHE", "/env/hf-hub"),
                    ("LLAMA_CACHE", "/env/llama"),
                ]),
            ),
            (Some(PathBuf::from("/env/hf")), HfDownloadDirSource::HfHome)
        );
        assert_eq!(
            resolve_hf_download_root_with(
                None,
                None,
                make_env(&[
                    ("HF_HUB_CACHE", "/env/hf-hub"),
                    ("LLAMA_CACHE", "/env/llama"),
                ]),
            ),
            (
                Some(PathBuf::from("/env/hf-hub")),
                HfDownloadDirSource::HfHubCache
            )
        );
        assert_eq!(
            resolve_hf_download_root_with(None, None, make_env(&[("LLAMA_CACHE", "/env/llama")]),),
            (
                Some(PathBuf::from("/env/llama")),
                HfDownloadDirSource::LlamaCache
            )
        );
        assert_eq!(
            resolve_hf_download_root_with(None, None, make_env(&[("HOME", "/home/user")])),
            (
                Some(PathBuf::from("/home/user/.cache/huggingface/hub")),
                HfDownloadDirSource::Default
            )
        );
    }

    #[test]
    fn detect_downloaded_gguf_files_handles_multifile_and_splits() {
        let dir = TestDir::new("detect");
        let root = dir.path();
        std::fs::create_dir_all(root.join("ngram")).unwrap();
        std::fs::create_dir_all(root.join(".cache").join("huggingface")).unwrap();
        std::fs::write(root.join(".cache/huggingface/ignore.gguf"), b"x").unwrap();
        std::fs::write(root.join("Model-IQ2_S.gguf"), b"m").unwrap();
        std::fs::write(root.join("Model-IQ3_XXS-00001-of-00002.gguf"), b"m1").unwrap();
        std::fs::write(root.join("Model-IQ3_XXS-00002-of-00002.gguf"), b"m2").unwrap();
        std::fs::write(root.join("ngram/Model-ngram-BF16.gguf"), b"n").unwrap();
        std::fs::write(root.join("mmproj-Model-BF16.gguf"), b"v").unwrap();

        let detected = detect_downloaded_gguf_files(
            root,
            "org/Sample-GGUF",
            &[
                "*IQ3_XXS*.gguf".to_string(),
                "ngram/*BF16*".to_string(),
                "mmproj-*".to_string(),
            ],
        );
        assert_eq!(
            detected.preset_id.as_deref(),
            Some("org/Sample-GGUF:IQ3_XXS")
        );
        assert!(
            detected
                .model
                .as_deref()
                .is_some_and(|p| p.ends_with("Model-IQ3_XXS-00001-of-00002.gguf"))
        );
        assert_eq!(detected.shards.len(), 1);
        assert!(detected.shards[0].ends_with("ngram/Model-ngram-BF16.gguf"));
        assert!(
            detected
                .mmproj
                .as_deref()
                .is_some_and(|p| p.ends_with("mmproj-Model-BF16.gguf"))
        );
    }

    #[test]
    fn discover_local_hf_models_finds_multi_quant_metadata_and_hub_cache() {
        let dir = TestDir::new("discover");
        let root = dir.path();

        let local_repo = hf_local_model_dir(root, "my-org/alpha--gguf");
        std::fs::create_dir_all(local_repo.join("ngram")).unwrap();
        std::fs::write(
            local_repo.join(HF_METADATA_FILE_NAME),
            serde_json::to_string(&HfRepoMetadata {
                repo_id: "my-org/alpha--gguf".to_string(),
                revision: Some("main".to_string()),
            })
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            local_repo.join("Alpha-Q4_K_M-00001-of-00002.gguf"),
            vec![0u8; 10],
        )
        .unwrap();
        std::fs::write(
            local_repo.join("Alpha-Q4_K_M-00002-of-00002.gguf"),
            vec![0u8; 20],
        )
        .unwrap();
        std::fs::write(local_repo.join("Alpha-Q3_K_M.gguf"), vec![0u8; 7]).unwrap();
        std::fs::write(local_repo.join("ngram/Alpha-ngram-BF16.gguf"), vec![0u8; 5]).unwrap();
        std::fs::write(local_repo.join("mmproj-Alpha-BF16.gguf"), vec![0u8; 3]).unwrap();

        let hub_snap = root
            .join("hub")
            .join("models--other--beta")
            .join("snapshots")
            .join("abc123");
        std::fs::create_dir_all(&hub_snap).unwrap();
        std::fs::write(hub_snap.join("Beta-Q8_0.gguf"), vec![0u8; 11]).unwrap();

        let dup_hub_snap = root
            .join("models--my-org--alpha--gguf")
            .join("snapshots")
            .join("def456");
        std::fs::create_dir_all(&dup_hub_snap).unwrap();
        std::fs::write(dup_hub_snap.join("Alpha-Q3_K_M.gguf"), vec![0u8; 999]).unwrap();

        let found = discover_local_hf_models(root);
        assert_eq!(found.len(), 3, "{found:?}");

        let q3 = found
            .iter()
            .find(|m| m.id == "my-org/alpha--gguf:Q3_K_M")
            .unwrap();
        assert_eq!(q3.source, HfModelSource::LocalDir);
        assert_eq!(q3.ollama_ref, "hf.co/my-org/alpha--gguf:Q3_K_M");
        assert_eq!(q3.size_bytes, 7 + 5 + 3);
        assert_eq!(q3.shards.len(), 1);
        assert!(q3.mmproj_path.is_some());

        let q4 = found
            .iter()
            .find(|m| m.id == "my-org/alpha--gguf:Q4_K_M")
            .unwrap();
        assert_eq!(q4.size_bytes, 10 + 20 + 5 + 3);

        let beta = found.iter().find(|m| m.id == "other/beta:Q8_0").unwrap();
        assert_eq!(beta.source, HfModelSource::HubCache);
        assert_eq!(beta.ollama_ref, "hf.co/other/beta:Q8_0");
        assert_eq!(beta.size_bytes, 11);
    }

    #[test]
    fn delete_local_hf_repo_removes_only_matching_local_dir() {
        let dir = TestDir::new("delete");
        let root = dir.path();
        let target = hf_local_model_dir(root, "org/model-a");
        let other = hf_local_model_dir(root, "org/model-b");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(target.join("a.gguf"), b"a").unwrap();
        std::fs::write(other.join("b.gguf"), b"b").unwrap();

        assert!(delete_local_hf_repo(root, "org/model-a").unwrap());
        assert!(!target.exists());
        assert!(other.exists());
        assert!(!delete_local_hf_repo(root, "org/model-a").unwrap());
        assert!(delete_local_hf_repo(root, "org/../escape").is_err());

        #[cfg(unix)]
        {
            let outside = dir.path().join("outside");
            std::fs::create_dir_all(&outside).unwrap();
            let link = hf_local_model_dir(root, "org/sym");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(delete_local_hf_repo(root, "org/sym").is_err());
            assert!(outside.exists());
        }
    }

    #[test]
    fn validate_dir_override_checks_absolute_home_and_control_chars() {
        let env = |key: &str| (key == "HOME").then(|| "/home/tester".to_string());
        assert_eq!(validate_dir_override_with(None, env).unwrap(), None);
        assert_eq!(validate_dir_override_with(Some("  "), env).unwrap(), None);
        assert_eq!(
            validate_dir_override_with(Some("/tmp/hf-cache"), env).unwrap(),
            Some("/tmp/hf-cache".to_string())
        );
        assert_eq!(
            validate_dir_override_with(Some("~/models"), env).unwrap(),
            Some("/home/tester/models".to_string())
        );
        assert!(validate_dir_override_with(Some("relative/path"), env).is_err());
        assert!(validate_dir_override_with(Some("/tmp/bad\0path"), env).is_err());
        assert!(validate_dir_override_with(Some("~/models"), |_| None).is_err());
    }

    #[test]
    fn parse_hf_progress_from_logs_handles_tqdm_and_xet_formats() {
        let tqdm_logs = vec![
            "[meerai] running: hf download org/repo".to_string(),
            "Fetching 3 files:  33%|███▎      | 1/3 [00:10<00:20, 10.00s/it]".to_string(),
            "Model-IQ3_XXS-00001-of-00002.gguf:  42%|████▏     | 5.12G/12.2G [00:31<00:43, 164MB/s]"
                .to_string(),
        ];
        let p = parse_hf_progress_from_logs(&tqdm_logs).unwrap();
        assert_eq!(p.percent, Some(42));
        assert_eq!(p.transferred.as_deref(), Some("5.12G"));
        assert_eq!(p.total.as_deref(), Some("12.2G"));
        assert_eq!(p.speed.as_deref(), Some("164MB/s"));
        assert_eq!(p.eta.as_deref(), Some("00:43"));
        assert_eq!(
            p.current_file.as_deref(),
            Some("Model-IQ3_XXS-00001-of-00002.gguf")
        );

        let xet_bytes =
            vec!["Downloading:  68%|██████▊   |  8.30GB / 12.2GB   215MB/s".to_string()];
        let p = parse_hf_progress_from_logs(&xet_bytes).unwrap();
        assert_eq!(p.percent, Some(68));
        assert_eq!(p.transferred.as_deref(), Some("8.30GB"));
        assert_eq!(p.total.as_deref(), Some("12.2GB"));
        assert_eq!(p.speed.as_deref(), Some("215MB/s"));

        let xet_transfer = vec!["Transferring: ████████  |  1.45GB   180MB/s".to_string()];
        let p = parse_hf_progress_from_logs(&xet_transfer).unwrap();
        assert_eq!(p.percent, None);
        assert_eq!(p.transferred.as_deref(), Some("1.45GB"));
        assert_eq!(p.total, None);
        assert_eq!(p.speed.as_deref(), Some("180MB/s"));
    }

    #[test]
    fn infers_q3_k_specificity() {
        assert_eq!(
            infer_quant_tag("Model-Q3_K-00001-of-00002.gguf"),
            Some("Q3_K")
        );
        assert_eq!(infer_quant_tag("Model-Q3_K_M.gguf"), Some("Q3_K_M"));
    }
}
