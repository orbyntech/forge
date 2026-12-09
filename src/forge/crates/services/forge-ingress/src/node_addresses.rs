//! How the control plane and other nodes reach a node: its configured SSH
//! endpoint, else the address its agent connects from (live, then the last
//! saved facts), else its hostname.

use std::sync::Arc;

use forge_core::ServerId;
use forge_core::model::Server;
use forge_core::ports::SshEndpointRepository;
use forge_core::tags::FactsRepository;

/// Picks the best known address of a node.
#[derive(Debug, Clone)]
pub struct NodeAddresses {
    pub endpoints: Arc<dyn SshEndpointRepository>,
    pub facts: Arc<dyn FactsRepository>,
    /// The address the node's agent last connected from (this process).
    pub live_address: fn(ServerId) -> Option<String>,
}

impl NodeAddresses {
    /// How to reach a node: its configured SSH endpoint, else the address
    /// its agent connects from (live, then the last saved facts), else its
    /// hostname (which only works where the control plane can resolve it).
    ///
    /// A failed endpoint or facts read falls through to the next source:
    /// the hostname is always a usable last answer.
    pub async fn of(&self, s: &Server) -> String {
        if let Ok(Some(e)) = self.endpoints.get_ssh_endpoint(s.id).await
            && !e.host.is_empty()
        {
            return e.host;
        }

        if let Some(ip) = (self.live_address)(s.id) {
            return ip;
        }

        if let Ok(all) = self.facts.all_facts().await
            && let Some(ip) = all.get(&s.id).and_then(|(f, _)| f["address"].as_str())
        {
            return ip.to_owned();
        }

        s.hostname.clone()
    }
}
