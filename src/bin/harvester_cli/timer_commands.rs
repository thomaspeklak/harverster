use chrono::Local;
use harvester::credentials;
use harvester::format::{end_from_start, format_elapsed, format_hours, format_time_entry_label, live_hours};
use harvester::fuzzy;
use harvester::models::TimeEntry;
use harvester::service::{self, HarvestService};
use std::process::Command;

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

pub fn cmd_status() {
    let svc = load_or_die();
    match svc.running_entry() {
        Ok(Some(e)) => {
            let elapsed = format_elapsed(&e.timer_started_at);
            println!("Running: {} > {} [{elapsed}]", e.project_code, e.task_name);
        }
        _ => println!("No timer running"),
    }
}

pub fn cmd_today() {
    let svc = load_or_die();
    let today = Local::now().format("%Y-%m-%d").to_string();
    let entries = svc.today_entries(&today).unwrap_or_default();

    if entries.is_empty() {
        println!("No entries today");
        return;
    }

    let mut total = 0.0;
    for e in &entries {
        let hours = live_hours(e);
        let time_range = match (&e.started_time, &e.ended_time) {
            (Some(s), Some(end)) => {
                format!("{}-{}", &s[..5.min(s.len())], &end[..5.min(end.len())])
            }
            (Some(s), None) if !e.is_running && hours > 0.0 => {
                let end = end_from_start(s, hours);
                format!("{}-{}", &s[..5.min(s.len())], end)
            }
            (Some(s), None) => format!("{}-..", &s[..5.min(s.len())]),
            _ => "     ".to_string(),
        };
        let running = if e.is_running { " *" } else { "" };
        println!(
            "  {time_range}  {:>5}  {} > {}{}",
            format_hours(hours),
            e.project_code,
            e.task_name,
            running
        );
        total += hours;
    }
    println!("  Total: {}", format_hours(total));
}

pub fn cmd_start(query_parts: &[String]) {
    let svc = load_or_die();
    let query = query_parts.join(" ");

    if query.is_empty() {
        eprintln!("Usage: harvester-cli start <search query>");
        std::process::exit(1);
    }

    let combos = svc.all_combos().unwrap_or_default();
    let ranked = fuzzy::rank_combos(&combos, &query, 5);

    if ranked.is_empty() {
        eprintln!("No matching project/task for: {query}");
        std::process::exit(1);
    }

    let best = &combos[ranked[0].index];
    let today = Local::now().format("%Y-%m-%d").to_string();

    match svc.start_timer(best.project_id, best.task_id, &today, "") {
        Ok(_entry) => {
            println!("Started: {} > {}", best.project_code, best.task_name);
        }
        Err(e) => {
            eprintln!("Error creating time entry: {e}");
            std::process::exit(1);
        }
    }
}

pub fn cmd_stop() {
    let svc = load_or_die();
    match svc.running_entry() {
        Ok(Some(e)) => {
            let today = Local::now().format("%Y-%m-%d").to_string();
            match svc.stop_timer(e.id) {
                Ok(()) => {
                    let _ = svc.sync_today(&today);
                    println!("Stopped: {} > {}", e.project_code, e.task_name);
                }
                Err(err) => {
                    eprintln!("Error stopping timer: {err}");
                    std::process::exit(1);
                }
            }
        }
        _ => println!("No timer running"),
    }
}

pub fn cmd_sync() {
    let svc = load_or_die();
    let today = Local::now().format("%Y-%m-%d").to_string();
    let thirty_ago = (Local::now() - chrono::Duration::days(30))
        .format("%Y-%m-%d")
        .to_string();

    print!("Syncing projects and time entries... ");
    match svc.sync_full(&thirty_ago, &today) {
        Ok(()) => println!("ok"),
        Err(e) => println!("error: {e}"),
    }
}

pub fn cmd_resume_last() {
    let svc = load_or_die();
    let running_id = svc.running_entry().ok().flatten().map(|e| e.id);
    let recent = svc.recent_entries(20).unwrap_or_default();
    let Some(target) = select_resume_target(recent, running_id) else {
        if running_id.is_some() {
            eprintln!("No previous task found before the running timer");
        } else {
            eprintln!("No previous task to resume. Start or sync an entry first.");
        }
        std::process::exit(1);
    };

    let today = Local::now().format("%Y-%m-%d").to_string();

    match svc.start_timer(target.project_id, target.task_id, &today, "") {
        Ok(_entry) => {
            notify_previous_task(&target);
            println!("Resumed: {}", format_time_entry_label(&target));
        }
        Err(err) => {
            eprintln!("Error resuming previous task: {err}");
            std::process::exit(1);
        }
    }
}

pub fn select_resume_target(
    recent_entries: Vec<TimeEntry>,
    running_id: Option<i64>,
) -> Option<TimeEntry> {
    match running_id {
        Some(id) => recent_entries.into_iter().find(|entry| entry.id != id),
        None => recent_entries.into_iter().next(),
    }
}

pub fn notify_previous_task(entry: &TimeEntry) {
    let label = format_time_entry_label(entry);
    let body = format!("Previous task: {label}");

    if cfg!(target_os = "linux") {
        let _ = Command::new("notify-send")
            .arg("Harvester")
            .arg(&body)
            .status();
    } else if cfg!(target_os = "macos") {
        let script = format!(
            "display notification \"{}\" with title \"Harvester\"",
            escape_applescript(&body),
        );
        let _ = Command::new("osascript").args(["-e", &script]).status();
    }
}

fn escape_applescript(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(id: i64, project_code: &str, task_name: &str) -> TimeEntry {
        TimeEntry {
            id,
            project_id: 1,
            task_id: 1,
            spent_date: "2026-04-15".into(),
            started_time: Some("09:00".into()),
            ended_time: Some("10:00".into()),
            hours: 1.0,
            notes: String::new(),
            is_running: false,
            timer_started_at: None,
            project_code: project_code.into(),
            project_name: "Project".into(),
            client_name: "Client".into(),
            task_name: task_name.into(),
        }
    }

    #[test]
    fn resume_last_uses_last_entry_when_nothing_running() {
        let recent = vec![
            make_entry(5, "ACME", "Build"),
            make_entry(4, "BETA", "Review"),
        ];
        let chosen = select_resume_target(recent, None).unwrap();
        assert_eq!(chosen.id, 5);
    }

    #[test]
    fn resume_last_uses_entry_before_running_one() {
        let recent = vec![
            make_entry(5, "ACME", "Build"),
            make_entry(4, "BETA", "Review"),
        ];
        let chosen = select_resume_target(recent, Some(5)).unwrap();
        assert_eq!(chosen.id, 4);
    }
}
