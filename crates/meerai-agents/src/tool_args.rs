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
const PAGINATION_KEYS: [&str; 10] = [
    "offset",
    "limit",
    "page",
    "cursor",
    "after",
    "before",
    "start_line",
    "end_line",
    "line_start",
    "line_end",
];
const SCALAR_MODIFIER_KEYS: [&str; 8] = [
    "case_insensitive",
    "case_sensitive",
    "literal",
    "fixed_strings",
    "kind",
    "type",
    "status",
    "category",
];

fn push_unique_trimmed(out: &mut Vec<String>, raw: &str) {
    let trimmed = raw.trim();
    if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
        out.push(trimmed.to_string());
    }
}

pub(crate) fn tool_write_paths(args: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<Value>(args) else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    if let Some(path) = ["path", "file", "file_path"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
    {
        push_unique_trimmed(&mut paths, path);
    }
    if let Some(edits) = value.get("edits").and_then(Value::as_array) {
        for edit in edits {
            if let Some(path) = ["path", "file", "file_path", "filename"]
                .iter()
                .find_map(|key| edit.get(*key).and_then(Value::as_str))
            {
                push_unique_trimmed(&mut paths, path);
            }
        }
    }
    paths
}

pub(crate) fn tool_all_paths(args: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<Value>(args) else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    if let Some(path) = first_string(&value, &PATH_KEYS) {
        push_unique_trimmed(&mut paths, path);
    }
    if let Some(items) = value.get("paths").and_then(Value::as_array) {
        for item in items {
            if let Some(path) = item.as_str() {
                push_unique_trimmed(&mut paths, path);
            } else if let Some(path) = first_string(item, &PATH_KEYS) {
                push_unique_trimmed(&mut paths, path);
            }
        }
    }
    if let Some(items) = value.get("files").and_then(Value::as_array) {
        for item in items {
            if let Some(path) = item.as_str() {
                push_unique_trimmed(&mut paths, path);
            } else if let Some(path) = first_string(item, &PATH_KEYS) {
                push_unique_trimmed(&mut paths, path);
            }
        }
    }
    if let Some(edits) = value.get("edits").and_then(Value::as_array) {
        for edit in edits {
            if let Some(path) = first_string(edit, &PATH_KEYS) {
                push_unique_trimmed(&mut paths, path);
            }
        }
    }
    paths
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

fn array_strings(value: &Value, key: &str, nested_keys: &[&str]) -> Vec<String> {
    let Some(items) = value.get(key).and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        if let Some(s) = item.as_str() {
            push_unique_trimmed(&mut out, s);
        } else if let Some(s) = first_string(item, nested_keys) {
            push_unique_trimmed(&mut out, s);
        }
    }
    out
}

fn summarize_list(items: &[String]) -> Option<String> {
    match items {
        [] => None,
        [only] => Some(only.clone()),
        [first, rest @ ..] => Some(format!("{first} (+{})", rest.len())),
    }
}

fn push_modifier(out: &mut Vec<String>, canonical: &str, value: Option<&Value>) {
    match value {
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                out.push(format!("{canonical}={trimmed}"));
            }
        }
        Some(Value::Bool(b)) => out.push(format!("{canonical}={b}")),
        Some(Value::Number(n)) => out.push(format!("{canonical}={n}")),
        _ => {}
    }
}

pub(crate) fn read_target_key(tool_name: &str, args: &str) -> (String, String, bool) {
    let Ok(value) = serde_json::from_str::<Value>(args) else {
        return (
            format!("{tool_name}:{}", args.trim()),
            tool_name.to_string(),
            false,
        );
    };
    let mut paths = Vec::new();
    if let Some(p) = first_string(&value, &PATH_KEYS) {
        push_unique_trimmed(&mut paths, &normalize_target_path(p));
    }
    for key in ["paths", "files", "edits"] {
        for p in array_strings(&value, key, &PATH_KEYS) {
            push_unique_trimmed(&mut paths, &normalize_target_path(&p));
        }
    }
    let mut queries = Vec::new();
    if let Some(q) = first_string(&value, &QUERY_KEYS) {
        push_unique_trimmed(&mut queries, q);
    }
    for q in array_strings(&value, "patterns", &QUERY_KEYS) {
        push_unique_trimmed(&mut queries, &q);
    }
    let mut modifiers = Vec::new();
    let include_val = value.get("include").or_else(|| {
        (tool_name == "code-grep")
            .then(|| value.get("glob"))
            .flatten()
    });
    push_modifier(&mut modifiers, "include", include_val);
    push_modifier(&mut modifiers, "exclude", value.get("exclude"));
    push_modifier(&mut modifiers, "output_mode", value.get("output_mode"));
    push_modifier(
        &mut modifiers,
        "context_lines",
        value.get("context_lines").or_else(|| value.get("C")),
    );
    push_modifier(
        &mut modifiers,
        "depth",
        value.get("depth").or_else(|| value.get("max_depth")),
    );
    for key in SCALAR_MODIFIER_KEYS {
        push_modifier(&mut modifiers, key, value.get(key));
    }
    modifiers.sort();
    let is_paginated = value.as_object().is_some_and(|map| {
        PAGINATION_KEYS
            .iter()
            .any(|key| map.get(*key).is_some_and(|v| !v.is_null()))
    }) || (tool_name == "code-read_file"
        && value
            .get("files")
            .and_then(Value::as_array)
            .is_some_and(|items| {
                items.iter().any(|item| {
                    item.get("offset").is_some_and(|v| !v.is_null())
                        || item.get("limit").is_some_and(|v| !v.is_null())
                })
            }));
    let mut sorted_paths = paths.clone();
    sorted_paths.sort();
    let mut sorted_queries = queries.clone();
    sorted_queries.sort();
    let path_key = (!sorted_paths.is_empty()).then(|| sorted_paths.join(","));
    let query_key = (!sorted_queries.is_empty()).then(|| sorted_queries.join(","));
    let path_label = summarize_list(&paths);
    let query_label = summarize_list(&queries);
    let (mut target_key, display_label) = match (query_key, path_key, query_label, path_label) {
        (Some(qk), Some(pk), Some(ql), Some(pl)) => (
            format!("{tool_name}:{qk}@{pk}"),
            format!("{tool_name}({ql} in {pl})"),
        ),
        (None, Some(pk), None, Some(pl)) => {
            (format!("{tool_name}:{pk}"), format!("{tool_name}({pl})"))
        }
        (Some(qk), None, Some(ql), None) => {
            (format!("{tool_name}:{qk}"), format!("{tool_name}({ql})"))
        }
        _ => (
            format!("{tool_name}:{}", canonical_json_value(&value)),
            tool_name.to_string(),
        ),
    };
    if !modifiers.is_empty() {
        target_key.push('[');
        target_key.push_str(&modifiers.join(","));
        target_key.push(']');
    }
    (target_key, display_label, is_paginated)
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
    let mut paths = Vec::new();
    if let Some(p) = first_string(&value, &PATH_KEYS) {
        push_unique_trimmed(&mut paths, &normalize_target_path(p));
    }
    for key in ["paths", "files", "edits"] {
        for p in array_strings(&value, key, &PATH_KEYS) {
            push_unique_trimmed(&mut paths, &normalize_target_path(&p));
        }
    }
    let mut queries = Vec::new();
    if let Some(q) = first_string(&value, &QUERY_KEYS) {
        push_unique_trimmed(&mut queries, q);
    }
    for q in array_strings(&value, "patterns", &QUERY_KEYS) {
        push_unique_trimmed(&mut queries, &q);
    }
    let path = summarize_list(&paths);
    let query = summarize_list(&queries);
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
