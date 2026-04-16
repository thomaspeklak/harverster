use crate::spy::types::{MatchCandidate, MismatchReport};
use std::process::Command;

pub fn notify_mismatch(report: &MismatchReport) -> bool {
    let title = "Harvester spy";
    let body = build_body(report);

    if send_with("dunstify", title, &body) {
        return true;
    }
    send_with("notify-send", title, &body)
}

fn send_with(bin: &str, title: &str, body: &str) -> bool {
    let output = Command::new(bin)
        .args(["-u", "low", "-a", "harvester", title, body])
        .output();

    matches!(output, Ok(out) if out.status.success())
}

fn build_body(report: &MismatchReport) -> String {
    let mut lines = Vec::new();
    if let Some(ticket) = &report.ticket_key {
        lines.push(format!("{ticket}: {}", report.reason));
    } else {
        lines.push(report.reason.clone());
    }

    if !report.suggestions.is_empty() {
        let top = summarize_suggestions(&report.suggestions);
        lines.push(format!("Try: {top}"));
    }

    lines.push("Run `harvester-cli spy prompt` for interactive actions.".to_string());
    lines.join("\n")
}

fn summarize_suggestions(suggestions: &[MatchCandidate]) -> String {
    suggestions
        .iter()
        .take(3)
        .map(format_candidate)
        .collect::<Vec<_>>()
        .join(" | ")
}

fn format_candidate(candidate: &MatchCandidate) -> String {
    if candidate.project_code.trim().is_empty() {
        format!("{} > {}", candidate.project_name, candidate.task_name)
    } else {
        format!("{} > {}", candidate.project_code, candidate.task_name)
    }
}
