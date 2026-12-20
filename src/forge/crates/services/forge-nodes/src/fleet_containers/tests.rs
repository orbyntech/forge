use serde_json::json;

use super::*;

fn node(name: &str) -> NodeTarget {
    NodeTarget { id: ServerId::new(), name: name.to_owned() }
}

#[tokio::test]
async fn answers_keep_node_order_and_slow_nodes_time_out() {
    let nodes = vec![node("lab-a"), node("lab-b"), node("lab-c")];
    let (slow, failing) = (nodes[1].id, nodes[2].id);

    let limits =
        FanOutLimits { concurrency: 2, per_node: Duration::from_millis(200), overall: Duration::from_secs(10) };
    let rows = fan_out(nodes.clone(), limits, move |id| async move {
        if id == slow {
            tokio::time::sleep(Duration::from_secs(5)).await;
        }

        if id == failing {
            return Err("docker is not running".to_owned());
        }

        Ok(json!([{ "id": "abc", "name": "web" }]))
    })
    .await;

    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].node_name, "lab-a");
    assert!(rows[0].ok);
    assert_eq!(rows[0].containers.len(), 1);
    assert!(!rows[1].ok, "the slow node timed out");
    assert!(rows[1].error.as_deref().is_some_and(|e| e.contains("in time")));
    assert!(rows[1].timed_out);
    assert!(!rows[2].timed_out, "a node error is not a timeout");
    assert_eq!(rows[2].error.as_deref(), Some("docker is not running"));
    assert!(rows[2].containers.is_empty());
}

#[tokio::test]
async fn a_non_list_answer_is_an_error_row() {
    let limits = FanOutLimits { concurrency: 1, per_node: Duration::from_secs(1), overall: Duration::from_secs(10) };
    let rows = fan_out(vec![node("lab-a")], limits, |_| async { Ok::<_, String>(json!({ "x": 1 })) }).await;

    assert!(!rows[0].ok);
    assert!(rows[0].error.is_some());
}

#[tokio::test]
async fn the_overall_deadline_returns_what_answered_and_marks_the_rest() {
    let nodes = vec![node("lab-a"), node("lab-b"), node("lab-c")];
    let fast = nodes[0].id;

    // Each node alone would answer in time; together they cannot.
    let limits = FanOutLimits { concurrency: 1, per_node: Duration::from_secs(5), overall: Duration::from_millis(300) };
    let rows = fan_out(nodes, limits, move |id| async move {
        if id != fast {
            tokio::time::sleep(Duration::from_secs(2)).await;
        }

        Ok::<_, String>(json!([]))
    })
    .await;

    assert!(rows[0].ok, "the first node answered");
    assert!(rows[1..].iter().all(|r| !r.ok && r.timed_out), "{rows:?}");
    assert!(rows[2].error.as_deref().is_some_and(|e| e.contains("ran out of time")));
}
