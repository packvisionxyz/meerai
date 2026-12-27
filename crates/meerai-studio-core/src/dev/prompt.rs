use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::kernel::KernelError;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptVariable {
    pub name: String,
    #[serde(default = "default_true")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptSpec {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub system: String,
    pub user: String,
    #[serde(default)]
    pub variables: Vec<PromptVariable>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderedPrompt {
    pub system: String,
    pub user: String,
    pub missing_variables: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaValidationResult {
    pub valid: bool,
    pub errors: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffLineKind {
    Same,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub text: String,
}

pub fn parse_prompt_yaml(raw: &str) -> Result<PromptSpec, KernelError> {
    let spec: PromptSpec =
        serde_yaml::from_str(raw).map_err(|err| KernelError::Parse(err.to_string()))?;
    if spec.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "prompt spec id must not be empty".to_string(),
        ));
    }
    if spec.user.trim().is_empty() {
        return Err(KernelError::Validation(
            "prompt spec user template must not be empty".to_string(),
        ));
    }
    Ok(spec)
}

pub fn render_prompt(
    spec: &PromptSpec,
    values: &BTreeMap<String, String>,
) -> Result<RenderedPrompt, KernelError> {
    let mut missing = Vec::new();
    let mut resolved = values.clone();
    for var in &spec.variables {
        if !resolved.contains_key(&var.name) {
            if let Some(default) = &var.default {
                resolved.insert(var.name.clone(), default.clone());
            } else if var.required {
                missing.push(var.name.clone());
            }
        }
    }
    let system = substitute_vars(&spec.system, &resolved);
    let user = substitute_vars(&spec.user, &resolved);
    if !missing.is_empty() {
        return Err(KernelError::Validation(format!(
            "missing required prompt variables: {}",
            missing.join(", ")
        )));
    }
    Ok(RenderedPrompt {
        system,
        user,
        missing_variables: missing,
    })
}

fn substitute_vars(template: &str, values: &BTreeMap<String, String>) -> String {
    let mut out = template.to_string();
    for (k, v) in values {
        out = out.replace(&format!("{{{{{k}}}}}"), v);
    }
    out
}

pub fn validate_json_schema_basic(output: &str, schema: &Value) -> SchemaValidationResult {
    let parsed: Value = match serde_json::from_str(output) {
        Ok(v) => v,
        Err(err) => {
            return SchemaValidationResult {
                valid: false,
                errors: vec![format!("invalid JSON output: {err}")],
            };
        }
    };
    let mut errors = Vec::new();
    check_schema_node(&parsed, schema, "$", &mut errors);
    SchemaValidationResult {
        valid: errors.is_empty(),
        errors,
    }
}

fn check_schema_node(value: &Value, schema: &Value, path: &str, errors: &mut Vec<String>) {
    if let Some(expected_type) = schema.get("type").and_then(Value::as_str) {
        let ok = match expected_type {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "number" => value.is_number(),
            "integer" => value.is_i64() || value.is_u64(),
            "boolean" => value.is_boolean(),
            "null" => value.is_null(),
            _ => true,
        };
        if !ok {
            errors.push(format!("{path}: expected type {expected_type}"));
            return;
        }
    }
    if let Some(required) = schema.get("required").and_then(Value::as_array)
        && let Some(obj) = value.as_object()
    {
        for key in required.iter().filter_map(Value::as_str) {
            if !obj.contains_key(key) {
                errors.push(format!("{path}.{key}: missing required field"));
            }
        }
    }
    if let Some(props) = schema.get("properties").and_then(Value::as_object)
        && let Some(obj) = value.as_object()
    {
        for (key, sub_schema) in props {
            if let Some(sub_val) = obj.get(key) {
                check_schema_node(sub_val, sub_schema, &format!("{path}.{key}"), errors);
            }
        }
    }
    if let Some(item_schema) = schema.get("items")
        && let Some(arr) = value.as_array()
    {
        for (idx, item) in arr.iter().enumerate() {
            check_schema_node(item, item_schema, &format!("{path}[{idx}]"), errors);
        }
    }
    if let Some(enum_vals) = schema.get("enum").and_then(Value::as_array)
        && !enum_vals.iter().any(|candidate| candidate == value)
    {
        errors.push(format!("{path}: value not in enum"));
    }
}

pub fn compute_line_diff(baseline: &str, candidate: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = baseline.lines().collect();
    let b: Vec<&str> = candidate.lines().collect();
    let mut i = 0usize;
    let mut j = 0usize;
    let mut out = Vec::new();
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push(DiffLine {
                kind: DiffLineKind::Same,
                text: a[i].to_string(),
            });
            i += 1;
            j += 1;
        } else {
            out.push(DiffLine {
                kind: DiffLineKind::Removed,
                text: a[i].to_string(),
            });
            out.push(DiffLine {
                kind: DiffLineKind::Added,
                text: b[j].to_string(),
            });
            i += 1;
            j += 1;
        }
    }
    while i < a.len() {
        out.push(DiffLine {
            kind: DiffLineKind::Removed,
            text: a[i].to_string(),
        });
        i += 1;
    }
    while j < b.len() {
        out.push(DiffLine {
            kind: DiffLineKind::Added,
            text: b[j].to_string(),
        });
        j += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_renders_validates_schema_and_diffs_prompt() {
        let raw = r#"
id: support-triage
name: Support Triage
system: "You are a {{tone}} assistant."
user: "Classify: {{ticket}}"
variables:
  - name: tone
    required: false
    default: concise
  - name: ticket
    required: true
output_schema:
  type: object
  required: [category, priority]
  properties:
    category: { type: string }
    priority: { type: integer }
"#;
        let spec = parse_prompt_yaml(raw).unwrap();
        assert!(render_prompt(&spec, &BTreeMap::new()).is_err());
        let mut vars = BTreeMap::new();
        vars.insert("ticket".to_string(), "Login broken".to_string());
        let rendered = render_prompt(&spec, &vars).unwrap();
        assert_eq!(rendered.system, "You are a concise assistant.");
        assert_eq!(rendered.user, "Classify: Login broken");

        let schema = spec.output_schema.unwrap();
        assert!(validate_json_schema_basic(r#"{"category":"auth","priority":1}"#, &schema).valid);
        assert!(!validate_json_schema_basic(r#"{"category":"auth"}"#, &schema).valid);

        let diff = compute_line_diff("line1\nold", "line1\nnew");
        assert_eq!(diff[0].kind, DiffLineKind::Same);
        assert_eq!(diff[1].kind, DiffLineKind::Removed);
        assert_eq!(diff[2].kind, DiffLineKind::Added);
    }
}
