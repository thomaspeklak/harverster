use super::*;

impl Db {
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
