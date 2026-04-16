use crate::api::HarvestClient;
use crate::db::Db;
use crate::spy::types::{MatchCandidate, MismatchReport, RuntimeSnapshot, SpyStateKey};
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
    let raw = db.get_spy_state(SpyStateKey::Runtime).ok().flatten()?;
    let snapshot = serde_json::from_str::<RuntimeSnapshot>(&raw).ok()?;
    snapshot.inference.ticket_key
}

pub fn load_last_mismatch_report(db: &Db) -> Option<MismatchReport> {
    let raw = db.get_spy_state(SpyStateKey::LastMismatch).ok().flatten()?;
    serde_json::from_str::<MismatchReport>(&raw).ok()
}

pub fn latest_candidates(db: &Db) -> Vec<MatchCandidate> {
    if let Some(report) = load_last_mismatch_report(db)
        && !report.suggestions.is_empty()
    {
        return report.suggestions;
    }

    db.get_spy_state(SpyStateKey::LastMatches)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Vec<MatchCandidate>>(&raw).ok())
        .unwrap_or_default()
}

pub fn runtime_context_key(db: &Db) -> Option<String> {
    let raw = db.get_spy_state(SpyStateKey::Runtime).ok().flatten()?;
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

/// Compose the `notes` field for a freshly-created time entry.
///
/// Rules (agreed in harvester-kte):
/// - `ticket` alone → ticket
/// - `user_note` alone → note
/// - both present → `"<ticket>\n<user_note>"`
/// - neither → empty string
fn compose_notes(ticket: Option<&str>, user_note: Option<&str>) -> String {
    let ticket = ticket.map(str::trim).filter(|s| !s.is_empty());
    let note = user_note.map(str::trim).filter(|s| !s.is_empty());
    match (ticket, note) {
        (Some(t), Some(n)) => format!("{t}\n{n}"),
        (Some(t), None) => t.to_string(),
        (None, Some(n)) => n.to_string(),
        (None, None) => String::new(),
    }
}

/// Append a suffix to the running timer's note, newline-separated, skipping
/// empty suffixes and avoiding duplicate ticket appends. Returns the composed
/// note and whether it differs from the existing one.
fn append_to_running_note(existing: &str, suffix: &str) -> String {
    let suffix = suffix.trim();
    if suffix.is_empty() {
        return existing.to_string();
    }
    if existing.trim().is_empty() {
        return suffix.to_string();
    }
    format!("{}\n{}", existing.trim_end(), suffix)
}

pub fn apply_ticket_to_running_note(
    db: &Db,
    client: &HarvestClient,
    ticket: &str,
    user_note: Option<&str>,
) -> Result<String, SpyActionError> {
    let running = db
        .get_running_entry()?
        .ok_or_else(|| SpyActionError::Other("No running Harvest timer to update.".to_string()))?;

    let ticket_already_present = running
        .notes
        .to_uppercase()
        .contains(&ticket.to_uppercase());

    let note_trimmed = user_note.map(str::trim).unwrap_or("");

    if ticket_already_present && note_trimmed.is_empty() {
        return Ok(format!("Running note already includes {ticket}"));
    }

    let mut new_notes = running.notes.clone();
    if !ticket_already_present {
        new_notes = append_to_running_note(&new_notes, ticket);
    }
    if !note_trimmed.is_empty() {
        new_notes = append_to_running_note(&new_notes, note_trimmed);
    }

    if new_notes == running.notes {
        return Ok(format!("Running note already includes {ticket}"));
    }

    let updated = client.update_time_entry_notes(running.id, &new_notes)?;
    db.upsert_time_entry(&updated)?;

    if note_trimmed.is_empty() {
        Ok(format!("Updated running entry note with {ticket}"))
    } else {
        Ok(format!("Updated running entry note with {ticket} + note"))
    }
}

pub fn apply_candidate(
    db: &Db,
    client: &HarvestClient,
    candidate: &MatchCandidate,
    ticket: Option<&str>,
    user_note: Option<&str>,
) -> Result<String, SpyActionError> {
    if let Some(running) = db.get_running_entry()? {
        if running.project_id == candidate.project_id && running.task_id == candidate.task_id {
            if let Some(ticket) = ticket {
                return apply_ticket_to_running_note(db, client, ticket, user_note);
            }
            let note_trimmed = user_note.map(str::trim).unwrap_or("");
            if note_trimmed.is_empty() {
                return Ok(format!(
                    "Already running: {}",
                    format_candidate_label(candidate)
                ));
            }
            let new_notes = append_to_running_note(&running.notes, note_trimmed);
            let updated = client.update_time_entry_notes(running.id, &new_notes)?;
            db.upsert_time_entry(&updated)?;
            return Ok(format!(
                "Appended note to running: {}",
                format_candidate_label(candidate)
            ));
        }

        client.stop_time_entry(running.id)?;
        db.clear_running_flags()?;
    }

    let today = Local::now().date_naive();
    let now = Local::now().time();
    let notes = compose_notes(ticket, user_note);

    let created = client.create_time_entry(
        candidate.project_id,
        candidate.task_id,
        today,
        Some(now),
        &notes,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_notes_combines_with_newline() {
        assert_eq!(
            compose_notes(Some("TICKET-1"), Some("wrote thing")),
            "TICKET-1\nwrote thing"
        );
    }

    #[test]
    fn compose_notes_ticket_only() {
        assert_eq!(compose_notes(Some("TICKET-1"), None), "TICKET-1");
        assert_eq!(compose_notes(Some("TICKET-1"), Some("   ")), "TICKET-1");
    }

    #[test]
    fn compose_notes_note_only() {
        assert_eq!(compose_notes(None, Some("just a note")), "just a note");
    }

    #[test]
    fn compose_notes_neither() {
        assert_eq!(compose_notes(None, None), "");
        assert_eq!(compose_notes(Some(""), Some("")), "");
    }

    #[test]
    fn compose_notes_trims_whitespace() {
        assert_eq!(
            compose_notes(Some("  TICKET-1  "), Some("  note  ")),
            "TICKET-1\nnote"
        );
    }

    #[test]
    fn append_to_running_note_empty_existing() {
        assert_eq!(append_to_running_note("", "new"), "new");
    }

    #[test]
    fn append_to_running_note_empty_suffix_is_noop() {
        assert_eq!(append_to_running_note("existing", ""), "existing");
        assert_eq!(append_to_running_note("existing", "   "), "existing");
    }

    #[test]
    fn append_to_running_note_appends_with_newline() {
        assert_eq!(
            append_to_running_note("TICKET-1", "added"),
            "TICKET-1\nadded"
        );
    }

    #[test]
    fn append_to_running_note_trims_trailing_whitespace() {
        assert_eq!(
            append_to_running_note("TICKET-1\n", "added"),
            "TICKET-1\nadded"
        );
    }
}
