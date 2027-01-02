use std::collections::hash_map::DefaultHasher;
use std::fmt::Write;
use std::hash::{Hash, Hasher};

use anyhow::{Context, Result};
use meerai_core::env::now_millis;
use meerai_core::text::{ceil_char_boundary, floor_char_boundary};
use meerai_store::Store;
use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::event::ImageMime;
use crate::ids::SessionId;

const IMAGE_KEY_PREFIX: &str = "image-";

#[derive(Clone)]
pub struct BlobStore {
    store: Store,
    session_id: SessionId,
}

impl BlobStore {
    pub fn new(store: Store, session_id: SessionId) -> Self {
        Self { store, session_id }
    }

    pub fn put(&self, content: &str) -> Result<String> {
        let key = blob_key(content);
        self.put_keyed(&key, content)?;
        Ok(key)
    }

    pub fn put_image(&self, base64: &str, mime: ImageMime) -> Result<String> {
        let key = image_blob_key(base64, mime);
        self.put_keyed(&key, base64)?;
        Ok(key)
    }

    pub fn copy_into(&self, target: &BlobStore, keys: &[String]) -> Result<()> {
        for key in keys {
            let stored: Option<(i64, Vec<u8>)> = self.store.read(|conn| {
                Ok(conn
                    .query_row(
                        "SELECT byte_len, content_zstd FROM session_blobs WHERE session_id = ?1 AND blob_key = ?2",
                        params![self.session_id.as_str(), key],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?)
            })?;
            let Some((byte_len, compressed)) = stored else {
                continue;
            };
            target.insert_compressed(key, byte_len, &compressed)?;
        }
        Ok(())
    }

    fn put_keyed(&self, key: &str, content: &str) -> Result<()> {
        let compressed =
            zstd::stream::encode_all(content.as_bytes(), 3).context("compress session blob")?;
        let byte_len = i64::try_from(content.len())?;
        self.insert_compressed(key, byte_len, &compressed)
    }

    fn insert_compressed(&self, key: &str, byte_len: i64, compressed: &[u8]) -> Result<()> {
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO session_blobs (session_id, blob_key, byte_len, content_zstd, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(session_id, blob_key) DO UPDATE SET
                    byte_len = excluded.byte_len,
                    content_zstd = excluded.content_zstd,
                    created_at_ms = excluded.created_at_ms",
                params![
                    self.session_id.as_str(),
                    key,
                    byte_len,
                    compressed,
                    now_millis() as i64
                ],
            )?;
            Ok(())
        })
    }

    pub fn get(&self, key: &str) -> Result<Option<String>> {
        let stored: Option<Vec<u8>> = self.store.read(|conn| {
            Ok(conn
                .query_row(
                    "SELECT content_zstd FROM session_blobs WHERE session_id = ?1 AND blob_key = ?2",
                    params![self.session_id.as_str(), key],
                    |row| row.get(0),
                )
                .optional()?)
        })?;
        stored
            .map(|bytes| {
                let decoded = zstd::stream::decode_all(bytes.as_slice())
                    .context("decompress spilled output")?;
                String::from_utf8(decoded).context("spilled output is not valid UTF-8")
            })
            .transpose()
    }

    pub fn list(&self) -> Result<Vec<(String, u64)>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT blob_key, byte_len FROM session_blobs
                 WHERE session_id = ?1 ORDER BY created_at_ms DESC, blob_key",
            )?;
            let rows = stmt.query_map([self.session_id.as_str()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, u64>(1)?))
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }
}

pub enum SpillOutcome {
    Unchanged {
        text: String,
    },
    Spilled {
        retained: String,
        bytes_omitted: u64,
        blob_key: String,
    },
    Failed {
        text: String,
        warning: String,
    },
}

impl SpillOutcome {
    pub fn text(&self) -> &str {
        match self {
            Self::Unchanged { text } | Self::Failed { text, .. } => text,
            Self::Spilled { retained, .. } => retained,
        }
    }

    pub fn into_text(self) -> String {
        match self {
            Self::Unchanged { text } | Self::Failed { text, .. } => text,
            Self::Spilled { retained, .. } => retained,
        }
    }

    pub fn bytes_omitted(&self) -> u64 {
        match self {
            Self::Spilled { bytes_omitted, .. } => *bytes_omitted,
            Self::Unchanged { .. } | Self::Failed { .. } => 0,
        }
    }

    pub fn blob_key(&self) -> Option<&str> {
        match self {
            Self::Spilled { blob_key, .. } => Some(blob_key),
            Self::Unchanged { .. } | Self::Failed { .. } => None,
        }
    }

    pub fn warning(&self) -> Option<&str> {
        match self {
            Self::Failed { warning, .. } => Some(warning),
            Self::Unchanged { .. } | Self::Spilled { .. } => None,
        }
    }
}

pub const IMAGE_TOKEN_ESTIMATE: u64 = 1_600;

pub fn estimate_tokens(text: &str) -> u64 {
    (text.chars().count() as u64).div_ceil(4)
}

pub async fn apply_spill(text: &str, budget_tokens: u64, blobs: &BlobStore) -> SpillOutcome {
    if estimate_tokens(text) <= budget_tokens {
        return SpillOutcome::Unchanged {
            text: text.to_string(),
        };
    }

    let budget_bytes = budget_tokens.saturating_mul(4) as usize;
    let head_end = head_boundary(text, budget_bytes / 2);
    let tail_start = tail_boundary(text, budget_bytes - budget_bytes / 2).max(head_end);
    let middle = &text[head_end..tail_start];
    if middle.is_empty() {
        return SpillOutcome::Unchanged {
            text: text.to_string(),
        };
    }

    let bytes_omitted = middle.len() as u64;
    let stored = tokio::task::spawn_blocking({
        let blobs = blobs.clone();
        let content = text.to_string();
        move || blobs.put(&content)
    })
    .await;

    match stored {
        Ok(Ok(key)) => {
            let notice = format!(
                "(Omitted {bytes_omitted} bytes. Full result stored as blob {key}; open the context \
                 blob viewer to inspect it.)"
            );
            let mut retained =
                String::with_capacity(head_end + notice.len() + text.len() - tail_start);
            retained.push_str(&text[..head_end]);
            if !retained.is_empty() && !retained.ends_with('\n') {
                retained.push('\n');
            }
            retained.push_str(&notice);
            retained.push('\n');
            retained.push_str(&text[tail_start..]);
            SpillOutcome::Spilled {
                retained,
                bytes_omitted,
                blob_key: key,
            }
        }
        Ok(Err(err)) => SpillOutcome::Failed {
            text: text.to_string(),
            warning: format!("failed to store spilled output: {err}"),
        },
        Err(err) => SpillOutcome::Failed {
            text: text.to_string(),
            warning: format!("failed to store spilled output: {err}"),
        },
    }
}

pub fn is_image_blob_key(key: &str) -> bool {
    key.starts_with(IMAGE_KEY_PREFIX)
}

fn image_blob_key(base64: &str, mime: ImageMime) -> String {
    let digest = Sha256::digest(base64.as_bytes());
    let mut key = String::with_capacity(IMAGE_KEY_PREFIX.len() + digest.len() * 2 + 5);
    key.push_str(IMAGE_KEY_PREFIX);
    for byte in digest {
        let _ = write!(key, "{byte:02x}");
    }
    key.push('.');
    key.push_str(mime.extension());
    key
}

fn blob_key(content: &str) -> String {
    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    format!("{:016x}-{}.txt", hasher.finish(), content.len())
}

fn head_boundary(text: &str, limit: usize) -> usize {
    if text.len() <= limit {
        return text.len();
    }
    let mut end = 0;
    for line in text.split_inclusive('\n') {
        let next = end + line.len();
        if next > limit {
            break;
        }
        end = next;
    }
    if end == 0 {
        floor_char_boundary(text, limit)
    } else {
        end
    }
}

fn tail_boundary(text: &str, limit: usize) -> usize {
    if text.len() <= limit {
        return 0;
    }
    let target = ceil_char_boundary(text, text.len() - limit);
    match text[target..].find('\n') {
        Some(offset) => target + offset + 1,
        None => target,
    }
}
