use crate::db::Db;
use crate::models::{Config, TimeEntry, User};
use reqwest::blocking::Client;
use serde::Deserialize;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ApiError {
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("API {status} for {url}: {body}")]
    Status {
        status: u16,
        url: String,
        body: String,
    },
}

pub struct HarvestClient {
    client: Client,
    pat: String,
    account_id: String,
    base_url: String,
}

impl HarvestClient {
    pub fn new(config: &Config) -> Self {
        Self {
            client: Client::new(),
            pat: config.pat.clone(),
            account_id: config.account_id.clone(),
            base_url: config.base_url.clone(),
        }
    }

    pub fn get_me(&self) -> Result<User, ApiError> {
        let body: User = self.get("/users/me", &[])?.json()?;
        Ok(body)
    }

    pub fn sync_project_assignments(&self, db: &Db) -> Result<(), ApiError> {
        let _ = db.deactivate_all_assignments();
        let mut page = 1u32;
        loop {
            let resp: ProjectAssignmentsPage = self
                .get(
                    "/users/me/project_assignments",
                    &[("page", &page.to_string())],
                )?
                .json()?;

            for pa in &resp.project_assignments {
                let _ = db.upsert_project(&crate::models::Project {
                    id: pa.project.id,
                    client_id: pa.client.id,
                    client_name: pa.client.name.clone(),
                    name: pa.project.name.clone(),
                    code: pa.project.code.clone().unwrap_or_default(),
                    is_active: pa.is_active,
                    is_billable: pa.project.is_billable,
                });
                for ta in &pa.task_assignments {
                    let _ = db.upsert_task(&crate::models::Task {
                        id: ta.task.id,
                        project_id: pa.project.id,
                        name: ta.task.name.clone(),
                        is_billable: ta.billable,
                        is_active: ta.is_active,
                    });
                }
            }

            if page >= resp.total_pages {
                break;
            }
            page += 1;
        }
        Ok(())
    }

    pub fn sync_time_entries(&self, db: &Db, from: &str, to: &str) -> Result<(), ApiError> {
        let mut page = 1u32;
        loop {
            let resp: TimeEntriesPage = self
                .get(
                    "/time_entries",
                    &[("from", from), ("to", to), ("page", &page.to_string())],
                )?
                .json()?;

            for te in &resp.time_entries {
                let _ = db.upsert_time_entry(&json_to_time_entry(te));
            }

            if page >= resp.total_pages {
                break;
            }
            page += 1;
        }
        Ok(())
    }

    pub fn create_time_entry(
        &self,
        project_id: i64,
        task_id: i64,
        spent_date: &str,
        started_time: Option<&str>,
        notes: &str,
    ) -> Result<TimeEntry, ApiError> {
        let mut body = serde_json::json!({
            "project_id": project_id,
            "task_id": task_id,
            "spent_date": spent_date,
            "notes": notes,
        });
        if let Some(st) = started_time {
            body["started_time"] = serde_json::json!(st);
        }
        let resp: JsonTimeEntry = self.post("/time_entries", &body)?.json()?;
        Ok(json_to_time_entry(&resp))
    }

    pub fn stop_time_entry(&self, id: i64) -> Result<(), ApiError> {
        let url = format!("{}/time_entries/{id}/stop", self.base_url);
        let resp = self
            .client
            .patch(&url)
            .bearer_auth(&self.pat)
            .header("Harvest-Account-Id", &self.account_id)
            .header("User-Agent", "Harvester")
            .header("Content-Type", "application/json")
            .send()?;
        check_response(resp)?;
        Ok(())
    }

    pub fn update_time_entry_notes(&self, id: i64, notes: &str) -> Result<TimeEntry, ApiError> {
        let body = serde_json::json!({ "notes": notes });
        let path = format!("/time_entries/{id}");
        let resp: JsonTimeEntry = self.patch(&path, &body)?.json()?;
        Ok(json_to_time_entry(&resp))
    }

    pub fn delete_time_entry(&self, id: i64) -> Result<(), ApiError> {
        let url = format!("{}/time_entries/{id}", self.base_url);
        let resp = self
            .client
            .delete(&url)
            .bearer_auth(&self.pat)
            .header("Harvest-Account-Id", &self.account_id)
            .header("User-Agent", "Harvester")
            .send()?;
        check_response(resp)?;
        Ok(())
    }

    fn get(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<reqwest::blocking::Response, ApiError> {
        let url = format!("{}{path}", self.base_url);
        let resp = self
            .client
            .get(&url)
            .query(query)
            .bearer_auth(&self.pat)
            .header("Harvest-Account-Id", &self.account_id)
            .header("User-Agent", "Harvester")
            .send()?;
        check_response(resp)
    }

    fn post(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<reqwest::blocking::Response, ApiError> {
        let url = format!("{}{path}", self.base_url);
        log::debug!("POST {url} body={body}");
        let resp = self
            .client
            .post(&url)
            .bearer_auth(&self.pat)
            .header("Harvest-Account-Id", &self.account_id)
            .header("User-Agent", "Harvester")
            .json(body)
            .send()?;
        check_response(resp)
    }

    fn patch(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<reqwest::blocking::Response, ApiError> {
        let url = format!("{}{path}", self.base_url);
        log::debug!("PATCH {url} body={body}");
        let resp = self
            .client
            .patch(&url)
            .bearer_auth(&self.pat)
            .header("Harvest-Account-Id", &self.account_id)
            .header("User-Agent", "Harvester")
            .json(body)
            .send()?;
        check_response(resp)
    }
}

// --- JSON deserialization types ---

#[derive(Deserialize)]
struct ProjectAssignmentsPage {
    project_assignments: Vec<JsonProjectAssignment>,
    total_pages: u32,
}

#[derive(Deserialize)]
struct JsonProjectAssignment {
    is_active: bool,
    project: JsonProject,
    client: JsonClient,
    #[serde(default)]
    task_assignments: Vec<JsonTaskAssignment>,
}

#[derive(Deserialize)]
struct JsonProject {
    id: i64,
    name: String,
    code: Option<String>,
    #[serde(default)]
    is_billable: bool,
}

#[derive(Deserialize)]
struct JsonClient {
    id: i64,
    name: String,
}

#[derive(Deserialize)]
struct JsonTaskAssignment {
    #[serde(default)]
    billable: bool,
    #[serde(default = "default_true")]
    is_active: bool,
    task: JsonTask,
}

#[derive(Deserialize)]
struct JsonTask {
    id: i64,
    name: String,
}

#[derive(Deserialize)]
struct TimeEntriesPage {
    time_entries: Vec<JsonTimeEntry>,
    total_pages: u32,
}

#[derive(Deserialize)]
struct JsonTimeEntry {
    id: i64,
    spent_date: String,
    #[serde(default)]
    hours: f64,
    notes: Option<String>,
    #[serde(default)]
    is_running: bool,
    timer_started_at: Option<String>,
    started_time: Option<String>,
    ended_time: Option<String>,
    project: JsonProject,
    client: JsonClient,
    task: JsonTask,
}

fn json_to_time_entry(te: &JsonTimeEntry) -> TimeEntry {
    TimeEntry {
        id: te.id,
        project_id: te.project.id,
        task_id: te.task.id,
        spent_date: te.spent_date.clone(),
        started_time: te.started_time.clone(),
        ended_time: te.ended_time.clone(),
        hours: te.hours,
        notes: te.notes.clone().unwrap_or_default(),
        is_running: te.is_running,
        timer_started_at: te.timer_started_at.clone(),
        project_code: te.project.code.clone().unwrap_or_default(),
        project_name: te.project.name.clone(),
        client_name: te.client.name.clone(),
        task_name: te.task.name.clone(),
    }
}

fn check_response(
    resp: reqwest::blocking::Response,
) -> Result<reqwest::blocking::Response, ApiError> {
    let status = resp.status();
    if status.is_client_error() || status.is_server_error() {
        let url = resp.url().to_string();
        let body = resp.text().unwrap_or_default();
        log::error!("API {status} for {url}: {body}");
        return Err(ApiError::Status {
            status: status.as_u16(),
            url,
            body,
        });
    }
    Ok(resp)
}

fn default_true() -> bool {
    true
}
