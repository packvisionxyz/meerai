use anyhow::{Context, Result, bail};
use rusqlite::{Connection, TransactionBehavior};

const VERSION: i64 = 26;

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (
        1,
        "initialize SQLite store schema",
        include_str!("migrations/v1.sql"),
    ),
    (
        2,
        "migrate SQLite store schema to v2",
        include_str!("migrations/v2.sql"),
    ),
    (
        3,
        "migrate SQLite store schema to v3",
        include_str!("migrations/v3.sql"),
    ),
    (
        4,
        "migrate SQLite store schema to v4",
        include_str!("migrations/v4.sql"),
    ),
    (
        5,
        "migrate SQLite store schema to v5",
        include_str!("migrations/v5.sql"),
    ),
    (
        6,
        "migrate SQLite store schema to v6",
        include_str!("migrations/v6.sql"),
    ),
    (
        7,
        "migrate SQLite store schema to v7",
        include_str!("migrations/v7.sql"),
    ),
    (
        8,
        "migrate SQLite store schema to v8",
        include_str!("migrations/v8.sql"),
    ),
    (
        9,
        "migrate SQLite store schema to v9",
        include_str!("migrations/v9.sql"),
    ),
    (
        10,
        "migrate SQLite store schema to v10",
        include_str!("migrations/v10.sql"),
    ),
    (
        11,
        "migrate SQLite store schema to v11",
        include_str!("migrations/v11.sql"),
    ),
    (
        12,
        "migrate SQLite store schema to v12",
        include_str!("migrations/v12.sql"),
    ),
    (
        13,
        "migrate SQLite store schema to v13",
        include_str!("migrations/v13.sql"),
    ),
    (
        14,
        "migrate SQLite store schema to v14",
        include_str!("migrations/v14.sql"),
    ),
    (
        15,
        "migrate SQLite store schema to v15",
        include_str!("migrations/v15.sql"),
    ),
    (
        16,
        "migrate SQLite store schema to v16",
        include_str!("migrations/v16.sql"),
    ),
    (
        17,
        "migrate SQLite store schema to v17",
        include_str!("migrations/v17.sql"),
    ),
    (
        18,
        "migrate SQLite store schema to v18",
        include_str!("migrations/v18.sql"),
    ),
    (
        19,
        "migrate SQLite store schema to v19",
        include_str!("migrations/v19.sql"),
    ),
    (
        20,
        "migrate SQLite store schema to v20",
        include_str!("migrations/v20.sql"),
    ),
    (
        21,
        "migrate SQLite store schema to v21",
        include_str!("migrations/v21.sql"),
    ),
    (
        22,
        "migrate SQLite store schema to v22",
        include_str!("migrations/v22.sql"),
    ),
    (
        23,
        "migrate SQLite store schema to v23",
        include_str!("migrations/v23.sql"),
    ),
    (
        24,
        "migrate SQLite store schema to v24",
        include_str!("migrations/v24.sql"),
    ),
    (
        25,
        "migrate SQLite store schema to v25",
        include_str!("migrations/v25.sql"),
    ),
    (
        26,
        "migrate SQLite store schema to v26",
        include_str!("migrations/v26.sql"),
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

    let fk_was_on: i64 = conn.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
    if fk_was_on != 0 {
        conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    }
    let migrate_result = (|| -> Result<()> {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let pending = version(&tx)?;
        if pending == VERSION {
            return Ok(());
        }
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
    })();
    if fk_was_on != 0 {
        let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
    }
    migrate_result?;
    if fk_was_on != 0 {
        let fk_violation = conn.query_row("PRAGMA foreign_key_check", [], |row| {
            let table: String = row.get(0)?;
            let rowid: i64 = row.get(1)?;
            Ok((table, rowid))
        });
        if let Ok((table, rowid)) = fk_violation {
            bail!("SQLite foreign key check failed after migration in {table} row {rowid}");
        }
    }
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
