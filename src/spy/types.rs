use serde::{Deserialize, Serialize};

pub const STATE_PAUSED_UNTIL: &str = "spy.paused_until";
pub const STATE_RUNTIME: &str = "spy.runtime";
pub const STATE_LAST_MISMATCH: &str = "spy.last_mismatch";
pub const STATE_LAST_MATCHES: &str = "spy.last_matches";
pub const STATE_LAST_NOTIFY_AT: &str = "spy.last_notify_at";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FocusContext {
    pub source: String,
    pub app_class: String,
    pub app_title: String,
    pub initial_class: Option<String>,
    pub initial_title: Option<String>,
    pub workspace: Option<String>,
    pub pid: Option<i64>,
}

impl FocusContext {
    pub fn display_app(&self) -> &str {
        if self.app_class.trim().is_empty() {
            "unknown"
        } else {
            &self.app_class
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TmuxContext {
    pub session: String,
    pub window: String,
    pub pane_title: String,
    pub pane_command: String,
    pub pane_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ActivitySample {
    pub observed_at: String,
    pub focus: FocusContext,
    pub tmux: Option<TmuxContext>,
    pub context_key: String,
}

impl ActivitySample {
    pub fn combined_text(&self) -> String {
        let mut parts = vec![
            self.focus.app_class.as_str(),
            self.focus.app_title.as_str(),
            self.focus.initial_class.as_deref().unwrap_or_default(),
            self.focus.initial_title.as_deref().unwrap_or_default(),
        ];
        if let Some(tmux) = &self.tmux {
            parts.push(tmux.session.as_str());
            parts.push(tmux.window.as_str());
            parts.push(tmux.pane_title.as_str());
            parts.push(tmux.pane_command.as_str());
            parts.push(tmux.pane_path.as_str());
        }
        parts.join(" ")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TicketInference {
    pub ticket_key: Option<String>,
    pub source: String,
    pub confidence: f32,
    pub evidence: Vec<String>,
    pub sticky_until: Option<String>,
    pub linear_project: Option<String>,
    pub linear_title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MatchCandidate {
    pub project_id: i64,
    pub task_id: i64,
    pub project_code: String,
    pub project_name: String,
    pub client_name: String,
    pub task_name: String,
    pub score: i64,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MismatchReport {
    pub detected_at: String,
    pub reason: String,
    pub stable_for_seconds: i64,
    pub ticket_key: Option<String>,
    pub running_entry_id: Option<i64>,
    pub running_label: Option<String>,
    pub note_contains_ticket: bool,
    pub suggestions: Vec<MatchCandidate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuntimeSnapshot {
    pub observed_at: String,
    pub paused_until: Option<String>,
    pub stable_since: Option<String>,
    pub stable_for_seconds: i64,
    pub sample: ActivitySample,
    pub inference: TicketInference,
    pub mismatch: Option<MismatchReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LinearIssueInfo {
    pub ticket_key: String,
    pub title: Option<String>,
    pub project_name: Option<String>,
    pub fetched_at: String,
    pub payload_json: String,
}
