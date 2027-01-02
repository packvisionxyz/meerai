use serde::{Deserialize, Deserializer};
use serde_json::Value;

fn parse_number<T>(value: Value) -> Result<T, String>
where
    T: std::str::FromStr + TryFrom<u64>,
    <T as std::str::FromStr>::Err: std::fmt::Display,
    <T as TryFrom<u64>>::Error: std::fmt::Display,
{
    match value {
        Value::Number(number) => number
            .as_u64()
            .ok_or_else(|| format!("expected a non-negative integer, got {number}"))
            .and_then(|number| {
                T::try_from(number).map_err(|error| format!("integer out of range: {error}"))
            }),
        Value::String(text) => text
            .trim()
            .parse::<T>()
            .map_err(|error| format!("expected a non-negative integer: {error}")),
        other => Err(format!("expected a non-negative integer, got {other}")),
    }
}

fn number<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: std::str::FromStr + TryFrom<u64>,
    <T as std::str::FromStr>::Err: std::fmt::Display,
    <T as TryFrom<u64>>::Error: std::fmt::Display,
{
    parse_number(Value::deserialize(deserializer)?).map_err(serde::de::Error::custom)
}

fn option_number<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: std::str::FromStr + TryFrom<u64>,
    <T as std::str::FromStr>::Err: std::fmt::Display,
    <T as TryFrom<u64>>::Error: std::fmt::Display,
{
    match Option::<Value>::deserialize(deserializer)? {
        None | Some(Value::Null) => Ok(None),
        Some(value) => parse_number(value)
            .map(Some)
            .map_err(serde::de::Error::custom),
    }
}

pub fn usize_value<'de, D: Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
    number(d)
}
pub fn option_usize_value<'de, D: Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    option_number(d)
}
pub fn u64_value<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    number(d)
}
pub fn option_u64_value<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    option_number(d)
}
pub fn u32_value<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    number(d)
}
pub fn option_u32_value<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    option_number(d)
}
pub fn option_f64_value<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    match Option::<Value>::deserialize(deserializer_or_value(d))? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_f64()
            .filter(|v| v.is_finite())
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom(format!("expected a finite number, got {n}"))),
        Some(Value::String(text)) => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .map(Some)
            .ok_or_else(|| {
                serde::de::Error::custom(format!("expected a finite number, got '{text}'"))
            }),
        Some(other) => Err(serde::de::Error::custom(format!(
            "expected a number, got {other}"
        ))),
    }
}

fn deserializer_or_value<'de, D: Deserializer<'de>>(d: D) -> D {
    d
}

fn is_argument_wrapper(key: &str) -> bool {
    matches!(
        key,
        "arguments"
            | "args"
            | "input"
            | "parameters"
            | "params"
            | "function"
            | "tool"
            | "tool_input"
            | "tool_call"
            | "tool_args"
            | "payload"
            | "json"
    )
}

fn nested_value(value: &Value) -> Option<Value> {
    match value {
        Value::Object(_) | Value::Array(_) | Value::String(_) => Some(value.clone()),
        _ => None,
    }
}

fn repair_invalid_json_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.peek() {
            Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't' | 'u') => {
                out.push('\\');
                let Some(escaped) = chars.next() else {
                    break;
                };
                out.push(escaped);
            }
            Some(_) | None => out.push_str("\\\\"),
        }
    }
    out
}

const BACKSLASH: char = '\u{5C}';
const QUOTE: char = '\u{22}';

fn unescape_layer(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != BACKSLASH {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some(QUOTE) => out.push(QUOTE),
            Some(ch) if ch == BACKSLASH => out.push(BACKSLASH),
            Some('/') => out.push('/'),
            Some('b') => out.push(char::from(0x08_u8)),
            Some('f') => out.push(char::from(0x0C_u8)),
            Some('n') => out.push(char::from(0x0A_u8)),
            Some('r') => out.push(char::from(0x0D_u8)),
            Some('t') => out.push(char::from(0x09_u8)),
            Some('u') => {
                let digits: String = chars.by_ref().take(4).collect();
                match u32::from_str_radix(&digits, 16)
                    .ok()
                    .and_then(char::from_u32)
                {
                    Some(decoded) => out.push(decoded),
                    None => {
                        out.push(BACKSLASH);
                        out.push('u');
                        out.push_str(&digits);
                    }
                }
            }
            Some(other) => {
                out.push(BACKSLASH);
                out.push(other);
            }
            None => out.push(BACKSLASH),
        }
    }
    out
}

pub fn parse_tool_arguments(text: &str) -> Option<Value> {
    let mut candidate = text.trim().to_string();
    for _ in 0..64 {
        if let Ok(value) = serde_json::from_str::<Value>(&candidate) {
            return Some(value);
        }
        let repaired = repair_invalid_json_escapes(&candidate);
        if repaired != candidate
            && let Ok(value) = serde_json::from_str::<Value>(&repaired)
        {
            return Some(value);
        }
        let unescaped = unescape_layer(&candidate);
        if unescaped == candidate {
            break;
        }
        candidate = unescaped;
    }
    None
}

fn unwrap_to_object(value: &Value, remaining: usize) -> Option<Value> {
    if remaining == 0 {
        return None;
    }
    match value {
        Value::Object(_) => Some(value.clone()),
        Value::String(text) => {
            let parsed = parse_tool_arguments(text)?;
            let normalized = normalize_tool_arguments_depth(&parsed, remaining - 1);
            normalized.is_object().then_some(normalized)
        }
        _ => None,
    }
}

fn normalize_tool_arguments_depth(value: &Value, remaining: usize) -> Value {
    let mut current = value.clone();
    for _ in 0..remaining {
        let next = match &current {
            Value::String(text) => {
                parse_tool_arguments(text).and_then(|inner| nested_value(&inner))
            }
            Value::Object(map) if map.len() == 1 => {
                let Some((key, inner)) = map.iter().next() else {
                    break;
                };
                if is_argument_wrapper(key) {
                    unwrap_to_object(inner, remaining.saturating_sub(1))
                } else {
                    None
                }
            }
            Value::Object(map) if map.len() <= 3 => map
                .get("arguments")
                .or_else(|| map.get("args"))
                .or_else(|| map.get("tool_input"))
                .or_else(|| map.get("tool_args"))
                .and_then(|inner| unwrap_to_object(inner, remaining.saturating_sub(1))),
            _ => None,
        };
        match next {
            Some(next) if next != current => current = next,
            _ => break,
        }
    }
    current
}

fn is_path_key(key: &str) -> bool {
    matches!(
        key,
        "path" | "file" | "file_path" | "dir" | "directory" | "root"
    )
}

fn strip_xml_path_markup(raw: &str) -> Option<String> {
    let mut text = raw.trim();
    let lower = text.to_ascii_lowercase();
    let mut cut = text.len();
    for marker in ["</parameter", "</invoke", "</function"] {
        if let Some(pos) = lower.find(marker) {
            cut = cut.min(pos);
        }
    }
    if cut < text.len() {
        text = text[..cut].trim();
    }
    if let Some(after) = text.strip_prefix('>') {
        let candidate = after.trim();
        if candidate
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '/' | '~' | '_'))
        {
            text = candidate;
        }
    }
    (text != raw).then(|| text.to_string())
}

fn sanitize_path_fields(value: &mut Value) {
    let Some(map) = value.as_object_mut() else {
        return;
    };
    for (key, val) in map.iter_mut() {
        if is_path_key(key)
            && let Value::String(text) = val
            && let Some(cleaned) = strip_xml_path_markup(text)
        {
            *text = cleaned;
        }
    }
}

pub fn normalize_tool_arguments(value: &Value) -> Value {
    let mut normalized = normalize_tool_arguments_depth(value, 64);
    sanitize_path_fields(&mut normalized);
    normalized
}

pub fn tool_arguments_object_from_value(value: &Value) -> Value {
    match normalize_tool_arguments(value) {
        Value::Object(map) => Value::Object(map),
        Value::Null => Value::Object(serde_json::Map::new()),
        Value::String(text) if text.trim().is_empty() => Value::Object(serde_json::Map::new()),
        other => {
            let mut map = serde_json::Map::new();
            map.insert("raw".to_string(), other);
            Value::Object(map)
        }
    }
}

pub fn tool_arguments_object(raw: &str) -> Value {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Value::Object(serde_json::Map::new());
    }
    if let Some(parsed) = parse_tool_arguments(trimmed) {
        return tool_arguments_object_from_value(&parsed);
    }
    let mut map = serde_json::Map::new();
    map.insert("raw".to_string(), Value::String(raw.to_string()));
    Value::Object(map)
}

pub fn option_bool_value<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>
where
    D: Deserializer<'de>,
{
    match Option::<Value>::deserialize(deserializer)? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(value)),
        Some(Value::String(text)) => match text.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Ok(Some(true)),
            "false" | "0" | "no" => Ok(Some(false)),
            other => Err(serde::de::Error::custom(format!(
                "expected a boolean, got {other}"
            ))),
        },
        Some(other) => Err(serde::de::Error::custom(format!(
            "expected a boolean, got {other}"
        ))),
    }
}

pub fn coerce_to_schema(value: &mut Value, schema: &Value) -> bool {
    coerce(value, schema, 0)
}

fn coerce(value: &mut Value, schema: &Value, depth: usize) -> bool {
    if depth > 16 {
        return false;
    }
    let Some(object) = schema.as_object() else {
        return false;
    };
    let mut changed = false;

    if let Some(types) = object.get("type") {
        let types: Vec<&str> = match types {
            Value::String(text) => vec![text.as_str()],
            Value::Array(items) => items.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        if !types.is_empty()
            && !type_matches(value, &types)
            && let Some(next) = coerce_scalar(value, &types)
        {
            *value = next;
            changed = true;
        }
    }

    for key in ["anyOf", "oneOf"] {
        if let Some(Value::Array(options)) = object.get(key) {
            for option in options {
                let mut candidate = value.clone();
                if coerce(&mut candidate, option, depth + 1)
                    && schema_type_matches(&candidate, option)
                {
                    *value = candidate;
                    changed = true;
                    break;
                }
            }
        }
    }
    if let Some(Value::Array(all)) = object.get("allOf") {
        for option in all {
            changed |= coerce(value, option, depth + 1);
        }
    }

    match value {
        Value::Object(map) => {
            if let Some(Value::Object(properties)) = object.get("properties") {
                for (key, property_schema) in properties {
                    let Some(child) = map.get_mut(key) else {
                        continue;
                    };
                    if child.is_null() && !schema_allows_null(property_schema) {
                        map.remove(key);
                        changed = true;
                        continue;
                    }
                    changed |= coerce(child, property_schema, depth + 1);
                }
            }
            if let Some(additional) = object.get("additionalProperties")
                && additional.is_object()
            {
                for child in map.values_mut() {
                    changed |= coerce(child, additional, depth + 1);
                }
            }
        }
        Value::Array(items) => {
            if let Some(item_schema) = object.get("items") {
                for child in items {
                    changed |= coerce(child, item_schema, depth + 1);
                }
            }
        }
        _ => {}
    }

    changed
}

fn type_matches(value: &Value, types: &[&str]) -> bool {
    types.iter().any(|kind| match *kind {
        "string" => value.is_string(),
        "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        "null" => value.is_null(),
        _ => true,
    })
}

fn coerce_scalar(value: &Value, types: &[&str]) -> Option<Value> {
    let wants = |kind: &str| types.contains(&kind);
    if wants("string") {
        return match value {
            Value::Number(number) => Some(Value::String(number.to_string())),
            Value::Bool(boolean) => Some(Value::String(boolean.to_string())),
            _ => None,
        };
    }
    if wants("integer") {
        if let Value::String(text) = value {
            let trimmed = text.trim();
            return trimmed
                .parse::<i64>()
                .map(Value::from)
                .ok()
                .or_else(|| trimmed.parse::<u64>().map(Value::from).ok());
        }
        return None;
    }
    if wants("number") {
        if let Value::String(text) = value {
            return text
                .trim()
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map(Value::Number);
        }
        return None;
    }
    if wants("boolean") {
        return match value {
            Value::String(text) => match text.trim().to_ascii_lowercase().as_str() {
                "true" | "yes" | "1" => Some(Value::Bool(true)),
                "false" | "no" | "0" => Some(Value::Bool(false)),
                _ => None,
            },
            Value::Number(number) if number.as_i64() == Some(1) => Some(Value::Bool(true)),
            Value::Number(number) if number.as_i64() == Some(0) => Some(Value::Bool(false)),
            _ => None,
        };
    }
    if wants("array") && !value.is_null() {
        return Some(Value::Array(vec![value.clone()]));
    }
    None
}

fn schema_allows_null(schema: &Value) -> bool {
    match schema.get("type") {
        Some(Value::String(kind)) => kind == "null",
        Some(Value::Array(types)) => types.iter().any(|kind| kind == "null"),
        _ => ["anyOf", "oneOf"].iter().any(|key| {
            schema
                .get(*key)
                .and_then(Value::as_array)
                .is_some_and(|options| options.iter().any(schema_allows_null))
        }),
    }
}

fn schema_type_matches(value: &Value, schema: &Value) -> bool {
    match schema.get("type") {
        Some(Value::String(kind)) => type_matches(value, &[kind.as_str()]),
        Some(Value::Array(types)) => {
            let types: Vec<&str> = types.iter().filter_map(Value::as_str).collect();
            type_matches(value, &types)
        }
        _ => {
            ["anyOf", "oneOf"].iter().any(|key| {
                schema
                    .get(*key)
                    .and_then(Value::as_array)
                    .is_some_and(|options| {
                        options
                            .iter()
                            .any(|option| schema_type_matches(value, option))
                    })
            }) || schema.get("type").is_none()
        }
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    #[derive(Debug, Deserialize)]
    struct Args {
        #[serde(default, deserialize_with = "super::option_usize_value")]
        offset: Option<usize>,
        #[serde(deserialize_with = "super::u32_value")]
        line: u32,
        #[serde(default, deserialize_with = "super::option_bool_value")]
        flag: Option<bool>,
    }

    #[test]
    fn accepts_numbers_and_numeric_strings() {
        let args: Args =
            serde_json::from_str(r#"{"offset": "560", "line": "12", "flag": "true"}"#).unwrap();
        assert_eq!(args.offset, Some(560));
        assert_eq!(args.line, 12);
        assert_eq!(args.flag, Some(true));

        let args: Args = serde_json::from_str(r#"{"offset": 560, "line": 12}"#).unwrap();
        assert_eq!(args.offset, Some(560));
        assert_eq!(args.line, 12);
        assert_eq!(args.flag, None);

        let args: Args = serde_json::from_str(r#"{"line": 1}"#).unwrap();
        assert_eq!(args.offset, None);
    }

    #[test]
    fn coerces_argument_types_to_the_schema() {
        use serde_json::json;
        let schema = json!({
            "type": "object",
            "properties": {
                "limit": { "type": "integer" },
                "ratio": { "type": "number" },
                "flag": { "type": "boolean" },
                "name": { "type": "string" },
                "paths": { "type": "array", "items": { "type": "string" } }
            }
        });
        let mut value = json!({
            "limit": "20",
            "ratio": "1.5",
            "flag": "true",
            "name": 42,
            "paths": "a"
        });
        assert!(super::coerce_to_schema(&mut value, &schema));
        assert_eq!(
            value,
            json!({
                "limit": 20,
                "ratio": 1.5,
                "flag": true,
                "name": "42",
                "paths": ["a"]
            })
        );
    }

    #[test]
    fn strips_stray_xml_markup_from_path_arguments_only() {
        use serde_json::json;
        let args = json!({
            "pattern": ">foo</parameter>",
            "path": ">src/hud/renderer.ts</parameter>\n</invoke>"
        });
        assert_eq!(
            super::normalize_tool_arguments(&args),
            json!({
                "pattern": ">foo</parameter>",
                "path": "src/hud/renderer.ts"
            })
        );
        let leading_only = json!({ "path": ">src/hud/renderer.ts" });
        assert_eq!(
            super::normalize_tool_arguments(&leading_only),
            json!({ "path": "src/hud/renderer.ts" })
        );
    }
}
