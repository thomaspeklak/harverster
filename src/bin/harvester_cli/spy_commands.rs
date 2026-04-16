use chrono::Utc;
use harvester::format::format_elapsed;
use harvester::service::{self, HarvestService};
use harvester::spy;
use harvester::spy::pause;
use harvester::spy::types::{
    MatchCandidate, MismatchReport, RuntimeSnapshot, STATE_LAST_MATCHES, STATE_RUNTIME,
};
use harvester::credentials;

pub fn print_spy_help() {
    eprintln!(
        "harvester-cli spy

Usage:
  harvester-cli spy daemon              Run background spy loop
  harvester-cli spy status              Show pause/runtime status
  harvester-cli spy pause <duration>    Pause spy checks (e.g. 30m, 2h)
  harvester-cli spy resume              Resume spy checks immediately
  harvester-cli spy matches             Show latest top-5 Harvest suggestions
  harvester-cli spy explain             Show latest inference snapshot
  harvester-cli spy logs [--tail N]     Show recent spy events
  harvester-cli spy fix-note            Add inferred ticket to running Harvest note
  harvester-cli spy apply <index>       Apply candidate index from latest suggestions
  harvester-cli spy prompt              Open custom spy notification GUI
  harvester-cli spy notify-test         Trigger a test desktop notification
  harvester-cli spy reset               Clear all spy runtime/learning data"
    );
}

pub fn cmd_spy(args: &[String]) {
    let sub = args.first().map(String::as_str).unwrap_or("help");
    match sub {
        "daemon" => cmd_spy_daemon(),
        "status" => cmd_spy_status(),
        "pause" => cmd_spy_pause(&args[1..]),
        "resume" => cmd_spy_resume(),
        "matches" => cmd_spy_matches(),
        "explain" => cmd_spy_explain(),
        "logs" => cmd_spy_logs(&args[1..]),
        "fix-note" => cmd_spy_fix_note(),
        "apply" => cmd_spy_apply(&args[1..]),
        "prompt" => cmd_spy_prompt(),
        "notify-test" => cmd_spy_notify_test(),
        "reset" => cmd_spy_reset(),
        _ => print_spy_help(),
    }
}

fn cmd_spy_daemon() {
    if let Err(err) = spy::daemon::run_daemon() {
        eprintln!("Spy daemon failed: {err}");
        std::process::exit(1);
    }
}

fn cmd_spy_status() {
    let db = open_db_or_die();

    match pause::paused_until(&db) {
        Ok(Some(until)) if until > Utc::now() => {
            println!("Spy paused until {}", until.to_rfc3339());
        }
        Ok(_) => println!("Spy active"),
        Err(err) => eprintln!("Pause state error: {err}"),
    }

    match db.get_running_entry() {
        Ok(Some(entry)) => {
            let elapsed = format_elapsed(&entry.timer_started_at);
            println!(
                "Harvest running: {} > {} [{elapsed}]",
                entry.project_code, entry.task_name
            );
        }
        Ok(None) => println!("Harvest running: none"),
        Err(err) => eprintln!("Failed to read running entry: {err}"),
    }

    if let Ok(Some(runtime)) = db.get_spy_state(STATE_RUNTIME)
        && let Ok(snapshot) = serde_json::from_str::<RuntimeSnapshot>(&runtime)
    {
        let ticket = snapshot
            .inference
            .ticket_key
            .unwrap_or_else(|| "(none)".to_string());
        println!(
            "Current ticket: {} (source={}, confidence={:.2})",
            ticket, snapshot.inference.source, snapshot.inference.confidence
        );
        println!(
            "Context stable for: {}s ({})",
            snapshot.stable_for_seconds, snapshot.sample.context_key
        );
    }
}

fn cmd_spy_pause(args: &[String]) {
    let Some(duration) = args.first().map(String::as_str) else {
        eprintln!("Usage: harvester-cli spy pause <duration>");
        std::process::exit(1);
    };
    let db = open_db_or_die();
    match pause::pause_for(&db, duration) {
        Ok(until) => println!("Spy paused until {}", until.to_rfc3339()),
        Err(err) => {
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
    }
}

fn cmd_spy_resume() {
    let db = open_db_or_die();
    if let Err(err) = pause::resume(&db) {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
    println!("Spy resumed");
}

fn cmd_spy_matches() {
    let db = open_db_or_die();
    let raw = match db.get_spy_state(STATE_LAST_MATCHES) {
        Ok(Some(raw)) => raw,
        Ok(None) => {
            println!("No match suggestions yet");
            return;
        }
        Err(err) => {
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
    };

    let candidates: Vec<spy::types::MatchCandidate> =
        serde_json::from_str(&raw).unwrap_or_default();
    if candidates.is_empty() {
        println!("No match suggestions yet");
        return;
    }

    for (idx, candidate) in candidates.iter().take(5).enumerate() {
        let project = if candidate.project_code.trim().is_empty() {
            &candidate.project_name
        } else {
            &candidate.project_code
        };
        println!(
            "{}. {} > {}  score={}  ({})",
            idx + 1,
            project,
            candidate.task_name,
            candidate.score,
            candidate.reasons.join(", ")
        );
    }
}

fn cmd_spy_explain() {
    let db = open_db_or_die();
    let Some(raw) = db.get_spy_state(STATE_RUNTIME).ok().flatten() else {
        println!("No runtime snapshot yet. Start `harvester-cli spy daemon` first.");
        return;
    };

    match serde_json::from_str::<serde_json::Value>(&raw)
        .and_then(|value| serde_json::to_string_pretty(&value))
    {
        Ok(pretty) => println!("{pretty}"),
        Err(_) => println!("{raw}"),
    }
}

fn cmd_spy_logs(args: &[String]) {
    let mut limit = 40usize;
    if let Some(first) = args.first() {
        if first == "--tail" {
            if let Some(value) = args.get(1)
                && let Ok(parsed) = value.parse::<usize>()
            {
                limit = parsed.max(1).min(500);
            }
        } else if let Ok(parsed) = first.parse::<usize>() {
            limit = parsed.max(1).min(500);
        }
    }

    let db = open_db_or_die();
    match db.get_recent_spy_events(limit) {
        Ok(events) if events.is_empty() => println!("No spy events yet"),
        Ok(events) => {
            for event in events.into_iter().rev() {
                println!("[{}] {} #{}", event.ts, event.kind, event.id);
                println!("  {}", event.payload_json);
            }
        }
        Err(err) => {
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
    }
}

fn cmd_spy_fix_note() {
    let svc = load_or_die();
    let Some(ticket) = spy::actions::inferred_ticket_from_runtime(&svc.db) else {
        eprintln!("No inferred ticket available in runtime snapshot.");
        std::process::exit(1);
    };

    match spy::actions::apply_ticket_to_running_note(&svc.db, &svc.client, &ticket) {
        Ok(msg) => println!("{msg}"),
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    }
}

fn cmd_spy_apply(args: &[String]) {
    let Some(raw_index) = args.first() else {
        eprintln!("Usage: harvester-cli spy apply <index>");
        std::process::exit(1);
    };
    let Ok(index) = raw_index.parse::<usize>() else {
        eprintln!("Invalid index `{raw_index}`. Expected 1..5");
        std::process::exit(1);
    };
    if index == 0 {
        eprintln!("Index is 1-based. Use 1 for first candidate.");
        std::process::exit(1);
    }

    let svc = load_or_die();
    let candidates = spy::actions::latest_candidates(&svc.db);
    if candidates.is_empty() {
        eprintln!("No candidate suggestions available yet.");
        std::process::exit(1);
    }

    let Some(candidate) = candidates.get(index - 1) else {
        eprintln!(
            "Candidate index {index} is out of range (1..{}).",
            candidates.len()
        );
        std::process::exit(1);
    };

    let ticket = spy::actions::load_last_mismatch_report(&svc.db)
        .and_then(|report| report.ticket_key)
        .or_else(|| spy::actions::inferred_ticket_from_runtime(&svc.db));

    match spy::actions::apply_candidate(&svc.db, &svc.client, candidate, ticket.as_deref()) {
        Ok(msg) => {
            spy::actions::learn_selected_candidate(&svc.db, candidate);
            println!("{msg}");
        }
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    }
}

fn cmd_spy_prompt() {
    match spy::launcher::launch_prompt_gui(true) {
        Ok(true) => {}
        Ok(false) => {
            eprintln!("Prompt window exited with non-zero status");
            std::process::exit(1);
        }
        Err(err) => {
            eprintln!("Failed to launch prompt GUI: {err}");
            std::process::exit(1);
        }
    }
}

fn cmd_spy_notify_test() {
    let report = MismatchReport {
        detected_at: Utc::now().to_rfc3339(),
        reason: "Test notification".to_string(),
        stable_for_seconds: 120,
        ticket_key: Some("TEST-123".to_string()),
        running_entry_id: None,
        running_label: None,
        note_contains_ticket: false,
        suggestions: vec![MatchCandidate {
            project_id: 0,
            task_id: 0,
            project_code: "DEMO".to_string(),
            project_name: "Demo Project".to_string(),
            client_name: "Internal".to_string(),
            task_name: "Testing".to_string(),
            score: 999,
            reasons: vec!["notify-test".to_string()],
        }],
    };

    if spy::notifier::notify_mismatch(&report) {
        println!("Notification sent");
    } else {
        eprintln!("Could not send notification (need dunstify or notify-send in session)");
        std::process::exit(1);
    }
}

fn cmd_spy_reset() {
    let db = open_db_or_die();
    match db.reset_spy_data() {
        Ok(()) => println!("Cleared all spy data (events, state, patterns, linear cache)"),
        Err(err) => {
            eprintln!("Failed to reset spy data: {err}");
            std::process::exit(1);
        }
    }
}

fn open_db_or_die() -> harvester::db::Db {
    service::open_db().unwrap_or_else(|| {
        eprintln!("Error: could not open database");
        std::process::exit(1);
    })
}

fn load_or_die() -> HarvestService {
    let config = credentials::load_config().unwrap_or_else(|e| {
        eprintln!("Error: {e}");
        std::process::exit(1);
    });
    let db = service::open_db().unwrap_or_else(|| {
        eprintln!("Error: could not open database");
        std::process::exit(1);
    });
    HarvestService::new(config, db)
}
