use chrono::Local;
use harvester::cli::load_service_or_exit;
use harvester::format::{end_from_start, format_elapsed, format_hours, format_time_entry_label, live_hours};
use harvester::fuzzy;
use harvester::models::TimeEntry;
use std::process::Command;

pub fn cmd_status() {
    let svc = load_service_or_exit();
    match svc.running_entry() {
        Ok(Some(e)) => {
            let elapsed = format_elapsed(&e.timer_started_at);
            println!("Running: {} > {} [{elapsed}]", e.project_code, e.task_name);
        }
        _ => println!("No timer running"),
    }
}

pub fn cmd_today() {
    let svc = load_service_or_exit();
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
                format!("{}-{}", truncate_chars(s, 5), truncate_chars(end, 5))
            }
            (Some(s), None) if !e.is_running && hours > 0.0 => {
                let end = end_from_start(s, hours);
                format!("{}-{}", truncate_chars(s, 5), end)
            }
            (Some(s), None) => format!("{}-..", truncate_chars(s, 5)),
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
    let svc = load_service_or_exit();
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
    let svc = load_service_or_exit();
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
    let svc = load_service_or_exit();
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
    let svc = load_service_or_exit();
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

/// Truncate `s` to at most `max_chars` Unicode scalar values.
/// Unlike byte-index slicing, this is safe for multi-byte UTF-8 strings.
fn truncate_chars(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

/// Escape a string for use inside an AppleScript double-quoted string literal.
///
/// We escape `\` and `"` (the characters that would break the literal), then
/// strip any ASCII control characters (U+0000–U+001F, U+007F).  Harvest
/// project/task names coming from the API are extremely unlikely to contain
/// control chars, so stripping is safer and simpler than building a full
/// `& return & tab &` concatenation chain.
fn escape_applescript(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_ascii_control())
        .fold(String::with_capacity(value.len()), |mut acc, c| {
            match c {
                '\\' => acc.push_str("\\\\"),
                '"' => acc.push_str("\\\""),
                _ => acc.push(c),
            }
            acc
        })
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

    // --- truncate_chars tests ---

    #[test]
    fn truncate_chars_ascii_longer_than_max() {
        assert_eq!(truncate_chars("09:00", 5), "09:00");
        assert_eq!(truncate_chars("09:00:00", 5), "09:00");
    }

    #[test]
    fn truncate_chars_shorter_than_max_returns_whole_string() {
        assert_eq!(truncate_chars("hi", 5), "hi");
        assert_eq!(truncate_chars("", 5), "");
    }

    #[test]
    fn truncate_chars_multibyte_utf8_boundary() {
        // Each of these chars is 2+ bytes in UTF-8.
        let s = "09:🕐0"; // byte-len > 5, char-len == 5
        assert_eq!(truncate_chars(s, 5), s); // exactly 5 chars → full string
        let s2 = "🕐🕑🕒🕓🕔extra";
        assert_eq!(truncate_chars(s2, 5), "🕐🕑🕒🕓🕔");
    }

    // --- escape_applescript tests ---

    #[test]
    fn escape_applescript_plain_string() {
        assert_eq!(escape_applescript("Hello World"), "Hello World");
    }

    #[test]
    fn escape_applescript_embedded_double_quote() {
        assert_eq!(escape_applescript(r#"say "hi""#), r#"say \"hi\""#);
    }

    #[test]
    fn escape_applescript_embedded_backslash() {
        assert_eq!(escape_applescript(r"a\b"), r"a\\b");
    }

    #[test]
    fn escape_applescript_newline_is_stripped() {
        assert_eq!(escape_applescript("line1\nline2"), "line1line2");
    }

    #[test]
    fn escape_applescript_tab_is_stripped() {
        assert_eq!(escape_applescript("a\tb"), "ab");
    }
}
