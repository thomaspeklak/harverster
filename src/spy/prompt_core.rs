use crate::api::HarvestClient;
use crate::credentials;
use crate::db::Db;
use crate::fuzzy;
use crate::models::RankedCombo;
use crate::spy::actions;
use crate::spy::pause;
use crate::spy::types::MatchCandidate;
use std::cell::RefCell;

pub const PROMPT_MAX_VISIBLE: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptActionOutcome {
    KeepOpen,
    Close,
}

pub struct PromptCore {
    db: Option<Db>,
    api: Option<HarvestClient>,

    combos: Vec<RankedCombo>,
    suggestions: Vec<MatchCandidate>,

    ticket: Option<String>,
    reason: String,

    search: String,
    selected: usize,
    status_line: Option<String>,
    visible_cache: RefCell<Option<Vec<MatchCandidate>>>,
}

impl PromptCore {
    pub fn load_from_environment() -> Self {
        let db = crate::service::open_db();
        let combos = db
            .as_ref()
            .and_then(|db| db.get_all_combos().ok())
            .unwrap_or_default();

        let mismatch = db.as_ref().and_then(actions::load_last_mismatch_report);

        let suggestions = mismatch
            .as_ref()
            .map(|report| report.suggestions.clone())
            .unwrap_or_default();

        let ticket = mismatch
            .as_ref()
            .and_then(|report| report.ticket_key.clone())
            .or_else(|| db.as_ref().and_then(actions::inferred_ticket_from_runtime));

        let reason = mismatch
            .as_ref()
            .map(|report| report.reason.clone())
            .unwrap_or_else(|| "Pick the right Harvest timer".to_string());

        let api = credentials::load_config()
            .ok()
            .map(|cfg| HarvestClient::new(&cfg));

        Self {
            db,
            api,
            combos,
            suggestions,
            ticket,
            reason,
            search: String::new(),
            selected: 0,
            status_line: None,
            visible_cache: RefCell::new(None),
        }
    }

    fn compute_visible(&self) -> Vec<MatchCandidate> {
        if self.search.trim().is_empty() {
            if !self.suggestions.is_empty() {
                return self
                    .suggestions
                    .iter()
                    .take(PROMPT_MAX_VISIBLE)
                    .cloned()
                    .collect();
            }

            return fuzzy::rank_combos(&self.combos, "", PROMPT_MAX_VISIBLE)
                .into_iter()
                .map(|ranked| {
                    ranked_combo_to_candidate(&self.combos[ranked.index], ranked.score as i64)
                })
                .collect();
        }

        fuzzy::rank_combos(&self.combos, &self.search, PROMPT_MAX_VISIBLE)
            .into_iter()
            .map(|ranked| {
                ranked_combo_to_candidate(&self.combos[ranked.index], ranked.score as i64)
            })
            .collect()
    }

    pub fn visible_candidates(&self) -> Vec<MatchCandidate> {
        if let Some(cached) = self.visible_cache.borrow().as_ref() {
            return cached.clone();
        }
        let result = self.compute_visible();
        *self.visible_cache.borrow_mut() = Some(result.clone());
        result
    }

    pub fn move_up(&mut self) {
        let candidates = self.visible_candidates();
        if candidates.is_empty() {
            self.selected = 0;
            return;
        }

        self.selected = if self.selected == 0 {
            candidates.len() - 1
        } else {
            self.selected - 1
        };
    }

    pub fn move_down(&mut self) {
        let candidates = self.visible_candidates();
        if candidates.is_empty() {
            self.selected = 0;
            return;
        }

        self.selected = (self.selected + 1) % candidates.len();
    }

    pub fn set_search(&mut self, value: String) {
        self.search = value;
        *self.visible_cache.borrow_mut() = None;
        self.clamp_selection();
    }

    pub fn select(&mut self, idx: usize) {
        self.selected = idx;
        self.clamp_selection();
    }

    pub fn selected_index(&self) -> usize {
        self.selected
    }

    pub fn clamp_selection(&mut self) {
        let len = self.visible_candidates().len();
        if len == 0 {
            self.selected = 0;
        } else if self.selected >= len {
            self.selected = len - 1;
        }
    }

    pub fn search(&self) -> &str {
        &self.search
    }

    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn ticket(&self) -> Option<&str> {
        self.ticket.as_deref()
    }

    pub fn heading_text(&self) -> String {
        self.ticket
            .as_ref()
            .map(|ticket| format!("{ticket} · {}", self.reason))
            .unwrap_or_else(|| self.reason.clone())
    }

    pub fn status_line(&self) -> Option<&str> {
        self.status_line.as_deref()
    }

    pub fn apply_selected(&mut self) -> PromptActionOutcome {
        self.apply_selected_with_note(None)
    }

    pub fn apply_selected_with_note(&mut self, user_note: Option<&str>) -> PromptActionOutcome {
        let candidates = self.visible_candidates();
        let Some(candidate) = candidates.get(self.selected).cloned() else {
            return PromptActionOutcome::KeepOpen;
        };

        self.apply_candidate(&candidate, user_note)
    }

    pub fn apply_candidate(
        &mut self,
        candidate: &MatchCandidate,
        user_note: Option<&str>,
    ) -> PromptActionOutcome {
        let (Some(db), Some(api)) = (&self.db, &self.api) else {
            self.status_line = Some("Missing DB or Harvest credentials".to_string());
            return PromptActionOutcome::KeepOpen;
        };

        match actions::apply_candidate(db, api, candidate, self.ticket.as_deref(), user_note) {
            Ok(_) => {
                actions::learn_selected_candidate(db, candidate);
                self.status_line = None;
                PromptActionOutcome::Close
            }
            Err(err) => {
                self.status_line = Some(err.to_string());
                PromptActionOutcome::KeepOpen
            }
        }
    }

    pub fn fix_note(&mut self) -> PromptActionOutcome {
        let (Some(db), Some(api)) = (&self.db, &self.api) else {
            self.status_line = Some("Missing DB or Harvest credentials".to_string());
            return PromptActionOutcome::KeepOpen;
        };

        let Some(ticket) = self.ticket.clone() else {
            self.status_line = Some("No inferred ticket available".to_string());
            return PromptActionOutcome::KeepOpen;
        };

        match actions::apply_ticket_to_running_note(db, api, &ticket, None) {
            Ok(_) => {
                self.status_line = None;
                PromptActionOutcome::Close
            }
            Err(err) => {
                self.status_line = Some(err.to_string());
                PromptActionOutcome::KeepOpen
            }
        }
    }

    pub fn pause_30m(&mut self) -> PromptActionOutcome {
        let Some(db) = &self.db else {
            self.status_line = Some("Missing DB".to_string());
            return PromptActionOutcome::KeepOpen;
        };

        match pause::pause_for(db, "30m") {
            Ok(_) => {
                self.status_line = None;
                PromptActionOutcome::Close
            }
            Err(err) => {
                self.status_line = Some(format!("Failed to pause: {err}"));
                PromptActionOutcome::KeepOpen
            }
        }
    }

    #[cfg(test)]
    fn from_parts_for_test(
        combos: Vec<RankedCombo>,
        suggestions: Vec<MatchCandidate>,
        ticket: Option<String>,
        reason: String,
    ) -> Self {
        Self {
            db: None,
            api: None,
            combos,
            suggestions,
            ticket,
            reason,
            search: String::new(),
            selected: 0,
            status_line: None,
            visible_cache: RefCell::new(None),
        }
    }
}

pub use crate::spy::actions::format_candidate_label as format_candidate;

fn ranked_combo_to_candidate(combo: &RankedCombo, score: i64) -> MatchCandidate {
    MatchCandidate {
        project_id: combo.project_id,
        task_id: combo.task_id,
        project_code: combo.project_code.clone(),
        project_name: combo.project_name.clone(),
        client_name: combo.client_name.clone(),
        task_name: combo.task_name.clone(),
        score,
        reasons: vec!["fuzzy_gui".to_string()],
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn combo(project: &str, task: &str) -> RankedCombo {
        RankedCombo {
            project_id: 1,
            task_id: 1,
            project_code: project.to_string(),
            project_name: project.to_string(),
            client_name: "Client".to_string(),
            task_name: task.to_string(),
            is_billable: true,
            use_count: 1,
            last_used: chrono::NaiveDate::from_ymd_opt(2026, 1, 1),
            recency_score: 0.0,
        }
    }

    fn candidate(project: &str, task: &str) -> MatchCandidate {
        MatchCandidate {
            project_id: 1,
            task_id: 1,
            project_code: project.to_string(),
            project_name: project.to_string(),
            client_name: "Client".to_string(),
            task_name: task.to_string(),
            score: 1,
            reasons: vec![],
        }
    }

    #[test]
    fn empty_query_uses_suggestions_capped_to_five() {
        let suggestions = (0..10)
            .map(|i| candidate(&format!("P{i}"), &format!("Task{i}")))
            .collect();

        let core = PromptCore::from_parts_for_test(
            vec![],
            suggestions,
            Some("T-1".to_string()),
            "reason".to_string(),
        );

        assert_eq!(core.visible_candidates().len(), PROMPT_MAX_VISIBLE);
    }

    #[test]
    fn query_replaces_suggestions_with_combo_search() {
        let mut core = PromptCore::from_parts_for_test(
            vec![combo("ABC", "Build"), combo("XYZ", "Review")],
            vec![candidate("SUG", "Only")],
            None,
            "reason".to_string(),
        );

        core.set_search("xyz".to_string());
        let rows = core.visible_candidates();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].project_code, "XYZ");
    }

    #[test]
    fn arrow_navigation_wraps() {
        let mut core = PromptCore::from_parts_for_test(
            vec![combo("A", "1"), combo("B", "2")],
            vec![],
            None,
            "reason".to_string(),
        );

        core.move_up();
        assert_eq!(core.selected_index(), 1);

        core.move_down();
        assert_eq!(core.selected_index(), 0);
    }
}
