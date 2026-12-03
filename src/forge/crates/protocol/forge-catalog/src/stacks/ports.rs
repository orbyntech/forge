//! Published ports and the addresses they bind to.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::*;

pub(crate) fn is_public_addr(ip: &str) -> bool {
    matches!(ip, "" | "0.0.0.0" | "::" | "[::]")
}

pub(crate) fn bracket(ip: &str) -> String {
    if ip.contains(':') && !ip.starts_with('[') { format!("[{ip}]") } else { ip.to_owned() }
}

/// Ports the service marks public: `x-forge: { public: [8080, "443"] }`.
pub(crate) fn public_ports(svc: &Value) -> BTreeSet<String> {
    match svc.pointer("/x-forge/public") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| match v {
                Value::Number(n) => Some(n.to_string()),
                Value::String(s) => Some(s.clone()),
                _ => None,
            })
            .collect(),
        Some(Value::Bool(true)) => BTreeSet::from(["*".to_owned()]),
        _ => BTreeSet::new(),
    }
}

/// A published port after [`bind_ports`]: what Nginx or users can reach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishedPort {
    pub service: String,
    pub host_ip: String,
    /// Host port (may be empty for an ephemeral port, or a range).
    pub published: String,
    pub target: String,
    pub protocol: String,
    pub public: bool,
}

/// Rewrites every published port to bind to `internal_ip` unless the
/// service marks it public (`x-forge.public`), and returns them.
pub fn bind_ports(tree: &mut Value, internal_ip: &str, r: &mut Report) -> Vec<PublishedPort> {
    let mut out = Vec::new();
    let Some(services) = tree.get_mut("services").and_then(Value::as_object_mut) else { return out };

    for (name, svc) in services.iter_mut() {
        let public = public_ports(svc);
        let Some(ports) = svc.get_mut("ports").and_then(Value::as_array_mut) else { continue };

        for port in ports.iter_mut() {
            let parsed = match port {
                Value::String(s) => parse_short_port(s),
                Value::Number(n) => Some((String::new(), String::new(), n.to_string(), "tcp".to_owned())),
                Value::Object(m) => Some((
                    m.get("host_ip").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    m.get("published").map(scalar).unwrap_or_default(),
                    m.get("target").map(scalar).unwrap_or_default(),
                    m.get("protocol").and_then(Value::as_str).unwrap_or("tcp").to_owned(),
                )),
                _ => None,
            };

            let Some((ip, published, target, protocol)) = parsed else {
                r.push(name, Severity::Blocked, format!("cannot read port `{port}`"));
                continue;
            };

            let key = if published.is_empty() { &target } else { &published };
            let is_public = public.contains("*") || public.contains(key);
            let host_ip = if is_public {
                if ip.is_empty() { "0.0.0.0".to_owned() } else { ip.clone() }
            } else if is_public_addr(&ip) {
                if !ip.is_empty() {
                    r.push(
                        name,
                        Severity::Info,
                        format!("port {key} binds to {internal_ip}; list it in `x-forge.public` to publish it on all addresses"),
                    );
                }

                internal_ip.to_owned()
            } else {
                ip.clone()
            };

            if let Value::Object(m) = port {
                m.insert("host_ip".into(), json!(host_ip));
            } else {
                *port = json!(format!("{}:{published}:{target}/{protocol}", bracket(&host_ip)));
            }

            out.push(PublishedPort { service: name.clone(), host_ip, published, target, protocol, public: is_public });
        }
    }

    out
}

pub(crate) fn scalar(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// `[ip:][published:]target[/proto]` → (ip, published, target, proto).
pub(crate) fn parse_short_port(s: &str) -> Option<(String, String, String, String)> {
    let (rest, proto) = match s.rsplit_once('/') {
        Some((r, p)) if matches!(p, "tcp" | "udp" | "sctp") => (r, p.to_owned()),
        Some(_) => return None,
        None => (s, "tcp".to_owned()),
    };

    // A bracketed IPv6 address first.
    let (ip, rest) = if let Some(r) = rest.strip_prefix('[') {
        let (ip, r) = r.split_once("]:")?;
        (ip.to_owned(), r)
    } else {
        let parts: Vec<&str> = rest.split(':').collect();
        match parts.len() {
            1 | 2 => (String::new(), rest),
            3 => (parts[0].to_owned(), &rest[parts[0].len() + 1..]),
            _ => return None,
        }
    };

    let (published, target) = match rest.split_once(':') {
        Some((p, t)) => (p.to_owned(), t.to_owned()),
        None => (String::new(), rest.to_owned()),
    };

    let ok = |x: &str| x.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    if target.is_empty() || !ok(&target) || !ok(&published) {
        return None;
    }

    Some((ip, published, target, proto))
}
