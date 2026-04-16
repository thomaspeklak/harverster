use crate::api::HarvestClient;
use crate::db::Db;
use crate::spy::types::{
    MatchCandidate, MismatchReport, RuntimeSnapshot, STATE_LAST_MATCHES, STATE_LAST_MISMATCH,
    STATE_RUNTIME,
};
use chrono::Local;

#[derive(Debug, thiserror::Error)]
pub enum SpyActionError {
    #[error("api error: {0}")]
    Api(#[from] crate::api::ApiError),
    #[error("db error: {0}")]
    Db(#[from] crate::db::DbError),
    #[error("{0}")]
    Other(String),
}

pub fn inferred_ticket_from_runtime(db: &Db) -> Option<String> {
    let raw = db.get_spy_state(STATE_RUNTIME).ok().flatten()?;
    let snapshot = serde_json::from_str::<RuntimeSnapshot>(&raw).ok()?;
    snapshot.inference.ticket_key
}

pub fn load_last_mismatch_report(db: &Db) -> Option<MismatchReport> {
    let raw = db.get_spy_state(STATE_LAST_MISMATCH).ok().flatten()?;
    serde_json::from_str::<MismatchReport>(&raw).ok()
}

pub fn latest_candidates(db: &Db) -> Vec<MatchCandidate> {
    if let Some(report) = load_last_mismatch_report(db)
        && !report.suggestions.is_empty()
    {
        return report.suggestions;
    }

    db.get_spy_state(STATE_LAST_MATCHES)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Vec<MatchCandidate>>(&raw).ok())
        .unwrap_or_default()
}

pub fn runtime_context_key(db: &Db) -> Option<String> {
    let raw = db.get_spy_state(STATE_RUNTIME).ok().flatten()?;
    let snapshot = serde_json::from_str::<RuntimeSnapshot>(&raw).ok()?;
    if snapshot.sample.context_key.trim().is_empty() {
        None
    } else {
        Some(snapshot.sample.context_key)
    }
}

pub fn learn_selected_candidate(db: &Db, candidate: &MatchCandidate) {
    let Some(context_key) = runtime_context_key(db) else {
        return;
    };

    if let Err(err) =
        db.record_spy_combo_pattern(&context_key, candidate.project_id, candidate.task_id)
    {
        log::warn!("failed to persist spy combo learning: {err}");
    }
}

pub fn apply_ticket_to_running_note(
    db: &Db,
    client: &HarvestClient,
    ticket: &str,
) -> Result<String, SpyActionError> {
    let running = db
        .get_running_entry()?
        .ok_or_else(|| SpyActionError::Other("No running Harvest timer to update.".to_string()))?;

    if running
        .notes
        .to_uppercase()
        .contains(&ticket.to_uppercase())
    {
        return Ok(format!("Running note already includes {ticket}"));
    }

    let new_notes = if running.notes.trim().is_empty() {
        ticket.to_string()
    } else {
        format!("{}\n{}", running.notes.trim_end(), ticket)
    };

    let updated = client.update_time_entry_notes(running.id, &new_notes)?;
    db.upsert_time_entry(&updated)?;

    Ok(format!("Updated running entry note with {ticket}"))
}

pub fn apply_candidate(
    db: &Db,
    client: &HarvestClient,
    candidate: &MatchCandidate,
    ticket: Option<&str>,
) -> Result<String, SpyActionError> {
    if let Some(running) = db.get_running_entry()? {
        if running.project_id == candidate.project_id && running.task_id == candidate.task_id {
            if let Some(ticket) = ticket {
                return apply_ticket_to_running_note(db, client, ticket);
            }
            return Ok(format!(
                "Already running: {}",
                format_candidate_label(candidate)
            ));
        }

        client.stop_time_entry(running.id)?;
        db.clear_running_flags()?;
    }

    let today = Local::now().format("%Y-%m-%d").to_string();
    let now = Local::now().format("%H:%M").to_string();
    let notes = ticket.unwrap_or("");

    let created = client.create_time_entry(
        candidate.project_id,
        candidate.task_id,
        &today,
        Some(&now),
        notes,
    )?;

    db.upsert_time_entry(&created)?;

    let mut label = format!("Started: {}", format_candidate_label(candidate));
    if let Some(ticket) = ticket {
        label.push_str(&format!(" [{ticket}]"));
    }
    Ok(label)
}

pub fn format_candidate_label(candidate: &MatchCandidate) -> String {
    if candidate.project_code.trim().is_empty() {
        format!("{} > {}", candidate.project_name, candidate.task_name)
    } else {
        format!("{} > {}", candidate.project_code, candidate.task_name)
    }
}
