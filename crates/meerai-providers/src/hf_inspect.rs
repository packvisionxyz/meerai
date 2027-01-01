use std::time::Duration;

use anyhow::{Context, Result, bail};
use meerai_common::hf::{HfRepoInspection, classify_hf_repo_tree, normalize_hf_repo_id};
use meerai_common::system_probe::SystemHardwareProfile;
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};

const API_TIMEOUT: Duration = Duration::from_secs(15);
const CONFIG_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_CONFIG_BYTES: usize = 256 * 1024;

fn validate_revision(revision: Option<&str>) -> Result<String> {
    let Some(raw) = revision.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok("main".to_string());
    };
    if raw.starts_with('-')
        || raw.contains("..")
        || raw.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        bail!("Invalid Hugging Face revision '{raw}'");
    }
    Ok(raw.to_string())
}

fn hf_headers(token: Option<&str>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Some(tok) = token.map(str::trim).filter(|t| !t.is_empty())
        && let Ok(val) = HeaderValue::from_str(&format!("Bearer {tok}"))
    {
        headers.insert(AUTHORIZATION, val);
    }
    headers
}

fn extract_max_context(json: &serde_json::Value) -> Option<u64> {
    json.get("max_position_embeddings")
        .and_then(|v| v.as_u64())
        .or_else(|| {
            json.get("text_config")
                .and_then(|tc| tc.get("max_position_embeddings"))
                .and_then(|v| v.as_u64())
        })
        .or_else(|| json.get("n_ctx").and_then(|v| v.as_u64()))
        .or_else(|| json.get("seq_length").and_then(|v| v.as_u64()))
        .filter(|&v| v > 0)
}

pub async fn inspect_hf_repo(
    repo_raw: &str,
    revision: Option<&str>,
    hf_token: Option<&str>,
    hardware: Option<&SystemHardwareProfile>,
) -> Result<HfRepoInspection> {
    let repo_id = normalize_hf_repo_id(repo_raw)?;
    let rev = validate_revision(revision)?;
    let client = reqwest::Client::builder()
        .timeout(API_TIMEOUT)
        .default_headers(hf_headers(hf_token))
        .build()
        .context("failed to construct Hugging Face HTTP client")?;

    let meta_url = format!("https://huggingface.co/api/models/{repo_id}");
    let meta_resp = client
        .get(&meta_url)
        .send()
        .await
        .with_context(|| format!("failed to query {meta_url}"))?;
    if !meta_resp.status().is_success() {
        bail!(
            "Hugging Face API returned {} for {repo_id}",
            meta_resp.status()
        );
    }
    let meta_json: serde_json::Value = meta_resp
        .json()
        .await
        .context("failed to parse Hugging Face model metadata")?;

    let gated = meta_json
        .get("gated")
        .is_some_and(|v| v.as_bool() == Some(true) || v.as_str().is_some_and(|s| !s.is_empty()));
    let mut is_mlx_hint = meta_json
        .get("library_name")
        .and_then(|v| v.as_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("mlx"))
        || meta_json
            .get("tags")
            .and_then(|v| v.as_array())
            .is_some_and(|tags| {
                tags.iter()
                    .filter_map(|t| t.as_str())
                    .any(|t| t.eq_ignore_ascii_case("mlx"))
            });

    let tree_url = format!("https://huggingface.co/api/models/{repo_id}/tree/{rev}?recursive=true");
    let tree_resp = client
        .get(&tree_url)
        .send()
        .await
        .with_context(|| format!("failed to query {tree_url}"))?;
    if !tree_resp.status().is_success() {
        bail!(
            "Hugging Face tree API returned {} for {repo_id}@{rev}",
            tree_resp.status()
        );
    }
    let tree_json: serde_json::Value = tree_resp
        .json()
        .await
        .context("failed to parse Hugging Face repo tree")?;

    let mut entries = Vec::new();
    let mut has_config_json = false;
    if let Some(items) = tree_json.as_array() {
        for item in items {
            if item.get("type").and_then(|v| v.as_str()) != Some("file") {
                continue;
            }
            let Some(path) = item.get("path").and_then(|v| v.as_str()) else {
                continue;
            };
            if path.eq_ignore_ascii_case("config.json") {
                has_config_json = true;
            }
            let size = item
                .get("lfs")
                .and_then(|lfs| lfs.get("size"))
                .and_then(|v| v.as_u64())
                .or_else(|| item.get("size").and_then(|v| v.as_u64()))
                .unwrap_or(0);
            entries.push((path.to_string(), size));
        }
    }

    let mut max_context_length = None;
    if has_config_json {
        let cfg_url = format!("https://huggingface.co/{repo_id}/resolve/{rev}/config.json");
        if let Ok(resp) = client.get(&cfg_url).timeout(CONFIG_TIMEOUT).send().await
            && resp.status().is_success()
            && let Ok(bytes) = resp.bytes().await
            && bytes.len() <= MAX_CONFIG_BYTES
            && let Ok(cfg_json) = serde_json::from_slice::<serde_json::Value>(&bytes)
        {
            max_context_length = extract_max_context(&cfg_json);
            if cfg_json
                .get("quantization")
                .is_some_and(serde_json::Value::is_object)
            {
                is_mlx_hint = true;
            }
        }
    }

    Ok(classify_hf_repo_tree(
        &repo_id,
        &rev,
        gated,
        &entries,
        max_context_length,
        is_mlx_hint,
        hardware,
    ))
}
