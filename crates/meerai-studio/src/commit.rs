use std::collections::HashSet;
use std::path::PathBuf;

use meerai_host::WorkspaceGitCommitReport;
use meerai_studio_core::kernel::{STUDIO_PLAN_REL_PATH, STUDIO_REVIEWS_REL_PATH};

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudioCommitRule {
    RequireScope,
    RequireScopeAndTicket,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudioCommitType {
    Feat,
    Fix,
    Refactor,
    Docs,
    Chore,
    Test,
    Perf,
    Style,
    Build,
    Ci,
}

impl StudioCommitType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Feat => "feat",
            Self::Fix => "fix",
            Self::Refactor => "refactor",
            Self::Docs => "docs",
            Self::Chore => "chore",
            Self::Test => "test",
            Self::Perf => "perf",
            Self::Style => "style",
            Self::Build => "build",
            Self::Ci => "ci",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "feat" => Some(Self::Feat),
            "fix" => Some(Self::Fix),
            "refactor" => Some(Self::Refactor),
            "docs" => Some(Self::Docs),
            "chore" => Some(Self::Chore),
            "test" => Some(Self::Test),
            "perf" => Some(Self::Perf),
            "style" => Some(Self::Style),
            "build" => Some(Self::Build),
            "ci" => Some(Self::Ci),
            _ => None,
        }
    }
}

fn collapse_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sanitize_scope(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/'))
        .collect();
    let trimmed = cleaned.trim_matches(|c| matches!(c, '-' | '_' | '/'));
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn normalize_ticket_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_ascii_uppercase();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn normalize_description(raw: &str, preserve_case: bool) -> String {
    let collapsed = collapse_whitespace(raw);
    let stripped = collapsed.trim_end_matches('.').trim();
    if stripped.is_empty() {
        return "update project files".to_string();
    }
    if preserve_case {
        return stripped.to_string();
    }
    let first_word = stripped.split_whitespace().next().unwrap_or("");
    let is_acronym_or_upper = first_word.len() > 1
        && first_word
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .all(|c| c.is_ascii_uppercase())
        && first_word.chars().any(|c| c.is_ascii_alphabetic());
    let has_internal_upper = first_word.chars().skip(1).any(|c| c.is_ascii_uppercase());
    if is_acronym_or_upper || has_internal_upper {
        return stripped.to_string();
    }
    let mut chars = stripped.chars();
    match chars.next() {
        Some(first) if first.is_ascii_uppercase() => {
            format!("{}{}", first.to_ascii_lowercase(), chars.as_str())
        }
        _ => stripped.to_string(),
    }
}

pub fn format_semantic_commit(
    commit_type: StudioCommitType,
    scope: Option<&str>,
    description: &str,
    ticket_key: Option<&str>,
) -> String {
    let mut desc = normalize_description(description, false);
    let normalized_ticket = ticket_key.and_then(normalize_ticket_key);
    let suffix = normalized_ticket.as_deref().map(|key| format!("({key})"));
    if let Some(ref suf) = suffix
        && desc.to_ascii_uppercase().ends_with(suf)
    {
        let trim_len = desc.len() - suf.len();
        desc = desc[..trim_len].trim().to_string();
    }
    let header = match scope.and_then(sanitize_scope) {
        Some(clean_scope) => format!("{}({clean_scope}): {desc}", commit_type.as_str()),
        None => format!("{}: {desc}", commit_type.as_str()),
    };
    match suffix {
        Some(suf) => format!("{header} {suf}"),
        None => header,
    }
}

fn strip_leading_ticket_key<'a>(title: &'a str, issue_key: &str) -> &'a str {
    let trimmed = title.trim();
    let key = issue_key.trim();
    if key.is_empty() {
        return trimmed;
    }
    let upper = trimmed.to_ascii_uppercase();
    let key_upper = key.to_ascii_uppercase();
    let bracketed = format!("[{key_upper}]");
    if upper.starts_with(&bracketed) {
        return trimmed[bracketed.len()..].trim();
    }
    if upper.starts_with(&key_upper) {
        let rest = &trimmed[key.len()..];
        if let Some(after) = rest.strip_prefix(':') {
            return after.trim();
        }
        if let Some(after) = rest.strip_prefix(" -") {
            return after.trim();
        }
        if let Some(after) = rest.strip_prefix('-')
            && after.starts_with(' ')
        {
            return after.trim();
        }
    }
    trimmed
}

fn parse_conventional_prefix(raw: &str) -> Option<(StudioCommitType, Option<&str>, &str)> {
    let (prefix, rest) = raw.split_once(':')?;
    let desc = rest.trim();
    if desc.is_empty() {
        return None;
    }
    if let Some((type_part, scope_part)) = prefix.split_once('(') {
        let scope = scope_part.strip_suffix(')')?;
        let commit_type = StudioCommitType::parse(type_part)?;
        if scope.trim().is_empty() {
            return None;
        }
        return Some((commit_type, Some(scope.trim()), desc));
    }
    let commit_type = StudioCommitType::parse(prefix)?;
    Some((commit_type, None, desc))
}

fn infer_commit_type(title: &str) -> StudioCommitType {
    let lower = title.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return StudioCommitType::Feat;
    }
    let matches_any = |candidates: &[&str]| words.iter().any(|w| candidates.contains(w));
    if matches_any(&[
        "fix", "bug", "hotfix", "patch", "repair", "crash", "broken", "resolve",
    ]) {
        StudioCommitType::Fix
    } else if matches_any(&[
        "refactor",
        "clean",
        "cleanup",
        "rename",
        "simplify",
        "extract",
        "reorganize",
    ]) {
        StudioCommitType::Refactor
    } else if matches_any(&["doc", "docs", "readme", "guide"]) {
        StudioCommitType::Docs
    } else if matches_any(&["test", "tests", "spec", "coverage"]) {
        StudioCommitType::Test
    } else if matches_any(&["perf", "optimize", "benchmark", "speed"]) {
        StudioCommitType::Perf
    } else if matches_any(&["style", "format", "lint"]) {
        StudioCommitType::Style
    } else if matches_any(&["build", "bundle", "vite", "deps", "package"]) {
        StudioCommitType::Build
    } else if matches_any(&["ci", "workflow", "actions"]) {
        StudioCommitType::Ci
    } else if matches_any(&[
        "chore",
        "config",
        "gitignore",
        "migrate",
        "setup",
        "scaffold",
        "tooling",
    ]) {
        StudioCommitType::Chore
    } else {
        StudioCommitType::Feat
    }
}

fn path_scope(rel_path: &str) -> Option<&str> {
    let normalized = rel_path.trim().replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    let joined = parts.join("/");
    if joined == STUDIO_PLAN_REL_PATH
        || joined == STUDIO_REVIEWS_REL_PATH
        || crate::history::is_history_rel_path(&joined)
    {
        return None;
    }
    match parts[0] {
        "src" | "assets" if parts.len() >= 3 => {
            let sub = rel_path.split('/').filter(|s| !s.is_empty()).nth(1)?;
            Some(sub)
        }
        "src" => Some("src"),
        "assets" => Some("assets"),
        "docs" => Some("docs"),
        "studio" => Some("studio"),
        _ => None,
    }
}

fn infer_scope_from_paths(touched_paths: &[String]) -> Option<String> {
    let mut scope: Option<String> = None;
    for path in touched_paths {
        let normalized = path.trim().replace('\\', "/");
        if normalized == STUDIO_PLAN_REL_PATH
            || normalized == STUDIO_REVIEWS_REL_PATH
            || crate::history::is_history_rel_path(&normalized)
        {
            continue;
        }
        let next = path_scope(&normalized).and_then(sanitize_scope)?;
        match &scope {
            None => scope = Some(next),
            Some(existing) if existing == &next => {}
            Some(_) => return None,
        }
    }
    scope
}

pub fn validate_commit_message(message: &str, rule: StudioCommitRule) -> Result<(), StudioError> {
    let summary = message.lines().next().unwrap_or("").trim();
    let Some((_commit_type, Some(scope), desc)) = parse_conventional_prefix(summary) else {
        return Err(StudioError::InvalidInput(
            "commit message must follow Conventional Commits with a scope: <type>(<scope>): <description> (<TICKET>)"
                .to_string(),
        ));
    };
    let Some(clean_scope) = sanitize_scope(scope) else {
        return Err(StudioError::InvalidInput(
            "commit scope must not be empty".to_string(),
        ));
    };
    if clean_scope != scope.trim().to_ascii_lowercase() {
        return Err(StudioError::InvalidInput(
            "commit scope may contain only letters, digits, '-', '_', or '/'".to_string(),
        ));
    }
    let desc_trimmed = desc.trim();
    if desc_trimmed.is_empty() {
        return Err(StudioError::InvalidInput(
            "commit description must not be empty".to_string(),
        ));
    }
    if rule == StudioCommitRule::RequireScopeAndTicket {
        let keys = meerai_host::extract_ticket_keys_from_message(message);
        if keys.is_empty() {
            return Err(StudioError::InvalidInput(
                "commit message must include a ticket key (for example: feat(rules): add mortar tower (PRO-1))"
                    .to_string(),
            ));
        }
        let mut without_keys = desc_trimmed.to_string();
        for key in &keys {
            without_keys = without_keys
                .replace(&format!("({key})"), "")
                .replace(&format!("[{key}]"), "")
                .replace(
                    &format!("({key_lower})", key_lower = key.to_ascii_lowercase()),
                    "",
                )
                .replace(
                    &format!("[{key_lower}]", key_lower = key.to_ascii_lowercase()),
                    "",
                );
        }
        if without_keys.trim().is_empty() {
            return Err(StudioError::InvalidInput(
                "commit description must not be empty".to_string(),
            ));
        }
    }
    Ok(())
}

pub fn format_ticket_commit(issue_key: &str, title: &str, touched_paths: &[String]) -> String {
    let stripped = strip_leading_ticket_key(title, issue_key);
    let ticket = normalize_ticket_key(issue_key);
    if let Some((commit_type, scope, desc)) = parse_conventional_prefix(stripped) {
        let effective_scope = scope
            .map(ToOwned::to_owned)
            .or_else(|| infer_scope_from_paths(touched_paths))
            .unwrap_or_else(|| "project".to_string());
        return format_semantic_commit(
            commit_type,
            Some(effective_scope.as_str()),
            desc,
            ticket.as_deref(),
        );
    }
    let commit_type = infer_commit_type(stripped);
    let scope = infer_scope_from_paths(touched_paths).unwrap_or_else(|| "project".to_string());
    format_semantic_commit(
        commit_type,
        Some(scope.as_str()),
        stripped,
        ticket.as_deref(),
    )
}

impl StudioEngine {
    pub fn auto_commit_studio_files(
        &self,
        project_id: &str,
        commit_type: StudioCommitType,
        scope: &str,
        description: &str,
        rel_paths: &[String],
    ) -> Option<WorkspaceGitCommitReport> {
        if rel_paths.is_empty() {
            return None;
        }
        let enabled = self
            .get_project_automation_policy(project_id)
            .ok()
            .is_some_and(|policy| policy.auto_commit);
        if !enabled {
            return None;
        }
        let project = self.get_project(project_id).ok()?;
        let root = PathBuf::from(&project.root_path);
        if !root.join(".git").exists() {
            return None;
        }
        let mut seen = HashSet::new();
        let mut unique_paths = Vec::with_capacity(rel_paths.len());
        for raw in rel_paths {
            let trimmed = raw.trim().replace('\\', "/");
            if !trimmed.is_empty() && seen.insert(trimmed.clone()) {
                unique_paths.push(trimmed);
            }
        }
        if unique_paths.is_empty() {
            return None;
        }
        let subject = format_semantic_commit(commit_type, Some(scope), description, None);
        if validate_commit_message(&subject, StudioCommitRule::RequireScope).is_err() {
            return None;
        }
        match meerai_host::commit_workspace_changes(&root, &subject, Some(&unique_paths), None) {
            Ok(Some(report)) => {
                self.emit(StudioEvent::WorkspaceChanged {
                    project_id: project.id,
                    paths: unique_paths,
                });
                Some(report)
            }
            Ok(None) | Err(_) => None,
        }
    }
}
