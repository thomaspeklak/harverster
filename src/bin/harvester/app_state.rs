use harvester::fuzzy::RankedResult;
use harvester::models::{RankedCombo, TimeEntry};
use std::sync::mpsc;
use std::time::Instant;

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
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            sel: 0,
            filtered: vec![],
            sel_y: 0.0,
        }
    }
}

/// Background sync state.
pub struct SyncState {
    pub last_sync: Instant,
    pub rx: Option<mpsc::Receiver<()>>,
}
