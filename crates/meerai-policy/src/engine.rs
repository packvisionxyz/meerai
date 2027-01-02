use std::path::{Path, PathBuf};
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

use meerai_core::{ApprovalPreview, EffectClass, GrantScope};
use serde::{Deserialize, Serialize};

use crate::matcher::{Candidate, ResourcePattern};
use crate::rule::{ActionSelector, Effect, PermissionAction, PermissionRule};

const DENY_REASON: &str = "denied by permission rule";
const PLAN_READ_ONLY_REASON: &str = "plan mode is read-only";
const APPROVAL_TITLE_LIMIT: usize = 200;

pub use meerai_core::{
    ApprovalMode, approval_mode_badge, approval_mode_label, parse_approval_mode,
};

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
            check.effect.as_str(),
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

pub struct PolicyEngineBuilder {
    mode: ApprovalMode,
    workspace_root: PathBuf,
    default_sensitive_rules: bool,
    extra_roots: Vec<DirPermissionRule>,
    session_artifact_owner: Option<String>,
    rules: Vec<PermissionRule>,
    agent_rules: Vec<PermissionRule>,
    capability_allows: Vec<PermissionRule>,
    tool_rules: Vec<ToolPermissionRule>,
    dir_rules: Vec<DirPermissionRule>,
}

impl PolicyEngineBuilder {
    pub fn new(mode: ApprovalMode) -> Self {
        Self {
            mode,
            workspace_root: PathBuf::from("."),
            default_sensitive_rules: true,
            extra_roots: Vec::new(),
            session_artifact_owner: None,
            rules: Vec::new(),
            agent_rules: Vec::new(),
            capability_allows: Vec::new(),
            tool_rules: Vec::new(),
            dir_rules: Vec::new(),
        }
    }

    pub fn workspace_root(mut self, workspace_root: impl Into<PathBuf>) -> Self {
        self.workspace_root = workspace_root.into();
        self
    }

    pub fn default_sensitive_rules(mut self, enabled: bool) -> Self {
        self.default_sensitive_rules = enabled;
        self
    }

    pub fn session_artifact_owner(mut self, session_id: impl Into<String>) -> Self {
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

    pub fn rules(mut self, rules: Vec<PermissionRule>) -> Self {
        self.rules = rules;
        self
    }

    pub fn agent_rules(mut self, rules: Vec<PermissionRule>) -> Self {
        self.agent_rules = rules;
        self
    }

    pub fn capability_allows(mut self, rules: Vec<PermissionRule>) -> Self {
        self.capability_allows = rules
            .into_iter()
            .filter(|rule| rule.effect == Effect::Allow)
            .collect();
        self
    }

    pub fn tool_rules(mut self, rules: Vec<ToolPermissionRule>) -> Self {
        self.tool_rules = rules;
        self
    }

    pub fn dir_rules(mut self, rules: Vec<DirPermissionRule>) -> Self {
        self.dir_rules = rules;
        self
    }

    pub fn extra_roots(mut self, roots: Vec<DirPermissionRule>) -> Self {
        self.extra_roots = roots;
        self
    }

    pub fn extra_read_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.extra_roots
            .retain(|entry| entry.level != DirAccessLevel::Read);
        self.extra_roots
            .extend(roots.into_iter().map(|path| DirPermissionRule {
                path,
                level: DirAccessLevel::Read,
            }));
        self
    }

    pub fn extra_workspace_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.extra_roots
            .retain(|entry| entry.level != DirAccessLevel::ReadWrite);
        self.extra_roots
            .extend(roots.into_iter().map(|path| DirPermissionRule {
                path,
                level: DirAccessLevel::ReadWrite,
            }));
        self
    }

    pub fn build(self) -> PolicyEngine {
        let mut engine = PolicyEngine {
            mode: self.mode,
            workspace_root: self.workspace_root,
            extra_roots: self.extra_roots,
            session_artifact_owner: self.session_artifact_owner,
            default_rules: RuleLayer::new(if self.default_sensitive_rules {
                default_sensitive_rules()
            } else {
                Vec::new()
            }),
            rules: RuleLayer::new(self.rules),
            agent_rules: RuleLayer::new(self.agent_rules),
            capability_allows: RuleLayer::new(self.capability_allows),
            tool_rules: RuleLayer::new(self.tool_rules),
            dir_rules: RuleLayer::new(self.dir_rules),
            grants: RwLock::new(Vec::new()),
            warnings: RwLock::new(Vec::new()),
        };
        engine.recompile();
        engine
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
