use crate::models::{Project, RankedCombo, SpyEvent, Task, TimeEntry};
use crate::spy::types::LinearIssueInfo;
use rusqlite::{Connection, Result as SqlResult, params};
use std::path::Path;
use thiserror::Error;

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
        db.migrate()?;
        Ok(db)
    }

    pub fn open_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory()?;
        let mut db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&mut self) -> Result<(), DbError> {
        self.conn
            .execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;

        // v1: tasks need composite PK (project_id, id) since Harvest
        // reuses task IDs across projects.
        let version: i32 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version < 1 {
            self.conn
                .execute_batch("DROP TABLE IF EXISTS tasks; PRAGMA user_version = 1;")?;
        }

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
                 MAX(te.spent_date) as last_used
             FROM time_entries te
             JOIN projects p ON p.id = te.project_id
             JOIN tasks t ON t.id = te.task_id AND t.project_id = te.project_id
             WHERE p.is_active = 1 AND t.is_active = 1
             GROUP BY te.project_id, te.task_id
             ORDER BY last_used DESC, use_count DESC;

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

        if version < 3 {
            self.conn.execute_batch("PRAGMA user_version = 3;")?;
        }
        Ok(())
    }

    pub fn upsert_project(&self, p: &Project) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO projects (id, client_id, client_name, name, code, is_active, is_billable)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                 client_id=excluded.client_id, client_name=excluded.client_name,
                 name=excluded.name, code=excluded.code,
                 is_active=excluded.is_active, is_billable=excluded.is_billable",
            params![
                p.id,
                p.client_id,
                p.client_name,
                p.name,
                p.code,
                p.is_active,
                p.is_billable
            ],
        )?;
        Ok(())
    }

    pub fn upsert_task(&self, t: &Task) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO tasks (id, project_id, name, is_billable, is_active)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(project_id, id) DO UPDATE SET
                 name=excluded.name, is_billable=excluded.is_billable,
                 is_active=excluded.is_active",
            params![t.id, t.project_id, t.name, t.is_billable, t.is_active],
        )?;
        Ok(())
    }

    pub fn upsert_time_entry(&self, e: &TimeEntry) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO time_entries
                 (id, project_id, task_id, spent_date, started_time, ended_time,
                  hours, notes, is_running, timer_started_at,
                  project_code, project_name, client_name, task_name)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
             ON CONFLICT(id) DO UPDATE SET
                 project_id=excluded.project_id, task_id=excluded.task_id,
                 spent_date=excluded.spent_date, started_time=excluded.started_time,
                 ended_time=excluded.ended_time, hours=excluded.hours,
                 notes=excluded.notes, is_running=excluded.is_running,
                 timer_started_at=excluded.timer_started_at,
                 project_code=excluded.project_code, project_name=excluded.project_name,
                 client_name=excluded.client_name, task_name=excluded.task_name,
                 synced_at=datetime('now')",
            params![
                e.id,
                e.project_id,
                e.task_id,
                e.spent_date,
                e.started_time,
                e.ended_time,
                e.hours,
                e.notes,
                e.is_running,
                e.timer_started_at,
                e.project_code,
                e.project_name,
                e.client_name,
                e.task_name,
            ],
        )?;
        Ok(())
    }

    pub fn get_all_combos(&self) -> Result<Vec<RankedCombo>, DbError> {
        // History-based combos first (ranked by recency/frequency),
        // then never-used active assignments at the bottom.
        let mut stmt = self.conn.prepare(
            "SELECT project_id, task_id, project_code, project_name, client_name,
                    task_name, is_billable, use_count, last_used
             FROM recent_combos
             UNION ALL
             SELECT p.id, t.id, p.code, p.name, p.client_name,
                    t.name, p.is_billable, 0, ''
             FROM projects p
             JOIN tasks t ON t.project_id = p.id
             WHERE p.is_active = 1 AND t.is_active = 1
               AND NOT EXISTS (
                   SELECT 1 FROM time_entries te
                   WHERE te.project_id = p.id AND te.task_id = t.id
               )",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(RankedCombo {
                project_id: row.get(0)?,
                task_id: row.get(1)?,
                project_code: row.get(2)?,
                project_name: row.get(3)?,
                client_name: row.get(4)?,
                task_name: row.get(5)?,
                is_billable: row.get(6)?,
                use_count: row.get(7)?,
                last_used: row.get(8)?,
            })
        })?;
        Ok(rows.collect::<SqlResult<Vec<_>>>()?)
    }

    pub fn get_today_entries(&self, date: &str) -> Result<Vec<TimeEntry>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, task_id, spent_date, started_time, ended_time,
                    hours, notes, is_running, timer_started_at,
                    project_code, project_name, client_name, task_name
             FROM time_entries WHERE spent_date = ?1
             ORDER BY started_time IS NULL,
                    printf('%05s', started_time) ASC",
        )?;
        let rows = stmt.query_map(params![date], row_to_time_entry)?;
        Ok(rows.collect::<SqlResult<Vec<_>>>()?)
    }

    pub fn get_running_entry(&self) -> Result<Option<TimeEntry>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, task_id, spent_date, started_time, ended_time,
                    hours, notes, is_running, timer_started_at,
                    project_code, project_name, client_name, task_name
             FROM time_entries WHERE is_running = 1 LIMIT 1",
        )?;
        let mut rows = stmt.query_map([], row_to_time_entry)?;
        match rows.next() {
            Some(Ok(entry)) => Ok(Some(entry)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    pub fn get_recent_entries(&self, limit: usize) -> Result<Vec<TimeEntry>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, task_id, spent_date, started_time, ended_time,
                    hours, notes, is_running, timer_started_at,
                    project_code, project_name, client_name, task_name
             FROM time_entries
             ORDER BY spent_date DESC,
                      COALESCE(started_time, '') DESC,
                      id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], row_to_time_entry)?;
        Ok(rows.collect::<SqlResult<Vec<_>>>()?)
    }

    pub fn transaction<F>(&self, f: F) -> Result<(), DbError>
    where
        F: FnOnce(&rusqlite::Connection) -> Result<(), DbError>,
    {
        let tx = self.conn.unchecked_transaction()?;
        f(&tx)?;
        tx.commit()?;
        Ok(())
    }

    pub fn deactivate_all_assignments(&self) -> Result<(), DbError> {
        self.transaction(|conn| {
            conn.execute("UPDATE projects SET is_active = 0", [])?;
            conn.execute("UPDATE tasks SET is_active = 0", [])?;
            Ok(())
        })
    }

    pub fn clear_running_flags(&self) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE time_entries SET is_running = 0 WHERE is_running = 1",
            [],
        )?;
        Ok(())
    }

    pub fn delete_time_entry(&self, id: i64) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM time_entries WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn prune_spy_events(&self, keep_hours: u64) -> Result<(), DbError> {
        self.conn.execute(
            "DELETE FROM spy_events
             WHERE ts < datetime('now', ?1)",
            params![format!("-{} hours", keep_hours.max(1))],
        )?;
        Ok(())
    }

    pub fn log_spy_event(&self, kind: &str, payload_json: &str) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO spy_events (ts, kind, payload_json)
             VALUES (datetime('now'), ?1, ?2)",
            params![kind, payload_json],
        )?;
        Ok(())
    }

    pub fn get_recent_spy_events(&self, limit: usize) -> Result<Vec<SpyEvent>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts, kind, payload_json
             FROM spy_events
             ORDER BY id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(SpyEvent {
                id: row.get(0)?,
                ts: row.get(1)?,
                kind: row.get(2)?,
                payload_json: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<SqlResult<Vec<_>>>()?)
    }

    pub fn set_spy_state(&self, key: &str, value: &str) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO spy_state (key, value, updated_at)
             VALUES (?1, ?2, datetime('now'))
             ON CONFLICT(key) DO UPDATE
             SET value = excluded.value,
                 updated_at = datetime('now')",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_spy_state(&self, key: &str) -> Result<Option<String>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM spy_state WHERE key = ?1 LIMIT 1")?;
        let mut rows = stmt.query_map(params![key], |row| row.get::<_, String>(0))?;
        match rows.next() {
            Some(Ok(value)) => Ok(Some(value)),
            Some(Err(err)) => Err(err.into()),
            None => Ok(None),
        }
    }

    pub fn delete_spy_state(&self, key: &str) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM spy_state WHERE key = ?1", params![key])?;
        Ok(())
    }

    pub fn reset_spy_data(&self) -> Result<(), DbError> {
        self.conn.execute_batch(
            "DELETE FROM spy_events;
             DELETE FROM spy_state;
             DELETE FROM spy_patterns;
             DELETE FROM spy_combo_patterns;
             DELETE FROM linear_issue_cache;",
        )?;
        Ok(())
    }

    pub fn record_spy_pattern(&self, pattern: &str, ticket_key: &str) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO spy_patterns (pattern, ticket_key, hits, last_seen)
             VALUES (?1, ?2, 1, datetime('now'))
             ON CONFLICT(pattern, ticket_key) DO UPDATE
             SET hits = hits + 1,
                 last_seen = datetime('now')",
            params![pattern, ticket_key],
        )?;
        Ok(())
    }

    pub fn record_spy_combo_pattern(
        &self,
        pattern: &str,
        project_id: i64,
        task_id: i64,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO spy_combo_patterns (pattern, project_id, task_id, hits, last_seen)
             VALUES (?1, ?2, ?3, 1, datetime('now'))
             ON CONFLICT(pattern, project_id, task_id) DO UPDATE
             SET hits = hits + 1,
                 last_seen = datetime('now')",
            params![pattern, project_id, task_id],
        )?;
        Ok(())
    }

    pub fn get_spy_combo_preferences(
        &self,
        pattern: &str,
    ) -> Result<Vec<(i64, i64, i64)>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT project_id, task_id, hits
             FROM spy_combo_patterns
             WHERE pattern = ?1
             ORDER BY hits DESC, last_seen DESC",
        )?;
        let rows = stmt.query_map(params![pattern], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?;
        Ok(rows.collect::<SqlResult<Vec<_>>>()?)
    }

    pub fn best_ticket_for_pattern(&self, pattern: &str) -> Result<Option<String>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT ticket_key
             FROM spy_patterns
             WHERE pattern = ?1
             ORDER BY hits DESC, last_seen DESC
             LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![pattern], |row| row.get::<_, String>(0))?;
        match rows.next() {
            Some(Ok(value)) => Ok(Some(value)),
            Some(Err(err)) => Err(err.into()),
            None => Ok(None),
        }
    }

    pub fn upsert_linear_issue_cache(&self, info: &LinearIssueInfo) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO linear_issue_cache (ticket_key, title, project_name, fetched_at, payload_json)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(ticket_key) DO UPDATE
             SET title = excluded.title,
                 project_name = excluded.project_name,
                 fetched_at = excluded.fetched_at,
                 payload_json = excluded.payload_json",
            params![
                info.ticket_key,
                info.title,
                info.project_name,
                info.fetched_at,
                info.payload_json
            ],
        )?;
        Ok(())
    }

    pub fn get_linear_issue_cache(
        &self,
        ticket_key: &str,
    ) -> Result<Option<LinearIssueInfo>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT ticket_key, title, project_name, fetched_at, payload_json
             FROM linear_issue_cache
             WHERE ticket_key = ?1
             LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![ticket_key], |row| {
            Ok(LinearIssueInfo {
                ticket_key: row.get(0)?,
                title: row.get(1)?,
                project_name: row.get(2)?,
                fetched_at: row.get(3)?,
                payload_json: row.get(4)?,
            })
        })?;
        match rows.next() {
            Some(Ok(value)) => Ok(Some(value)),
            Some(Err(err)) => Err(err.into()),
            None => Ok(None),
        }
    }
}

fn row_to_time_entry(row: &rusqlite::Row) -> SqlResult<TimeEntry> {
    Ok(TimeEntry {
        id: row.get(0)?,
        project_id: row.get(1)?,
        task_id: row.get(2)?,
        spent_date: row.get(3)?,
        started_time: row.get(4)?,
        ended_time: row.get(5)?,
        hours: row.get(6)?,
        notes: row.get(7)?,
        is_running: row.get(8)?,
        timer_started_at: row.get(9)?,
        project_code: row.get(10)?,
        project_name: row.get(11)?,
        client_name: row.get(12)?,
        task_name: row.get(13)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_in_memory_and_upsert() {
        let db = Db::open_memory().unwrap();
        db.upsert_project(&Project {
            id: 1,
            client_id: 100,
            client_name: "Acme".into(),
            name: "Widget".into(),
            code: "ACM-W".into(),
            is_active: true,
            is_billable: true,
        })
        .unwrap();
        db.upsert_task(&Task {
            id: 10,
            project_id: 1,
            name: "Building".into(),
            is_billable: true,
            is_active: true,
        })
        .unwrap();
        db.upsert_time_entry(&TimeEntry {
            id: 1000,
            project_id: 1,
            task_id: 10,
            spent_date: "2026-04-14".into(),
            started_time: Some("09:00".into()),
            ended_time: Some("10:00".into()),
            hours: 1.0,
            notes: String::new(),
            is_running: false,
            timer_started_at: None,
            project_code: "ACM-W".into(),
            project_name: "Widget".into(),
            client_name: "Acme".into(),
            task_name: "Building".into(),
        })
        .unwrap();

        let entries = db.get_today_entries("2026-04-14").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].project_code, "ACM-W");
    }

    #[test]
    fn recent_combos_ranked_by_frequency() {
        let db = Db::open_memory().unwrap();
        db.upsert_project(&Project {
            id: 1,
            client_id: 100,
            client_name: "Acme".into(),
            name: "Alpha".into(),
            code: "A".into(),
            is_active: true,
            is_billable: true,
        })
        .unwrap();
        db.upsert_project(&Project {
            id: 2,
            client_id: 200,
            client_name: "Beta".into(),
            name: "Bravo".into(),
            code: "B".into(),
            is_active: true,
            is_billable: true,
        })
        .unwrap();
        db.upsert_task(&Task {
            id: 10,
            project_id: 1,
            name: "Dev".into(),
            is_billable: true,
            is_active: true,
        })
        .unwrap();
        db.upsert_task(&Task {
            id: 20,
            project_id: 2,
            name: "Dev".into(),
            is_billable: true,
            is_active: true,
        })
        .unwrap();

        let base = TimeEntry {
            id: 0,
            project_id: 0,
            task_id: 0,
            spent_date: String::new(),
            started_time: Some("09:00".into()),
            ended_time: Some("10:00".into()),
            hours: 1.0,
            notes: String::new(),
            is_running: false,
            timer_started_at: None,
            project_code: String::new(),
            project_name: String::new(),
            client_name: String::new(),
            task_name: "Dev".into(),
        };

        // A used once
        db.upsert_time_entry(&TimeEntry {
            id: 1,
            project_id: 1,
            task_id: 10,
            spent_date: "2026-04-10".into(),
            project_code: "A".into(),
            project_name: "Alpha".into(),
            client_name: "Acme".into(),
            ..base.clone()
        })
        .unwrap();

        // B used three times
        for (i, date) in [(2, "2026-04-11"), (3, "2026-04-12"), (4, "2026-04-13")] {
            db.upsert_time_entry(&TimeEntry {
                id: i,
                project_id: 2,
                task_id: 20,
                spent_date: date.into(),
                project_code: "B".into(),
                project_name: "Bravo".into(),
                client_name: "Beta".into(),
                ..base.clone()
            })
            .unwrap();
        }

        let combos = db.get_all_combos().unwrap();
        assert_eq!(combos.len(), 2);
        assert_eq!(combos[0].project_code, "B");
        assert_eq!(combos[0].use_count, 3);
    }

    #[test]
    fn recent_entries_return_latest_first() {
        let db = Db::open_memory().unwrap();
        db.upsert_project(&Project {
            id: 1,
            client_id: 100,
            client_name: "Acme".into(),
            name: "Alpha".into(),
            code: "A".into(),
            is_active: true,
            is_billable: true,
        })
        .unwrap();
        db.upsert_task(&Task {
            id: 10,
            project_id: 1,
            name: "Dev".into(),
            is_billable: true,
            is_active: true,
        })
        .unwrap();

        let base = TimeEntry {
            id: 0,
            project_id: 1,
            task_id: 10,
            spent_date: String::new(),
            started_time: Some("09:00".into()),
            ended_time: Some("10:00".into()),
            hours: 1.0,
            notes: String::new(),
            is_running: false,
            timer_started_at: None,
            project_code: "A".into(),
            project_name: "Alpha".into(),
            client_name: "Acme".into(),
            task_name: "Dev".into(),
        };

        db.upsert_time_entry(&TimeEntry {
            id: 1,
            spent_date: "2026-04-10".into(),
            started_time: Some("08:00".into()),
            ..base.clone()
        })
        .unwrap();
        db.upsert_time_entry(&TimeEntry {
            id: 2,
            spent_date: "2026-04-11".into(),
            started_time: Some("09:15".into()),
            ..base.clone()
        })
        .unwrap();
        db.upsert_time_entry(&TimeEntry {
            id: 3,
            spent_date: "2026-04-11".into(),
            started_time: Some("15:30".into()),
            ..base.clone()
        })
        .unwrap();

        let recent = db.get_recent_entries(2).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].id, 3);
        assert_eq!(recent[1].id, 2);
    }

    #[test]
    fn deactivated_assignments_excluded_from_combos() {
        let db = Db::open_memory().unwrap();
        db.upsert_project(&Project {
            id: 1,
            client_id: 100,
            client_name: "Acme".into(),
            name: "Alpha".into(),
            code: "A".into(),
            is_active: true,
            is_billable: true,
        })
        .unwrap();
        db.upsert_project(&Project {
            id: 2,
            client_id: 200,
            client_name: "Gone".into(),
            name: "Removed".into(),
            code: "G".into(),
            is_active: true,
            is_billable: true,
        })
        .unwrap();
        db.upsert_task(&Task {
            id: 10,
            project_id: 1,
            name: "Dev".into(),
            is_billable: true,
            is_active: true,
        })
        .unwrap();
        db.upsert_task(&Task {
            id: 20,
            project_id: 2,
            name: "Dev".into(),
            is_billable: true,
            is_active: true,
        })
        .unwrap();

        let base = TimeEntry {
            id: 0,
            project_id: 0,
            task_id: 0,
            spent_date: "2026-04-10".into(),
            started_time: Some("09:00".into()),
            ended_time: Some("10:00".into()),
            hours: 1.0,
            notes: String::new(),
            is_running: false,
            timer_started_at: None,
            project_code: String::new(),
            project_name: String::new(),
            client_name: String::new(),
            task_name: "Dev".into(),
        };
        db.upsert_time_entry(&TimeEntry {
            id: 1,
            project_id: 1,
            task_id: 10,
            project_code: "A".into(),
            project_name: "Alpha".into(),
            client_name: "Acme".into(),
            ..base.clone()
        })
        .unwrap();
        db.upsert_time_entry(&TimeEntry {
            id: 2,
            project_id: 2,
            task_id: 20,
            project_code: "G".into(),
            project_name: "Removed".into(),
            client_name: "Gone".into(),
            ..base.clone()
        })
        .unwrap();

        // Both visible initially
        assert_eq!(db.get_all_combos().unwrap().len(), 2);

        // Simulate assignment sync: deactivate all, then only re-activate project 1
        db.deactivate_all_assignments().unwrap();
        db.upsert_project(&Project {
            id: 1,
            client_id: 100,
            client_name: "Acme".into(),
            name: "Alpha".into(),
            code: "A".into(),
            is_active: true,
            is_billable: true,
        })
        .unwrap();
        db.upsert_task(&Task {
            id: 10,
            project_id: 1,
            name: "Dev".into(),
            is_billable: true,
            is_active: true,
        })
        .unwrap();

        // Only project A remains
        let combos = db.get_all_combos().unwrap();
        assert_eq!(combos.len(), 1);
        assert_eq!(combos[0].project_code, "A");
    }

    #[test]
    fn spy_state_roundtrip() {
        let db = Db::open_memory().unwrap();
        db.set_spy_state("spy.paused_until", "2026-04-15T20:00:00Z")
            .unwrap();
        assert_eq!(
            db.get_spy_state("spy.paused_until").unwrap(),
            Some("2026-04-15T20:00:00Z".into())
        );
        db.delete_spy_state("spy.paused_until").unwrap();
        assert_eq!(db.get_spy_state("spy.paused_until").unwrap(), None);
    }

    #[test]
    fn spy_pattern_prefers_highest_hits() {
        let db = Db::open_memory().unwrap();
        db.record_spy_pattern("kitty coding", "ENG-1").unwrap();
        db.record_spy_pattern("kitty coding", "ENG-1").unwrap();
        db.record_spy_pattern("kitty coding", "OPS-2").unwrap();

        assert_eq!(
            db.best_ticket_for_pattern("kitty coding").unwrap(),
            Some("ENG-1".into())
        );
    }

    #[test]
    fn spy_combo_pattern_prefers_highest_hits() {
        let db = Db::open_memory().unwrap();
        db.record_spy_combo_pattern("kitty work", 10, 20).unwrap();
        db.record_spy_combo_pattern("kitty work", 10, 20).unwrap();
        db.record_spy_combo_pattern("kitty work", 11, 22).unwrap();

        let prefs = db.get_spy_combo_preferences("kitty work").unwrap();
        assert_eq!(prefs.first().copied(), Some((10, 20, 2)));
    }

    #[test]
    fn reset_spy_data_clears_learning_and_runtime_tables() {
        let db = Db::open_memory().unwrap();
        db.log_spy_event("sample", "{}").unwrap();
        db.set_spy_state("spy.runtime", "{}").unwrap();
        db.record_spy_pattern("kitty coding", "ENG-1").unwrap();
        db.record_spy_combo_pattern("kitty coding", 10, 20).unwrap();
        db.upsert_linear_issue_cache(&LinearIssueInfo {
            ticket_key: "ENG-1".into(),
            title: Some("Test issue".into()),
            project_name: Some("Core Platform".into()),
            fetched_at: "2026-04-15T20:00:00Z".into(),
            payload_json: "{}".into(),
        })
        .unwrap();

        db.reset_spy_data().unwrap();

        assert!(db.get_recent_spy_events(10).unwrap().is_empty());
        assert_eq!(db.get_spy_state("spy.runtime").unwrap(), None);
        assert_eq!(db.best_ticket_for_pattern("kitty coding").unwrap(), None);
        assert!(
            db.get_spy_combo_preferences("kitty coding")
                .unwrap()
                .is_empty()
        );
        assert!(db.get_linear_issue_cache("ENG-1").unwrap().is_none());
    }

    #[test]
    fn transaction_deactivates_both_tables_atomically() {
        let db = Db::open_memory().unwrap();
        db.upsert_project(&Project {
            id: 1,
            client_id: 100,
            client_name: "Acme".into(),
            name: "Alpha".into(),
            code: "A".into(),
            is_active: true,
            is_billable: true,
        })
        .unwrap();
        db.upsert_task(&Task {
            id: 10,
            project_id: 1,
            name: "Dev".into(),
            is_billable: true,
            is_active: true,
        })
        .unwrap();

        // Both rows start active
        let active_project: i64 = db
            .conn
            .query_row("SELECT is_active FROM projects WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        let active_task: i64 = db
            .conn
            .query_row(
                "SELECT is_active FROM tasks WHERE project_id = 1 AND id = 10",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(active_project, 1);
        assert_eq!(active_task, 1);

        db.deactivate_all_assignments().unwrap();

        let inactive_project: i64 = db
            .conn
            .query_row("SELECT is_active FROM projects WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        let inactive_task: i64 = db
            .conn
            .query_row(
                "SELECT is_active FROM tasks WHERE project_id = 1 AND id = 10",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(inactive_project, 0);
        assert_eq!(inactive_task, 0);
    }

    #[test]
    fn transaction_rolls_back_on_error() {
        let db = Db::open_memory().unwrap();
        db.upsert_project(&Project {
            id: 1,
            client_id: 100,
            client_name: "Acme".into(),
            name: "Alpha".into(),
            code: "A".into(),
            is_active: true,
            is_billable: true,
        })
        .unwrap();

        // Run a transaction that succeeds the first statement then returns an error;
        // the project row must remain unchanged.
        let result = db.transaction(|conn| {
            conn.execute("UPDATE projects SET is_active = 0", [])?;
            // Force a deliberate error after the UPDATE
            Err(DbError::Sqlite(rusqlite::Error::InvalidQuery))
        });
        assert!(result.is_err());

        // Rollback means the project should still be active
        let is_active: i64 = db
            .conn
            .query_row("SELECT is_active FROM projects WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(is_active, 1, "transaction should have been rolled back");
    }
}
