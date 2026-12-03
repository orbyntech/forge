//! Secret redaction for what reaches an AI agent (D-213).
//!
//! Per-tool field allowlists ([`super::project`]) decide which fields a
//! result keeps. This pass runs after them, on every result, approval
//! result and stored error an agent can read: values under names that
//! usually hold secrets are replaced, and passwords in URLs are masked.
//! It cannot find a secret written into free text such as a log line or a
//! file; those stay untrusted data.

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

/// `s` with a URL password masked; `None` when there is none.
fn masked_url(s: &str) -> Option<String> {
    if !s.contains("://") || !s.contains('@') {
        return None;
    }

    let u = url::Url::parse(s).ok()?;
    u.password()?;

    Some(crate::config::redact_url(s))
}

/// Redacts secrets in `v` in place. Returns how many values it replaced.
pub fn redact(v: &mut Value) -> usize {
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
                    n += redact(x);
                }
            }

            n
        }
        Value::Array(a) => a.iter_mut().map(redact).sum(),
        Value::String(s) => match masked_url(s) {
            Some(m) => {
                *s = m;
                1
            }
            None => 0,
        },
        _ => 0,
    }
}

/// [`redact`] for free text an agent reads (error messages): masks URL
/// passwords word by word. Names are not known in text, so nothing else
/// is changed.
#[must_use]
pub fn redact_text(text: &str) -> String {
    if !text.contains("://") {
        return text.to_owned();
    }

    text.split(' ').map(|w| masked_url(w).unwrap_or_else(|| w.to_owned())).collect::<Vec<_>>().join(" ")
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
}
