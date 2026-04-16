use crate::db::Db;
use crate::spy::types::SpyStateKey;
use crate::spy::{SpyError, SpyResult};
use chrono::{DateTime, Duration, Utc};

pub fn parse_duration_spec(input: &str) -> Option<Duration> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let (number, suffix) = trimmed
        .chars()
        .partition::<String, _>(|ch| ch.is_ascii_digit());
    if number.is_empty() || suffix.is_empty() {
        return None;
    }

    let value = number.parse::<i64>().ok()?;
    match suffix.as_str() {
        "s" => Some(Duration::seconds(value)),
        "m" => Some(Duration::minutes(value)),
        "h" => Some(Duration::hours(value)),
        "d" => Some(Duration::days(value)),
        _ => None,
    }
}

pub fn pause_for(db: &Db, duration_spec: &str) -> SpyResult<DateTime<Utc>> {
    let duration = parse_duration_spec(duration_spec).ok_or_else(|| {
        SpyError::Message("invalid duration. expected formats like 30m, 2h, 45s".to_string())
    })?;

    let until = Utc::now() + duration;
    db.set_spy_state(SpyStateKey::PausedUntil, &until.to_rfc3339())?;
    Ok(until)
}

pub fn resume(db: &Db) -> SpyResult<()> {
    db.delete_spy_state(SpyStateKey::PausedUntil)?;
    Ok(())
}

pub fn paused_until(db: &Db) -> SpyResult<Option<DateTime<Utc>>> {
    let Some(raw) = db.get_spy_state(SpyStateKey::PausedUntil)? else {
        return Ok(None);
    };

    let parsed = DateTime::parse_from_rfc3339(&raw)
        .map(|dt| dt.with_timezone(&Utc))
        .ok();
    Ok(parsed)
}

pub fn is_paused(db: &Db) -> SpyResult<bool> {
    Ok(paused_until(db)?.is_some_and(|until| until > Utc::now()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_duration_spec() {
        assert_eq!(parse_duration_spec("30m"), Some(Duration::minutes(30)));
        assert_eq!(parse_duration_spec("2h"), Some(Duration::hours(2)));
        assert_eq!(parse_duration_spec(""), None);
        assert_eq!(parse_duration_spec("10"), None);
        assert_eq!(parse_duration_spec("foo"), None);
    }
}
