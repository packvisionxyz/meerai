use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub const HF_METADATA_FILE_NAME: &str = ".meerai-hf.json";
pub const HF_INSTALL_HINT: &str = "uv tool install \"huggingface_hub[cli]\"";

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HfModelFormat {
    #[default]
    Gguf,
    Mlx,
}

impl HfModelFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gguf => "gguf",
            Self::Mlx => "mlx",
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
    #[serde(default)]
    pub format: HfModelFormat,
    pub local_dir: String,
    pub model_path: String,
    #[serde(default)]
    pub shards: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_path: Option<String>,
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
    pub draft: Option<String>,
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

fn has_path_token(lower_name: &str, token: &str) -> bool {
    let stem = lower_name.strip_suffix(".gguf").unwrap_or(lower_name);
    stem.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| part == token)
}

fn is_draft_gguf(rel_slash_lower: &str, lower_name: &str) -> bool {
    rel_slash_lower.starts_with("dflash/")
        || rel_slash_lower.contains("/dflash/")
        || rel_slash_lower.starts_with("draft/")
        || rel_slash_lower.contains("/draft/")
        || has_path_token(lower_name, "dflash")
        || has_path_token(lower_name, "dflash2")
        || has_path_token(lower_name, "eagle3")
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
    let mut drafts = Vec::new();

    for item in all {
        let rel_lower = item.0.to_ascii_lowercase();
        let name_lower = item.1.to_ascii_lowercase();
        if name_lower.contains("mmproj") {
            mmproj.push(item);
        } else if is_shard_gguf(&rel_lower, &name_lower) {
            shards.push(item);
        } else if is_draft_gguf(&rel_lower, &name_lower) {
            drafts.push(item);
        } else if is_split_continuation(&name_lower) {
            continue;
        } else {
            primary.push(item);
        }
    }

    let primary = filter_bucket(primary, include);
    let mmproj = filter_bucket(mmproj, include);
    let shards = filter_bucket(shards, include);
    let drafts = filter_bucket(drafts, include);

    let model = primary.first().map(|(_, _, p, _)| p.display().to_string());
    let draft_path = drafts.first().map(|(_, _, p, _)| p.display().to_string());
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
        draft: draft_path,
        mmproj: mmproj_path,
    }
}

fn discover_mlx_model_in_dir(
    dir: &Path,
    clean_repo: &str,
    source: HfModelSource,
) -> Option<HfLocalModel> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut has_config = false;
    let mut has_safetensors = false;
    let mut size_bytes = 0u64;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == HF_METADATA_FILE_NAME || name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let is_file_like = meta.file_type().is_file()
            || (meta.file_type().is_symlink()
                && std::fs::metadata(&path).is_ok_and(|m| m.is_file()));
        if !is_file_like {
            continue;
        }
        if name == "config.json" {
            has_config = true;
        } else if name.to_ascii_lowercase().ends_with(".safetensors") {
            has_safetensors = true;
        }
        size_bytes = size_bytes.saturating_add(file_size_bytes(&path));
    }
    if !has_config || !has_safetensors {
        return None;
    }
    if source == HfModelSource::HubCache && !clean_repo.to_ascii_lowercase().contains("mlx") {
        let cfg = std::fs::read_to_string(dir.join("config.json")).ok()?;
        if !cfg.contains("\"quantization\"") {
            return None;
        }
    }
    let dir_str = dir.display().to_string();
    Some(HfLocalModel {
        id: clean_repo.to_string(),
        repo_id: clean_repo.to_string(),
        quant: None,
        ollama_ref: String::new(),
        source,
        format: HfModelFormat::Mlx,
        local_dir: dir_str.clone(),
        model_path: dir_str,
        shards: Vec::new(),
        draft_path: None,
        mmproj_path: None,
        size_bytes,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HfRepoFormat {
    Gguf,
    Mlx,
    Safetensors,
    #[default]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfGgufVariant {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quant: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub include_patterns: Vec<String>,
    pub total_bytes: u64,
    pub split_count: usize,
    #[serde(default)]
    pub fit: crate::system_probe::FitAssessment,
    #[serde(default)]
    pub recommended: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfMmprojFile {
    pub path: String,
    pub size_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub precision: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfRepoInspection {
    pub repo_id: String,
    pub revision: String,
    #[serde(default)]
    pub format: HfRepoFormat,
    #[serde(default)]
    pub gated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_context_length: Option<u64>,
    #[serde(default)]
    pub gguf_variants: Vec<HfGgufVariant>,
    #[serde(default)]
    pub mmproj_files: Vec<HfMmprojFile>,
    #[serde(default)]
    pub draft_files: Vec<String>,
    #[serde(default)]
    pub mlx_total_bytes: u64,
    #[serde(default)]
    pub mlx_file_count: usize,
    #[serde(default)]
    pub mlx_fit: crate::system_probe::FitAssessment,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_backend: Option<crate::system_probe::LocalModelBackend>,
    #[serde(default)]
    pub recommended_ctx_sizes: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_quant: Option<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

pub fn classify_hf_repo_tree(
    repo_id: &str,
    revision: &str,
    gated: bool,
    entries: &[(String, u64)],
    max_context_length: Option<u64>,
    is_mlx_hint: bool,
    hardware: Option<&crate::system_probe::SystemHardwareProfile>,
) -> HfRepoInspection {
    use std::collections::BTreeMap;

    use crate::system_probe::{FitAssessment, LocalModelBackend, assess_model_fit};

    let mem_budget = hardware
        .map(|h| h.recommended_model_memory_bytes)
        .unwrap_or(0);
    let free_disk = hardware.and_then(|h| h.free_disk_bytes);

    type VariantGroup = (Vec<(String, u64)>, Option<String>);
    let mut variant_groups: BTreeMap<String, VariantGroup> = BTreeMap::new();
    let mut mmproj_files = Vec::new();
    let mut draft_files = Vec::new();
    let mut has_config_json = false;
    let mut has_safetensors = false;
    let mut safetensors_total_bytes = 0u64;
    let mut safetensors_file_count = 0usize;

    for (raw_path, size) in entries {
        let rel_slash = raw_path
            .replace('\\', "/")
            .trim_start_matches('/')
            .to_string();
        if rel_slash.is_empty() {
            continue;
        }
        let lower_path = rel_slash.to_ascii_lowercase();
        let file_name = rel_slash.rsplit('/').next().unwrap_or(&rel_slash);
        let lower_name = file_name.to_ascii_lowercase();

        if lower_name == HF_METADATA_FILE_NAME {
            continue;
        }
        if lower_path == "config.json" {
            has_config_json = true;
        }
        if lower_name.ends_with(".safetensors") {
            has_safetensors = true;
        }
        safetensors_total_bytes = safetensors_total_bytes.saturating_add(*size);
        safetensors_file_count += 1;

        if !lower_name.ends_with(".gguf") {
            continue;
        }
        if lower_path.contains("mmproj") {
            mmproj_files.push(HfMmprojFile {
                path: rel_slash.clone(),
                size_bytes: *size,
                precision: infer_quant_tag(&rel_slash).map(str::to_string),
            });
            continue;
        }
        if is_draft_gguf(&lower_path, &lower_name) {
            draft_files.push(rel_slash);
            continue;
        }
        if is_shard_gguf(&lower_path, &lower_name) {
            continue;
        }

        let key = if let Some(base_stem) = split_base_stem(&lower_name) {
            let parent = rel_slash
                .rsplit_once('/')
                .map(|(p, _)| format!("{p}/"))
                .unwrap_or_default();
            format!("{parent}{base_stem}")
        } else {
            lower_path
                .strip_suffix(".gguf")
                .unwrap_or(&lower_path)
                .to_string()
        };
        let quant = infer_quant_tag(&rel_slash).map(str::to_string);
        let entry = variant_groups
            .entry(key)
            .or_insert_with(|| (Vec::new(), None));
        entry.0.push((rel_slash, *size));
        if entry.1.is_none() {
            entry.1 = quant;
        }
    }

    mmproj_files.sort_by(|a, b| a.path.cmp(&b.path));
    draft_files.sort();

    let mut gguf_variants = Vec::new();
    for (_, (mut files_with_sizes, quant)) in variant_groups {
        files_with_sizes.sort_by(|a, b| a.0.cmp(&b.0));
        let total_bytes = files_with_sizes
            .iter()
            .fold(0u64, |acc, (_, sz)| acc.saturating_add(*sz));
        let split_count = files_with_sizes.len();
        let files: Vec<String> = files_with_sizes.into_iter().map(|(p, _)| p).collect();
        let first_name = files
            .first()
            .and_then(|p| p.rsplit('/').next())
            .unwrap_or("model.gguf");
        let id = quant.clone().unwrap_or_else(|| {
            first_name
                .strip_suffix(".gguf")
                .or_else(|| first_name.strip_suffix(".GGUF"))
                .unwrap_or(first_name)
                .to_string()
        });
        let fit = assess_model_fit(total_bytes, 8192, mem_budget, free_disk);
        let include_patterns = files.clone();
        gguf_variants.push(HfGgufVariant {
            id,
            quant,
            files,
            include_patterns,
            total_bytes,
            split_count,
            fit,
            recommended: false,
        });
    }

    gguf_variants.sort_by(|a, b| a.total_bytes.cmp(&b.total_bytes).then(a.id.cmp(&b.id)));

    let repo_lower = repo_id.to_ascii_lowercase();
    let is_mlx_repo = has_config_json
        && has_safetensors
        && (is_mlx_hint
            || repo_lower.contains("mlx")
            || (gguf_variants.is_empty()
                && (repo_lower.contains("4bit")
                    || repo_lower.contains("8bit")
                    || repo_lower.contains("mxfp4"))));

    let format = if !gguf_variants.is_empty() {
        HfRepoFormat::Gguf
    } else if is_mlx_repo {
        HfRepoFormat::Mlx
    } else if has_safetensors {
        HfRepoFormat::Safetensors
    } else {
        HfRepoFormat::Unknown
    };

    let mut warnings = Vec::new();
    if gated {
        warnings.push(
            "This repository is gated. Set HF_TOKEN before downloading if access is required."
                .to_string(),
        );
    }

    let mut recommended_quant = None;
    if format == HfRepoFormat::Gguf {
        const QUANT_PRIORITY: &[&str] = &[
            "Q4_K_M",
            "UD-Q4_K_XL",
            "Q5_K_M",
            "Q6_K",
            "Q8_0",
            "IQ4_XS",
            "Q4_0",
        ];
        let mut chosen_idx = None;
        for wanted in QUANT_PRIORITY {
            if let Some(idx) = gguf_variants.iter().position(|v| {
                v.fit == FitAssessment::Comfortable
                    && v.quant
                        .as_deref()
                        .is_some_and(|q| q.eq_ignore_ascii_case(wanted))
            }) {
                chosen_idx = Some(idx);
                break;
            }
        }
        if chosen_idx.is_none() {
            chosen_idx = gguf_variants
                .iter()
                .rposition(|v| v.fit == FitAssessment::Comfortable);
        }
        if chosen_idx.is_none() {
            chosen_idx = gguf_variants
                .iter()
                .position(|v| v.fit == FitAssessment::Tight);
        }
        if chosen_idx.is_none() && mem_budget == 0 {
            for wanted in QUANT_PRIORITY {
                if let Some(idx) = gguf_variants.iter().position(|v| {
                    v.quant
                        .as_deref()
                        .is_some_and(|q| q.eq_ignore_ascii_case(wanted))
                }) {
                    chosen_idx = Some(idx);
                    break;
                }
            }
        }
        if let Some(idx) = chosen_idx {
            gguf_variants[idx].recommended = true;
            recommended_quant = gguf_variants[idx]
                .quant
                .clone()
                .or_else(|| Some(gguf_variants[idx].id.clone()));
        } else if !gguf_variants.is_empty() && mem_budget > 0 {
            warnings.push(
                "All detected GGUF variants exceed the recommended memory budget or free disk space."
                    .to_string(),
            );
        }
    }

    let (mlx_total_bytes, mlx_file_count, mlx_fit) = if is_mlx_repo {
        let fit = assess_model_fit(safetensors_total_bytes, 8192, mem_budget, free_disk);
        if fit == FitAssessment::TooLarge {
            warnings.push(
                "This MLX model exceeds the recommended memory budget or free disk space."
                    .to_string(),
            );
        }
        (safetensors_total_bytes, safetensors_file_count, fit)
    } else {
        (0, 0, FitAssessment::Unknown)
    };

    let recommended_backend = match format {
        HfRepoFormat::Mlx => Some(LocalModelBackend::Mlx),
        HfRepoFormat::Gguf => Some(hardware.map_or(LocalModelBackend::LlamaCpp, |h| {
            if h.preferred_backend == LocalModelBackend::Mlx {
                LocalModelBackend::LlamaCpp
            } else {
                h.preferred_backend
            }
        })),
        HfRepoFormat::Safetensors | HfRepoFormat::Unknown => None,
    };

    let max_cap = max_context_length.unwrap_or(131_072).min(131_072);
    let mut recommended_ctx_sizes: Vec<u64> = [8192u64, 16384, 32768, 65536, 131_072]
        .into_iter()
        .filter(|&c| c <= max_cap)
        .collect();
    if let Some(max_ctx) = max_context_length {
        let capped = max_ctx.min(131_072);
        if capped > 0 && !recommended_ctx_sizes.contains(&capped) {
            recommended_ctx_sizes.push(capped);
            recommended_ctx_sizes.sort_unstable();
        }
    }
    if recommended_ctx_sizes.is_empty() {
        recommended_ctx_sizes.push(8192);
    }

    HfRepoInspection {
        repo_id: repo_id.to_string(),
        revision: revision.to_string(),
        format,
        gated,
        max_context_length,
        gguf_variants,
        mmproj_files,
        draft_files,
        mlx_total_bytes,
        mlx_file_count,
        mlx_fit,
        recommended_backend,
        recommended_ctx_sizes,
        recommended_quant,
        warnings,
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
        return discover_mlx_model_in_dir(dir, &clean_repo, source)
            .into_iter()
            .collect();
    }

    let mut primary = Vec::new();
    let mut continuations = Vec::new();
    let mut mmproj = Vec::new();
    let mut shards = Vec::new();
    let mut drafts = Vec::new();

    for item in all {
        let rel_lower = item.0.to_ascii_lowercase();
        let name_lower = item.1.to_ascii_lowercase();
        if name_lower.contains("mmproj") {
            mmproj.push(item);
        } else if is_shard_gguf(&rel_lower, &name_lower) {
            shards.push(item);
        } else if is_draft_gguf(&rel_lower, &name_lower) {
            drafts.push(item);
        } else if is_split_continuation(&name_lower) {
            continuations.push(item);
        } else {
            primary.push(item);
        }
    }

    primary.sort_by(|a, b| a.0.cmp(&b.0));
    mmproj.sort_by(|a, b| a.0.cmp(&b.0));
    shards.sort_by(|a, b| a.0.cmp(&b.0));
    drafts.sort_by(|a, b| a.0.cmp(&b.0));

    let mmproj_path = mmproj.first().map(|(_, _, p, _)| p.display().to_string());
    let mmproj_bytes = mmproj.first().map(|(_, _, _, s)| *s).unwrap_or(0);
    let draft_path = drafts.first().map(|(_, _, p, _)| p.display().to_string());
    let draft_bytes = drafts.first().map(|(_, _, _, s)| *s).unwrap_or(0);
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
            .saturating_add(draft_bytes)
            .saturating_add(mmproj_bytes);

        out.push(HfLocalModel {
            id,
            repo_id: clean_repo.clone(),
            quant,
            ollama_ref,
            source,
            format: HfModelFormat::Gguf,
            local_dir: local_dir_str.clone(),
            model_path,
            shards: shard_paths.clone(),
            draft_path: draft_path.clone(),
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

pub fn has_byte_progress(progress: &HfDownloadProgress) -> bool {
    progress.transferred.as_deref().is_some_and(has_byte_unit)
}

pub fn format_hf_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else if b < TB {
        format!("{:.2} GB", b / GB)
    } else {
        format!("{:.2} TB", b / TB)
    }
}

pub fn format_hf_speed(bytes_per_sec: f64) -> String {
    let clamped = if bytes_per_sec.is_finite() && bytes_per_sec > 0.0 {
        bytes_per_sec.round() as u64
    } else {
        0
    };
    format!("{}/s", format_hf_bytes(clamped))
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
        if has_byte_progress(&progress) {
            return Some(progress);
        }
        if fallback.is_none() {
            fallback = Some(progress);
        }
    }
    if let Some(ref mut fb) = fallback
        && fb.percent == Some(0)
        && fb.transferred.as_deref() == Some("0")
        && !has_byte_progress(fb)
    {
        fb.percent = None;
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

fn is_numeric_token(token: &str) -> bool {
    let mut seen_dot = false;
    !token.is_empty()
        && token.bytes().any(|b| b.is_ascii_digit())
        && token.bytes().all(|b| {
            if b == b'.' && !seen_dot {
                seen_dot = true;
                true
            } else {
                b.is_ascii_digit()
            }
        })
}

fn is_unit_token(token: &str) -> bool {
    matches!(
        token.to_ascii_lowercase().as_str(),
        "b" | "k"
            | "kb"
            | "kib"
            | "m"
            | "mb"
            | "mib"
            | "g"
            | "gb"
            | "gib"
            | "t"
            | "tb"
            | "tib"
            | "b/s"
            | "kb/s"
            | "kib/s"
            | "mb/s"
            | "mib/s"
            | "gb/s"
            | "gib/s"
            | "tb/s"
            | "it/s"
            | "s/it"
    )
}

fn is_speed_token(token: &str) -> bool {
    !token.contains('?') && (token.contains("/s") || token.contains("s/it"))
}

fn normalize_spaced_units(input: &str) -> Vec<String> {
    let raw: Vec<&str> = input
        .split(|c: char| c.is_whitespace() || c == ',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    let mut joined = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if i + 1 < raw.len() && is_numeric_token(raw[i]) && is_unit_token(raw[i + 1]) {
            joined.push(format!("{}{}", raw[i], raw[i + 1]));
            i += 2;
        } else {
            joined.push(raw[i].to_string());
            i += 1;
        }
    }
    let mut out = Vec::with_capacity(joined.len());
    let mut j = 0;
    while j < joined.len() {
        if j + 2 < joined.len() && joined[j + 1] == "/" {
            out.push(format!("{}/{}", joined[j], joined[j + 2]));
            j += 3;
        } else {
            out.push(joined[j].clone());
            j += 1;
        }
    }
    out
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

    for tok in normalize_spaced_units(metrics_part) {
        if is_speed_token(&tok) {
            speed = Some(tok);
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
        if transferred.is_none() && has_byte_unit(&tok) {
            transferred = Some(tok);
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
                for tok in normalize_spaced_units(part) {
                    if is_speed_token(&tok) {
                        speed = Some(tok);
                        break;
                    }
                }
                if speed.is_some() {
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

    #[test]
    fn parse_hf_progress_handles_file_count_and_spaced_byte_units() {
        let fetching = vec!["Fetching 2 files:   0%|          | 0/2 [00:00<?, ?it/s]".to_string()];
        let parsed = parse_hf_progress_from_logs(&fetching).expect("fetching progress");
        assert_eq!(parsed.percent, None);
        assert_eq!(parsed.speed, None);
        assert_eq!(parsed.transferred.as_deref(), Some("0"));
        assert_eq!(parsed.total.as_deref(), Some("2"));
        assert_eq!(parsed.current_file.as_deref(), Some("Fetching 2 files"));

        let logs = vec![
            "model.gguf: 42%|████| 4.20 GB / 10.0 GB [00:35<00:48, 120.5 MB/s]".to_string(),
            "Fetching 2 files:   0%|          | 0/2 [00:00<?, ?it/s]".to_string(),
        ];
        let byte_progress = parse_hf_progress_from_logs(&logs).expect("byte progress");
        assert_eq!(byte_progress.percent, Some(42));
        assert_eq!(byte_progress.transferred.as_deref(), Some("4.20GB"));
        assert_eq!(byte_progress.total.as_deref(), Some("10.0GB"));
        assert_eq!(byte_progress.speed.as_deref(), Some("120.5MB/s"));
        assert_eq!(byte_progress.eta.as_deref(), Some("00:48"));
        assert_eq!(byte_progress.current_file.as_deref(), Some("model.gguf"));
    }

    #[test]
    fn dflash_companion_attaches_as_draft_instead_of_second_model() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "meerai_common_hf_draft_{}_{}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&dir).expect("create tempdir");
        let model_file = dir.join("Muse-Glimmer-1.5-30B-Ora-3.1bpw.gguf");
        let draft_file = dir.join("dflash-Muse-Glimmer-1.5-30B-INT4-Q4_K.gguf");
        std::fs::write(&model_file, vec![1u8; 1024]).expect("write model");
        std::fs::write(&draft_file, vec![2u8; 512]).expect("write draft");

        let repo_id = "oracomputing/Muse-Glimmer-1.5-30B-Ora-GGUF";
        let models = discover_models_in_dir(&dir, repo_id, HfModelSource::LocalDir);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, repo_id);
        assert_eq!(models[0].model_path, model_file.display().to_string());
        assert_eq!(
            models[0].draft_path.as_deref(),
            Some(draft_file.display().to_string()).as_deref()
        );
        assert_eq!(models[0].size_bytes, 1536);

        let detected = detect_downloaded_gguf_files(&dir, repo_id, &[]);
        assert_eq!(
            detected.model.as_deref(),
            Some(model_file.display().to_string()).as_deref()
        );
        assert_eq!(
            detected.draft.as_deref(),
            Some(draft_file.display().to_string()).as_deref()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mlx_safetensors_discovery_handles_local_and_hub_cache() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "meerai_common_hf_mlx_{}_{}",
            std::process::id(),
            nanos
        ));
        let local_dir = root.join("local");
        let hub_non_mlx = root.join("hub_non_mlx");
        std::fs::create_dir_all(&local_dir).expect("create local dir");
        std::fs::create_dir_all(&hub_non_mlx).expect("create hub dir");

        std::fs::write(local_dir.join("config.json"), b"{}").expect("write cfg");
        std::fs::write(local_dir.join("model.safetensors"), vec![0u8; 256]).expect("write st");
        std::fs::write(local_dir.join(HF_METADATA_FILE_NAME), b"{}").expect("write meta");

        std::fs::write(hub_non_mlx.join("config.json"), b"{}").expect("write hub cfg");
        std::fs::write(hub_non_mlx.join("model.safetensors"), vec![0u8; 256]).expect("write st");

        let local_models = discover_models_in_dir(
            &local_dir,
            "mlx-community/Qwen3-8B-4bit",
            HfModelSource::LocalDir,
        );
        assert_eq!(local_models.len(), 1);
        assert_eq!(local_models[0].id, "mlx-community/Qwen3-8B-4bit");
        assert_eq!(local_models[0].format, HfModelFormat::Mlx);
        assert_eq!(local_models[0].model_path, local_dir.display().to_string());
        assert!(local_models[0].ollama_ref.is_empty());
        assert_eq!(local_models[0].size_bytes, 258);

        let hub_ignored = discover_models_in_dir(
            &hub_non_mlx,
            "org/standard-transformers",
            HfModelSource::HubCache,
        );
        assert!(hub_ignored.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn classify_hf_repo_tree_groups_splits_mmproj_mlx_and_fit() {
        use crate::system_probe::{
            FitAssessment, LocalModelBackend, LocalRuntimeAvailability, SystemHardwareProfile,
        };

        let hw = SystemHardwareProfile {
            os: "macos".to_string(),
            arch: "aarch64".to_string(),
            cpu_brand: Some("Apple M3 Max".to_string()),
            cpu_cores: 14,
            is_apple_silicon: true,
            total_ram_bytes: 36 * 1024 * 1024 * 1024,
            available_ram_bytes: Some(24 * 1024 * 1024 * 1024),
            recommended_model_memory_bytes: 25 * 1024 * 1024 * 1024,
            gpus: Vec::new(),
            download_root: Some("/tmp".to_string()),
            free_disk_bytes: Some(100 * 1024 * 1024 * 1024),
            llama_cpp: LocalRuntimeAvailability::default(),
            mlx: LocalRuntimeAvailability::default(),
            ollama: LocalRuntimeAvailability::default(),
            hf_cli: LocalRuntimeAvailability::default(),
            preferred_backend: LocalModelBackend::Mlx,
            notes: Vec::new(),
        };

        let gb = 1024u64 * 1024 * 1024;
        let gguf_entries = vec![
            ("Model-Q4_K_M-00001-of-00002.gguf".to_string(), 6 * gb),
            ("Model-Q4_K_M-00002-of-00002.gguf".to_string(), 5 * gb),
            ("Model-Q8_0.gguf".to_string(), 24 * gb),
            ("mmproj-Model-F16.gguf".to_string(), gb),
            ("draft/eagle3-draft.gguf".to_string(), gb / 2),
        ];
        let gguf = classify_hf_repo_tree(
            "org/Model-GGUF",
            "main",
            false,
            &gguf_entries,
            Some(32768),
            false,
            Some(&hw),
        );
        assert_eq!(gguf.format, HfRepoFormat::Gguf);
        assert_eq!(gguf.gguf_variants.len(), 2);
        assert_eq!(gguf.recommended_quant.as_deref(), Some("Q4_K_M"));
        let q4 = gguf
            .gguf_variants
            .iter()
            .find(|v| v.quant.as_deref() == Some("Q4_K_M"))
            .expect("Q4_K_M variant");
        assert_eq!(q4.split_count, 2);
        assert_eq!(q4.total_bytes, 11 * gb);
        assert_eq!(q4.fit, FitAssessment::Comfortable);
        assert!(q4.recommended);
        let q8 = gguf
            .gguf_variants
            .iter()
            .find(|v| v.quant.as_deref() == Some("Q8_0"))
            .expect("Q8_0 variant");
        assert_eq!(q8.fit, FitAssessment::TooLarge);
        assert_eq!(gguf.mmproj_files.len(), 1);
        assert_eq!(gguf.mmproj_files[0].precision.as_deref(), Some("F16"));
        assert_eq!(gguf.draft_files, vec!["draft/eagle3-draft.gguf"]);
        assert_eq!(gguf.recommended_ctx_sizes, vec![8192, 16384, 32768]);
        assert_eq!(gguf.recommended_backend, Some(LocalModelBackend::LlamaCpp));

        let mlx_entries = vec![
            ("config.json".to_string(), 2048),
            ("model.safetensors".to_string(), 4 * gb),
        ];
        let mlx = classify_hf_repo_tree(
            "mlx-community/Qwen3-8B-4bit",
            "main",
            true,
            &mlx_entries,
            Some(40960),
            true,
            Some(&hw),
        );
        assert_eq!(mlx.format, HfRepoFormat::Mlx);
        assert_eq!(mlx.mlx_file_count, 2);
        assert_eq!(mlx.mlx_fit, FitAssessment::Comfortable);
        assert_eq!(mlx.recommended_backend, Some(LocalModelBackend::Mlx));
        assert!(mlx.gated);
        assert_eq!(mlx.recommended_ctx_sizes, vec![8192, 16384, 32768, 40960]);
    }
}
