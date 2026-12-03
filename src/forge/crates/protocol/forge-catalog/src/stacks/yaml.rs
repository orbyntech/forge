//! Writing the checked tree as YAML for the helper.

use serde_json::{Map, Value};

/// Writes a JSON tree as block YAML. Strings are double-quoted with JSON
/// escapes (valid YAML), so nothing is reinterpreted (`on`, `1.10`, `08`).
#[must_use]
pub fn to_yaml(v: &Value) -> String {
    let mut out = String::new();

    match v {
        Value::Object(m) if !m.is_empty() => write_map(&mut out, m, 0),
        Value::Array(a) if !a.is_empty() => write_seq(&mut out, a, 0),
        other => {
            out.push_str(&scalar_yaml(other));
            out.push('\n');
        }
    }

    out
}

pub(crate) fn yaml_key(k: &str) -> String {
    let plain = !k.is_empty()
        && k.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/'))
        && k.as_bytes()[0].is_ascii_alphabetic()
        && !matches!(
            k.to_ascii_lowercase().as_str(),
            "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "y" | "n"
        );
    if plain { k.to_owned() } else { serde_json::to_string(k).unwrap_or_default() }
}

pub(crate) fn scalar_yaml(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => serde_json::to_string(s).unwrap_or_default(),
        Value::Array(_) => "[]".into(),
        Value::Object(_) => "{}".into(),
    }
}

pub(crate) fn is_block(v: &Value) -> bool {
    match v {
        Value::Object(m) => !m.is_empty(),
        Value::Array(a) => !a.is_empty(),
        _ => false,
    }
}

pub(crate) fn write_map(out: &mut String, m: &Map<String, Value>, indent: usize) {
    for (k, v) in m {
        out.push_str(&" ".repeat(indent));
        out.push_str(&yaml_key(k));
        out.push(':');

        match v {
            Value::Object(c) if !c.is_empty() => {
                out.push('\n');
                write_map(out, c, indent + 2);
            }
            Value::Array(c) if !c.is_empty() => {
                out.push('\n');
                write_seq(out, c, indent + 2);
            }
            other => {
                out.push(' ');
                out.push_str(&scalar_yaml(other));
                out.push('\n');
            }
        }
    }
}

pub(crate) fn write_seq(out: &mut String, a: &[Value], indent: usize) {
    for v in a {
        out.push_str(&" ".repeat(indent));
        out.push('-');

        if is_block(v) {
            match v {
                Value::Object(m) => {
                    // First key on the dash line, the rest indented under it.
                    let mut inner = String::new();
                    write_map(&mut inner, m, indent + 2);
                    out.push(' ');
                    out.push_str(inner.trim_start());
                }
                Value::Array(c) => {
                    out.push('\n');
                    write_seq(out, c, indent + 2);
                }
                _ => {}
            }
        } else {
            out.push(' ');
            out.push_str(&scalar_yaml(v));
            out.push('\n');
        }
    }
}
