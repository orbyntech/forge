//! Host paths: normalising, protected paths, binds and redaction.

use std::collections::BTreeMap;

use serde_json::Value;

use super::*;

/// Normalizes an absolute POSIX path (`//`, `.`); `None` for `..` or relative paths.
#[must_use]
pub fn normalize_abs(p: &str) -> Option<String> {
    if !p.starts_with('/') || p.contains('\0') {
        return None;
    }

    let mut out = Vec::new();

    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => return None,
            c => out.push(c),
        }
    }

    Some(format!("/{}", out.join("/")))
}

/// `child` equals `base` or lies inside it (both normalized).
#[must_use]
pub fn within(child: &str, base: &str) -> bool {
    base == "/" || child == base || child.strip_prefix(base).is_some_and(|r| r.starts_with('/'))
}

/// `path` (normalized) is `/` or lies in a system folder (`/etc`, `/var/lib/docker`, …).
#[must_use]
pub fn is_system_path(path: &str) -> bool {
    SENSITIVE.iter().any(|s| if *s == "/" { path == "/" } else { within(path, s) })
}

/// Forge's own folders on a node (stack folders hold other stacks' `.env`).
pub(crate) const FORGE_PATHS: &[&str] =
    &[STACKS_DIR, "/opt/forge", "/var/lib/forge", "/var/lib/forge-agent", "/etc/forge"];

/// Why an absolute host path may never be mounted into a service
/// container, or `None`: the Docker sockets, system paths and Forge's own
/// folders. `path` is normalized first; `..` and relative paths are refused.
#[must_use]
pub fn protected_host_path(path: &str) -> Option<&'static str> {
    let Some(p) = normalize_abs(path) else { return Some("the path must be absolute without `..`") };
    if DOCKER_SOCKETS.iter().any(|s| within(&p, s)) {
        Some("it gives control of Docker on the node")
    } else if is_system_path(&p) {
        Some("it is a system path")
    } else if FORGE_PATHS.iter().any(|s| within(&p, s)) {
        Some("it holds Forge's own files")
    } else {
        None
    }
}

/// Files under `/etc` that hold credentials or Forge's own settings: never
/// mounted, not even read-only.
pub(crate) const ETC_CREDENTIALS: &[&str] = &[
    "/etc/shadow",
    "/etc/gshadow",
    "/etc/shadow-",
    "/etc/gshadow-",
    "/etc/sudoers",
    "/etc/sudoers.d",
    "/etc/ssh",
    "/etc/forge",
];

/// A system path a single-container service may still mount read-only as a
/// privileged setting (`stack.privileged`, MFA): a folder or file inside
/// `/etc` such as `/etc/letsencrypt` or `/etc/ssl/certs`, but not `/etc`
/// itself, credential files or Forge's settings. Compose stacks treat
/// every system path as privileged already; this is the narrower rule for
/// services, whose other system paths stay refused.
#[must_use]
pub fn read_only_system_mount_ok(path: &str) -> bool {
    let Some(p) = normalize_abs(path) else { return false };

    p.starts_with("/etc/") && !ETC_CREDENTIALS.iter().any(|c| within(&p, c))
}

/// Resolves a bind source relative to the stack directory.
pub(crate) fn resolve_source(src: &str, stack_dir: &str) -> Option<String> {
    if src.starts_with('/') {
        return normalize_abs(src);
    }

    let rel = src.strip_prefix("./").unwrap_or(src);
    if rel == "." {
        return normalize_abs(stack_dir);
    }

    normalize_abs(&format!("{stack_dir}/{rel}"))
}

/// Is this short-syntax volume source a host path (rather than a named volume)?
pub(crate) fn is_path_source(src: &str) -> bool {
    src.starts_with('/') || src.starts_with('.') || src.starts_with('~')
}

/// Checks one host path used by a bind mount, `env_file`, config or secret.
pub(crate) fn check_host_path(r: &mut Report, svc: &str, what: &str, src: &str, p: &Policy) {
    if src.starts_with('~') {
        r.push(svc, Severity::Blocked, format!("{what} `{src}`: home-relative paths are not allowed"));
        return;
    }

    let Some(path) = resolve_source(src, &p.stack_dir) else {
        r.push(svc, Severity::Blocked, format!("{what} `{src}`: the path must not contain `..`"));
        return;
    };

    if DOCKER_SOCKETS.iter().any(|s| within(&path, s)) {
        r.push(svc, Severity::Privileged, format!("{what} `{path}` gives control of Docker on the node"));
        return;
    }

    // System paths first: a stack folder inside an approved root such as
    // `/var` must not make `./` reach `/var/lib/docker`.
    if is_system_path(&path) {
        r.push(svc, Severity::Privileged, format!("{what} `{path}` is a system path"));
        return;
    }

    let stack_dir = normalize_abs(&p.stack_dir).unwrap_or_default();
    if !stack_dir.is_empty() && within(&path, &stack_dir) {
        return;
    }

    let roots: Vec<String> = p.bind_roots.iter().filter_map(|b| normalize_abs(b)).collect();
    if !roots.iter().any(|b| within(&path, b)) {
        r.push(
            svc,
            Severity::Privileged,
            format!("{what} `{path}` is outside the stack folder and the approved file roots"),
        );
    }
}

/// A host directory or file mounted into a container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bind {
    /// Service name, or empty for a top-level volume's `device`.
    pub service: String,
    /// Absolute, normalized host path.
    pub path: String,
    /// Mounted read-write (containers can create links in it).
    pub writable: bool,
}

/// Bind mounts of the tree: bind sources of services and `device` of
/// bind-type volumes, resolved against the stack folder.
#[must_use]
pub fn binds(tree: &Value, stack_dir: &str) -> Vec<Bind> {
    let mut out = Vec::new();

    for (name, svc) in tree.get("services").and_then(Value::as_object).into_iter().flatten() {
        for v in svc.get("volumes").and_then(Value::as_array).into_iter().flatten() {
            let (src, writable) = match v {
                Value::String(s) if s.contains(':') => {
                    let mut parts = s.split(':');
                    let src = parts.next().filter(|s| is_path_source(s));
                    let opts = parts.nth(1).unwrap_or_default();
                    (src, !opts.split(',').any(|o| matches!(o, "ro" | "readonly")))
                }
                Value::Object(m) if m.get("type").and_then(Value::as_str) == Some("bind") => {
                    (m.get("source").and_then(Value::as_str), !truthy(m.get("read_only")))
                }
                _ => (None, false),
            };

            if let Some(path) = src.and_then(|s| resolve_source(s, stack_dir)) {
                out.push(Bind { service: name.clone(), path, writable });
            }
        }
    }

    for (_, v) in tree.get("volumes").and_then(Value::as_object).into_iter().flatten() {
        let Some(path) =
            v.pointer("/driver_opts/device").and_then(Value::as_str).and_then(|d| resolve_source(d, stack_dir))
        else {
            continue;
        };

        let o = v.pointer("/driver_opts/o").and_then(Value::as_str).unwrap_or_default();
        out.push(Bind { service: String::new(), path, writable: !o.split(',').any(|x| x == "ro") });
    }

    out
}

/// Host files Compose reads (as root) on the node: `env_file`,
/// `label_file` and the `file` of configs and secrets.
#[must_use]
pub fn host_files(tree: &Value, stack_dir: &str) -> Vec<String> {
    let mut out = Vec::new();

    for svc in tree.get("services").and_then(Value::as_object).into_iter().flatten().map(|(_, s)| s) {
        for key in ["env_file", "label_file"] {
            out.extend(env_files(svc.get(key)).iter().filter_map(|f| resolve_source(f, stack_dir)));
        }
    }

    for section in ["configs", "secrets"] {
        for (_, v) in tree.get(section).and_then(Value::as_object).into_iter().flatten() {
            out.extend(v.get("file").and_then(Value::as_str).and_then(|f| resolve_source(f, stack_dir)));
        }
    }

    out
}

/// Host paths the tree mounts or reads ([`binds`] then [`host_files`]),
/// resolved against the stack folder. The node re-checks them for links.
#[must_use]
pub fn host_paths(tree: &Value, stack_dir: &str) -> Vec<String> {
    let mut out: Vec<String> = binds(tree, stack_dir).into_iter().map(|b| b.path).collect();
    out.extend(host_files(tree, stack_dir));

    out
}

/// Replaces `.env` values in text shown to users (finding messages, port
/// lists, errors) with `${KEY}` (issue #91):
/// - values shorter than three characters, IP addresses and numbers are
///   never secrets worth hiding, and replacing them corrupts ports and
///   addresses, so short ones and addresses stay and numbers are replaced
///   only where they stand alone;
/// - other values of secret-looking keys are replaced wherever they appear,
///   even inside a word (`-p<password>`);
/// - other values are replaced where they stand alone.
#[must_use]
pub fn redact(text: &str, env: &BTreeMap<String, String>) -> String {
    let secretish = |k: &str| {
        let k = k.to_ascii_uppercase();
        ["PASS", "SECRET", "TOKEN", "KEY", "CREDENTIAL", "PRIVATE", "AUTH", "PWD"].iter().any(|s| k.contains(s))
    };
    let mut vals: Vec<(&String, &String)> =
        env.iter().filter(|(_, v)| v.chars().count() >= 3 && v.trim().parse::<std::net::IpAddr>().is_err()).collect();

    // Longest first, so a value inside another is not replaced first.
    vals.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    let mut out = text.to_owned();

    for (k, v) in vals {
        if !out.contains(v.as_str()) {
            continue;
        }

        let numeric = v.bytes().all(|b| b.is_ascii_digit() || b == b'.');
        let with = format!("${{{k}}}");

        out = if secretish(k) && !numeric { out.replace(v.as_str(), &with) } else { replace_token(&out, v, &with) };
    }

    out
}

/// `text` with every stand-alone `needle` (not touching a letter, digit,
/// `_` or `.` on either side) replaced by `with`.
pub(crate) fn replace_token(text: &str, needle: &str, with: &str) -> String {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.');
    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(at) = rest.find(needle) {
        let before = if at == 0 { out.chars().next_back() } else { rest[..at].chars().next_back() };
        let after = rest[at + needle.len()..].chars().next();
        out.push_str(&rest[..at]);

        if part(before) || part(after) {
            out.push_str(needle);
        } else {
            out.push_str(with);
        }

        rest = &rest[at + needle.len()..];
    }

    out.push_str(rest);

    out
}

/// [`redact`] on every string of a JSON value (keys included).
#[must_use]
pub fn redact_value(v: &Value, env: &BTreeMap<String, String>) -> Value {
    match v {
        Value::String(s) => Value::String(redact(s, env)),
        Value::Array(a) => Value::Array(a.iter().map(|x| redact_value(x, env)).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (redact(k, env), redact_value(x, env))).collect()),
        other => other.clone(),
    }
}

/// Checks one absolute host path (for example after resolving symlinks).
#[must_use]
pub fn check_path(path: &str, p: &Policy) -> Report {
    let mut r = Report::default();
    check_host_path(&mut r, "", "host path", path, p);

    r
}
