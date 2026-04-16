use super::*;

pub(super) fn row_to_time_entry(row: &rusqlite::Row) -> SqlResult<TimeEntry> {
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

impl Db {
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
