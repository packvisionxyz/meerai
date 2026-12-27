use std::path::PathBuf;
use std::sync::Arc;

use meerai_common::definitions::{AgentDefinition, DefinitionSource, SkillDefinition};
use meerai_core::text::floor_char_boundary;

use crate::workspace::{WorkspaceQuery, local_workspace};

const MAX_VISIBLE_ITEMS: usize = 50;

pub use meerai_commands::{CommandGroup, CommandSpec as SlashCommand};

pub fn slash_commands_for_tui() -> Vec<&'static SlashCommand> {
    meerai_commands::COMMANDS
        .iter()
        .filter(|spec| spec.clients.has_tui() && spec.alias_of.is_none())
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    SlashCommand,
    Model,
    File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionItemKind {
    Plain,
    File,
    Agent,
    Skill,
}

impl CompletionItemKind {
    pub fn badge(self) -> Option<&'static str> {
        match self {
            CompletionItemKind::Plain => None,
            CompletionItemKind::Agent => Some("agent"),
            CompletionItemKind::Skill => Some("skill"),
            CompletionItemKind::File => Some("file"),
        }
    }

    fn mention_keyword(self) -> Option<&'static str> {
        match self {
            CompletionItemKind::Agent => Some("agent"),
            CompletionItemKind::Skill => Some("skill"),
            CompletionItemKind::Plain | CompletionItemKind::File => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub description: String,
    pub insert_text: String,
    pub item_kind: CompletionItemKind,
    pub search: String,
    pub group: Option<CommandGroup>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ActiveTrigger {
    kind: CompletionKind,
    replace_start: usize,
    replace_end: usize,
    query: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DismissedKey {
    kind: CompletionKind,
    replace_start: usize,
    query: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MentionEntry {
    id: String,
    description: String,
}

#[derive(Debug)]
pub struct CompletionEngine {
    workspace: Arc<dyn WorkspaceQuery>,
    cached_files: Option<Vec<String>>,
    provider_models: Vec<(String, String)>,
    agent_mentions: Vec<MentionEntry>,
    skill_mentions: Vec<MentionEntry>,
    active_kind: Option<CompletionKind>,
    active_query: String,
    replace_range: Option<(usize, usize)>,
    items: Vec<CompletionItem>,
    selected: usize,
    dismissed: Option<DismissedKey>,
}

impl CompletionEngine {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self::with_workspace(local_workspace(workspace_root))
    }

    pub fn with_workspace(workspace: Arc<dyn WorkspaceQuery>) -> Self {
        Self {
            workspace,
            cached_files: None,
            provider_models: Vec::new(),
            agent_mentions: Vec::new(),
            skill_mentions: Vec::new(),
            active_kind: None,
            active_query: String::new(),
            replace_range: None,
            items: Vec::new(),
            selected: 0,
            dismissed: None,
        }
    }

    pub fn sync_models(&mut self, models: &[String], active_provider: &str) {
        self.provider_models = models
            .iter()
            .map(|model_id| (model_id.clone(), active_provider.to_string()))
            .collect();
    }

    pub fn set_definitions(&mut self, agents: &[AgentDefinition], skills: &[SkillDefinition]) {
        self.agent_mentions = agents
            .iter()
            .map(|agent| MentionEntry {
                id: agent.id.clone(),
                description: mention_description(&agent.source, agent.description.as_deref()),
            })
            .collect();
        self.skill_mentions = skills
            .iter()
            .map(|skill| MentionEntry {
                id: skill.id.clone(),
                description: mention_description(&skill.source, skill.description.as_deref()),
            })
            .collect();
    }

    pub fn is_active(&self) -> bool {
        self.active_kind.is_some() && !self.items.is_empty()
    }

    pub fn kind(&self) -> Option<CompletionKind> {
        self.active_kind
    }

    pub fn items(&self) -> &[CompletionItem] {
        &self.items
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn selected_is_noop(&self, input: &str) -> bool {
        let Some(item) = self.items.get(self.selected) else {
            return false;
        };
        let Some((start, end)) = self.replace_range else {
            return false;
        };
        let start = floor_char_boundary(input, start);
        let end = floor_char_boundary(input, end.max(start));
        input[start..end] == item.insert_text
    }

    pub fn selected_requires_arg(&self) -> bool {
        let Some(item) = self.items.get(self.selected) else {
            return false;
        };
        slash_commands_for_tui()
            .into_iter()
            .find(|spec| spec.name == item.label)
            .is_some_and(|spec| spec.requires_arg())
    }

    pub fn refresh_files(&mut self) {
        self.cached_files = Some(self.workspace.list_files());
    }

    pub fn workspace(&self) -> Arc<dyn WorkspaceQuery> {
        self.workspace.clone()
    }

    pub fn set_workspace(&mut self, workspace: Arc<dyn WorkspaceQuery>) {
        self.workspace = workspace;
        self.cached_files = None;
    }

    pub fn dismiss(&mut self) {
        if let (Some(kind), Some((start, _))) = (self.active_kind, self.replace_range) {
            self.dismissed = Some(DismissedKey {
                kind,
                replace_start: start,
                query: self.active_query.clone(),
            });
        }
        self.clear_popup();
    }

    pub fn reset(&mut self) {
        self.dismissed = None;
        self.clear_popup();
    }

    pub fn select_next(&mut self) {
        if self.items.is_empty() {
            return;
        }
        self.selected = (self.selected + 1) % self.items.len();
    }

    pub fn select_prev(&mut self) {
        if self.items.is_empty() {
            return;
        }
        if self.selected == 0 {
            self.selected = self.items.len() - 1;
        } else {
            self.selected -= 1;
        }
    }

    pub fn set_selected(&mut self, index: usize) {
        if !self.items.is_empty() {
            self.selected = index.min(self.items.len() - 1);
        }
    }

    pub fn update(&mut self, input: &str, cursor: usize) {
        let cursor = floor_char_boundary(input, cursor);
        let Some(trigger) = detect_trigger(input, cursor) else {
            self.dismissed = None;
            self.clear_popup();
            return;
        };

        let dismiss_key = DismissedKey {
            kind: trigger.kind,
            replace_start: trigger.replace_start,
            query: trigger.query.clone(),
        };
        if self.dismissed.as_ref() == Some(&dismiss_key) {
            self.clear_popup();
            return;
        }
        self.dismissed = None;

        let candidates = match trigger.kind {
            CompletionKind::SlashCommand => build_slash_candidates(&trigger.query),
            CompletionKind::Model => build_model_candidates(&self.provider_models, &trigger.query),
            CompletionKind::File => {
                if self.cached_files.is_none() || self.active_kind != Some(CompletionKind::File) {
                    self.refresh_files();
                }
                let files = self.cached_files.as_deref().unwrap_or(&[]);
                build_mention_candidates(
                    &self.agent_mentions,
                    &self.skill_mentions,
                    files,
                    &trigger.query,
                )
            }
        };

        if candidates.is_empty() || is_exact_sole_match(&trigger, &candidates) {
            self.clear_popup();
            return;
        }

        let prev_label = self.items.get(self.selected).map(|item| item.label.clone());
        self.active_kind = Some(trigger.kind);
        self.active_query = trigger.query;
        self.replace_range = Some((trigger.replace_start, trigger.replace_end));
        self.items = candidates;
        self.selected = prev_label
            .and_then(|label| self.items.iter().position(|item| item.label == label))
            .unwrap_or(0);
    }

    pub fn accept(&mut self, input: &str, cursor: usize) -> Option<(String, usize)> {
        if !self.is_active() {
            return None;
        }
        let item = self.items.get(self.selected)?.clone();
        let (start, end) = self.replace_range?;
        let start = floor_char_boundary(input, start);
        let end = floor_char_boundary(input, end.max(start));
        let _ = cursor;

        let mut new_input = String::with_capacity(input.len() + item.insert_text.len());
        new_input.push_str(&input[..start]);
        new_input.push_str(&item.insert_text);
        let rest = &input[end..];
        let new_cursor = if item.insert_text.ends_with(' ') && rest.starts_with(' ') {
            new_input.push_str(&rest[1..]);
            start + item.insert_text.len()
        } else {
            new_input.push_str(rest);
            start + item.insert_text.len()
        };

        self.dismissed = None;
        self.clear_popup();
        Some((new_input, new_cursor))
    }

    fn clear_popup(&mut self) {
        self.active_kind = None;
        self.active_query.clear();
        self.replace_range = None;
        self.items.clear();
        self.selected = 0;
    }
}

fn token_end(input: &str, cursor: usize) -> usize {
    let rest = &input[cursor..];
    match rest.find(char::is_whitespace) {
        Some(offset) => cursor + offset,
        None => input.len(),
    }
}

fn detect_trigger(input: &str, cursor: usize) -> Option<ActiveTrigger> {
    let before = &input[..cursor];

    if let Some(rest) = before.strip_prefix("/model ")
        && !rest.contains(char::is_whitespace)
    {
        let replace_start = "/model ".len();
        return Some(ActiveTrigger {
            kind: CompletionKind::Model,
            replace_start,
            replace_end: token_end(input, cursor),
            query: rest.to_string(),
        });
    }

    if before.starts_with('/') && !before.contains(char::is_whitespace) {
        return Some(ActiveTrigger {
            kind: CompletionKind::SlashCommand,
            replace_start: 0,
            replace_end: token_end(input, cursor),
            query: before[1..].to_string(),
        });
    }

    let token_start = before
        .rfind(char::is_whitespace)
        .and_then(|idx| before[idx..].chars().next().map(|ch| idx + ch.len_utf8()))
        .unwrap_or(0);
    let token = &before[token_start..];
    if let Some(query) = token.strip_prefix('@') {
        return Some(ActiveTrigger {
            kind: CompletionKind::File,
            replace_start: token_start,
            replace_end: token_end(input, cursor),
            query: query.to_string(),
        });
    }

    None
}

fn is_exact_sole_match(trigger: &ActiveTrigger, candidates: &[CompletionItem]) -> bool {
    if candidates.len() != 1 {
        return false;
    }
    let only = &candidates[0];
    match trigger.kind {
        CompletionKind::SlashCommand => {
            let takes_arg = slash_commands_for_tui()
                .into_iter()
                .find(|spec| spec.name == only.label)
                .is_some_and(|spec| spec.takes_arg);
            !takes_arg && only.label == format!("/{}", trigger.query)
        }
        CompletionKind::Model => only.label == trigger.query,
        CompletionKind::File => {
            only.item_kind == CompletionItemKind::File && only.label == trigger.query
        }
    }
}

fn build_slash_candidates(query: &str) -> Vec<CompletionItem> {
    let mut scored: Vec<(MatchRank, CompletionItem)> = slash_commands_for_tui()
        .into_iter()
        .filter_map(|spec| {
            let target = spec.name.trim_start_matches('/');
            let rank = score_candidate(target, query)?;
            Some((
                rank,
                CompletionItem {
                    label: spec.name.to_string(),
                    description: spec.description(),
                    insert_text: spec.insert(),
                    item_kind: CompletionItemKind::Plain,
                    search: target.to_string(),
                    group: Some(spec.group),
                },
            ))
        })
        .collect();

    scored.sort_by(|a, b| {
        a.0.tier
            .cmp(&b.0.tier)
            .then_with(|| a.1.group.cmp(&b.1.group))
            .then_with(|| a.1.label.cmp(&b.1.label))
    });
    scored.into_iter().map(|(_, item)| item).collect()
}

fn build_model_candidates(models: &[(String, String)], query: &str) -> Vec<CompletionItem> {
    let mut scored: Vec<(u8, usize, usize, CompletionItem)> = models
        .iter()
        .enumerate()
        .filter_map(|(idx, (name, desc))| {
            let rank = score_candidate(name, query)?;
            Some((
                rank.tier,
                rank.pos,
                idx,
                CompletionItem {
                    label: name.clone(),
                    description: desc.clone(),
                    insert_text: name.clone(),
                    item_kind: CompletionItemKind::Plain,
                    search: name.clone(),
                    group: None,
                },
            ))
        })
        .collect();

    scored.sort_by_key(|a| (a.0, a.1, a.2));
    scored
        .into_iter()
        .take(MAX_VISIBLE_ITEMS)
        .map(|(_, _, _, item)| item)
        .collect()
}

fn mention_description(source: &DefinitionSource, description: Option<&str>) -> String {
    let source = match source {
        DefinitionSource::User => "user".to_string(),
        DefinitionSource::Pack(id) => format!("pack {id}"),
        DefinitionSource::Builtin => "built-in".to_string(),
        DefinitionSource::Meerai => ".meerai".to_string(),
        DefinitionSource::Agents => ".agents".to_string(),
        DefinitionSource::Claude => ".claude".to_string(),
    };
    match description.map(str::trim).filter(|text| !text.is_empty()) {
        Some(description) => format!("{source} — {description}"),
        None => source,
    }
}

fn build_mention_candidates(
    agents: &[MentionEntry],
    skills: &[MentionEntry],
    files: &[String],
    query: &str,
) -> Vec<CompletionItem> {
    let agent_items = build_definition_candidates(agents, query, CompletionItemKind::Agent);
    let skill_items = build_definition_candidates(skills, query, CompletionItemKind::Skill);
    let mut candidates = if query.trim().is_empty() {
        interleave_definitions(agent_items, skill_items)
    } else {
        let mut items = agent_items;
        items.extend(skill_items);
        items
    };
    candidates.extend(build_file_candidates(files, query));
    candidates.truncate(MAX_VISIBLE_ITEMS);
    candidates
}

fn interleave_definitions(
    agents: Vec<CompletionItem>,
    skills: Vec<CompletionItem>,
) -> Vec<CompletionItem> {
    let mut agents = agents.into_iter();
    let mut skills = skills.into_iter();
    let mut items = Vec::with_capacity(agents.len() + skills.len());
    loop {
        let agent = agents.next();
        let skill = skills.next();
        if agent.is_none() && skill.is_none() {
            break;
        }
        items.extend(agent);
        items.extend(skill);
    }
    items
}

fn build_definition_candidates(
    entries: &[MentionEntry],
    query: &str,
    kind: CompletionItemKind,
) -> Vec<CompletionItem> {
    let Some(keyword) = kind.mention_keyword() else {
        return Vec::new();
    };
    let mut scored: Vec<(MatchRank, CompletionItem)> = entries
        .iter()
        .filter_map(|entry| {
            let alias = kind == CompletionItemKind::Skill
                && matches!(entry.id.as_str(), "goal" | "orchestrate");
            let search = if alias {
                format!(
                    "{} @{} @skill/{} {}",
                    entry.id, entry.id, entry.id, entry.id
                )
            } else {
                format!("{keyword}/{} {} {keyword}", entry.id, entry.id)
            };
            let rank = score_candidate(&search, query)?;
            Some((
                rank,
                CompletionItem {
                    label: entry.id.clone(),
                    description: entry.description.clone(),
                    insert_text: if alias {
                        format!("@{} ", entry.id)
                    } else {
                        format!("@{keyword}/{} ", entry.id)
                    },
                    item_kind: kind,
                    search,
                    group: None,
                },
            ))
        })
        .collect();

    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.label.cmp(&b.1.label)));
    scored.into_iter().map(|(_, item)| item).collect()
}

fn build_file_candidates(files: &[String], query: &str) -> Vec<CompletionItem> {
    let mut scored: Vec<(MatchRank, CompletionItem)> = files
        .iter()
        .filter_map(|path| {
            let rank = score_candidate(path, query)?;
            Some((
                rank,
                CompletionItem {
                    label: path.clone(),
                    description: "workspace file".to_string(),
                    insert_text: format!("@{path} "),
                    item_kind: CompletionItemKind::File,
                    search: path.clone(),
                    group: None,
                },
            ))
        })
        .collect();

    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.label.cmp(&b.1.label)));
    scored.into_iter().map(|(_, item)| item).collect()
}

pub(crate) use meerai_host::search::{MatchRank, score_candidate};

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn every_tui_command_is_listed_once_and_dispatched() {
        let listed: Vec<&str> = slash_commands_for_tui()
            .into_iter()
            .map(|spec| spec.name)
            .collect();
        let mut sorted = listed.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), listed.len(), "duplicate command in the table");

        let source = include_str!("app/commands.rs");
        for name in &listed {
            let arm = format!("\"{name}\"");
            assert!(
                source.contains(&arm),
                "{name} is listed for the TUI but has no dispatch arm"
            );
        }
        assert!(
            !listed.contains(&"/settings"),
            "/settings is a web-only command"
        );
    }

    #[test]
    fn command_table_flags_are_consistent() {
        for spec in meerai_commands::COMMANDS {
            assert!(
                spec.name.starts_with('/'),
                "{} must start with a slash",
                spec.name
            );
            assert!(
                !spec.description().is_empty(),
                "{} has no description",
                spec.name
            );
            assert!(
                spec.clients.has_tui() || spec.clients.has_app(),
                "{} is listed for no client",
                spec.name
            );
            if spec.takes_arg {
                assert!(
                    !spec.args.is_empty(),
                    "{} takes an argument but shows no argument hint",
                    spec.name
                );
            }
        }
    }

    struct TempWorkspace {
        root: PathBuf,
    }

    impl TempWorkspace {
        fn new(name: &str) -> Self {
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "meerai_tui_test_{name}_{}_{}",
                std::process::id(),
                unique
            ));
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        fn write(&self, rel: &str, content: &str) {
            let path = self.root.join(rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(path, content).unwrap();
        }
    }

    impl Drop for TempWorkspace {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn agent_definition(
        id: &str,
        source: DefinitionSource,
        description: Option<&str>,
    ) -> AgentDefinition {
        AgentDefinition {
            id: id.to_string(),
            source,
            description: description.map(str::to_string),
            model: None,
            steps: None,
            mode: meerai_common::definitions::AgentMode::All,
            enabled: true,
            permissions: Vec::new(),
            prompt: String::new(),
            path: PathBuf::from(format!(".agents/agents/{id}.md")),
            token_estimate: 0,
            warnings: Vec::new(),
            supporting_files: Vec::new(),
        }
    }

    fn skill_definition(
        id: &str,
        source: DefinitionSource,
        description: Option<&str>,
    ) -> SkillDefinition {
        SkillDefinition {
            id: id.to_string(),
            source,
            description: description.map(str::to_string),
            model_invocable: description.is_some(),
            body: String::new(),
            path: PathBuf::from(format!(".agents/skills/{id}/SKILL.md")),
            directory: PathBuf::from(format!(".agents/skills/{id}")),
            token_estimate: 0,
            warnings: Vec::new(),
            supporting_files: Vec::new(),
            embedded_files: std::collections::BTreeMap::new(),
        }
    }
}
