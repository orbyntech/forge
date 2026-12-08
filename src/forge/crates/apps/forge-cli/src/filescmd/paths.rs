//! Query strings, path arithmetic and parsing of modes and owners.

use crate::encode::enc;
use crate::error::{CliError, Exit, Result};

/// `?root=…&path=…` (+ extra pairs).
pub(super) fn query(root: Option<&str>, path: &str, extra: &[(&str, String)]) -> String {
    let mut q = vec![format!("path={}", enc(path))];

    if let Some(r) = root {
        q.push(format!("root={}", enc(r)));
    }

    for (k, v) in extra {
        q.push(format!("{k}={}", enc(v)));
    }

    format!("?{}", q.join("&"))
}

/// Parses an octal mode such as `644`, `0644` or `0o755`.
pub(super) fn parse_mode(s: &str) -> Result<String> {
    let t = s.trim_start_matches("0o");
    let t = if t.len() > 1 { t.trim_start_matches('0') } else { t };
    let t = if t.is_empty() { "0" } else { t };
    match u32::from_str_radix(t, 8) {
        Ok(m) if m <= 0o7777 => Ok(format!("{m:04o}")),
        _ => Err(CliError::usage(format!("`{s}` is not an octal mode such as 0644"))),
    }
}

/// `OWNER`, `OWNER:GROUP` or `:GROUP` → (owner, group).
pub(super) fn parse_owner(spec: &str) -> Result<(Option<String>, Option<String>)> {
    let (o, g) = match spec.split_once(':') {
        Some((o, g)) => (o, Some(g)),
        None => (spec, None),
    };

    let some = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    let (o, g) = (some(o), g.and_then(some));
    if o.is_none() && g.is_none() {
        return Err(CliError::usage("give OWNER, OWNER:GROUP or :GROUP"));
    }

    Ok((o, g))
}

/// The sibling path `new_name` of `path` (`a/b.txt` + `c.txt` → `a/c.txt`).
pub(super) fn sibling(path: &str, new_name: &str) -> Result<String> {
    if new_name.is_empty() || new_name.contains(['/', '\\']) || new_name == "." || new_name == ".." {
        return Err(CliError::usage("the new name must be a plain name, not a path"));
    }

    let trimmed = path.trim_end_matches(['/', '\\']);

    Ok(match trimmed.rfind(['/', '\\']) {
        Some(i) => format!("{}{new_name}", &trimmed[..=i]),
        None => new_name.to_owned(),
    })
}

/// The parent folder of `path` (`/a/b/c` → `/a/b`).
fn parent_of(path: &str) -> String {
    let t = path.trim_end_matches('/');
    match t.rfind('/') {
        Some(0) | None => "/".to_owned(),
        Some(i) => t[..i].to_owned(),
    }
}

/// A "not found" from mkdir or upload names one path segment (or none);
/// say which folder is missing, with the full path, and how to fix it.
pub(super) fn name_missing_folder(e: CliError, path: &str, node: &str, hint_parents: bool) -> CliError {
    let missing = e.exit == Exit::NotFound
        || e.message.contains("was not found")
        || e.message.contains("does not exist")
        || e.message.contains("no such file");

    if !missing {
        return e;
    }

    let parent = parent_of(path);

    let hint = if hint_parents {
        "; use --parents to create it"
    } else {
        "; create it first with `forge nodes files mkdir --parents`"
    };

    let message = format!("parent folder {parent} of {path} does not exist on {node}{hint} (server: {})", e.message);

    CliError { message, ..e }
}
