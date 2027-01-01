use std::collections::BTreeMap;

use meerai_core::text::floor_char_boundary;
use serde_json::Value;

const TARGET_PREVIEW_MAX_CHARS: usize = 80;
const PATH_KEYS: [&str; 7] = [
    "path",
    "file",
    "file_path",
    "filename",
    "dir",
    "directory",
    "root",
];
const QUERY_KEYS: [&str; 6] = ["pattern", "query", "regex", "glob", "symbol", "url"];
const FALLBACK_PREVIEW_KEYS: [&str; 5] = ["command", "cmd", "name", "id", "title"];

pub(crate) fn tool_write_path(args: &str) -> Option<String> {
    let value: Value = serde_json::from_str(args).ok()?;
    ["path", "file", "file_path"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(str::to_string)
}

fn canonicalize_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut sorted = BTreeMap::new();
            for (k, v) in map {
                sorted.insert(k.clone(), canonicalize_value(v));
            }
            Value::Object(sorted.into_iter().collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(canonicalize_value).collect()),
        other => other.clone(),
    }
}

pub(crate) fn canonical_json_value(value: &Value) -> String {
    serde_json::to_string(&canonicalize_value(value)).unwrap_or_else(|_| value.to_string())
}

pub(crate) fn canonical_json_args(args: &str) -> String {
    match serde_json::from_str::<Value>(args) {
        Ok(value) => canonical_json_value(&value),
        Err(_) => args.trim().to_string(),
    }
}

fn normalize_target_path(raw: &str) -> String {
    let mut s = raw.trim();
    while let Some(stripped) = s.strip_prefix("./") {
        s = stripped;
    }
    if s.len() > 1 {
        s = s.trim_end_matches('/');
    }
    if s.is_empty() {
        raw.trim().to_string()
    } else {
        s.to_string()
    }
}

fn first_string<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub(crate) fn read_target_key(tool_name: &str, args: &str) -> (String, String, bool) {
    let Ok(value) = serde_json::from_str::<Value>(args) else {
        return (
            format!("{tool_name}:{}", args.trim()),
            tool_name.to_string(),
            false,
        );
    };
    let path = first_string(&value, &PATH_KEYS).map(normalize_target_path);
    let query = first_string(&value, &QUERY_KEYS).map(str::to_string);
    let is_paginated_file_read = tool_name == "code-read_file"
        && value.as_object().is_some_and(|map| {
            map.get("offset").is_some_and(|v| !v.is_null())
                || map.get("limit").is_some_and(|v| !v.is_null())
        });
    let (target_key, display_label) = match (query, path) {
        (Some(q), Some(p)) => (
            format!("{tool_name}:{q}@{p}"),
            format!("{tool_name}({q} in {p})"),
        ),
        (None, Some(p)) => (format!("{tool_name}:{p}"), format!("{tool_name}({p})")),
        (Some(q), None) => (format!("{tool_name}:{q}"), format!("{tool_name}({q})")),
        (None, None) => (
            format!("{tool_name}:{}", canonical_json_value(&value)),
            tool_name.to_string(),
        ),
    };
    (target_key, display_label, is_paginated_file_read)
}

fn truncate_preview(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= TARGET_PREVIEW_MAX_CHARS {
        return collapsed;
    }
    let keep = TARGET_PREVIEW_MAX_CHARS.saturating_sub(3);
    let byte_end = collapsed
        .char_indices()
        .nth(keep)
        .map_or(collapsed.len(), |(idx, _)| idx);
    let safe_end = floor_char_boundary(&collapsed, byte_end);
    format!("{}...", &collapsed[..safe_end])
}

pub fn tool_target_detail(args: &str) -> Option<String> {
    let value: Value = serde_json::from_str(args).ok()?;
    let path = first_string(&value, &PATH_KEYS).map(normalize_target_path);
    let query = first_string(&value, &QUERY_KEYS).map(str::to_string);
    let raw = match (query, path) {
        (Some(q), Some(p)) => format!("{q} in {p}"),
        (None, Some(p)) => p,
        (Some(q), None) => q,
        (None, None) => first_string(&value, &FALLBACK_PREVIEW_KEYS)?.to_string(),
    };
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub fn tool_target_preview(args: &str) -> Option<String> {
    let raw = tool_target_detail(args)?;
    let preview = truncate_preview(&raw);
    (!preview.is_empty()).then_some(preview)
}
