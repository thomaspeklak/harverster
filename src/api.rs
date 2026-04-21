use crate::models::{Config, Project, Task, TimeEntry, User, harvest_time_format};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use reqwest::Method;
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

    /// Fetch all project assignments (paginated). Pure HTTP — no DB writes.
    pub fn fetch_project_assignments(&self) -> Result<Vec<(Project, Vec<Task>)>, ApiError> {
        let mut result = Vec::new();
        self.paginate::<ProjectAssignmentsPage, _>("/users/me/project_assignments", &[], |resp| {
            for pa in &resp.project_assignments {
                let project = Project {
                    id: pa.project.id,
                    client_id: pa.client.id,
                    client_name: pa.client.name.clone(),
                    name: pa.project.name.clone(),
                    code: pa.project.code.clone().unwrap_or_default(),
                    is_active: pa.is_active,
                    is_billable: pa.project.is_billable,
                };
                let tasks: Vec<Task> = pa
                    .task_assignments
                    .iter()
                    .map(|ta| Task {
                        id: ta.task.id,
                        project_id: pa.project.id,
                        name: ta.task.name.clone(),
                        is_billable: ta.billable,
                        is_active: ta.is_active,
                    })
                    .collect();
                result.push((project, tasks));
            }
        })?;
        Ok(result)
    }

    /// Fetch time entries for a date range (paginated). Pure HTTP — no DB writes.
    pub fn fetch_time_entries(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<TimeEntry>, ApiError> {
        let mut result = Vec::new();
        let from_s = from.to_string();
        let to_s = to.to_string();
        self.paginate::<TimeEntriesPage, _>(
            "/time_entries",
            &[("from", from_s.as_str()), ("to", to_s.as_str())],
            |resp| {
                result.extend(resp.time_entries.iter().map(json_to_time_entry));
            },
        )?;
        Ok(result)
    }

    pub fn create_time_entry(
        &self,
        project_id: i64,
        task_id: i64,
        spent_date: NaiveDate,
        started_time: Option<NaiveTime>,
        notes: &str,
    ) -> Result<TimeEntry, ApiError> {
        let mut body = serde_json::json!({
            "project_id": project_id,
            "task_id": task_id,
            "spent_date": spent_date.to_string(),
            "notes": notes,
        });
        if let Some(st) = started_time {
            // Why: Harvest expects "HH:MM"; format explicitly to avoid sending seconds.
            body["started_time"] = serde_json::json!(st.format("%H:%M").to_string());
        }
        let resp: JsonTimeEntry = self.post("/time_entries", &body)?.json()?;
        Ok(json_to_time_entry(&resp))
    }

    pub fn stop_time_entry(&self, id: i64) -> Result<(), ApiError> {
        let resp = self
            .request(Method::PATCH, &format!("/time_entries/{id}/stop"))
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
        let resp = self
            .request(Method::DELETE, &format!("/time_entries/{id}"))
            .send()?;
        check_response(resp)?;
        Ok(())
    }

    // --- Private helpers ---

    fn request(&self, method: Method, path: &str) -> reqwest::blocking::RequestBuilder {
        let url = format!("{}{path}", self.base_url);
        self.client
            .request(method, &url)
            .bearer_auth(&self.pat)
            .header("Harvest-Account-Id", &self.account_id)
            .header("User-Agent", "Harvester")
    }

    fn get(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<reqwest::blocking::Response, ApiError> {
        let resp = self.request(Method::GET, path).query(query).send()?;
        check_response(resp)
    }

    fn post(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<reqwest::blocking::Response, ApiError> {
        log::debug!("POST {}{path} body={body}", self.base_url);
        let resp = self.request(Method::POST, path).json(body).send()?;
        check_response(resp)
    }

    fn patch(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<reqwest::blocking::Response, ApiError> {
        log::debug!("PATCH {}{path} body={body}", self.base_url);
        let resp = self.request(Method::PATCH, path).json(body).send()?;
        check_response(resp)
    }

    /// Drive a paginated endpoint, calling `process` with each page's response.
    fn paginate<R, F>(
        &self,
        path: &str,
        base_params: &[(&str, &str)],
        mut process: F,
    ) -> Result<(), ApiError>
    where
        R: for<'de> Deserialize<'de> + Paginated,
        F: FnMut(&R),
    {
        let mut page = 1u32;
        loop {
            let page_str = page.to_string();
            let mut params: Vec<(&str, &str)> = Vec::with_capacity(base_params.len() + 1);
            params.extend_from_slice(base_params);
            params.push(("page", &page_str));
            let resp: R = self.get(path, &params)?.json()?;
            let total = resp.total_pages();
            process(&resp);
            if page >= total {
                break;
            }
            page += 1;
        }
        Ok(())
    }
}

// --- Pagination trait ---

trait Paginated {
    fn total_pages(&self) -> u32;
}

// --- JSON deserialization types ---

#[derive(Deserialize)]
struct ProjectAssignmentsPage {
    project_assignments: Vec<JsonProjectAssignment>,
    total_pages: u32,
}

impl Paginated for ProjectAssignmentsPage {
    fn total_pages(&self) -> u32 {
        self.total_pages
    }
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

impl Paginated for TimeEntriesPage {
    fn total_pages(&self) -> u32 {
        self.total_pages
    }
}

#[derive(Deserialize)]
struct JsonTimeEntry {
    id: i64,
    // Why: chrono's NaiveDate serde matches Harvest's "YYYY-MM-DD" exactly.
    spent_date: NaiveDate,
    #[serde(default)]
    hours: f64,
    notes: Option<String>,
    #[serde(default)]
    is_running: bool,
    timer_started_at: Option<DateTime<Utc>>,
    // Why: Harvest sends "HH:MM" (no seconds); use the harvest_time_format adapter.
    #[serde(default, with = "harvest_time_format::option")]
    started_time: Option<NaiveTime>,
    #[serde(default, with = "harvest_time_format::option")]
    ended_time: Option<NaiveTime>,
    project: JsonProject,
    client: JsonClient,
    task: JsonTask,
}

fn json_to_time_entry(te: &JsonTimeEntry) -> TimeEntry {
    TimeEntry {
        id: te.id,
        project_id: te.project.id,
        task_id: te.task.id,
        spent_date: te.spent_date,
        started_time: te.started_time,
        ended_time: te.ended_time,
        hours: te.hours,
        notes: te.notes.clone().unwrap_or_default(),
        is_running: te.is_running,
        timer_started_at: te.timer_started_at,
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
