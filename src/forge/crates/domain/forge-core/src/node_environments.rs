//! The environments of a node: its own, and those of what runs on it.

use async_trait::async_trait;

use crate::model::Environment;
use crate::{DomainResult, ServerId};

/// Says which environments a node belongs to. A node of a cluster often has
/// no environment of its own; what runs on it does.
#[async_trait]
pub trait NodeEnvironments: Send + Sync + std::fmt::Debug {
    /// The node's own environment and those of its services and stacks, by
    /// name. On a node of a Swarm cluster also those of everything in the
    /// cluster: Swarm may start it there.
    async fn environments_on(&self, server: ServerId) -> DomainResult<Vec<Environment>>;

    /// The nodes that belong to a protected environment, by the same rule.
    async fn protected_nodes(&self) -> DomainResult<Vec<ServerId>>;
}
