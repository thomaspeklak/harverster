use super::*;
use crate::spy::types::SpyStateKey;
use chrono::{DateTime, NaiveDateTime, Utc};

fn parse_sqlite_or_rfc3339_utc(raw: &str) -> Result<DateTime<Utc>, chrono::ParseError> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return Ok(dt.with_timezone(&Utc));
    }
    NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S").map(|ndt| ndt.and_utc())
}

impl Db {
    pub fn prune_spy_events(&self, keep_hours: u64) -> Result<(), DbError> {
        self.conn.execute(
            "DELETE FROM spy_events
             WHERE ts < datetime('now', ?1)",
            params![format!("-{} hours", keep_hours.max(1))],
        )?;
        Ok(())
    }

    pub fn prune_spy_patterns(&self, keep_days: u64) -> Result<(), DbError> {
        self.conn.execute(
            "DELETE FROM spy_patterns WHERE last_seen < datetime('now', ?1)",
            params![format!("-{} days", keep_days.max(1))],
        )?;
        Ok(())
    }

    pub fn prune_spy_combo_patterns(&self, keep_days: u64) -> Result<(), DbError> {
        self.conn.execute(
            "DELETE FROM spy_combo_patterns WHERE last_seen < datetime('now', ?1)",
            params![format!("-{} days", keep_days.max(1))],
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
            let raw_ts: String = row.get(1)?;
            // Why: SQLite's `datetime('now')` writes "YYYY-MM-DD HH:MM:SS" (no tz);
            // parse that as naive UTC. Also tolerate RFC3339 in case future writes
            // use a different format.
            let ts = parse_sqlite_or_rfc3339_utc(&raw_ts).map_err(|err| {
                rusqlite::Error::FromSqlConversionFailure(
                    1,
                    rusqlite::types::Type::Text,
                    Box::new(err),
                )
            })?;
            Ok(SpyEvent {
                id: row.get(0)?,
                ts,
                kind: row.get(2)?,
                payload_json: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<SqlResult<Vec<_>>>()?)
    }

    pub fn set_spy_state(&self, key: SpyStateKey, value: &str) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO spy_state (key, value, updated_at)
             VALUES (?1, ?2, datetime('now'))
             ON CONFLICT(key) DO UPDATE
             SET value = excluded.value,
                 updated_at = datetime('now')",
            params![key.as_str(), value],
        )?;
        Ok(())
    }

    pub fn get_spy_state(&self, key: SpyStateKey) -> Result<Option<String>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM spy_state WHERE key = ?1 LIMIT 1")?;
        let mut rows = stmt.query_map(params![key.as_str()], |row| row.get::<_, String>(0))?;
        match rows.next() {
            Some(Ok(value)) => Ok(Some(value)),
            Some(Err(err)) => Err(err.into()),
            None => Ok(None),
        }
    }

    pub fn delete_spy_state(&self, key: SpyStateKey) -> Result<(), DbError> {
        self.conn.execute(
            "DELETE FROM spy_state WHERE key = ?1",
            params![key.as_str()],
        )?;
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
}
