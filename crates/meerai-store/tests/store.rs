use anyhow::Result;
use meerai_store::Store;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tempfile::TempDir;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Settings {
    model: String,
}

fn drop_studio_tables(conn: &Connection) -> Result<()> {
    for table in [
        "studio_history_docs_fts",
        "studio_history_docs",
        "studio_cr_log_fts",
        "studio_cr_log_entries",
        "studio_project_repos",
        "studio_permission_requests",
        "studio_threads",
        "studio_playtest_runs",
        "studio_snapshots",
        "studio_eval_runs",
        "studio_asset_edges",
        "studio_generation_jobs",
        "studio_assets",
        "studio_worker_configs",
        "studio_project_links",
        "studio_projects",
    ] {
        conn.execute(&format!("DROP TABLE IF EXISTS {table}"), [])?;
    }
    Ok(())
}

#[test]
fn store_config_head_guard_and_v1_to_head_migration() -> Result<()> {
    let dir = TempDir::new()?;
    let cfg_path = dir.path().join("store.db");
    let store = Store::open(&cfg_path)?;
    let config = store.clone().config();
    assert_eq!(config.get::<Settings>("settings")?, None);
    config.set(
        "settings",
        &Settings {
            model: "first".into(),
        },
    )?;
    assert_eq!(
        config.get::<Settings>("settings")?,
        Some(Settings {
            model: "first".into(),
        }),
    );
    assert!(config.get::<String>("settings").is_err());
    config.set("settings", "replacement")?;
    drop(config);
    drop(store);
    let reopened = Store::open(&cfg_path)?;
    assert_eq!(
        reopened.config().get::<String>("settings")?,
        Some("replacement".into()),
    );
    reopened.read(|conn| {
        let journal: String = conn.pragma_query_value(None, "journal_mode", |row| row.get(0))?;
        assert_eq!(journal, "wal");
        for (pragma, expected) in [
            ("user_version", 26),
            ("synchronous", 1),
            ("foreign_keys", 1),
            ("busy_timeout", 15000),
            ("recursive_triggers", 1),
        ] {
            let value: i64 = conn.pragma_query_value(None, pragma, |row| row.get(0))?;
            assert_eq!(value, expected, "{pragma}");
        }
        let version: String = conn.query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(version, "26");
        conn.pragma_update(None, "user_version", 42)?;
        Ok(())
    })?;
    drop(reopened);
    let Err(err) = Store::open(&cfg_path) else {
        panic!("unknown schema was accepted");
    };
    assert!(format!("{err:#}").contains("unsupported SQLite store schema version 42"));

    let mig_path = dir.path().join("migrate.db");
    drop(Store::open(&mig_path)?);
    let conn = Connection::open(&mig_path)?;
    for table in [
        "hub_env_requests",
        "hub_env_entries",
        "hub_connector_items",
        "hub_connector_state",
        "hub_webhook_dedup",
        "hub_signals",
        "hub_escalated_questions",
        "hub_permission_requests",
        "hub_workspace_links",
        "hub_runs",
        "hub_tasks",
        "hub_triggers",
        "hub_agents",
    ] {
        conn.execute(&format!("DROP TABLE IF EXISTS {table}"), [])?;
    }
    conn.execute("DROP TABLE hub_workspace_dirs", [])?;
    conn.execute("DROP TABLE hub_workspaces", [])?;
    conn.execute("DROP INDEX usage_ledger_by_agent_time", [])?;
    conn.execute("DROP INDEX sessions_by_agent", [])?;
    conn.execute("DROP INDEX sessions_by_agent_thread_key", [])?;
    conn.execute("ALTER TABLE sessions DROP COLUMN external_thread_key", [])?;
    conn.execute("ALTER TABLE sessions DROP COLUMN agent_id", [])?;
    conn.execute("ALTER TABLE sessions DROP COLUMN provider", [])?;
    conn.execute("ALTER TABLE sessions DROP COLUMN effort", [])?;
    conn.execute("ALTER TABLE sessions DROP COLUMN temperature", [])?;
    conn.execute("DROP INDEX IF EXISTS project_memories_by_scope", [])?;
    conn.execute("ALTER TABLE project_memories DROP COLUMN scope", [])?;
    drop_studio_tables(&conn)?;
    conn.pragma_update(None, "user_version", 1)?;
    conn.execute(
        "UPDATE meta SET value = '1' WHERE key = 'schema_version'",
        [],
    )?;
    drop(conn);
    let migrated = Store::open(&mig_path)?;
    migrated.read(|conn| {
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        assert_eq!(version, 26);
        conn.execute(
            "SELECT provider, agent_id, external_thread_key, effort, temperature FROM sessions LIMIT 0",
            [],
        )?;
        conn.execute("SELECT id, effort, temperature FROM hub_agents LIMIT 0", [])?;
        conn.execute("SELECT id FROM hub_tasks LIMIT 0", [])?;
        conn.execute("SELECT from_workspace FROM hub_workspace_links LIMIT 0", [])?;
        conn.execute(
            "SELECT id, path, state, default_effort, default_temperature FROM hub_workspaces LIMIT 0",
            [],
        )?;
        conn.execute(
            "SELECT workspace_id, path, can_read, can_edit FROM hub_workspace_dirs LIMIT 0",
            [],
        )?;
        Ok(())
    })?;
    Ok(())
}
