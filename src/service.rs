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
        let entry = self
            .client
            .create_time_entry(project_id, task_id, date, Some(&now), note)?;
        let _ = self.db.clear_running_flags();
        self.db.upsert_time_entry(&entry)?;
        log::info!(
            "Started timer: {} > {} (entry {})",
            entry.project_code,
            entry.task_name,
            entry.id
        );
        Ok(entry)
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
