use super::*;
use crate::spy::types::SpyStateKey;

#[test]
fn open_in_memory_and_upsert() {
    let db = Db::open_memory().unwrap();
    db.upsert_project(&Project {
        id: 1,
        client_id: 100,
        client_name: "Acme".into(),
        name: "Widget".into(),
        code: "ACM-W".into(),
        is_active: true,
        is_billable: true,
    })
    .unwrap();
    db.upsert_task(&Task {
        id: 10,
        project_id: 1,
        name: "Building".into(),
        is_billable: true,
        is_active: true,
    })
    .unwrap();
    db.upsert_time_entry(&TimeEntry {
        id: 1000,
        project_id: 1,
        task_id: 10,
        spent_date: "2026-04-14".into(),
        started_time: Some("09:00".into()),
        ended_time: Some("10:00".into()),
        hours: 1.0,
        notes: String::new(),
        is_running: false,
        timer_started_at: None,
        project_code: "ACM-W".into(),
        project_name: "Widget".into(),
        client_name: "Acme".into(),
        task_name: "Building".into(),
    })
    .unwrap();

    let entries = db.get_today_entries("2026-04-14").unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].project_code, "ACM-W");
}

#[test]
fn recent_combos_ranked_by_frequency() {
    let db = Db::open_memory().unwrap();
    db.upsert_project(&Project {
        id: 1,
        client_id: 100,
        client_name: "Acme".into(),
        name: "Alpha".into(),
        code: "A".into(),
        is_active: true,
        is_billable: true,
    })
    .unwrap();
    db.upsert_project(&Project {
        id: 2,
        client_id: 200,
        client_name: "Beta".into(),
        name: "Bravo".into(),
        code: "B".into(),
        is_active: true,
        is_billable: true,
    })
    .unwrap();
    db.upsert_task(&Task {
        id: 10,
        project_id: 1,
        name: "Dev".into(),
        is_billable: true,
        is_active: true,
    })
    .unwrap();
    db.upsert_task(&Task {
        id: 20,
        project_id: 2,
        name: "Dev".into(),
        is_billable: true,
        is_active: true,
    })
    .unwrap();

    let base = TimeEntry {
        id: 0,
        project_id: 0,
        task_id: 0,
        spent_date: String::new(),
        started_time: Some("09:00".into()),
        ended_time: Some("10:00".into()),
        hours: 1.0,
        notes: String::new(),
        is_running: false,
        timer_started_at: None,
        project_code: String::new(),
        project_name: String::new(),
        client_name: String::new(),
        task_name: "Dev".into(),
    };

    // A used once
    db.upsert_time_entry(&TimeEntry {
        id: 1,
        project_id: 1,
        task_id: 10,
        spent_date: "2026-04-10".into(),
        project_code: "A".into(),
        project_name: "Alpha".into(),
        client_name: "Acme".into(),
        ..base.clone()
    })
    .unwrap();

    // B used three times
    for (i, date) in [(2, "2026-04-11"), (3, "2026-04-12"), (4, "2026-04-13")] {
        db.upsert_time_entry(&TimeEntry {
            id: i,
            project_id: 2,
            task_id: 20,
            spent_date: date.into(),
            project_code: "B".into(),
            project_name: "Bravo".into(),
            client_name: "Beta".into(),
            ..base.clone()
        })
        .unwrap();
    }

    let combos = db.get_all_combos().unwrap();
    assert_eq!(combos.len(), 2);
    assert_eq!(combos[0].project_code, "B");
    assert_eq!(combos[0].use_count, 3);
}

#[test]
fn recent_entries_return_latest_first() {
    let db = Db::open_memory().unwrap();
    db.upsert_project(&Project {
        id: 1,
        client_id: 100,
        client_name: "Acme".into(),
        name: "Alpha".into(),
        code: "A".into(),
        is_active: true,
        is_billable: true,
    })
    .unwrap();
    db.upsert_task(&Task {
        id: 10,
        project_id: 1,
        name: "Dev".into(),
        is_billable: true,
        is_active: true,
    })
    .unwrap();

    let base = TimeEntry {
        id: 0,
        project_id: 1,
        task_id: 10,
        spent_date: String::new(),
        started_time: Some("09:00".into()),
        ended_time: Some("10:00".into()),
        hours: 1.0,
        notes: String::new(),
        is_running: false,
        timer_started_at: None,
        project_code: "A".into(),
        project_name: "Alpha".into(),
        client_name: "Acme".into(),
        task_name: "Dev".into(),
    };

    db.upsert_time_entry(&TimeEntry {
        id: 1,
        spent_date: "2026-04-10".into(),
        started_time: Some("08:00".into()),
        ..base.clone()
    })
    .unwrap();
    db.upsert_time_entry(&TimeEntry {
        id: 2,
        spent_date: "2026-04-11".into(),
        started_time: Some("09:15".into()),
        ..base.clone()
    })
    .unwrap();
    db.upsert_time_entry(&TimeEntry {
        id: 3,
        spent_date: "2026-04-11".into(),
        started_time: Some("15:30".into()),
        ..base.clone()
    })
    .unwrap();

    let recent = db.get_recent_entries(2).unwrap();
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].id, 3);
    assert_eq!(recent[1].id, 2);
}

#[test]
fn deactivated_assignments_excluded_from_combos() {
    let db = Db::open_memory().unwrap();
    db.upsert_project(&Project {
        id: 1,
        client_id: 100,
        client_name: "Acme".into(),
        name: "Alpha".into(),
        code: "A".into(),
        is_active: true,
        is_billable: true,
    })
    .unwrap();
    db.upsert_project(&Project {
        id: 2,
        client_id: 200,
        client_name: "Gone".into(),
        name: "Removed".into(),
        code: "G".into(),
        is_active: true,
        is_billable: true,
    })
    .unwrap();
    db.upsert_task(&Task {
        id: 10,
        project_id: 1,
        name: "Dev".into(),
        is_billable: true,
        is_active: true,
    })
    .unwrap();
    db.upsert_task(&Task {
        id: 20,
        project_id: 2,
        name: "Dev".into(),
        is_billable: true,
        is_active: true,
    })
    .unwrap();

    let base = TimeEntry {
        id: 0,
        project_id: 0,
        task_id: 0,
        spent_date: "2026-04-10".into(),
        started_time: Some("09:00".into()),
        ended_time: Some("10:00".into()),
        hours: 1.0,
        notes: String::new(),
        is_running: false,
        timer_started_at: None,
        project_code: String::new(),
        project_name: String::new(),
        client_name: String::new(),
        task_name: "Dev".into(),
    };
    db.upsert_time_entry(&TimeEntry {
        id: 1,
        project_id: 1,
        task_id: 10,
        project_code: "A".into(),
        project_name: "Alpha".into(),
        client_name: "Acme".into(),
        ..base.clone()
    })
    .unwrap();
    db.upsert_time_entry(&TimeEntry {
        id: 2,
        project_id: 2,
        task_id: 20,
        project_code: "G".into(),
        project_name: "Removed".into(),
        client_name: "Gone".into(),
        ..base.clone()
    })
    .unwrap();

    // Both visible initially
    assert_eq!(db.get_all_combos().unwrap().len(), 2);

    // Simulate assignment sync: deactivate all, then only re-activate project 1
    db.deactivate_all_assignments().unwrap();
    db.upsert_project(&Project {
        id: 1,
        client_id: 100,
        client_name: "Acme".into(),
        name: "Alpha".into(),
        code: "A".into(),
        is_active: true,
        is_billable: true,
    })
    .unwrap();
    db.upsert_task(&Task {
        id: 10,
        project_id: 1,
        name: "Dev".into(),
        is_billable: true,
        is_active: true,
    })
    .unwrap();

    // Only project A remains
    let combos = db.get_all_combos().unwrap();
    assert_eq!(combos.len(), 1);
    assert_eq!(combos[0].project_code, "A");
}

#[test]
fn spy_state_roundtrip() {
    let db = Db::open_memory().unwrap();
    db.set_spy_state(SpyStateKey::PausedUntil, "2026-04-15T20:00:00Z")
        .unwrap();
    assert_eq!(
        db.get_spy_state(SpyStateKey::PausedUntil).unwrap(),
        Some("2026-04-15T20:00:00Z".into())
    );
    db.delete_spy_state(SpyStateKey::PausedUntil).unwrap();
    assert_eq!(db.get_spy_state(SpyStateKey::PausedUntil).unwrap(), None);
}

#[test]
fn spy_pattern_prefers_highest_hits() {
    let db = Db::open_memory().unwrap();
    db.record_spy_pattern("kitty coding", "ENG-1").unwrap();
    db.record_spy_pattern("kitty coding", "ENG-1").unwrap();
    db.record_spy_pattern("kitty coding", "OPS-2").unwrap();

    assert_eq!(
        db.best_ticket_for_pattern("kitty coding").unwrap(),
        Some("ENG-1".into())
    );
}

#[test]
fn spy_combo_pattern_prefers_highest_hits() {
    let db = Db::open_memory().unwrap();
    db.record_spy_combo_pattern("kitty work", 10, 20).unwrap();
    db.record_spy_combo_pattern("kitty work", 10, 20).unwrap();
    db.record_spy_combo_pattern("kitty work", 11, 22).unwrap();

    let prefs = db.get_spy_combo_preferences("kitty work").unwrap();
    assert_eq!(prefs.first().copied(), Some((10, 20, 2)));
}

#[test]
fn reset_spy_data_clears_learning_and_runtime_tables() {
    let db = Db::open_memory().unwrap();
    db.log_spy_event("sample", "{}").unwrap();
    db.set_spy_state(SpyStateKey::Runtime, "{}").unwrap();
    db.record_spy_pattern("kitty coding", "ENG-1").unwrap();
    db.record_spy_combo_pattern("kitty coding", 10, 20).unwrap();
    db.upsert_linear_issue_cache(&LinearIssueInfo {
        ticket_key: "ENG-1".into(),
        title: Some("Test issue".into()),
        project_name: Some("Core Platform".into()),
        fetched_at: "2026-04-15T20:00:00Z".into(),
        payload_json: "{}".into(),
    })
    .unwrap();

    db.reset_spy_data().unwrap();

    assert!(db.get_recent_spy_events(10).unwrap().is_empty());
    assert_eq!(db.get_spy_state(SpyStateKey::Runtime).unwrap(), None);
    assert_eq!(db.best_ticket_for_pattern("kitty coding").unwrap(), None);
    assert!(
        db.get_spy_combo_preferences("kitty coding")
            .unwrap()
            .is_empty()
    );
    assert!(db.get_linear_issue_cache("ENG-1").unwrap().is_none());
}

#[test]
fn transaction_deactivates_both_tables_atomically() {
    let db = Db::open_memory().unwrap();
    db.upsert_project(&Project {
        id: 1,
        client_id: 100,
        client_name: "Acme".into(),
        name: "Alpha".into(),
        code: "A".into(),
        is_active: true,
        is_billable: true,
    })
    .unwrap();
    db.upsert_task(&Task {
        id: 10,
        project_id: 1,
        name: "Dev".into(),
        is_billable: true,
        is_active: true,
    })
    .unwrap();

    // Both rows start active
    let active_project: i64 = db
        .conn
        .query_row("SELECT is_active FROM projects WHERE id = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    let active_task: i64 = db
        .conn
        .query_row(
            "SELECT is_active FROM tasks WHERE project_id = 1 AND id = 10",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(active_project, 1);
    assert_eq!(active_task, 1);

    db.deactivate_all_assignments().unwrap();

    let inactive_project: i64 = db
        .conn
        .query_row("SELECT is_active FROM projects WHERE id = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    let inactive_task: i64 = db
        .conn
        .query_row(
            "SELECT is_active FROM tasks WHERE project_id = 1 AND id = 10",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(inactive_project, 0);
    assert_eq!(inactive_task, 0);
}

#[test]
fn transaction_rolls_back_on_error() {
    let db = Db::open_memory().unwrap();
    db.upsert_project(&Project {
        id: 1,
        client_id: 100,
        client_name: "Acme".into(),
        name: "Alpha".into(),
        code: "A".into(),
        is_active: true,
        is_billable: true,
    })
    .unwrap();

    // Run a transaction that succeeds the first statement then returns an error;
    // the project row must remain unchanged.
    let result = db.transaction(|conn| {
        conn.execute("UPDATE projects SET is_active = 0", [])?;
        // Force a deliberate error after the UPDATE
        Err(DbError::Sqlite(rusqlite::Error::InvalidQuery))
    });
    assert!(result.is_err());

    // Rollback means the project should still be active
    let is_active: i64 = db
        .conn
        .query_row("SELECT is_active FROM projects WHERE id = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(is_active, 1, "transaction should have been rolled back");
}
