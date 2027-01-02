use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use forge_core::clock::SystemClock;
use forge_core::model::NodeRole;
use forge_core::node_commands::{NodeAnswer, NodeCommands, QueueError, SignedNodeCommand};
use forge_core::{ServerId, Timestamp, WorkspaceId};
use forge_proto::CommandSigner;
use forge_proto::messages::ContainerAction;
use serde_json::json;

use super::*;

/// A node that gives one fixed answer and counts what it was sent.
#[derive(Debug, Default)]
struct FakeNode {
    answer: Option<NodeAnswer>,
    sent: Mutex<usize>,
}

#[async_trait]
impl NodeCommands for FakeNode {
    fn enqueue(&self, _: ServerId, _: &str, _: SignedNodeCommand) -> Result<(), QueueError> {
        *self.sent.lock().unwrap() += 1;

        Ok(())
    }

    fn is_tracked(&self, _: &str) -> bool {
        false
    }

    async fn wait(&self, _: &str, _: Duration) -> Option<NodeAnswer> {
        self.answer.clone()
    }

    fn stash_transient(&self, _: &str, _: Value) {}
}

fn server(status: AgentStatus) -> Server {
    Server {
        id: ServerId::new(),
        workspace_id: WorkspaceId::new(),
        environment_id: None,
        cluster_id: None,
        role: NodeRole::Worker,
        display_name: None,
        hostname: "lab-a".into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status,
        last_seen_at: None,
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: Timestamp(1),
    }
}

/// The answer to one `list`, and how many commands the node was sent.
async fn ask(status: AgentStatus, answer: Option<NodeAnswer>) -> (ContainerAnswer, usize) {
    let node = Arc::new(FakeNode { answer, sent: Mutex::new(0) });
    let signer = Arc::new(CommandSigner::generate().unwrap());
    let reads = ContainerReads { rpc: NodeRpc { hub: node.clone(), signer, clock: Arc::new(SystemClock) } };
    let command = Command::ContainerAction(ContainerAction { op: "list".into(), ..ContainerAction::default() });
    let got = reads.answer(&server(status), "user:x", command).await;
    let sent = *node.sent.lock().unwrap();

    (got, sent)
}

fn said(ok: bool, output: &str, error: &str) -> Option<NodeAnswer> {
    Some(NodeAnswer { ok, output: output.into(), error: error.into(), ..NodeAnswer::default() })
}

#[tokio::test]
async fn a_read_answers_with_json_or_plain_text_and_no_job() {
    let (json_answer, sent) = ask(AgentStatus::Online, said(true, r#"[{"id":"a"}]"#, "")).await;
    assert_eq!(sent, 1);
    assert_eq!(
        serde_json::to_value(&json_answer).unwrap(),
        json!({ "job_id": null, "status": "succeeded", "result": [{ "id": "a" }] })
    );

    let (text, _) = ask(AgentStatus::Online, said(true, "plain text", "")).await;
    assert_eq!(text.result, Some(json!("plain text")));
}

#[tokio::test]
async fn a_failure_and_a_silent_node_are_answers_too() {
    let (failed, _) = ask(AgentStatus::Online, said(false, "", "no such container")).await;
    assert_eq!(
        serde_json::to_value(&failed).unwrap(),
        json!({ "job_id": null, "status": "failed", "error": "no such container" })
    );

    let (silent, _) = ask(AgentStatus::Online, None).await;
    assert_eq!(silent.error.as_deref(), Some("the node did not answer in time"));
}

#[tokio::test]
async fn a_node_that_is_away_or_revoked_is_sent_nothing() {
    for (status, why) in [
        (AgentStatus::Offline, "the node is not connected"),
        (AgentStatus::Pending, "the node is not connected"),
        (AgentStatus::Revoked, "the node is revoked"),
    ] {
        let (got, sent) = ask(status, said(true, "[]", "")).await;
        assert_eq!((got.status, got.error.as_deref(), sent), (AnswerStatus::Failed, Some(why), 0));
    }
}

#[test]
fn only_plain_container_reads_skip_the_job() {
    let payload = |command: Value| json!({ "command": command });

    for op in CONTAINER_READ {
        assert!(answers_without_job(&payload(json!({ "type": "container", "op": op }))), "{op}");
    }

    let reveal = payload(json!({ "type": "container", "op": "inspect", "reveal_env": true }));
    assert!(is_container_read(&reveal) && !answers_without_job(&reveal));

    for command in [
        json!({ "type": "container", "op": "restart" }),
        json!({ "type": "container" }),
        json!({ "type": "ping" }),
        json!({ "type": "dns", "op": "list" }),
    ] {
        assert!(!is_container_read(&payload(command.clone())), "{command}");
    }
}
