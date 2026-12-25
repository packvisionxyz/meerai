use std::path::{Path, PathBuf};
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

use meerai_core::{ApprovalPreview, EffectClass, GrantScope};
use serde::{Deserialize, Serialize};

use crate::matcher::{Candidate, ResourcePattern};
use crate::rule::{ActionSelector, Effect, PermissionAction, PermissionRule};

const DENY_REASON: &str = "denied by permission rule";
const PLAN_READ_ONLY_REASON: &str = "plan mode is read-only";
const APPROVAL_TITLE_LIMIT: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalMode {
    Plan,
    #[default]
    Ask,
    Auto,
}

impl ApprovalMode {
    pub fn parse(raw: &str) -> Option<Self> {
        parse_approval_mode(raw)
    }

    pub fn label(self) -> &'static str {
        approval_mode_label(self)
    }

    pub fn badge(self) -> &'static str {
        approval_mode_badge(self)
    }
}

pub fn parse_approval_mode(raw: &str) -> Option<ApprovalMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "plan" => Some(ApprovalMode::Plan),
        "ask" => Some(ApprovalMode::Ask),
        "auto" => Some(ApprovalMode::Auto),
        _ => None,
    }
}

pub fn approval_mode_label(mode: ApprovalMode) -> &'static str {
    match mode {
        ApprovalMode::Plan => "plan",
        ApprovalMode::Ask => "ask",
        ApprovalMode::Auto => "auto",
    }
}

pub fn approval_mode_badge(mode: ApprovalMode) -> &'static str {
    match mode {
        ApprovalMode::Plan => "PLAN",
        ApprovalMode::Ask => "ASK",
        ApprovalMode::Auto => "AUTO",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Ask,
    Deny { reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionCheck {
    pub action: PermissionAction,
    pub resource: String,
    pub effect: EffectClass,
    pub tool_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub action: PermissionAction,
    pub resource: String,
    pub scope: GrantScope,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolPermissionRule {
    pub pattern: String,
    pub effect: Effect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirAccessLevel {
    None,
    Read,
    ReadWrite,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirPermissionRule {
    pub path: PathBuf,
    pub level: DirAccessLevel,
}

#[derive(Debug)]
struct CompiledDirRule {
    path: PathBuf,
    level: DirAccessLevel,
}

#[derive(Debug)]
struct CompiledToolRule {
    matcher: globset::GlobMatcher,
    effect: Effect,
}

#[derive(Debug)]
struct CompiledRule {
    action: ActionSelector,
    effect: Effect,
    resource: ResourcePattern,
}

impl CompiledRule {
    fn matches(&self, candidate: &Candidate<'_>) -> bool {
        self.action.matches(candidate.action()) && self.resource.matches(candidate)
    }
}

#[derive(Debug)]
struct CompiledGrant {
    grant: Grant,
    resource: ResourcePattern,
}

impl CompiledGrant {
    fn matches(&self, candidate: &Candidate<'_>) -> bool {
        self.grant.action == candidate.action() && self.resource.matches(candidate)
    }
}

const SENSITIVE_FILE_PATTERNS: &[&str] = &[
    ".env",
    ".env.*",
    "*.env",
    ".envrc",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "*.jks",
    "*.keystore",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    ".netrc",
    "_netrc",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
    ".pgpass",
    ".my.cnf",
    "auth.json",
    "credentials.json",
    "**/.aws/credentials",
    "**/.cargo/credentials",
    "**/.cargo/credentials.toml",
    "**/.gem/credentials",
    "**/.docker/config.json",
    "**/.kube/config",
    "*secret*.json",
    "*secret*.yml",
    "*secret*.yaml",
    "*secret*.toml",
    "*secret*.txt",
    "credentials.txt",
    "credentials.md",
    "*credential*.json",
    "*credential*.yml",
    "*credential*.yaml",
    "*credential*.toml",
];

pub fn default_sensitive_rules() -> Vec<PermissionRule> {
    let mut rules = Vec::with_capacity(SENSITIVE_FILE_PATTERNS.len() * 2 + 1);
    for pattern in SENSITIVE_FILE_PATTERNS {
        for action in [PermissionAction::Read, PermissionAction::Edit] {
            rules.push(PermissionRule {
                action: ActionSelector::Action(action),
                resource: (*pattern).to_string(),
                effect: Effect::Deny,
            });
        }
    }
    rules.push(PermissionRule {
        action: ActionSelector::Action(PermissionAction::Read),
        resource: ".env.example".to_string(),
        effect: Effect::Allow,
    });
    rules
}

#[derive(Debug)]
struct RuleLayer<R, C> {
    raw: Vec<R>,
    compiled: Vec<C>,
}

impl<R, C> RuleLayer<R, C> {
    fn new(raw: Vec<R>) -> Self {
        Self {
            raw,
            compiled: Vec::new(),
        }
    }

    fn set(&mut self, raw: Vec<R>) {
        self.raw = raw;
    }

    fn raw(&self) -> &[R] {
        &self.raw
    }

    fn compiled(&self) -> &[C] {
        &self.compiled
    }
}

impl<R, C> Default for RuleLayer<R, C> {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

#[derive(Debug)]
pub struct PolicyEngine {
    mode: ApprovalMode,
    workspace_root: PathBuf,
    extra_roots: Vec<DirPermissionRule>,
    session_artifact_owner: Option<String>,
    default_rules: RuleLayer<PermissionRule, CompiledRule>,
    rules: RuleLayer<PermissionRule, CompiledRule>,
    agent_rules: RuleLayer<PermissionRule, CompiledRule>,
    capability_allows: RuleLayer<PermissionRule, CompiledRule>,
    tool_rules: RuleLayer<ToolPermissionRule, CompiledToolRule>,
    dir_rules: RuleLayer<DirPermissionRule, CompiledDirRule>,
    grants: RwLock<Vec<CompiledGrant>>,
    warnings: RwLock<Vec<String>>,
}

impl PolicyEngine {
    pub fn new(mode: ApprovalMode) -> Self {
        let mut engine = Self {
            mode,
            workspace_root: PathBuf::from("."),
            extra_roots: Vec::new(),
            session_artifact_owner: None,
            default_rules: RuleLayer::new(default_sensitive_rules()),
            rules: RuleLayer::default(),
            agent_rules: RuleLayer::default(),
            capability_allows: RuleLayer::default(),
            tool_rules: RuleLayer::default(),
            dir_rules: RuleLayer::default(),
            grants: RwLock::new(Vec::new()),
            warnings: RwLock::new(Vec::new()),
        };
        engine.recompile();
        engine
    }

    pub fn with_default_sensitive_rules(mut self, enabled: bool) -> Self {
        self.default_rules.set(if enabled {
            default_sensitive_rules()
        } else {
            Vec::new()
        });
        self.recompile();
        self
    }

    pub fn with_session_artifact_owner(mut self, session_id: impl Into<String>) -> Self {
        let raw = session_id.into();
        let trimmed = raw.trim();
        self.session_artifact_owner = (!trimmed.is_empty()
            && trimmed != "."
            && trimmed != ".."
            && !trimmed.contains('/')
            && !trimmed.contains('\\'))
        .then(|| trimmed.to_string());
        self
    }

    pub fn session_artifact_owner(&self) -> Option<&str> {
        self.session_artifact_owner.as_deref()
    }

    pub fn with_rules(mut self, rules: Vec<PermissionRule>) -> Self {
        self.rules.set(rules);
        self.recompile();
        self
    }

    pub fn with_agent_rules(mut self, rules: Vec<PermissionRule>) -> Self {
        self.agent_rules.set(rules);
        self.recompile();
        self
    }

    pub fn with_capability_allows(mut self, rules: Vec<PermissionRule>) -> Self {
        self.capability_allows.set(
            rules
                .into_iter()
                .filter(|rule| rule.effect == Effect::Allow)
                .collect(),
        );
        self.recompile();
        self
    }

    pub fn with_tool_rules(mut self, rules: Vec<ToolPermissionRule>) -> Self {
        self.tool_rules.set(rules);
        self.recompile();
        self
    }

    pub fn with_dir_rules(mut self, rules: Vec<DirPermissionRule>) -> Self {
        self.dir_rules.set(rules);
        self.recompile();
        self
    }

    pub fn with_workspace_root(mut self, workspace_root: impl Into<PathBuf>) -> Self {
        self.workspace_root = workspace_root.into();
        self.recompile();
        self
    }

    pub fn with_extra_roots(mut self, roots: Vec<DirPermissionRule>) -> Self {
        self.extra_roots = roots;
        self.recompile();
        self
    }

    pub fn with_extra_read_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.extra_roots
            .retain(|entry| entry.level != DirAccessLevel::Read);
        self.extra_roots
            .extend(roots.into_iter().map(|path| DirPermissionRule {
                path,
                level: DirAccessLevel::Read,
            }));
        self.recompile();
        self
    }

    pub fn with_extra_workspace_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.extra_roots
            .retain(|entry| entry.level != DirAccessLevel::ReadWrite);
        self.extra_roots
            .extend(roots.into_iter().map(|path| DirPermissionRule {
                path,
                level: DirAccessLevel::ReadWrite,
            }));
        self.recompile();
        self
    }

    pub fn extra_roots(&self) -> &[DirPermissionRule] {
        &self.extra_roots
    }

    pub fn workspace_roots(&self) -> Vec<&Path> {
        std::iter::once(self.workspace_root.as_path())
            .chain(
                self.extra_roots
                    .iter()
                    .filter(|entry| entry.level == DirAccessLevel::ReadWrite)
                    .map(|entry| entry.path.as_path()),
            )
            .collect()
    }

    pub fn workspace_roots_for(&self, action: PermissionAction) -> Vec<&Path> {
        let mut roots = vec![self.workspace_root.as_path()];
        for entry in &self.extra_roots {
            let allowed = match action {
                PermissionAction::Read => entry.level != DirAccessLevel::None,
                _ => entry.level == DirAccessLevel::ReadWrite,
            };
            let path = entry.path.as_path();
            if allowed && !roots.contains(&path) {
                roots.push(path);
            }
        }
        roots
    }

    pub fn external_directory_effect(&self, path: &Path) -> Option<Effect> {
        let raw = path.display().to_string();
        let candidate = Candidate::new(
            PermissionAction::ExternalDirectory,
            &raw,
            &self.workspace_root,
        );
        self.rules
            .compiled()
            .iter()
            .chain(self.agent_rules.compiled().iter())
            .rfind(|rule| {
                rule.action == ActionSelector::Action(PermissionAction::ExternalDirectory)
                    && rule.resource.matches(&candidate)
            })
            .map(|rule| rule.effect)
    }

    pub fn default_sensitive_rules_enabled(&self) -> bool {
        !self.default_rules.raw().is_empty()
    }

    pub fn agent_rules(&self) -> &[PermissionRule] {
        self.agent_rules.raw()
    }

    pub fn capability_allows(&self) -> &[PermissionRule] {
        self.capability_allows.raw()
    }

    pub fn tool_rules(&self) -> &[ToolPermissionRule] {
        self.tool_rules.raw()
    }

    pub fn from_yaml(mode: ApprovalMode, permissions: &serde_yaml::Value) -> anyhow::Result<Self> {
        let rules = rules_from_yaml(permissions)?;
        Ok(Self::new(mode).with_rules(rules))
    }

    pub fn mode(&self) -> ApprovalMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: ApprovalMode) {
        self.mode = mode;
    }

    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }

    pub fn rules(&self) -> &[PermissionRule] {
        self.rules.raw()
    }

    pub fn dir_rules(&self) -> &[DirPermissionRule] {
        self.dir_rules.raw()
    }

    pub fn update_live_policy(
        &mut self,
        extra_workspace_roots: Vec<PathBuf>,
        dir_rules: Vec<DirPermissionRule>,
        tool_rules: Vec<ToolPermissionRule>,
        capability_allows: Vec<PermissionRule>,
        agent_rules: Vec<PermissionRule>,
    ) {
        self.extra_roots = extra_workspace_roots
            .into_iter()
            .map(|path| DirPermissionRule {
                path,
                level: DirAccessLevel::ReadWrite,
            })
            .collect();
        self.dir_rules.set(dir_rules);
        self.tool_rules.set(tool_rules);
        self.capability_allows.set(
            capability_allows
                .into_iter()
                .filter(|rule| rule.effect == Effect::Allow)
                .collect(),
        );
        self.agent_rules.set(agent_rules);
        self.recompile();
    }

    pub fn warnings(&self) -> Vec<String> {
        self.warnings_read().clone()
    }

    pub fn matched_effect(&self, check: &PermissionCheck) -> Option<Effect> {
        if self.dir_rule_denies(check) {
            return Some(Effect::Deny);
        }
        let candidate = Candidate::new(check.action, &check.resource, &self.workspace_root);
        let rule = self.last_matching_rule(&candidate);
        let tool_rule = self.last_matching_tool_rule(&check.tool_name);
        if rule == Some(Effect::Deny) || tool_rule == Some(Effect::Deny) {
            return Some(Effect::Deny);
        }
        if rule == Some(Effect::Ask) || tool_rule == Some(Effect::Ask) {
            return Some(Effect::Ask);
        }
        if self.touches_foreign_session_artifact(check) {
            return Some(Effect::Ask);
        }
        rule.or_else(|| {
            if check.action == PermissionAction::Mcp {
                None
            } else {
                tool_rule
            }
        })
        .or_else(|| {
            self.capability_allow_applies(&candidate)
                .then_some(Effect::Allow)
        })
    }

    pub fn decide(&self, check: &PermissionCheck) -> Decision {
        if self.plan_denies(check) {
            return Decision::Deny {
                reason: PLAN_READ_ONLY_REASON.to_string(),
            };
        }
        if self.dir_rule_denies(check) {
            return Decision::Deny {
                reason: "denied by working directory capability".to_string(),
            };
        }
        let candidate = Candidate::new(check.action, &check.resource, &self.workspace_root);
        let rule = self.last_matching_rule(&candidate);
        let tool_rule = self.last_matching_tool_rule(&check.tool_name);
        if rule == Some(Effect::Deny) || tool_rule == Some(Effect::Deny) {
            return Decision::Deny {
                reason: DENY_REASON.to_string(),
            };
        }
        if self.grant_applies(&candidate) {
            return Decision::Allow;
        }
        if self.touches_foreign_session_artifact(check) {
            return Decision::Ask;
        }
        if rule == Some(Effect::Ask) || tool_rule == Some(Effect::Ask) {
            return Decision::Ask;
        }
        match rule {
            Some(Effect::Allow) => Decision::Allow,
            _ if check.action != PermissionAction::Mcp && tool_rule == Some(Effect::Allow) => {
                Decision::Allow
            }
            _ if self.capability_allow_applies(&candidate) => Decision::Allow,
            _ if check.action == PermissionAction::Mcp => Decision::Ask,
            _ => self.tier_default(check),
        }
    }

    /// True when `plan` mode itself denies this call. The gate runs before rules,
    /// grants, and tier defaults, so its reason is the one the caller reports even
    /// when a deny rule would also match.
    pub fn plan_denies(&self, check: &PermissionCheck) -> bool {
        self.mode == ApprovalMode::Plan
            && (check.effect != EffectClass::Read || check.action == PermissionAction::Mcp)
    }

    pub fn record_grant(&self, grant: Grant) {
        {
            let existing = self.grants_read();
            if existing.iter().any(|c| c.grant == grant) {
                return;
            }
        }
        let pattern = ResourcePattern::compile(
            ActionSelector::Action(grant.action),
            &self.workspace_root,
            &globset::escape(&grant.resource),
        );
        match pattern {
            Ok(resource) => self.grants_mut().push(CompiledGrant { grant, resource }),
            Err(warning) => self.warnings_mut().push(format!(
                "skipped grant for action {}: {warning}",
                grant.action.as_str()
            )),
        }
    }

    pub fn grants(&self) -> Vec<Grant> {
        self.grants_read()
            .iter()
            .map(|compiled| compiled.grant.clone())
            .collect()
    }

    pub fn clear_scoped_grants(&self, scope: GrantScope) {
        self.grants_mut()
            .retain(|compiled| compiled.grant.scope != scope);
    }

    fn recompile(&mut self) {
        let mut warnings = Vec::new();
        self.default_rules.compiled = compile_rules(
            &self.workspace_root,
            self.default_rules.raw(),
            "default permission rule",
            &mut warnings,
        );
        self.rules.compiled = compile_rules(
            &self.workspace_root,
            self.rules.raw(),
            "permission rule",
            &mut warnings,
        );
        self.agent_rules.compiled = compile_rules(
            &self.workspace_root,
            self.agent_rules.raw(),
            "agent permission rule",
            &mut warnings,
        );
        self.capability_allows.compiled = compile_rules(
            &self.workspace_root,
            self.capability_allows.raw(),
            "capability allow rule",
            &mut warnings,
        );
        self.tool_rules.compiled = compile_tool_rules(self.tool_rules.raw(), &mut warnings);
        self.dir_rules.compiled = self
            .dir_rules
            .raw()
            .iter()
            .map(|rule| CompiledDirRule {
                path: resolve_dir_path(&self.workspace_root, &rule.path),
                level: rule.level,
            })
            .collect();
        *self.warnings_mut() = warnings;
    }

    fn touches_foreign_session_artifact(&self, check: &PermissionCheck) -> bool {
        if check.action != PermissionAction::Edit {
            return false;
        }
        let Some(own_id) = self.session_artifact_owner.as_deref() else {
            return false;
        };
        let trimmed = check.resource.trim();
        if trimmed.is_empty() {
            return false;
        }
        let artifacts_root = resolve_dir_path(&self.workspace_root, Path::new(".meerai/artifacts"));
        let target = resolve_dir_path(&self.workspace_root, Path::new(trimmed));
        let Ok(rel) = target.strip_prefix(&artifacts_root) else {
            return false;
        };
        let mut components = rel.components();
        let Some(std::path::Component::Normal(first)) = components.next() else {
            return false;
        };
        first != std::ffi::OsStr::new(own_id)
    }

    fn dir_rule_denies(&self, check: &PermissionCheck) -> bool {
        if self.dir_rules.compiled().is_empty()
            || !matches!(
                check.action,
                PermissionAction::Read | PermissionAction::Edit
            )
        {
            return false;
        }
        let trimmed = check.resource.trim();
        let target = if trimmed.is_empty() {
            resolve_dir_path(&self.workspace_root, Path::new("."))
        } else {
            resolve_dir_path(&self.workspace_root, Path::new(trimmed))
        };
        let best = self
            .dir_rules
            .compiled()
            .iter()
            .filter(|rule| target.starts_with(&rule.path))
            .max_by_key(|rule| rule.path.components().count());
        let Some(rule) = best else {
            return true;
        };
        matches!(
            (check.action, rule.level),
            (_, DirAccessLevel::None) | (PermissionAction::Edit, DirAccessLevel::Read)
        )
    }

    fn grant_applies(&self, candidate: &Candidate<'_>) -> bool {
        self.grants_read()
            .iter()
            .any(|compiled| compiled.matches(candidate))
    }

    fn last_matching_rule(&self, candidate: &Candidate<'_>) -> Option<Effect> {
        self.default_rules
            .compiled()
            .iter()
            .chain(self.rules.compiled().iter())
            .chain(self.agent_rules.compiled().iter())
            .rfind(|rule| rule.matches(candidate))
            .map(|rule| rule.effect)
    }

    fn last_matching_tool_rule(&self, tool_name: &str) -> Option<Effect> {
        self.tool_rules
            .compiled()
            .iter()
            .rfind(|rule| rule.matcher.is_match(tool_name))
            .map(|rule| rule.effect)
    }

    fn capability_allow_applies(&self, candidate: &Candidate<'_>) -> bool {
        self.capability_allows
            .compiled()
            .iter()
            .any(|rule| rule.matches(candidate))
    }

    fn tier_default(&self, check: &PermissionCheck) -> Decision {
        match self.mode {
            ApprovalMode::Plan => match check.effect {
                EffectClass::Read => Decision::Allow,
                EffectClass::Write | EffectClass::Execute | EffectClass::External => {
                    Decision::Deny {
                        reason: PLAN_READ_ONLY_REASON.to_string(),
                    }
                }
            },
            ApprovalMode::Ask => match check.effect {
                EffectClass::Read => Decision::Allow,
                EffectClass::Write | EffectClass::Execute | EffectClass::External => Decision::Ask,
            },
            ApprovalMode::Auto => Decision::Allow,
        }
    }

    fn warnings_read(&self) -> RwLockReadGuard<'_, Vec<String>> {
        self.warnings
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn warnings_mut(&self) -> RwLockWriteGuard<'_, Vec<String>> {
        self.warnings
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn grants_read(&self) -> RwLockReadGuard<'_, Vec<CompiledGrant>> {
        self.grants
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn grants_mut(&self) -> RwLockWriteGuard<'_, Vec<CompiledGrant>> {
        self.grants
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn resolve_dir_path(workspace_root: &Path, raw: &Path) -> PathBuf {
    use std::path::Component;
    let joined = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        workspace_root.join(raw)
    };
    if let Ok(canon) = std::fs::canonicalize(&joined) {
        return canon;
    }
    let mut out = PathBuf::new();
    for comp in joined.components() {
        match comp {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if let Ok(canon) = std::fs::canonicalize(&out) {
                    out = canon;
                }
                out.pop();
            }
            Component::Normal(part) => {
                out.push(part);
                if let Ok(canon) = std::fs::canonicalize(&out) {
                    out = canon;
                }
            }
        }
    }
    out
}

fn compile_rules(
    workspace_root: &Path,
    rules: &[PermissionRule],
    label: &str,
    warnings: &mut Vec<String>,
) -> Vec<CompiledRule> {
    rules
        .iter()
        .filter_map(|rule| {
            match ResourcePattern::compile(rule.action, workspace_root, &rule.resource) {
                Ok(resource) => Some(CompiledRule {
                    action: rule.action,
                    effect: rule.effect,
                    resource,
                }),
                Err(warning) => {
                    warnings.push(format!(
                        "skipped {label} for action {}: {warning}",
                        selector_label(rule.action)
                    ));
                    None
                }
            }
        })
        .collect()
}

fn compile_tool_rules(
    rules: &[ToolPermissionRule],
    warnings: &mut Vec<String>,
) -> Vec<CompiledToolRule> {
    rules
        .iter()
        .filter_map(|rule| {
            let trimmed = rule.pattern.trim();
            if trimmed.is_empty() {
                return None;
            }
            match globset::Glob::new(trimmed) {
                Ok(glob) => Some(CompiledToolRule {
                    matcher: glob.compile_matcher(),
                    effect: rule.effect,
                }),
                Err(err) => {
                    warnings.push(format!("skipped tool permission rule '{trimmed}': {err}"));
                    None
                }
            }
        })
        .collect()
}

fn selector_label(selector: ActionSelector) -> &'static str {
    match selector {
        ActionSelector::Any => "*",
        ActionSelector::Action(action) => action.as_str(),
    }
}

pub fn rules_from_yaml(value: &serde_yaml::Value) -> anyhow::Result<Vec<PermissionRule>> {
    let rules: Vec<PermissionRule> = serde_yaml::from_value(value.clone())
        .map_err(|error| anyhow::anyhow!("invalid permission rules: {error}"))?;
    for rule in &rules {
        ResourcePattern::compile(rule.action, Path::new("."), &rule.resource)
            .map_err(anyhow::Error::msg)?;
    }
    Ok(rules)
}

pub fn approval_preview_for(check: &PermissionCheck) -> ApprovalPreview {
    ApprovalPreview {
        title: title_for(check),
        detail: format!(
            "tool: {}\neffect: {}\nresource: {}",
            check.tool_name,
            effect_class_label(check.effect),
            check.resource
        ),
    }
}

fn title_for(check: &PermissionCheck) -> String {
    let title = format!("{}: {}", check.action.as_str(), check.resource);
    if title.chars().count() <= APPROVAL_TITLE_LIMIT {
        return title;
    }
    let mut truncated: String = title.chars().take(APPROVAL_TITLE_LIMIT - 1).collect();
    truncated.push('…');
    truncated
}

fn effect_class_label(effect: EffectClass) -> &'static str {
    match effect {
        EffectClass::Read => "read",
        EffectClass::Write => "write",
        EffectClass::Execute => "execute",
        EffectClass::External => "external",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC_EXAMPLE: &str = r#"
permissions:
  - { action: read,  resource: "*",            effect: allow }
  - { action: read,  resource: "*.env*",       effect: deny }
  - { action: edit,  resource: "src/**",       effect: allow }
  - { action: shell, resource: "cargo *",      effect: allow }
  - { action: shell, resource: "git push *",   effect: ask }
  - { action: shell, resource: "rm *",         effect: deny }
"#;

    fn rule(action: ActionSelector, resource: &str, effect: Effect) -> PermissionRule {
        PermissionRule {
            action,
            resource: resource.to_string(),
            effect,
        }
    }

    fn read_any() -> ActionSelector {
        ActionSelector::Action(PermissionAction::Read)
    }

    fn check(action: PermissionAction, resource: &str, effect: EffectClass) -> PermissionCheck {
        PermissionCheck {
            action,
            resource: resource.to_string(),
            effect,
            tool_name: "code-test".to_string(),
        }
    }

    fn deny() -> Decision {
        Decision::Deny {
            reason: DENY_REASON.to_string(),
        }
    }

    fn plan_deny() -> Decision {
        Decision::Deny {
            reason: PLAN_READ_ONLY_REASON.to_string(),
        }
    }

    fn spec_engine() -> PolicyEngine {
        let config: serde_yaml::Value = serde_yaml::from_str(SPEC_EXAMPLE).unwrap();
        PolicyEngine::from_yaml(ApprovalMode::Ask, &config["permissions"]).unwrap()
    }

    #[test]
    fn preset_matrix_covers_every_mode_and_effect_class() {
        let cases = [
            (PermissionAction::Read, "a.rs", EffectClass::Read),
            (PermissionAction::Edit, "a.rs", EffectClass::Write),
            (PermissionAction::Shell, "ls", EffectClass::Execute),
            (
                PermissionAction::WebFetch,
                "https://x.test",
                EffectClass::External,
            ),
        ];
        let matrix: [(ApprovalMode, [Decision; 4]); 3] = [
            (
                ApprovalMode::Plan,
                [Decision::Allow, plan_deny(), plan_deny(), plan_deny()],
            ),
            (
                ApprovalMode::Ask,
                [Decision::Allow, Decision::Ask, Decision::Ask, Decision::Ask],
            ),
            (
                ApprovalMode::Auto,
                [
                    Decision::Allow,
                    Decision::Allow,
                    Decision::Allow,
                    Decision::Allow,
                ],
            ),
        ];

        for (mode, expected) in matrix {
            let engine = PolicyEngine::new(mode);
            for (index, (action, resource, effect)) in cases.iter().enumerate() {
                assert_eq!(
                    engine.decide(&check(*action, resource, *effect)),
                    expected[index],
                    "mode {mode:?} case {resource}"
                );
            }
        }
    }

    #[test]
    fn spec_yaml_rules_decide_by_last_match() {
        let engine = spec_engine();

        assert_eq!(
            engine.decide(&check(PermissionAction::Read, ".env", EffectClass::Read)),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "config/prod.env.local",
                EffectClass::Read
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "a/b/c/.env.local",
                EffectClass::Read
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/main.rs",
                EffectClass::Read
            )),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Edit,
                "src/lib/mod.rs",
                EffectClass::Write
            )),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "cargo test -p meerai-policy",
                EffectClass::Execute
            )),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "git push --force",
                EffectClass::Execute
            )),
            Decision::Ask
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "rm -rf target",
                EffectClass::Execute
            )),
            deny()
        );
    }

    #[test]
    fn last_matching_global_rule_wins() {
        let deny_then_allow = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![
            rule(read_any(), "*", Effect::Deny),
            rule(read_any(), "*", Effect::Allow),
        ]);
        assert_eq!(
            deny_then_allow.decide(&check(PermissionAction::Read, "a", EffectClass::Read)),
            Decision::Allow
        );

        let allow_then_deny = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![
            rule(read_any(), "*", Effect::Allow),
            rule(read_any(), "*", Effect::Deny),
        ]);
        assert_eq!(
            allow_then_deny.decide(&check(PermissionAction::Read, "a", EffectClass::Read)),
            deny()
        );
    }

    #[test]
    fn auto_allows_by_default_but_respects_rules() {
        let engine = PolicyEngine::new(ApprovalMode::Auto)
            .with_workspace_root("/tmp/ws")
            .with_rules(vec![
                rule(
                    ActionSelector::Action(PermissionAction::Shell),
                    "git push *",
                    Effect::Ask,
                ),
                rule(
                    ActionSelector::Action(PermissionAction::Shell),
                    "rm *",
                    Effect::Deny,
                ),
            ]);

        for (action, effect, resource) in [
            (PermissionAction::Read, EffectClass::Read, "src/main.rs"),
            (PermissionAction::Edit, EffectClass::Write, "src/main.rs"),
            (PermissionAction::Shell, EffectClass::Execute, "cargo test"),
            (
                PermissionAction::WebFetch,
                EffectClass::External,
                "https://x",
            ),
        ] {
            assert_eq!(
                engine.decide(&check(action, resource, effect)),
                Decision::Allow,
                "{action:?} {resource}"
            );
        }
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "git push origin main",
                EffectClass::Execute
            )),
            Decision::Ask
        );
        assert!(matches!(
            engine.decide(&check(
                PermissionAction::Shell,
                "rm -rf target",
                EffectClass::Execute
            )),
            Decision::Deny { .. }
        ));
        assert_eq!(ApprovalMode::parse("auto"), Some(ApprovalMode::Auto));
        assert_eq!(ApprovalMode::parse(" plan "), Some(ApprovalMode::Plan));
        assert_eq!(ApprovalMode::parse("wild"), None);
    }

    #[test]
    fn matched_effect_reports_explicit_rules() {
        let engine = PolicyEngine::new(ApprovalMode::Ask)
            .with_workspace_root("/tmp/ws")
            .with_rules(vec![rule(
                ActionSelector::Action(PermissionAction::Shell),
                "git *",
                Effect::Ask,
            )]);
        let ask = check(PermissionAction::Shell, "git status", EffectClass::Execute);
        assert_eq!(engine.matched_effect(&ask), Some(Effect::Ask));
        assert_eq!(engine.decide(&ask), Decision::Ask);

        let other = check(PermissionAction::Shell, "ls -la", EffectClass::Execute);
        assert_eq!(engine.matched_effect(&other), None);
    }

    #[test]
    fn rules_match_exact_resource_or_wildcard() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![
            rule(read_any(), "*", Effect::Allow),
            rule(read_any(), "secrets.txt", Effect::Deny),
        ]);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "secrets.txt",
                EffectClass::Read
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(PermissionAction::Read, "main.rs", EffectClass::Read)),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "main.rs",
                EffectClass::Read
            )),
            Decision::Allow
        );
    }

    #[test]
    fn glob_rules_match_paths() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![
            rule(read_any(), "*", Effect::Allow),
            rule(read_any(), "*.env*", Effect::Deny),
            rule(read_any(), "src/**", Effect::Deny),
        ]);

        assert_eq!(
            engine.decide(&check(PermissionAction::Read, ".env", EffectClass::Read)),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/nested/main.rs",
                EffectClass::Read
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "docs/readme.md",
                EffectClass::Read
            )),
            Decision::Allow
        );
    }

    #[test]
    fn single_star_does_not_cross_directories() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![
            rule(read_any(), "*", Effect::Allow),
            rule(read_any(), "src/*.rs", Effect::Deny),
        ]);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/main.rs",
                EffectClass::Read
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/nested/main.rs",
                EffectClass::Read
            )),
            Decision::Allow
        );
    }

    #[test]
    fn absolute_paths_match_relative_globs() {
        let engine = PolicyEngine::new(ApprovalMode::Ask)
            .with_workspace_root("/tmp/ws")
            .with_rules(vec![rule(read_any(), "src/**", Effect::Deny)]);

        assert_eq!(engine.workspace_root(), Path::new("/tmp/ws"));
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "/tmp/ws/src/main.rs",
                EffectClass::Read
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "/tmp/ws/README.md",
                EffectClass::Read
            )),
            Decision::Allow
        );
    }

    #[test]
    fn extra_workspace_roots_are_named_alongside_the_primary_root() {
        let engine = PolicyEngine::new(ApprovalMode::Ask)
            .with_workspace_root("/tmp/ws")
            .with_extra_workspace_roots(vec![PathBuf::from("/tmp/shared")]);
        assert_eq!(
            engine.workspace_roots(),
            vec![Path::new("/tmp/ws"), Path::new("/tmp/shared")]
        );
    }

    #[test]
    fn workspace_root_can_be_set_after_rules() {
        let engine = PolicyEngine::new(ApprovalMode::Ask)
            .with_rules(vec![rule(read_any(), "src/**", Effect::Deny)])
            .with_workspace_root("/tmp/ws");

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "/tmp/ws/src/main.rs",
                EffectClass::Read
            )),
            deny()
        );
    }

    #[test]
    fn tilde_paths_are_expanded_before_matching() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![rule(
            ActionSelector::Action(PermissionAction::ExternalDirectory),
            "~/secrets/**",
            Effect::Deny,
        )]);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::ExternalDirectory,
                "~/secrets/key.txt",
                EffectClass::External
            )),
            deny()
        );
    }

    #[test]
    fn shell_rules_match_command_prefix_globs() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![
            rule(
                ActionSelector::Action(PermissionAction::Shell),
                "git push *",
                Effect::Ask,
            ),
            rule(
                ActionSelector::Action(PermissionAction::Shell),
                "cargo *",
                Effect::Allow,
            ),
            rule(
                ActionSelector::Action(PermissionAction::Shell),
                "rm *",
                Effect::Deny,
            ),
        ]);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "git push origin main",
                EffectClass::Execute
            )),
            Decision::Ask
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "cargo run -- src/main.rs",
                EffectClass::Execute
            )),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "rm -rf src",
                EffectClass::Execute
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "ls -la",
                EffectClass::Execute
            )),
            Decision::Ask
        );
    }

    #[test]
    fn agent_rules_refine_global_rules() {
        let engine = PolicyEngine::new(ApprovalMode::Ask)
            .with_rules(vec![rule(
                ActionSelector::Action(PermissionAction::Shell),
                "rm",
                Effect::Deny,
            )])
            .with_agent_rules(vec![rule(
                ActionSelector::Action(PermissionAction::Shell),
                "rm",
                Effect::Allow,
            )]);

        assert_eq!(
            engine.decide(&check(PermissionAction::Shell, "rm", EffectClass::Execute)),
            Decision::Allow
        );
    }

    #[test]
    fn glob_agent_rules_refine_global_rules() {
        let engine = PolicyEngine::new(ApprovalMode::Ask)
            .with_rules(vec![rule(
                ActionSelector::Action(PermissionAction::Shell),
                "*",
                Effect::Deny,
            )])
            .with_agent_rules(vec![rule(
                ActionSelector::Action(PermissionAction::Shell),
                "cargo *",
                Effect::Allow,
            )]);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "cargo build",
                EffectClass::Execute
            )),
            Decision::Allow
        );
    }

    #[test]
    fn any_action_selector_matches_every_action() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![rule(
            ActionSelector::Any,
            "*",
            Effect::Deny,
        )]);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::WebFetch,
                "url",
                EffectClass::External
            )),
            deny()
        );
    }

    #[test]
    fn any_action_selector_supports_globs() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![rule(
            ActionSelector::Any,
            "src/**",
            Effect::Deny,
        )]);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/main.rs",
                EffectClass::Read
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Edit,
                "src/main.rs",
                EffectClass::Write
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "cargo test",
                EffectClass::Execute
            )),
            Decision::Ask
        );
    }

    #[test]
    fn mcp_rules_match_server_and_tool_resources() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![
            rule(
                ActionSelector::Action(PermissionAction::Mcp),
                "github/*",
                Effect::Allow,
            ),
            rule(
                ActionSelector::Action(PermissionAction::Mcp),
                "evil/*",
                Effect::Deny,
            ),
        ]);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Mcp,
                "github/search_issues",
                EffectClass::External
            )),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Mcp,
                "evil/exfiltrate",
                EffectClass::External
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Mcp,
                "unknown/tool",
                EffectClass::External
            )),
            Decision::Ask,
            "an unmatched mcp resource falls back to the ask tier"
        );
    }

    #[test]
    fn mcp_is_not_governed_by_webfetch_rules() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![rule(
            ActionSelector::Action(PermissionAction::WebFetch),
            "*",
            Effect::Allow,
        )]);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Mcp,
                "github/search_issues",
                EffectClass::External
            )),
            Decision::Ask,
            "a webfetch allow must not silently authorize mcp"
        );
    }

    #[test]
    fn plan_mode_denies_every_mcp_call() {
        let engine = PolicyEngine::new(ApprovalMode::Plan).with_rules(vec![rule(
            ActionSelector::Action(PermissionAction::Mcp),
            "*",
            Effect::Allow,
        )]);

        engine.record_grant(Grant {
            action: PermissionAction::Mcp,
            resource: "github/search_issues".to_string(),
            scope: GrantScope::Session,
        });
        for effect in [EffectClass::Read, EffectClass::External] {
            assert_eq!(
                engine.decide(&check(
                    PermissionAction::Mcp,
                    "github/search_issues",
                    effect
                )),
                plan_deny()
            );
        }
    }

    #[test]
    fn unmatched_mcp_calls_require_approval_in_ask_and_auto() {
        for mode in [ApprovalMode::Ask, ApprovalMode::Auto] {
            let engine = PolicyEngine::new(mode);
            for effect in [EffectClass::Read, EffectClass::External] {
                assert_eq!(
                    engine.decide(&check(
                        PermissionAction::Mcp,
                        "github/search_issues",
                        effect
                    )),
                    Decision::Ask
                );
            }
        }
    }

    #[test]
    fn mcp_action_string_contract() {
        assert_eq!(PermissionAction::Mcp.as_str(), "mcp");
        assert_eq!(PermissionAction::parse("mcp"), Some(PermissionAction::Mcp));

        let selector: ActionSelector = serde_yaml::from_str("\"mcp\"").unwrap();
        assert_eq!(selector, ActionSelector::Action(PermissionAction::Mcp));
        assert_eq!(String::from(selector), "mcp");
    }

    #[test]
    fn plan_denial_reason_reaches_the_refusal_message() {
        let engine = PolicyEngine::new(ApprovalMode::Plan);

        let decision = engine.decide(&check(
            PermissionAction::Edit,
            "src/main.rs",
            EffectClass::Write,
        ));
        let Decision::Deny { reason } = decision else {
            panic!("expected plan mode to deny writes, got {decision:?}");
        };

        assert_eq!(reason, PLAN_READ_ONLY_REASON);
        let observation = meerai_core::ToolObservation::refused(reason);
        assert_eq!(
            observation.render(),
            "Refused: plan mode is read-only".to_string()
        );
    }

    #[test]
    fn grants_allow_repeated_checks() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![rule(
            ActionSelector::Action(PermissionAction::Shell),
            "rm",
            Effect::Ask,
        )]);
        let target = check(PermissionAction::Shell, "rm", EffectClass::Execute);

        assert_eq!(engine.decide(&target), Decision::Ask);

        engine.record_grant(Grant {
            action: PermissionAction::Shell,
            resource: "rm".to_string(),
            scope: GrantScope::Session,
        });

        assert_eq!(engine.decide(&target), Decision::Allow);
        assert_eq!(engine.grants().len(), 1);
    }

    #[test]
    fn literal_grants_do_not_expand_wildcards() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![rule(
            read_any(),
            "*",
            Effect::Ask,
        )]);
        engine.record_grant(Grant {
            action: PermissionAction::Read,
            resource: "*".to_string(),
            scope: GrantScope::Session,
        });
        engine.record_grant(Grant {
            action: PermissionAction::Read,
            resource: "src/*".to_string(),
            scope: GrantScope::Session,
        });

        assert_eq!(
            engine.decide(&check(PermissionAction::Read, "src/*", EffectClass::Read)),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/other.rs",
                EffectClass::Read
            )),
            Decision::Ask
        );
        assert_eq!(
            engine.decide(&check(PermissionAction::Read, "a", EffectClass::Read)),
            Decision::Ask
        );
    }

    #[test]
    fn session_grants_are_literal_and_do_not_override_deny_rules() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![
            rule(read_any(), "src/**", Effect::Ask),
            rule(read_any(), "src/secrets.txt", Effect::Deny),
        ]);
        for resource in ["src/*", "src/secrets.txt"] {
            engine.record_grant(Grant {
                action: PermissionAction::Read,
                resource: resource.to_string(),
                scope: GrantScope::Session,
            });
        }

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/secrets.txt",
                EffectClass::Read
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/other.rs",
                EffectClass::Read
            )),
            Decision::Ask
        );
    }

    #[test]
    fn grants_match_exact_paths_and_clear_by_scope() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![rule(
            read_any(),
            "*",
            Effect::Ask,
        )]);
        engine.record_grant(Grant {
            action: PermissionAction::Read,
            resource: "src/nested/main.rs".to_string(),
            scope: GrantScope::Turn,
        });
        engine.record_grant(Grant {
            action: PermissionAction::Read,
            resource: "docs/guide.md".to_string(),
            scope: GrantScope::Session,
        });

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/nested/main.rs",
                EffectClass::Read
            )),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "docs/guide.md",
                EffectClass::Read
            )),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "README.md",
                EffectClass::Read
            )),
            Decision::Ask
        );

        engine.clear_scoped_grants(GrantScope::Turn);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/nested/main.rs",
                EffectClass::Read
            )),
            Decision::Ask
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "docs/guide.md",
                EffectClass::Read
            )),
            Decision::Allow
        );

        engine.clear_scoped_grants(GrantScope::Session);
        assert!(engine.grants().is_empty());
    }

    #[test]
    fn literal_basename_grants_match_at_any_depth() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![rule(
            read_any(),
            "*",
            Effect::Ask,
        )]);
        engine.record_grant(Grant {
            action: PermissionAction::Read,
            resource: ".env".to_string(),
            scope: GrantScope::Session,
        });
        engine.record_grant(Grant {
            action: PermissionAction::Read,
            resource: ".env.local".to_string(),
            scope: GrantScope::Session,
        });

        assert_eq!(
            engine.decide(&check(PermissionAction::Read, ".env", EffectClass::Read)),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "a/b/c/.env.local",
                EffectClass::Read
            )),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "README.md",
                EffectClass::Read
            )),
            Decision::Ask
        );
    }

    #[test]
    fn grants_are_scoped() {
        let engine = PolicyEngine::new(ApprovalMode::Ask);
        engine.record_grant(Grant {
            action: PermissionAction::Read,
            resource: "a".to_string(),
            scope: GrantScope::Turn,
        });
        engine.record_grant(Grant {
            action: PermissionAction::Read,
            resource: "b".to_string(),
            scope: GrantScope::Session,
        });

        engine.clear_scoped_grants(GrantScope::Turn);

        let grants = engine.grants();
        assert_eq!(grants.len(), 1);
        assert_eq!(grants[0].resource, "b");
    }

    #[test]
    fn grants_escape_glob_metacharacters() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![rule(
            read_any(),
            "*",
            Effect::Ask,
        )]);
        engine.record_grant(Grant {
            action: PermissionAction::Read,
            resource: "src/[".to_string(),
            scope: GrantScope::Session,
        });

        assert!(engine.warnings().is_empty());
        assert_eq!(engine.grants().len(), 1);
        assert_eq!(
            engine.decide(&check(PermissionAction::Read, "src/[", EffectClass::Read)),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(PermissionAction::Read, "src/a", EffectClass::Read)),
            Decision::Ask
        );
    }

    #[test]
    fn builder_skips_invalid_globs_with_warnings() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![
            rule(read_any(), "*", Effect::Allow),
            rule(read_any(), "src/[", Effect::Deny),
        ]);

        assert_eq!(engine.warnings().len(), 1);
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/main.rs",
                EffectClass::Read
            )),
            Decision::Allow
        );
    }

    #[test]
    fn from_yaml_builds_ordered_rules() {
        let permissions: serde_yaml::Value = serde_yaml::from_str(
            r#"
- { action: read, resource: "*", effect: allow }
- { action: read, resource: "secrets.txt", effect: deny }
- { action: shell, resource: "rm", effect: deny }
- { action: webfetch, resource: "*", effect: ask }
"#,
        )
        .unwrap();

        let engine = PolicyEngine::from_yaml(ApprovalMode::Ask, &permissions).unwrap();

        assert_eq!(
            engine.decide(&check(PermissionAction::Read, "main.rs", EffectClass::Read)),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "secrets.txt",
                EffectClass::Read
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(PermissionAction::Shell, "rm", EffectClass::Execute)),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::WebFetch,
                "url",
                EffectClass::External
            )),
            Decision::Ask
        );
    }

    #[test]
    fn from_yaml_rejects_unknown_actions() {
        let permissions: serde_yaml::Value = serde_yaml::from_str(
            r#"
- { action: teleport, resource: "*", effect: allow }
"#,
        )
        .unwrap();

        let error = PolicyEngine::from_yaml(ApprovalMode::Ask, &permissions).unwrap_err();
        assert!(error.to_string().contains("unknown permission action"));
    }

    #[test]
    fn from_yaml_rejects_unknown_effects() {
        let permissions: serde_yaml::Value = serde_yaml::from_str(
            r#"
- { action: read, resource: "*", effect: maybe }
"#,
        )
        .unwrap();

        let error = PolicyEngine::from_yaml(ApprovalMode::Ask, &permissions).unwrap_err();
        assert!(error.to_string().contains("unknown variant"));
    }

    #[test]
    fn from_yaml_rejects_invalid_globs() {
        let permissions: serde_yaml::Value = serde_yaml::from_str(
            r#"
- { action: read, resource: "src/[", effect: deny }
"#,
        )
        .unwrap();

        let error = PolicyEngine::from_yaml(ApprovalMode::Ask, &permissions).unwrap_err();
        assert!(error.to_string().contains("invalid glob pattern"));
    }

    #[test]
    fn from_yaml_rejects_wrong_shape() {
        let permissions: serde_yaml::Value = serde_yaml::from_str(
            r#"
read:
  resource: "*"
  effect: allow
"#,
        )
        .unwrap();

        assert!(PolicyEngine::from_yaml(ApprovalMode::Ask, &permissions).is_err());
    }

    #[test]
    fn rules_from_yaml_composes_engines() {
        let config: serde_yaml::Value = serde_yaml::from_str(SPEC_EXAMPLE).unwrap();
        let rules = rules_from_yaml(&config["permissions"]).unwrap();
        assert_eq!(rules.len(), 6);

        let ask = PolicyEngine::new(ApprovalMode::Ask).with_rules(rules.clone());
        let plan = PolicyEngine::new(ApprovalMode::Plan).with_rules(rules);

        assert_eq!(
            ask.decide(&check(
                PermissionAction::Shell,
                "cargo test",
                EffectClass::Execute
            )),
            Decision::Allow
        );
        assert_eq!(
            plan.decide(&check(
                PermissionAction::Shell,
                "cargo test",
                EffectClass::Execute
            )),
            plan_deny()
        );
        assert_eq!(
            plan.decide(&check(
                PermissionAction::Edit,
                "src/main.rs",
                EffectClass::Write
            )),
            plan_deny()
        );
        assert_eq!(
            plan.decide(&check(
                PermissionAction::Read,
                "src/main.rs",
                EffectClass::Read
            )),
            Decision::Allow
        );
        assert_eq!(
            plan.decide(&check(PermissionAction::Read, ".env", EffectClass::Read)),
            deny()
        );
    }

    #[test]
    fn plan_mode_denies_writes_despite_allow_rules() {
        let engine = PolicyEngine::new(ApprovalMode::Plan).with_rules(vec![
            rule(ActionSelector::Any, "*", Effect::Allow),
            rule(read_any(), "secrets.txt", Effect::Deny),
            rule(read_any(), "docs/**", Effect::Ask),
        ]);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Edit,
                "src/main.rs",
                EffectClass::Write
            )),
            plan_deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Shell,
                "cargo test",
                EffectClass::Execute
            )),
            plan_deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::WebFetch,
                "https://x.test",
                EffectClass::External
            )),
            plan_deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/main.rs",
                EffectClass::Read
            )),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "secrets.txt",
                EffectClass::Read
            )),
            deny()
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "docs/guide.md",
                EffectClass::Read
            )),
            Decision::Ask
        );
    }

    #[test]
    fn approval_preview_records_action_and_resource() {
        let preview = approval_preview_for(&check(
            PermissionAction::Shell,
            "git push origin main",
            EffectClass::Execute,
        ));

        assert_eq!(preview.title, "shell: git push origin main");
        assert!(preview.detail.contains("code-test"));
        assert!(preview.detail.contains("execute"));
        assert!(preview.detail.contains("git push origin main"));
    }

    #[test]
    fn approval_preview_truncates_long_titles() {
        let resource = "x".repeat(500);
        let preview = approval_preview_for(&check(
            PermissionAction::Shell,
            &resource,
            EffectClass::Execute,
        ));

        assert_eq!(preview.title.chars().count(), 200);
        assert!(preview.title.starts_with("shell: x"));
        assert!(preview.title.ends_with('…'));
        assert!(preview.detail.contains(&resource));
    }

    #[test]
    fn action_selector_string_contract() {
        let any: ActionSelector = serde_yaml::from_str("\"*\"").unwrap();
        assert_eq!(any, ActionSelector::Any);
        assert_eq!(String::from(any), "*");

        let fetch: ActionSelector = serde_yaml::from_str("\"webfetch\"").unwrap();
        assert_eq!(fetch, ActionSelector::Action(PermissionAction::WebFetch));
        assert_eq!(String::from(fetch), "webfetch");

        let external: ActionSelector = serde_yaml::from_str("\"external_directory\"").unwrap();
        assert_eq!(
            external,
            ActionSelector::Action(PermissionAction::ExternalDirectory)
        );
        assert_eq!(String::from(external), "external_directory");

        assert!(serde_yaml::from_str::<ActionSelector>("\"bogus\"").is_err());
    }

    #[test]
    fn default_sensitive_rules_deny_reads_and_edits_in_ask_and_auto() {
        let sensitive_paths = [
            ".env",
            "config/.env.local",
            "prod.env",
            ".envrc",
            "private.pem",
            "certs/server.key",
            "cert.p12",
            "cert.pfx",
            "store.jks",
            "app.keystore",
            "id_rsa",
            "id_dsa",
            "id_ecdsa",
            ".ssh/id_ed25519",
            ".netrc",
            "_netrc",
            ".npmrc",
            ".pypirc",
            "auth.json",
            "credentials.json",
            ".aws/credentials",
            "/home/user/.aws/credentials",
            ".docker/config.json",
            ".kube/config",
            "secrets.json",
            "secrets.yml",
            "app-secret.yaml",
            "secret.toml",
            "secrets.txt",
            "credentials.yml",
            "db-credential.yaml",
            "credentials.toml",
        ];

        for mode in [ApprovalMode::Ask, ApprovalMode::Auto] {
            let engine = PolicyEngine::new(mode);
            assert!(engine.rules().is_empty());
            assert!(engine.warnings().is_empty());

            for path in sensitive_paths {
                assert_eq!(
                    engine.decide(&check(PermissionAction::Read, path, EffectClass::Read)),
                    deny(),
                    "mode {mode:?} read {path}"
                );
                assert_eq!(
                    engine.decide(&check(PermissionAction::Edit, path, EffectClass::Write)),
                    deny(),
                    "mode {mode:?} edit {path}"
                );
            }
        }
    }

    #[test]
    fn default_sensitive_rules_allow_source_files_and_env_example_read() {
        let allowed_reads = [
            "src/secrets.rs",
            "src/credentials.rs",
            ".env.example",
            "config/.env.example",
            "src/auth.rs",
        ];

        for mode in [ApprovalMode::Plan, ApprovalMode::Ask, ApprovalMode::Auto] {
            let engine = PolicyEngine::new(mode);
            for path in allowed_reads {
                assert_eq!(
                    engine.decide(&check(PermissionAction::Read, path, EffectClass::Read)),
                    Decision::Allow,
                    "mode {mode:?} read {path}"
                );
            }
        }
    }

    #[test]
    fn explicit_user_rule_can_override_default_sensitive_rules() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![rule(
            read_any(),
            ".env",
            Effect::Allow,
        )]);

        assert_eq!(
            engine.decide(&check(PermissionAction::Read, ".env", EffectClass::Read)),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(PermissionAction::Edit, ".env", EffectClass::Write)),
            deny()
        );
        assert_eq!(engine.rules().len(), 1);
    }

    #[test]
    fn default_sensitive_rules_can_be_disabled() {
        let engine = PolicyEngine::new(ApprovalMode::Ask).with_default_sensitive_rules(false);
        assert_eq!(
            engine.decide(&check(PermissionAction::Read, ".env", EffectClass::Read)),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(PermissionAction::Edit, ".env", EffectClass::Write)),
            Decision::Ask
        );
    }

    #[test]
    fn tool_rules_and_capability_allows_respect_plan_sensitive_and_mcp_boundaries() {
        let engine = PolicyEngine::new(ApprovalMode::Ask)
            .with_rules(vec![rule(
                ActionSelector::Action(PermissionAction::Mcp),
                "blocked/*",
                Effect::Deny,
            )])
            .with_capability_allows(vec![
                rule(
                    ActionSelector::Action(PermissionAction::Mcp),
                    "github/*",
                    Effect::Allow,
                ),
                rule(
                    ActionSelector::Action(PermissionAction::Mcp),
                    "blocked/*",
                    Effect::Allow,
                ),
            ])
            .with_tool_rules(vec![
                ToolPermissionRule {
                    pattern: "code-bash".into(),
                    effect: Effect::Deny,
                },
                ToolPermissionRule {
                    pattern: "code-edit_file".into(),
                    effect: Effect::Allow,
                },
                ToolPermissionRule {
                    pattern: "mcp__*".into(),
                    effect: Effect::Allow,
                },
            ]);

        let bash_check = PermissionCheck {
            action: PermissionAction::Shell,
            resource: "git status".into(),
            effect: EffectClass::Execute,
            tool_name: "code-bash".into(),
        };
        assert_eq!(engine.decide(&bash_check), deny());
        assert_eq!(engine.matched_effect(&bash_check), Some(Effect::Deny));

        let edit_src = PermissionCheck {
            action: PermissionAction::Edit,
            resource: "src/lib.rs".into(),
            effect: EffectClass::Write,
            tool_name: "code-edit_file".into(),
        };
        assert_eq!(engine.decide(&edit_src), Decision::Allow);

        let edit_env = PermissionCheck {
            action: PermissionAction::Edit,
            resource: ".env".into(),
            effect: EffectClass::Write,
            tool_name: "code-edit_file".into(),
        };
        assert_eq!(engine.decide(&edit_env), deny());

        let mcp_allowed = PermissionCheck {
            action: PermissionAction::Mcp,
            resource: "github/list_issues".into(),
            effect: EffectClass::External,
            tool_name: "mcp__github__list_issues".into(),
        };
        assert_eq!(engine.decide(&mcp_allowed), Decision::Allow);

        let mcp_denied_by_user = PermissionCheck {
            action: PermissionAction::Mcp,
            resource: "blocked/op".into(),
            effect: EffectClass::External,
            tool_name: "mcp__blocked__op".into(),
        };
        assert_eq!(engine.decide(&mcp_denied_by_user), deny());

        let mcp_other = PermissionCheck {
            action: PermissionAction::Mcp,
            resource: "slack/post".into(),
            effect: EffectClass::External,
            tool_name: "mcp__slack__post".into(),
        };
        assert_eq!(engine.decide(&mcp_other), Decision::Ask);

        let plan_engine = PolicyEngine::new(ApprovalMode::Plan)
            .with_capability_allows(vec![rule(
                ActionSelector::Action(PermissionAction::Mcp),
                "github/*",
                Effect::Allow,
            )])
            .with_tool_rules(vec![ToolPermissionRule {
                pattern: "code-edit_file".into(),
                effect: Effect::Allow,
            }]);
        assert!(matches!(
            plan_engine.decide(&edit_src),
            Decision::Deny { .. }
        ));
        assert!(matches!(
            plan_engine.decide(&mcp_allowed),
            Decision::Deny { .. }
        ));
    }

    #[test]
    fn dir_rules_enforce_read_write_and_block_traversal() {
        let engine = PolicyEngine::new(ApprovalMode::Auto)
            .with_workspace_root("/tmp/meerai-dir-test")
            .with_dir_rules(vec![
                DirPermissionRule {
                    path: PathBuf::from("/tmp/meerai-dir-test"),
                    level: DirAccessLevel::Read,
                },
                DirPermissionRule {
                    path: PathBuf::from("/tmp/meerai-dir-test/docs"),
                    level: DirAccessLevel::ReadWrite,
                },
                DirPermissionRule {
                    path: PathBuf::from("/tmp/meerai-dir-test/docs/private"),
                    level: DirAccessLevel::None,
                },
            ]);

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                "src/main.rs",
                EffectClass::Read
            )),
            Decision::Allow
        );
        assert!(matches!(
            engine.decide(&check(
                PermissionAction::Edit,
                "src/main.rs",
                EffectClass::Write
            )),
            Decision::Deny { .. }
        ));
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Edit,
                "docs/guide.md",
                EffectClass::Write
            )),
            Decision::Allow
        );
        assert!(matches!(
            engine.decide(&check(
                PermissionAction::Read,
                "docs/private/notes.md",
                EffectClass::Read
            )),
            Decision::Deny { .. }
        ));
        assert!(matches!(
            engine.decide(&check(
                PermissionAction::Edit,
                "docs/../src/main.rs",
                EffectClass::Write
            )),
            Decision::Deny { .. }
        ));
    }

    #[cfg(unix)]
    #[test]
    fn dir_rules_block_symlink_escape_from_writable_dir() {
        let base = std::env::temp_dir().join(format!("meerai-symlink-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let ws = base.join("ws");
        let writable = ws.join("out");
        let forbidden = ws.join("secret");
        std::fs::create_dir_all(&writable).unwrap();
        std::fs::create_dir_all(&forbidden).unwrap();
        std::fs::write(forbidden.join("token.txt"), "topsecret").unwrap();
        std::os::unix::fs::symlink(&forbidden, writable.join("link")).unwrap();

        let engine = PolicyEngine::new(ApprovalMode::Auto)
            .with_workspace_root(&ws)
            .with_dir_rules(vec![
                DirPermissionRule {
                    path: writable.clone(),
                    level: DirAccessLevel::ReadWrite,
                },
                DirPermissionRule {
                    path: forbidden.clone(),
                    level: DirAccessLevel::None,
                },
            ]);
        assert!(matches!(
            engine.decide(&check(
                PermissionAction::Read,
                "out/link/token.txt",
                EffectClass::Read
            )),
            Decision::Deny { .. }
        ));
        assert!(matches!(
            engine.decide(&check(
                PermissionAction::Edit,
                "out/link/../secret/token.txt",
                EffectClass::Write
            )),
            Decision::Deny { .. }
        ));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn session_artifact_owner_protects_other_sessions_in_auto_mode() {
        let base =
            std::env::temp_dir().join(format!("meerai_artifact_owner_test_{}", std::process::id()));
        let ws = base.join("ws");
        std::fs::create_dir_all(ws.join(".meerai/artifacts/ses-a")).unwrap();
        std::fs::create_dir_all(ws.join(".meerai/artifacts/ses-b")).unwrap();
        let engine = PolicyEngine::new(ApprovalMode::Auto)
            .with_workspace_root(&ws)
            .with_session_artifact_owner("ses-a");

        assert_eq!(
            engine.decide(&check(
                PermissionAction::Edit,
                ".meerai/artifacts/ses-a/plan.md",
                EffectClass::Write
            )),
            Decision::Allow
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Edit,
                ".meerai/artifacts/ses-b/plan.md",
                EffectClass::Write
            )),
            Decision::Ask
        );
        assert_eq!(
            engine.matched_effect(&check(
                PermissionAction::Edit,
                ".meerai/artifacts/ses-b/plan.md",
                EffectClass::Write
            )),
            Some(Effect::Ask)
        );
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Read,
                ".meerai/artifacts/ses-b/plan.md",
                EffectClass::Read
            )),
            Decision::Allow
        );

        engine.record_grant(Grant {
            action: PermissionAction::Edit,
            resource: ".meerai/artifacts/ses-b/plan.md".to_string(),
            scope: GrantScope::Turn,
        });
        assert_eq!(
            engine.decide(&check(
                PermissionAction::Edit,
                ".meerai/artifacts/ses-b/plan.md",
                EffectClass::Write
            )),
            Decision::Allow
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn extra_read_roots_apply_only_to_read_and_external_directory_ignores_wildcard_action() {
        let ws = Path::new("/tmp/ws");
        let ro = PathBuf::from("/tmp/ro");
        let rw = PathBuf::from("/tmp/rw");
        let engine = PolicyEngine::new(ApprovalMode::Ask)
            .with_workspace_root(ws)
            .with_extra_read_roots(vec![ro.clone()])
            .with_extra_workspace_roots(vec![rw.clone()])
            .with_rules(vec![
                PermissionRule {
                    action: ActionSelector::Any,
                    resource: "*".to_string(),
                    effect: Effect::Allow,
                },
                PermissionRule {
                    action: ActionSelector::Action(PermissionAction::ExternalDirectory),
                    resource: "/tmp/denied/**".to_string(),
                    effect: Effect::Deny,
                },
                PermissionRule {
                    action: ActionSelector::Action(PermissionAction::ExternalDirectory),
                    resource: "/tmp/allowed/**".to_string(),
                    effect: Effect::Allow,
                },
            ]);

        let read_roots = engine.workspace_roots_for(PermissionAction::Read);
        assert!(read_roots.contains(&ws));
        assert!(read_roots.contains(&ro.as_path()));
        assert!(read_roots.contains(&rw.as_path()));

        let edit_roots = engine.workspace_roots_for(PermissionAction::Edit);
        assert!(edit_roots.contains(&ws));
        assert!(!edit_roots.contains(&ro.as_path()));
        assert!(edit_roots.contains(&rw.as_path()));

        assert_eq!(
            engine.external_directory_effect(Path::new("/tmp/other/file.rs")),
            None
        );
        assert_eq!(
            engine.external_directory_effect(Path::new("/tmp/denied/secret.txt")),
            Some(Effect::Deny)
        );
        assert_eq!(
            engine.external_directory_effect(Path::new("/tmp/allowed/note.md")),
            Some(Effect::Allow)
        );
    }
}
