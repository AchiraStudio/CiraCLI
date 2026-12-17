use crate::app::errors::AppResult;
use rusqlite::Connection;
use std::{path::Path, sync::Mutex};

/// Ordered; index + 1 is the schema version stored in `PRAGMA user_version`.
const MIGRATIONS: &[&str] = &[
    include_str!("migrations/001_init.sql"),
    include_str!("migrations/002_workspace_ui.sql"),
    include_str!("migrations/003_archive.sql"),
    include_str!("migrations/004_attachments.sql"),
    include_str!("migrations/005_skills.sql"),
    include_str!("migrations/006_runs_knowledge_skills.sql"),
    include_str!("migrations/007_mcp_monitoring.sql"),
    include_str!("migrations/008_compaction.sql"),
    include_str!("migrations/009_tasks_endpoints.sql"),
    include_str!("migrations/010_message_parts.sql"),
    include_str!("migrations/011_plan_completion.sql"),
    include_str!("migrations/012_context_sessions.sql"),
    include_str!("migrations/013_usage.sql"),
];

pub struct Db(pub Mutex<Connection>);

/// The schema this build writes.
pub fn version() -> i64 {
    MIGRATIONS.len() as i64
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        let mut conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::prepare(&mut conn)?;
        Ok(Db(Mutex::new(conn)))
    }

    fn prepare(conn: &mut Connection) -> AppResult<()> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrate(conn)
    }
}

pub fn migrate(conn: &mut Connection) -> AppResult<()> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
        tracing::info!(version = i + 1, "applied migration");
    }
    Ok(())
}

#[cfg(test)]
pub fn open_memory() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    Db::prepare(&mut conn).unwrap();
    conn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_idempotent() {
        let mut conn = open_memory();
        migrate(&mut conn).unwrap();
        let v: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64);
    }
}
