//! `.env` files and Compose-style `${VAR}` interpolation.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::*;

/// Parses a `.env` file (`KEY=value`, `#` comments, optional quotes,
/// `export KEY=value`). Keys that steer Compose itself (`COMPOSE_*`,
/// `DOCKER_*`) are refused.
pub fn parse_env(text: &str) -> Result<BTreeMap<String, String>, String> {
    if text.len() > MAX_ENV_BYTES {
        return Err(format!("the .env file is larger than {} KiB", MAX_ENV_BYTES / 1024));
    }

    let mut out = BTreeMap::new();

    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let line = line.strip_prefix("export ").unwrap_or(line);
        let (k, v) = line.split_once('=').ok_or_else(|| format!(".env line {}: expected KEY=value", n + 1))?;
        let k = k.trim();
        if k.is_empty()
            || k.as_bytes()[0].is_ascii_digit()
            || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(format!(".env line {}: `{k}` is not a valid variable name", n + 1));
        }

        let upper = k.to_ascii_uppercase();
        if upper.starts_with("COMPOSE_") || upper.starts_with("DOCKER_") {
            return Err(format!(".env line {}: `{k}` changes how Compose runs and is not allowed", n + 1));
        }

        let v = v.trim();
        let v = if v.len() >= 2
            && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
        {
            &v[1..v.len() - 1]
        } else {
            // Unquoted: an inline ` #` starts a comment.
            v.split(" #").next().unwrap_or(v).trim_end()
        };

        out.insert(k.to_owned(), v.to_owned());
    }

    Ok(out)
}

/// Renders `.env` content from variables (values double-quoted).
#[must_use]
pub fn render_env(vars: &BTreeMap<String, String>) -> String {
    vars.iter().map(|(k, v)| format!("{k}={}\n", serde_json::to_string(v).unwrap_or_default())).collect()
}

/// Substitutes `${VAR}`, `${VAR:-d}`, `${VAR-d}`, `${VAR:?e}`, `${VAR?e}`,
/// `${VAR:+r}`, `${VAR+r}`, `$VAR` and `$$` the way Compose does, in every
/// string of the tree (keys included). Unknown variables become empty.
pub fn interpolate(tree: &Value, env: &BTreeMap<String, String>) -> Result<Value, String> {
    Ok(match tree {
        Value::String(s) => Value::String(interpolate_str(s, env)?),
        Value::Array(a) => Value::Array(a.iter().map(|v| interpolate(v, env)).collect::<Result<_, _>>()?),
        Value::Object(m) => {
            let mut out = Map::new();

            for (k, v) in m {
                out.insert(interpolate_str(k, env)?, interpolate(v, env)?);
            }

            Value::Object(out)
        }
        v => v.clone(),
    })
}

pub(crate) fn interpolate_str(s: &str, env: &BTreeMap<String, String>) -> Result<String, String> {
    if !s.contains('$') {
        return Ok(s.to_owned());
    }

    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;

    while i < b.len() {
        if b[i] != b'$' {
            let ch = s[i..].chars().next().unwrap_or_default();
            out.push(ch);
            i += ch.len_utf8();

            continue;
        }

        match b.get(i + 1) {
            Some(b'$') => {
                out.push('$');
                i += 2;
            }
            Some(b'{') => {
                // Find the matching `}` (nesting allowed in defaults).
                let mut depth = 0usize;
                let mut end = None;

                for (j, &c) in b.iter().enumerate().skip(i + 1) {
                    match c {
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;

                            if depth == 0 {
                                end = Some(j);
                                break;
                            }
                        }
                        _ => {}
                    }
                }

                let end = end.ok_or_else(|| format!("unclosed `${{` in `{s}`"))?;
                out.push_str(&expand(&s[i + 2..end], env)?);
                i = end + 1;
            }
            Some(c) if c.is_ascii_alphabetic() || *c == b'_' => {
                let start = i + 1;
                let mut j = start;

                while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                    j += 1;
                }

                out.push_str(env.get(&s[start..j]).map_or("", String::as_str));
                i = j;
            }
            _ => {
                out.push('$');
                i += 1;
            }
        }
    }

    Ok(out)
}

pub(crate) fn expand(inner: &str, env: &BTreeMap<String, String>) -> Result<String, String> {
    let name_end = inner.bytes().position(|c| !(c.is_ascii_alphanumeric() || c == b'_')).unwrap_or(inner.len());
    let (name, rest) = inner.split_at(name_end);
    if name.is_empty() {
        return Err(format!("invalid variable `${{{inner}}}`"));
    }

    let val = env.get(name);
    let set = val.is_some();
    let nonempty = val.is_some_and(|v| !v.is_empty());
    let v = val.cloned().unwrap_or_default();

    let (op, arg) = if let Some(a) = rest.strip_prefix(":-") {
        (":-", a)
    } else if let Some(a) = rest.strip_prefix(":?") {
        (":?", a)
    } else if let Some(a) = rest.strip_prefix(":+") {
        (":+", a)
    } else if let Some(a) = rest.strip_prefix('-') {
        ("-", a)
    } else if let Some(a) = rest.strip_prefix('?') {
        ("?", a)
    } else if let Some(a) = rest.strip_prefix('+') {
        ("+", a)
    } else if rest.is_empty() {
        ("", "")
    } else {
        return Err(format!("invalid variable `${{{inner}}}`"));
    };

    let arg = || interpolate_str(arg, env);

    Ok(match op {
        ":-" => {
            if nonempty {
                v
            } else {
                arg()?
            }
        }
        "-" => {
            if set {
                v
            } else {
                arg()?
            }
        }
        ":?" if !nonempty => return Err(format!("variable {name} is required: {}", arg()?)),
        "?" if !set => return Err(format!("variable {name} is required: {}", arg()?)),
        ":+" => {
            if nonempty {
                arg()?
            } else {
                String::new()
            }
        }
        "+" => {
            if set {
                arg()?
            } else {
                String::new()
            }
        }
        _ => v,
    })
}
