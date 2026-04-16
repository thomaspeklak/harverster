use crate::db::Db;
use crate::fuzzy;
use crate::spy::inference::ticket_prefix;
use crate::spy::types::{MatchCandidate, TicketInference};
use chrono::{Local, NaiveDate};
use std::collections::HashMap;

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

            if !combo.last_used.trim().is_empty()
                && let Ok(last_used) = NaiveDate::parse_from_str(&combo.last_used, "%Y-%m-%d")
            {
                let age_days = now.signed_duration_since(last_used).num_days();
                if age_days <= 1 {
                    score += 30;
                    reasons.push("recent:today-yesterday".to_string());
                } else if age_days <= 7 {
                    score += 20;
                    reasons.push("recent:week".to_string());
                } else if age_days <= 30 {
                    score += 10;
                    reasons.push("recent:month".to_string());
                }
            }

            if let Some(ticket) = inference.ticket_key.as_deref() {
                let prefix = ticket_prefix(ticket).to_lowercase();
                if !prefix.is_empty() {
                    if combo.project_code.to_lowercase().contains(&prefix) {
                        score += 120;
                        reasons.push(format!("project_code~{prefix}"));
                    }
                    if combo.project_name.to_lowercase().contains(&prefix) {
                        score += 80;
                        reasons.push(format!("project_name~{prefix}"));
                    }
                }
            }

            if let Some(hits) = learned_combo_weights.get(&(combo.project_id, combo.task_id)) {
                score += 300 + hits * 120;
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
                            score += 220;
                            reasons.push(format!("linear_map:{linear_name}->{harvest_hint}"));
                        }
                    }
                }
            }

            if let Some(title) = inference.linear_title.as_deref() {
                let fuzzy_score = fuzzy::score(title, &combo.task_name) as i64;
                if fuzzy_score > 0 {
                    score += (fuzzy_score * 2).min(80);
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
