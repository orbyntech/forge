//! Scalar formatting: timestamps as local date-times, empty and scalar checks.

use serde_json::Value;

/// Whether `key` holds an epoch-millisecond timestamp.
pub(super) fn is_time_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k == "at"
        || k == "ts"
        || k.ends_with("_at")
        || k.ends_with("_ms")
        || [
            "time",
            "since",
            "until",
            "expires",
            "not_after",
            "not_before",
            "last_seen",
            "last_active",
            "last_checked",
            "created",
            "updated",
            "timestamp",
            "before",
        ]
        .iter()
        .any(|w| k.contains(w))
}

/// Epoch milliseconds (years 2000 to 2100) as a local `YYYY-MM-DD HH:MM:SS`
/// followed by the zone (` UTC` or ` +05:00`).
#[must_use]
pub fn datetime(ms: i64, offset: Option<time::UtcOffset>) -> Option<String> {
    if !(946_684_800_000..4_102_444_800_000).contains(&ms) {
        return None;
    }

    let t = time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()?;
    let t = t.to_offset(offset.unwrap_or(time::UtcOffset::UTC));

    // Always label the zone, so local times can't be read as UTC.
    let zone = match offset.filter(|o| !o.is_utc()) {
        None => " UTC".to_owned(),
        Some(o) => {
            let sign = if o.is_negative() { '-' } else { '+' };
            format!(" {sign}{:02}:{:02}", o.whole_hours().unsigned_abs(), o.minutes_past_hour().unsigned_abs())
        }
    };

    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}{zone}",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    ))
}

/// A scalar as text; timestamps as date-times when `key` says so.
pub(super) fn scalar(key: &str, v: &Value, offset: Option<time::UtcOffset>) -> String {
    match v {
        Value::Null => "-".into(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "yes" } else { "no" }.into(),
        Value::Number(n) => match n.as_i64().filter(|_| is_time_key(key)).and_then(|ms| datetime(ms, offset)) {
            Some(d) => d,
            None => n.to_string(),
        },
        Value::Array(a) => a.iter().map(|x| scalar(key, x, offset)).collect::<Vec<_>>().join(", "),
        Value::Object(_) => v.to_string(),
    }
}

pub(super) fn is_scalar(v: &Value) -> bool {
    !matches!(v, Value::Array(_) | Value::Object(_))
}

pub(super) fn is_empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}
