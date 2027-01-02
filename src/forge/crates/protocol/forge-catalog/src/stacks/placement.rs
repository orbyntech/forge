//! Placement, dependencies and the per-node split.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::*;

/// Where a service runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "name", rename_all = "snake_case")]
pub enum Placement {
    /// The node the stack was created from.
    Default,
    /// A node by hostname.
    Node(String),
    /// Every node of a cluster (by name).
    Cluster(String),
}

/// Reads each service's placement from `x-forge.node`, `x-forge.cluster`
/// or `deploy.placement.constraints: ["node.hostname == x"]`.
pub fn placements(tree: &Value) -> Result<BTreeMap<String, Placement>, String> {
    let mut out = BTreeMap::new();

    // A top-level `x-forge.cluster` places every service without its own
    // placement on each node of that cluster (`spec.placement.cluster` of a
    // `forge.stack.yaml`).
    let default_cluster = tree.pointer("/x-forge/cluster").and_then(Value::as_str);

    for (name, svc) in tree.get("services").and_then(Value::as_object).into_iter().flatten() {
        let node = svc.pointer("/x-forge/node").and_then(Value::as_str);
        let cluster = svc.pointer("/x-forge/cluster").and_then(Value::as_str);
        let mut hostnames = Vec::new();

        for c in strings(svc.pointer("/deploy/placement/constraints")) {
            let c = c.replace(' ', "");
            if let Some(h) = c.strip_prefix("node.hostname==") {
                hostnames.push(h.to_owned());
            } else {
                return Err(format!(
                    "{name}: placement constraint `{c}` is not supported; use `node.hostname == <node>` or `x-forge.node`"
                ));
            }
        }

        let p = match (node, cluster, hostnames.as_slice()) {
            (Some(_), Some(_), _) => return Err(format!("{name}: set either x-forge.node or x-forge.cluster")),
            (Some(n), None, []) => Placement::Node(n.to_owned()),
            (Some(n), None, [h]) if h == n => Placement::Node(n.to_owned()),
            (None, Some(c), []) => Placement::Cluster(c.to_owned()),
            (None, None, []) => default_cluster.map_or(Placement::Default, |c| Placement::Cluster(c.to_owned())),
            (None, None, [h]) => Placement::Node(h.clone()),
            _ => return Err(format!("{name}: the placement names more than one node")),
        };

        out.insert(name.clone(), p);
    }

    Ok(out)
}

/// Services each service depends on (`depends_on` list or map).
#[must_use]
pub fn dependencies(svc: &Value) -> Vec<String> {
    match svc.get("depends_on") {
        Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect(),
        Some(Value::Object(m)) => m.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

/// `selected` plus everything they depend on, transitively.
#[must_use]
pub fn with_dependencies(tree: &Value, selected: &[String]) -> BTreeSet<String> {
    let services = tree.get("services").and_then(Value::as_object);
    let mut out = BTreeSet::new();
    let mut todo: Vec<String> = selected.to_vec();

    while let Some(s) = todo.pop() {
        if out.insert(s.clone())
            && let Some(svc) = services.and_then(|m| m.get(&s))
        {
            todo.extend(dependencies(svc));
        }
    }

    out
}

/// Whether the compose service `name` is a task that ends: Compose is told
/// not to start it again after a clean end, or another service waits for it
/// to complete.
#[must_use]
pub fn is_one_off(tree: &Value, name: &str) -> bool {
    let restart = tree["services"][name]["restart"].as_str();

    if restart.is_some_and(|r| r == "no" || r.starts_with("on-failure")) {
        return true;
    }

    tree["services"]
        .as_object()
        .into_iter()
        .flatten()
        .any(|(_, s)| s["depends_on"][name]["condition"].as_str() == Some("service_completed_successfully"))
}

pub(crate) fn named_volumes(svc: &Value) -> Vec<String> {
    let mut out = Vec::new();

    for v in svc.get("volumes").and_then(Value::as_array).into_iter().flatten() {
        match v {
            Value::String(s) => {
                let src = s.split(':').next().unwrap_or_default();
                if s.contains(':') && !is_path_source(src) {
                    out.push(src.to_owned());
                }
            }
            Value::Object(m) if m.get("type").and_then(Value::as_str).unwrap_or("volume") == "volume" => {
                if let Some(s) = m.get("source").and_then(Value::as_str) {
                    out.push(s.to_owned());
                }
            }
            _ => {}
        }
    }

    out
}

pub(crate) fn named_refs(svc: &Value, key: &str) -> Vec<String> {
    match svc.get(key) {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned).or_else(|| v.get("source")?.as_str().map(str::to_owned)))
            .collect(),
        Some(Value::Object(m)) => m.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

/// The part of `tree` for one node: only `services`, plus the networks,
/// volumes, configs and secrets they use. `x-forge` and placement
/// constraints are removed and every service gets the [`STACK_LABEL`].
/// Fails when a service depends on one that runs elsewhere.
pub fn part_for(tree: &Value, services: &BTreeSet<String>, stack_label: &str) -> Result<Value, String> {
    let all = tree.get("services").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut svcs = Map::new();
    let (mut nets, mut vols, mut cfgs, mut secs) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new());

    for name in services {
        let mut svc = all.get(name).cloned().ok_or_else(|| format!("unknown service `{name}`"))?;

        for d in dependencies(&svc) {
            if !services.contains(&d) {
                return Err(format!("{name} depends on {d}, which runs on another node"));
            }
        }

        nets.extend(named_refs(&svc, "networks"));
        vols.extend(named_volumes(&svc));
        cfgs.extend(named_refs(&svc, "configs"));
        secs.extend(named_refs(&svc, "secrets"));

        if let Some(m) = svc.as_object_mut() {
            // Placement keys are spent here, but `public` must survive: the
            // server and the agent both run `bind_ports` on this part, and
            // without it every port fell back to the internal address.
            // Compose accepts `x-*` extension fields on a service.
            // `mesh` survives too: the helper reads it when it attaches
            // services to the cluster network.
            let mut kept = Map::new();

            for key in ["public", "mesh"] {
                if let Some(v) = m.get("x-forge").and_then(|x| x.get(key)) {
                    kept.insert(key.into(), v.clone());
                }
            }

            m.remove("x-forge");

            if !kept.is_empty() {
                m.insert("x-forge".into(), Value::Object(kept));
            }

            if let Some(dep) = m.get_mut("deploy").and_then(Value::as_object_mut) {
                dep.remove("placement");

                if dep.is_empty() {
                    m.remove("deploy");
                }
            }

            match m.entry("labels").or_insert_with(|| json!({})) {
                Value::Object(l) => {
                    l.insert(STACK_LABEL.into(), json!(stack_label));
                }
                Value::Array(l) => {
                    l.retain(|x| !x.as_str().is_some_and(|s| s.starts_with(&format!("{STACK_LABEL}="))));
                    l.push(json!(format!("{STACK_LABEL}={stack_label}")));
                }
                other => *other = json!({ STACK_LABEL: stack_label }),
            }
        }

        svcs.insert(name.clone(), svc);
    }

    let mut out = Map::new();

    if let Some(n) = tree.get("name") {
        out.insert("name".into(), n.clone());
    }

    out.insert("services".into(), Value::Object(svcs));

    for (key, used) in [("networks", nets), ("volumes", vols), ("configs", cfgs), ("secrets", secs)] {
        let Some(defs) = tree.get(key).and_then(Value::as_object) else { continue };
        let picked: Map<String, Value> = defs
            .iter()
            .filter(|(k, _)| used.contains(*k) || (key == "networks" && *k == "default"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        if !picked.is_empty() {
            out.insert(key.into(), Value::Object(picked));
        }
    }

    // Extension fields (`x-…`) at the top level are only anchors' homes.
    Ok(Value::Object(out))
}
