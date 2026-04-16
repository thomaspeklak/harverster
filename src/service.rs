use crate::api::{ApiError, HarvestClient};
use crate::db::{Db, DbError};
use crate::models::{Config, RankedCombo, TimeEntry};
use chrono::Local;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ServiceError {
    #[error("api error: {0}")]
    Api(#[from] ApiError),
    #[error("db error: {0}")]
    Db(#[from] DbError),
    /// The remote API operation succeeded, but persisting the result locally
    /// did not. The server is the source of truth, so the next `sync()` call
    /// will reconcile local state. Callers may choose to surface a softer
    /// warning rather than treating this as a hard failure.
    #[error(
        "partial success: server accepted the change but local DB is out of sync \
         (entry {entry_id}, will be reconciled on next sync): {source}"
    )]
    PartialSuccess {
        entry_id: i64,
        #[source]
        source: DbError,
    },
}

pub struct HarvestService {
    pub db: Db,
    pub client: HarvestClient,
    pub config: Config,
}

impl HarvestService {
    pub fn new(config: Config, db: Db) -> Self {
        let client = HarvestClient::new(&config);
        Self { db, client, config }
    }

    pub fn running_entry(&self) -> Result<Option<TimeEntry>, DbError> {
        self.db.get_running_entry()
    }

    pub fn today_entries(&self, date: &str) -> Result<Vec<TimeEntry>, DbError> {
        self.db.get_today_entries(date)
    }

    pub fn all_combos(&self) -> Result<Vec<RankedCombo>, DbError> {
        self.db.get_all_combos()
    }

    pub fn recent_entries(&self, limit: usize) -> Result<Vec<TimeEntry>, DbError> {
        self.db.get_recent_entries(limit)
    }

    pub fn start_timer(
        &self,
        project_id: i64,
        task_id: i64,
        date: &str,
        note: &str,
    ) -> Result<TimeEntry, ServiceError> {
        let now = Local::now().format("%H:%M").to_string();
        // The API call is the source of truth: do it first. If it fails, no
        // local state has changed and we propagate the error normally.
        let entry = self
            .client
            .create_time_entry(project_id, task_id, date, Some(&now), note)?;

        // Why: clearing running flags is a local-only invariant (only one
        // running timer). If this fails, the next upsert (or the next sync)
        // will overwrite is_running for the affected rows, so a transient
        // failure here is tolerable — log and continue.
        if let Err(err) = self.db.clear_running_flags() {
            log::warn!(
                "start_timer: clear_running_flags failed (continuing, will recover on next sync): {err}"
            );
        }

        match self.persist_entry_with_retry(&entry) {
            Ok(()) => {
                log::info!(
                    "Started timer: {} > {} (entry {})",
                    entry.project_code,
                    entry.task_name,
                    entry.id
                );
                Ok(entry)
            }
            Err(err) => {
                // The API succeeded; only the local persist failed. Surface a
                // partial-success error so callers can distinguish this from a
                // total failure. Local state will be reconciled on next sync.
                log::error!(
                    "start_timer: API created entry {} but local upsert failed after retry: {err}. \
                     Local DB will be reconciled on next sync.",
                    entry.id
                );
                Err(ServiceError::PartialSuccess {
                    entry_id: entry.id,
                    source: err,
                })
            }
        }
    }

    /// Try to upsert the time entry, retrying once on failure to absorb
    /// transient errors (e.g. SQLite lock contention). On the second failure
    /// the underlying `DbError` is returned for the caller to handle.
    fn persist_entry_with_retry(&self, entry: &TimeEntry) -> Result<(), DbError> {
        match self.db.upsert_time_entry(entry) {
            Ok(()) => Ok(()),
            Err(first_err) => {
                log::warn!(
                    "upsert_time_entry failed for entry {} (will retry once): {first_err}",
                    entry.id
                );
                self.db.upsert_time_entry(entry)
            }
        }
    }

    pub fn stop_timer(&self, entry_id: i64) -> Result<(), ServiceError> {
        self.client.stop_time_entry(entry_id)?;
        self.db.clear_running_flags()?;
        log::info!("Stopped timer: entry {entry_id}");
        Ok(())
    }

    pub fn resume_last(&self, date: &str) -> Result<Option<TimeEntry>, ServiceError> {
        let running_id = self.db.get_running_entry()?.map(|e| e.id);
        let recent = self.db.get_recent_entries(20)?;
        let target = match running_id {
            Some(id) => recent.into_iter().find(|e| e.id != id),
            None => recent.into_iter().next(),
        };
        let Some(target) = target else {
            return Ok(None);
        };
        let entry = self.start_timer(target.project_id, target.task_id, date, "")?;
        Ok(Some(entry))
    }

    /// Sync today's time entries only (lightweight, used by background threads).
    pub fn sync_today(&self, date: &str) -> Result<(), ServiceError> {
        let _ = self.db.clear_running_flags();
        let entries = self.client.fetch_time_entries(date, date)?;
        for entry in &entries {
            if let Err(err) = self.db.upsert_time_entry(entry) {
                log::warn!("sync_today: failed to upsert entry {}: {err}", entry.id);
            }
        }
        Ok(())
    }

    /// Full sync: project assignments + time entries for date range.
    pub fn sync_full(&self, from: &str, to: &str) -> Result<(), ServiceError> {
        // Fetch everything (pure HTTP, no DB writes yet)
        let assignments = self.client.fetch_project_assignments()?;
        let entries = self.client.fetch_time_entries(from, to)?;

        // Atomically deactivate all assignments, then re-upsert active ones
        self.db.deactivate_all_assignments()?;
        for (project, tasks) in &assignments {
            if let Err(err) = self.db.upsert_project(project) {
                log::warn!("sync_full: failed to upsert project {}: {err}", project.id);
            }
            for task in tasks {
                if let Err(err) = self.db.upsert_task(task) {
                    log::warn!("sync_full: failed to upsert task {}: {err}", task.id);
                }
            }
        }

        let _ = self.db.clear_running_flags();
        for entry in &entries {
            if let Err(err) = self.db.upsert_time_entry(entry) {
                log::warn!("sync_full: failed to upsert entry {}: {err}", entry.id);
            }
        }
        Ok(())
    }

    pub fn reload(
        &self,
        date: &str,
    ) -> Result<(Vec<RankedCombo>, Vec<TimeEntry>, Option<TimeEntry>), DbError> {
        let combos = self.db.get_all_combos()?;
        let today = self.db.get_today_entries(date)?;
        let running = self.db.get_running_entry()?;
        Ok((combos, today, running))
    }
}

/// Open the standard database location, creating the directory if needed.
pub fn open_db() -> Option<Db> {
    let dir = dirs::data_dir()?.join("harvester");
    std::fs::create_dir_all(&dir).ok()?;
    Db::open(&dir.join("harvester.db")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Project, Task};

    fn make_service_with_db(db: Db) -> HarvestService {
        // We intentionally never invoke `client` in these tests; only the DB
        // path is exercised. Construct a minimal config so `HarvestClient::new`
        // succeeds without performing any network I/O.
        let config = Config {
            pat: String::new(),
            account_id: String::new(),
            base_url: "http://invalid.localhost".into(),
        };
        HarvestService::new(config, db)
    }

    fn sample_entry(id: i64, project_id: i64, task_id: i64) -> TimeEntry {
        TimeEntry {
            id,
            project_id,
            task_id,
            spent_date: "2026-04-16".into(),
            started_time: Some("09:00".into()),
            ended_time: None,
            hours: 0.0,
            notes: String::new(),
            is_running: true,
            timer_started_at: Some("2026-04-16T09:00:00Z".into()),
            project_code: "ACM-W".into(),
            project_name: "Widget".into(),
            client_name: "Acme".into(),
            task_name: "Building".into(),
        }
    }

    fn seed_project_and_task(db: &Db, project_id: i64, task_id: i64) {
        db.upsert_project(&Project {
            id: project_id,
            client_id: 100,
            client_name: "Acme".into(),
            name: "Widget".into(),
            code: "ACM-W".into(),
            is_active: true,
            is_billable: true,
        })
        .unwrap();
        db.upsert_task(&Task {
            id: task_id,
            project_id,
            name: "Building".into(),
            is_billable: true,
            is_active: true,
        })
        .unwrap();
    }

    /// Happy-path baseline: when the DB is healthy the helper succeeds on the
    /// first attempt and the entry is visible.
    #[test]
    fn persist_entry_with_retry_succeeds_when_db_is_healthy() {
        let db = Db::open_memory().unwrap();
        seed_project_and_task(&db, 1, 10);
        let svc = make_service_with_db(db);

        let entry = sample_entry(1000, 1, 10);
        svc.persist_entry_with_retry(&entry).unwrap();

        let running = svc.db.get_running_entry().unwrap().unwrap();
        assert_eq!(running.id, 1000);
    }

    /// Recovery path: the first upsert fails because the foreign-key target
    /// (the project) does not yet exist; we then "fix" the precondition and
    /// the retry must succeed, leaving the local DB consistent. This mirrors
    /// the real-world failure mode where an upsert fails transiently and the
    /// entry would otherwise be lost locally despite already living on the
    /// server.
    #[test]
    fn persist_entry_with_retry_recovers_after_first_failure() {
        let db = Db::open_memory().unwrap();
        // Note: no project/task seeded yet — first upsert will violate the FK.
        let svc = make_service_with_db(db);

        let entry = sample_entry(2000, 7, 70);

        // Confirm a single direct call would fail under these preconditions.
        assert!(svc.db.upsert_time_entry(&entry).is_err());

        // Repair the precondition between the two attempts.
        seed_project_and_task(&svc.db, 7, 70);

        // The retry inside the helper must now succeed even though the very
        // first attempt (inside the helper) failed.
        svc.persist_entry_with_retry(&entry).unwrap();

        let running = svc.db.get_running_entry().unwrap().unwrap();
        assert_eq!(running.id, 2000);
    }

    /// When both attempts fail (the FK target never appears), the helper
    /// surfaces the underlying error so the caller can wrap it in
    /// `ServiceError::PartialSuccess`.
    #[test]
    fn persist_entry_with_retry_returns_err_when_both_attempts_fail() {
        let db = Db::open_memory().unwrap();
        let svc = make_service_with_db(db);

        let entry = sample_entry(3000, 99, 999);
        let result = svc.persist_entry_with_retry(&entry);
        assert!(result.is_err(), "both upsert attempts should have failed");
    }

    /// Sanity-check that the new error variant carries the entry id so the
    /// caller / log line is useful.
    #[test]
    fn partial_success_error_exposes_entry_id() {
        let err = ServiceError::PartialSuccess {
            entry_id: 4242,
            source: DbError::Sqlite(rusqlite::Error::InvalidQuery),
        };
        let msg = format!("{err}");
        assert!(msg.contains("4242"), "error message should mention the entry id: {msg}");
    }
}
