use crate::spy::types::{ActivitySample, TicketInference};
use chrono::{DateTime, Duration, Utc};
use regex::Regex;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::OnceLock;

fn ticket_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\b([A-Z][A-Z0-9]{1,9}-\d{1,6})\b").unwrap())
}

fn number_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b\d+\b").unwrap())
}

fn whitespace_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
}

fn is_terminal_focus(app_class: &str) -> bool {
    let class = app_class.to_lowercase();
    [
        "kitty",
        "alacritty",
        "wezterm",
        "foot",
        "gnome-terminal",
        "tmux",
    ]
    .iter()
    .any(|needle| class.contains(needle))
}

fn ticket_fingerprint(value: &str) -> String {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

pub fn extract_ticket_keys(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for cap in ticket_regex().captures_iter(text) {
        if let Some(full) = cap.get(1) {
            let key = full.as_str().to_uppercase();
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    keys
}

pub fn normalize_context_key(sample: &ActivitySample) -> String {
    let mut parts = vec![sample.focus.app_class.clone()];

    if let Some(workspace) = &sample.focus.workspace {
        parts.push(workspace.clone());
    }

    if is_terminal_focus(&sample.focus.app_class) {
        if let Some(tmux) = &sample.tmux {
            // Keep stability on session/window level; pane-level command/title tends to be noisy.
            parts.push(tmux.session.clone());
            parts.push(tmux.window.clone());

            // If path explicitly encodes a ticket, include it so switching between
            // different ticket roots can still re-evaluate context.
            if let Some(path_ticket) = extract_ticket_keys(&tmux.pane_path).first() {
                parts.push(format!("ticket_hint_{}", ticket_fingerprint(path_ticket)));
            }
        } else {
            parts.push(sample.focus.app_title.clone());
        }
    } else {
        parts.push(sample.focus.app_title.clone());
        parts.push(sample.focus.initial_title.clone().unwrap_or_default());
    }

    let lower = parts.join(" ").to_lowercase();
    let ticket_sanitized = ticket_regex().replace_all(&lower, "<ticket>");
    let nums_sanitized = number_regex().replace_all(&ticket_sanitized, "<n>");
    let compact = whitespace_regex().replace_all(nums_sanitized.trim(), " ");
    compact.chars().take(180).collect()
}

pub fn infer_ticket(
    sample: &ActivitySample,
    now: DateTime<Utc>,
    sticky_ticket: Option<&str>,
    sticky_until: Option<DateTime<Utc>>,
    learned_ticket: Option<&str>,
    sticky_minutes: i64,
) -> TicketInference {
    let mut sources: Vec<(&str, String)> = vec![
        ("focus_title", sample.focus.app_title.clone()),
        (
            "focus_initial_title",
            sample.focus.initial_title.clone().unwrap_or_default(),
        ),
    ];

    if let Some(tmux) = &sample.tmux {
        sources.push(("tmux_session", tmux.session.clone()));
        sources.push(("tmux_window", tmux.window.clone()));
        sources.push(("tmux_pane_title", tmux.pane_title.clone()));
        sources.push(("tmux_command", tmux.pane_command.clone()));
        sources.push(("tmux_path", tmux.pane_path.clone()));
    }

    for (source, text) in &sources {
        let keys = extract_ticket_keys(text);
        if let Some(ticket) = keys.first() {
            return TicketInference {
                ticket_key: Some(ticket.clone()),
                source: format!("direct:{source}"),
                confidence: 0.95,
                evidence: vec![text.clone()],
                sticky_until: Some((now + Duration::minutes(sticky_minutes)).to_rfc3339()),
                linear_project: None,
                linear_title: None,
            };
        }
    }

    if let Some(ticket) = learned_ticket {
        return TicketInference {
            ticket_key: Some(ticket.to_string()),
            source: "learned-pattern".to_string(),
            confidence: 0.65,
            evidence: vec![sample.context_key.clone()],
            sticky_until: Some((now + Duration::minutes(sticky_minutes)).to_rfc3339()),
            linear_project: None,
            linear_title: None,
        };
    }

    if let (Some(ticket), Some(until)) = (sticky_ticket, sticky_until)
        && until > now
    {
        return TicketInference {
            ticket_key: Some(ticket.to_string()),
            source: "sticky".to_string(),
            confidence: 0.55,
            evidence: vec!["ticket continuity".to_string()],
            sticky_until: Some(until.to_rfc3339()),
            linear_project: None,
            linear_title: None,
        };
    }

    TicketInference {
        ticket_key: None,
        source: "none".to_string(),
        confidence: 0.0,
        evidence: vec![],
        sticky_until: None,
        linear_project: None,
        linear_title: None,
    }
}

pub fn ticket_prefix(ticket_key: &str) -> &str {
    ticket_key.split('-').next().unwrap_or(ticket_key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spy::types::{ActivitySample, FocusContext, TmuxContext};

    #[test]
    fn extracts_ticket_key() {
        let keys = extract_ticket_keys("Working on ENG-123 in Linear");
        assert_eq!(keys, vec!["ENG-123"]);
    }

    #[test]
    fn normalize_context_hides_ticket_and_numbers() {
        let sample = ActivitySample {
            observed_at: "2026-04-15T19:00:00Z".to_string(),
            focus: FocusContext {
                source: "hyprland".into(),
                app_class: "kitty".into(),
                app_title: "ENG-234 fix parser in pane 9".into(),
                initial_class: None,
                initial_title: None,
                workspace: None,
                pid: None,
            },
            tmux: None,
            context_key: String::new(),
        };
        let key = normalize_context_key(&sample);
        assert!(key.contains("<ticket>"));
        assert!(key.contains("<n>"));
    }

    #[test]
    fn tmux_pane_switch_keeps_stable_key_when_session_window_same() {
        let focus = FocusContext {
            source: "hyprland".into(),
            app_class: "kitty".into(),
            app_title: "kitty".into(),
            initial_class: None,
            initial_title: None,
            workspace: Some("1".into()),
            pid: None,
        };

        let left = ActivitySample {
            observed_at: "2026-04-15T19:00:00Z".to_string(),
            focus: focus.clone(),
            tmux: Some(TmuxContext {
                session: "work".into(),
                window: "feat".into(),
                pane_title: "nvim src/lib.rs".into(),
                pane_command: "nvim".into(),
                pane_path: "/home/dev/code/harvester".into(),
            }),
            context_key: String::new(),
        };

        let right = ActivitySample {
            observed_at: "2026-04-15T19:00:02Z".to_string(),
            focus,
            tmux: Some(TmuxContext {
                session: "work".into(),
                window: "feat".into(),
                pane_title: "cargo test".into(),
                pane_command: "bash".into(),
                pane_path: "/home/dev/code/harvester/src".into(),
            }),
            context_key: String::new(),
        };

        assert_eq!(normalize_context_key(&left), normalize_context_key(&right));
    }

    #[test]
    fn tmux_ticket_in_path_changes_stable_key() {
        let focus = FocusContext {
            source: "hyprland".into(),
            app_class: "kitty".into(),
            app_title: "kitty".into(),
            initial_class: None,
            initial_title: None,
            workspace: Some("1".into()),
            pid: None,
        };

        let a = ActivitySample {
            observed_at: "2026-04-15T19:00:00Z".to_string(),
            focus: focus.clone(),
            tmux: Some(TmuxContext {
                session: "work".into(),
                window: "feat".into(),
                pane_title: String::new(),
                pane_command: String::new(),
                pane_path: "/home/dev/tickets/ENG-101".into(),
            }),
            context_key: String::new(),
        };

        let b = ActivitySample {
            observed_at: "2026-04-15T19:00:00Z".to_string(),
            focus,
            tmux: Some(TmuxContext {
                session: "work".into(),
                window: "feat".into(),
                pane_title: String::new(),
                pane_command: String::new(),
                pane_path: "/home/dev/tickets/ENG-202".into(),
            }),
            context_key: String::new(),
        };

        assert_ne!(normalize_context_key(&a), normalize_context_key(&b));
    }
}
