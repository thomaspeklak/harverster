use crate::db::Db;
use crate::spy::types::LinearIssueInfo;
use chrono::{DateTime, Duration, Utc};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn enrich_ticket_with_linear(
    db: &Db,
    ticket_key: &str,
    cache_ttl_hours: i64,
) -> Option<LinearIssueInfo> {
    if let Ok(Some(cached)) = db.get_linear_issue_cache(ticket_key)
        && !is_stale(&cached.fetched_at, cache_ttl_hours)
    {
        return Some(cached);
    }

    let fetched = fetch_from_qwk(ticket_key)?;
    if let Err(err) = db.upsert_linear_issue_cache(&fetched) {
        log::warn!("failed to cache linear issue {ticket_key}: {err}");
    }
    Some(fetched)
}

fn is_stale(fetched_at: &str, cache_ttl_hours: i64) -> bool {
    if let Ok(at) = DateTime::parse_from_rfc3339(fetched_at) {
        let age = Utc::now().signed_duration_since(at.with_timezone(&Utc));
        return age > Duration::hours(cache_ttl_hours.max(1));
    }
    true
}

fn fetch_from_qwk(ticket_key: &str) -> Option<LinearIssueInfo> {
    let output = Command::new("qwk")
        .args(["linear", "fetch", ticket_key, "--format", "path"])
        .output()
        .ok()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        log::warn!(
            "qwk linear fetch failed for {ticket_key}: {}",
            stderr.trim()
        );
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let base_path = detect_output_path(&stdout)?;
    let issue_json_path = base_path.join("issue.json");
    if !issue_json_path.exists() {
        log::warn!(
            "qwk output for {ticket_key} did not contain issue.json at {}",
            issue_json_path.display()
        );
        return None;
    }

    let raw = fs::read_to_string(&issue_json_path).ok()?;
    let payload: Value = serde_json::from_str(&raw).ok()?;
    let title = payload
        .get("title")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let project = payload.get("project");
    let project_name = project
        .and_then(|v| v.get("name").or_else(|| v.get("title")))
        .and_then(Value::as_str)
        .or_else(|| payload.get("projectName").and_then(Value::as_str))
        .map(ToString::to_string);

    Some(LinearIssueInfo {
        ticket_key: ticket_key.to_string(),
        title,
        project_name,
        fetched_at: Utc::now().to_rfc3339(),
        payload_json: raw,
    })
}

fn detect_output_path(stdout: &str) -> Option<PathBuf> {
    for line in stdout.lines().rev() {
        let trimmed = line.trim();
        if !trimmed.starts_with('/') {
            continue;
        }
        let candidate = Path::new(trimmed);
        if candidate.is_dir() {
            return Some(candidate.to_path_buf());
        }
    }
    log::warn!("qwk: no valid output directory found in stdout:\n{}", stdout.trim());
    None
}
