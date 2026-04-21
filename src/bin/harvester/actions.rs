use crate::app_state::{ActionResult, StagedTimer, ViewTab};
use crate::history_view;
use crate::{App, LOAD_MORE_DAYS};
use harvester::models::TimeEntry;
use harvester::service::{self, HarvestService};

impl App {
    fn history_entry_at(&self, sel: usize) -> Option<&TimeEntry> {
        let (hi, _, _) = history_view::nth_entry(&self.history.flat, sel)?;
        self.cache.history.get(hi)
    }

    pub(crate) fn start_timer(&mut self, close_on_success: bool) {
        if self.action.is_busy() {
            return;
        }
        if self.search.filtered.is_empty() || self.search.sel >= self.search.filtered.len() {
            return;
        }
        let combo = &self.cache.combos[self.search.filtered[self.search.sel].index];
        let (pid, tid) = (combo.project_id, combo.task_id);
        let note = self
            .search
            .note_prompt
            .take()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        self.search.query.clear();
        self.rerank();
        self.dispatch_start(pid, tid, note, close_on_success);
    }

    pub(crate) fn start_timer_any(&mut self, close_on_success: bool) {
        if self.search.staged.is_some() {
            self.start_timer_staged(close_on_success);
        } else {
            self.start_timer(close_on_success);
        }
    }

    pub(crate) fn start_timer_from_history(&mut self, sel: usize) {
        if self.action.is_busy() {
            return;
        }
        let Some(entry) = self.history_entry_at(sel) else {
            return;
        };
        let (pid, tid, note) = (entry.project_id, entry.task_id, entry.notes.clone());
        self.dispatch_start(pid, tid, note, false);
    }

    pub(crate) fn stage_timer_from_history(&mut self, sel: usize) {
        if self.action.is_busy() {
            return;
        }
        let (staged, note) = {
            let Some(entry) = self.history_entry_at(sel) else {
                return;
            };
            (
                StagedTimer {
                    project_id: entry.project_id,
                    task_id: entry.task_id,
                    project_code: entry.project_code.clone(),
                    task_name: entry.task_name.clone(),
                },
                entry.notes.clone(),
            )
        };
        self.search.staged = Some(staged);
        self.search.note_prompt = Some(note);
        self.tab = ViewTab::Search;
        self.action.error = None;
    }

    fn start_timer_staged(&mut self, close_on_success: bool) {
        if self.action.is_busy() {
            return;
        }
        let Some(st) = self.search.staged.take() else {
            return;
        };
        let note = self
            .search
            .note_prompt
            .take()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        self.dispatch_start(st.project_id, st.task_id, note, close_on_success);
    }

    pub(crate) fn cancel_staged(&mut self) {
        self.search.staged = None;
        self.search.note_prompt = None;
    }

    pub(crate) fn extend_history(&mut self) {
        let prev_len = self.cache.history.len();
        self.cache.history_total_days_loaded += LOAD_MORE_DAYS;
        self.reload();
        if self.cache.history.len() == prev_len {
            // Freeze the trigger: future frames won't retry extend_history until
            // the next reload() (e.g. a sync completes) clears the flag.
            self.history.history_exhausted = true;
        }
    }

    pub(crate) fn dispatch_start(
        &mut self,
        pid: i64,
        tid: i64,
        note: String,
        close_on_success: bool,
    ) {
        let date = self.date;
        self.spawn_action("Starting...", close_on_success, move |svc| {
            svc.start_timer(pid, tid, date, &note)
                .map(|_| ())
                .map_err(|e| format!("Failed to start timer: {e}"))
        });
    }

    pub(crate) fn stop_timer(&mut self) {
        if self.action.is_busy() {
            return;
        }
        let Some(id) = self.cache.running.as_ref().map(|e| e.id) else {
            return;
        };
        self.spawn_action("Stopping...", false, move |svc| {
            svc.stop_timer(id)
                .map_err(|e| format!("Failed to stop timer: {e}"))
        });
    }

    fn spawn_action<F>(&mut self, label: &'static str, close_on_success: bool, op: F)
    where
        F: FnOnce(&HarvestService) -> ActionResult + Send + 'static,
    {
        let Some(svc) = &self.service else {
            return;
        };
        let cfg = svc.config.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.action.rx = Some(rx);
        self.action.label = Some(label);
        self.action.close_on_success = close_on_success;
        self.action.error = None;
        std::thread::spawn(move || {
            let result = match service::open_db() {
                Some(db) => op(&HarvestService::new(cfg, db)),
                None => Err("Failed to open database".to_string()),
            };
            let _ = tx.send(result);
        });
    }

    pub(crate) fn has_selection(&self) -> bool {
        !self.search.filtered.is_empty() && self.search.sel < self.search.filtered.len()
    }

    pub(crate) fn enter_note_mode(&mut self) {
        if self.action.is_busy() || self.search.note_prompt.is_some() {
            return;
        }
        if !self.has_selection() {
            self.action.error = Some("Select a task first".to_string());
            return;
        }
        self.action.error = None;
        self.search.note_prompt = Some(String::new());
    }

    pub(crate) fn exit_note_mode(&mut self) {
        self.search.note_prompt = None;
    }

    pub(crate) fn toggle_tab(&mut self) {
        self.tab = match self.tab {
            ViewTab::Search => ViewTab::History,
            ViewTab::History => ViewTab::Search,
        };
        self.action.error = None;
    }
}
