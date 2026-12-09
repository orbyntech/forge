//! Scalar helpers: strings, numbers, durations, memory and CPUs.

use serde_json::Value;

use super::*;

pub(crate) fn list<'a>(v: &'a Value, path: &str) -> Res<&'a Vec<Value>> {
    v.as_array().ok_or_else(|| err(path, "a list"))
}

/// A scalar as text (numbers and booleans written as YAML spells them).
pub(crate) fn string(v: &Value, path: &str) -> Res<String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        _ => Err(err(path, "a single value")),
    }
}

/// One value or a list of values.
pub(crate) fn strings(v: &Value, path: &str) -> Res<Vec<String>> {
    match v {
        Value::Array(a) => a.iter().enumerate().map(|(i, e)| string(e, &format!("{path}[{i}]"))).collect(),
        _ => Ok(vec![string(v, path)?]),
    }
}

/// A mapping, or a list of `key<sep>value`.
pub(crate) fn pairs(v: &Value, path: &str, sep: char) -> Res<Vec<(String, String)>> {
    match v {
        Value::Object(m) => m.iter().map(|(k, x)| Ok((k.clone(), string(x, &format!("{path}.{k}"))?))).collect(),
        Value::Array(_) => strings(v, path)?
            .iter()
            .map(|s| {
                s.split_once(sep)
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .ok_or_else(|| err(path, format!("`{s}`: key{sep}value")))
            })
            .collect(),
        _ => Err(err(path, format!("a mapping or a list of key{sep}value"))),
    }
}

pub(crate) fn boolean(v: &Value, path: &str) -> Res<bool> {
    v.as_bool().ok_or_else(|| err(path, "true or false"))
}

pub(crate) fn uint(v: &Value, path: &str) -> Res<u32> {
    let n = match v {
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => v.as_u64(),
    };

    n.and_then(|n| u32::try_from(n).ok()).ok_or_else(|| err(path, "a whole number"))
}

/// A Compose duration (`1m30s`, `10s`, `500ms`, `2h`) or a number of
/// seconds, rounded up to whole seconds.
pub fn duration_secs(v: &Value, path: &str) -> Res<u32> {
    if let Some(n) = v.as_u64() {
        return u32::try_from(n).map_err(|_| err(path, "too long"));
    }

    let s = string(v, path)?;
    let mut total_ms: u64 = 0;
    let mut num = String::new();
    let mut chars = s.trim().chars().peekable();
    let bad = || err(path, format!("`{s}` is not a duration (e.g. 30s, 1m30s, 500ms)"));

    if s.trim().is_empty() {
        return Err(bad());
    }

    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            num.push(c);
            continue;
        }

        let unit = match (c, chars.peek()) {
            ('m', Some('s')) => {
                chars.next();
                1
            }
            ('u' | 'µ', Some('s')) | ('n', Some('s')) => {
                chars.next();
                0
            }
            ('h', _) => 3_600_000,
            ('m', _) => 60_000,
            ('s', _) => 1000,
            _ => return Err(bad()),
        };

        let n: u64 = num.parse().map_err(|_| bad())?;
        total_ms = total_ms.saturating_add(n.saturating_mul(unit));
        num.clear();
    }

    if !num.is_empty() {
        return Err(bad());
    }

    u32::try_from(total_ms.div_ceil(1000)).map_err(|_| err(path, "too long"))
}

/// A Docker memory size (`512M`, `1g`, `256mb`, `1073741824`) in MiB,
/// rounded up.
pub fn memory_mb(v: &Value, path: &str) -> Res<u32> {
    let s = string(v, path)?.trim().to_ascii_lowercase();
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let unit = s[digits.len()..].trim_end_matches('b').trim_end_matches('i');
    let bad = || err(path, format!("`{s}` is not a size (e.g. 512M, 1G)"));
    let n: f64 = digits.parse().map_err(|_| bad())?;

    let bytes = match unit {
        "" => n,
        "k" => n * 1024.0,
        "m" => n * 1024.0 * 1024.0,
        "g" => n * 1024.0 * 1024.0 * 1024.0,
        _ => return Err(bad()),
    };

    let mb = (bytes / (1024.0 * 1024.0)).ceil();

    if !(0.0..=f64::from(u32::MAX)).contains(&mb) {
        return Err(bad());
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "checked range above")]
    Ok(mb as u32)
}

/// CPUs (`0.5`, `"2"`) in thousandths of a core.
pub fn cpus(v: &Value, path: &str) -> Res<u32> {
    let n = match v {
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => v.as_f64(),
    };
    let millis = n
        .filter(|n| *n >= 0.0 && *n <= 4096.0)
        .map(|n| (n * 1000.0).round())
        .ok_or_else(|| err(path, "a number of CPUs (e.g. 0.5)"))?;

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "checked range above")]
    Ok(millis as u32)
}
