use super::*;

impl Db {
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

    pub fn get_all_combos(&self) -> Result<Vec<RankedCombo>, DbError> {
        // History-based combos first (ranked by recency/frequency),
        // then never-used active assignments at the bottom.
        let mut stmt = self.conn.prepare(
            "SELECT project_id, task_id, project_code, project_name, client_name,
                    task_name, is_billable, use_count, last_used, recency_score
             FROM recent_combos
             UNION ALL
             SELECT p.id, t.id, p.code, p.name, p.client_name,
                    t.name, p.is_billable, 0, '', 0.0
             FROM projects p
             JOIN tasks t ON t.project_id = p.id
             WHERE p.is_active = 1 AND t.is_active = 1
               AND NOT EXISTS (
                   SELECT 1 FROM time_entries te
                   WHERE te.project_id = p.id AND te.task_id = t.id
               )",
        )?;
        let rows = stmt.query_map([], |row| {
            // Why: the UNION ALL second arm emits '' for never-used combos. Treat
            // both NULL and '' as None and parse non-empty strings strictly.
            let raw: Option<String> = row.get(8)?;
            let last_used = match raw.as_deref() {
                None | Some("") => None,
                Some(s) => Some(s.parse::<chrono::NaiveDate>().map_err(|err| {
                    rusqlite::Error::FromSqlConversionFailure(
                        8,
                        rusqlite::types::Type::Text,
                        Box::new(err),
                    )
                })?),
            };
            Ok(RankedCombo {
                project_id: row.get(0)?,
                task_id: row.get(1)?,
                project_code: row.get(2)?,
                project_name: row.get(3)?,
                client_name: row.get(4)?,
                task_name: row.get(5)?,
                is_billable: row.get(6)?,
                use_count: row.get(7)?,
                last_used,
                recency_score: row.get(9)?,
            })
        })?;
        Ok(rows.collect::<SqlResult<Vec<_>>>()?)
    }

    pub fn deactivate_all_assignments(&self) -> Result<(), DbError> {
        self.transaction(|conn| {
            conn.execute("UPDATE projects SET is_active = 0", [])?;
            conn.execute("UPDATE tasks SET is_active = 0", [])?;
            Ok(())
        })
    }
}
