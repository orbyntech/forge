//! Node and cluster labels (D-084): the first part of every name in the
//! fleet.

use std::collections::{HashMap, HashSet};

use forge_catalog::names::{check_label, label_from};
use forge_core::model::Server;
use forge_core::ports::ServerRepository;
use forge_core::{ClusterId, DomainResult, ServerId, WorkspaceId};
use serde::Serialize;

/// A node's label: the one set by a user, else derived.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NodeLabel {
    pub label: String,
    /// A user set it (`PUT /servers/{id}/dns-name`).
    pub explicit: bool,
}

/// The last `n` letters and digits of an id (the random end of a v7 UUID).
pub(crate) fn id_tail(id: &str, n: usize) -> String {
    let chars: Vec<char> = id.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    chars[chars.len().saturating_sub(n)..].iter().collect()
}

fn short_id(id: ServerId) -> String {
    id_tail(&id.to_string(), 6)
}

/// An environment's (environment's) slug: what services' specs and node paths
/// use (`/srv/forge/apps/<slug>/…`) and what `forge.deploy.yaml` names in
/// `metadata.environment`.
#[must_use]
pub fn environment_slug(s: &str) -> String {
    let s: String = s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if s.starts_with(|c: char| c.is_ascii_digit()) { format!("ns-{s}") } else { s }
}

/// The label derived from a node's console name, else its hostname's first
/// label, else `node-<id>`.
#[must_use]
pub fn derived_label(s: &Server) -> String {
    s.display_name
        .as_deref()
        .and_then(label_from)
        .or_else(|| label_from(s.hostname.split('.').next().unwrap_or_default()))
        .unwrap_or_else(|| format!("node-{}", short_id(s.id)))
}

/// Stored labels of a workspace: node → (label, set by a user).
pub type StoredLabels = HashMap<ServerId, (String, bool)>;

/// A label for `s` that is not in `taken`: its derived label, with the end
/// of its id added when that is taken.
#[must_use]
pub fn free_label(s: &Server, taken: &HashSet<String>) -> String {
    let base = derived_label(s);
    let mut label = base.clone();
    let mut n = 6;

    while taken.contains(&label) && n <= 32 {
        let tail = id_tail(&s.id.to_string(), n);
        let head: String = base.chars().take(63 - tail.len() - 1).collect();
        label = format!("{}-{tail}", head.trim_end_matches('-'));
        n += 4;
    }

    label
}

/// Labels of one workspace's nodes. A stored label (set by a user, or
/// derived once and kept) never moves; a node without one gets a derived
/// label, in enrollment order, that no other node has (review of D-084:
/// renaming one node never changes another node's name).
#[must_use]
pub fn node_labels(servers: &[&Server], stored: &StoredLabels) -> HashMap<ServerId, NodeLabel> {
    let mut out = HashMap::new();
    let mut taken: HashSet<String> = stored.values().map(|(l, _)| l.clone()).collect();

    for s in servers {
        if let Some((l, explicit)) = stored.get(&s.id).filter(|(l, _)| check_label(l).is_ok()) {
            out.insert(s.id, NodeLabel { label: l.clone(), explicit: *explicit });
        }
    }

    let mut rest: Vec<&&Server> = servers.iter().filter(|s| !out.contains_key(&s.id)).collect();
    rest.sort_by_key(|s| (s.created_at.0, s.id.to_string()));

    for s in rest {
        let label = free_label(s, &taken);
        taken.insert(label.clone());
        out.insert(s.id, NodeLabel { label, explicit: false });
    }

    out
}

/// A workspace's stored labels.
pub async fn stored_labels(servers: &dyn ServerRepository, ws: WorkspaceId) -> DomainResult<StoredLabels> {
    Ok(servers.list_node_labels(Some(ws)).await?.into_iter().map(|(id, l, explicit)| (id, (l, explicit))).collect())
}

/// The cluster label of each cluster of a workspace (derived from its name;
/// a collision gets `-<id>`).
pub fn cluster_labels(clusters: &[forge_core::model::Cluster]) -> HashMap<ClusterId, String> {
    let mut sorted: Vec<&forge_core::model::Cluster> = clusters.iter().collect();
    sorted.sort_by_key(|c| (c.created_at.0, c.id.to_string()));
    let mut taken = HashSet::new();
    let mut out = HashMap::new();

    for c in sorted {
        let tail = id_tail(&c.id.to_string(), 6);
        let mut l = label_from(&c.name).unwrap_or_else(|| format!("cluster-{tail}"));
        if !taken.insert(l.clone()) {
            l = format!("{}-{tail}", l.chars().take(56).collect::<String>().trim_end_matches('-'));
            taken.insert(l.clone());
        }

        out.insert(c.id, l);
    }

    out
}
