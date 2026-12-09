//! Table columns, lifetimes and the display forms of tunnels and grants.

use serde_json::Value;

use crate::error::{CliError, Result};
use crate::out::Col;

pub(super) const COLS: &[Col] = &[
    ("ID", "/id"),
    ("TARGET", "/target_text"),
    ("NODE", "/node"),
    ("PORT", "/port"),
    ("BIND", "/bind"),
    ("CONNECTIONS", "/connections"),
    ("UP", "/up"),
    ("DOWN", "/down"),
    ("EXPIRES", "/expires"),
    ("USER", "/user"),
];

pub(super) const GRANT_COLS: &[Col] = &[
    ("ID", "/id"),
    ("USER", "/user_text"),
    ("TARGET", "/target_text"),
    ("NODE", "/node"),
    ("PORTS", "/ports_text"),
    ("EXPIRES", "/expires"),
    ("STATUS", "/status"),
    ("NOTE", "/note"),
];

pub(super) const PORT_COLS: &[Col] =
    &[("TARGET", "/target"), ("NODE", "/node"), ("REMOTE", "/remote"), ("LOCAL", "/local"), ("KEY", "/key")];

/// `12.3 MB` for the table.
pub(super) fn size(b: u64) -> String {
    #[allow(clippy::cast_precision_loss, reason = "an approximate figure for display; f64 precision is enough")]
    let f = b as f64;
    match b {
        0..1_000 => format!("{b} B"),
        1_000..1_000_000 => format!("{:.1} kB", f / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1} MB", f / 1e6),
        _ => format!("{:.1} GB", f / 1e9),
    }
}

/// `--for 30m|8h|3d|never` → minutes, `None` for never.
pub(crate) fn parse_lifetime(s: &str) -> Result<Option<u64>> {
    let s = s.trim().to_ascii_lowercase();
    if s == "never" {
        return Ok(None);
    }

    let bad = || CliError::usage(format!("--for {s}: use a duration like 30m, 8h or 3d, or `never`"));
    let mut minutes: u64 = 0;
    let mut digits = String::new();
    let mut seen = false;

    for c in s.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }

        let n: u64 = digits.parse().map_err(|_| bad())?;
        digits.clear();

        let per = match c {
            'm' => 1,
            'h' => 60,
            'd' => 24 * 60,
            'w' => 7 * 24 * 60,
            _ => return Err(bad()),
        };

        minutes = minutes.checked_add(n.checked_mul(per).ok_or_else(bad)?).ok_or_else(bad)?;
        seen = true;
    }

    if !digits.is_empty() || !seen || minutes == 0 {
        return Err(bad());
    }

    Ok(Some(minutes))
}

/// `8 h`, `30 min`, `3 d` for "expires in …".
pub(super) fn expires_in(ms_left: i64) -> String {
    let min = ms_left / 60_000;
    if min < 1 {
        "less than a minute".into()
    } else if min < 90 {
        format!("{min} min")
    } else if min < 48 * 60 {
        format!("{} h", (min + 30) / 60)
    } else {
        format!("{} d", (min + 12 * 60) / (24 * 60))
    }
}

/// `(expires in 8 h` / `(never expires` from a row's `expires_at`.
pub(crate) fn expiry_text(v: &Value) -> String {
    match v["expires_at"].as_i64() {
        Some(at) => format!("expires in {}", expires_in(at - crate::api::now_ms())),
        None => "never expires".into(),
    }
}

/// The `{kind, ref}` of a tunnel or grant as one word pair (`app site`).
pub(super) fn target_text(t: &Value) -> String {
    let kind = t["kind"].as_str().unwrap_or("?");

    // The server stores the id in `ref` and sends the human name alongside.
    let r = t["name"].as_str().filter(|n| !n.is_empty()).or_else(|| t["ref"].as_str()).unwrap_or("?");

    match kind {
        "ssh" => "ssh".to_owned(),
        "raw" => "raw port".to_owned(),
        k => format!("{k} {r}"),
    }
}

/// Catalogue response → entries, whatever the wrapper is.
pub(super) fn entries_of(v: Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a,
        // Catalogue answers are bare arrays; `GET /tunnels` wraps under
        // `tunnels` and `GET /tunnel-grants` under `grants`.
        Value::Object(mut o) => ["ports", "entries", "items", "services", "tunnels", "grants", "result"]
            .iter()
            .find_map(|k| o.remove(*k).and_then(|x| x.as_array().cloned()))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

pub(super) fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
