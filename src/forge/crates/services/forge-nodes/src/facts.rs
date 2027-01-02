//! Node facts: OS name and version, kernel, architecture and CPU count,
//! collected from the agent (`collect_facts`, allowed by default) when a node
//! connects and once a day, then saved so the console shows them even while
//! the node is offline. Works with existing agents: no protocol change.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use forge_core::node_commands::NodeCommands;
use forge_core::tags::FactsRepository;
use forge_core::{Clock, DomainResult, ServerId, Timestamp};
use forge_proto::messages::CollectFacts;
use forge_proto::{Command, CommandSigner};
use serde_json::Value;

/// Who signs the command (visible in the agent's log).
pub const SYSTEM_PRINCIPAL: &str = "system:facts";
/// Collect again after this long.
const REFRESH: Duration = Duration::from_secs(24 * 3600);
/// Retry after a failure no sooner than this.
const RETRY: Duration = Duration::from_secs(10 * 60);

/// Where a node's agent connects from, and the node's own first interface
/// address (from its facts) to use when that is loopback.
#[derive(Debug, Default, Clone, Copy)]
struct NodeAddress {
    connect: Option<std::net::IpAddr>,
    interface: Option<std::net::IpAddr>,
}

impl NodeAddress {
    /// The connect address, unless it is loopback (an agent on the control
    /// plane's own host): other nodes would reach themselves on it, so the
    /// node's interface address is used when known.
    fn reachable(self) -> Option<std::net::IpAddr> {
        match self.connect {
            Some(ip) if ip.is_loopback() => self.interface.or(Some(ip)),
            ip => ip,
        }
    }
}

fn addresses() -> &'static Mutex<HashMap<ServerId, NodeAddress>> {
    static A: OnceLock<Mutex<HashMap<ServerId, NodeAddress>>> = OnceLock::new();
    A.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Records the address a node's agent connects from (every heartbeat).
pub fn note_address(server: ServerId, ip: std::net::IpAddr) {
    if let Ok(mut a) = addresses().lock() {
        a.entry(server).or_default().connect = Some(ip.to_canonical());
    }
}

/// Records the node's first usable interface address from its facts
/// (loopback, link-local and container bridges skipped).
fn note_interface(server: ServerId, facts: &Value) {
    let interfaces = serde_json::json!({ "interfaces": facts["interfaces"].clone() });
    let first = crate::node_addresses::address_choices(None, Some(&interfaces), None)
        .into_iter()
        .find_map(|c| c.address.parse::<std::net::IpAddr>().ok());

    if let Ok(mut a) = addresses().lock() {
        a.entry(server).or_default().interface = first;
    }
}

/// The address a node is reached on by default: where its agent connects
/// from (live), else the address in its saved facts. `None` for a node that
/// never connected. A host name is not used: nothing guarantees that the
/// control plane or the other nodes can resolve it.
pub async fn node_address(facts: &dyn FactsRepository, server: ServerId) -> forge_core::DomainResult<Option<String>> {
    if let Some(ip) = live_address(server) {
        return Ok(Some(ip));
    }

    let facts = facts.all_facts().await?;

    Ok(facts.get(&server).and_then(|(f, _)| f["address"].as_str()).map(str::to_owned))
}

/// The address the node's agent last connected from (this process), or its
/// interface address when it connects over loopback.
#[must_use]
pub fn live_address(server: ServerId) -> Option<String> {
    addresses().lock().ok().and_then(|a| a.get(&server).and_then(|n| n.reachable())).map(|ip| ip.to_string())
}

fn attempts() -> &'static Mutex<HashMap<ServerId, i64>> {
    static A: OnceLock<Mutex<HashMap<ServerId, i64>>> = OnceLock::new();
    A.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Whether a collection is due: none tried within the retry gap, or the
/// agent has just changed version (its facts, such as node-bound SSH
/// certificates, may have changed with it).
fn due(last: Option<i64>, now: i64, agent_changed: bool) -> bool {
    let gap = i64::try_from(RETRY.as_millis()).unwrap_or(i64::MAX);
    agent_changed || last.is_none_or(|t| now - t >= gap)
}

/// Keeps the useful facts and drops large or sensitive ones (host keys).
pub fn keep(v: &Value) -> Value {
    let mut out = serde_json::Map::new();

    for k in [
        "hostname",
        "os",
        "os_version",
        "kernel",
        "arch",
        "cpus",
        "agent_version",
        // The node's own allowlist: what it lets Forge do (D-306).
        "allowed_commands",
        "refused_commands",
        "address",
        "ssh_principals",
        "command_log",
        // Direct port tunnels over the node's SSH (#35 phase 2).
        "ssh_tunnel",
        // Accounts the terminal can log in as (D-078).
        "login_accounts",
        // Those that are root in practice (D-333).
        "privileged_accounts",
        // Those that can log in without Forge (D-338). Not in the API's node
        // facts: only `/remote-access/direct-logins` shows them.
        "direct_logins",
        // IPv4 interface addresses (remote-access gateways, D-092).
        "interfaces",
        // Container shells through the agent and its helper (D-114).
        "container_exec",
        // Whether the node can update its own agent (agent update verdicts),
        // and whether its helper answered at all (after an update).
        "self_update",
        "helper_ok",
        // Cluster container network (D-172): the capability,
        // the Docker version its retry follows, and forge-dns's state.
        "mesh_network",
        // Typed container options on app specs (service orchestration step 1).
        "container_options",
        // Secret and config files on app specs (D-179).
        "service_files",
        // Acts on adopted containers (D-180); `forge services adopt`
        // refuses nodes without it.
        forge_core::tags::ADOPTED_FACT,
        // Pushes native service container states (D-177).
        "app_states",
        "docker_version",
        "forge_dns",
        // Why containers can't reach the log listener (host firewall).
        "log_listener_blocked",
        // Tails the files a service lists (issue 5).
        forge_core::tags::LOG_FILES_FACT,
        // Adopts systemd units (D-186): `forge services adopt --unit` checks it.
        forge_core::tags::ADOPTED_UNITS_FACT,
        // Weights on path rules, and checks of one TCP port: a rollout looks
        // at both on every edge before it moves traffic.
        forge_core::tags::RULE_WEIGHTS_FACT,
        forge_core::tags::SITE_OPTIONS_FACT,
        forge_core::tags::TCP_PROBE_FACT,
        // Lists the versions of a package and installs an exact one (D-323).
        crate::package_versions::VERSIONS_FACT,
    ] {
        if let Some(x) = v.get(k).filter(|x| !x.is_null()) {
            out.insert(k.to_owned(), x.clone());
        }
    }

    Value::Object(out)
}

/// Collects node facts through the agent link and saves them.
#[derive(Debug, Clone)]
pub struct FactsCollector {
    pub hub: Arc<dyn NodeCommands>,
    pub signer: Arc<CommandSigner>,
    pub facts: Arc<dyn FactsRepository>,
    pub clock: Arc<dyn Clock>,
}

impl FactsCollector {
    /// Called on every heartbeat: starts a background collection when due.
    /// Cheap when nothing is due (one map lookup). `agent_changed`: this
    /// heartbeat reports another agent version than the one on record.
    pub fn maybe_collect(&self, server: ServerId, agent_changed: bool) {
        let now = self.clock.now().0;

        let due = {
            let Ok(mut a) = attempts().lock() else { return };
            if due(a.get(&server).copied(), now, agent_changed) {
                a.insert(server, now);
                true
            } else {
                false
            }
        };

        if !due {
            return;
        }

        let collector = self.clone();
        tokio::spawn(async move {
            match collector.collect(server).await {
                // Without the helper some facts are missing, the accounts
                // among them: asked again after the retry gap, not in a day.
                Ok(false) => tracing::debug!(%server, "the node's helper did not answer; asking again soon"),
                Ok(true) => {
                    // Next run after a full day, not after the retry gap.
                    let next = now + i64::try_from(REFRESH.as_millis()).unwrap_or(0)
                        - i64::try_from(RETRY.as_millis()).unwrap_or(0);

                    if let Ok(mut a) = attempts().lock() {
                        a.insert(server, next);
                    }
                }
                Err(e) => tracing::debug!(%server, error = %e, "collecting node facts failed; will retry"),
            }
        });
    }

    /// Collects and stores the node's facts now (also used when a stored fact
    /// may predate a change on the node, such as direct-tunnel support).
    /// `false`: the node's helper did not answer, so some are missing.
    pub async fn collect(&self, server: ServerId) -> Result<bool, String> {
        let (body, signed) = self.signer.issue(
            &server.to_string(),
            SYSTEM_PRINCIPAL,
            Command::CollectFacts(CollectFacts {}),
            self.clock.now(),
            Duration::from_secs(120),
        );
        self.hub.enqueue(server, &body.operation_id, signed.into()).map_err(|e| e.to_string())?;
        let r = self.hub.wait(&body.operation_id, Duration::from_secs(90)).await.ok_or("the node did not answer")?;
        if !r.ok {
            return Err(r.error);
        }

        let v: Value = serde_json::from_str(&r.output).map_err(|_| "invalid facts".to_owned())?;

        save(self.facts.as_ref(), server, v, self.clock.now()).await.map_err(|e| e.to_string())
    }
}

/// Saves what a node said about itself. `false`: its helper did not answer,
/// so some facts are missing.
pub async fn save(facts: &dyn FactsRepository, server: ServerId, mut v: Value, now: Timestamp) -> DomainResult<bool> {
    note_interface(server, &v);

    // Where the agent connects from: the default address for SSH (terminal).
    if let Some(ip) = live_address(server) {
        v["address"] = Value::from(ip);
    }

    facts.put_facts(server, &keep(&v), now).await?;

    Ok(v.get("helper_ok") != Some(&Value::Bool(false)))
}

/// Facts for the API: stored facts plus live totals (RAM, disk, CPUs) from
/// the latest telemetry sample when there is one.
#[must_use]
pub fn with_live(
    telemetry: &forge_telemetry::metrics::Telemetry,
    server: ServerId,
    stored: Option<&(Value, forge_core::Timestamp)>,
) -> Value {
    let mut f = stored.map(|(v, _)| v.clone()).unwrap_or_else(|| Value::Object(serde_json::Map::new()));

    // Who can log in without Forge is for those who manage people only.
    if let Some(o) = f.as_object_mut() {
        o.remove("direct_logins");
    }

    if let Some((_, at)) = stored {
        f["collected_at_ms"] = Value::from(at.0);
    }

    if let Some(ip) = live_address(server) {
        f["address"] = Value::from(ip);
    }

    if let Some(sample) = telemetry.latest(server)
        && let Ok(Value::Object(m)) = serde_json::to_value(sample)
    {
        for (from, to) in [("cpus", "cpus"), ("mem_total", "mem_total_bytes"), ("disk_total", "disk_total_bytes")] {
            if let Some(v) = m.get(from).filter(|v| v.as_u64().is_some_and(|n| n > 0)) {
                f[to] = v.clone();
            }
        }
    }

    f
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Found on the lab: after an agent update, facts (and with them
    /// node-bound SSH certificates, D-069) stayed stale for up to a day, so
    /// Forge kept signing certificates the updated node refused.
    #[test]
    fn an_agent_update_refreshes_facts_at_once() {
        let now = 10_000_000;
        let just = Some(now - 1000);
        assert!(!due(just, now, false), "collected a moment ago");
        assert!(due(just, now, true), "the agent version changed");
        assert!(due(None, now, false));
        assert!(due(Some(now - i64::try_from(RETRY.as_millis()).unwrap()), now, false));
    }

    #[test]
    fn host_keys_and_unknown_fields_are_dropped() {
        let v = serde_json::json!({ "os_version": "Debian 13", "ssh_host_keys": ["ssh-ed25519 AAA"], "x": 1, "kernel": null });
        let k = keep(&v);
        assert_eq!(k["os_version"], "Debian 13");
        assert!(k.get("ssh_host_keys").is_none() && k.get("x").is_none() && k.get("kernel").is_none());
    }

    #[test]
    fn the_self_update_capability_is_kept() {
        let cap =
            serde_json::json!({ "supervisor": "systemd", "ready": true, "reasons": [], "helper_version": "1.0.0" });
        let k = keep(&serde_json::json!({ "self_update": cap.clone() }));
        assert_eq!(k["self_update"], cap);
    }

    /// Found on the lab: stack planning, native containers and the network
    /// retry read these facts, and dropping them left every node without
    /// the cluster container network.
    #[test]
    fn the_cluster_network_facts_are_kept() {
        let v = serde_json::json!({ "mesh_network": true, "docker_version": "29.1.0", "forge_dns": "running" });
        let k = keep(&v);
        assert_eq!(k["mesh_network"], true);
        assert_eq!(k["docker_version"], "29.1.0");
        assert_eq!(k["forge_dns"], "running");

        // The node page shows what the node's own allowlist refuses (D-306).
        let k = keep(&serde_json::json!({ "refused_commands": ["files"] }));
        assert_eq!(k["refused_commands"][0], "files");

        // The node page warns when containers can't reach the log listener.
        let k = keep(&serde_json::json!({ "log_listener_blocked": "INPUT refuses" }));
        assert_eq!(k["log_listener_blocked"], "INPUT refuses");

        // Adoption and log files check these on the stored facts (the same
        // bug as `adopted_containers`, gap 1, refused unit adoption).
        let k = keep(&serde_json::json!({ "adopted_units": true, "log_files": true }));
        assert_eq!((k["adopted_units"].as_bool(), k["log_files"].as_bool()), (Some(true), Some(true)));

        // A rollout reads these of every edge.
        let k = keep(&serde_json::json!({ "rule_weights": true, "tcp_probe": true }));
        assert_eq!((k["rule_weights"].as_bool(), k["tcp_probe"].as_bool()), (Some(true), Some(true)));

        // Without this no endpoint with one of the new options is applied.
        assert_eq!(keep(&serde_json::json!({ "site_options": true }))["site_options"], true);

        // Without this no node is asked for its package versions.
        let k = keep(&serde_json::json!({ "package_versions": true }));
        assert_eq!(k["package_versions"], true);
    }

    /// Found on the lab: the control plane's own node was listed (and given
    /// to other nodes) as 127.0.0.1, because its agent connects over loopback.
    #[test]
    fn a_loopback_agent_is_reached_on_its_interface() {
        let server = ServerId::new();
        note_address(server, "127.0.0.1".parse().unwrap_or_else(|_| unreachable!()));
        assert_eq!(live_address(server).as_deref(), Some("127.0.0.1"));

        let facts = serde_json::json!({ "interfaces": [
            { "name": "lo", "address": "127.0.0.1" },
            { "name": "docker0", "address": "172.17.0.1" },
            { "name": "eth0", "address": "192.0.2.45" },
        ] });
        note_interface(server, &facts);
        assert_eq!(live_address(server).as_deref(), Some("192.0.2.45"));

        // A real connect address wins.
        note_address(server, "192.0.2.99".parse().unwrap_or_else(|_| unreachable!()));
        assert_eq!(live_address(server).as_deref(), Some("192.0.2.99"));
    }
}
