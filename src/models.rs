use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct Project {
    pub id: i64,
    pub client_id: i64,
    pub client_name: String,
    pub name: String,
    pub code: String,
    pub is_active: bool,
    pub is_billable: bool,
}

#[derive(Debug, Clone)]
pub struct Task {
    pub id: i64,
    pub project_id: i64,
    pub name: String,
    pub is_billable: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone)]
pub struct TimeEntry {
    pub id: i64,
    pub project_id: i64,
    pub task_id: i64,
    pub spent_date: NaiveDate,
    pub started_time: Option<NaiveTime>,
    pub ended_time: Option<NaiveTime>,
    pub hours: f64,
    pub notes: String,
    pub is_running: bool,
    pub timer_started_at: Option<DateTime<Utc>>,
    // denormalized for display
    pub project_code: String,
    pub project_name: String,
    pub client_name: String,
    pub task_name: String,
}

/// A project+task combination ranked by usage frequency and recency.
#[derive(Debug, Clone)]
pub struct RankedCombo {
    pub project_id: i64,
    pub task_id: i64,
    pub project_code: String,
    pub project_name: String,
    pub client_name: String,
    pub task_name: String,
    pub is_billable: bool,
    pub use_count: i64,
    /// `None` when the combo has never been used (active-but-untouched assignment).
    pub last_used: Option<NaiveDate>,
    /// Sum of `exp(-age_days / 7)` over every time entry for this combo.
    /// 0.0 for never-used combos.
    pub recency_score: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct User {
    pub id: i64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub timezone: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub pat: String,
    pub account_id: String,
    pub base_url: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pat: String::new(),
            account_id: String::new(),
            base_url: "https://api.harvestapp.com/v2".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpyEvent {
    pub id: i64,
    pub ts: DateTime<Utc>,
    pub kind: String,
    pub payload_json: String,
}

/// Serde adapter for Harvest's "HH:MM" time-of-day wire format.
///
/// Why: chrono's default `NaiveTime` serde requires "HH:MM:SS" (or with fractional
/// seconds), but Harvest sends/accepts "HH:MM". This module accepts either form on
/// deserialize and always serializes as "HH:MM" so requests sent back to Harvest
/// round-trip cleanly.
pub mod harvest_time_format {
    use chrono::NaiveTime;
    use serde::{Deserialize, Deserializer, Serializer};

    const SHORT: &str = "%H:%M";
    const LONG: &str = "%H:%M:%S";

    pub fn serialize<S: Serializer>(time: &NaiveTime, ser: S) -> Result<S::Ok, S::Error> {
        ser.serialize_str(&time.format(SHORT).to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<NaiveTime, D::Error> {
        let raw = String::deserialize(de)?;
        parse_harvest_time(&raw).map_err(serde::de::Error::custom)
    }

    pub fn parse_harvest_time(raw: &str) -> Result<NaiveTime, chrono::ParseError> {
        NaiveTime::parse_from_str(raw, SHORT).or_else(|_| NaiveTime::parse_from_str(raw, LONG))
    }

    pub mod option {
        use super::parse_harvest_time;
        use chrono::NaiveTime;
        use serde::{Deserialize, Deserializer, Serializer};

        pub fn serialize<S: Serializer>(
            time: &Option<NaiveTime>,
            ser: S,
        ) -> Result<S::Ok, S::Error> {
            match time {
                Some(t) => ser.serialize_str(&t.format("%H:%M").to_string()),
                None => ser.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(
            de: D,
        ) -> Result<Option<NaiveTime>, D::Error> {
            let raw: Option<String> = Option::deserialize(de)?;
            match raw {
                Some(s) if !s.is_empty() => parse_harvest_time(&s)
                    .map(Some)
                    .map_err(serde::de::Error::custom),
                _ => Ok(None),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::harvest_time_format::parse_harvest_time;
    use chrono::NaiveTime;

    #[test]
    fn parses_short_harvest_time() {
        let t = parse_harvest_time("09:30").unwrap();
        assert_eq!(t, NaiveTime::from_hms_opt(9, 30, 0).unwrap());
    }

    #[test]
    fn parses_long_harvest_time() {
        let t = parse_harvest_time("17:05:00").unwrap();
        assert_eq!(t, NaiveTime::from_hms_opt(17, 5, 0).unwrap());
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_harvest_time("not-a-time").is_err());
    }
}
