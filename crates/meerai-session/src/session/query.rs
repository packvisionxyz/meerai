use super::fork::latest_closed_turn_in_events;
use super::*;
use crate::blob::is_image_blob_key;
use crate::event::{ContentBlock, ImageMime, ImageRef};
use crate::projection::{derive_messages_with_images, image_refs};
use rusqlite::OptionalExtension;

impl Session {
    pub fn blob_store(&self) -> Option<BlobStore> {
        Some(BlobStore::new(
            self.inner.store.clone(),
            self.inner.id.clone(),
        ))
    }
    pub async fn read_blob(&self, key: &str) -> Result<Option<String>> {
        if key.contains('/') || key.contains('\\') || key.contains("..") {
            anyhow::bail!("invalid blob key");
        }
        let Some(blobs) = self.blob_store() else {
            return Ok(None);
        };
        let key = key.to_string();
        storage::blocking(move || blobs.get(&key)).await
    }
    pub fn list_blobs(&self) -> Result<Vec<(String, u64)>> {
        match self.blob_store() {
            Some(blobs) => blobs.list(),
            None => Ok(Vec::new()),
        }
    }
    pub fn events(&self) -> Vec<LoggedEvent> {
        read_lock(&self.inner.events).clone()
    }
    pub fn event_count(&self) -> usize {
        read_lock(&self.inner.events).len()
    }
    pub fn id(&self) -> &SessionId {
        &self.inner.id
    }
    pub fn dir(&self) -> Option<&Path> {
        self.inner.dir.as_deref()
    }
    pub fn snapshot_store(&self) -> Option<crate::SnapshotStore> {
        Some(crate::SnapshotStore::new(
            self.inner.store.clone(),
            self.inner.id.clone(),
        ))
    }
    pub fn config(&self) -> Option<&SessionConfig> {
        self.inner.config.as_ref()
    }
    pub fn meta(&self) -> SessionMeta {
        read_lock(&self.inner.meta).clone()
    }
    pub fn derive_messages(&self, policy: &ProjectionPolicy) -> Vec<ChatMessage> {
        let missing: Vec<ImageRef> = {
            let events = read_lock(&self.inner.events);
            let cache = read_lock(&self.inner.image_cache);
            let mut missing: Vec<ImageRef> = Vec::new();
            for logged in events.iter() {
                if let SessionEvent::UserMessage { content, .. } = &logged.event {
                    for image in image_refs(content) {
                        if !cache.contains_key(&image.blob_key)
                            && !missing.iter().any(|seen| seen.blob_key == image.blob_key)
                        {
                            missing.push(image.clone());
                        }
                    }
                }
            }
            missing
        };
        for image in &missing {
            self.load_image(image);
        }
        let events = read_lock(&self.inner.events);
        let cache = read_lock(&self.inner.image_cache);
        derive_messages_with_images(&events, policy, &|image| {
            cache.get(&image.blob_key).cloned()
        })
    }
    pub async fn put_image(&self, base64: String, mime_type: ImageMime) -> Result<String> {
        let data: Arc<str> = Arc::from(base64);
        let blobs = BlobStore::new(self.inner.store.clone(), self.inner.id.clone());
        let key = storage::blocking({
            let data = data.clone();
            move || blobs.put_image(&data, mime_type)
        })
        .await?;
        write_lock(&self.inner.image_cache).insert(key.clone(), data);
        Ok(key)
    }
    fn load_image(&self, image: &ImageRef) {
        if !is_image_blob_key(&image.blob_key) {
            return;
        }
        let blobs = BlobStore::new(self.inner.store.clone(), self.inner.id.clone());
        let Ok(Some(data)) = blobs.get(&image.blob_key) else {
            return;
        };
        write_lock(&self.inner.image_cache).insert(image.blob_key.clone(), Arc::from(data));
    }
    pub fn search_events(&self, query: &str, limit: usize) -> Result<Vec<LoggedEvent>> {
        let Some(fts) = fts_query(query) else {
            return Ok(Vec::new());
        };
        let limit = i64::try_from(limit.max(1))?;
        self.inner.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT e.seq, e.payload_json, e.ts_ms
                 FROM session_events_fts
                 JOIN session_events e
                   ON e.session_id = session_events_fts.session_id
                  AND e.seq = session_events_fts.seq
                 WHERE session_events_fts.session_id = ?1
                   AND session_events_fts MATCH ?2
                 ORDER BY e.seq
                 LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![self.inner.id.as_str(), fts, limit], |row| {
                let seq = Seq(row.get(0)?);
                let raw: String = row.get(1)?;
                let ts_ms = u64::try_from(row.get::<_, i64>(2)?).unwrap_or(0);
                Ok((seq, raw, ts_ms))
            })?;
            let mut events = Vec::new();
            for row in rows {
                let (seq, raw, ts_ms) = row?;
                let event = serde_json::from_str(&raw)
                    .with_context(|| format!("decode session event {}", seq.0))?;
                events.push(LoggedEvent { seq, event, ts_ms });
            }
            Ok(events)
        })
    }
    pub fn latest_closed_turn(&self) -> Option<TurnId> {
        let events = read_lock(&self.inner.events);
        latest_closed_turn_in_events(&events)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryHit {
    pub session_id: SessionId,
    pub seq: Seq,
    pub ts_ms: u64,
    pub event_type: String,
    pub snippet: String,
}

pub fn search_project_history(
    root: &Path,
    project_root: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<HistoryHit>> {
    let Some(store) = storage::read_only(root)? else {
        return Ok(Vec::new());
    };
    search_project_history_in(&store, project_root, query, limit)
}

pub fn search_project_history_in(
    store: &Store,
    project_root: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<HistoryHit>> {
    let Some(fts) = fts_query(query) else {
        return Ok(Vec::new());
    };
    let root = normalize_history_root(project_root)?;
    let (slash, backslash) = history_prefixes(&root);
    let limit = i64::try_from(limit.clamp(1, 50))?;
    store.read(|conn| {
        let mut stmt = conn.prepare(
            "SELECT e.session_id, e.seq, e.ts_ms, e.event_type,
                    snippet(session_events_fts, 2, '[', ']', '...', 16),
                    bm25(session_events_fts) AS score
             FROM session_events_fts
             JOIN session_events e
               ON e.session_id = session_events_fts.session_id
              AND e.seq = session_events_fts.seq
             JOIN sessions s ON s.id = e.session_id
             WHERE (s.project_root = ?1
                    OR s.project_root LIKE ?2 ESCAPE '\\'
                    OR s.project_root LIKE ?3 ESCAPE '\\')
               AND e.event_type <> 'system_message'
               AND session_events_fts MATCH ?4
             ORDER BY score, e.ts_ms DESC
             LIMIT ?5",
        )?;
        let rows = stmt.query_map(params![root, slash, backslash, fts, limit], |row| {
            Ok(HistoryHit {
                session_id: SessionId::from_raw(row.get::<_, String>(0)?),
                seq: Seq(row.get(1)?),
                ts_ms: u64::try_from(row.get::<_, i64>(2)?).unwrap_or(0),
                event_type: row.get(3)?,
                snippet: row.get(4)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(anyhow::Error::from)
    })
}

pub fn history_event_text(
    root: &Path,
    project_root: &str,
    session_id: &str,
    seq: u64,
) -> Result<Option<String>> {
    let Some(store) = storage::read_only(root)? else {
        return Ok(None);
    };
    history_event_text_in(&store, project_root, session_id, seq)
}

pub fn history_event_text_in(
    store: &Store,
    project_root: &str,
    session_id: &str,
    seq: u64,
) -> Result<Option<String>> {
    let root = normalize_history_root(project_root)?;
    let (slash, backslash) = history_prefixes(&root);
    let payload: Option<String> = store.read(|conn| {
        Ok(conn
            .query_row(
                "SELECT e.payload_json
                 FROM session_events e
                 JOIN sessions s ON s.id = e.session_id
                 WHERE e.session_id = ?1 AND e.seq = ?2
                   AND (s.project_root = ?3
                        OR s.project_root LIKE ?4 ESCAPE '\\'
                        OR s.project_root LIKE ?5 ESCAPE '\\')",
                params![session_id, i64::try_from(seq)?, root, slash, backslash],
                |row| row.get(0),
            )
            .optional()?)
    })?;
    Ok(payload.map(|raw| render_event_text(&raw)))
}

fn render_event_text(payload_json: &str) -> String {
    let Ok(event) = serde_json::from_str::<SessionEvent>(payload_json) else {
        return truncate_history_text(payload_json);
    };
    let mut parts: Vec<String> = Vec::new();
    match event {
        SessionEvent::UserMessage { content, .. } => {
            push_content(&content, &mut parts);
        }
        SessionEvent::AssistantMessage {
            content,
            tool_calls,
            ..
        } => {
            push_content(&content, &mut parts);
            for call in tool_calls {
                parts.push(format!("{}({})", call.name, call.args));
            }
        }
        SessionEvent::ToolCall { name, args, .. } => {
            parts.push(format!("{name}({args})"));
        }
        SessionEvent::ToolResult { output, .. } => {
            parts.push(output.stdout);
            parts.push(output.stderr);
            if let Some(hint) = output.hint {
                parts.push(hint);
            }
        }
        SessionEvent::CompactionSummary { summary, .. } => parts.push(summary),
        SessionEvent::Error { message, .. } => parts.push(message),
        SessionEvent::AssistantAttempt { error, .. } => parts.push(error),
        SessionEvent::QuestionAsked { questions, .. } => {
            for question in questions {
                parts.push(question.question);
            }
        }
        SessionEvent::QuestionAnswered { answers, .. } => {
            for answer in answers.into_iter().flatten() {
                parts.push(format!("{}: {}", answer.header, answer.selected.join(", ")));
            }
        }
        SessionEvent::HookFired {
            event, decision, ..
        } => {
            parts.push(format!("{event}: {decision}"));
        }
        _ => {}
    }
    parts.retain(|part| !part.trim().is_empty());
    truncate_history_text(&parts.join("\n"))
}

fn push_content(content: &[ContentBlock], out: &mut Vec<String>) {
    for block in content {
        if let ContentBlock::Text(text) = block {
            out.push(text.clone());
        }
    }
}

fn truncate_history_text(text: &str) -> String {
    const MAX_BYTES: usize = 8 * 1024;
    if text.len() <= MAX_BYTES {
        return text.to_string();
    }
    let end = meerai_core::text::floor_char_boundary(text, MAX_BYTES);
    format!("{}…", &text[..end])
}

fn normalize_history_root(project_root: &str) -> Result<String> {
    let trimmed = project_root.trim();
    anyhow::ensure!(!trimmed.is_empty(), "history project root is empty");
    let trimmed = trimmed.trim_end_matches(['/', '\\']);
    Ok(if trimmed.is_empty() {
        "/".to_string()
    } else {
        trimmed.to_string()
    })
}

fn history_prefixes(root: &str) -> (String, String) {
    if root == "/" {
        return ("/%".to_string(), "/%".to_string());
    }
    let escaped = escape_like(root);
    (format!("{escaped}/%"), format!("{escaped}\\\\%"))
}

fn escape_like(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

pub(super) fn fts_query(query: &str) -> Option<String> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .filter(|token| !matches!(*token, "AND" | "OR" | "NOT" | "NEAR"))
        .map(|token| format!("\"{}\"", token.replace('"', "\"\"")))
        .collect();
    (!tokens.is_empty()).then(|| tokens.join(" "))
}
