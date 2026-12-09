//! The YAML document writer.

use std::fmt::Write as _;

use serde_json::Value;

pub(super) fn yaml_str(s: &str) -> String {
    let plain = !s.is_empty()
        && !s.starts_with([' ', '-', '?', ':', '!', '&', '*', '#', '|', '>', '%', '@', '`', '"', '\'', '[', '{'])
        && !s.ends_with(' ')
        && !s.contains([':', '#', '\n', '\r', '\t', '{', '}', '[', ']', ',', '"', '\\'])
        && !matches!(s.to_ascii_lowercase().as_str(), "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "~")
        && s.parse::<f64>().is_err();
    if plain { s.to_owned() } else { serde_json::to_string(s).unwrap_or_default() }
}

pub(super) fn yaml_scalar(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => yaml_str(s),
        Value::Array(a) if a.is_empty() => "[]".into(),
        Value::Object(o) if o.is_empty() => "{}".into(),
        _ => String::new(),
    }
}

pub(super) fn yaml_inline(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => true,
    }
}

pub(super) fn yaml(v: &Value, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);

    match v {
        Value::Object(m) if !m.is_empty() => {
            for (k, x) in m {
                if yaml_inline(x) {
                    let _ = writeln!(out, "{pad}{}: {}", yaml_str(k), yaml_scalar(x));
                } else {
                    let _ = writeln!(out, "{pad}{}:", yaml_str(k));
                    yaml(x, indent + 2, out);
                }
            }
        }
        Value::Array(a) if !a.is_empty() => {
            for x in a {
                if yaml_inline(x) {
                    let _ = writeln!(out, "{pad}- {}", yaml_scalar(x));
                } else {
                    let mut sub = String::new();
                    yaml(x, indent + 2, &mut sub);
                    let _ =
                        writeln!(out, "{pad}- {}", sub.get(indent + 2..).unwrap_or_default().trim_end_matches('\n'));
                }
            }
        }
        other => {
            let _ = writeln!(out, "{pad}{}", yaml_scalar(other));
        }
    }
}

/// A value as a YAML document.
#[must_use]
pub fn to_yaml(v: &Value) -> String {
    let mut out = String::from("---\n");
    yaml(v, 0, &mut out);

    out
}
