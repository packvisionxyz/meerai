use std::collections::{BTreeMap, HashSet};

use anyhow::{Result, ensure};
use meerai_core::env::now_millis;
use meerai_core::text::floor_char_boundary;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;

pub const DEFAULT_MEMORY_PROMPT_BYTES: usize = 2 * 1024;
const MAX_TITLE_CHARS: usize = 200;
const MAX_COMPACT_TITLE_CHARS: usize = 120;
const MAX_COMPACT_BODY_BYTES: usize = 4 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectMemoryKind {
    Decision,
    Progress,
    Fact,
    Convention,
    Notice,
}

impl ProjectMemoryKind {
    pub const ALL: [Self; 5] = [
        Self::Decision,
        Self::Progress,
        Self::Fact,
        Self::Convention,
        Self::Notice,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Decision => "decision",
            Self::Progress => "progress",
            Self::Fact => "fact",
            Self::Convention => "convention",
            Self::Notice => "notice",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "decision" => Ok(Self::Decision),
            "progress" => Ok(Self::Progress),
            "fact" => Ok(Self::Fact),
            "convention" => Ok(Self::Convention),
            "notice" => Ok(Self::Notice),
            other => anyhow::bail!("unknown memory kind: {other}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum MemoryScope {
    #[default]
    Workspace,
    WorkerType(String),
}

impl MemoryScope {
    pub const WORKSPACE_KEY: &'static str = "workspace";
    pub const WORKER_TYPE_PREFIX: &'static str = "worker_type:";

    pub fn worker_type(raw: &str) -> Result<Self> {
        let normalized = normalize_worker_type_id(raw)?;
        Ok(Self::WorkerType(normalized))
    }

    pub fn as_db_key(&self) -> String {
        match self {
            Self::Workspace => Self::WORKSPACE_KEY.to_string(),
            Self::WorkerType(kind) => format!("{}{kind}", Self::WORKER_TYPE_PREFIX),
        }
    }

    pub fn parse_db_key(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(Self::WORKSPACE_KEY) {
            return Ok(Self::Workspace);
        }
        if let Some(rest) = trimmed.strip_prefix(Self::WORKER_TYPE_PREFIX) {
            return Self::worker_type(rest);
        }
        anyhow::bail!("invalid memory scope: {trimmed}")
    }
}

fn normalize_worker_type_id(raw: &str) -> Result<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    ensure!(
        !trimmed.is_empty() && trimmed.len() <= 64,
        "worker_type must be 1..=64 characters"
    );
    ensure!(
        trimmed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'),
        "worker_type contains invalid characters: {trimmed}"
    );
    Ok(trimmed)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMemory {
    pub id: String,
    pub project_root: String,
    #[serde(default)]
    pub scope: MemoryScope,
    pub kind: ProjectMemoryKind,
    pub title: String,
    pub body: String,
    pub source_session_id: Option<String>,
    pub pinned: bool,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewProjectMemory {
    pub project_root: String,
    pub scope: MemoryScope,
    pub kind: ProjectMemoryKind,
    pub title: String,
    pub body: String,
    pub source_session_id: Option<String>,
    pub pinned: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryCompactionDraft {
    pub kind: ProjectMemoryKind,
    pub title: String,
    pub body: String,
    pub pinned: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryCompactionOutcome {
    pub before_count: usize,
    pub after_count: usize,
    pub removed_count: usize,
    pub merged_count: usize,
    pub used_model: bool,
    pub memories: Vec<ProjectMemory>,
}

impl Store {
    pub fn memories(&self) -> MemoryRepo {
        MemoryRepo {
            store: self.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct MemoryRepo {
    store: Store,
}

impl MemoryRepo {
    pub fn insert(&self, draft: &NewProjectMemory) -> Result<ProjectMemory> {
        let project = normalize_project(&draft.project_root)?;
        let title = normalized_title(&draft.title)?;
        ensure!(!draft.body.trim().is_empty(), "memory body is empty");
        let scope_key = draft.scope.as_db_key();
        let now = now_millis();
        let memory = ProjectMemory {
            id: new_id()?,
            project_root: project,
            scope: draft.scope.clone(),
            kind: draft.kind,
            title,
            body: draft.body.trim().to_string(),
            source_session_id: draft.source_session_id.clone(),
            pinned: draft.pinned,
            created_at_ms: now,
            updated_at_ms: now,
        };
        let stored = memory.clone();
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO project_memories
                 (id, project_root, scope, kind, title, body, source_session_id, pinned,
                  created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    stored.id,
                    stored.project_root,
                    scope_key,
                    stored.kind.as_str(),
                    stored.title,
                    stored.body,
                    stored.source_session_id,
                    stored.pinned,
                    i64::try_from(stored.created_at_ms)?,
                    i64::try_from(stored.updated_at_ms)?,
                ],
            )?;
            Ok(())
        })?;
        Ok(memory)
    }

    pub fn get(&self, project_root: &str, id: &str) -> Result<Option<ProjectMemory>> {
        self.get_in_scope(project_root, &MemoryScope::Workspace, id)
    }

    pub fn get_in_scope(
        &self,
        project_root: &str,
        scope: &MemoryScope,
        id: &str,
    ) -> Result<Option<ProjectMemory>> {
        let project = normalize_project(project_root)?;
        let scope_key = scope.as_db_key();
        self.store.read(|conn| {
            Ok(conn
                .query_row(
                    &format!(
                        "SELECT {} FROM project_memories WHERE id = ?1 AND project_root = ?2 AND scope = ?3",
                        COLUMNS
                    ),
                    params![id, project, scope_key],
                    memory_row,
                )
                .optional()?)
        })
    }

    pub fn list(&self, project_root: &str) -> Result<Vec<ProjectMemory>> {
        self.list_in_scope(project_root, &MemoryScope::Workspace)
    }

    pub fn list_in_scope(
        &self,
        project_root: &str,
        scope: &MemoryScope,
    ) -> Result<Vec<ProjectMemory>> {
        let project = normalize_project(project_root)?;
        let scope_key = scope.as_db_key();
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {COLUMNS} FROM project_memories WHERE project_root = ?1 AND scope = ?2
                 ORDER BY pinned DESC, updated_at_ms DESC, id"
            ))?;
            let rows = stmt.query_map(params![project, scope_key], memory_row)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    pub fn count_by_scope(&self, project_root: &str) -> Result<BTreeMap<String, usize>> {
        let project = normalize_project(project_root)?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT scope, COUNT(*) FROM project_memories
                 WHERE project_root = ?1
                 GROUP BY scope",
            )?;
            let rows = stmt.query_map([project], |row| {
                let scope: String = row.get(0)?;
                let count: i64 = row.get(1)?;
                Ok((scope, usize::try_from(count).unwrap_or(0)))
            })?;
            let mut map = BTreeMap::new();
            for row in rows {
                let (scope, count) = row?;
                map.insert(scope, count);
            }
            Ok(map)
        })
    }

    pub fn search(&self, project_root: &str, query: &str) -> Result<Vec<ProjectMemory>> {
        self.search_in_scope(project_root, &MemoryScope::Workspace, query)
    }

    pub fn search_in_scope(
        &self,
        project_root: &str,
        scope: &MemoryScope,
        query: &str,
    ) -> Result<Vec<ProjectMemory>> {
        let project = normalize_project(project_root)?;
        let scope_key = scope.as_db_key();
        let Some(match_query) = fts_match_query(query) else {
            return Ok(Vec::new());
        };
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {} FROM project_memories
                 WHERE project_root = ?1 AND scope = ?2 AND id IN (
                    SELECT id FROM project_memories_fts
                    WHERE project_memories_fts MATCH ?3 AND project_root = ?1
                 )
                 ORDER BY pinned DESC, updated_at_ms DESC, id",
                prefixed_columns()
            ))?;
            let rows = stmt.query_map(params![project, scope_key, match_query], memory_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(anyhow::Error::from)
        })
    }

    pub fn update(
        &self,
        project_root: &str,
        id: &str,
        kind: Option<ProjectMemoryKind>,
        title: Option<&str>,
        body: Option<&str>,
    ) -> Result<Option<ProjectMemory>> {
        self.update_in_scope(project_root, &MemoryScope::Workspace, id, kind, title, body)
    }

    pub fn update_in_scope(
        &self,
        project_root: &str,
        scope: &MemoryScope,
        id: &str,
        kind: Option<ProjectMemoryKind>,
        title: Option<&str>,
        body: Option<&str>,
    ) -> Result<Option<ProjectMemory>> {
        let Some(current) = self.get_in_scope(project_root, scope, id)? else {
            return Ok(None);
        };
        let scope_key = scope.as_db_key();
        let title = match title {
            Some(title) => normalized_title(title)?,
            None => current.title.clone(),
        };
        let body = match body {
            Some(body) => {
                ensure!(!body.trim().is_empty(), "memory body is empty");
                body.trim().to_string()
            }
            None => current.body.clone(),
        };
        let kind = kind.unwrap_or(current.kind);
        let updated_at_ms = now_millis().max(current.updated_at_ms);
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE project_memories
                 SET kind = ?4, title = ?5, body = ?6, updated_at_ms = ?7
                 WHERE id = ?1 AND project_root = ?2 AND scope = ?3",
                params![
                    id,
                    current.project_root,
                    scope_key,
                    kind.as_str(),
                    title,
                    body,
                    i64::try_from(updated_at_ms)?,
                ],
            )?;
            Ok(())
        })?;
        self.get_in_scope(project_root, scope, id)
    }

    pub fn set_pinned(
        &self,
        project_root: &str,
        id: &str,
        pinned: bool,
    ) -> Result<Option<ProjectMemory>> {
        self.set_pinned_in_scope(project_root, &MemoryScope::Workspace, id, pinned)
    }

    pub fn set_pinned_in_scope(
        &self,
        project_root: &str,
        scope: &MemoryScope,
        id: &str,
        pinned: bool,
    ) -> Result<Option<ProjectMemory>> {
        let Some(current) = self.get_in_scope(project_root, scope, id)? else {
            return Ok(None);
        };
        let scope_key = scope.as_db_key();
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE project_memories SET pinned = ?4
                 WHERE id = ?1 AND project_root = ?2 AND scope = ?3",
                params![id, current.project_root, scope_key, pinned],
            )?;
            Ok(())
        })?;
        self.get_in_scope(project_root, scope, id)
    }

    pub fn delete(&self, project_root: &str, id: &str) -> Result<bool> {
        self.delete_in_scope(project_root, &MemoryScope::Workspace, id)
    }

    pub fn delete_in_scope(
        &self,
        project_root: &str,
        scope: &MemoryScope,
        id: &str,
    ) -> Result<bool> {
        let project = normalize_project(project_root)?;
        let scope_key = scope.as_db_key();
        self.store.immediate(|tx| {
            let removed = tx.execute(
                "DELETE FROM project_memories WHERE id = ?1 AND project_root = ?2 AND scope = ?3",
                params![id, project, scope_key],
            )?;
            Ok(removed == 1)
        })
    }

    pub fn upsert_dedup(&self, draft: &NewProjectMemory) -> Result<ProjectMemory> {
        let project = normalize_project(&draft.project_root)?;
        let scope_key = draft.scope.as_db_key();
        let title = normalized_title(&draft.title)?;
        let body = draft.body.trim().to_string();
        ensure!(!body.is_empty(), "memory body is empty");
        let target_key = normalize_dedup_key(&title);
        let now = now_millis();

        let result_id = self.store.immediate(|tx| {
            let mut stmt = tx.prepare(&format!(
                "SELECT {COLUMNS} FROM project_memories
                 WHERE project_root = ?1 AND scope = ?2 AND kind = ?3
                 ORDER BY updated_at_ms DESC, id"
            ))?;
            let existing = stmt
                .query_map(
                    params![&project, &scope_key, draft.kind.as_str()],
                    memory_row,
                )?
                .collect::<rusqlite::Result<Vec<_>>>()?
                .into_iter()
                .find(|row| normalize_dedup_key(&row.title) == target_key);
            drop(stmt);

            if let Some(current) = existing {
                let updated_at_ms = now.max(current.updated_at_ms);
                let next_pinned = current.pinned || draft.pinned;
                let next_session = draft
                    .source_session_id
                    .as_deref()
                    .or(current.source_session_id.as_deref());
                tx.execute(
                    "UPDATE project_memories
                     SET title = ?4, body = ?5, source_session_id = ?6, pinned = ?7,
                         updated_at_ms = ?8
                     WHERE id = ?1 AND project_root = ?2 AND scope = ?3",
                    params![
                        &current.id,
                        &project,
                        &scope_key,
                        &title,
                        &body,
                        next_session,
                        next_pinned,
                        i64::try_from(updated_at_ms)?,
                    ],
                )?;
                Ok(current.id)
            } else {
                let id = new_id()?;
                tx.execute(
                    "INSERT INTO project_memories
                     (id, project_root, scope, kind, title, body, source_session_id, pinned,
                      created_at_ms, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        &id,
                        &project,
                        &scope_key,
                        draft.kind.as_str(),
                        &title,
                        &body,
                        &draft.source_session_id,
                        draft.pinned,
                        i64::try_from(now)?,
                        i64::try_from(now)?,
                    ],
                )?;
                Ok(id)
            }
        })?;

        self.get_in_scope(&project, &draft.scope, &result_id)?
            .ok_or_else(|| anyhow::anyhow!("upserted memory {result_id} missing"))
    }

    pub fn replace_compacted(
        &self,
        project_root: &str,
        remove_ids: &[String],
        replacements: &[MemoryCompactionDraft],
        used_model: bool,
    ) -> Result<MemoryCompactionOutcome> {
        self.replace_compacted_in_scope(
            project_root,
            &MemoryScope::Workspace,
            remove_ids,
            replacements,
            used_model,
        )
    }

    pub fn replace_compacted_in_scope(
        &self,
        project_root: &str,
        scope: &MemoryScope,
        remove_ids: &[String],
        replacements: &[MemoryCompactionDraft],
        used_model: bool,
    ) -> Result<MemoryCompactionOutcome> {
        let project = normalize_project(project_root)?;
        let scope_key = scope.as_db_key();
        let sanitized: Vec<MemoryCompactionDraft> = replacements
            .iter()
            .filter_map(|draft| {
                let title = normalized_title(&draft.title).ok()?;
                let body = truncate_utf8(draft.body.trim(), MAX_COMPACT_BODY_BYTES);
                (!body.is_empty()).then_some(MemoryCompactionDraft {
                    kind: draft.kind,
                    title,
                    body,
                    pinned: draft.pinned,
                })
            })
            .collect();
        ensure!(
            !sanitized.is_empty() || remove_ids.is_empty(),
            "compaction replacements must not be empty"
        );

        let now = now_millis();
        let (before_count, merged_count) = self.store.immediate(|tx| {
            let before_count = tx.query_row(
                "SELECT COUNT(*) FROM project_memories WHERE project_root = ?1 AND scope = ?2",
                params![&project, &scope_key],
                |row| row.get::<_, i64>(0),
            )?;
            let before_count = usize::try_from(before_count).unwrap_or(0);
            let mut deleted = 0usize;
            for id in remove_ids {
                deleted += tx.execute(
                    "DELETE FROM project_memories
                     WHERE id = ?1 AND project_root = ?2 AND scope = ?3",
                    params![id, &project, &scope_key],
                )?;
            }
            for (idx, draft) in sanitized.iter().enumerate() {
                let id = new_id()?;
                let ts = now.saturating_add(u64::try_from(sanitized.len() - idx).unwrap_or(0));
                tx.execute(
                    "INSERT INTO project_memories
                     (id, project_root, scope, kind, title, body, source_session_id, pinned,
                      created_at_ms, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8, ?9)",
                    params![
                        id,
                        &project,
                        &scope_key,
                        draft.kind.as_str(),
                        draft.title,
                        draft.body,
                        draft.pinned,
                        i64::try_from(ts)?,
                        i64::try_from(ts)?,
                    ],
                )?;
            }
            Ok((before_count, deleted))
        })?;

        let memories = self.list_in_scope(&project, scope)?;
        let after_count = memories.len();
        Ok(MemoryCompactionOutcome {
            before_count,
            after_count,
            removed_count: before_count.saturating_sub(after_count),
            merged_count,
            used_model,
            memories,
        })
    }

    pub fn compact_deterministic(
        &self,
        project_root: &str,
        include_pinned: bool,
    ) -> Result<MemoryCompactionOutcome> {
        self.compact_deterministic_in_scope(project_root, &MemoryScope::Workspace, include_pinned)
    }

    pub fn compact_deterministic_in_scope(
        &self,
        project_root: &str,
        scope: &MemoryScope,
        include_pinned: bool,
    ) -> Result<MemoryCompactionOutcome> {
        let project = normalize_project(project_root)?;
        let memories = self.list_in_scope(&project, scope)?;
        let candidates: Vec<&ProjectMemory> = memories
            .iter()
            .filter(|m| include_pinned || !m.pinned)
            .collect();
        if candidates.len() <= 1 {
            let count = memories.len();
            return Ok(MemoryCompactionOutcome {
                before_count: count,
                after_count: count,
                removed_count: 0,
                merged_count: 0,
                used_model: false,
                memories,
            });
        }

        let remove_ids: Vec<String> = candidates.iter().map(|m| m.id.clone()).collect();
        let mut replacements = Vec::new();

        for kind in ProjectMemoryKind::ALL {
            let group: Vec<&ProjectMemory> = candidates
                .iter()
                .copied()
                .filter(|m| m.kind == kind)
                .collect();
            if group.is_empty() {
                continue;
            }
            let unique = deduplicate_group(&group);
            if unique.len() == 1 {
                let single = unique[0];
                replacements.push(MemoryCompactionDraft {
                    kind,
                    title: single.title.clone(),
                    body: single.body.clone(),
                    pinned: include_pinned && group.iter().any(|m| m.pinned),
                });
                continue;
            }

            let mut seen_lines = HashSet::new();
            let mut merged_lines = Vec::new();
            for item in &unique {
                let title_key = normalize_dedup_key(&item.title);
                let mut item_lines = Vec::new();
                for line in item.body.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let cleaned = trimmed.trim_start_matches(['-', '*', '•']).trim();
                    if cleaned.is_empty() {
                        continue;
                    }
                    let line_key = normalize_dedup_key(cleaned);
                    if seen_lines.insert(line_key) {
                        item_lines.push(cleaned.to_string());
                    }
                }
                if item_lines.is_empty() {
                    if seen_lines.insert(title_key.clone()) {
                        merged_lines.push(format!("- {}", item.title));
                    }
                } else if item_lines.len() == 1 && normalize_dedup_key(&item_lines[0]) != title_key
                {
                    merged_lines.push(format!("- {}: {}", item.title, item_lines[0]));
                } else {
                    if seen_lines.insert(title_key) {
                        merged_lines.push(format!("- {}:", item.title));
                    }
                    for line in item_lines {
                        merged_lines.push(format!("  {line}"));
                    }
                }
            }

            let body = truncate_utf8(&merged_lines.join("\n"), MAX_COMPACT_BODY_BYTES);
            let title = format!("Compacted {} ({} merged)", kind_plural(kind), group.len());
            replacements.push(MemoryCompactionDraft {
                kind,
                title,
                body,
                pinned: include_pinned && group.iter().any(|m| m.pinned),
            });
        }

        self.replace_compacted_in_scope(&project, scope, &remove_ids, &replacements, false)
    }

    pub fn prompt_block(&self, project_root: &str, max_bytes: usize) -> Result<Option<String>> {
        self.prompt_block_in_scope(project_root, &MemoryScope::Workspace, max_bytes)
    }

    pub fn prompt_block_in_scope(
        &self,
        project_root: &str,
        scope: &MemoryScope,
        max_bytes: usize,
    ) -> Result<Option<String>> {
        if max_bytes == 0 {
            return Ok(None);
        }
        let memories = self.list_in_scope(project_root, scope)?;
        if memories.is_empty() {
            return Ok(None);
        }
        let (pinned, unpinned): (Vec<_>, Vec<_>) = memories.into_iter().partition(|m| m.pinned);
        let footer = if unpinned.is_empty() {
            String::new()
        } else {
            let counts = ProjectMemoryKind::ALL
                .iter()
                .filter_map(|&kind| {
                    let count = unpinned.iter().filter(|m| m.kind == kind).count();
                    (count > 0).then(|| format!("{count} {}", kind.as_str()))
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "Additional unpinned memories: {} ({counts}). Use `memory-search` and `memory-get` to retrieve on demand.\n",
                unpinned.len(),
            )
        };

        let pinned_budget = if footer.len() <= max_bytes {
            max_bytes - footer.len()
        } else {
            max_bytes
        };
        let mut block = String::new();
        for memory in pinned {
            let entry = format!(
                "- [{}] {}: {}\n",
                memory.kind.as_str(),
                memory.title,
                memory.body
            );
            if block.len() + entry.len() <= pinned_budget {
                block.push_str(&entry);
            }
        }
        if !footer.is_empty() && block.len() + footer.len() <= max_bytes {
            block.push_str(&footer);
        }
        if block.trim().is_empty() {
            return Ok(None);
        }
        Ok(Some(block))
    }
}

const COLUMNS: &str = "id, project_root, scope, kind, title, body, source_session_id, pinned, \
                       created_at_ms, updated_at_ms";

fn prefixed_columns() -> String {
    COLUMNS
        .split(", ")
        .map(|column| format!("project_memories.{column}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn memory_row(row: &Row<'_>) -> rusqlite::Result<ProjectMemory> {
    let raw_scope: String = row.get(2)?;
    let scope = MemoryScope::parse_db_key(&raw_scope).map_err(|_| {
        rusqlite::Error::FromSqlConversionFailure(
            2,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("unknown memory scope: {raw_scope}"),
            )),
        )
    })?;
    let raw_kind: String = row.get(3)?;
    let kind = ProjectMemoryKind::parse(&raw_kind).map_err(|_| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("unknown memory kind: {raw_kind}"),
            )),
        )
    })?;
    Ok(ProjectMemory {
        id: row.get(0)?,
        project_root: row.get(1)?,
        scope,
        kind,
        title: row.get(4)?,
        body: row.get(5)?,
        source_session_id: row.get(6)?,
        pinned: row.get(7)?,
        created_at_ms: u64::try_from(row.get::<_, i64>(8)?).unwrap_or(0),
        updated_at_ms: u64::try_from(row.get::<_, i64>(9)?).unwrap_or(0),
    })
}

pub fn normalize_project(project_root: &str) -> Result<String> {
    let trimmed = project_root.trim();
    ensure!(!trimmed.is_empty(), "memory project root is empty");
    Ok(trimmed.trim_end_matches('/').to_string())
}

fn normalized_title(title: &str) -> Result<String> {
    let trimmed = title.trim();
    ensure!(!trimmed.is_empty(), "memory title is empty");
    let title: String = trimmed.chars().take(MAX_TITLE_CHARS).collect();
    Ok(title)
}

fn normalize_dedup_key(text: &str) -> String {
    text.split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

fn deduplicate_group<'a>(group: &[&'a ProjectMemory]) -> Vec<&'a ProjectMemory> {
    let mut seen_titles = HashSet::new();
    let mut seen_bodies = HashSet::new();
    let mut out = Vec::new();
    for item in group {
        let title_key = normalize_dedup_key(&item.title);
        let body_key = normalize_dedup_key(&item.body);
        if !seen_titles.insert(title_key) && !seen_bodies.insert(body_key.clone()) {
            continue;
        }
        seen_bodies.insert(body_key);
        out.push(*item);
    }
    out
}

fn kind_plural(kind: ProjectMemoryKind) -> &'static str {
    match kind {
        ProjectMemoryKind::Decision => "decisions",
        ProjectMemoryKind::Progress => "progress",
        ProjectMemoryKind::Fact => "facts",
        ProjectMemoryKind::Convention => "conventions",
        ProjectMemoryKind::Notice => "notices",
    }
}

fn truncate_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let idx = floor_char_boundary(text, max_bytes);
    text[..idx].trim_end().to_string()
}

pub fn render_memories_for_compaction(memories: &[ProjectMemory], max_bytes: usize) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for memory in memories {
        let entry = format!(
            "[{}] {} ({}):\n{}\n\n",
            memory.kind.as_str(),
            memory.title,
            if memory.pinned { "pinned" } else { "unpinned" },
            memory.body
        );
        if out.len() + entry.len() > max_bytes {
            break;
        }
        let _ = write!(out, "{entry}");
    }
    if out.is_empty() && !memories.is_empty() {
        return truncate_utf8(
            &format!(
                "[{}] {}: {}",
                memories[0].kind.as_str(),
                memories[0].title,
                memories[0].body
            ),
            max_bytes,
        );
    }
    out
}

#[derive(Deserialize)]
struct RawCompactedMemory {
    kind: String,
    title: String,
    body: String,
    #[serde(default)]
    pinned: Option<bool>,
}

pub fn parse_compacted_memories_json(
    raw: &str,
    include_pinned: bool,
    max_entries: usize,
) -> Option<Vec<MemoryCompactionDraft>> {
    let trimmed = raw.trim();
    let without_fences = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .map(str::trim)
        .and_then(|s| s.strip_suffix("```"))
        .map(str::trim)
        .unwrap_or(trimmed);
    let start = without_fences.find('[')?;
    let end = without_fences.rfind(']')?;
    if end <= start {
        return None;
    }
    let parsed: Vec<RawCompactedMemory> =
        serde_json::from_str(&without_fences[start..=end]).ok()?;
    let mut out = Vec::new();
    for item in parsed.into_iter().take(max_entries.max(1)) {
        let kind = ProjectMemoryKind::parse(&item.kind).ok()?;
        let title: String = item
            .title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(MAX_COMPACT_TITLE_CHARS)
            .collect();
        let body = truncate_utf8(item.body.trim(), MAX_COMPACT_BODY_BYTES);
        if title.is_empty() || body.is_empty() {
            return None;
        }
        out.push(MemoryCompactionDraft {
            kind,
            title,
            body,
            pinned: include_pinned && item.pinned.unwrap_or(false),
        });
    }
    (!out.is_empty()).then_some(out)
}

fn fts_match_query(query: &str) -> Option<String> {
    let terms: Vec<String> = query
        .split_whitespace()
        .filter(|term| !term.is_empty())
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" AND "))
}

fn new_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("could not generate memory id"))?;
    Ok(hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("memory.db")).unwrap();
        (dir, store)
    }

    fn draft(project: &str, kind: ProjectMemoryKind, title: &str, body: &str) -> NewProjectMemory {
        NewProjectMemory {
            project_root: project.to_string(),
            scope: MemoryScope::Workspace,
            kind,
            title: title.to_string(),
            body: body.to_string(),
            source_session_id: Some("session-1".to_string()),
            pinned: false,
        }
    }

    #[test]
    fn insert_get_and_list_round_trip() {
        let (_dir, store) = repo();
        let repo = store.memories();
        let memory = repo
            .insert(&draft(
                "/work/repo",
                ProjectMemoryKind::Decision,
                "Use WAL",
                "Enable WAL for concurrent reads.",
            ))
            .unwrap();
        assert_eq!(memory.project_root, "/work/repo");
        assert_eq!(
            repo.get("/work/repo", &memory.id).unwrap(),
            Some(memory.clone())
        );
        assert_eq!(repo.list("/work/repo").unwrap(), vec![memory]);
    }

    #[test]
    fn project_isolation_blocks_cross_project_access() {
        let (_dir, store) = repo();
        let repo = store.memories();
        let memory = repo
            .insert(&draft(
                "/work/a",
                ProjectMemoryKind::Fact,
                "A",
                "only for a",
            ))
            .unwrap();
        assert_eq!(repo.get("/work/b", &memory.id).unwrap(), None);
        assert!(!repo.delete("/work/b", &memory.id).unwrap());
        assert!(
            repo.update("/work/b", &memory.id, None, Some("hijack"), None)
                .unwrap()
                .is_none()
        );
        assert!(
            repo.set_pinned("/work/b", &memory.id, true)
                .unwrap()
                .is_none()
        );
        assert_eq!(repo.list("/work/b").unwrap(), Vec::new());
        assert_eq!(repo.get("/work/a", &memory.id).unwrap(), Some(memory));
    }

    #[test]
    fn trailing_slash_does_not_split_a_project() {
        let (_dir, store) = repo();
        let repo = store.memories();
        let memory = repo
            .insert(&draft("/work/repo/", ProjectMemoryKind::Fact, "t", "b"))
            .unwrap();
        assert!(repo.get("/work/repo", &memory.id).unwrap().is_some());
    }

    #[test]
    fn search_finds_text_and_ignores_fts_operators() {
        let (_dir, store) = repo();
        let repo = store.memories();
        repo.insert(&draft(
            "/work/repo",
            ProjectMemoryKind::Convention,
            "Rust formatting",
            "Run cargo fmt before committing.",
        ))
        .unwrap();
        let hits = repo.search("/work/repo", "cargo fmt").unwrap();
        assert_eq!(hits.len(), 1);
        assert!(repo.search("/work/repo", "NEAR(").unwrap().is_empty());
        assert!(repo.search("/work/repo", "python").unwrap().is_empty());
        assert!(repo.search("/work/other", "cargo").unwrap().is_empty());
    }

    #[test]
    fn update_pin_and_delete_apply_to_the_owning_project() {
        let (_dir, store) = repo();
        let repo = store.memories();
        let memory = repo
            .insert(&draft(
                "/work/repo",
                ProjectMemoryKind::Progress,
                "old",
                "body",
            ))
            .unwrap();
        let updated = repo
            .update(
                "/work/repo",
                &memory.id,
                Some(ProjectMemoryKind::Decision),
                Some("new title"),
                Some("new body"),
            )
            .unwrap()
            .unwrap();
        assert_eq!(updated.kind, ProjectMemoryKind::Decision);
        assert_eq!(updated.title, "new title");
        assert_eq!(updated.body, "new body");
        assert_eq!(updated.created_at_ms, memory.created_at_ms);

        let pinned = repo
            .set_pinned("/work/repo", &memory.id, true)
            .unwrap()
            .unwrap();
        assert!(pinned.pinned);
        assert!(repo.delete("/work/repo", &memory.id).unwrap());
        assert!(repo.list("/work/repo").unwrap().is_empty());
        assert!(repo.search("/work/repo", "body").unwrap().is_empty());
    }

    #[test]
    fn prompt_block_is_bounded_and_prefers_pinned() {
        let (_dir, store) = repo();
        let repo = store.memories();
        let mut pinned = draft("/work/repo", ProjectMemoryKind::Convention, "pin", "keep");
        pinned.pinned = true;
        repo.insert(&pinned).unwrap();
        for index in 0..20 {
            repo.insert(&draft(
                "/work/repo",
                ProjectMemoryKind::Fact,
                &format!("fact {index}"),
                &"x".repeat(64),
            ))
            .unwrap();
        }
        let block = repo
            .prompt_block("/work/repo", DEFAULT_MEMORY_PROMPT_BYTES)
            .unwrap()
            .unwrap();
        assert!(block.starts_with("- [convention] pin: keep"));
        assert!(
            !block.contains(&"x".repeat(64)),
            "unpinned bodies must not be preloaded"
        );
        assert!(block.contains("Additional unpinned memories: 20 (20 fact)"));
        assert!(block.len() <= DEFAULT_MEMORY_PROMPT_BYTES);
        assert!(repo.prompt_block("/work/repo", 0).unwrap().is_none());
        assert!(repo.prompt_block("/work/none", 4096).unwrap().is_none());
    }

    #[test]
    fn notice_kind_round_trips_through_store_and_prompt_block() {
        let (_dir, store) = repo();
        let repo = store.memories();
        let inserted = repo
            .insert(&draft(
                "/work/repo",
                ProjectMemoryKind::Notice,
                "Avoid double webhook retries",
                "Always pass idempotency_key when calling webhook hooks.",
            ))
            .unwrap();
        assert_eq!(inserted.kind, ProjectMemoryKind::Notice);
        assert_eq!(
            repo.search("/work/repo", "idempotency_key").unwrap(),
            vec![inserted.clone()]
        );
        let unpinned_block = repo
            .prompt_block("/work/repo", DEFAULT_MEMORY_PROMPT_BYTES)
            .unwrap()
            .unwrap();
        assert!(unpinned_block.contains("Additional unpinned memories: 1 (1 notice)"));
        assert!(!unpinned_block.contains("Always pass idempotency_key"));

        repo.set_pinned("/work/repo", &inserted.id, true).unwrap();
        let pinned_block = repo
            .prompt_block("/work/repo", DEFAULT_MEMORY_PROMPT_BYTES)
            .unwrap()
            .unwrap();
        assert!(pinned_block.contains("- [notice] Avoid double webhook retries:"));
    }

    #[test]
    fn upsert_dedup_updates_existing_matching_title_and_kind() {
        let (_dir, store) = repo();
        let repo = store.memories();
        let first = repo
            .upsert_dedup(&draft(
                "/work/repo",
                ProjectMemoryKind::Progress,
                "Ship   Brain  Compaction",
                "Step 1 done",
            ))
            .unwrap();
        let second = repo
            .upsert_dedup(&NewProjectMemory {
                project_root: "/work/repo".to_string(),
                scope: MemoryScope::Workspace,
                kind: ProjectMemoryKind::Progress,
                title: "ship brain compaction".to_string(),
                body: "Step 1 and Step 2 done".to_string(),
                source_session_id: Some("session-2".to_string()),
                pinned: true,
            })
            .unwrap();
        assert_eq!(second.id, first.id);
        assert_eq!(second.body, "Step 1 and Step 2 done");
        assert!(second.pinned);
        assert_eq!(second.source_session_id.as_deref(), Some("session-2"));
        assert_eq!(repo.list("/work/repo").unwrap().len(), 1);
    }

    #[test]
    fn compact_deterministic_deduplicates_merges_unpinned_and_preserves_pinned() {
        let (_dir, store) = repo();
        let repo = store.memories();
        let mut pinned = draft(
            "/work/repo",
            ProjectMemoryKind::Decision,
            "Pinned invariant",
            "Keep WAL.",
        );
        pinned.pinned = true;
        let pinned = repo.insert(&pinned).unwrap();

        repo.insert(&draft(
            "/work/repo",
            ProjectMemoryKind::Progress,
            "Task A",
            "- did step 1",
        ))
        .unwrap();
        repo.insert(&draft(
            "/work/repo",
            ProjectMemoryKind::Progress,
            "Task A",
            "- did step 1\n- did step 2",
        ))
        .unwrap();
        repo.insert(&draft(
            "/work/repo",
            ProjectMemoryKind::Progress,
            "Task B",
            "- did step 3",
        ))
        .unwrap();

        let outcome = repo.compact_deterministic("/work/repo", false).unwrap();
        assert_eq!(outcome.before_count, 4);
        assert_eq!(outcome.after_count, 2);
        assert_eq!(outcome.removed_count, 2);
        assert_eq!(outcome.merged_count, 3);
        assert!(!outcome.used_model);
        assert!(
            outcome
                .memories
                .iter()
                .any(|m| m.id == pinned.id && m.pinned)
        );
        let compacted = outcome.memories.iter().find(|m| m.id != pinned.id).unwrap();
        assert_eq!(compacted.kind, ProjectMemoryKind::Progress);
        assert!(compacted.body.contains("did step 2"));
        assert!(compacted.body.contains("did step 3"));

        let include_all = repo.compact_deterministic("/work/repo", true).unwrap();
        assert_eq!(include_all.before_count, 2);
        assert_eq!(include_all.after_count, 2);
    }

    #[test]
    fn replace_compacted_only_replaces_snapshot_ids_and_preserves_new_inserts() {
        let (_dir, store) = repo();
        let repo = store.memories();
        let m1 = repo
            .insert(&draft(
                "/work/repo",
                ProjectMemoryKind::Fact,
                "F1",
                "body 1",
            ))
            .unwrap();
        let m2 = repo
            .insert(&draft(
                "/work/repo",
                ProjectMemoryKind::Fact,
                "F2",
                "body 2",
            ))
            .unwrap();
        let concurrent = repo
            .insert(&draft(
                "/work/repo",
                ProjectMemoryKind::Notice,
                "Concurrent",
                "keep me",
            ))
            .unwrap();

        let outcome = repo
            .replace_compacted(
                "/work/repo",
                &[m1.id, m2.id],
                &[MemoryCompactionDraft {
                    kind: ProjectMemoryKind::Fact,
                    title: "Combined facts".to_string(),
                    body: "body 1 and 2".to_string(),
                    pinned: false,
                }],
                true,
            )
            .unwrap();
        assert!(outcome.used_model);
        assert_eq!(outcome.before_count, 3);
        assert_eq!(outcome.after_count, 2);
        assert_eq!(outcome.removed_count, 1);
        assert!(outcome.memories.iter().any(|m| m.id == concurrent.id));
        assert!(outcome.memories.iter().any(|m| m.title == "Combined facts"));
    }

    #[test]
    fn parse_compacted_memories_json_handles_fenced_and_invalid_outputs() {
        let fenced = "```json\n[{\"kind\":\"decision\",\"title\":\"Use SQLite\",\"body\":\"Store memories in SQLite.\",\"pinned\":true}]\n```";
        let parsed = parse_compacted_memories_json(fenced, false, 12).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].kind, ProjectMemoryKind::Decision);
        assert!(!parsed[0].pinned);

        let allow_pin = parse_compacted_memories_json(fenced, true, 12).unwrap();
        assert!(allow_pin[0].pinned);

        assert!(parse_compacted_memories_json("not json", false, 12).is_none());
        assert!(parse_compacted_memories_json("[]", false, 12).is_none());
        assert!(
            parse_compacted_memories_json(
                r#"[{"kind":"unknown","title":"x","body":"y"}]"#,
                false,
                12
            )
            .is_none()
        );
    }
}
