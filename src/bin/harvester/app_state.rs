use harvester::fuzzy::RankedResult;
use harvester::models::{RankedCombo, TimeEntry};
use std::sync::mpsc;
use std::time::Instant;

use crate::history_view::FlatRow;

#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub enum ViewTab {
    #[default]
    Search,
    History,
}

pub type ActionResult = Result<(), String>;

#[derive(Default)]
pub struct ActionState {
    pub rx: Option<mpsc::Receiver<ActionResult>>,
    pub label: Option<&'static str>,
    pub close_on_success: bool,
    pub error: Option<String>,
}

impl ActionState {
    pub fn is_busy(&self) -> bool {
        self.rx.is_some()
    }
}

pub struct DataCache {
    pub combos: Vec<RankedCombo>,
    pub running: Option<TimeEntry>,
    pub elapsed: String,
    /// Non-running entries across the currently-loaded history window.
    /// DESC by (spent_date, started_time, id).
    pub history: Vec<TimeEntry>,
    /// Days (inclusive of today) the history window spans. Grows on infinite
    /// scroll; reset only on explicit user action.
    pub history_total_days_loaded: i64,
}

impl Default for DataCache {
    fn default() -> Self {
        Self {
            combos: vec![],
            running: None,
            elapsed: "00:00:00".into(),
            history: vec![],
            history_total_days_loaded: crate::EAGER_DAYS,
        }
    }
}

pub struct SearchState {
    pub query: String,
    pub sel: usize,
    pub filtered: Vec<RankedResult>,
    pub sel_y: f32,
    /// When `Some`, the search bar is a note-entry field. The buffered string
    /// is attached to the timer on submit, then discarded (never persists).
    pub note_prompt: Option<String>,
    /// When `Some`, the next Enter dispatches against this exact project/task
    /// (bypassing the ranked list). Populated by Shift+Enter on a history row.
    pub staged: Option<StagedTimer>,
}

#[derive(Clone)]
pub struct StagedTimer {
    pub project_id: i64,
    pub task_id: i64,
    pub project_code: String,
    pub task_name: String,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            sel: 0,
            filtered: vec![],
            sel_y: 0.0,
            note_prompt: None,
            staged: None,
        }
    }
}

pub struct SyncState {
    pub last_sync: Instant,
    pub rx: Option<mpsc::Receiver<()>>,
}

/// `sel` indexes selectable entry rows (day headers are not selectable).
/// `flat` / `entry_count` / `content_h` / `sel_row_y` are derived from
/// `cache.history` and rebuilt by `App::rebuild_history_layout` whenever the
/// history vec or selection changes.
#[derive(Default)]
pub struct HistoryState {
    pub sel: usize,
    /// Animated content-space y for the selection highlight; lerps toward
    /// `sel_row_y` each frame.
    pub sel_y: f32,
    pub scroll_y: f32,
    pub needs_ensure_visible: bool,
    /// Sticky flag: set once the DB yielded no older entries on extend, so the
    /// infinite-load trigger stops firing every frame. Cleared on `reload()`.
    pub history_exhausted: bool,
    pub flat: Vec<FlatRow>,
    pub entry_count: usize,
    pub content_h: f32,
    /// Cached (content-y, height) of the selected entry row; None if no
    /// selectable entries exist.
    pub sel_row_y: Option<(f32, f32)>,
}
