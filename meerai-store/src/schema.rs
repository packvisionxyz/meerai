use anyhow::{Context, Result, bail};
use rusqlite::{Connection, TransactionBehavior};

const VERSION: i64 = 8;

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (1, "initialize SQLite store schema", include_str!("v1.sql")),
    (
        2,
        "migrate SQLite store schema to v2",
        include_str!("v2.sql"),
    ),
    (
        3,
        "migrate SQLite store schema to v3",
        include_str!("v3.sql"),
    ),
    (
        4,
        "migrate SQLite store schema to v4",
        include_str!("v4.sql"),
    ),
    (
        5,
        "migrate SQLite store schema to v5",
        include_str!("v5.sql"),
    ),
    (
        6,
        "migrate SQLite store schema to v6",
        include_str!("v6.sql"),
    ),
    (
        7,
        "migrate SQLite store schema to v7",
        include_str!("v7.sql"),
    ),
    (
        8,
        "migrate SQLite store schema to v8",
        include_str!("v8.sql"),
    ),
];

pub(crate) fn initialize(conn: &mut Connection) -> Result<()> {
    let current = version(conn)?;
    if current == VERSION {
        return Ok(());
    }
    if current > VERSION {
        bail!("unsupported SQLite store schema version {current} (expected {VERSION})");
    }

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let pending = version(&tx)?;
    let known = pending == 0 || MIGRATIONS.iter().any(|(target, _, _)| *target == pending);
    if pending > VERSION || !known {
        bail!("unsupported SQLite store schema version {pending} (expected {VERSION})");
    }
    for (target, context, sql) in MIGRATIONS {
        if *target > pending {
            tx.execute_batch(sql).context(*context)?;
        }
    }
    record_version(&tx)?;
    tx.commit()?;
    Ok(())
}

fn record_version(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    tx.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', ?1)",
        [VERSION.to_string()],
    )?;
    tx.pragma_update(None, "user_version", VERSION)?;
    Ok(())
}

fn version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
}

pub(crate) fn validate(conn: &Connection) -> Result<()> {
    let actual = version(conn)?;
    anyhow::ensure!(
        actual == VERSION,
        "unsupported SQLite store schema version {actual} (expected {VERSION})"
    );
    Ok(())
}
