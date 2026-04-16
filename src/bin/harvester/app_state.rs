use harvester::fuzzy::RankedResult;
use harvester::models::{RankedCombo, TimeEntry};
use std::sync::mpsc;
use std::time::Instant;

/// Result of an in-flight HTTP action dispatched to a background worker.
/// The string carries a user-visible error message (empty on success path
/// is unused — we use `Result` instead so success has no payload required).
pub enum ActionResult {
    StartTimer(Result<(), String>),
    StopTimer(Result<(), String>),
}

/// Tracks an in-flight HTTP action (start/stop timer). Only one action
/// is permitted at a time; the UI disables the relevant input while pending.
#[derive(Default)]
pub struct ActionState {
    pub rx: Option<mpsc::Receiver<ActionResult>>,
    /// Description shown next to the busy indicator (e.g. "Starting...", "Stopping...").
    pub label: Option<&'static str>,
    /// If true, the window will be closed once the in-flight action succeeds.
    /// (Used by Shift+Enter which historically closed immediately after a
    /// blocking start_timer call.)
    pub close_on_success: bool,
    /// Last user-visible error from a failed action; rendered in the UI until cleared.
    pub error: Option<String>,
}

impl ActionState {
    pub fn is_busy(&self) -> bool {
        self.rx.is_some()
    }
}

/// Data loaded from the database (refreshed after each sync/action).
pub struct DataCache {
    pub combos: Vec<RankedCombo>,
    pub today: Vec<TimeEntry>,
    pub running: Option<TimeEntry>,
    pub elapsed: String,
}

impl Default for DataCache {
    fn default() -> Self {
        Self {
            combos: vec![],
            today: vec![],
            running: None,
            elapsed: "00:00:00".into(),
        }
    }
}

/// Search input and selection state.
pub struct SearchState {
    pub query: String,
    pub sel: usize,
    pub filtered: Vec<RankedResult>,
    pub sel_y: f32,
    /// When `Some`, the search bar is temporarily replaced by a note-entry bar.
    /// Populated via Ctrl+N; the buffered string is attached to the timer on
    /// submit, then discarded when note mode exits (never persists).
    pub note_prompt: Option<String>,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            sel: 0,
            filtered: vec![],
            sel_y: 0.0,
            note_prompt: None,
        }
    }
}

/// Background sync state.
pub struct SyncState {
    pub last_sync: Instant,
    pub rx: Option<mpsc::Receiver<()>>,
}
