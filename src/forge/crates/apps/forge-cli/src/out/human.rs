//! The human key/value view with nested sections.

use std::fmt::Write as _;

use serde_json::{Map, Value};

use super::{
    BOLD, CYAN, RESET, auto_cols, is_empty, is_scalar, is_status_key, paint, scalar, status_style, table_styled,
};

/// Renders a value for people: objects as aligned `key  value` lines with
/// nested sections, lists of flat objects as indented tables.
pub(super) fn human_with(v: &Value, color: bool, offset: Option<time::UtcOffset>) -> String {
    let mut out = String::new();

    match v {
        Value::Object(m) => kv(m, 0, color, offset, &mut out),
        Value::Array(rows) if rows.iter().all(Value::is_object) && !rows.is_empty() => {
            let cols = auto_cols(rows);
            if cols.is_empty() || rows.iter().any(|r| r.as_object().is_some_and(|o| o.values().any(|x| x.is_object())))
            {
                for (i, r) in rows.iter().enumerate() {
                    if i > 0 {
                        out.push('\n');
                    }

                    if let Value::Object(m) = r {
                        kv(m, 0, color, offset, &mut out);
                    }
                }
            } else {
                out.push_str(&table_styled(rows, &cols, color, offset));
            }
        }
        Value::Array(a) => {
            for x in a {
                let _ = writeln!(out, "{}", scalar("", x, offset));
            }
        }
        Value::Null => {}
        other => {
            let _ = writeln!(out, "{}", scalar("", other, offset));
        }
    }

    out
}

pub(super) fn kv(
    m: &Map<String, Value>,
    indent: usize,
    color: bool,
    offset: Option<time::UtcOffset>,
    out: &mut String,
) {
    let pad = " ".repeat(indent);
    let shown: Vec<(&String, &Value)> = m.iter().filter(|(_, v)| !is_empty(v)).collect();
    let width = shown
        .iter()
        .filter(|(_, v)| is_scalar(v) || v.as_array().is_some_and(|a| a.iter().all(is_scalar)))
        .map(|(k, _)| k.chars().count())
        .max()
        .unwrap_or(0);

    for (k, v) in shown {
        match v {
            Value::Object(inner) => {
                let _ = writeln!(out, "{pad}{}", paint(color, BOLD, &format!("{k}:")));
                kv(inner, indent + 2, color, offset, out);
            }
            Value::Array(items) if !items.iter().all(is_scalar) => {
                let _ = writeln!(out, "{pad}{}", paint(color, BOLD, &format!("{k}:")));
                let flat = items.iter().all(|i| i.as_object().is_some_and(|o| o.values().all(is_scalar)));
                let cols = if flat { auto_cols(items) } else { Vec::new() };
                if !cols.is_empty() {
                    for line in table_styled(items, &cols, color, offset).lines() {
                        let _ = writeln!(out, "{pad}  {line}");
                    }
                } else {
                    for item in items {
                        match item {
                            Value::Object(o) => {
                                let mut sub = String::new();
                                kv(o, indent + 4, color, offset, &mut sub);
                                let mut lines = sub.lines();
                                if let Some(first) = lines.next() {
                                    let _ = writeln!(out, "{pad}  - {}", first.trim_start());
                                }

                                for l in lines {
                                    let _ = writeln!(out, "{l}");
                                }
                            }
                            other => {
                                let _ = writeln!(out, "{pad}  - {}", scalar(k, other, offset));
                            }
                        }
                    }
                }
            }
            Value::String(s) if s.contains('\n') => {
                let _ = writeln!(out, "{pad}{}", paint(color, BOLD, &format!("{k}:")));

                for l in s.lines() {
                    let _ = writeln!(out, "{pad}  {l}");
                }
            }
            _ => {
                let text = scalar(k, v, offset);
                let text = match status_style(&text).filter(|_| color && is_status_key(k)) {
                    Some(st) => format!("{st}{text}{RESET}"),
                    None => text,
                };

                let key = format!("{k:<width$}");
                let _ = writeln!(out, "{pad}{}  {text}", paint(color, CYAN, &key));
            }
        }
    }
}
