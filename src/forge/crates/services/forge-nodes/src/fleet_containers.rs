//! The containers of many nodes at once (`GET /api/v1/docker/containers`):
//! one quick `list` command per node, a few nodes at a time, each with its
//! own deadline, so one slow or offline node cannot hold up the rest. The
//! whole listing has a deadline too ([`OVERALL_TIMEOUT`]): what answered by
//! then is returned and the rest is marked as timed out. At most
//! [`MAX_FANOUTS`] listings run at once on the server; another waits
//! [`FANOUT_WAIT`] for a turn, then is refused as busy.

use std::fmt::Display;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use forge_core::ServerId;
use forge_proto::Command;
use forge_proto::messages::ContainerAction;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::node_rpc::NodeRpc;

/// Nodes asked at the same time.
pub const MAX_CONCURRENT: usize = 8;
/// How long one node has to answer.
pub const NODE_TIMEOUT: Duration = Duration::from_secs(8);
/// How long one whole listing may take.
pub const OVERALL_TIMEOUT: Duration = Duration::from_secs(15);
/// Listings running at once on the server.
pub const MAX_FANOUTS: usize = 4;
/// How long a listing waits for a turn before it is refused.
pub const FANOUT_WAIT: Duration = Duration::from_secs(2);

/// The limits of one fan-out.
#[derive(Debug, Clone, Copy)]
pub struct FanOutLimits {
    /// Nodes asked at the same time.
    pub concurrency: usize,
    /// How long one node has to answer.
    pub per_node: Duration,
    /// How long the whole fan-out may take.
    pub overall: Duration,
}

impl Default for FanOutLimits {
    fn default() -> Self {
        Self { concurrency: MAX_CONCURRENT, per_node: NODE_TIMEOUT, overall: OVERALL_TIMEOUT }
    }
}

/// Too many listings are running; try again shortly.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("too many container listings are running; try again in a few seconds")]
pub struct FanOutBusy;

/// A node to ask.
#[derive(Debug, Clone)]
pub struct NodeTarget {
    pub id: ServerId,
    pub name: String,
}

/// One node's containers, or why they could not be read.
#[derive(Debug, Clone, Serialize)]
pub struct NodeContainers {
    pub node_id: ServerId,
    pub node_name: String,
    pub ok: bool,
    /// The node did not answer in time, or the listing ran out of time
    /// before it did.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub timed_out: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The node's containers as its agent summarises them; empty on error.
    pub containers: Vec<Value>,
}

/// Why a node's containers could not be read: the node's own error `E`,
/// or no answer.
#[derive(Debug, thiserror::Error)]
pub enum ListingError<E: Display> {
    /// The node (or the way to it) refused or failed the command.
    #[error("{0}")]
    Node(E),
    /// No answer within [`NODE_TIMEOUT`].
    #[error("the node did not answer in time")]
    Timeout,
    /// The whole listing reached [`OVERALL_TIMEOUT`] before this node answered.
    #[error("the listing ran out of time before this node answered")]
    Deadline,
    /// The task that asked the node ended without an answer.
    #[error("the listing failed")]
    Lost,
}

/// Lists containers across nodes.
#[derive(Debug, Clone)]
pub struct FleetContainers {
    pub rpc: NodeRpc,
    /// Server-wide turns: at most [`MAX_FANOUTS`] listings at once.
    turns: Arc<Semaphore>,
}

impl FleetContainers {
    /// A lister over `rpc` with its own server-wide limit.
    #[must_use]
    pub fn new(rpc: NodeRpc) -> Self {
        Self { rpc, turns: Arc::new(Semaphore::new(MAX_FANOUTS)) }
    }

    /// The containers of every node in `nodes`, in the order given, asked
    /// for `principal` (the agent checks the command's signature).
    /// [`FanOutBusy`] when no turn came within [`FANOUT_WAIT`].
    pub async fn list(&self, nodes: Vec<NodeTarget>, principal: &str) -> Result<Vec<NodeContainers>, FanOutBusy> {
        // The semaphore is never closed: an error is only the wait running out.
        let turn = tokio::time::timeout(FANOUT_WAIT, self.turns.clone().acquire_owned()).await;
        let Ok(Ok(_turn)) = turn else { return Err(FanOutBusy) };

        let rpc = self.rpc.clone();
        let principal: Arc<str> = Arc::from(principal);

        let rows = fan_out(nodes, FanOutLimits::default(), move |id| {
            let rpc = rpc.clone();
            let principal = principal.clone();

            async move {
                let command =
                    Command::ContainerAction(ContainerAction { op: "list".into(), ..ContainerAction::default() });

                rpc.call(id, &principal, command, NODE_TIMEOUT).await
            }
        })
        .await;

        Ok(rows)
    }
}

/// Runs `ask` for every node, at most `limits.concurrency` at a time and
/// each within `limits.per_node`, and returns the answers in the order of
/// `nodes`. Nodes still unanswered after `limits.overall` are marked as
/// timed out and their requests dropped.
pub async fn fan_out<F, Fut, E>(nodes: Vec<NodeTarget>, limits: FanOutLimits, ask: F) -> Vec<NodeContainers>
where
    F: Fn(ServerId) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<Value, E>> + Send + 'static,
    E: Display + Send + 'static,
{
    let gate = Arc::new(Semaphore::new(limits.concurrency.max(1)));
    let timeout = limits.per_node;
    let ask = Arc::new(ask);
    let mut tasks = JoinSet::new();

    for (i, node) in nodes.iter().enumerate() {
        let (gate, ask, id) = (gate.clone(), ask.clone(), node.id);

        tasks.spawn(async move {
            // The semaphore is never closed, so acquiring only waits.
            let _permit = gate.acquire_owned().await;

            let answer = match tokio::time::timeout(timeout, (*ask)(id)).await {
                Ok(answer) => answer.map_err(ListingError::Node),
                Err(_) => Err(ListingError::Timeout),
            };

            (i, answer)
        });
    }

    let mut answers: Vec<Option<Result<Value, ListingError<E>>>> =
        std::iter::repeat_with(|| None).take(nodes.len()).collect();

    let deadline = tokio::time::sleep(limits.overall);
    tokio::pin!(deadline);
    let mut ran_out = false;

    loop {
        tokio::select! {
            joined = tasks.join_next() => match joined {
                None => break,
                Some(Ok((i, answer))) => {
                    if let Some(slot) = answers.get_mut(i) {
                        *slot = Some(answer);
                    }
                }
                Some(Err(e)) => tracing::warn!(error = %e, "a container listing task failed"),
            },
            () = &mut deadline => {
                tasks.abort_all();
                ran_out = true;
                break;
            }
        }
    }

    let missing = || if ran_out { ListingError::Deadline } else { ListingError::Lost };

    nodes.into_iter().zip(answers).map(|(node, answer)| row(node, answer.unwrap_or_else(|| Err(missing())))).collect()
}

fn row<E: Display>(node: NodeTarget, answer: Result<Value, ListingError<E>>) -> NodeContainers {
    match answer {
        Ok(Value::Array(containers)) => NodeContainers {
            node_id: node.id,
            node_name: node.name,
            ok: true,
            timed_out: false,
            error: None,
            containers,
        },
        Ok(_) => NodeContainers {
            node_id: node.id,
            node_name: node.name,
            ok: false,
            timed_out: false,
            error: Some("the node's answer is not a container list".to_owned()),
            containers: Vec::new(),
        },
        Err(e) => NodeContainers {
            node_id: node.id,
            node_name: node.name,
            ok: false,
            timed_out: matches!(e, ListingError::Timeout | ListingError::Deadline),
            error: Some(e.to_string()),
            containers: Vec::new(),
        },
    }
}

#[cfg(test)]
mod tests;
