//! The agent hub as the node command port (refactor plan S2): feature code
//! takes `Arc<dyn NodeCommands>` and never names [`CommandQueue`].

use std::time::Duration;

use async_trait::async_trait;
use forge_core::ServerId;
use forge_core::node_commands::{NodeAnswer, NodeCommands, QueueError, SignedNodeCommand};
use serde_json::Value;

use super::CommandQueue;

#[async_trait]
impl NodeCommands for CommandQueue {
    fn enqueue(&self, server: ServerId, operation_id: &str, command: SignedNodeCommand) -> Result<(), QueueError> {
        self.try_enqueue(server, operation_id, command.into())
    }

    fn is_tracked(&self, operation_id: &str) -> bool {
        CommandQueue::is_tracked(self, operation_id)
    }

    async fn wait(&self, operation_id: &str, timeout: Duration) -> Option<NodeAnswer> {
        CommandQueue::wait(self, operation_id, timeout).await.map(NodeAnswer::from)
    }

    fn stash_transient(&self, key: &str, value: Value) {
        CommandQueue::stash_transient(self, key, value);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use forge_proto::messages::{CommandResult, SignedCommand};

    use super::*;

    fn signed() -> SignedNodeCommand {
        SignedCommand { body: vec![1], signature: vec![2], key_id: "k".into() }.into()
    }

    #[tokio::test]
    async fn a_command_sent_through_the_port_is_delivered_and_answered() {
        let hub = Arc::new(CommandQueue::new());
        let port: Arc<dyn NodeCommands> = hub.clone();
        let server = ServerId::new();
        port.enqueue(server, "op-1", signed()).unwrap();

        assert!(port.is_tracked("op-1"));
        let taken = hub.take(server, 10);
        assert_eq!(taken, vec![SignedCommand { body: vec![1], signature: vec![2], key_id: "k".into() }]);

        let answer = CommandResult { operation_id: "op-1".into(), ok: true, output: "{}".into(), ..Default::default() };
        assert!(hub.resolve(server, answer));
        let got = port.wait("op-1", Duration::from_secs(5)).await.unwrap();

        assert!(got.ok);
        assert_eq!(got.output, "{}");
        assert!(!port.is_tracked("op-1"));
    }

    #[test]
    fn a_full_queue_refuses_with_the_same_message() {
        let hub = CommandQueue::new();
        let server = ServerId::new();

        for i in 0..256 {
            NodeCommands::enqueue(&hub, server, &format!("op-{i}"), signed()).unwrap();
        }

        let err = NodeCommands::enqueue(&hub, server, "op-full", signed()).unwrap_err();
        assert_eq!(err, QueueError::Full);
        assert_eq!(err.to_string(), "too many pending commands for this server");
        assert_eq!(hub.enqueue(server, "op-old", signed().into()).unwrap_err(), err.to_string());
    }
}
