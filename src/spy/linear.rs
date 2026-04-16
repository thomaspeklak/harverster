use crate::db::Db;
use crate::spy::types::LinearIssueInfo;
use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;
use serde_json::Value;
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

/// Top-level shape of `qwk linear fetch --format json` stdout.
///
/// `qwk` writes progress to stderr and emits a single JSON object to stdout.
/// Only the fields we actually use are declared here; unknown fields are
/// silently ignored by `#[serde(default)]` / `deny_unknown_fields` omission.
#[derive(Debug, Deserialize, Default)]
struct QwkFetchJson {
    /// Human-readable title of the issue.
    #[serde(default)]
    title: Option<String>,
    /// Project info – qwk may nest it as `{ "name": "…" }`.
    #[serde(default)]
    project: Option<Value>,
    /// Flat project-name alias some qwk versions emit.
    #[serde(rename = "projectName", default)]
    project_name_flat: Option<String>,
}

impl QwkFetchJson {
    fn project_name(&self) -> Option<String> {
        // Try nested project object first, then flat alias.
        self.project
            .as_ref()
            .and_then(|v| v.get("name").or_else(|| v.get("title")))
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .or_else(|| self.project_name_flat.clone())
    }
}

fn fetch_from_qwk(ticket_key: &str) -> Option<LinearIssueInfo> {
    let output = Command::new("qwk")
        .args(["linear", "fetch", ticket_key, "--format", "json"])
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
    parse_qwk_json(ticket_key, &stdout)
}

/// Parse the JSON object emitted by `qwk linear fetch --format json`.
///
/// Extracted as a pure function so it can be unit-tested without spawning a
/// real `qwk` process.
fn parse_qwk_json(ticket_key: &str, stdout: &str) -> Option<LinearIssueInfo> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        log::warn!("qwk linear fetch produced no stdout for {ticket_key}");
        return None;
    }

    let parsed: QwkFetchJson = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(err) => {
            log::warn!(
                "qwk linear fetch returned non-JSON for {ticket_key}: {err}. \
                 stdout was: {}",
                &trimmed[..trimmed.len().min(200)]
            );
            return None;
        }
    };

    Some(LinearIssueInfo {
        ticket_key: ticket_key.to_string(),
        title: parsed.title.clone(),
        project_name: parsed.project_name(),
        fetched_at: Utc::now().to_rfc3339(),
        payload_json: trimmed.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Full object with nested project field.
    #[test]
    fn parse_full_json_nested_project() {
        let json = r#"{
            "title": "Fix the thing",
            "project": { "name": "My Project", "id": "proj-1" },
            "identifier": "TICKET-123",
            "description": "Some description"
        }"#;
        let info = parse_qwk_json("TICKET-123", json).expect("should parse");
        assert_eq!(info.ticket_key, "TICKET-123");
        assert_eq!(info.title.as_deref(), Some("Fix the thing"));
        assert_eq!(info.project_name.as_deref(), Some("My Project"));
    }

    /// Project name via flat `projectName` alias.
    #[test]
    fn parse_json_flat_project_name() {
        let json = r#"{"title": "Do stuff", "projectName": "Flat Project"}"#;
        let info = parse_qwk_json("TICKET-456", json).expect("should parse");
        assert_eq!(info.project_name.as_deref(), Some("Flat Project"));
    }

    /// Project object uses `title` key instead of `name`.
    #[test]
    fn parse_json_project_title_key() {
        let json = r#"{"title": "Do other stuff", "project": {"title": "Title Project"}}"#;
        let info = parse_qwk_json("TICKET-789", json).expect("should parse");
        assert_eq!(info.project_name.as_deref(), Some("Title Project"));
    }

    /// Missing optional fields should not cause a parse failure.
    #[test]
    fn parse_json_minimal_fields() {
        let json = r#"{"identifier": "TICKET-001"}"#;
        let info = parse_qwk_json("TICKET-001", json).expect("should parse minimal JSON");
        assert!(info.title.is_none());
        assert!(info.project_name.is_none());
        assert_eq!(info.ticket_key, "TICKET-001");
    }

    /// Empty stdout should return None without panicking.
    #[test]
    fn parse_empty_stdout_returns_none() {
        assert!(parse_qwk_json("TICKET-000", "").is_none());
        assert!(parse_qwk_json("TICKET-000", "   \n  ").is_none());
    }

    /// Non-JSON stdout (e.g. an error message) should return None without panicking.
    #[test]
    fn parse_non_json_stdout_returns_none() {
        assert!(parse_qwk_json("TICKET-000", "error: authentication failed").is_none());
        assert!(parse_qwk_json("TICKET-000", "/some/path/to/dir").is_none());
    }

    /// Leading/trailing whitespace around JSON is tolerated.
    #[test]
    fn parse_json_with_surrounding_whitespace() {
        let json = "  \n  {\"title\": \"Trimmed\"}\n  ";
        let info = parse_qwk_json("TICKET-W", json).expect("should parse despite whitespace");
        assert_eq!(info.title.as_deref(), Some("Trimmed"));
    }

    /// `nested` project.name takes priority over flat projectName when both present.
    #[test]
    fn nested_project_name_takes_priority() {
        let json = r#"{"project": {"name": "Nested"}, "projectName": "Flat"}"#;
        let info = parse_qwk_json("TICKET-P", json).expect("should parse");
        assert_eq!(info.project_name.as_deref(), Some("Nested"));
    }
}
