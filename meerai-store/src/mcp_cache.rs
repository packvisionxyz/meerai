use anyhow::{Context, Result};
use meerai_core::env::now_millis;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::Store;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CachedMcpTool {
    pub server: String,
    pub name: String,
    pub description: String,
    pub schema: serde_json::Value,
    pub read_only: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpCacheEntry {
    pub workspace: String,
    pub server: String,
    pub tools: Vec<CachedMcpTool>,
    pub updated_at_ms: u64,
}

pub struct McpCacheRepo<'a> {
    store: &'a Store,
}

impl Store {
    pub fn mcp_cache(&self) -> McpCacheRepo<'_> {
        McpCacheRepo { store: self }
    }
}

impl McpCacheRepo<'_> {
    pub fn upsert_server_tools(
        &self,
        workspace: &str,
        server: &str,
        tools: &[CachedMcpTool],
    ) -> Result<()> {
        let json = serde_json::to_string(tools)?;
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO mcp_tool_cache (workspace, server, tools_json, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(workspace, server) DO UPDATE SET
                   tools_json = excluded.tools_json,
                   updated_at_ms = excluded.updated_at_ms",
                params![workspace, server, json, ts],
            )
            .context("upsert mcp_tool_cache row")?;
            Ok(())
        })
    }

    pub fn list_workspace_tools(
        &self,
        workspace: &str,
        server: Option<&str>,
    ) -> Result<Vec<CachedMcpTool>> {
        let entries = self.list_workspace_entries(workspace)?;
        Ok(entries
            .into_iter()
            .filter(|entry| server.is_none_or(|target| entry.server == target))
            .flat_map(|entry| entry.tools)
            .collect())
    }

    pub fn list_workspace_entries(&self, workspace: &str) -> Result<Vec<McpCacheEntry>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT workspace, server, tools_json, updated_at_ms
                 FROM mcp_tool_cache
                 WHERE workspace = ?1
                 ORDER BY server ASC",
            )?;
            let rows = stmt.query_map([workspace], |row| {
                let ws: String = row.get(0)?;
                let server: String = row.get(1)?;
                let json: String = row.get(2)?;
                let ts: i64 = row.get(3)?;
                Ok((ws, server, json, ts))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (ws, server, json, ts) = row?;
                let tools: Vec<CachedMcpTool> = serde_json::from_str(&json).unwrap_or_default();
                let updated_at_ms = u64::try_from(ts.max(0)).unwrap_or(0);
                out.push(McpCacheEntry {
                    workspace: ws,
                    server,
                    tools,
                    updated_at_ms,
                });
            }
            Ok(out)
        })
    }

    pub fn get_server_tools(
        &self,
        workspace: &str,
        server: &str,
    ) -> Result<Option<Vec<CachedMcpTool>>> {
        self.store.read(|conn| {
            let json: Option<String> = conn
                .query_row(
                    "SELECT tools_json FROM mcp_tool_cache WHERE workspace = ?1 AND server = ?2",
                    params![workspace, server],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(json.and_then(|raw| serde_json::from_str(&raw).ok()))
        })
    }

    pub fn delete_server_tools(&self, workspace: &str, server: &str) -> Result<()> {
        self.store.immediate(|tx| {
            tx.execute(
                "DELETE FROM mcp_tool_cache WHERE workspace = ?1 AND server = ?2",
                params![workspace, server],
            )?;
            Ok(())
        })
    }

    pub fn delete_workspace_tools(&self, workspace: &str) -> Result<()> {
        self.store.immediate(|tx| {
            tx.execute(
                "DELETE FROM mcp_tool_cache WHERE workspace = ?1",
                [workspace],
            )?;
            Ok(())
        })
    }
}
