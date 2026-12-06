//! Commands to nodes: the port feature code uses to send a signed command to
//! one node and wait for its answer (refactor plan S2, D-208).
//!
//! The agent hub implements it. Signing stays with the caller
//! (`forge_proto::CommandSigner`): the signed body names the node it is for,
//! and the node refuses a command signed for another. The types here carry
//! the same fields as the wire messages (`SignedCommand`, `CommandResult`),
//! which convert to and from them in `forge-proto`.

use std::time::Duration;

use async_trait::async_trait;

use crate::ServerId;

/// A command as signed for one node: the encoded body, its signature and the
/// id of the key that made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedNodeCommand {
    pub body: Vec<u8>,
    pub signature: Vec<u8>,
    pub key_id: String,
}

/// What a node reported for one command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeAnswer {
    pub operation_id: String,
    pub ok: bool,
    pub output: String,
    pub error: String,
    /// Why the node refused, when it is a condition the control plane acts
    /// on; empty otherwise and from older agents.
    pub error_code: String,
}

/// Why a command could not be queued for its node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum QueueError {
    /// The node already has the most commands it may have waiting.
    #[error("too many pending commands for this server")]
    Full,
    /// The queue's state is unusable after a panic elsewhere.
    #[error("lock poisoned")]
    Poisoned,
}

/// Sends signed commands to nodes and hands back their answers.
#[async_trait]
pub trait NodeCommands: Send + Sync + std::fmt::Debug {
    /// Queues `command` for `server` and registers interest in its answer.
    /// The node collects it on its next heartbeat.
    fn enqueue(&self, server: ServerId, operation_id: &str, command: SignedNodeCommand) -> Result<(), QueueError>;

    /// Whether this process still waits for `operation_id` (false after a
    /// restart: the job sends the command again).
    fn is_tracked(&self, operation_id: &str) -> bool;

    /// Waits up to `timeout` for the answer to `operation_id`; `None` when
    /// none came or nothing waits for it.
    async fn wait(&self, operation_id: &str, timeout: Duration) -> Option<NodeAnswer>;

    /// Keeps a value one API call may take once, for a short time, under
    /// `key` (a job id): a secret a command returned, never stored.
    fn stash_transient(&self, key: &str, value: serde_json::Value);
}
