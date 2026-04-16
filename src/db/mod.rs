use crate::models::{Project, RankedCombo, SpyEvent, Task, TimeEntry};
use crate::spy::types::LinearIssueInfo;
use rusqlite::{Connection, Result as SqlResult, params};
use std::path::Path;
use thiserror::Error;

mod assignments;
mod entries;
mod linear;
mod spy;

#[cfg(test)]
mod tests;

#[derive(Error, Debug)]
pub enum DbError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self, DbError> {
        let conn = Connection::open(path)?;
        let mut db = Self { conn };
        db.register_scalar_functions()?;
        db.migrate()?;
        Ok(db)
    }

    pub fn open_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory()?;
        let mut db = Self { conn };
        db.register_scalar_functions()?;
        db.migrate()?;
        Ok(db)
    }

    /// Register math helpers the bundled SQLite build doesn't ship with.
    fn register_scalar_functions(&self) -> Result<(), DbError> {
        use rusqlite::functions::FunctionFlags;
        self.conn.create_scalar_function(
            "exp",
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| {
                let x: f64 = ctx.get(0)?;
                Ok(x.exp())
            },
        )?;
        Ok(())
    }

    /// Run schema migrations.
    ///
    /// Version history:
    ///   v1–v2: Legacy (pre-refactor). v2 was never actually set.
    ///   v3:    Composite PK on tasks + full initial schema (all tables,
    ///          views, indexes).
    ///   v4:    `recent_combos` view gains a `recency_score` column.
    fn migrate(&mut self) -> Result<(), DbError> {
        self.conn
            .execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;

        let version: i32 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;

        if version < 3 {
            // Fix tasks table to use composite PK (project_id, id) since
            // Harvest reuses task IDs across projects.
            self.conn
                .execute_batch("DROP TABLE IF EXISTS tasks;")?;

            self.apply_base_schema()?;
            self.conn.execute_batch("PRAGMA user_version = 3;")?;
        }

        if version < 4 {
            // Rebuild `recent_combos` so it exposes `recency_score`.
            // `apply_base_schema` is idempotent; the `DROP VIEW IF EXISTS`
            // inside it re-creates the view with the new column.
            self.apply_base_schema()?;
            self.conn.execute_batch("PRAGMA user_version = 4;")?;
        }

        Ok(())
    }

    /// Create all tables, views, and indexes. Every statement uses
    /// `IF NOT EXISTS` (or `DROP VIEW … CREATE VIEW`) so it is safe
    /// to call on a database that already has some or all objects.
    fn apply_base_schema(&mut self) -> Result<(), DbError> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS projects (
                 id INTEGER PRIMARY KEY,
                 client_id INTEGER NOT NULL,
                 client_name TEXT NOT NULL,
                 name TEXT NOT NULL,
                 code TEXT NOT NULL DEFAULT '',
                 is_active INTEGER NOT NULL DEFAULT 1,
                 is_billable INTEGER NOT NULL DEFAULT 1
             );

             CREATE TABLE IF NOT EXISTS tasks (
                 id INTEGER NOT NULL,
                 project_id INTEGER NOT NULL REFERENCES projects(id),
                 name TEXT NOT NULL,
                 is_billable INTEGER NOT NULL DEFAULT 1,
                 is_active INTEGER NOT NULL DEFAULT 1,
                 PRIMARY KEY(project_id, id)
             );

             CREATE TABLE IF NOT EXISTS time_entries (
                 id INTEGER PRIMARY KEY,
                 project_id INTEGER NOT NULL REFERENCES projects(id),
                 task_id INTEGER NOT NULL,
                 spent_date TEXT NOT NULL,
                 started_time TEXT,
                 ended_time TEXT,
                 hours REAL NOT NULL DEFAULT 0,
                 notes TEXT NOT NULL DEFAULT '',
                 is_running INTEGER NOT NULL DEFAULT 0,
                 timer_started_at TEXT,
                 project_code TEXT NOT NULL DEFAULT '',
                 project_name TEXT NOT NULL DEFAULT '',
                 client_name TEXT NOT NULL DEFAULT '',
                 task_name TEXT NOT NULL DEFAULT '',
                 synced_at TEXT NOT NULL DEFAULT (datetime('now'))
             );

             CREATE INDEX IF NOT EXISTS idx_time_entries_date
                 ON time_entries(spent_date);

             DROP VIEW IF EXISTS recent_combos;
             CREATE VIEW recent_combos AS
             SELECT
                 te.project_id,
                 te.task_id,
                 te.project_code,
                 te.project_name,
                 te.client_name,
                 te.task_name,
                 p.is_billable,
                 COUNT(*) as use_count,
                 MAX(te.spent_date) as last_used,
                 SUM(exp(-(julianday('now') - julianday(te.spent_date)) / 7.0))
                     as recency_score
             FROM time_entries te
             JOIN projects p ON p.id = te.project_id
             JOIN tasks t ON t.id = te.task_id AND t.project_id = te.project_id
             WHERE p.is_active = 1 AND t.is_active = 1
             GROUP BY te.project_id, te.task_id
             ORDER BY recency_score DESC, last_used DESC;

             CREATE TABLE IF NOT EXISTS spy_events (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 ts TEXT NOT NULL DEFAULT (datetime('now')),
                 kind TEXT NOT NULL,
                 payload_json TEXT NOT NULL DEFAULT '{}'
             );

             CREATE INDEX IF NOT EXISTS idx_spy_events_ts
                 ON spy_events(ts DESC);

             CREATE TABLE IF NOT EXISTS spy_state (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL,
                 updated_at TEXT NOT NULL DEFAULT (datetime('now'))
             );

             CREATE TABLE IF NOT EXISTS spy_patterns (
                 pattern TEXT NOT NULL,
                 ticket_key TEXT NOT NULL,
                 hits INTEGER NOT NULL DEFAULT 1,
                 last_seen TEXT NOT NULL DEFAULT (datetime('now')),
                 PRIMARY KEY(pattern, ticket_key)
             );

             CREATE INDEX IF NOT EXISTS idx_spy_patterns_pattern_hits
                 ON spy_patterns(pattern, hits DESC);

             CREATE TABLE IF NOT EXISTS spy_combo_patterns (
                 pattern TEXT NOT NULL,
                 project_id INTEGER NOT NULL,
                 task_id INTEGER NOT NULL,
                 hits INTEGER NOT NULL DEFAULT 1,
                 last_seen TEXT NOT NULL DEFAULT (datetime('now')),
                 PRIMARY KEY(pattern, project_id, task_id)
             );

             CREATE INDEX IF NOT EXISTS idx_spy_combo_patterns_pattern_hits
                 ON spy_combo_patterns(pattern, hits DESC);

             CREATE TABLE IF NOT EXISTS linear_issue_cache (
                 ticket_key TEXT PRIMARY KEY,
                 title TEXT,
                 project_name TEXT,
                 fetched_at TEXT NOT NULL,
                 payload_json TEXT NOT NULL DEFAULT '{}'
             );",
        )?;
        Ok(())
    }

    fn transaction<F>(&self, f: F) -> Result<(), DbError>
    where
        F: FnOnce(&rusqlite::Connection) -> Result<(), DbError>,
    {
        let tx = self.conn.unchecked_transaction()?;
        f(&tx)?;
        tx.commit()?;
        Ok(())
    }
}
