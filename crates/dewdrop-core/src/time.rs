//! Time helpers: RFC 3339 timestamps are the on-disk format everywhere.

use chrono::{DateTime, Datelike, SecondsFormat, TimeZone, Utc};

/// Current time in UTC.
#[must_use]
pub fn now() -> DateTime<Utc> {
    Utc::now()
}

/// RFC 3339 with second precision and a trailing `Z`, e.g. `2026-12-04T12:00:00Z`.
#[must_use]
pub fn rfc3339(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Current time as RFC 3339.
#[must_use]
pub fn now_rfc3339() -> String {
    rfc3339(now())
}

/// Parse an RFC 3339 timestamp, returning `None` when it is malformed.
#[must_use]
pub fn parse_rfc3339(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

/// Compact UTC stamp used in identifiers: `20261204T120000Z`.
#[must_use]
pub fn compact_stamp(dt: DateTime<Utc>) -> String {
    dt.format("%Y%m%dT%H%M%SZ").to_string()
}

const MONTHS_ES: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

/// Human friendly date in Spanish, e.g. `4 dic 2026`.
#[must_use]
pub fn human_date(value: &str) -> String {
    match parse_rfc3339(value) {
        Some(dt) => {
            let dt = dt.with_timezone(&Utc);
            let month = MONTHS_ES[(dt.month0() as usize).min(11)];
            format!("{} {} {}", dt.day(), month, dt.year())
        }
        None => value.to_string(),
    }
}

/// Relative age used by the library list, e.g. `hace 3 d`, `hoy`.
#[must_use]
pub fn relative_age(value: &str) -> String {
    let Some(dt) = parse_rfc3339(value) else {
        return String::new();
    };
    let delta = now().signed_duration_since(dt);
    let minutes = delta.num_minutes();
    if minutes < 1 {
        "ahora".to_string()
    } else if minutes < 60 {
        format!("hace {minutes} min")
    } else if delta.num_hours() < 24 {
        format!("hace {} h", delta.num_hours())
    } else if delta.num_days() < 30 {
        format!("hace {} d", delta.num_days())
    } else {
        human_date(value)
    }
}

/// Build a UTC timestamp from a date and time in the local timezone, used by
/// tests and by the "published at" field of imported bookmarks.
#[must_use]
pub fn utc_from_unix(seconds: i64) -> Option<DateTime<Utc>> {
    Utc.timestamp_opt(seconds, 0).single()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_seconds() {
        let stamp = now_rfc3339();
        assert!(stamp.ends_with('Z'));
        assert_eq!(stamp.len(), 20);
        assert!(parse_rfc3339(&stamp).is_some());
    }

    #[test]
    fn human_date_translates_month() {
        assert_eq!(human_date("2026-12-04T12:00:00Z"), "4 dic 2026");
    }

    #[test]
    fn invalid_dates_are_passthrough() {
        assert_eq!(human_date("not a date"), "not a date");
        assert_eq!(relative_age("nope"), "");
    }

    #[test]
    fn compact_stamp_shape() {
        let dt = parse_rfc3339("2026-12-04T12:34:56Z").unwrap();
        assert_eq!(compact_stamp(dt), "20261204T123456Z");
    }
}
