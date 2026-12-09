//! Table columns and the display forms of modes and times.

use serde_json::{Value, json};

use crate::out::Col;

pub(super) const ENTRY_COLS: &[Col] = &[
    ("KIND", "/kind"),
    ("MODE", "/mode_str"),
    ("OWNER", "/owner"),
    ("GROUP", "/group"),
    ("SIZE", "/size"),
    ("MODIFIED", "/modified"),
    ("NAME", "/name"),
];

pub(super) fn mode_str(mode: Option<u64>) -> String {
    let Some(m) = mode else { return "-".into() };
    let bits = ['r', 'w', 'x'];

    (0..9).map(|i| if m & (1 << (8 - i)) != 0 { bits[i % 3] } else { '-' }).collect()
}

pub(super) fn ts(ms: Option<i64>) -> String {
    ms.and_then(|ms| time::OffsetDateTime::from_unix_timestamp(ms / 1000).ok())
        .map(|t| format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year(), u8::from(t.month()), t.day(), t.hour(), t.minute()))
        .unwrap_or_else(|| "-".into())
}

/// Adds human columns to directory entries.
pub(super) fn decorate(entries: &mut Value) {
    for e in entries.as_array_mut().into_iter().flatten() {
        let m = mode_str(e["mode"].as_u64());
        let t = ts(e["modified_ms"].as_i64());
        e["mode_str"] = json!(m);
        e["modified"] = json!(t);
    }
}
