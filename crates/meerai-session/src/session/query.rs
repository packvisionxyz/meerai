use super::fork::latest_closed_turn_in_events;
use super::*;
use crate::blob::is_image_blob_key;
use crate::event::{ImageMime, ImageRef};
use crate::projection::{derive_messages_with_images, image_refs};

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

pub(super) fn fts_query(query: &str) -> Option<String> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .filter(|token| !matches!(*token, "AND" | "OR" | "NOT" | "NEAR"))
        .map(|token| format!("\"{}\"", token.replace('"', "\"\"")))
        .collect();
    (!tokens.is_empty()).then(|| tokens.join(" "))
}
