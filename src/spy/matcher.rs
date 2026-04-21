use crate::db::Db;
use crate::fuzzy;
use crate::spy::inference::ticket_prefix;
use crate::spy::types::{MatchCandidate, TicketInference};
use chrono::Local;
use std::collections::HashMap;

// Scoring weights for ranking Harvest task suggestions.
// Higher score = better match. Scores are additive — a candidate can earn
// points from multiple sources (recency, ticket match, learned preference, etc.).

// Recency bonuses: encourage continuing recently-used tasks.
const SCORE_RECENT_TODAY: i64 = 30; // used today or yesterday
const SCORE_RECENT_WEEK: i64 = 20; // used within last 7 days
const SCORE_RECENT_MONTH: i64 = 10; // used within last 30 days

// Ticket-to-project matching: when a ticket prefix (e.g. "ENG" from "ENG-123")
// matches a Harvest project code or name, boost that combo heavily.
const SCORE_PROJECT_CODE_MATCH: i64 = 120; // exact project code contains prefix
const SCORE_PROJECT_NAME_MATCH: i64 = 80; // project name contains prefix

// Learned context: combos the user has previously selected for this context_key.
// Dominates other signals so user choices stick.
const SCORE_LEARNED_BASE: i64 = 300; // base score for any learned combo
const SCORE_LEARNED_PER_HIT: i64 = 120; // additional per historical selection

// Linear integration: when a Linear issue's project maps to a Harvest project.
const SCORE_LINEAR_MAP_OVERRIDE: i64 = 220; // explicit linear_project_map match
const SCORE_LINEAR_TITLE_CAP: i64 = 80; // cap for fuzzy Linear title match

pub fn top_candidates(
    db: &Db,
    inference: &TicketInference,
    context_key: &str,
    linear_project_map: &[(String, String)],
    limit: usize,
) -> Vec<MatchCandidate> {
    let combos = db.get_all_combos().unwrap_or_default();
    let now = Local::now().date_naive();
    let learned_combo_weights = db
        .get_spy_combo_preferences(context_key)
        .unwrap_or_default()
        .into_iter()
        .map(|(project_id, task_id, hits)| ((project_id, task_id), hits))
        .collect::<HashMap<_, _>>();

    let mut out: Vec<MatchCandidate> = combos
        .into_iter()
        .map(|combo| {
            let mut score = combo.use_count.min(100);
            let mut reasons = Vec::new();

            if combo.use_count > 0 {
                reasons.push(format!("usage:{}", combo.use_count));
            }

            if let Some(last_used) = combo.last_used {
                let age_days = now.signed_duration_since(last_used).num_days();
                if age_days <= 1 {
                    score += SCORE_RECENT_TODAY;
                    reasons.push("recent:today-yesterday".to_string());
                } else if age_days <= 7 {
                    score += SCORE_RECENT_WEEK;
                    reasons.push("recent:week".to_string());
                } else if age_days <= 30 {
                    score += SCORE_RECENT_MONTH;
                    reasons.push("recent:month".to_string());
                }
            }

            if let Some(ticket) = inference.ticket_key.as_deref() {
                let prefix = ticket_prefix(ticket).to_lowercase();
                if !prefix.is_empty() {
                    if combo.project_code.to_lowercase().contains(&prefix) {
                        score += SCORE_PROJECT_CODE_MATCH;
                        reasons.push(format!("project_code~{prefix}"));
                    }
                    if combo.project_name.to_lowercase().contains(&prefix) {
                        score += SCORE_PROJECT_NAME_MATCH;
                        reasons.push(format!("project_name~{prefix}"));
                    }
                }
            }

            if let Some(hits) = learned_combo_weights.get(&(combo.project_id, combo.task_id)) {
                score += SCORE_LEARNED_BASE + hits * SCORE_LEARNED_PER_HIT;
                reasons.push(format!("learned_context:{hits}"));
            }

            if let Some(project) = inference.linear_project.as_deref() {
                let search = format!("{} {}", combo.project_name, combo.client_name);
                let fuzzy_score = fuzzy::score(project, &search) as i64;
                if fuzzy_score > 0 {
                    score += fuzzy_score * 3;
                    reasons.push(format!("linear_project:{}", fuzzy_score));
                }

                let project_lower = project.to_lowercase();
                for (linear_name, harvest_hint) in linear_project_map {
                    if project_lower.contains(linear_name) || linear_name.contains(&project_lower) {
                        let harvest_search = format!(
                            "{} {} {}",
                            combo.project_code, combo.project_name, combo.client_name
                        )
                        .to_lowercase();
                        if harvest_search.contains(harvest_hint) {
                            score += SCORE_LINEAR_MAP_OVERRIDE;
                            reasons.push(format!("linear_map:{linear_name}->{harvest_hint}"));
                        }
                    }
                }
            }

            if let Some(title) = inference.linear_title.as_deref() {
                let fuzzy_score = fuzzy::score(title, &combo.task_name) as i64;
                if fuzzy_score > 0 {
                    score += (fuzzy_score * 2).min(SCORE_LINEAR_TITLE_CAP);
                    reasons.push(format!("linear_title:{}", fuzzy_score));
                }
            }

            MatchCandidate {
                project_id: combo.project_id,
                task_id: combo.task_id,
                project_code: combo.project_code,
                project_name: combo.project_name,
                client_name: combo.client_name,
                task_name: combo.task_name,
                score,
                reasons,
            }
        })
        .collect();

    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.project_code.cmp(&b.project_code))
            .then_with(|| a.task_name.cmp(&b.task_name))
    });
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::spy::types::TicketInference;
    use chrono::Local;

    fn make_inference(ticket: Option<&str>) -> TicketInference {
        TicketInference {
            ticket_key: ticket.map(str::to_string),
            source: "test".to_string(),
            confidence: 0.9,
            evidence: vec![],
            sticky_until: None,
            linear_project: None,
            linear_title: None,
        }
    }

    fn seed_combo(
        db: &Db,
        project_id: i64,
        task_id: i64,
        project_code: &str,
        last_used: chrono::NaiveDate,
        use_count: i64,
    ) {
        db.upsert_project(&crate::models::Project {
            id: project_id,
            client_id: 1,
            client_name: "Client".to_string(),
            name: format!("Project {project_id}"),
            code: project_code.to_string(),
            is_active: true,
            is_billable: true,
        })
        .unwrap();
        db.upsert_task(&crate::models::Task {
            id: task_id,
            project_id,
            name: "Dev".to_string(),
            is_billable: true,
            is_active: true,
        })
        .unwrap();
        // Manually insert a time entry to drive use_count and last_used via the combo view
        for i in 0..use_count {
            let entry = crate::models::TimeEntry {
                id: project_id * 1000 + task_id * 100 + i,
                project_id,
                task_id,
                spent_date: last_used,
                started_time: None,
                ended_time: None,
                hours: 1.0,
                notes: String::new(),
                is_running: false,
                timer_started_at: None,
                project_code: project_code.to_string(),
                project_name: format!("Project {project_id}"),
                client_name: "Client".to_string(),
                task_name: "Dev".to_string(),
            };
            db.upsert_time_entry(&entry).unwrap();
        }
    }

    #[test]
    fn recent_combo_scores_higher_than_old() {
        let db = Db::open_memory().unwrap();
        let today = Local::now().date_naive();
        let old = chrono::NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();

        seed_combo(&db, 1, 10, "NEW", today, 1);
        seed_combo(&db, 2, 20, "OLD", old, 1);

        let inference = make_inference(None);
        let candidates = top_candidates(&db, &inference, "context", &[], 5);

        let new_score = candidates
            .iter()
            .find(|c| c.project_code == "NEW")
            .map(|c| c.score)
            .unwrap_or(0);
        let old_score = candidates
            .iter()
            .find(|c| c.project_code == "OLD")
            .map(|c| c.score)
            .unwrap_or(0);
        assert!(
            new_score > old_score,
            "today's combo should score higher: {new_score} vs {old_score}"
        );
    }

    #[test]
    fn project_code_match_boosts_score() {
        let db = Db::open_memory().unwrap();
        let today = Local::now().date_naive();

        seed_combo(&db, 1, 10, "ENG", today, 1);
        seed_combo(&db, 2, 20, "MKT", today, 1);

        let inference = make_inference(Some("ENG-123"));
        let candidates = top_candidates(&db, &inference, "context", &[], 5);

        let eng_score = candidates
            .iter()
            .find(|c| c.project_code == "ENG")
            .map(|c| c.score)
            .unwrap_or(0);
        let mkt_score = candidates
            .iter()
            .find(|c| c.project_code == "MKT")
            .map(|c| c.score)
            .unwrap_or(0);
        assert!(
            eng_score > mkt_score,
            "ENG code should match ENG-123 prefix: {eng_score} vs {mkt_score}"
        );
    }

    #[test]
    fn learned_context_scores_highest() {
        let db = Db::open_memory().unwrap();
        let today = Local::now().date_naive();

        seed_combo(&db, 1, 10, "ENG", today, 5);
        seed_combo(&db, 2, 20, "MKT", today, 5);
        db.record_spy_combo_pattern("my-context", 1, 10).unwrap();

        let inference = make_inference(None);
        let candidates = top_candidates(&db, &inference, "my-context", &[], 5);

        let eng_score = candidates
            .iter()
            .find(|c| c.project_code == "ENG")
            .map(|c| c.score)
            .unwrap_or(0);
        let mkt_score = candidates
            .iter()
            .find(|c| c.project_code == "MKT")
            .map(|c| c.score)
            .unwrap_or(0);
        assert!(
            eng_score > mkt_score + SCORE_LEARNED_BASE,
            "learned combo should dominate: {eng_score} vs {mkt_score}"
        );
    }
}
