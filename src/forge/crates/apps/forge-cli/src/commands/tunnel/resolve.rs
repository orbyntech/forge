//! Resolving target flags to a node and its ports, and the request bodies built from them.

use std::io::{BufRead, IsTerminal, Write as _};

use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::support::resolve_node;

use super::*;

/// One port of a resolved target on one node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PortChoice {
    pub(super) port: u16,
    pub(super) role: Option<String>,
}

/// A resolved target: what the server gets and what the user sees.
#[derive(Debug, Clone)]
pub(super) struct Resolved {
    /// `app`, `stack`, `package`, `ssh` or `raw`.
    pub(super) kind: String,
    /// The reference the server resolves: a name (`site`, `seq-b/seq`,
    /// `orders-pg`) or, for `ssh`/`raw`, the node id.
    pub(super) reference: String,
    /// Shown to people: `site (web)`, `lab-b`.
    pub(super) label: String,
    /// The target part of the remembered-port key.
    pub(super) key_target: String,
    /// The chosen node, when one is chosen.
    pub(super) node_id: Option<String>,
    pub(super) node_name: String,
    /// Every node the service runs on (names), for the summary line.
    pub(super) nodes: Vec<String>,
    /// Every port on the chosen node.
    pub(super) ports: Vec<PortChoice>,
    /// The ports to open or grant (empty in a grant: every port).
    pub(super) chosen: Vec<u16>,
}

impl Resolved {
    pub(super) fn role_of(&self, port: u16) -> Option<&str> {
        self.ports.iter().find(|p| p.port == port).and_then(|p| p.role.as_deref())
    }
}

/// Which decisions `resolve` has to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// A node and the ports to open are needed.
    Open { all: bool },
    /// Node and ports are optional (a grant can cover every node and port).
    Grant,
}

fn node_label(n: &Value) -> String {
    n["display_name"].as_str().or(n["hostname"].as_str()).or(n["name"].as_str()).unwrap_or("?").to_owned()
}

pub(super) fn name_of(servers: &[Value], id: &str, fallback: &str) -> String {
    servers
        .iter()
        .find(|n| n["id"].as_str() == Some(id))
        .map_or_else(|| if fallback.is_empty() { id.to_owned() } else { fallback.to_owned() }, node_label)
}

/// True when a catalogue entry is the service `needle` (in `stack`, when given).
pub(super) fn matches_service(e: &Value, needle: &str, stack: Option<&str>) -> bool {
    let eq = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let name = s(e, "name");
    let label = s(e, "label");
    let in_stack = stack.is_none_or(|st| {
        eq(s(e, "stack"), st)
            || name.rsplit_once('/').is_some_and(|(a, _)| eq(a, st))
            || label.rsplit_once('/').is_some_and(|(a, _)| eq(a, st))
            || label.to_ascii_lowercase().contains(&st.to_ascii_lowercase())
    });
    let is_service = eq(name, needle)
        || eq(label, needle)
        || eq(s(e, "id"), needle)
        || name.rsplit_once('/').is_some_and(|(_, b)| eq(b, needle))
        || stack.is_some_and(|st| eq(name, &format!("{st}/{needle}")));

    in_stack && is_service
}

/// Resolves the target flags to a node (where needed) and its ports.
pub(super) async fn resolve(g: &Global, api: &mut Api, a: &TargetArgs, mode: Mode) -> Result<Resolved> {
    // SSH and raw ports: the node is the target.
    if a.ssh || (a.port.is_some() && a.app.is_none() && a.stack.is_none() && a.service.is_none() && a.db.is_none()) {
        let Some(node) = &a.node else {
            return Err(CliError::usage("--port alone is a raw port on a node: add --node <NODE>, or name a service"));
        };

        let n = resolve_node(api, node).await?;
        let node_id = s(&n, "id").to_owned();
        let node_name = node_label(&n);

        let (kind, port, role) = if a.ssh {
            let ssh = api.get(&format!("/api/v1/servers/{node_id}/ssh")).await?;
            let port = ssh["endpoint"]["port"].as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or(22);
            ("ssh", port, Some("ssh".to_owned()))
        } else {
            let Some(port) = a.port else {
                return Err(CliError::usage("name a service (--app, --stack --service, --db), --ssh or --port"));
            };

            ("raw", port, None)
        };

        if a.ssh && a.port.is_some_and(|p| p != port) {
            return Err(CliError::usage(format!("--ssh uses the node's SSH port ({port}); drop --port")));
        }

        return Ok(Resolved {
            kind: kind.to_owned(),
            reference: node_id.clone(),
            label: node_name.clone(),
            key_target: node_name.clone(),
            node_id: Some(node_id),
            node_name: node_name.clone(),
            nodes: vec![node_name],
            ports: vec![PortChoice { port, role }],
            chosen: vec![port],
        });
    }

    // A stack service is catalogued as `<stack>/<service>`; ask for it by that
    // name, or the server finds nothing for a bare service name.
    let stack_needle = match (&a.stack, &a.service) {
        (Some(st), Some(svc)) if !svc.contains('/') => Some(format!("{st}/{svc}")),
        _ => None,
    };

    let (kind, needle) = match (&a.app, &a.stack, &a.service, &a.db) {
        (Some(app), _, _, _) => (Some("app"), app.as_str()),
        (_, Some(_), Some(svc), _) => (Some("stack"), stack_needle.as_deref().unwrap_or(svc.as_str())),
        (_, _, _, Some(db)) => (Some("package"), db.as_str()),
        (_, _, Some(svc), _) => (None, svc.as_str()),
        _ => return Err(CliError::usage("name a target: --app, --stack --service, --service, --db, or --node --ssh")),
    };

    // The catalogue: the node's own, or the whole fleet's for this name.
    let pinned = match &a.node {
        Some(n) => Some(resolve_node(api, n).await?),
        None => None,
    };

    let raw = match &pinned {
        Some(n) => api.get(&format!("/api/v1/servers/{}/service-ports", s(n, "id"))).await?,
        None => {
            let mut q = format!("/api/v1/service-ports?service={}", crate::support::lookup::enc(needle));

            if let Some(k) = kind {
                q.push_str(&format!("&kind={k}"));
            }

            if let Some(ns) = &a.environment {
                q.push_str(&format!("&environment={}", crate::support::lookup::enc(ns)));
            }

            api.get(&q).await?
        }
    };

    let what = match kind {
        Some("app") => "service",
        Some("stack") => "stack service",
        Some("package") => "database",
        _ => "service",
    };

    let mut entries: Vec<Value> = entries_of(raw)
        .into_iter()
        .filter(|e| matches_service(e, needle, a.stack.as_deref()))
        .filter(|e| kind.is_none_or(|k| s(e, "kind") == k))
        .filter(|e| a.environment.as_deref().is_none_or(|ns| s(e, "environment") == ns || s(e, "environment_id") == ns))
        .collect();

    if entries.is_empty() {
        let where_ = pinned.as_ref().map(|n| format!(" on {}", node_label(n))).unwrap_or_default();
        return Err(CliError::new(
            Exit::NotFound,
            format!("no {what} `{needle}`{where_} with a listening port that you can see"),
        ));
    }

    // One kind and one environment, or the name is ambiguous.
    let mut kinds: Vec<(String, String, String)> = entries
        .iter()
        .map(|e| (s(e, "kind").to_owned(), s(e, "environment").to_owned(), s(e, "name").to_owned()))
        .collect();
    kinds.sort();
    kinds.dedup();

    if kinds.len() > 1 {
        let list: Vec<String> = kinds
            .iter()
            .map(|(k, ns, n)| if ns.is_empty() { format!("{k} {n}") } else { format!("{k} {n} ({ns})") })
            .collect();
        return Err(CliError::usage(format!(
            "`{needle}` matches {} services: {}; narrow it with --app, --stack, --db or --environment",
            kinds.len(),
            list.join(", ")
        ))
        .with_code("ambiguous"));
    }

    let first = entries.first().cloned().unwrap_or(Value::Null);
    let kind = s(&first, "kind").to_owned();
    let name = s(&first, "name").to_owned();
    let ns = s(&first, "environment").to_owned();

    let reference = match (&kind[..], &a.stack) {
        ("stack", Some(st)) if !name.contains('/') => format!("{st}/{name}"),
        _ => name.clone(),
    };

    let label = if ns.is_empty() { name.clone() } else { format!("{name} ({ns})") };

    // Nodes, in catalogue order; prefer one that is online.
    let servers = api.get("/api/v1/servers").await.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
    let mut node_ids: Vec<String> = Vec::new();

    for e in &entries {
        let id = s(e, "server_id").to_owned();
        if !id.is_empty() && !node_ids.contains(&id) {
            node_ids.push(id);
        }
    }

    let nodes: Vec<String> = node_ids
        .iter()
        .map(|id| {
            let fallback = entries.iter().find(|e| s(e, "server_id") == id).map(|e| s(e, "server")).unwrap_or_default();
            name_of(&servers, id, fallback)
        })
        .collect();
    let online = |id: &str| servers.iter().any(|n| n["id"].as_str() == Some(id) && n["status"] == "online");

    let node_id: Option<String> = match (&pinned, mode) {
        (Some(n), _) => Some(s(n, "id").to_owned()),
        (None, Mode::Grant) => None,
        (None, Mode::Open { .. }) => node_ids.iter().find(|id| online(id)).or(node_ids.first()).cloned(),
    };

    if let Some(id) = &node_id {
        entries.retain(|e| s(e, "server_id") == id);
    }

    let node_name = node_id.as_deref().map(|id| name_of(&servers, id, "")).unwrap_or_default();
    let mut ports: Vec<PortChoice> = Vec::new();

    for e in &entries {
        let Some(port) = e["port"].as_u64().and_then(|p| u16::try_from(p).ok()) else { continue };
        if !ports.iter().any(|p| p.port == port) {
            ports.push(PortChoice { port, role: e["role"].as_str().map(str::to_owned) });
        }
    }

    if ports.is_empty() {
        return Err(CliError::new(Exit::NotFound, format!("{label} has no listening port on {node_name}")));
    }

    let chosen = match (mode, a.port) {
        (_, Some(p)) => {
            if !ports.iter().any(|c| c.port == p) {
                let have: Vec<String> = ports.iter().map(|c| c.port.to_string()).collect();
                return Err(CliError::usage(format!(
                    "{label} does not listen on {p} on {node_name}; its ports: {}",
                    have.join(", ")
                )));
            }

            vec![p]
        }
        (Mode::Grant, None) => Vec::new(),
        (Mode::Open { all: true }, None) => ports.iter().map(|c| c.port).collect(),
        (Mode::Open { all: false }, None) if ports.len() == 1 => vec![ports[0].port],
        (Mode::Open { all: false }, None) => vec![pick_port(g, &label, &node_name, &ports)?],
    };

    let key_target = reference_display(&kind, &name, a);

    Ok(Resolved { kind, reference, label, key_target, node_id, node_name, nodes, ports, chosen })
}

/// The target part of the remembered-port key: `site`, `seq-b/seq`, `orders-pg`.
fn reference_display(kind: &str, name: &str, a: &TargetArgs) -> String {
    match (kind, &a.stack) {
        ("stack", Some(st)) if !name.contains('/') => format!("{st}/{name}"),
        _ => name.to_owned(),
    }
}

/// Asks which port to open when a service listens on several.
fn pick_port(g: &Global, label: &str, node: &str, ports: &[PortChoice]) -> Result<u16> {
    let describe = |c: &PortChoice| match &c.role {
        Some(r) => format!("{} ({r})", c.port),
        None => c.port.to_string(),
    };

    let list: Vec<String> = ports.iter().map(describe).collect();

    if g.non_interactive || !std::io::stdin().is_terminal() || g.output.is_machine() {
        return Err(CliError::usage(format!(
            "{label} listens on {} on {node}; pick one with --port, or open every port with --all",
            list.join(", ")
        ))
        .with_code("choice_needed"));
    }

    crate::errln!("{label} listens on several ports on {node}:");

    for (i, d) in list.iter().enumerate() {
        crate::errln!("  {}) {d}", i + 1);
    }

    crate::errp!("Port to open [1-{}]: ", list.len());
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    let answer = line.trim();
    let by_index = answer.parse::<usize>().ok().filter(|i| (1..=ports.len()).contains(i)).map(|i| ports[i - 1].port);
    let by_port = answer.parse::<u16>().ok().filter(|p| ports.iter().any(|c| c.port == *p));

    by_index.or(by_port).ok_or_else(|| CliError::new(Exit::General, "cancelled").with_code("cancelled"))
}

/// The server's target object for a resolution.
pub(super) fn target_body(r: &Resolved, ports: &[u16]) -> Value {
    let mut t = json!({ "kind": r.kind, "ref": r.reference });

    if let Some(id) = &r.node_id {
        t["server_id"] = json!(id);
    }

    if !ports.is_empty() {
        t["ports"] = json!(ports);
    }

    t
}

/// `lifetime_minutes` or `never_expires` for a request body.
pub(super) fn lifetime_body(body: &mut Value, lifetime: &str) -> Result<()> {
    match parse_lifetime(lifetime)? {
        Some(min) => body["lifetime_minutes"] = json!(min),
        None => body["never_expires"] = json!(true),
    }

    Ok(())
}
