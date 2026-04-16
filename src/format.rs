use crate::models::TimeEntry;
use chrono::{DateTime, Local, NaiveTime, Utc};

pub fn format_time_entry_label(entry: &TimeEntry) -> String {
    if entry.project_code.trim().is_empty() {
        format!("{} > {}", entry.project_name, entry.task_name)
    } else {
        format!("{} > {}", entry.project_code, entry.task_name)
    }
}

/// Compute the live-running hours for an entry.
///
/// Why: previously this took a `&str` and parsed it, silently returning `e.hours`
/// on parse failure. With chrono types we either have a `DateTime<Utc>` or we
/// don't — no parse step, no silent fallback.
pub fn live_hours(e: &TimeEntry) -> f64 {
    if e.is_running {
        if let Some(started) = e.timer_started_at {
            let secs = Local::now()
                .signed_duration_since(started)
                .num_seconds()
                .max(0);
            return secs as f64 / 3600.0;
        }
    }
    e.hours
}

/// Add `hours` (decimal) to `started` and return the resulting wall-clock time.
pub fn end_from_start(started: NaiveTime, hours: f64) -> NaiveTime {
    let total_mins = (hours * 60.0).round() as i64;
    let added_secs = total_mins * 60;
    let base_secs = started.signed_duration_since(NaiveTime::MIN).num_seconds();
    let wrapped = (base_secs + added_secs).rem_euclid(24 * 3600);
    NaiveTime::from_num_seconds_from_midnight_opt(wrapped as u32, 0)
        .unwrap_or(NaiveTime::MIN)
}

pub fn format_hours(hours: f64) -> String {
    let m = (hours * 60.0).round() as u32;
    format!("{}:{:02}", m / 60, m % 60)
}

/// Format the elapsed time since `timer_started_at` (or zero when not running).
pub fn format_elapsed(timer_started_at: Option<DateTime<Utc>>) -> String {
    let Some(started) = timer_started_at else {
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

/// Format a `NaiveTime` as "HH:MM" for display.
pub fn format_hm(t: NaiveTime) -> String {
    t.format("%H:%M").to_string()
}
