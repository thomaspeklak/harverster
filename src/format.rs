use crate::models::TimeEntry;
use chrono::Local;

pub fn format_time_entry_label(entry: &TimeEntry) -> String {
    if entry.project_code.trim().is_empty() {
        format!("{} > {}", entry.project_name, entry.task_name)
    } else {
        format!("{} > {}", entry.project_code, entry.task_name)
    }
}

pub fn live_hours(e: &TimeEntry) -> f64 {
    if e.is_running {
        if let Some(ts) = &e.timer_started_at {
            if let Ok(started) = chrono::DateTime::parse_from_rfc3339(ts) {
                let secs = Local::now()
                    .signed_duration_since(started)
                    .num_seconds()
                    .max(0);
                return secs as f64 / 3600.0;
            }
        }
    }
    e.hours
}

pub fn end_from_start(started: &str, hours: f64) -> String {
    let s = &started[..5.min(started.len())];
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() >= 2 {
        if let (Ok(h), Ok(m)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
            let total_mins = h * 60 + m + (hours * 60.0).round() as u32;
            return format!("{:02}:{:02}", (total_mins / 60) % 24, total_mins % 60);
        }
    }
    s.to_string()
}

pub fn format_hours(hours: f64) -> String {
    let m = (hours * 60.0).round() as u32;
    format!("{}:{:02}", m / 60, m % 60)
}

pub fn format_elapsed(timer_started_at: &Option<String>) -> String {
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
