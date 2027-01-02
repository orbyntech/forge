//! Secret redaction for what reaches an AI agent (D-367).
//!
//! Every result an agent can read passes this after the tool's own field
//! handling: values under names that usually hold secrets are replaced,
//! passwords in URLs are masked, and error messages, log lines and command
//! output are searched for what secrets usually look like. It cannot find
//! every secret in free text, and file contents get the URL check only.

use serde_json::Value;

/// What a redacted value becomes.
pub const REDACTED: &str = "[redacted]";

/// Parts of a field name that mark a secret (compared without case).
const SECRET_NAMES: [&str; 13] = [
    "password",
    "passwd",
    "secret",
    "token",
    "private_key",
    "privatekey",
    "api_key",
    "apikey",
    "authorization",
    "credential",
    "cookie",
    "dsn",
    "sealed",
];

/// Suffixes of names that only refer to a secret, never hold one.
const REFERENCE_SUFFIXES: [&str; 6] = ["_id", "_ids", "_at", "_count", "_keys", "_name"];

/// Whether a field named `name` holds a secret.
fn secret_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();

    if REFERENCE_SUFFIXES.iter().any(|s| n.ends_with(s)) {
        return false;
    }

    SECRET_NAMES.iter().any(|s| n.contains(s))
}

/// Fields that hold text somebody or something wrote (errors, log lines,
/// command output): a secret can stand anywhere in them.
const FREE_TEXT: [&str; 12] = [
    "error",
    "errors",
    "last_error",
    "message",
    "messages",
    "exception",
    "reason",
    "detail",
    "output",
    "stdout",
    "stderr",
    "logs",
];

/// `s` with the passwords of every URL in it masked; `None` when there are
/// none. A name without a password is masked in `http(s)` URLs only, where
/// it is usually a token; `ssh://git@host` keeps its user.
fn masked_urls(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let mut changed = false;

    while let Some(i) = rest.find("://") {
        let (before, after) = rest.split_at(i + "://".len());
        let end = after.find(|c: char| c.is_whitespace() || "/?#\"'`<>\\".contains(c)).unwrap_or(after.len());
        let scheme = before.trim_end_matches("://").to_ascii_lowercase();
        let web = scheme.ends_with("http") || scheme.ends_with("https");
        out.push_str(before);

        let (authority, tail) = after.split_at(end);
        let masked = authority.rsplit_once('@').and_then(|(user, host)| match user.split_once(':') {
            Some((name, password)) if !password.is_empty() => Some(format!("{name}:***@{host}")),
            _ if web && !user.is_empty() => Some(format!("***@{host}")),
            _ => None,
        });

        changed |= masked.is_some();
        out.push_str(masked.as_deref().unwrap_or(authority));
        rest = tail;
    }

    out.push_str(rest);

    changed.then_some(out)
}

/// Redacts one string; `free` says that it is text somebody wrote.
fn redact_string(s: &mut String, free: bool) -> usize {
    let masked = if free { Some(redact_text(s)).filter(|m| m != s) } else { masked_urls(s) };

    match masked {
        Some(m) => {
            *s = m;
            1
        }
        None => 0,
    }
}

/// Redacts secrets in `v` in place. Returns how many values it replaced.
pub fn redact(v: &mut Value) -> usize {
    redact_value(v, false)
}

fn redact_value(v: &mut Value, free: bool) -> usize {
    match v {
        Value::Object(m) => {
            let mut n = 0;

            for (k, x) in m.iter_mut() {
                // A null or empty value says "none set": keep it readable.
                let empty = x.is_null() || x.as_str().is_some_and(str::is_empty);

                if secret_name(k) && !empty && !x.is_boolean() {
                    *x = Value::String(REDACTED.into());
                    n += 1;
                } else {
                    n += redact_value(x, FREE_TEXT.contains(&k.to_ascii_lowercase().as_str()));
                }
            }

            n
        }
        Value::Array(a) => a.iter_mut().map(|x| redact_value(x, free)).sum(),
        Value::String(s) => redact_string(s, free),
        _ => 0,
    }
}

/// [`redact`] for free text an agent reads (error messages, log lines):
/// masks URL passwords, `NAME=secret` pairs, authorization headers and
/// well-known key formats, line by line.
#[must_use]
pub fn redact_text(text: &str) -> String {
    let text = masked_urls(text).unwrap_or_else(|| text.to_owned());

    text.split('\n').map(forge_secrets::redact::text).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn values_under_secret_names_are_replaced_at_any_depth() {
        let mut v = json!({
            "name": "api",
            "password": "hunter2",
            "spec": { "Authorization": "Bearer abc", "db": { "DSN": "postgres://u:p@db/x" } },
            "env": [{ "key": "API_TOKEN", "value": "x" }, { "api_token": "canary-123" }],
            "token_id": "tk_1",
            "env_keys": ["DB_PASSWORD"],
            "expires_at": 5,
            "client_secret": null,
            "has_password": true,
        });
        let n = redact(&mut v);
        let s = v.to_string();

        assert!(!s.contains("hunter2") && !s.contains("Bearer abc") && !s.contains("canary-123"), "{s}");
        assert!(!s.contains(":p@"), "{s}");
        assert_eq!(n, 4, "{s}");
        assert_eq!(v["token_id"], "tk_1", "references stay");
        assert_eq!(v["env_keys"], json!(["DB_PASSWORD"]), "key names stay");
        assert_eq!(v["client_secret"], Value::Null, "'none set' stays readable");
        assert_eq!(v["has_password"], true);
        assert_eq!(v["name"], "api");
    }

    #[test]
    fn url_passwords_are_masked_in_values_and_text() {
        let mut v = json!({ "image_registry": "https://bot:s3cret@registry.example/v2" });
        assert_eq!(redact(&mut v), 1);
        assert!(!v.to_string().contains("s3cret"), "{v}");

        let t = redact_text("pull from https://bot:s3cret@registry.example/v2 failed");
        assert!(!t.contains("s3cret") && t.starts_with("pull from") && t.ends_with("failed"), "{t}");
        assert_eq!(redact_text("no address here"), "no address here");
    }

    #[test]
    fn secrets_inside_longer_text_are_masked() {
        let mut v = json!({
            "error": "pull \"https://bot:s3cret@registry.example/x\" failed",
            "events": [{ "message": "login with API_TOKEN=canary-1\nthen Authorization: Bearer canary-22222" }],
            "output": ["url=postgres://u:canary-3@db/x"],
            "note": "see https://canary-4@git.example/x and ssh://git@git.example/x",
        });
        assert_eq!(redact(&mut v), 4, "{v}");
        let s = v.to_string();

        assert!(!s.contains("s3cret") && !s.contains("canary"), "{s}");
        assert!(s.contains("registry.example/x") && s.contains("ssh://git@git.example/x"), "{s}");
        assert!(v["events"][0]["message"].as_str().is_some_and(|m| m.lines().count() == 2), "lines stay: {s}");
    }

    #[test]
    fn ordinary_text_is_left_alone() {
        for t in ["no address here", "see https://example.com/a@b", "a\tb", "https://example.com/?q=x@y"] {
            let mut v = json!({ "content": t });
            assert_eq!(redact(&mut v), 0, "{v}");
            assert_eq!(v["content"], t);
        }
    }
}
