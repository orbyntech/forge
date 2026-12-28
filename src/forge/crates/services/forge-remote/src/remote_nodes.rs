//! The nodes the remote-access area reads and pins: a node, its SSH
//! endpoint, the facts that say what its agent supports, and the checks an
//! endpoint must pass before it is pinned. Authorization and audit stay with
//! the caller.

use std::sync::Arc;

use forge_core::model::{AgentStatus, Server, SshEndpoint};
use forge_core::ports::{ServerRepository, SshEndpointRepository};
use forge_core::remote::NodeReach;
use forge_core::tags::FactsRepository;
use forge_core::{AuthzContext, Clock, DomainResult, Principal, ServerId};

/// Node lookups of the remote-access area.
#[derive(Debug)]
pub struct RemoteNodes {
    servers: Arc<dyn ServerRepository>,
    ssh_endpoints: Arc<dyn SshEndpointRepository>,
    facts: Arc<dyn FactsRepository>,
    reach: Arc<dyn NodeReach>,
    clock: Arc<dyn Clock>,
}

/// The ports [`RemoteNodes`] reads.
#[derive(Debug)]
pub struct RemoteNodePorts {
    pub servers: Arc<dyn ServerRepository>,
    pub ssh_endpoints: Arc<dyn SshEndpointRepository>,
    pub facts: Arc<dyn FactsRepository>,
    pub reach: Arc<dyn NodeReach>,
    pub clock: Arc<dyn Clock>,
}

/// An SSH endpoint a user asks to pin.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    pub host: &'a str,
    pub port: u16,
    /// `SHA256:<base64>` of the host key the user confirmed.
    pub fingerprint: &'a str,
}

/// Why no SSH endpoint could be found for a node from its own agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Discovery {
    /// The node is offline, or its agent did not answer.
    Unavailable,
    /// The agent answered without an SSH host key.
    NoHostKey,
}

/// Whether a node's agent can open container shells, from its facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerExec {
    /// The node has not reported its facts yet.
    NoFacts,
    /// The agent does not report `container_exec`.
    Unsupported,
    Ready,
}

impl RemoteNodes {
    /// Lookups through `ports`.
    #[must_use]
    pub fn new(ports: RemoteNodePorts) -> Self {
        let RemoteNodePorts { servers, ssh_endpoints, facts, reach, clock } = ports;

        Self { servers, ssh_endpoints, facts, reach, clock }
    }
}

impl RemoteNodes {
    /// Every node.
    pub async fn all(&self) -> DomainResult<Vec<Server>> {
        self.servers.list_servers(None).await
    }

    /// One node.
    pub async fn node(&self, id: ServerId) -> DomainResult<Server> {
        self.servers.get_server(id).await
    }

    /// The node's pinned SSH endpoint, if any.
    pub async fn endpoint(&self, id: ServerId) -> DomainResult<Option<SshEndpoint>> {
        self.ssh_endpoints.get_ssh_endpoint(id).await
    }

    /// Whether the node accepts only certificates bound to it (D-069), from
    /// its facts. Older agents do not report it; a failed read counts as
    /// not bound, which refuses root.
    pub async fn node_bound(&self, server: ServerId) -> bool {
        self.facts
            .all_facts()
            .await
            .ok()
            .and_then(|f| f.get(&server).cloned())
            .is_some_and(|(v, _)| v.get("ssh_principals").and_then(serde_json::Value::as_bool) == Some(true))
    }

    /// Whether the node records the commands of terminals (D-325).
    pub async fn records_commands(&self, server: ServerId) -> bool {
        match self.facts.facts_of(server).await {
            Ok(f) => f.is_some_and(|(v, _)| v.get("command_log").and_then(serde_json::Value::as_bool) == Some(true)),
            Err(e) => {
                tracing::warn!(error = %e, "reading whether a node records commands failed");
                false
            }
        }
    }

    /// Whether the node reports `ssh_tunnel`: its sshd limits tunnel logins
    /// to one destination (direct tunnels, #35 phase 2).
    pub async fn ssh_tunnel(&self, server: ServerId) -> DomainResult<bool> {
        let facts = self.facts.all_facts().await?;

        Ok(facts
            .get(&server)
            .is_some_and(|(v, _)| v.get("ssh_tunnel").and_then(serde_json::Value::as_bool) == Some(true)))
    }

    /// Where the node is reached by default: the address its agent connects
    /// from, else the one in its facts.
    pub async fn known_address(&self, server: ServerId) -> DomainResult<Option<String>> {
        if let Some(ip) = self.reach.live_address(server) {
            return Ok(Some(ip));
        }

        let facts = self.facts.all_facts().await?;

        Ok(facts.get(&server).and_then(|(f, _)| f["address"].as_str()).map(str::to_owned))
    }

    /// Asks the node for fresh facts and stores them.
    pub async fn refresh_facts(&self, server: ServerId) -> DomainResult<()> {
        self.reach.refresh_facts(server).await
    }

    /// Whether the node's agent reports that it can open container shells.
    pub async fn container_exec(&self, server: ServerId) -> DomainResult<ContainerExec> {
        let facts = self.facts.all_facts().await?;

        Ok(match facts.get(&server) {
            None => ContainerExec::NoFacts,
            Some((f, _)) if f.get("container_exec").and_then(serde_json::Value::as_bool) != Some(true) => {
                ContainerExec::Unsupported
            }
            Some(_) => ContainerExec::Ready,
        })
    }

    /// Pins `host:port` with the host key `fingerprint` as the node's SSH
    /// endpoint.
    pub async fn pin(&self, server: ServerId, host: &str, port: u16, fingerprint: String) -> DomainResult<SshEndpoint> {
        let endpoint = SshEndpoint {
            server_id: server,
            host: host.to_owned(),
            port,
            host_key_fingerprint: fingerprint,
            updated_at: self.clock.now(),
        };
        self.ssh_endpoints.put_ssh_endpoint(&endpoint).await?;

        Ok(endpoint)
    }

    /// Nodes enrolled with the installer (not onboarded over SSH) have no SSH
    /// endpoint yet: asks the node's own agent (mutually authenticated) for
    /// its host key, and pins it with the node's address on port 22.
    pub async fn discover(
        &self,
        principal: Principal,
        context: AuthzContext,
        server: &Server,
    ) -> DomainResult<Result<SshEndpoint, Discovery>> {
        if server.status != AgentStatus::Online {
            return Ok(Err(Discovery::Unavailable));
        }

        let Ok(keys) = self.reach.reported_host_keys(principal, context, server.id).await else {
            return Ok(Err(Discovery::Unavailable));
        };

        let Some(fp) = keys.iter().find_map(|k| fingerprint(k)) else {
            return Ok(Err(Discovery::NoHostKey));
        };

        let host = self.reach.node_address(server).await;

        self.pin(server.id, &host, 22, fp).await.map(Ok)
    }

    /// Refuses an endpoint that points at another node: a host key pinned for
    /// another node, another node's `host:port`, or another node's agent
    /// address (unless this node shares it, behind the same NAT). When this
    /// node's agent is online and reports its host keys, the fingerprint must
    /// be one of them. Returns the reason when it refuses.
    pub async fn endpoint_conflict(
        &self,
        principal: Principal,
        context: AuthzContext,
        server: &Server,
        candidate: &Candidate<'_>,
    ) -> DomainResult<Option<String>> {
        let Candidate { host, port, fingerprint: wanted } = *candidate;
        let others = self.servers.list_servers(None).await?;
        let facts = self.facts.all_facts().await?;
        let address = |s: ServerId| {
            self.reach
                .live_address(s)
                .or_else(|| facts.get(&s).and_then(|(f, _)| f["address"].as_str()).map(str::to_owned))
        };
        let own_address = address(server.id);

        for o in others.iter().filter(|o| o.id != server.id) {
            let name = o.display_name.clone().unwrap_or_else(|| o.hostname.clone());

            if let Ok(Some(e)) = self.ssh_endpoints.get_ssh_endpoint(o.id).await {
                if e.host_key_fingerprint == wanted {
                    return Ok(Some(format!("this host key is pinned for node {name}")));
                }

                if same_host(&e.host, host) && e.port == port {
                    return Ok(Some(format!("{host}:{port} is the SSH endpoint of node {name}")));
                }
            }

            if let Some(addr) = address(o.id)
                && same_host(&addr, host)
                && !own_address.as_deref().is_some_and(|own| same_host(own, &addr))
            {
                return Ok(Some(format!("{host} is the address of node {name}")));
            }
        }

        if server.status == AgentStatus::Online
            && let Ok(keys) = self.reach.reported_host_keys(principal, context, server.id).await
        {
            let reported: Vec<String> = keys.iter().filter_map(|k| fingerprint(k)).collect();

            if !reported.is_empty() && !reported.iter().any(|f| f == wanted) {
                return Ok(Some("this host key is not one of the keys the node's agent reports".into()));
            }
        }

        Ok(None)
    }
}

/// Whether two host names or addresses name the same host (case, brackets
/// and a trailing dot aside).
#[must_use]
pub fn same_host(a: &str, b: &str) -> bool {
    let norm =
        |s: &str| s.trim().trim_start_matches('[').trim_end_matches(']').trim_end_matches('.').to_ascii_lowercase();
    norm(a) == norm(b)
}

/// `SHA256:<base64>` of an OpenSSH public key line (`type base64 …`).
#[must_use]
pub fn fingerprint(pubkey_line: &str) -> Option<String> {
    use base64::Engine;
    let blob = pubkey_line.split_whitespace().nth(1)?;
    let raw = base64::engine::general_purpose::STANDARD.decode(blob).ok()?;
    let digest = ring::digest::digest(&ring::digest::SHA256, &raw);

    Some(format!("SHA256:{}", base64::engine::general_purpose::STANDARD_NO_PAD.encode(digest.as_ref())))
}

#[cfg(test)]
mod fingerprint_tests {
    #[test]
    fn matches_ssh_keygen() {
        // `ssh-keygen -lf` on this key prints the expected fingerprint.
        let line = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIG6IMXb/sO2komyDPBGDGg0Y5zKVsyA4V1ev54McMNbO";
        assert_eq!(super::fingerprint(line).as_deref(), Some("SHA256:p7J4bvgA12FZ6xfsdezNTeLW4+teVuH1Esb8DL5yQYs"));
        assert!(super::fingerprint("ssh-ed25519 !!!").is_none());
    }
}
