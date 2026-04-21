use super::*;
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};

/// Why: chrono types render to ISO-8601 via `Display`, so the DB stays human-readable
/// TEXT. We parse defensively when reading; corrupted rows surface as a SqlResult error
/// instead of silently masquerading as valid data.
fn parse_naive_date(s: String) -> SqlResult<NaiveDate> {
    s.parse::<NaiveDate>().map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(err))
    })
}

fn parse_naive_time_opt(s: Option<String>) -> SqlResult<Option<NaiveTime>> {
    match s {
        None => Ok(None),
        Some(raw) if raw.is_empty() => Ok(None),
        Some(raw) => crate::models::harvest_time_format::parse_harvest_time(&raw)
            .map(Some)
            .map_err(|err| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(err),
                )
            }),
    }
}

fn parse_utc_dt_opt(s: Option<String>) -> SqlResult<Option<DateTime<Utc>>> {
    match s {
        None => Ok(None),
        Some(raw) if raw.is_empty() => Ok(None),
        Some(raw) => DateTime::parse_from_rfc3339(&raw)
            .map(|dt| Some(dt.with_timezone(&Utc)))
            .map_err(|err| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(err),
                )
            }),
    }
}

const TIME_ENTRY_COLUMNS: &str = "id, project_id, task_id, spent_date, started_time, ended_time, \
                                   hours, notes, is_running, timer_started_at, \
                                   project_code, project_name, client_name, task_name";

pub(super) fn row_to_time_entry(row: &rusqlite::Row) -> SqlResult<TimeEntry> {
    Ok(TimeEntry {
        id: row.get(0)?,
        project_id: row.get(1)?,
        task_id: row.get(2)?,
        spent_date: parse_naive_date(row.get::<_, String>(3)?)?,
        started_time: parse_naive_time_opt(row.get::<_, Option<String>>(4)?)?,
        ended_time: parse_naive_time_opt(row.get::<_, Option<String>>(5)?)?,
        hours: row.get(6)?,
        notes: row.get(7)?,
        is_running: row.get(8)?,
        timer_started_at: parse_utc_dt_opt(row.get::<_, Option<String>>(9)?)?,
        project_code: row.get(10)?,
        project_name: row.get(11)?,
        client_name: row.get(12)?,
        task_name: row.get(13)?,
    })
}

impl Db {
    pub fn upsert_time_entry(&self, e: &TimeEntry) -> Result<(), DbError> {
        // Why: chrono's Display gives ISO-8601; format times explicitly as HH:MM
        // because that's the canonical Harvest representation we want round-tripped.
        let spent_date = e.spent_date.to_string();
        let started = e.started_time.map(|t| t.format("%H:%M").to_string());
        let ended = e.ended_time.map(|t| t.format("%H:%M").to_string());
        let timer_started = e.timer_started_at.map(|dt| dt.to_rfc3339());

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
                spent_date,
                started,
                ended,
                e.hours,
                e.notes,
                e.is_running,
                timer_started,
                e.project_code,
                e.project_name,
                e.client_name,
                e.task_name,
            ],
        )?;
        Ok(())
    }

    pub fn get_today_entries(&self, date: NaiveDate) -> Result<Vec<TimeEntry>, DbError> {
        let sql = format!(
            "SELECT {TIME_ENTRY_COLUMNS} \
             FROM time_entries WHERE spent_date = ?1 \
             ORDER BY started_time IS NULL, \
                    printf('%05s', started_time) ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![date.to_string()], row_to_time_entry)?;
        Ok(rows.collect::<SqlResult<Vec<_>>>()?)
    }

    pub fn get_running_entry(&self) -> Result<Option<TimeEntry>, DbError> {
        let sql = format!(
            "SELECT {TIME_ENTRY_COLUMNS} \
             FROM time_entries WHERE is_running = 1 LIMIT 1"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = stmt.query_map([], row_to_time_entry)?;
        match rows.next() {
            Some(Ok(entry)) => Ok(Some(entry)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    pub fn get_recent_entries(&self, limit: usize) -> Result<Vec<TimeEntry>, DbError> {
        let sql = format!(
            "SELECT {TIME_ENTRY_COLUMNS} \
             FROM time_entries \
             ORDER BY spent_date DESC, \
                      COALESCE(started_time, '') DESC, \
                      id DESC \
             LIMIT ?1"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![limit as i64], row_to_time_entry)?;
        Ok(rows.collect::<SqlResult<Vec<_>>>()?)
    }

    pub fn get_entries_in_range(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<TimeEntry>, DbError> {
        let sql = format!(
            "SELECT {TIME_ENTRY_COLUMNS} \
             FROM time_entries \
             WHERE spent_date BETWEEN ?1 AND ?2 AND is_running = 0 \
             ORDER BY spent_date DESC, \
                      COALESCE(started_time, '') DESC, \
                      id DESC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(
            params![from.to_string(), to.to_string()],
            row_to_time_entry,
        )?;
        Ok(rows.collect::<SqlResult<Vec<_>>>()?)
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
}
