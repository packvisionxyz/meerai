use std::collections::BTreeSet;
use std::sync::{OnceLock, RwLock};

use crate::approval::{PermissionAction, ToolPermissionSpec};
use crate::async_trait;
use crate::tools::{
    EffectClass, ToolDefinition, ToolError, ToolObservation, ToolOutput, ToolRun, Toolset,
};

pub const DEFAULT_FULL_BUDGET_TOKENS: usize = 800;
pub const DEFAULT_MAX_LOADED_TOOLS: usize = 12;
pub const DEFAULT_MAX_LOADED_TOKENS: usize = 4_000;
const INDEX_ENTRY_CHARS: usize = 80;
const CHARS_PER_TOKEN: usize = 4;
const LOADER_DESCRIPTION_HEADER: &str =
    "Load the parameter schema for one tool before calling it.\n\nAvailable tools:\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LazyPolicy {
    pub full_budget_tokens: usize,
    pub max_loaded_tools: usize,
    pub max_loaded_tokens: usize,
}

impl Default for LazyPolicy {
    fn default() -> Self {
        Self {
            full_budget_tokens: DEFAULT_FULL_BUDGET_TOKENS,
            max_loaded_tools: DEFAULT_MAX_LOADED_TOOLS,
            max_loaded_tokens: DEFAULT_MAX_LOADED_TOKENS,
        }
    }
}

#[derive(Debug, Default)]
struct LoadedSchemas {
    order: Vec<String>,
    names: BTreeSet<String>,
    tokens: usize,
}

pub struct LazyToolset {
    inner: Box<dyn Toolset>,
    loader_name: String,
    policy: LazyPolicy,
    indexed: bool,
    definitions: OnceLock<Vec<ToolDefinition>>,
    loaded: RwLock<LoadedSchemas>,
}

impl LazyToolset {
    pub fn new(inner: Box<dyn Toolset>) -> Self {
        let loader_name = format!("{}-load_tool", inner.name());
        Self::with_policy(inner, loader_name, LazyPolicy::default())
    }

    pub fn with_policy(
        inner: Box<dyn Toolset>,
        loader_name: impl Into<String>,
        policy: LazyPolicy,
    ) -> Self {
        let definitions = inner.definition();
        let total: usize = definitions.iter().map(tool_tokens).sum();
        let indexed = total > policy.full_budget_tokens;
        let cache = OnceLock::new();
        let _ = cache.set(definitions);
        Self {
            inner,
            loader_name: loader_name.into(),
            policy,
            indexed,
            definitions: cache,
            loaded: RwLock::new(LoadedSchemas::default()),
        }
    }

    fn all_definitions(&self) -> &[ToolDefinition] {
        self.definitions.get_or_init(|| self.inner.definition())
    }

    pub fn is_indexed(&self) -> bool {
        self.indexed
    }

    pub fn loader_name(&self) -> &str {
        &self.loader_name
    }

    pub fn loaded_tools(&self) -> Vec<String> {
        self.read_loaded().names.iter().cloned().collect()
    }

    fn read_loaded(&self) -> std::sync::RwLockReadGuard<'_, LoadedSchemas> {
        self.loaded
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write_loaded(&self) -> std::sync::RwLockWriteGuard<'_, LoadedSchemas> {
        self.loaded
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn is_loader(&self, fn_name: &str) -> bool {
        fn_name == self.loader_name
    }

    fn is_loaded(&self, fn_name: &str) -> bool {
        self.read_loaded().names.contains(fn_name)
    }

    fn loader_definition(&self, all: &[ToolDefinition]) -> ToolDefinition {
        let budget = self
            .policy
            .full_budget_tokens
            .saturating_mul(CHARS_PER_TOKEN)
            .saturating_sub(LOADER_DESCRIPTION_HEADER.len());
        let listing = render_index(all, budget);
        ToolDefinition {
            r#type: "function".to_string(),
            name: self.loader_name.clone(),
            description: format!("{LOADER_DESCRIPTION_HEADER}{listing}"),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Exact tool name from the list."
                    }
                },
                "required": ["name"],
                "additionalProperties": false
            }),
        }
    }

    fn load_schema(&self, requested: &str) -> ToolObservation {
        let all = self.all_definitions();
        let Some(definition) = all.iter().find(|item| item.name == requested) else {
            return ToolObservation::error(format!("no tool named '{requested}'"));
        };
        let name = definition.name.clone();
        {
            let loaded = self.read_loaded();
            if loaded.names.contains(&name) {
                return ToolObservation::success(format!(
                    "Schema for {name} is already loaded. Call it directly."
                ));
            }
            if loaded.names.len() >= self.policy.max_loaded_tools {
                return ToolObservation::error(format!(
                    "cannot load {name}: {} schemas are already loaded (limit {}).",
                    loaded.names.len(),
                    self.policy.max_loaded_tools
                ));
            }
        }
        let cost = tool_tokens(definition);
        let mut loaded = self.write_loaded();
        if loaded.tokens + cost > self.policy.max_loaded_tokens {
            return ToolObservation::error(format!(
                "cannot load {name}: it needs about {cost} tokens and {} of {} are already used",
                loaded.tokens, self.policy.max_loaded_tokens
            ));
        }
        loaded.tokens += cost;
        loaded.names.insert(name.clone());
        loaded.order.push(name.clone());
        ToolObservation::success(format!(
            "Loaded {name}. Its parameters are now available; call it directly.\n\n{}",
            serde_json::json!({
                "name": name,
                "description": definition.description,
                "parameters": definition.parameters,
            })
        ))
    }

    fn load_from_args(&self, args: &str) -> ToolObservation {
        let parsed: serde_json::Value = match serde_json::from_str(args) {
            Ok(value) => value,
            Err(error) => return ToolObservation::error(format!("invalid arguments: {error}")),
        };
        let Some(name) = parsed.get("name").and_then(|value| value.as_str()) else {
            return ToolObservation::error("missing required string field 'name'");
        };
        self.load_schema(name)
    }
}

#[async_trait]
impl Toolset for LazyToolset {
    fn name(&self) -> String {
        self.inner.name()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        if !self.indexed {
            return self.all_definitions().to_vec();
        }
        let all = self.all_definitions();
        let mut definitions = vec![self.loader_definition(all)];
        let loaded = self.read_loaded();
        for name in &loaded.order {
            if let Some(definition) = all.iter().find(|item| &item.name == name) {
                definitions.push(definition.clone());
            }
        }
        definitions
    }

    fn contain(&self, fn_name: &str) -> bool {
        if !self.indexed {
            return self.inner.contain(fn_name);
        }
        if self.is_loader(fn_name) {
            return true;
        }
        self.inner.contain(fn_name) && self.is_loaded(fn_name)
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        if self.is_loader(fn_name) {
            return EffectClass::Read;
        }
        self.inner.effect_of(fn_name)
    }

    fn effect_of_call(&self, fn_name: &str, args: &str) -> EffectClass {
        if self.is_loader(fn_name) {
            return EffectClass::Read;
        }
        self.inner.effect_of_call(fn_name, args)
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        if self.is_loader(fn_name) {
            return Some(ToolPermissionSpec {
                action: PermissionAction::Read,
                resource_arg: None,
            });
        }
        self.inner.permission_spec(fn_name)
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        if self.is_loader(fn_name) {
            let parsed: serde_json::Value = serde_json::from_str(args).ok()?;
            return parsed
                .get("name")
                .and_then(|value| value.as_str())
                .map(str::to_string);
        }
        self.inner.permission_resource(fn_name, args)
    }

    fn should_spill_output(&self, fn_name: &str) -> bool {
        self.inner.should_spill_output(fn_name)
    }

    fn grant_path_root(&self, root: &std::path::Path) {
        self.inner.grant_path_root(root);
    }

    fn grant_read_path_root(&self, root: &std::path::Path) {
        self.inner.grant_read_path_root(root);
    }

    fn grant_write_path_root(&self, root: &std::path::Path) {
        self.inner.grant_write_path_root(root);
    }

    fn replace_extra_path_roots(
        &self,
        read_roots: &[std::path::PathBuf],
        write_roots: &[std::path::PathBuf],
    ) {
        self.inner.replace_extra_path_roots(read_roots, write_roots);
    }

    fn replace_policy_path_roots(
        &self,
        read_roots: &[std::path::PathBuf],
        write_roots: &[std::path::PathBuf],
    ) {
        self.inner
            .replace_policy_path_roots(read_roots, write_roots);
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        if self.is_loader(fn_name) {
            return Ok(ToolOutput::from(self.load_from_args(args)));
        }
        self.inner.invoke(fn_name, args).await
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        if self.is_loader(fn_name) {
            let observation = self.load_from_args(args);
            return Ok(ToolRun {
                output: ToolOutput::from(observation.clone()),
                observation,
                file_changes: Vec::new(),
            });
        }
        self.inner.invoke_structured(fn_name, args).await
    }

    async fn invoke_structured_unsandboxed(
        &self,
        fn_name: &str,
        args: &str,
    ) -> Result<ToolRun, ToolError> {
        if self.is_loader(fn_name) {
            return self.invoke_structured(fn_name, args).await;
        }
        self.inner
            .invoke_structured_unsandboxed(fn_name, args)
            .await
    }
}

fn tool_tokens(definition: &ToolDefinition) -> usize {
    estimate_tokens(&definition.name)
        + estimate_tokens(&definition.description)
        + estimate_tokens(&definition.parameters.to_string())
}

fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(CHARS_PER_TOKEN)
}

fn render_index(definitions: &[ToolDefinition], limit_chars: usize) -> String {
    let entries: Vec<String> = definitions.iter().map(index_entry).collect();
    let full_len: usize = entries
        .iter()
        .map(|entry| entry.chars().count())
        .sum::<usize>()
        + entries.len().saturating_sub(1);
    let fits = full_len <= limit_chars;
    let budget = if fits {
        limit_chars
    } else {
        limit_chars.saturating_sub(TRUNCATION_MARKER.chars().count())
    };

    let mut out = String::new();
    for entry in &entries {
        let entry_len = entry.chars().count();
        let addition = if out.is_empty() {
            entry_len
        } else {
            entry_len + 1
        };
        if out.chars().count() + addition > budget {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(entry);
    }
    if !fits {
        out.push_str(TRUNCATION_MARKER);
    }
    out
}

const TRUNCATION_MARKER: &str = "\n…more tools available";

fn index_entry(definition: &ToolDefinition) -> String {
    let summary = summary_of(&definition.description);
    if summary.is_empty() {
        return truncate(&definition.name, INDEX_ENTRY_CHARS);
    }
    truncate(
        &format!("{}: {summary}", definition.name),
        INDEX_ENTRY_CHARS,
    )
}

fn summary_of(description: &str) -> String {
    let first_line = description
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let sentence_end = first_line.find(". ").map(|index| index + 1);
    match sentence_end {
        Some(end) => first_line[..end].to_string(),
        None => first_line.to_string(),
    }
}

fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeInner {
        definitions: Vec<ToolDefinition>,
    }

    impl FakeInner {
        fn new(count: usize, schema_bytes: usize) -> Self {
            let definitions = (0..count)
                .map(|index| ToolDefinition {
                    r#type: "function".to_string(),
                    name: format!("fake-tool_{index}"),
                    description: format!("Tool number {index}. It does a thing."),
                    parameters: serde_json::json!({
                        "type": "object",
                        "description": "x".repeat(schema_bytes)
                    }),
                })
                .collect();
            Self { definitions }
        }
    }

    #[async_trait]
    impl Toolset for FakeInner {
        fn name(&self) -> String {
            "fake".to_string()
        }

        fn definition(&self) -> Vec<ToolDefinition> {
            self.definitions.clone()
        }

        fn contain(&self, fn_name: &str) -> bool {
            self.definitions.iter().any(|item| item.name == fn_name)
        }

        fn effect_of(&self, _fn_name: &str) -> EffectClass {
            EffectClass::Write
        }

        async fn invoke(&self, fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
            Ok(ToolOutput::Text(format!("ran {fn_name}")))
        }
    }

    #[test]
    fn a_small_surface_stays_full() {
        let lazy = LazyToolset::new(Box::new(FakeInner::new(2, 10)));
        assert!(!lazy.is_indexed());
        assert_eq!(lazy.definition().len(), 2);
        assert!(lazy.contain("fake-tool_0"));
    }

    #[test]
    fn a_large_surface_collapses_to_a_loader_and_index() {
        let lazy = LazyToolset::new(Box::new(FakeInner::new(8, 4_000)));
        assert!(lazy.is_indexed());
        let definitions = lazy.definition();
        assert_eq!(definitions.len(), 1);
        assert_eq!(definitions[0].name, "fake-load_tool");
        assert!(definitions[0].description.contains("fake-tool_0"));
        assert!(lazy.contain("fake-load_tool"));
        assert!(!lazy.contain("fake-tool_0"));
    }

    #[test]
    fn the_loader_is_a_read_effect() {
        let lazy = LazyToolset::new(Box::new(FakeInner::new(8, 4_000)));
        assert_eq!(lazy.effect_of("fake-load_tool"), EffectClass::Read);
        assert_eq!(lazy.effect_of("fake-tool_0"), EffectClass::Write);
        let spec = lazy.permission_spec("fake-load_tool").expect("spec");
        assert_eq!(spec.action, PermissionAction::Read);
    }

    #[test]
    fn loading_a_schema_admits_the_tool() {
        let lazy = LazyToolset::new(Box::new(FakeInner::new(8, 4_000)));
        let observation = lazy.load_from_args(r#"{"name":"fake-tool_0"}"#);
        assert_eq!(observation.status, crate::ObservationStatus::Success);
        assert!(lazy.contain("fake-tool_0"));
        assert_eq!(lazy.definition().len(), 2);
        assert_eq!(lazy.loaded_tools(), vec!["fake-tool_0".to_string()]);
    }

    #[test]
    fn loading_an_unknown_tool_is_an_error() {
        let lazy = LazyToolset::new(Box::new(FakeInner::new(8, 4_000)));
        let observation = lazy.load_from_args(r#"{"name":"nope"}"#);
        assert_eq!(observation.status, crate::ObservationStatus::Error);
        assert!(!lazy.contain("nope"));
    }

    #[test]
    fn the_loaded_tool_budget_is_enforced() {
        let policy = LazyPolicy {
            full_budget_tokens: 10,
            max_loaded_tools: 1,
            max_loaded_tokens: 100_000,
        };
        let lazy =
            LazyToolset::with_policy(Box::new(FakeInner::new(8, 4_000)), "fake-load_tool", policy);
        assert!(lazy.is_indexed());
        let first = lazy.load_from_args(r#"{"name":"fake-tool_0"}"#);
        assert_eq!(first.status, crate::ObservationStatus::Success);
        let second = lazy.load_from_args(r#"{"name":"fake-tool_1"}"#);
        assert_eq!(second.status, crate::ObservationStatus::Error);
        assert!(second.stderr.contains("limit 1"));
    }
}
