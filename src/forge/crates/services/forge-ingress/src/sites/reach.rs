//! What a rollout asks of the edges in front of a service before it moves
//! traffic: that they can split it between two copies on a path rule, and
//! that they reach the new copy at the address and port they will use.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::time::Duration;

use forge_catalog::deploy::SLOT_PORTS;
use forge_catalog::ingress::{Target, site_targets};
use forge_catalog::node_command::NodeCommand;
use forge_catalog::sites::RouteRule;
use forge_core::deploy::{SlotRecord, port_map};
use forge_core::model::Site;
use forge_core::node_jobs::{NodeJob, NodeJobOutcome};
use forge_core::tags::{RULE_WEIGHTS_FACT, TCP_PROBE_FACT};
use forge_core::{DomainError, DomainResult, ServerId, ServiceId, Timestamp};
use serde::Deserialize;
use serde_json::Value;

use super::apply::applied_by;
use super::{Sites, spec_of};
use crate::IngressResult;
use crate::profiles::Actor;
use crate::routing::{Resolver, host_port};

/// Attempts per address: a port that has just opened may need a moment.
const ATTEMPTS: u32 = 3;
/// How long an edge has to answer (three attempts of two seconds, and slack).
const PROBE_WAIT: Duration = Duration::from_secs(20);
/// Most addresses an agent checks in one command.
const MAX_TARGETS: usize = 32;

/// What to check on the edges of a service's endpoints.
#[derive(Debug, Clone, Copy)]
pub enum EdgeCheck<'a> {
    /// They read weights on path rules, for a split between two copies.
    RuleWeights,
    /// They open a TCP connection to these copies.
    Reach(&'a [SlotRecord]),
}

/// What an edge cannot do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EdgeFinding {
    /// The edge's agent refuses an endpoint with weights on a path rule.
    NoRuleWeights { edge: String, endpoint: String, path: String },
    /// Nothing answered on `address`, a copy on `node`.
    Unreachable { edge: String, node: String, address: String, endpoint: String },
    /// The same, for a copy on the edge itself: no firewall between two
    /// nodes explains it.
    UnreachableFromItself { edge: String, address: String },
    /// The edge could not be asked.
    CannotCheck { edge: String, why: NotChecked },
}

/// Why an edge could not be asked whether it reaches a copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotChecked {
    /// Its agent has no TCP-only check.
    OldAgent,
    /// It did not answer in time.
    NoAnswer,
    /// It refused or failed the check.
    Failed(String),
}

impl EdgeFinding {
    /// Whether the rollout must stop: traffic would be lost.
    #[must_use]
    pub const fn blocks(&self) -> bool {
        matches!(self, Self::NoRuleWeights { .. } | Self::Unreachable { .. })
    }
}

impl fmt::Display for EdgeFinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRuleWeights { edge, endpoint, path } => write!(
                f,
                "endpoint {endpoint} sends path {path} to this service, and the agent on edge {edge} is too old to \
                 split a path rule's traffic between two releases: update the agent, or use the blue-green strategy"
            ),
            Self::Unreachable { edge, node, address, endpoint } => write!(
                f,
                "edge {edge} cannot connect to the new copy on node {node} at {address} (endpoint {endpoint}), so no \
                 traffic was moved to it: TCP {}-{} must be open from the edge to the node",
                SLOT_PORTS.start(),
                SLOT_PORTS.end()
            ),
            Self::UnreachableFromItself { edge, address } => write!(
                f,
                "edge {edge} could not connect to the new copy on the same node at {address}; going on, but check \
                 that the service listens on that address"
            ),
            Self::CannotCheck { edge, why } => {
                write!(f, "could not check that edge {edge} reaches the new copy (")?;

                match why {
                    NotChecked::OldAgent => f.write_str("its agent is too old for the check")?,
                    NotChecked::NoAnswer => f.write_str("it did not answer in time")?,
                    NotChecked::Failed(e) => f.write_str(e)?,
                }

                f.write_str("); going on")
            }
        }
    }
}

/// One edge to ask: as whom, and each address with its node and endpoint.
#[derive(Debug)]
struct Visit {
    actor: Actor,
    hops: BTreeMap<String, (ServerId, String)>,
}

/// An agent's answer to a probe.
#[derive(Debug, Deserialize)]
struct ProbeOutput {
    results: Vec<ProbeResult>,
}

#[derive(Debug, Deserialize)]
struct ProbeResult {
    target: String,
    #[serde(default)]
    method: String,
    reachable: bool,
}

/// Node names for messages.
struct Names(HashMap<ServerId, String>);

impl Names {
    fn of(&self, id: ServerId) -> String {
        self.0.get(&id).cloned().unwrap_or_else(|| id.to_string())
    }
}

/// Every node's facts.
type Facts = HashMap<ServerId, (Value, Timestamp)>;

fn has_fact(facts: &Facts, edge: ServerId, fact: &str) -> bool {
    facts.get(&edge).is_some_and(|(f, _)| f[fact] == true)
}

/// The service ports `targets` sends traffic to on `app`.
fn ports_of(targets: &[Target], app: ServiceId) -> impl Iterator<Item = u16> {
    let id = app.to_string();

    targets.iter().filter_map(move |t| match t {
        Target::App { service_id, port } if *service_id == id => Some(*port),
        _ => None,
    })
}

/// Whether `rule` would get weights while two copies of `app` share its
/// traffic: standby targets only have them when they stand in for active ones.
fn splits(rule: &RouteRule, app: ServiceId) -> bool {
    let serving = if rule.targets.is_empty() { &rule.standby_targets } else { &rule.targets };

    rule.kind.proxies() && ports_of(serving, app).next().is_some()
}

impl Sites {
    /// Asks the edges of every applied endpoint that routes to `app` for
    /// `check`. Returns only what is wrong or could not be checked.
    pub async fn check_edges(&self, app: ServiceId, check: EdgeCheck<'_>) -> DomainResult<Vec<EdgeFinding>> {
        let sites: Vec<(Site, Actor)> = self
            .sites
            .list_sites()
            .await?
            .into_iter()
            .filter(|s| site_targets(&s.config, app))
            .filter_map(|s| {
                let by = applied_by(&s)?;
                Some((s, Actor { principal: by.principal, context: by.context }))
            })
            .collect();

        if sites.is_empty() {
            return Ok(Vec::new());
        }

        let names = self.servers.list_servers(None).await?;
        let names = Names(names.into_iter().map(|s| (s.id, s.display_name.unwrap_or(s.hostname))).collect());
        let facts = self.routing.addresses.facts.all_facts().await?;

        let found = match check {
            EdgeCheck::RuleWeights => self.without_rule_weights(app, &sites, &names, &facts).await,
            EdgeCheck::Reach(copies) => self.unreached(app, copies, sites, &names, &facts).await,
        };

        found.map_err(|e| DomainError::Invalid((self.profiles.error_message)(e)))
    }

    async fn without_rule_weights(
        &self,
        app: ServiceId,
        sites: &[(Site, Actor)],
        names: &Names,
        facts: &Facts,
    ) -> IngressResult<Vec<EdgeFinding>> {
        let mut found = Vec::new();

        for (site, _) in sites {
            let spec = spec_of(site)?;
            let Some(rule) = spec.rules.iter().find(|r| splits(r, app)) else { continue };

            for edge in self.current_edges(site).await? {
                if !has_fact(facts, edge, RULE_WEIGHTS_FACT) {
                    found.push(EdgeFinding::NoRuleWeights {
                        edge: names.of(edge),
                        endpoint: site.name.clone(),
                        path: rule.path.clone(),
                    });
                }
            }
        }

        Ok(found)
    }

    async fn unreached(
        &self,
        app: ServiceId,
        copies: &[SlotRecord],
        sites: Vec<(Site, Actor)>,
        names: &Names,
        facts: &Facts,
    ) -> IngressResult<Vec<EdgeFinding>> {
        let mut found = Vec::new();
        let mut asked = Vec::new();

        for (edge, visit) in self.visits(app, copies, sites).await? {
            if has_fact(facts, edge, TCP_PROBE_FACT) {
                asked.push(self.visit(edge, visit, names));
            } else {
                found.push(EdgeFinding::CannotCheck { edge: names.of(edge), why: NotChecked::OldAgent });
            }
        }

        found.extend(futures::future::join_all(asked).await.into_iter().flatten());

        Ok(found)
    }

    /// The addresses each edge would send the traffic of `app` to on
    /// `copies`, resolved as the endpoints are ([`Sites::refresh_upstreams`]).
    async fn visits(
        &self,
        app: ServiceId,
        copies: &[SlotRecord],
        sites: Vec<(Site, Actor)>,
    ) -> IngressResult<BTreeMap<ServerId, Visit>> {
        let resolver = Resolver::new(&self.routing).await?;
        let mut visits = BTreeMap::new();

        for (site, actor) in sites {
            let resolver = resolver.clone().for_edges(super::edges_of(&site));
            let mut hops = BTreeMap::new();

            for port in service_ports(&site, app)? {
                for copy in copies {
                    let own = port_map(copy).get(&port).copied();
                    let host = resolver.address_of(&copy.server_id.to_string());

                    // The endpoint leaves out a copy without either, too.
                    if let (Some(own), Some(host)) = (own, host) {
                        hops.insert(host_port(&host, own), (copy.server_id, site.name.clone()));
                    }
                }
            }

            if hops.is_empty() {
                continue;
            }

            for edge in self.current_edges(&site).await? {
                visits
                    .entry(edge)
                    .or_insert_with(|| Visit { actor: actor.clone(), hops: BTreeMap::new() })
                    .hops
                    .extend(hops.clone());
            }
        }

        Ok(visits)
    }

    /// Runs the check on one edge. Whatever keeps the edge from answering is
    /// a finding, never an error: only a refused connection stops a rollout.
    async fn visit(&self, edge: ServerId, visit: Visit, names: &Names) -> Vec<EdgeFinding> {
        let addresses: Vec<String> = visit.hops.keys().cloned().collect();
        let mut found = Vec::new();

        for targets in addresses.chunks(MAX_TARGETS) {
            let results = match self.probe(edge, &visit.actor, targets.to_vec()).await {
                Ok(r) => r,
                Err(why) => {
                    found.push(EdgeFinding::CannotCheck { edge: names.of(edge), why });
                    break;
                }
            };

            for r in results.into_iter().filter(|r| !r.reachable) {
                let Some((node, endpoint)) = visit.hops.get(&r.target) else { continue };

                found.push(if *node == edge {
                    EdgeFinding::UnreachableFromItself { edge: names.of(edge), address: r.target }
                } else {
                    EdgeFinding::Unreachable {
                        edge: names.of(edge),
                        node: names.of(*node),
                        address: r.target,
                        endpoint: endpoint.clone(),
                    }
                });
            }
        }

        found
    }

    async fn probe(&self, edge: ServerId, actor: &Actor, targets: Vec<String>) -> Result<Vec<ProbeResult>, NotChecked> {
        let failed = |e: &dyn fmt::Display| NotChecked::Failed(e.to_string());
        let command = NodeCommand::Probe { targets, count: ATTEMPTS, tcp_only: true };

        let job = NodeJob {
            principal: actor.principal.clone(),
            context: actor.context,
            server: edge,
            command: command.to_value().map_err(|e| failed(&e))?,
            wait: PROBE_WAIT,
            endpoint: None,
        };

        let output = match self.node_jobs.run(job).await.map_err(|e| failed(&e))? {
            NodeJobOutcome::Succeeded { result: Some(output), .. } => output,
            NodeJobOutcome::Succeeded { result: None, .. } => return Err(NotChecked::NoAnswer),
            NodeJobOutcome::Running { .. } => return Err(NotChecked::NoAnswer),
            NodeJobOutcome::Failed { error, .. } => {
                return Err(NotChecked::Failed(error.unwrap_or_else(|| "the check failed".into())));
            }
        };

        let output: ProbeOutput = serde_json::from_value(output).map_err(|e| failed(&e))?;

        // An answer to a ping says nothing about the port.
        if output.results.iter().any(|r| r.method != "tcp") {
            return Err(NotChecked::OldAgent);
        }

        Ok(output.results)
    }
}

/// The ports of `app` that `site` sends traffic to, on any of its rules.
fn service_ports(site: &Site, app: ServiceId) -> IngressResult<Vec<u16>> {
    let mut ports = Vec::new();

    for list in ["targets", "standby_targets"] {
        if let Some(v) = site.config.get(list).filter(|v| !v.is_null()) {
            let targets: Vec<Target> = serde_json::from_value(v.clone()).map_err(DomainError::internal)?;
            ports.extend(ports_of(&targets, app));
        }
    }

    for rule in &spec_of(site)?.rules {
        ports.extend(ports_of(&rule.targets, app).chain(ports_of(&rule.standby_targets, app)));
    }

    ports.sort_unstable();
    ports.dedup();

    Ok(ports)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn rule(v: Value) -> RouteRule {
        serde_json::from_value(v).unwrap()
    }

    /// Only a rule whose serving upstreams are copies of the service gets
    /// weights in a split.
    #[test]
    fn a_split_reaches_rules_that_serve_the_service() {
        let app = ServiceId::new();
        let ours = json!([{ "kind": "app", "service_id": app, "port": 8080 }]);
        let other = json!([{ "kind": "external", "address": "192.0.2.9:80" }]);
        let on = |v: Value| splits(&rule(v), app);

        assert!(on(json!({ "path": "/api/", "targets": ours })));
        assert!(on(json!({ "path": "/api/", "standby_targets": ours })));
        assert!(!on(json!({ "path": "/api/", "targets": other, "standby_targets": ours })));
        assert!(!on(json!({ "path": "/api/", "targets": other })));
    }

    #[test]
    fn a_refusal_names_the_edge_the_node_the_address_and_the_ports() {
        let f = EdgeFinding::Unreachable {
            edge: "lab-a".into(),
            node: "lab-b".into(),
            address: "192.0.2.11:20000".into(),
            endpoint: "shop".into(),
        };
        let text = f.to_string();
        assert!(f.blocks());

        for part in ["edge lab-a", "node lab-b", "192.0.2.11:20000", "TCP 20000-29999 must be open from the edge"] {
            assert!(text.contains(part), "{part}: {text}");
        }

        let old = EdgeFinding::CannotCheck { edge: "lab-a".into(), why: NotChecked::OldAgent };
        assert!(!old.blocks());
        assert!(!EdgeFinding::UnreachableFromItself { edge: "lab-a".into(), address: "x".into() }.blocks());
    }
}
