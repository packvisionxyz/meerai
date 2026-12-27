use std::path::Path;

use anyhow::{Result, bail};
use meerai_store::Store;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tempfile::TempDir;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Settings {
    model: String,
}

#[test]
fn typed_config_persists_and_upserts() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("store.db");
    let store = Store::open(&path)?;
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
    assert_eq!(
        Store::open(&path)?.config().get::<String>("settings")?,
        Some("replacement".into()),
    );
    Ok(())
}

fn drop_studio_tables(conn: &Connection) -> Result<()> {
    for table in [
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
fn initializes_head_and_refuses_unknown_versions() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("store.db");
    let store = Store::open(&path)?;
    store.read(|conn| {
        let journal: String = conn.pragma_query_value(None, "journal_mode", |row| row.get(0))?;
        assert_eq!(journal, "wal");
        for (pragma, expected) in [
            ("user_version", 24),
            ("synchronous", 1),
            ("foreign_keys", 1),
            ("busy_timeout", 5000),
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
        assert_eq!(version, "24");
        conn.pragma_update(None, "user_version", 42)?;
        Ok(())
    })?;
    drop(store);
    let Err(err) = Store::open(path) else {
        panic!("unknown schema was accepted");
    };
    assert!(format!("{err:#}").contains("unsupported SQLite store schema version 42"));
    Ok(())
}

#[test]
fn migrates_v1_sessions_to_head_with_provider_and_hub_columns() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("store.db");
    drop(Store::open(&path)?);
    let conn = Connection::open(&path)?;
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
    let store = Store::open(&path)?;
    store.read(|conn| {
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        assert_eq!(version, 24);
        conn.execute(
            "SELECT provider, agent_id, external_thread_key FROM sessions LIMIT 0",
            [],
        )?;
        Ok(())
    })?;
    Ok(())
}

#[test]
fn migrates_v2_to_head_with_hub_tables() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("store.db");
    drop(Store::open(&path)?);
    let conn = Connection::open(&path)?;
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
    conn.execute("ALTER TABLE sessions DROP COLUMN effort", [])?;
    conn.execute("ALTER TABLE sessions DROP COLUMN temperature", [])?;
    conn.execute("DROP INDEX IF EXISTS project_memories_by_scope", [])?;
    conn.execute("ALTER TABLE project_memories DROP COLUMN scope", [])?;
    drop_studio_tables(&conn)?;
    conn.pragma_update(None, "user_version", 2)?;
    conn.execute(
        "UPDATE meta SET value = '2' WHERE key = 'schema_version'",
        [],
    )?;
    drop(conn);
    let store = Store::open(&path)?;
    store.read(|conn| {
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        assert_eq!(version, 24);
        conn.execute("SELECT id FROM hub_agents LIMIT 0", [])?;
        conn.execute("SELECT id FROM hub_tasks LIMIT 0", [])?;
        conn.execute("SELECT from_workspace FROM hub_workspace_links LIMIT 0", [])?;
        Ok(())
    })?;
    Ok(())
}

#[test]
fn migrates_v3_to_head_with_sampling_and_workspace_tables() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("store.db");
    drop(Store::open(&path)?);
    let conn = Connection::open(&path)?;
    for table in [
        "hub_env_requests",
        "hub_env_entries",
        "hub_connector_items",
        "hub_connector_state",
        "hub_webhook_dedup",
        "hub_signals",
        "hub_escalated_questions",
        "hub_permission_requests",
        "hub_workspace_dirs",
        "hub_workspaces",
    ] {
        conn.execute(&format!("DROP TABLE IF EXISTS {table}"), [])?;
    }
    conn.execute("ALTER TABLE sessions DROP COLUMN effort", [])?;
    conn.execute("ALTER TABLE sessions DROP COLUMN temperature", [])?;
    conn.execute("ALTER TABLE hub_agents DROP COLUMN effort", [])?;
    conn.execute("ALTER TABLE hub_agents DROP COLUMN temperature", [])?;
    conn.execute("ALTER TABLE hub_agents DROP COLUMN capabilities_json", [])?;
    conn.execute("ALTER TABLE hub_agents DROP COLUMN cost_window", [])?;
    conn.execute("ALTER TABLE hub_triggers DROP COLUMN timezone", [])?;
    conn.execute("DROP INDEX IF EXISTS project_memories_by_scope", [])?;
    conn.execute("ALTER TABLE project_memories DROP COLUMN scope", [])?;
    drop_studio_tables(&conn)?;
    conn.pragma_update(None, "user_version", 3)?;
    conn.execute(
        "UPDATE meta SET value = '3' WHERE key = 'schema_version'",
        [],
    )?;
    drop(conn);
    let store = Store::open(&path)?;
    store.read(|conn| {
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        assert_eq!(version, 24);
        conn.execute("SELECT effort, temperature FROM sessions LIMIT 0", [])?;
        conn.execute("SELECT effort, temperature FROM hub_agents LIMIT 0", [])?;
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

#[test]
fn wal_reader_sees_only_committed_changes_and_failed_writes_roll_back() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("store.db");
    let writer = Store::open(&path)?;
    writer.config().set("state", "old")?;
    let reader = Store::open(&path)?;
    writer.immediate(|tx| {
        tx.execute("UPDATE user_config SET json_value = '\"new\"'", [])?;
        assert_eq!(
            reader.config().get::<String>("state")?.as_deref(),
            Some("old")
        );
        Ok(())
    })?;
    assert_eq!(
        reader.config().get::<String>("state")?.as_deref(),
        Some("new")
    );
    let result = writer.immediate::<()>(|tx| {
        tx.execute("DELETE FROM user_config", [])?;
        bail!("abort write");
    });
    assert_eq!(result.unwrap_err().to_string(), "abort write");
    assert_eq!(
        reader.config().get::<String>("state")?.as_deref(),
        Some("new")
    );
    Ok(())
}

fn count(conn: &Connection, query: &str) -> Result<i64> {
    Ok(conn.query_row(query, [], |row| row.get(0))?)
}

#[test]
fn fts_tracks_replacements_updates_and_cascades() -> Result<()> {
    let store = Store::open(":memory:")?;
    store.immediate(|tx| {
        tx.execute_batch(
            r#"INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES ('s', '/project', '/project', 0, 0);
               INSERT INTO session_events VALUES
                 ('s', 1, 0, 'user_message', NULL, '{"text":"SQLite \u03bb zebra"}');
               INSERT INTO project_memories (id, project_root, kind, title, body,
                     source_session_id, created_at_ms, updated_at_ms)
                 VALUES ('m', '/project', 'fact', 'Database', 'A persistent memory', 's', 0, 0);
               INSERT INTO session_blobs VALUES ('s', 'blob', 1, x'00', 0);
               INSERT INTO session_snapshots VALUES ('s', 'turn', 'file', 0, NULL, 0);
               INSERT INTO usage_ledger (session_id, provider, model, prompt_tokens,
                     completion_tokens, cached_tokens, ts_ms) VALUES ('s', 'p', 'm', 1, 1, 0, 0);"#,
        )?;
        Ok(())
    })?;
    store.read(|conn| {
        assert_eq!(count(conn, "SELECT count(*) FROM session_events_fts WHERE session_events_fts MATCH 'λ zebra'")?, 1);
        assert_eq!(count(conn, "SELECT count(*) FROM project_memories_fts WHERE project_memories_fts MATCH 'Database memory'")?, 1);
        Ok(())
    })?;
    store.immediate(|tx| {
        tx.execute_batch(
            "INSERT OR REPLACE INTO session_events VALUES
                ('s', 1, 0, 'user_message', NULL, '{\"text\":\"leopard\"}');
             UPDATE session_events SET seq = 2 WHERE session_id = 's' AND seq = 1;
             UPDATE project_memories SET id = 'moved', title = 'Architecture', body = 'Revised';",
        )?;
        assert_eq!(count(tx, "SELECT count(*) FROM session_events_fts")?, 1);
        assert_eq!(count(tx, "SELECT count(*) FROM session_events_fts WHERE seq = 2 AND session_events_fts MATCH 'leopard'")?, 1);
        assert_eq!(count(tx, "SELECT count(*) FROM project_memories_fts WHERE project_memories_fts MATCH 'Database'")?, 0);
        assert_eq!(count(tx, "SELECT count(*) FROM project_memories_fts WHERE id = 'moved' AND project_memories_fts MATCH 'Revised'")?, 1);
        tx.execute("DELETE FROM sessions WHERE id = 's'", [])?;
        for table in ["session_events", "session_events_fts", "session_blobs", "session_snapshots", "usage_ledger"] {
            assert_eq!(count(tx, &format!("SELECT count(*) FROM {table}"))?, 0, "{table}");
        }
        assert_eq!(count(tx, "SELECT count(*) FROM project_memories_fts")?, 1);
        tx.execute("DELETE FROM project_memories WHERE id = 'moved'", [])?;
        assert_eq!(count(tx, "SELECT count(*) FROM project_memories_fts")?, 0);
        Ok(())
    })?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn unix_store_files_are_private_but_existing_custom_parent_is_unchanged() -> Result<()> {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    fn mode(path: &Path) -> Result<u32> {
        Ok(fs::metadata(path)?.permissions().mode() & 0o777)
    }

    let dir = TempDir::new()?;
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755))?;
    let shared_path = dir.path().join("shared.db");
    let shared = Store::open(&shared_path)?;
    assert_eq!(mode(dir.path())?, 0o755);
    assert_eq!(mode(&shared_path)?, 0o600);
    drop(shared);

    let path = dir.path().join("new/nested/store.db");
    let store = Store::open(&path)?;
    assert_eq!(mode(&dir.path().join("new"))?, 0o700);
    assert_eq!(mode(&dir.path().join("new/nested"))?, 0o700);
    store.config().set("key", "value")?;
    for name in ["store.db", "store.db-wal", "store.db-shm"] {
        let file = path.with_file_name(name);
        assert_eq!(mode(&file)?, 0o600, "{name}");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644))?;
    }
    let reopened = Store::open(&path)?;
    for name in ["store.db", "store.db-wal", "store.db-shm"] {
        assert_eq!(mode(&path.with_file_name(name))?, 0o600, "{name}");
    }
    assert_eq!(
        reopened.config().get::<String>("key")?.as_deref(),
        Some("value")
    );
    assert_eq!(mode(dir.path())?, 0o755);
    Ok(())
}

#[test]
fn closing_the_store_hardens_sidecars_created_late() -> Result<()> {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &Path) -> Result<u32> {
        Ok(fs::metadata(path)?.permissions().mode() & 0o777)
    }

    let dir = TempDir::new()?;
    let path = dir.path().join("store.db");
    let store = Store::open(&path)?;
    store.config().set("key", "value")?;
    for name in ["store.db-wal", "store.db-shm"] {
        let file = path.with_file_name(name);
        if file.exists() {
            fs::set_permissions(&file, fs::Permissions::from_mode(0o644))?;
        }
    }
    drop(store);
    for name in ["store.db", "store.db-wal", "store.db-shm"] {
        let file = path.with_file_name(name);
        if file.exists() {
            assert_eq!(mode(&file)?, 0o600, "{name}");
        }
    }
    Ok(())
}

#[test]
fn simultaneous_first_opens_initialize_once() -> Result<()> {
    use std::sync::Barrier;

    let dir = TempDir::new()?;
    let path = dir.path().join("new/store.db");
    let barrier = Barrier::new(4);
    std::thread::scope(|scope| -> Result<()> {
        let threads: Vec<_> = (0..4)
            .map(|i| {
                let barrier = &barrier;
                let path = &path;
                scope.spawn(move || {
                    barrier.wait();
                    Store::open(path)?.config().set(&i.to_string(), &i)
                })
            })
            .collect();
        for thread in threads {
            thread.join().expect("opener thread panicked")?;
        }
        Ok(())
    })?;
    let config = Store::open(path)?.config();
    for i in 0..4 {
        assert_eq!(config.get::<i32>(&i.to_string())?, Some(i));
    }
    Ok(())
}

#[test]
fn hub_repo_enforces_one_active_orchestrator_per_workspace_and_deletes_atomically() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubNotifyMode, HubRunOrigin, HubRunState,
        HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubRun,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("store.db"))?;
    let hub = store.hub();

    let draft_orch = |name: &str, workspace: &str| NewHubAgent {
        name: name.into(),
        workspace: workspace.into(),
        role: HubAgentRole::Orchestrator,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Orchestrator,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: Some("Manage this business".into()),
        provider: None,
        model: None,
        approval_mode: "ask".into(),
        tool_profile: HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        run_deadline_secs: 1800,
        max_cost_usd: Some(5.0),
        cost_window: meerai_store::HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    };

    let orch_a = hub.create_agent(&draft_orch("orch-a", "/tmp/biz-a/"))?;
    assert_eq!(orch_a.workspace, "/tmp/biz-a");

    // Second active orchestrator in same workspace is rejected by partial unique index.
    assert!(
        hub.create_agent(&draft_orch("orch-a2", "/tmp/biz-a"))
            .is_err()
    );

    // Active orchestrator in workspace B succeeds.
    let orch_b = hub.create_agent(&draft_orch("orch-b", "/tmp/biz-b"))?;
    assert_eq!(hub.list_workspaces()?, vec!["/tmp/biz-a", "/tmp/biz-b"]);

    // Pausing orch-a allows creating a new active orchestrator in workspace A.
    hub.set_agent_state(&orch_a.id, HubAgentState::Paused)?;
    let orch_a2 = hub.create_agent(&draft_orch("orch-a2", "/tmp/biz-a"))?;

    // Worker, session, and run lifecycle.
    let worker = hub.create_agent(&NewHubAgent {
        name: "fb-support".into(),
        workspace: "/tmp/biz-a".into(),
        role: HubAgentRole::Worker,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Ephemeral,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: Some(orch_a2.id.clone()),
        agent_definition: Some("fb-support".into()),
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".into(),
        tool_profile: HubToolProfile::Support,
        allowed_tools: Some(vec!["mcp__fb__*".into()]),
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::OnException,
        run_deadline_secs: 300,
        max_cost_usd: Some(1.0),
        cost_window: meerai_store::HubCostWindow::Lifetime,
        max_concurrency: Some(2),
        effort: None,
        temperature: None,
    })?;

    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('sess-1', '/tmp/biz-a', '/tmp/biz-a', 1, 1)",
            [],
        )?;
        Ok(())
    })?;
    hub.attach_session_to_agent("sess-1", &worker.id, Some("fb:page:u1"))?;
    assert!(hub.is_session_owned_by_agent("sess-1")?);
    assert_eq!(hub.list_agent_threads(&worker.id)?.len(), 1);

    let run = hub.create_run(&NewHubRun {
        agent_id: worker.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "sess-1".into(),
        prompt: "Hello customer".into(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Queued,
    })?;
    let updated = hub
        .update_run_state(&run.id, HubRunState::Done, None, Some(0.02), None)?
        .expect("run should exist");
    assert_eq!(updated.state, HubRunState::Done);
    assert!(updated.ended_at_ms.is_some());
    assert_eq!(hub.list_runs(Some("/tmp/biz-a"), None, 10)?.len(), 1);

    // Deleting worker removes its runs and sessions atomically.
    assert!(hub.delete_agent(&worker.id)?);
    assert!(hub.get_agent(&worker.id)?.is_none());
    assert!(hub.get_run(&run.id)?.is_none());
    assert!(!hub.is_session_owned_by_agent("sess-1")?);
    assert!(hub.get_agent(&orch_b.id)?.is_some());
    Ok(())
}

#[test]
fn hub_reconciles_interrupted_runs_and_lists_agent_sessions() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubNotifyMode, HubParkedReason,
        HubRunOrigin, HubRunState, HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubRun,
        UsageEntry,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("store.db"))?;
    let hub = store.hub();

    let agent = hub.create_agent(&NewHubAgent {
        name: "orch".into(),
        workspace: "/tmp/biz-c".into(),
        role: HubAgentRole::Orchestrator,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Orchestrator,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".into(),
        tool_profile: HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        run_deadline_secs: 600,
        max_cost_usd: Some(2.0),
        cost_window: meerai_store::HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;

    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('s-a', '/tmp/biz-c', '/tmp/biz-c', 1, 10)",
            [],
        )?;
        Ok(())
    })?;
    hub.attach_session_to_agent("s-a", &agent.id, None)?;
    assert_eq!(
        hub.list_all_agent_sessions()?,
        vec![(
            "s-a".to_string(),
            agent.id.clone(),
            "/tmp/biz-c".to_string()
        )]
    );

    store.usage().record(&UsageEntry {
        session_id: "s-a".into(),
        parent_session_id: None,
        turn_id: None,
        agent_id: Some(agent.id.clone()),
        task_type: None,
        provider: "openai".into(),
        model: "gpt".into(),
        prompt_tokens: 100,
        completion_tokens: 50,
        cached_tokens: 0,
        est_cost_usd: Some(1.25),
        ts_ms: 5,
    })?;
    assert!((store.usage().total_cost_by_agent(&agent.id)? - 1.25).abs() < 1e-9);

    let r_parked = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "s-a".into(),
        prompt: "first".into(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Queued,
    })?;
    hub.update_run_state(
        &r_parked.id,
        HubRunState::Parked,
        Some(HubParkedReason::Approval),
        None,
        None,
    )?;
    let r_done = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "s-a".into(),
        prompt: "done".into(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Done,
    })?;

    let r_queued = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "s-a".into(),
        prompt: "waiting to dispatch".into(),
        origin: HubRunOrigin::Schedule,
        state: HubRunState::Queued,
    })?;
    let reconciled = hub.reconcile_interrupted_runs("interrupted by hub restart")?;
    assert_eq!(reconciled.len(), 1);
    assert_eq!(reconciled[0].id, r_parked.id);
    assert_eq!(reconciled[0].state, HubRunState::Interrupted);
    assert_eq!(reconciled[0].parked_reason, None);
    assert_eq!(
        reconciled[0].error.as_deref(),
        Some("interrupted by hub restart")
    );
    assert_eq!(
        hub.get_run(&r_queued.id)?.expect("queued run").state,
        HubRunState::Queued,
        "a queued run has no in-memory future to lose, so it must survive a restart"
    );
    assert_eq!(hub.list_queued_runs()?.len(), 1);
    assert_eq!(
        hub.get_run(&r_done.id)?.expect("done run").state,
        HubRunState::Done
    );
    assert_eq!(
        hub.list_runs_by_states(&[HubRunState::Interrupted])?.len(),
        1
    );
    Ok(())
}

#[test]
fn v9_drops_notifications_and_clears_legacy_schedule_triggers() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubNotifyMode, HubToolProfile,
        HubTriggerKind, HubWebhookAuthMode, HubWorkspaceIsolation, NewHubAgent, NewHubTrigger,
    };

    let dir = TempDir::new()?;
    let path = dir.path().join("v8_to_v9.db");
    {
        let store = Store::open(&path)?;
        let hub = store.hub();
        let agent = hub.create_agent(&NewHubAgent {
            name: "cron-bot".into(),
            workspace: "/tmp/biz-s".into(),
            role: HubAgentRole::Worker,
            worker_type: None,
            lifecycle: HubAgentLifecycle::Ephemeral,
            state: HubAgentState::Active,
            idle_ttl_secs: None,
            managed_by: None,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".into(),
            tool_profile: HubToolProfile::Readonly,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            run_deadline_secs: 300,
            max_cost_usd: None,
            cost_window: meerai_store::HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })?;
        hub.create_trigger(&NewHubTrigger {
            agent_id: agent.id.clone(),
            workspace: None,
            target_worker_type: None,
            kind: HubTriggerKind::Schedule,
            spec: "every 1m".into(),
            auth_mode: HubWebhookAuthMode::Bearer,
            prompt: "Old schedule".into(),
            enabled: true,
            next_fire_ms: Some(1_000),
            timezone: None,
        })?;
        let hook = hub.create_trigger(&NewHubTrigger {
            agent_id: agent.id,
            workspace: None,
            target_worker_type: None,
            kind: HubTriggerKind::Webhook,
            spec: "webhook".into(),
            auth_mode: HubWebhookAuthMode::Bearer,
            prompt: "Keep webhook".into(),
            enabled: true,
            next_fire_ms: None,
            timezone: None,
        })?;
        drop(store);

        // Simulate a v8 database with hub_notifications table before opening at head.
        let conn = Connection::open(&path)?;
        conn.execute_batch(
            "ALTER TABLE hub_workspaces DROP COLUMN network_policy_json;
            ALTER TABLE hub_workspaces DROP COLUMN dispatch_held;
            ALTER TABLE hub_workspaces DROP COLUMN auto_commit;
            DROP TABLE IF EXISTS hub_signals;
            DROP TABLE IF EXISTS hub_env_requests;
            DROP TABLE IF EXISTS hub_env_entries;
            DROP TABLE IF EXISTS hub_connector_items;
            DROP TABLE IF EXISTS hub_connector_state;
            CREATE TABLE IF NOT EXISTS hub_notifications (
                id TEXT PRIMARY KEY NOT NULL,
                workspace TEXT NOT NULL
            );
            INSERT INTO hub_notifications (id, workspace) VALUES ('old-n', '/tmp/biz-s');",
        )?;
        conn.execute("DROP INDEX IF EXISTS project_memories_by_scope", [])?;
        conn.execute("ALTER TABLE project_memories DROP COLUMN scope", [])?;
        drop_studio_tables(&conn)?;
        conn.pragma_update(None, "user_version", 8)?;
        conn.execute(
            "UPDATE meta SET value = '8' WHERE key = 'schema_version'",
            [],
        )?;
        drop(conn);

        let migrated = Store::open(&path)?;
        let has_notif_table: i64 = migrated.read(|conn| {
            conn.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'hub_notifications'",
                [],
                |row| row.get(0),
            )
            .map_err(Into::into)
        })?;
        assert_eq!(has_notif_table, 0);
        let remaining_triggers = migrated.hub().list_triggers(None)?;
        assert_eq!(remaining_triggers.len(), 1);
        assert_eq!(remaining_triggers[0].id, hook.id);
    }
    Ok(())
}

#[test]
fn hub_tracks_keyed_threads_active_orchestrator_and_webhook_spec_id() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubNotifyMode, HubToolProfile,
        HubTriggerKind, HubWebhookAuthMode, HubWorkspaceIsolation, NewHubAgent, NewHubTrigger,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("store.db"))?;
    let hub = store.hub();

    let orch = hub.create_agent(&NewHubAgent {
        name: "orch-main".into(),
        workspace: "/tmp/biz-w".into(),
        role: HubAgentRole::Orchestrator,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Orchestrator,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".into(),
        tool_profile: HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        run_deadline_secs: 600,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;
    let worker = hub.create_agent(&NewHubAgent {
        name: "fb-support".into(),
        workspace: "/tmp/biz-w".into(),
        role: HubAgentRole::Worker,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Ephemeral,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: Some(orch.id.clone()),
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".into(),
        tool_profile: HubToolProfile::Support,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::OnException,
        run_deadline_secs: 300,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        max_concurrency: Some(2),
        effort: None,
        temperature: None,
    })?;

    assert_eq!(
        hub.active_orchestrator_for_workspace("/tmp/biz-w/")?
            .map(|a| a.id),
        Some(orch.id.clone())
    );
    hub.set_agent_state(&orch.id, HubAgentState::Paused)?;
    assert!(
        hub.active_orchestrator_for_workspace("/tmp/biz-w")?
            .is_none()
    );

    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('ses-u1', '/tmp/biz-w', '/tmp/biz-w', 1, 1),
                    ('ses-u2', '/tmp/biz-w', '/tmp/biz-w', 2, 2)",
            [],
        )?;
        Ok(())
    })?;
    hub.attach_session_to_agent("ses-u1", &worker.id, Some("fb:user-1"))?;
    hub.attach_session_to_agent("ses-u2", &worker.id, Some("fb:user-2"))?;
    assert_eq!(
        hub.find_thread_by_key(&worker.id, "fb:user-1")?.as_deref(),
        Some("ses-u1")
    );
    assert_eq!(
        hub.find_thread_by_key(&worker.id, "fb:user-2")?.as_deref(),
        Some("ses-u2")
    );
    assert!(hub.find_thread_by_key(&worker.id, "fb:user-3")?.is_none());

    let webhook = hub.create_trigger(&NewHubTrigger {
        agent_id: worker.id.clone(),
        workspace: None,
        target_worker_type: None,
        kind: HubTriggerKind::Webhook,
        spec: "should-never-keep-secret".into(),
        auth_mode: HubWebhookAuthMode::HmacSha256,
        prompt: "Reply politely".into(),
        enabled: true,
        next_fire_ms: None,
        timezone: None,
    })?;
    assert_eq!(webhook.spec, webhook.id);
    assert_eq!(webhook.auth_mode, HubWebhookAuthMode::HmacSha256);
    Ok(())
}

#[test]
fn hub_updates_agents_tasks_and_workspace_links() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentPatch, HubAgentRole, HubAgentState, HubNotifyMode, HubTaskPatch,
        HubTaskStatus, HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubTask,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("store.db"))?;
    let hub = store.hub();

    let orch = hub.create_agent(&NewHubAgent {
        name: "orch-main".into(),
        workspace: "/tmp/biz-a".into(),
        role: HubAgentRole::Orchestrator,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Orchestrator,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".into(),
        tool_profile: HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        run_deadline_secs: 600,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;
    let updated_agent = hub
        .update_agent(
            &orch.id,
            &HubAgentPatch {
                instructions: Some(Some("Keep orders green".into())),
                max_cost_usd: Some(Some(5.0)),
                ..Default::default()
            },
        )?
        .expect("agent exists");
    assert_eq!(
        updated_agent.instructions.as_deref(),
        Some("Keep orders green")
    );
    assert_eq!(updated_agent.max_cost_usd, Some(5.0));

    let task = hub.create_task(&NewHubTask {
        workspace: "/tmp/biz-a".into(),
        orchestrator_id: orch.id.clone(),
        title: "Ship Q4 page".into(),
        goal: "Launch updated landing page".into(),
        status: HubTaskStatus::Open,
        assigned_agent_id: None,
        active_run_id: None,
        summary: None,
    })?;
    let updated_task = hub
        .update_task(
            &task.id,
            &HubTaskPatch {
                status: Some(HubTaskStatus::InProgress),
                assigned_agent_id: Some(Some(orch.id.clone())),
                summary: Some(Some("Started draft".into())),
                ..Default::default()
            },
        )?
        .expect("task exists");
    assert_eq!(updated_task.status, HubTaskStatus::InProgress);
    assert_eq!(
        hub.get_task(&task.id)?.and_then(|t| t.summary).as_deref(),
        Some("Started draft")
    );

    assert!(!hub.is_workspace_link_enabled("/tmp/biz-a", "/tmp/biz-b")?);
    hub.set_workspace_link("/tmp/biz-a/", "/tmp/biz-b/", true)?;
    assert!(hub.is_workspace_link_enabled("/tmp/biz-a", "/tmp/biz-b")?);
    assert!(hub.delete_workspace_link("/tmp/biz-a", "/tmp/biz-b")?);
    assert!(!hub.is_workspace_link_enabled("/tmp/biz-a", "/tmp/biz-b")?);
    Ok(())
}

#[test]
fn hub_agent_sampling_round_trips_and_patches_independently() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentPatch, HubAgentRole, HubAgentState, HubNotifyMode,
        HubToolProfile, HubWorkspaceIsolation, NewHubAgent,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("store.db"))?;
    let hub = store.hub();
    let agent = hub.create_agent(&NewHubAgent {
        name: "orch".to_string(),
        workspace: "/w".to_string(),
        role: HubAgentRole::Orchestrator,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Orchestrator,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: Some("anthropic".to_string()),
        model: Some("claude".to_string()),
        approval_mode: "ask".to_string(),
        tool_profile: HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        run_deadline_secs: 60,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: Some("high".to_string()),
        temperature: Some(0.8),
    })?;
    assert_eq!(agent.effort.as_deref(), Some("high"));
    assert_eq!(agent.temperature, Some(0.8));

    let patched = hub
        .update_agent(
            &agent.id,
            &HubAgentPatch {
                effort: Some(Some("max".to_string())),
                ..Default::default()
            },
        )?
        .expect("agent");
    assert_eq!(patched.effort.as_deref(), Some("max"));
    assert_eq!(
        patched.temperature,
        Some(0.8),
        "an effort patch must not clear the temperature"
    );

    let patched = hub
        .update_agent(
            &agent.id,
            &HubAgentPatch {
                temperature: Some(Some(0.1)),
                ..Default::default()
            },
        )?
        .expect("agent");
    assert_eq!(patched.effort.as_deref(), Some("max"));
    assert_eq!(patched.temperature, Some(0.1));
    Ok(())
}

#[test]
fn migrates_v4_to_head_without_the_workspace_root_dir_column() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("store.db");
    drop(Store::open(&path)?);
    let conn = Connection::open(&path)?;
    for table in [
        "hub_env_requests",
        "hub_env_entries",
        "hub_connector_items",
        "hub_connector_state",
        "hub_webhook_dedup",
        "hub_signals",
        "hub_escalated_questions",
        "hub_permission_requests",
    ] {
        conn.execute(&format!("DROP TABLE IF EXISTS {table}"), [])?;
    }
    conn.execute("ALTER TABLE hub_agents DROP COLUMN capabilities_json", [])?;
    conn.execute("ALTER TABLE hub_agents DROP COLUMN cost_window", [])?;
    conn.execute("ALTER TABLE hub_triggers DROP COLUMN timezone", [])?;
    conn.execute("ALTER TABLE hub_workspaces DROP COLUMN default_effort", [])?;
    conn.execute(
        "ALTER TABLE hub_workspaces DROP COLUMN default_temperature",
        [],
    )?;
    conn.execute("ALTER TABLE hub_workspaces DROP COLUMN max_cost_usd", [])?;
    conn.execute("ALTER TABLE hub_workspaces DROP COLUMN cost_window", [])?;
    conn.execute(
        "ALTER TABLE hub_workspaces DROP COLUMN network_policy_json",
        [],
    )?;
    conn.execute("ALTER TABLE hub_workspaces DROP COLUMN dispatch_held", [])?;
    conn.execute("ALTER TABLE hub_workspaces DROP COLUMN auto_commit", [])?;
    conn.execute(
        "ALTER TABLE hub_workspaces ADD COLUMN root_dir TEXT NOT NULL DEFAULT ''",
        [],
    )?;
    conn.execute(
        "INSERT INTO hub_workspaces (id, name, path, root_dir, state, created_at_ms, updated_at_ms)
         VALUES ('ws_legacy', 'legacy', '/work/legacy', '/work/legacy/.meerai', 'active', 1, 1)",
        [],
    )?;
    conn.execute("DROP INDEX IF EXISTS project_memories_by_scope", [])?;
    conn.execute("ALTER TABLE project_memories DROP COLUMN scope", [])?;
    drop_studio_tables(&conn)?;
    conn.pragma_update(None, "user_version", 4)?;
    conn.execute(
        "UPDATE meta SET value = '4' WHERE key = 'schema_version'",
        [],
    )?;
    drop(conn);
    let store = Store::open(&path)?;
    let workspace = store
        .hub()
        .get_workspace("ws_legacy")?
        .expect("the v4 row survives the migration");
    assert_eq!(workspace.path, "/work/legacy");
    store.read(|conn| {
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        assert_eq!(version, 24);
        assert!(
            conn.execute("SELECT root_dir FROM hub_workspaces LIMIT 0", [])
                .is_err(),
            "v5 drops hub_workspaces.root_dir"
        );
        Ok(())
    })?;
    Ok(())
}

#[test]
fn workspace_round_trips_with_dirs_and_permissions() -> Result<()> {
    use meerai_store::{HubDirPermission, HubWorkspaceDir, NewHubWorkspace};

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("store.db"))?;
    let hub = store.hub();
    let workspace = hub.create_workspace(&NewHubWorkspace {
        name: "acme".to_string(),
        path: "/work/acme".to_string(),
        orchestrator_provider: Some("anthropic".to_string()),
        orchestrator_model: Some("claude".to_string()),
        default_effort: Some("high".to_string()),
        default_temperature: Some(0.3),
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        network_policy: None,
        dirs: vec![
            HubWorkspaceDir {
                path: "/work/acme".to_string(),
                permission: HubDirPermission::Edit,
            },
            HubWorkspaceDir {
                path: "/shared/libs".to_string(),
                permission: HubDirPermission::Read,
            },
        ],
    })?;
    assert_eq!(workspace.name, "acme");
    assert_eq!(workspace.state, meerai_store::HubWorkspaceState::Active);
    assert_eq!(workspace.dirs.len(), 2);
    let edit = workspace
        .dirs
        .iter()
        .find(|dir| dir.path == "/work/acme")
        .expect("editable dir");
    let read = workspace
        .dirs
        .iter()
        .find(|dir| dir.path == "/shared/libs")
        .expect("read-only dir");
    assert_eq!(edit.permission, HubDirPermission::Edit);
    assert_eq!(read.permission, HubDirPermission::Read);

    let fetched = hub.get_workspace_by_path("/work/acme")?.expect("by path");
    assert_eq!(fetched.id, workspace.id);

    let stopped = hub
        .update_workspace(
            &workspace.id,
            &meerai_store::HubWorkspacePatch {
                state: Some(meerai_store::HubWorkspaceState::Stopped),
                ..Default::default()
            },
        )?
        .expect("workspace");
    assert_eq!(stopped.state, meerai_store::HubWorkspaceState::Stopped);
    assert_eq!(stopped.dirs.len(), 2, "a state patch keeps the dirs");

    let replaced = hub
        .update_workspace(
            &workspace.id,
            &meerai_store::HubWorkspacePatch {
                dirs: Some(vec![HubWorkspaceDir {
                    path: "/work/acme".to_string(),
                    permission: HubDirPermission::Read,
                }]),
                ..Default::default()
            },
        )?
        .expect("workspace");
    assert_eq!(replaced.dirs.len(), 1);
    assert_eq!(replaced.dirs[0].permission, HubDirPermission::Read);

    assert_eq!(workspace.default_effort.as_deref(), Some("high"));
    assert_eq!(workspace.default_temperature, Some(0.3));

    assert!(hub.delete_workspace(&workspace.id)?);
    assert!(hub.get_workspace(&workspace.id)?.is_none());
    assert_eq!(hub.list_hub_workspaces()?.len(), 0);
    Ok(())
}

#[test]
fn delete_thread_cascades_runs_and_cleanup_deletes_only_finished_runs() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubNotifyMode, HubRunOrigin, HubRunState,
        HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubRun,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("store.db"))?;
    let hub = store.hub();
    let agent = hub.create_agent(&NewHubAgent {
        name: "orch".to_string(),
        workspace: "/tmp/ws-clean".to_string(),
        role: HubAgentRole::Orchestrator,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Orchestrator,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "auto".to_string(),
        tool_profile: HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::OnException,
        run_deadline_secs: 60,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;

    store.immediate(|tx| {
        for sid in ["ses-done", "ses-active", "ses-other"] {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES (?1, '/tmp/ws-clean', '/tmp/ws-clean', 1, 10)",
                [sid],
            )?;
        }
        Ok(())
    })?;
    hub.attach_session_to_agent("ses-done", &agent.id, None)?;
    hub.attach_session_to_agent("ses-active", &agent.id, None)?;
    hub.attach_session_to_agent("ses-other", &agent.id, None)?;

    let run_done = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "ses-done".to_string(),
        prompt: "finished".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Done,
    })?;
    let run_failed = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "ses-other".to_string(),
        prompt: "failed".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Failed,
    })?;
    let run_active = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "ses-active".to_string(),
        prompt: "running".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Running,
    })?;

    assert!(hub.delete_thread("ses-done")?);
    assert!(hub.get_run(&run_done.id)?.is_none());
    assert!(hub.get_run(&run_failed.id)?.is_some());
    assert!(hub.get_run(&run_active.id)?.is_some());

    let active_sids = hub.list_active_run_session_ids("/tmp/ws-clean")?;
    assert!(active_sids.contains("ses-active"));
    assert!(!active_sids.contains("ses-done"));

    let deleted_finished = hub.delete_finished_runs_for_workspace("/tmp/ws-clean")?;
    assert_eq!(deleted_finished, 1);
    assert!(hub.get_run(&run_failed.id)?.is_none());
    assert!(hub.get_run(&run_active.id)?.is_some());
    Ok(())
}

#[test]
fn migrates_v7_to_head_preserving_existing_rows() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("v7.db");
    drop(Store::open(&path)?);
    let conn = Connection::open(&path)?;
    for table in [
        "hub_env_requests",
        "hub_env_entries",
        "hub_connector_items",
        "hub_connector_state",
        "hub_webhook_dedup",
        "hub_signals",
        "hub_escalated_questions",
    ] {
        conn.execute(&format!("DROP TABLE IF EXISTS {table}"), [])?;
    }
    conn.execute("ALTER TABLE hub_agents DROP COLUMN cost_window", [])?;
    conn.execute("ALTER TABLE hub_triggers DROP COLUMN timezone", [])?;
    conn.execute("ALTER TABLE hub_workspaces DROP COLUMN max_cost_usd", [])?;
    conn.execute("ALTER TABLE hub_workspaces DROP COLUMN cost_window", [])?;
    conn.execute(
        "ALTER TABLE hub_workspaces DROP COLUMN network_policy_json",
        [],
    )?;
    conn.execute("ALTER TABLE hub_workspaces DROP COLUMN dispatch_held", [])?;
    conn.execute("ALTER TABLE hub_workspaces DROP COLUMN auto_commit", [])?;
    conn.execute(
        "INSERT INTO hub_workspaces (id, name, path, state, created_at_ms, updated_at_ms)
         VALUES ('ws_v7', 'v7biz', '/work/v7', 'active', 1, 1)",
        [],
    )?;
    conn.execute("DROP INDEX IF EXISTS project_memories_by_scope", [])?;
    conn.execute("ALTER TABLE project_memories DROP COLUMN scope", [])?;
    drop_studio_tables(&conn)?;
    conn.pragma_update(None, "user_version", 7)?;
    conn.execute(
        "UPDATE meta SET value = '7' WHERE key = 'schema_version'",
        [],
    )?;
    drop(conn);

    let store = Store::open(&path)?;
    let ws = store
        .hub()
        .get_workspace("ws_v7")?
        .expect("v7 workspace survives migration");
    assert_eq!(ws.cost_window, meerai_store::HubCostWindow::Lifetime);
    assert_eq!(ws.max_cost_usd, None);
    Ok(())
}

#[test]
fn v8_rolling_cost_notifications_and_dedup_round_trip() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubCostWindow, HubNotifyMode,
        HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubWorkspace, UsageEntry,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("v8.db"))?;
    let hub = store.hub();

    let ws = hub.create_workspace(&NewHubWorkspace {
        name: "biz".to_string(),
        path: "/tmp/biz-v8".to_string(),
        orchestrator_provider: None,
        orchestrator_model: None,
        default_effort: None,
        default_temperature: None,
        max_cost_usd: Some(10.0),
        cost_window: HubCostWindow::Daily,
        network_policy: None,
        dirs: Vec::new(),
    })?;
    assert_eq!(ws.max_cost_usd, Some(10.0));
    assert_eq!(ws.cost_window, HubCostWindow::Daily);

    let agent = hub.create_agent(&NewHubAgent {
        name: "support".to_string(),
        workspace: "/tmp/biz-v8".to_string(),
        role: HubAgentRole::Worker,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Ephemeral,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".to_string(),
        tool_profile: HubToolProfile::Support,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::OnException,
        run_deadline_secs: 300,
        max_cost_usd: Some(2.0),
        cost_window: HubCostWindow::Daily,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;

    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('s-v8', '/tmp/biz-v8', '/tmp/biz-v8', 1, 1)",
            [],
        )?;
        Ok(())
    })?;
    hub.attach_session_to_agent("s-v8", &agent.id, None)?;

    // Two usage entries: one yesterday (2026-12-02 UTC) and one today (2026-12-03 UTC).
    let yesterday_ms = 1_796_169_600_000u64; // 2026-12-02T00:00:00Z
    let today_ms = 1_796_256_000_000u64; // 2026-12-03T00:00:00Z
    for (ts, cost) in [(yesterday_ms, 1.5), (today_ms + 1_000, 0.75)] {
        store.usage().record(&UsageEntry {
            session_id: "s-v8".to_string(),
            parent_session_id: None,
            turn_id: None,
            agent_id: Some(agent.id.clone()),
            task_type: None,
            provider: "openai".to_string(),
            model: "gpt".to_string(),
            prompt_tokens: 10,
            completion_tokens: 5,
            cached_tokens: 0,
            est_cost_usd: Some(cost),
            ts_ms: ts,
        })?;
    }
    let daily_start = HubCostWindow::Daily.window_start_ms(today_ms + 5_000);
    assert_eq!(daily_start, Some(today_ms));
    let agent_daily = store.usage().cost_by_agent_since(&agent.id, daily_start)?;
    assert!((agent_daily - 0.75).abs() < 1e-9);
    let ws_daily = store
        .usage()
        .cost_by_workspace_since("/tmp/biz-v8", daily_start)?;
    assert!((ws_daily - 0.75).abs() < 1e-9);
    let agent_lifetime = store.usage().cost_by_agent_since(&agent.id, None)?;
    assert!((agent_lifetime - 2.25).abs() < 1e-9);

    hub.mark_question_escalated("s-v8", "q1", "/tmp/biz-v8")?;
    assert!(hub.is_question_escalated("s-v8", "q1")?);
    hub.clear_question_escalation("s-v8", "q1")?;
    assert!(!hub.is_question_escalated("s-v8", "q1")?);

    // Monthly window UTC boundaries (leap-year Feb 29 and Jan 1 year boundary).
    let feb29 = jiff::Timestamp::from_second(1_709_212_345)
        .unwrap()
        .as_millisecond() as u64; // 2024-02-29T13:12:25Z
    let feb1 = jiff::Timestamp::from_second(1_706_745_600)
        .unwrap()
        .as_millisecond() as u64; // 2024-02-01T00:00:00Z
    assert_eq!(HubCostWindow::Monthly.window_start_ms(feb29), Some(feb1));
    let jan1 = jiff::Timestamp::from_second(1_767_225_600)
        .unwrap()
        .as_millisecond() as u64; // 2026-01-01T00:00:00Z
    assert_eq!(
        HubCostWindow::Monthly.window_start_ms(jan1 + 3_600_000),
        Some(jan1)
    );

    // Trailing-slash workspace normalization in cost_by_workspace_since.
    assert!(
        (store
            .usage()
            .cost_by_workspace_since("/tmp/biz-v8/", daily_start)?
            - 0.75)
            .abs()
            < 1e-6
    );
    assert!(
        (store
            .usage()
            .cost_by_workspace_since("/tmp/biz-v8/", Some(1_000))?
            - 2.25)
            .abs()
            < 1e-6
    );

    hub.delete_thread("s-v8")?;

    // delete_agent cleans up notifications and permission-request connector items (even with NULL session_id).
    let perm = hub.create_permission_request(&meerai_store::NewHubPermissionRequest {
        workspace: "/tmp/biz-v8".to_string(),
        worker_id: agent.id.clone(),
        worker_name: agent.name.clone(),
        session_id: None,
        kind: meerai_store::HubPermissionRequestKind::Tool,
        target: "custom-ping".to_string(),
        requested_level: "allow".to_string(),
        reason: "need ping".to_string(),
        status: meerai_store::HubPermissionRequestStatus::Escalated,
    })?;
    hub.create_connector_item(&meerai_store::NewHubConnectorItem {
        short_id: Some("permitem01".to_string()),
        workspace: "/tmp/biz-v8".to_string(),
        connector_id: "telegram".to_string(),
        kind: meerai_store::HubConnectorItemKind::PermissionRequest,
        session_id: None,
        request_id: None,
        permission_request_id: Some(perm.id.clone()),
        external_chat: "999".to_string(),
        external_message_id: None,
    })?;
    assert!(hub.delete_agent(&agent.id)?);
    assert!(hub.get_connector_item("permitem01")?.is_none());
    Ok(())
}

#[test]
fn v9_hub_runs_accepts_external_cron_trigger_ids() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubNotifyMode, HubRunOrigin, HubRunState,
        HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubRun, NewHubWorkspace,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("v9.db"))?;
    let hub = store.hub();

    hub.create_workspace(&NewHubWorkspace {
        name: "biz-v9".to_string(),
        path: "/tmp/biz-v9".to_string(),
        orchestrator_provider: None,
        orchestrator_model: None,
        default_effort: None,
        default_temperature: None,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        network_policy: None,
        dirs: Vec::new(),
    })?;
    let agent = hub.create_agent(&NewHubAgent {
        name: "orch".to_string(),
        workspace: "/tmp/biz-v9".to_string(),
        role: HubAgentRole::Orchestrator,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Orchestrator,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "auto".to_string(),
        tool_profile: HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::OnException,
        run_deadline_secs: 300,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;
    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('s-v9', '/tmp/biz-v9', '/tmp/biz-v9', 1, 1)",
            [],
        )?;
        Ok(())
    })?;
    hub.attach_session_to_agent("s-v9", &agent.id, None)?;
    let run = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: Some("cron-from-config-jsonc".to_string()),
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "s-v9".to_string(),
        prompt: "scheduled sweep".to_string(),
        origin: HubRunOrigin::Schedule,
        state: HubRunState::Queued,
    })?;
    assert_eq!(run.trigger_id.as_deref(), Some("cron-from-config-jsonc"));
    Ok(())
}

#[test]
fn v14_migrates_to_v15_with_hub_audit() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("v14.db");
    drop(Store::open(&path)?);

    let conn = Connection::open(&path)?;
    conn.execute_batch(
        "DROP TABLE hub_audit;
         ALTER TABLE hub_workspaces DROP COLUMN dispatch_held;
         ALTER TABLE hub_workspaces DROP COLUMN auto_commit;
         DROP TABLE IF EXISTS hub_signals;
         DROP TABLE IF EXISTS hub_connector_items;
         DROP TABLE IF EXISTS hub_connector_state;",
    )?;
    conn.execute("DROP INDEX IF EXISTS project_memories_by_scope", [])?;
    conn.execute("ALTER TABLE project_memories DROP COLUMN scope", [])?;
    drop_studio_tables(&conn)?;
    conn.pragma_update(None, "user_version", 14)?;
    conn.execute(
        "UPDATE meta SET value = '14' WHERE key = 'schema_version'",
        [],
    )?;
    drop(conn);

    let store = Store::open(&path)?;
    store.read(|conn| {
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        assert_eq!(version, 24);
        conn.execute("SELECT id FROM hub_audit LIMIT 0", [])?;
        Ok(())
    })?;
    Ok(())
}

#[test]
fn prune_finished_runs_keeps_runs_with_ingress_receipts() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubCostWindow, HubNotifyMode, HubRunOrigin,
        HubRunState, HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubIngress, NewHubRun,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("prune.db"))?;
    let hub = store.hub();
    let agent = hub.create_agent(&NewHubAgent {
        name: "prune-worker".to_string(),
        workspace: "/tmp/biz-prune".to_string(),
        role: HubAgentRole::Worker,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Ephemeral,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".to_string(),
        tool_profile: HubToolProfile::Support,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Never,
        run_deadline_secs: 300,
        max_cost_usd: None,
        cost_window: HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;
    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('sess-prune', '/tmp/biz-prune', '/tmp/biz-prune', 1, 1)",
            [],
        )?;
        Ok(())
    })?;

    let draft = |key: &str| NewHubIngress {
        kind: "webhook".to_string(),
        source_id: "trig-prune".to_string(),
        event_key: key.to_string(),
        payload_hash: "hash".to_string(),
        run: NewHubRun {
            agent_id: agent.id.clone(),
            trigger_id: Some("trig-prune".to_string()),
            task_id: None,
            parent_run_id: None,
            chain_depth: 0,
            session_id: "sess-prune".to_string(),
            prompt: "handle event".to_string(),
            origin: HubRunOrigin::Webhook,
            state: HubRunState::Queued,
        },
    };
    let receipted = hub.accept_ingress(&draft("evt-prune"))?.run.unwrap();
    hub.update_run_state(&receipted.id, HubRunState::Done, None, None, None)?;

    let plain = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "sess-prune".to_string(),
        prompt: "plain".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Done,
    })?;

    let pruned = hub.prune_finished_runs_before(u64::MAX)?;
    assert_eq!(pruned, 1);
    assert!(hub.get_run(&plain.id)?.is_none());
    assert!(
        hub.get_run(&receipted.id)?.is_some(),
        "a run with an ingress receipt must survive so a retry can answer"
    );
    Ok(())
}

#[test]
fn run_summary_counts_every_matching_run() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubCostWindow, HubNotifyMode, HubRunOrigin,
        HubRunQuery, HubRunState, HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubRun,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("summary.db"))?;
    let hub = store.hub();
    let agent = hub.create_agent(&NewHubAgent {
        name: "summary-worker".to_string(),
        workspace: "/tmp/biz-summary".to_string(),
        role: HubAgentRole::Worker,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Ephemeral,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".to_string(),
        tool_profile: HubToolProfile::Support,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Never,
        run_deadline_secs: 300,
        max_cost_usd: None,
        cost_window: HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;
    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('sess-summary', '/tmp/biz-summary', '/tmp/biz-summary', 1, 1)",
            [],
        )?;
        Ok(())
    })?;

    for index in 0..600 {
        hub.create_run(&NewHubRun {
            agent_id: agent.id.clone(),
            trigger_id: None,
            task_id: None,
            parent_run_id: None,
            chain_depth: 0,
            session_id: "sess-summary".to_string(),
            prompt: format!("run {index}"),
            origin: HubRunOrigin::Manual,
            state: HubRunState::Done,
        })?;
    }

    let summary = hub.summarize_runs(&HubRunQuery::default())?;
    assert_eq!(summary.total, 600);
    assert_eq!(summary.sampled, 600);
    assert_eq!(summary.by_state[0].count, 600);
    assert_eq!(summary.by_agent[0].runs, 600);
    Ok(())
}

#[test]
fn run_search_includes_dismissed_runs_by_default() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubCostWindow, HubNotifyMode, HubRunOrigin,
        HubRunQuery, HubRunState, HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubRun,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("dismissed.db"))?;
    let hub = store.hub();
    let agent = hub.create_agent(&NewHubAgent {
        name: "dismiss-worker".to_string(),
        workspace: "/tmp/biz-dismiss".to_string(),
        role: HubAgentRole::Worker,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Ephemeral,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".to_string(),
        tool_profile: HubToolProfile::Support,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Never,
        run_deadline_secs: 300,
        max_cost_usd: None,
        cost_window: HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;
    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('sess-dismiss', '/tmp/biz-dismiss', '/tmp/biz-dismiss', 1, 1)",
            [],
        )?;
        Ok(())
    })?;
    let run = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "sess-dismiss".to_string(),
        prompt: "failed".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Failed,
    })?;
    hub.dismiss_failed_run(&run.id)?;

    let listed = hub.search_runs(&HubRunQuery::default())?;
    assert_eq!(listed.len(), 1, "work history must keep a dismissed run");
    let hidden = hub.search_runs(&HubRunQuery {
        include_dismissed: false,
        ..HubRunQuery::default()
    })?;
    assert!(hidden.is_empty());
    Ok(())
}

#[test]
fn delete_finished_run_and_task_keep_sibling_runs_and_session() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubNotifyMode, HubRunOrigin, HubRunState,
        HubTaskStatus, HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubRun, NewHubTask,
        NewHubWorkspace,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("hub-clear.db"))?;
    let hub = store.hub();

    hub.create_workspace(&NewHubWorkspace {
        name: "ws".to_string(),
        path: "/tmp/ws".to_string(),
        orchestrator_provider: None,
        orchestrator_model: None,
        default_effort: None,
        default_temperature: None,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        network_policy: None,
        dirs: Vec::new(),
    })?;
    let agent = hub.create_agent(&NewHubAgent {
        name: "orch".to_string(),
        workspace: "/tmp/ws".to_string(),
        role: HubAgentRole::Orchestrator,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Orchestrator,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "auto".to_string(),
        tool_profile: HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::OnException,
        run_deadline_secs: 300,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;
    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('sess-1', '/tmp/ws', '/tmp/ws', 1, 1)",
            [],
        )?;
        Ok(())
    })?;
    hub.attach_session_to_agent("sess-1", &agent.id, None)?;

    let task = hub.create_task(&NewHubTask {
        workspace: "/tmp/ws".to_string(),
        orchestrator_id: agent.id.clone(),
        title: "Verify provider".to_string(),
        goal: "Check errors".to_string(),
        status: HubTaskStatus::Open,
        assigned_agent_id: Some(agent.id.clone()),
        active_run_id: None,
        summary: None,
    })?;

    let done_run = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: None,
        task_id: Some(task.id.clone()),
        parent_run_id: None,
        chain_depth: 0,
        session_id: "sess-1".to_string(),
        prompt: "first turn".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Done,
    })?;
    let failed_run = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: None,
        task_id: Some(task.id.clone()),
        parent_run_id: None,
        chain_depth: 0,
        session_id: "sess-1".to_string(),
        prompt: "retry turn".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Failed,
    })?;
    let active_run = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "sess-1".to_string(),
        prompt: "active".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Running,
    })?;

    assert!(hub.delete_finished_run(&active_run.id).is_err());
    assert!(hub.delete_finished_run(&failed_run.id)?);
    assert!(hub.get_run(&failed_run.id)?.is_none());
    assert!(hub.get_run(&done_run.id)?.is_some());
    assert_eq!(
        hub.session_owner("sess-1")?.as_deref(),
        Some(agent.id.as_str())
    );

    assert!(hub.delete_task(&task.id)?);
    assert!(hub.get_task(&task.id)?.is_none());
    assert!(hub.get_run(&done_run.id)?.is_some());
    Ok(())
}

#[test]
fn v10_hub_env_entries_and_requests_round_trip_and_v9_migration() -> Result<()> {
    use meerai_store::{HubEnvRequestKind, HubEnvRequestStatus, NewHubEnvEntry, NewHubEnvRequest};

    let dir = TempDir::new()?;
    let path = dir.path().join("v10.db");
    drop(Store::open(&path)?);

    // Simulate a v9 database upgrading to v10.
    let conn = Connection::open(&path)?;
    conn.execute_batch(
        "ALTER TABLE hub_workspaces DROP COLUMN network_policy_json;
         ALTER TABLE hub_workspaces DROP COLUMN dispatch_held;
         ALTER TABLE hub_workspaces DROP COLUMN auto_commit;
         ALTER TABLE hub_runs DROP COLUMN dismissed_at_ms;
         ALTER TABLE hub_runs DROP COLUMN chain_depth;
         DROP TABLE IF EXISTS hub_signals;
         DROP TABLE IF EXISTS hub_env_requests;
         DROP TABLE IF EXISTS hub_env_entries;
         DROP TABLE IF EXISTS hub_connector_items;
         DROP TABLE IF EXISTS hub_connector_state;",
    )?;
    conn.execute("DROP INDEX IF EXISTS project_memories_by_scope", [])?;
    conn.execute("ALTER TABLE project_memories DROP COLUMN scope", [])?;
    drop_studio_tables(&conn)?;
    conn.pragma_update(None, "user_version", 9)?;
    conn.execute(
        "UPDATE meta SET value = '9' WHERE key = 'schema_version'",
        [],
    )?;
    drop(conn);

    let store = Store::open(&path)?;
    let hub = store.hub();
    let entry = hub.upsert_env_entry(&NewHubEnvEntry {
        workspace: "/tmp/env-ws".to_string(),
        key: "GEMINI_API_KEY".to_string(),
        description: "Google AI Studio key".to_string(),
        is_secret: true,
    })?;
    assert_eq!(entry.key, "GEMINI_API_KEY");
    assert!(entry.is_secret);
    assert_eq!(hub.list_env_entries("/tmp/env-ws")?.len(), 1);

    let req = hub.create_env_request(&NewHubEnvRequest {
        workspace: "/tmp/env-ws".to_string(),
        worker_id: "w-1".to_string(),
        worker_name: "worker".to_string(),
        session_id: Some("ses-1".to_string()),
        key: "GEMINI_API_KEY".to_string(),
        description: "Google AI Studio key".to_string(),
        is_secret: true,
        kind: HubEnvRequestKind::ProvideAndGrant,
        reason: "Need Gemini key".to_string(),
        status: HubEnvRequestStatus::PendingUser,
        target_agent_id: Some("w-1".to_string()),
    })?;
    assert_eq!(req.status, HubEnvRequestStatus::PendingUser);

    let updated = hub
        .update_env_request(
            &req.id,
            HubEnvRequestStatus::Approved,
            None,
            Some("provided"),
            Some("operator"),
        )?
        .expect("updated request");
    assert_eq!(updated.status, HubEnvRequestStatus::Approved);
    assert_eq!(updated.decided_by.as_deref(), Some("operator"));

    assert!(hub.delete_env_entry("/tmp/env-ws", "GEMINI_API_KEY")?);
    assert!(hub.list_env_entries("/tmp/env-ws")?.is_empty());
    Ok(())
}

#[test]
fn v11_workspace_network_policy_round_trips_and_v10_migrates() -> Result<()> {
    use meerai_store::{HubNetworkPolicy, HubWorkspacePatch, NetworkAccessMode, NewHubWorkspace};

    let dir = TempDir::new()?;
    let path = dir.path().join("v11.db");
    drop(Store::open(&path)?);

    let conn = Connection::open(&path)?;
    conn.execute_batch(
        "ALTER TABLE hub_workspaces DROP COLUMN network_policy_json;
         ALTER TABLE hub_workspaces DROP COLUMN dispatch_held;
         ALTER TABLE hub_workspaces DROP COLUMN auto_commit;
         ALTER TABLE hub_runs DROP COLUMN dismissed_at_ms;
         ALTER TABLE hub_runs DROP COLUMN chain_depth;
         DROP TABLE IF EXISTS hub_signals;
         DROP TABLE IF EXISTS hub_connector_items;
         DROP TABLE IF EXISTS hub_connector_state;",
    )?;
    conn.execute("DROP INDEX IF EXISTS project_memories_by_scope", [])?;
    conn.execute("ALTER TABLE project_memories DROP COLUMN scope", [])?;
    drop_studio_tables(&conn)?;
    conn.pragma_update(None, "user_version", 10)?;
    conn.execute(
        "UPDATE meta SET value = '10' WHERE key = 'schema_version'",
        [],
    )?;
    drop(conn);

    let store = Store::open(&path)?;
    let hub = store.hub();
    let ws = hub.create_workspace(&NewHubWorkspace {
        name: "net-ws".to_string(),
        path: "/tmp/net-ws".to_string(),
        orchestrator_provider: None,
        orchestrator_model: None,
        default_effort: None,
        default_temperature: None,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        network_policy: Some(HubNetworkPolicy::allowlist(vec![
            r"^graph\.facebook\.com$".to_string(),
        ])),
        dirs: Vec::new(),
    })?;
    assert_eq!(
        ws.network_policy.as_ref().map(|p| p.mode),
        Some(NetworkAccessMode::Allowlist)
    );
    let updated = hub
        .update_workspace(
            &ws.id,
            &HubWorkspacePatch {
                network_policy: Some(Some(HubNetworkPolicy::allow_all())),
                ..Default::default()
            },
        )?
        .expect("updated workspace");
    assert_eq!(
        updated.network_policy.as_ref().map(|p| p.mode),
        Some(NetworkAccessMode::AllowAll)
    );
    Ok(())
}

#[test]
fn v12_mcp_tool_cache_round_trips_and_v11_migrates() -> Result<()> {
    use meerai_store::CachedMcpTool;

    let dir = TempDir::new()?;
    let path = dir.path().join("v12.db");
    drop(Store::open(&path)?);

    let conn = Connection::open(&path)?;
    conn.execute_batch(
        "DROP TABLE mcp_tool_cache;
         ALTER TABLE hub_workspaces DROP COLUMN dispatch_held;
         ALTER TABLE hub_workspaces DROP COLUMN auto_commit;
         ALTER TABLE hub_runs DROP COLUMN dismissed_at_ms;
         ALTER TABLE hub_runs DROP COLUMN chain_depth;
         DROP TABLE IF EXISTS hub_signals;
         DROP TABLE IF EXISTS hub_ingress;
         DROP TABLE IF EXISTS hub_connector_items;
         DROP TABLE IF EXISTS hub_connector_state;",
    )?;
    conn.execute("DROP INDEX IF EXISTS project_memories_by_scope", [])?;
    conn.execute("ALTER TABLE project_memories DROP COLUMN scope", [])?;
    drop_studio_tables(&conn)?;
    conn.pragma_update(None, "user_version", 11)?;
    conn.execute(
        "UPDATE meta SET value = '11' WHERE key = 'schema_version'",
        [],
    )?;
    drop(conn);

    let store = Store::open(&path)?;
    let repo = store.mcp_cache();
    repo.upsert_server_tools(
        "/tmp/ws",
        "packvision",
        &[CachedMcpTool {
            server: "packvision".to_string(),
            name: "list_ops".to_string(),
            description: "List PackVision operations".to_string(),
            schema: serde_json::json!({"type": "object"}),
            read_only: true,
        }],
    )?;
    let tools = repo.list_workspace_tools("/tmp/ws", None)?;
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "list_ops");
    repo.delete_server_tools("/tmp/ws", "packvision")?;
    assert!(
        repo.list_workspace_tools("/tmp/ws", Some("packvision"))?
            .is_empty()
    );
    Ok(())
}

#[test]
fn ingress_acceptance_is_atomic_and_rejects_key_reuse() -> Result<()> {
    use meerai_store::{
        HubRunOrigin, HubRunState, IngressOutcome, NewHubAgent, NewHubIngress, NewHubRun,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("ingress.db"))?;
    let hub = store.hub();
    let worker = hub.create_agent(&NewHubAgent {
        name: "ingress-worker".to_string(),
        workspace: "/tmp/biz-ingress".to_string(),
        role: meerai_store::HubAgentRole::Worker,
        worker_type: None,
        lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
        state: meerai_store::HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".to_string(),
        tool_profile: meerai_store::HubToolProfile::Support,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: meerai_store::HubWorkspaceIsolation::SharedLock,
        notify_manager: meerai_store::HubNotifyMode::Never,
        run_deadline_secs: 300,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;
    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, agent_id, created_at_ms, updated_at_ms)
             VALUES ('sess-ingress', '/tmp/biz-ingress', '/tmp/biz-ingress', ?1, 1, 1)",
            rusqlite::params![worker.id],
        )?;
        Ok(())
    })?;

    let draft = |key: &str, hash: &str| NewHubIngress {
        kind: "webhook".to_string(),
        source_id: "trig-1".to_string(),
        event_key: key.to_string(),
        payload_hash: hash.to_string(),
        run: NewHubRun {
            agent_id: worker.id.clone(),
            trigger_id: Some("trig-1".to_string()),
            task_id: None,
            parent_run_id: None,
            chain_depth: 0,
            session_id: "sess-ingress".to_string(),
            prompt: "handle event".to_string(),
            origin: HubRunOrigin::Webhook,
            state: HubRunState::Queued,
        },
    };

    let first = hub.accept_ingress(&draft("evt-1", "hash-a"))?;
    let first_run_id = match &first.outcome {
        IngressOutcome::Accepted { run_id, .. } => run_id.clone(),
        other => panic!("expected acceptance, got {other:?}"),
    };
    assert_eq!(hub.list_runs(None, None, 10)?.len(), 1);

    let retry = hub.accept_ingress(&draft("evt-1", "hash-a"))?;
    assert!(matches!(retry.outcome, IngressOutcome::Duplicate { .. }));
    assert_eq!(
        retry.run.as_ref().map(|run| run.id.as_str()),
        Some(first_run_id.as_str()),
        "a retry must return the originally accepted run"
    );
    assert_eq!(
        hub.list_runs(None, None, 10)?.len(),
        1,
        "a retry must not create a second run"
    );

    let reused = hub.accept_ingress(&draft("evt-1", "hash-b"))?;
    assert!(matches!(reused.outcome, IngressOutcome::KeyReused { .. }));
    assert_eq!(hub.list_runs(None, None, 10)?.len(), 1);

    let second = hub.accept_ingress(&draft("evt-2", "hash-c"))?;
    assert!(matches!(second.outcome, IngressOutcome::Accepted { .. }));
    assert_eq!(hub.list_runs(None, None, 10)?.len(), 2);
    Ok(())
}

#[test]
fn dismiss_failed_run_marks_dismissed_without_deleting_run_or_dedup() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubCostWindow, HubNotifyMode, HubRunOrigin,
        HubRunState, HubToolProfile, HubTriggerKind, HubWebhookAuthMode, HubWorkspaceIsolation,
        NewHubAgent, NewHubRun, NewHubTrigger,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("dismiss.db"))?;
    let hub = store.hub();
    let agent = hub.create_agent(&NewHubAgent {
        name: "orch".to_string(),
        workspace: "/tmp/ws-dismiss".to_string(),
        role: HubAgentRole::Orchestrator,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Orchestrator,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "auto".to_string(),
        tool_profile: HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Never,
        run_deadline_secs: 300,
        max_cost_usd: None,
        cost_window: HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;
    let trigger = hub.create_trigger(&NewHubTrigger {
        agent_id: agent.id.clone(),
        workspace: None,
        target_worker_type: None,
        kind: HubTriggerKind::Webhook,
        spec: "secret".to_string(),
        auth_mode: HubWebhookAuthMode::Bearer,
        prompt: "run".to_string(),
        enabled: true,
        next_fire_ms: None,
        timezone: None,
    })?;
    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, agent_id, created_at_ms, updated_at_ms)
             VALUES ('sess-dismiss', '/tmp/ws-dismiss', '/tmp/ws-dismiss', ?1, 1, 1)",
            rusqlite::params![agent.id],
        )?;
        Ok(())
    })?;
    let run = hub.create_run(&NewHubRun {
        agent_id: agent.id.clone(),
        trigger_id: Some(trigger.id.clone()),
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "sess-dismiss".to_string(),
        prompt: "webhook event".to_string(),
        origin: HubRunOrigin::Webhook,
        state: HubRunState::Failed,
    })?;
    let dismissed = hub
        .dismiss_failed_run(&run.id)?
        .expect("dismissed run returned");
    assert!(dismissed.dismissed_at_ms.is_some());
    assert!(hub.get_run(&run.id)?.is_some());

    let done = hub.create_run(&NewHubRun {
        agent_id: agent.id,
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "sess-dismiss".to_string(),
        prompt: "ok".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Done,
    })?;
    assert!(hub.dismiss_failed_run(&done.id).is_err());
    Ok(())
}

#[test]
fn hub_signals_record_list_mark_and_prune() -> Result<()> {
    use meerai_store::{HubSignalKind, NewHubSignal};

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("signals.db"))?;
    let signals = store.hub_signals();

    let first = signals.record(&NewHubSignal {
        workspace: "/tmp/ws-signals".to_string(),
        agent_id: Some("agent-1".to_string()),
        run_id: Some("run-1".to_string()),
        kind: HubSignalKind::WorkerTransition,
        payload: "worker finished".to_string(),
        chain_depth: 1,
    })?;
    let second = signals.record(&NewHubSignal {
        workspace: "/tmp/ws-signals".to_string(),
        agent_id: None,
        run_id: None,
        kind: HubSignalKind::Stall,
        payload: "worker stalled".to_string(),
        chain_depth: 2,
    })?;
    assert!(first.delivered_at_ms.is_none());
    assert_eq!(signals.count_pending("/tmp/ws-signals")?, 2);

    let pending = signals.list_pending("/tmp/ws-signals")?;
    assert_eq!(pending.len(), 2);
    assert!(pending.iter().any(|signal| signal.id == first.id));
    assert!(pending.iter().any(|signal| signal.id == second.id));

    assert_eq!(signals.mark_delivered(std::slice::from_ref(&first.id))?, 1);
    assert_eq!(signals.count_pending("/tmp/ws-signals")?, 1);
    assert_eq!(signals.mark_delivered(std::slice::from_ref(&first.id))?, 0);

    let remaining = signals.list_pending("/tmp/ws-signals")?;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, second.id);

    assert_eq!(signals.delete_for_workspace("/tmp/ws-signals")?, 2);
    assert_eq!(signals.count_pending("/tmp/ws-signals")?, 0);
    Ok(())
}

#[test]
fn workspace_dispatch_hold_round_trips() -> Result<()> {
    use meerai_store::{HubCostWindow, HubWorkspacePatch, NewHubWorkspace};

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("hold.db"))?;
    let hub = store.hub();
    let ws = hub.create_workspace(&NewHubWorkspace {
        name: "hold-ws".to_string(),
        path: "/tmp/hold-ws".to_string(),
        orchestrator_provider: None,
        orchestrator_model: None,
        default_effort: None,
        default_temperature: None,
        max_cost_usd: None,
        cost_window: HubCostWindow::Lifetime,
        network_policy: None,
        dirs: Vec::new(),
    })?;
    assert!(!ws.dispatch_held);

    let held = hub
        .update_workspace(
            &ws.id,
            &HubWorkspacePatch {
                dispatch_held: Some(true),
                ..Default::default()
            },
        )?
        .expect("held workspace");
    assert!(held.dispatch_held);

    let released = hub
        .update_workspace(
            &ws.id,
            &HubWorkspacePatch {
                dispatch_held: Some(false),
                ..Default::default()
            },
        )?
        .expect("released workspace");
    assert!(!released.dispatch_held);
    Ok(())
}

#[test]
fn connector_config_merge_delivery_and_pending_run_queries() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubConnectorItemKind,
        HubConnectorItemStatus, HubCostWindow, HubNotifyMode, HubToolProfile,
        HubWorkspaceIsolation, NewHubAgent, NewHubConnectorItem, NewHubWorkspace,
    };
    use std::collections::BTreeMap;

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("conn-helpers.db"))?;
    let hub = store.hub();

    let ws = "/tmp/ws-conn-helpers";
    hub.create_workspace(&NewHubWorkspace {
        name: "ws-conn-helpers".to_string(),
        path: ws.to_string(),
        orchestrator_provider: None,
        orchestrator_model: None,
        default_effort: None,
        default_temperature: None,
        max_cost_usd: None,
        cost_window: HubCostWindow::Lifetime,
        network_policy: None,
        dirs: Vec::new(),
    })?;
    let agent = hub.create_agent(&NewHubAgent {
        name: "orch".to_string(),
        workspace: ws.to_string(),
        role: HubAgentRole::Orchestrator,
        worker_type: None,
        lifecycle: HubAgentLifecycle::Orchestrator,
        state: HubAgentState::Active,
        idle_ttl_secs: None,
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".to_string(),
        tool_profile: HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        run_deadline_secs: 300,
        max_cost_usd: None,
        cost_window: HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;
    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('s-conn', ?1, ?1, 1, 1)",
            [ws],
        )?;
        Ok(())
    })?;
    hub.attach_session_to_agent("s-conn", &agent.id, Some("connector:chat:thr-1"))?;
    assert_eq!(
        hub.session_external_thread_key("s-conn")?.as_deref(),
        Some("connector:chat:thr-1")
    );

    let first_patch: BTreeMap<String, String> = [
        ("channel_id".to_string(), "111".to_string()),
        ("allowed_senders".to_string(), "u1".to_string()),
    ]
    .into_iter()
    .collect();
    let merged = hub.merge_connector_config(ws, "chat", &first_patch)?;
    assert_eq!(merged.get("channel_id").map(String::as_str), Some("111"));
    assert_eq!(
        merged.get("allowed_senders").map(String::as_str),
        Some("u1")
    );

    let second_patch: BTreeMap<String, String> = [("channel_id".to_string(), "222".to_string())]
        .into_iter()
        .collect();
    let merged2 = hub.merge_connector_config(ws, "chat", &second_patch)?;
    assert_eq!(merged2.get("channel_id").map(String::as_str), Some("222"));
    assert_eq!(
        merged2.get("allowed_senders").map(String::as_str),
        Some("u1")
    );

    let item = hub.create_connector_item(&NewHubConnectorItem {
        short_id: None,
        workspace: ws.to_string(),
        connector_id: "chat".to_string(),
        kind: HubConnectorItemKind::OrchestratorRun,
        session_id: Some("s-conn".to_string()),
        request_id: Some("run-1".to_string()),
        permission_request_id: None,
        external_chat: String::new(),
        external_message_id: None,
    })?;
    hub.update_connector_item_delivery(&item.short_id, Some("chat-9"), Some("msg-9"))?;
    let updated = hub.get_connector_item(&item.short_id)?.unwrap();
    assert_eq!(updated.external_chat, "chat-9");
    assert_eq!(updated.external_message_id.as_deref(), Some("msg-9"));

    let pending_runs = hub.list_pending_connector_items_by_run("run-1")?;
    assert_eq!(pending_runs.len(), 1);
    assert_eq!(pending_runs[0].short_id, item.short_id);
    assert!(hub.resolve_connector_item(&item.short_id, HubConnectorItemStatus::Resolved)?);
    assert!(hub.list_pending_connector_items_by_run("run-1")?.is_empty());
    Ok(())
}

#[test]
fn v18_to_v19_migration_preserves_rows_and_foreign_keys() -> Result<()> {
    let dir = TempDir::new()?;
    let db_path = dir.path().join("v18.db");
    let conn = rusqlite::Connection::open(&db_path)?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    for sql in [
        include_str!("../src/migrations/v1.sql"),
        include_str!("../src/migrations/v2.sql"),
        include_str!("../src/migrations/v3.sql"),
        include_str!("../src/migrations/v4.sql"),
        include_str!("../src/migrations/v5.sql"),
        include_str!("../src/migrations/v6.sql"),
        include_str!("../src/migrations/v7.sql"),
        include_str!("../src/migrations/v8.sql"),
        include_str!("../src/migrations/v9.sql"),
        include_str!("../src/migrations/v10.sql"),
        include_str!("../src/migrations/v11.sql"),
        include_str!("../src/migrations/v12.sql"),
        include_str!("../src/migrations/v13.sql"),
        include_str!("../src/migrations/v14.sql"),
        include_str!("../src/migrations/v15.sql"),
        include_str!("../src/migrations/v16.sql"),
        include_str!("../src/migrations/v17.sql"),
        include_str!("../src/migrations/v18.sql"),
    ] {
        conn.execute_batch(sql)?;
    }
    conn.execute_batch(
        "PRAGMA user_version = 18;
         INSERT INTO hub_agents (
             id, name, workspace, agent_definition, instructions, provider, model,
             approval_mode, tool_profile, allowed_tools_json, permissions_yaml, capabilities_json,
             workspace_isolation, run_deadline_secs, max_cost_usd, cost_window, max_concurrency,
             role, managed_by, notify_manager, state, effort, temperature, created_at_ms, updated_at_ms
         ) VALUES
         ('orch-1', 'ws-orch', '/tmp/mig-ws', NULL, NULL, NULL, NULL, 'auto', 'full', NULL, NULL, NULL,
          'shared_lock', 1800, NULL, 'lifetime', NULL, 'orchestrator', NULL, 'always', 'active', NULL, NULL, 1, 1),
         ('wrk-1', 'ws-worker', '/tmp/mig-ws', 'explorer', NULL, NULL, NULL, 'ask', 'readonly', NULL, NULL, NULL,
          'shared_lock', 600, NULL, 'lifetime', NULL, 'worker', 'orch-1', 'always', 'active', NULL, NULL, 1, 1);
         INSERT INTO sessions (id, project_root, cwd, title, created_at_ms, updated_at_ms)
         VALUES ('sess-1', '/tmp/mig-ws', '/tmp/mig-ws', 'Legacy session', 1, 1);
         INSERT INTO hub_runs (
             id, agent_id, trigger_id, task_id, parent_run_id, chain_depth, session_id, prompt,
             origin, state, parked_reason, started_at_ms, ended_at_ms, last_event_at_ms, est_cost_usd, error, dismissed_at_ms
         ) VALUES (
             'run-1', 'wrk-1', NULL, NULL, NULL, 0, 'sess-1', 'hello', 'manual', 'done', NULL, 10, 20, 20, 0.01, NULL, NULL
         );
         INSERT INTO hub_triggers (
             id, agent_id, kind, spec, auth_mode, prompt, enabled, next_fire_ms, timezone, created_at_ms, updated_at_ms
         ) VALUES (
             'trig-1', 'wrk-1', 'webhook', '', 'bearer', 'ping', 1, NULL, NULL, 1, 1
         );
         INSERT INTO project_memories (
             id, project_root, kind, title, body, source_session_id, pinned, created_at_ms, updated_at_ms
         ) VALUES (
             'mem-1', '/tmp/mig-ws', 'fact', 'Legacy fact', 'Stored in v18', NULL, 0, 1, 1
         );",
    )?;
    drop(conn);

    let store = Store::open(&db_path)?;
    let verify_conn = rusqlite::Connection::open(&db_path)?;
    let mut fk_stmt = verify_conn.prepare("PRAGMA foreign_key_check")?;
    let fk_rows: Vec<String> = fk_stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<std::result::Result<_, _>>()?;
    assert!(fk_rows.is_empty(), "foreign_key_check failed: {fk_rows:?}");
    let version: i64 = verify_conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, 24);

    let hub = store.hub();
    let orch = hub.get_agent("orch-1")?.unwrap();
    assert_eq!(
        orch.lifecycle,
        meerai_store::HubAgentLifecycle::Orchestrator
    );
    assert_eq!(orch.worker_type, None);
    let wrk = hub.get_agent("wrk-1")?.unwrap();
    assert_eq!(wrk.lifecycle, meerai_store::HubAgentLifecycle::Ephemeral);
    assert_eq!(wrk.worker_type.as_deref(), Some("explorer"));
    assert_eq!(wrk.idle_ttl_secs, Some(300));
    let runs = hub.list_runs(Some("/tmp/mig-ws"), Some("wrk-1"), 10)?;
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].id, "run-1");
    let trig = hub.get_trigger("trig-1")?.unwrap();
    assert_eq!(trig.workspace.as_deref(), Some("/tmp/mig-ws"));
    let mems = store
        .memories()
        .list_in_scope("/tmp/mig-ws", &meerai_store::MemoryScope::Workspace)?;
    assert_eq!(mems.len(), 1);
    assert_eq!(mems[0].scope, meerai_store::MemoryScope::Workspace);
    Ok(())
}

#[test]
fn hub_workspace_auto_commit_defaults_true_and_updates() -> Result<()> {
    let store = Store::open(":memory:")?;
    let hub = store.hub();
    let created = hub.create_workspace(&meerai_store::NewHubWorkspace {
        name: "AutoCommitWs".to_string(),
        path: "/tmp/auto-commit-ws".to_string(),
        orchestrator_provider: None,
        orchestrator_model: None,
        default_effort: None,
        default_temperature: None,
        max_cost_usd: None,
        cost_window: meerai_store::HubCostWindow::Lifetime,
        network_policy: None,
        dirs: Vec::new(),
    })?;
    assert!(created.auto_commit);

    let updated = hub
        .update_workspace(
            &created.id,
            &meerai_store::HubWorkspacePatch {
                auto_commit: Some(false),
                ..Default::default()
            },
        )?
        .expect("workspace exists");
    assert!(!updated.auto_commit);
    assert!(!hub.get_workspace(&created.id)?.unwrap().auto_commit);

    let reenabled = hub
        .update_workspace(
            &created.id,
            &meerai_store::HubWorkspacePatch {
                auto_commit: Some(true),
                ..Default::default()
            },
        )?
        .expect("workspace exists");
    assert!(reenabled.auto_commit);
    Ok(())
}

#[test]
fn soft_termination_preserves_runs_and_allows_name_reuse() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubCostWindow, HubNotifyMode, HubRunOrigin,
        HubRunState, HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubRun,
    };

    let dir = TempDir::new()?;
    let db_path = dir.path().join("soft-term.db");
    let store = Store::open(&db_path)?;
    let hub = store.hub();
    let make_worker = |name: &str| NewHubAgent {
        name: name.to_string(),
        workspace: "/tmp/ws-term".to_string(),
        role: HubAgentRole::Worker,
        worker_type: Some("explorer".to_string()),
        lifecycle: HubAgentLifecycle::Ephemeral,
        state: HubAgentState::Active,
        idle_ttl_secs: Some(60),
        managed_by: None,
        agent_definition: Some("explorer".to_string()),
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".to_string(),
        tool_profile: HubToolProfile::Readonly,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        run_deadline_secs: 600,
        max_cost_usd: None,
        cost_window: HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    };
    let w1 = hub.create_agent(&make_worker("exp-reuse"))?;
    let conn = Connection::open(&db_path)?;
    conn.execute(
        "INSERT INTO sessions (id, project_root, cwd, title, agent_id, created_at_ms, updated_at_ms)
         VALUES ('s-term-1', '/tmp/ws-term', '/tmp/ws-term', 'Explore auth', ?1, 1, 1)",
        [&w1.id],
    )?;
    drop(conn);
    let _run = hub.create_run(&NewHubRun {
        agent_id: w1.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "s-term-1".to_string(),
        prompt: "inspect auth".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Done,
    })?;

    let terminated = hub.terminate_agent(&w1.id, 123_456)?.unwrap();
    assert_eq!(terminated.state, HubAgentState::Terminated);
    assert_eq!(terminated.terminated_at_ms, Some(123_456));
    assert!(hub.list_agents(Some("/tmp/ws-term"))?.is_empty());
    let all = hub.list_agents_including_terminated(Some("/tmp/ws-term"))?;
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].state, HubAgentState::Terminated);
    assert_eq!(
        hub.list_runs(Some("/tmp/ws-term"), Some(&w1.id), 10)?.len(),
        1
    );

    let w2 = hub.create_agent(&make_worker("exp-reuse"))?;
    assert_ne!(w1.id, w2.id);
    assert_eq!(hub.list_agents(Some("/tmp/ws-term"))?.len(), 1);
    Ok(())
}

#[test]
fn memory_scopes_isolate_list_search_prompt_and_compaction() -> Result<()> {
    use meerai_store::{MemoryScope, NewProjectMemory, ProjectMemoryKind};

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("mem-scope.db"))?;
    let repo = store.memories();
    let ws = "/tmp/ws-mem";
    let exp_scope = MemoryScope::WorkerType("explorer".to_string());
    let imp_scope = MemoryScope::WorkerType("implementer".to_string());

    repo.insert(&NewProjectMemory {
        project_root: ws.to_string(),
        scope: MemoryScope::Workspace,
        kind: ProjectMemoryKind::Decision,
        title: "Workspace auth".to_string(),
        body: "Global token policy".to_string(),
        source_session_id: None,
        pinned: true,
    })?;
    repo.insert(&NewProjectMemory {
        project_root: ws.to_string(),
        scope: exp_scope.clone(),
        kind: ProjectMemoryKind::Fact,
        title: "Auth file".to_string(),
        body: "Auth lives in auth.rs".to_string(),
        source_session_id: None,
        pinned: true,
    })?;
    repo.insert(&NewProjectMemory {
        project_root: ws.to_string(),
        scope: exp_scope.clone(),
        kind: ProjectMemoryKind::Fact,
        title: "Auth file".to_string(),
        body: "Auth lives in auth.rs and oauth.rs".to_string(),
        source_session_id: None,
        pinned: false,
    })?;
    repo.insert(&NewProjectMemory {
        project_root: ws.to_string(),
        scope: imp_scope.clone(),
        kind: ProjectMemoryKind::Progress,
        title: "Build".to_string(),
        body: "Tests passed".to_string(),
        source_session_id: None,
        pinned: true,
    })?;

    assert_eq!(repo.list_in_scope(ws, &MemoryScope::Workspace)?.len(), 1);
    assert_eq!(repo.list_in_scope(ws, &exp_scope)?.len(), 2);
    assert_eq!(repo.list_in_scope(ws, &imp_scope)?.len(), 1);
    assert_eq!(repo.search_in_scope(ws, &exp_scope, "auth.rs")?.len(), 2);
    assert!(repo.search_in_scope(ws, &imp_scope, "auth.rs")?.is_empty());

    let exp_prompt = repo.prompt_block_in_scope(ws, &exp_scope, 2048)?.unwrap();
    assert!(exp_prompt.contains("Auth lives in auth.rs"));
    assert!(!exp_prompt.contains("Tests passed"));
    let imp_prompt = repo.prompt_block_in_scope(ws, &imp_scope, 2048)?.unwrap();
    assert!(imp_prompt.contains("Tests passed"));
    assert!(!imp_prompt.contains("Auth lives in auth.rs"));

    let outcome = repo.compact_deterministic_in_scope(ws, &exp_scope, true)?;
    assert_eq!(outcome.before_count, 2);
    assert_eq!(outcome.after_count, 1);
    assert_eq!(repo.list_in_scope(ws, &MemoryScope::Workspace)?.len(), 1);
    assert_eq!(repo.list_in_scope(ws, &imp_scope)?.len(), 1);

    let counts = repo.count_by_scope(ws)?;
    assert_eq!(counts.get("workspace").copied(), Some(1));
    assert_eq!(counts.get("worker_type:explorer").copied(), Some(1));
    assert_eq!(counts.get("worker_type:implementer").copied(), Some(1));
    Ok(())
}

#[test]
fn v20_prune_terminated_agents_excludes_escalated_and_pending_env_requests() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubCostWindow, HubEnvRequestKind,
        HubEnvRequestStatus, HubNotifyMode, HubPermissionRequestKind, HubPermissionRequestStatus,
        HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubEnvRequest,
        NewHubPermissionRequest,
    };

    let dir = TempDir::new()?;
    let store = Store::open(dir.path().join("store.db"))?;
    let hub = store.hub();
    let ws = "/tmp/ws-prune";
    hub.register_workspace(ws)?;

    let mk_agent = |name: &str| {
        hub.create_agent(&NewHubAgent {
            name: name.into(),
            workspace: ws.into(),
            role: HubAgentRole::Worker,
            worker_type: Some("implementer".into()),
            lifecycle: HubAgentLifecycle::Ephemeral,
            state: HubAgentState::Terminated,
            idle_ttl_secs: Some(300),
            managed_by: None,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".into(),
            tool_profile: HubToolProfile::Full,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            run_deadline_secs: 600,
            max_cost_usd: None,
            cost_window: HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
    };

    let prunable = mk_agent("prunable")?;
    let with_escalated = mk_agent("with-escalated")?;
    let with_env = mk_agent("with-env")?;

    let perm = hub.create_permission_request(&NewHubPermissionRequest {
        workspace: ws.into(),
        worker_id: with_escalated.id.clone(),
        worker_name: with_escalated.name.clone(),
        session_id: Some("s-esc".into()),
        kind: HubPermissionRequestKind::Network,
        target: "example.com".into(),
        requested_level: "allow".into(),
        reason: "need network".into(),
        status: HubPermissionRequestStatus::Escalated,
    })?;
    assert_eq!(perm.status, HubPermissionRequestStatus::Escalated);

    hub.create_env_request(&NewHubEnvRequest {
        workspace: ws.into(),
        worker_id: with_env.id.clone(),
        worker_name: with_env.name.clone(),
        session_id: None,
        key: "SECRET_KEY".into(),
        description: "needed".into(),
        is_secret: true,
        kind: HubEnvRequestKind::ProvideAndGrant,
        reason: "need secret".into(),
        status: HubEnvRequestStatus::PendingUser,
        target_agent_id: Some(with_env.id.clone()),
    })?;

    let pruned = hub.prune_terminated_agents_without_runs(u64::MAX)?;
    assert!(pruned >= 1);
    assert!(hub.get_agent(&prunable.id)?.is_none());
    assert!(hub.get_agent(&with_escalated.id)?.is_some());
    assert!(hub.get_agent(&with_env.id)?.is_some());
    Ok(())
}

#[test]
fn hub_permission_request_round_trips_binary_kind() -> Result<()> {
    use meerai_store::{
        HubAgentLifecycle, HubAgentRole, HubAgentState, HubCostWindow, HubNotifyMode,
        HubPermissionRequestKind, HubPermissionRequestStatus, HubToolProfile,
        HubWorkspaceIsolation, NewHubAgent, NewHubPermissionRequest,
    };
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path().join("hub-binary.db"))?;
    let hub = store.hub();
    let ws = dir.path().to_string_lossy().to_string();
    hub.register_workspace(&ws)?;
    let agent = hub.create_agent(&NewHubAgent {
        name: "worker".into(),
        workspace: ws.clone(),
        role: HubAgentRole::Worker,
        worker_type: Some("implementer".into()),
        lifecycle: HubAgentLifecycle::Ephemeral,
        state: HubAgentState::Active,
        idle_ttl_secs: Some(300),
        managed_by: None,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "plan".into(),
        tool_profile: HubToolProfile::Readonly,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        run_deadline_secs: 600,
        max_cost_usd: None,
        cost_window: HubCostWindow::Lifetime,
        max_concurrency: None,
        effort: None,
        temperature: None,
    })?;
    let created = hub.create_permission_request(&NewHubPermissionRequest {
        workspace: ws.clone(),
        worker_id: agent.id.clone(),
        worker_name: agent.name.clone(),
        session_id: Some("s-bin".into()),
        kind: HubPermissionRequestKind::Binary,
        target: "uv".into(),
        requested_level: "allow".into(),
        reason: "need uv".into(),
        status: HubPermissionRequestStatus::Escalated,
    })?;
    let fetched = hub
        .get_permission_request(&created.id)?
        .expect("binary permission request");
    assert_eq!(fetched.kind, HubPermissionRequestKind::Binary);
    assert_eq!(fetched.target, "uv");
    assert_eq!(fetched.status, HubPermissionRequestStatus::Escalated);
    Ok(())
}
