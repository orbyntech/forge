//! The commands the server builds for an `agent.command` job (A2, moved
//! here from `forge-server` in S10 so the service crates can build them).
//!
//! The job stores a command's serialised form, so each variant serialises
//! to exactly the JSON the job reads: the server's `parse_command` turns it into
//! the wire command, and its `required_action` authorizes it. Both keep
//! reading the raw JSON, because `POST /servers/{id}/commands` stores what
//! the caller sent, and they must treat it as before.

use forge_core::{DomainError, DomainResult};
use serde::Serialize;
use serde_json::Value;

use crate::SiteSpec;
use crate::fabric::FabricOp;
use crate::ingress::IngressOp;

/// A command for one node, as the server builds it.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeCommand {
    /// The node's facts (OS, addresses, versions).
    CollectFacts,
    /// A Docker Engine operation. `op` is passed on as given; the job
    /// refuses an operation it does not know.
    Container { op: String, id: String, image: String, tail: u32, since: String, reveal_env: bool, ids: Vec<String> },
    /// Reachability checks from the node to `targets`; `tcp_only` opens a
    /// TCP connection to each `host:port` and never pings.
    Probe {
        targets: Vec<String>,
        count: u32,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        tcp_only: bool,
    },
    /// A PowerDNS operation, as JSON: the REST endpoint passes the caller's
    /// operation through unchanged.
    Dns { op: Value },
    /// A cluster network operation.
    Fabric { op: FabricOp },
    /// An ingress (Nginx and keepalived) operation.
    Ingress { op: IngressOp },
    /// An Nginx site operation.
    Site { action: SiteCommand, spec: Box<SiteSpec> },
}

/// What a [`NodeCommand::Site`] does with its site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteCommand {
    /// Write the site's configuration and reload Nginx.
    Apply,
    /// Remove the site.
    Remove,
    /// Report the site's state.
    Status,
    /// Renew its Let's Encrypt certificate.
    Renew,
    /// Empty its proxy cache.
    ClearCache,
    /// Read its access log.
    AccessLog,
    /// Read its error log.
    ErrorLog,
}

impl SiteCommand {
    /// The name the job reads.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Apply => "apply",
            Self::Remove => "remove",
            Self::Status => "status",
            Self::Renew => "renew",
            Self::ClearCache => "clear_cache",
            Self::AccessLog => "access_log",
            Self::ErrorLog => "error_log",
        }
    }
}

impl NodeCommand {
    /// The JSON stored in the job's payload under `command`.
    pub fn to_value(&self) -> DomainResult<Value> {
        serde_json::to_value(self).map_err(DomainError::internal)
    }
}
