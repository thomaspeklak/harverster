use chrono::Local;
use harvester::api::HarvestClient;
use harvester::credentials;
use harvester::db::Db;
use harvester::fuzzy;
use harvester::models::TimeEntry;
use harvester::user_config::{self, InitConfigStatus};
use std::env;
use std::process::Command;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("harvester=info"))
        .init();
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("help");

    match cmd {
        "status" => cmd_status(),
        "today" => cmd_today(),
        "start" => cmd_start(&args[2..]),
        "stop" => cmd_stop(),
        "resume-last" => cmd_resume_last(),
        "sync" => cmd_sync(),
        "setup" => cmd_setup(),
        "config" => cmd_config(&args[2..]),
        _ => print_help(),
    }
}

fn print_help() {
    eprintln!(
        "harvester-cli - Harvest time tracking CLI

Usage: harvester-cli <command> [args]

Commands:
  status       Show running timer
  today        Show today's entries
  start        Start a timer (fuzzy match: harvester-cli start <query>)
  stop         Stop the running timer
  resume-last  Resume last task (or previous if one is running)
  sync         Sync projects and time entries from Harvest
  setup        Store credentials in OS keychain
  config       Manage user config (subcommands: init, path)"
    );
}

fn cmd_config(args: &[String]) {
    let sub = args.first().map(String::as_str).unwrap_or("help");
    match sub {
        "init" => cmd_config_init(),
        "path" => cmd_config_path(),
        _ => print_config_help(),
    }
}

fn print_config_help() {
    eprintln!(
        "harvester-cli config

Usage:
  harvester-cli config init    Create default config.toml in user config dir
  harvester-cli config path    Print config file path"
    );
}

fn cmd_config_init() {
    match user_config::init_user_config() {
        Ok(InitConfigStatus::Created(path)) => {
            println!("Created config file: {}", path.display());
            println!("Edit [theme] values and restart harvester.");
        }
        Ok(InitConfigStatus::AlreadyExists(path)) => {
            println!("Config file already exists: {}", path.display());
        }
        Err(err) => {
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
    }
}

fn cmd_config_path() {
    match user_config::config_path() {
        Ok(path) => println!("{}", path.display()),
        Err(err) => {
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
    }
}

fn load_or_die() -> (Db, HarvestClient) {
    let config = credentials::load_config().unwrap_or_else(|e| {
        eprintln!("Error: {e}");
        std::process::exit(1);
    });
    let db = open_db().unwrap_or_else(|| {
        eprintln!("Error: could not open database");
        std::process::exit(1);
    });
    let client = HarvestClient::new(&config);
    (db, client)
}

fn cmd_status() {
    let (db, _) = load_or_die();
    match db.get_running_entry() {
        Ok(Some(e)) => {
            let elapsed = format_elapsed(&e.timer_started_at);
            println!("Running: {} > {} [{elapsed}]", e.project_code, e.task_name);
        }
        _ => println!("No timer running"),
    }
}

fn cmd_today() {
    let (db, _) = load_or_die();
    let today = Local::now().format("%Y-%m-%d").to_string();
    let entries = db.get_today_entries(&today).unwrap_or_default();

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

fn cmd_start(query_parts: &[String]) {
    let (db, client) = load_or_die();
    let query = query_parts.join(" ");

    if query.is_empty() {
        eprintln!("Usage: harvester-cli start <search query>");
        std::process::exit(1);
    }

    let combos = db.get_all_combos().unwrap_or_default();
    let ranked = fuzzy::rank_combos(&combos, &query, 5);

    if ranked.is_empty() {
        eprintln!("No matching project/task for: {query}");
        std::process::exit(1);
    }

    let best = &combos[ranked[0].index];
    let today = Local::now().format("%Y-%m-%d").to_string();
    let now = Local::now().format("%H:%M").to_string();

    match client.create_time_entry(best.project_id, best.task_id, &today, Some(&now), "") {
        Ok(entry) => {
            let _ = db.upsert_time_entry(&entry);
            println!("Started: {} > {}", best.project_code, best.task_name);
        }
        Err(e) => {
            eprintln!("Error creating time entry: {e}");
            std::process::exit(1);
        }
    }
}

fn cmd_resume_last() {
    let (db, client) = load_or_die();
    let running_id = db.get_running_entry().ok().flatten().map(|e| e.id);
    let recent = db.get_recent_entries(20).unwrap_or_default();
    let Some(target) = select_resume_target(recent, running_id) else {
        if running_id.is_some() {
            eprintln!("No previous task found before the running timer");
        } else {
            eprintln!("No previous task to resume. Start or sync an entry first.");
        }
        std::process::exit(1);
    };

    let today = Local::now().format("%Y-%m-%d").to_string();
    let now = Local::now().format("%H:%M").to_string();

    match client.create_time_entry(target.project_id, target.task_id, &today, Some(&now), "") {
        Ok(entry) => {
            let _ = db.upsert_time_entry(&entry);
            notify_previous_task(&target);
            println!("Resumed: {}", format_task_label(&target));
        }
        Err(err) => {
            eprintln!("Error resuming previous task: {err}");
            std::process::exit(1);
        }
    }
}

fn cmd_stop() {
    let (db, client) = load_or_die();
    match db.get_running_entry() {
        Ok(Some(e)) => match client.stop_time_entry(e.id) {
            Ok(()) => {
                let today = Local::now().format("%Y-%m-%d").to_string();
                let _ = client.sync_time_entries(&db, &today, &today);
                println!("Stopped: {} > {}", e.project_code, e.task_name);
            }
            Err(err) => {
                eprintln!("Error stopping timer: {err}");
                std::process::exit(1);
            }
        },
        _ => println!("No timer running"),
    }
}

fn cmd_sync() {
    let (db, client) = load_or_die();
    let today = Local::now().format("%Y-%m-%d").to_string();
    let thirty_ago = (Local::now() - chrono::Duration::days(30))
        .format("%Y-%m-%d")
        .to_string();

    print!("Syncing projects... ");
    match client.sync_project_assignments(&db) {
        Ok(()) => println!("ok"),
        Err(e) => println!("error: {e}"),
    }

    let _ = db.clear_running_flags();
    print!("Syncing time entries... ");
    match client.sync_time_entries(&db, &thirty_ago, &today) {
        Ok(()) => println!("ok"),
        Err(e) => println!("error: {e}"),
    }
}

fn cmd_setup() {
    use harvester::models::Config;
    use std::io::{self, Write};

    print!("Harvest PAT: ");
    io::stdout().flush().unwrap();
    let mut pat = String::new();
    io::stdin().read_line(&mut pat).unwrap();
    let pat = pat.trim().to_string();

    print!("Harvest Account ID: ");
    io::stdout().flush().unwrap();
    let mut account_id = String::new();
    io::stdin().read_line(&mut account_id).unwrap();
    let account_id = account_id.trim().to_string();

    print!("Verifying credentials... ");
    io::stdout().flush().unwrap();
    let client = HarvestClient::new(&Config {
        pat: pat.clone(),
        account_id: account_id.clone(),
        ..Config::default()
    });
    match client.get_me() {
        Ok(user) => println!("ok ({} {})", user.first_name, user.last_name),
        Err(e) => {
            eprintln!("failed: {e}");
            eprintln!("Credentials NOT stored.");
            std::process::exit(1);
        }
    }

    match credentials::store_credentials(&pat, &account_id) {
        Ok(()) => println!("Credentials stored in OS keychain"),
        Err(e) => eprintln!("Error: {e}"),
    }
}

fn open_db() -> Option<Db> {
    let data_dir = dirs::data_dir()?;
    let dir = data_dir.join("harvester");
    std::fs::create_dir_all(&dir).ok()?;
    Db::open(&dir.join("harvester.db")).ok()
}

fn live_hours(e: &harvester::models::TimeEntry) -> f64 {
    if e.is_running
        && let Some(ts) = &e.timer_started_at
        && let Ok(started) = chrono::DateTime::parse_from_rfc3339(ts)
    {
        let secs = Local::now()
            .signed_duration_since(started)
            .num_seconds()
            .max(0);
        return secs as f64 / 3600.0;
    }
    e.hours
}

fn select_resume_target(
    recent_entries: Vec<TimeEntry>,
    running_id: Option<i64>,
) -> Option<TimeEntry> {
    match running_id {
        Some(id) => recent_entries.into_iter().find(|entry| entry.id != id),
        None => recent_entries.into_iter().next(),
    }
}

fn notify_previous_task(entry: &TimeEntry) {
    let label = format_task_label(entry);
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

fn format_task_label(entry: &TimeEntry) -> String {
    if entry.project_code.trim().is_empty() {
        format!("{} > {}", entry.project_name, entry.task_name)
    } else {
        format!("{} > {}", entry.project_code, entry.task_name)
    }
}

fn end_from_start(started: &str, hours: f64) -> String {
    let s = &started[..5.min(started.len())];
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() >= 2
        && let (Ok(h), Ok(m)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>())
    {
        let total_mins = h * 60 + m + (hours * 60.0).round() as u32;
        return format!("{:02}:{:02}", (total_mins / 60) % 24, total_mins % 60);
    }
    s.to_string()
}

fn format_elapsed(timer_started_at: &Option<String>) -> String {
    let Some(ts) = timer_started_at else {
        return "00:00:00".to_string();
    };
    let Ok(started) = chrono::DateTime::parse_from_rfc3339(ts) else {
        return "00:00:00".to_string();
    };
    let secs = Local::now()
        .signed_duration_since(started)
        .num_seconds()
        .max(0);
    format!(
        "{:02}:{:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

fn format_hours(hours: f64) -> String {
    let total_mins = (hours * 60.0).round() as u32;
    format!("{}:{:02}", total_mins / 60, total_mins % 60)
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
