use crate::api::HarvestClient;
use crate::credentials;
use crate::db::Db;
use crate::format;
use crate::models::TimeEntry;
use crate::spy::hyprland;
use crate::spy::inference;
use crate::spy::launcher;
use crate::spy::linear;
use crate::spy::matcher;
use crate::spy::notifier;
use crate::spy::pause;
use crate::spy::tmux;
use crate::spy::types::{
    ActivitySample, FocusContext, MismatchReport, RuntimeSnapshot, SpyStateKey, TicketInference,
};
use crate::spy::{SpyError, SpyResult};
use crate::user_config::{self, SpyNotificationMode, SpySettings};
use chrono::{DateTime, Local, Utc};
use serde_json::json;
use std::time::{Duration, Instant};

fn to_json_or(val: &impl serde::Serialize, fallback: &str) -> String {
    serde_json::to_string(val).unwrap_or_else(|_| fallback.to_string())
}

const SPY_EVENT_RETENTION_HOURS: u64 = 48;
const SPY_PATTERN_RETENTION_DAYS: u64 = 30;

struct DaemonState {
    last_context_key: Option<String>,
    stable_since: Option<DateTime<Utc>>,
    sticky_ticket: Option<String>,
    sticky_until: Option<DateTime<Utc>>,
    last_sync: Instant,
    sync_interval: Duration,
    last_prune: Instant,
}

impl DaemonState {
    fn new(sync_seconds: u64) -> Self {
        Self {
            last_context_key: None,
            stable_since: None,
            sticky_ticket: None,
            sticky_until: None,
            last_sync: Instant::now() - Duration::from_secs(sync_seconds),
            sync_interval: Duration::from_secs(sync_seconds),
            last_prune: Instant::now(),
        }
    }
}

pub fn run_daemon() -> SpyResult<()> {
    let (spy_cfg, hints) = user_config::load_spy_settings()?;
    if !spy_cfg.enabled {
        println!("spy is disabled in config ([spy].enabled = false)");
        return Ok(());
    }

    let db = crate::service::open_db()
        .ok_or_else(|| SpyError::Message("could not open database".to_string()))?;
    let api = credentials::load_config()
        .ok()
        .map(|cfg| HarvestClient::new(&cfg));

    let mut state = DaemonState::new(spy_cfg.sync_seconds);
    loop {
        run_tick(&spy_cfg, &hints, &db, api.as_ref(), &mut state)?;
        std::thread::sleep(Duration::from_secs(spy_cfg.poll_seconds));
    }
}

fn run_tick(
    spy_cfg: &SpySettings,
    hints: &crate::user_config::SpyHints,
    db: &Db,
    api: Option<&HarvestClient>,
    state: &mut DaemonState,
) -> SpyResult<()> {
    let now = Utc::now();

    perform_housekeeping(spy_cfg, db, api, state);

    let paused = check_pause(db, now)?;

    let (sample, inference, stable_for_seconds) = observe_and_infer(spy_cfg, db, state, now);

    let running = db.get_running_entry().ok().flatten();

    detect_and_notify(
        spy_cfg,
        hints,
        db,
        &inference,
        &sample,
        running.as_ref(),
        stable_for_seconds,
        paused,
        now,
        state,
    );

    Ok(())
}

fn perform_housekeeping(
    spy_cfg: &SpySettings,
    db: &Db,
    api: Option<&HarvestClient>,
    state: &mut DaemonState,
) {
    if state.last_prune.elapsed() >= Duration::from_secs(spy_cfg.poll_seconds * 60) {
        let _ = db.prune_spy_events(SPY_EVENT_RETENTION_HOURS);
        let _ = db.prune_spy_patterns(SPY_PATTERN_RETENTION_DAYS);
        let _ = db.prune_spy_combo_patterns(SPY_PATTERN_RETENTION_DAYS);
        state.last_prune = Instant::now();
    }

    if let Some(client) = api
        && state.last_sync.elapsed() >= state.sync_interval
    {
        sync_today(client, db);
        state.last_sync = Instant::now();
    }
}

fn observe_and_infer(
    spy_cfg: &SpySettings,
    db: &Db,
    state: &mut DaemonState,
    now: DateTime<Utc>,
) -> (ActivitySample, TicketInference, i64) {
    let sample = collect_sample(now);

    if state.last_context_key.as_deref() != Some(sample.context_key.as_str()) {
        state.last_context_key = Some(sample.context_key.clone());
        state.stable_since = Some(now);
        let payload = to_json_or(
            &json!({
                "at": now.to_rfc3339(),
                "context_key": sample.context_key,
                "app_class": sample.focus.app_class,
                "app_title": sample.focus.app_title,
            }),
            "{}",
        );
        let _ = db.log_spy_event("context_changed", &payload);
    }

    let stable_for_seconds = state
        .stable_since
        .map(|start| now.signed_duration_since(start).num_seconds())
        .unwrap_or(0);

    let learned_ticket = db
        .best_ticket_for_pattern(&sample.context_key)
        .ok()
        .flatten();
    let mut inference = inference::infer_ticket(
        &sample,
        now,
        state.sticky_ticket.as_deref(),
        state.sticky_until,
        learned_ticket.as_deref(),
        spy_cfg.sticky_minutes as i64,
    );

    if let Some(ticket) = inference.ticket_key.clone() {
        if inference.source.starts_with("direct") {
            let _ = db.record_spy_pattern(&sample.context_key, &ticket);
        }

        state.sticky_ticket = Some(ticket.clone());
        state.sticky_until = inference
            .sticky_until
            .as_deref()
            .and_then(parse_rfc3339_utc);

        if let Some(info) =
            linear::enrich_ticket_with_linear(db, &ticket, spy_cfg.linear_cache_ttl_hours as i64)
        {
            if info.project_name.is_some() {
                inference.linear_project = info.project_name;
            }
            if info.title.is_some() {
                inference.linear_title = info.title;
            }
        }
    } else if state.sticky_until.is_some_and(|until| until <= now) {
        state.sticky_ticket = None;
        state.sticky_until = None;
    }

    (sample, inference, stable_for_seconds)
}

#[allow(clippy::too_many_arguments)]
fn detect_and_notify(
    spy_cfg: &SpySettings,
    hints: &crate::user_config::SpyHints,
    db: &Db,
    inference: &TicketInference,
    sample: &ActivitySample,
    running: Option<&TimeEntry>,
    stable_for_seconds: i64,
    paused: bool,
    now: DateTime<Utc>,
    state: &DaemonState,
) {
    // Each parameter represents a distinct aspect of daemon state (config, db, inference, activity, timers).
    let ignored = is_ignored_app(&sample.focus, &hints.ignored_apps);

    let mismatch = if paused || ignored {
        None
    } else {
        build_mismatch_report(
            db,
            inference,
            &sample.context_key,
            running,
            stable_for_seconds,
            now,
            spy_cfg.stable_seconds as i64,
            &hints.linear_project_map,
        )
    };

    let snapshot = RuntimeSnapshot {
        observed_at: now.to_rfc3339(),
        paused_until: pause::paused_until(db)
            .ok()
            .flatten()
            .map(|ts| ts.to_rfc3339()),
        stable_since: state.stable_since.map(|ts| ts.to_rfc3339()),
        stable_for_seconds,
        sample: sample.clone(),
        inference: inference.clone(),
        mismatch: mismatch.clone(),
    };

    let sample_payload = to_json_or(sample, "{}");
    let _ = db.log_spy_event("sample", &sample_payload);
    let _ = db.set_spy_state(SpyStateKey::Runtime, &to_json_or(&snapshot, "{}"));

    if let Some(report) = mismatch {
        let serialized = to_json_or(&report, "{}");
        let _ = db.log_spy_event("mismatch", &serialized);
        let _ = db.set_spy_state(SpyStateKey::LastMismatch, &serialized);
        let _ = db.set_spy_state(
            SpyStateKey::LastMatches,
            &to_json_or(&report.suggestions, "[]"),
        );

        if should_notify(db, spy_cfg.notify_cooldown_seconds as i64, now)
            && dispatch_notification(&spy_cfg.notification_mode, &report)
        {
            let _ = db.set_spy_state(SpyStateKey::LastNotifyAt, &now.to_rfc3339());
        }
    }
}

/// Returns `true` if currently paused (auto-resumes expired pauses).
fn check_pause(db: &Db, now: DateTime<Utc>) -> SpyResult<bool> {
    let mut paused_until = pause::paused_until(db)?;
    if paused_until.is_some_and(|until| until <= now) {
        pause::resume(db)?;
        paused_until = None;
    }
    Ok(paused_until.is_some_and(|until| until > now))
}

#[allow(clippy::too_many_arguments)]
fn build_mismatch_report(
    db: &Db,
    inference: &crate::spy::types::TicketInference,
    context_key: &str,
    running: Option<&TimeEntry>,
    stable_for_seconds: i64,
    now: DateTime<Utc>,
    stable_threshold: i64,
    linear_project_map: &[(String, String)],
) -> Option<MismatchReport> {
    // Each parameter is necessary: database, inference, timing, and matching logic.
    if stable_for_seconds < stable_threshold {
        return None;
    }

    let ticket = inference.ticket_key.clone()?;

    match running {
        None => Some(MismatchReport {
            detected_at: now.to_rfc3339(),
            reason: "No Harvest timer is running".to_string(),
            stable_for_seconds,
            ticket_key: Some(ticket),
            running_entry_id: None,
            running_label: None,
            note_contains_ticket: false,
            suggestions: matcher::top_candidates(db, inference, context_key, linear_project_map, 5),
        }),
        Some(entry) => {
            let note_has_ticket = entry.notes.to_uppercase().contains(&ticket.to_uppercase());
            if note_has_ticket {
                None
            } else {
                Some(MismatchReport {
                    detected_at: now.to_rfc3339(),
                    reason: format!("Running timer note is missing {ticket}"),
                    stable_for_seconds,
                    ticket_key: Some(ticket),
                    running_entry_id: Some(entry.id),
                    running_label: Some(format::format_time_entry_label(entry)),
                    note_contains_ticket: false,
                    suggestions: matcher::top_candidates(
                        db,
                        inference,
                        context_key,
                        linear_project_map,
                        5,
                    ),
                })
            }
        }
    }
}

fn should_notify(db: &Db, cooldown_seconds: i64, now: DateTime<Utc>) -> bool {
    let Ok(raw) = db.get_spy_state(SpyStateKey::LastNotifyAt) else {
        return true;
    };
    let Some(raw) = raw else {
        return true;
    };

    let Some(last) = parse_rfc3339_utc(&raw) else {
        return true;
    };

    now.signed_duration_since(last).num_seconds() >= cooldown_seconds
}

fn dispatch_notification(mode: &SpyNotificationMode, report: &MismatchReport) -> bool {
    match mode {
        SpyNotificationMode::Off => false,
        SpyNotificationMode::Passive => notifier::notify_mismatch(report),
        SpyNotificationMode::Prompt => launch_prompt_command(),
        SpyNotificationMode::Both => {
            let passive = notifier::notify_mismatch(report);
            let prompt = launch_prompt_command();
            passive || prompt
        }
    }
}

fn launch_prompt_command() -> bool {
    match launcher::launch_prompt_gui(false) {
        Ok(triggered) => triggered,
        Err(err) => {
            log::warn!("failed to launch spy prompt GUI: {err}");
            false
        }
    }
}

fn collect_sample(now: DateTime<Utc>) -> ActivitySample {
    let focus = hyprland::active_window().unwrap_or_else(|err| {
        log::warn!("failed to read active Hyprland window: {err}");
        FocusContext {
            source: "hyprland".to_string(),
            app_class: "unknown".to_string(),
            app_title: String::new(),
            initial_class: None,
            initial_title: None,
            workspace: None,
            pid: None,
        }
    });

    let tmux = if hyprland::is_terminal_app(&focus) {
        tmux::active_tmux_context()
    } else {
        None
    };

    let mut sample = ActivitySample {
        observed_at: now.to_rfc3339(),
        focus,
        tmux,
        context_key: String::new(),
    };
    sample.context_key = inference::normalize_context_key(&sample);
    sample
}

fn is_ignored_app(focus: &FocusContext, ignored_apps: &[String]) -> bool {
    if ignored_apps.is_empty() {
        return false;
    }
    let class = focus.app_class.to_lowercase();
    let title = focus.app_title.to_lowercase();
    ignored_apps
        .iter()
        .any(|needle| class.contains(needle) || title.contains(needle))
}

fn sync_today(client: &HarvestClient, db: &Db) {
    let today = Local::now().date_naive();
    if db.clear_running_flags().is_err() {
        return;
    }
    match client.fetch_time_entries(today, today) {
        Ok(entries) => {
            for entry in &entries {
                if let Err(err) = db.upsert_time_entry(entry) {
                    log::warn!("spy sync_today: failed to upsert entry {}: {err}", entry.id);
                }
            }
        }
        Err(err) => log::warn!("spy sync_today failed: {err}"),
    }
}

fn parse_rfc3339_utc(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .ok()
}
