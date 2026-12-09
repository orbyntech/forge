//! Schedules, back-off and reset of the fabric reconciler.

use forge_core::ClusterId;

use super::*;

#[test]
fn backoff_grows_to_fifteen_minutes() {
    assert_eq!(backoff_ms(1), 30_000);
    assert_eq!(backoff_ms(2), 60_000);
    assert_eq!(backoff_ms(5), 480_000);
    assert_eq!(backoff_ms(6), MAX_BACKOFF_MS);
    assert_eq!(backoff_ms(40), MAX_BACKOFF_MS);
}

fn node(next_at: i64, key: Option<&str>, missing: &[&str]) -> NodeState {
    NodeState {
        state: if missing.is_empty() { "ok" } else { "waiting" }.into(),
        next_at,
        public_key: key.map(str::to_owned),
        missing_keys: missing.iter().map(|m| (*m).to_owned()).collect(),
        ..NodeState::default()
    }
}

/// Issue #10: two fresh nodes, one apply. Node `b` is planned before `c`
/// has a key; it must be due again in the same apply once `c` reports
/// its key, not ten minutes later.
#[test]
fn a_node_planned_without_a_peer_key_is_due_once_the_key_appears() {
    let now = 1_000;
    let later = now + RECHECK_MS;

    // After b's step: b waits for c, c has not run yet.
    let mut states =
        BTreeMap::from([("b".to_owned(), node(later, Some("KB"), &["c"])), ("c".to_owned(), node(0, None, &[]))]);
    assert!(!due(&states["b"], &states, now), "nothing new for b yet");
    assert!(due(&states["c"], &states, now));

    // c's step reports its key (and c was planned with b's).
    states.insert("c".to_owned(), node(later, Some("KC"), &[]));
    assert!(due(&states["b"], &states, now), "c's key arrived: b is due now");
    assert!(!due(&states["c"], &states, now), "c had every key");

    // b re-planned with c's key: both settle until the recheck.
    states.insert("b".to_owned(), node(later, Some("KB"), &[]));
    assert!(!due(&states["b"], &states, now) && !due(&states["c"], &states, now));
    assert!(due(&states["b"], &states, later), "the periodic recheck still runs");
}

#[test]
fn a_peer_unreachable_for_other_reasons_does_not_retrigger() {
    // NAT-only peers are `unreachable` but not missing a key: no busy loop.
    let mut b = node(5_000, Some("KB"), &[]);
    b.unreachable = vec!["c".into()];
    let states = BTreeMap::from([("b".to_owned(), b.clone()), ("c".to_owned(), node(5_000, Some("KC"), &[]))]);
    assert!(!due(&b, &states, 1_000));
}

#[test]
fn an_unsupported_network_is_retried_only_when_docker_changes() {
    let ns = NodeState {
        network: Some(NETWORK_UNSUPPORTED.into()),
        docker_version: Some("27.5.1".into()),
        ..NodeState::default()
    };

    assert!(!docker_changed(&ns, Some("27.5.1")));
    assert!(!docker_changed(&ns, None));
    assert!(docker_changed(&ns, Some("28.1.0")));

    let ok = NodeState { network: Some(NETWORK_OK.into()), ..ns };
    assert!(!docker_changed(&ok, Some("28.1.0")));
}

#[test]
fn old_status_without_missing_keys_still_parses() {
    let s = node_states(&json!({ "nodes": { "a": { "state": "waiting", "next_at": 7, "unreachable": ["b"] } } }));
    assert!(s["a"].missing_keys.is_empty());
}

#[test]
fn reset_retries_failed_nodes_now_and_keeps_their_keys() {
    let mut rec = FabricRecord {
        cluster_id: ClusterId::new(),
        spec: json!({}),
        pins: json!([]),
        leases: json!([]),
        status: json!({ "nodes": {
            "a": { "state": "failed", "attempts": 8, "next_at": 9_999_999, "public_key": "K" },
            "b": { "state": "ok", "attempts": 0, "next_at": 5_000 }
        }}),
        updated_at: forge_core::Timestamp(0),
    };
    reset(&mut rec, Some("a"));
    let s = node_states(&rec.status);
    assert_eq!(s["a"].state, "retrying");
    assert_eq!((s["a"].attempts, s["a"].next_at), (0, 0));
    assert_eq!(s["a"].public_key.as_deref(), Some("K"), "the node keeps its key");
    assert_eq!(s["b"].next_at, 5_000, "other nodes untouched");
    reset(&mut rec, None);
    assert_eq!(node_states(&rec.status)["b"].next_at, 0);
}
