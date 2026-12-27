use anyhow::{Context, Result, ensure};
use meerai_core::env::now_millis;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackSourceKind {
    Git,
    Local,
}

impl PackSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Git => "git",
            Self::Local => "local",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "git" => Ok(Self::Git),
            "local" => Ok(Self::Local),
            other => anyhow::bail!("unknown pack source kind: {other}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPack {
    pub id: String,
    pub source_kind: PackSourceKind,
    pub source_uri: String,
    pub pinned_rev: String,
    pub manifest_json: String,
    pub enabled: bool,
    pub trusted: bool,
    pub installed_at_ms: u64,
    pub updated_at_ms: u64,
}

impl Store {
    pub fn packs(&self) -> PackRepo {
        PackRepo {
            store: self.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PackRepo {
    store: Store,
}

impl PackRepo {
    pub fn list(&self) -> Result<Vec<InstalledPack>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, source_kind, source_uri, pinned_rev, manifest_json, enabled, trusted,
                        installed_at_ms, updated_at_ms
                 FROM installed_packs ORDER BY id",
            )?;
            let rows = stmt.query_map([], pack_row)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    pub fn get(&self, id: &str) -> Result<Option<InstalledPack>> {
        self.store.read(|conn| {
            Ok(conn
                .query_row(
                    "SELECT id, source_kind, source_uri, pinned_rev, manifest_json, enabled,
                            trusted, installed_at_ms, updated_at_ms
                     FROM installed_packs WHERE id = ?1",
                    [id],
                    pack_row,
                )
                .optional()?)
        })
    }

    pub fn upsert(&self, pack: &InstalledPack) -> Result<()> {
        validate_pack(pack)?;
        let now = now_millis();
        let stored = pack.clone();
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO installed_packs
                 (id, source_kind, source_uri, pinned_rev, manifest_json, enabled, trusted,
                  installed_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET
                    source_kind = excluded.source_kind,
                    source_uri = excluded.source_uri,
                    pinned_rev = excluded.pinned_rev,
                    manifest_json = excluded.manifest_json,
                    enabled = excluded.enabled,
                    trusted = excluded.trusted,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    stored.id,
                    stored.source_kind.as_str(),
                    stored.source_uri,
                    stored.pinned_rev,
                    stored.manifest_json,
                    stored.enabled,
                    stored.trusted,
                    i64::try_from(stored.installed_at_ms)?,
                    i64::try_from(now)?,
                ],
            )?;
            Ok(())
        })
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<bool> {
        self.set_flag(id, "enabled", enabled)
    }

    pub fn set_trusted(&self, id: &str, trusted: bool) -> Result<bool> {
        self.set_flag(id, "trusted", trusted)
    }

    pub fn pin(&self, id: &str, rev: &str) -> Result<bool> {
        let rev = rev.trim();
        ensure!(!rev.is_empty(), "pack revision must not be empty");
        let now = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            let updated = tx.execute(
                "UPDATE installed_packs SET pinned_rev = ?1, updated_at_ms = ?2 WHERE id = ?3",
                params![rev, now, id],
            )?;
            Ok(updated == 1)
        })
    }

    pub fn remove(&self, id: &str) -> Result<bool> {
        self.store.immediate(|tx| {
            let removed = tx.execute("DELETE FROM installed_packs WHERE id = ?1", [id])?;
            Ok(removed == 1)
        })
    }

    fn set_flag(&self, id: &str, column: &str, value: bool) -> Result<bool> {
        let sql = match column {
            "enabled" => {
                "UPDATE installed_packs SET enabled = ?1, updated_at_ms = ?2 WHERE id = ?3"
            }
            "trusted" => {
                "UPDATE installed_packs SET trusted = ?1, updated_at_ms = ?2 WHERE id = ?3"
            }
            other => anyhow::bail!("unknown pack flag: {other}"),
        };
        let now = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            let updated = tx.execute(sql, params![value, now, id])?;
            Ok(updated == 1)
        })
    }
}

fn validate_pack(pack: &InstalledPack) -> Result<()> {
    ensure!(!pack.id.trim().is_empty(), "pack id must not be empty");
    ensure!(
        !pack.source_uri.trim().is_empty(),
        "pack source must not be empty"
    );
    ensure!(
        !pack.pinned_rev.trim().is_empty(),
        "pack revision must not be empty"
    );
    if !pack.manifest_json.trim().is_empty() {
        serde_json::from_str::<serde_json::Value>(&pack.manifest_json)
            .context("pack manifest is not valid JSON")?;
    }
    Ok(())
}

fn pack_row(row: &Row<'_>) -> rusqlite::Result<InstalledPack> {
    let kind: String = row.get(1)?;
    let source_kind = PackSourceKind::parse(&kind).map_err(|_| {
        rusqlite::Error::FromSqlConversionFailure(
            1,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("unknown pack source kind: {kind}"),
            )),
        )
    })?;
    let installed: i64 = row.get(7)?;
    let updated: i64 = row.get(8)?;
    Ok(InstalledPack {
        id: row.get(0)?,
        source_kind,
        source_uri: row.get(2)?,
        pinned_rev: row.get(3)?,
        manifest_json: row.get(4)?,
        enabled: row.get(5)?,
        trusted: row.get(6)?,
        installed_at_ms: installed.max(0) as u64,
        updated_at_ms: updated.max(0) as u64,
    })
}
