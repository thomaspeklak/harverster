use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct Client {
    pub id: i64,
    pub name: String,
    pub currency: String,
}

#[derive(Debug, Clone)]
pub struct Project {
    pub id: i64,
    pub client_id: i64,
    pub client_name: String,
    pub name: String,
    pub code: String,
    pub is_active: bool,
    pub is_billable: bool,
}

#[derive(Debug, Clone)]
pub struct Task {
    pub id: i64,
    pub project_id: i64,
    pub name: String,
    pub is_billable: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone)]
pub struct TimeEntry {
    pub id: i64,
    pub project_id: i64,
    pub task_id: i64,
    pub spent_date: String,
    pub started_time: Option<String>,
    pub ended_time: Option<String>,
    pub hours: f64,
    pub notes: String,
    pub is_running: bool,
    pub timer_started_at: Option<String>,
    // denormalized for display
    pub project_code: String,
    pub project_name: String,
    pub client_name: String,
    pub task_name: String,
}

/// A project+task combination ranked by usage frequency and recency.
#[derive(Debug, Clone)]
pub struct RankedCombo {
    pub project_id: i64,
    pub task_id: i64,
    pub project_code: String,
    pub project_name: String,
    pub client_name: String,
    pub task_name: String,
    pub is_billable: bool,
    pub use_count: i64,
    pub last_used: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct User {
    pub id: i64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub timezone: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub pat: String,
    pub account_id: String,
    pub base_url: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pat: String::new(),
            account_id: String::new(),
            base_url: "https://api.harvestapp.com/v2".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpyEvent {
    pub id: i64,
    pub ts: String,
    pub kind: String,
    pub payload_json: String,
}
