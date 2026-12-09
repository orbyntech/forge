//! The automatic update loop against a full control plane; the pure rules
//! are tested in `forge_nodes::agent_updates`.

use forge_core::ServerId;
use forge_core::model::AgentStatus;
use forge_core::node_jobs::AppliedBy;
use forge_core::ports::AuditRepository;
use forge_nodes::agent_updates::AutoUpdate;

fn person(disabled: bool) -> forge_core::model::User {
    forge_core::model::User {
        id: forge_core::UserId::new(),
        username: None,
        email: Some(format!("p{}@example.com", forge_core::UserId::new())),
        display_name: "P".into(),
        password_hash: None,
        totp_secret_sealed: None,
        oidc_subject: None,
        disabled,
        created_at: forge_core::Timestamp(0),
    }
}

fn applied(u: &forge_core::model::User, at: i64) -> AppliedBy {
    AppliedBy {
        principal: forge_core::Principal::User(u.id),
        context: forge_core::AuthzContext { mfa: true },
        at: forge_core::Timestamp(at),
    }
}

/// A window around `now` (UTC), every day.
fn window_now(now_ms: i64) -> (String, String) {
    let m = now_ms.rem_euclid(86_400_000) / 60_000;
    let f = |m: i64| format!("{:02}:{:02}", m.rem_euclid(1440) / 60, m.rem_euclid(1440) % 60);

    (f(m - 60), f(m + 60))
}

/// The audit log as the audit API reads it (the nodes area only writes it).
fn audit_log(state: &crate::state::AppState) -> &dyn AuditRepository {
    &state.platform.store
}

async fn last_audit(state: &crate::state::AppState) -> forge_core::model::AuditEntry {
    audit_log(state).last_entry().await.unwrap().unwrap()
}

#[tokio::test]
async fn auto_tick_refuses_and_audits_as_the_person_and_retries_a_failed_submit() {
    let dir = tempfile::tempdir().unwrap();

    // Agent builds to hand out: without them no node is eligible.
    let dist = dir.path().join("dist");
    std::fs::create_dir_all(&dist).unwrap();

    for bin in ["forge-agent-linux-x86_64", "forge-agent-helper-linux-x86_64"] {
        std::fs::write(dist.join(bin), bin).unwrap();
    }

    let config = crate::config::ServerConfig {
        data_dir: dir.path().to_path_buf(),
        agent_dist_dir: Some(dist),
        cookie_secure: false,
        jobs: crate::config::JobSettings { lease_secs: 5, concurrency: 4, poll_ms: 50 },
        ..crate::config::ServerConfig::default()
    };
    let state = crate::state::Services::build(config).await.unwrap();
    let init =
        crate::bootstrap::init_admin(&state, None, Some("admin@example.com"), "Admin", "a-long-pass-phrase-1", false)
            .await
            .unwrap();
    let now = state.clock.now();
    let updates = &state.nodes.agent_updates;

    // One outdated, online Linux node.
    let node = forge_core::model::Server {
        id: ServerId::new(),
        workspace_id: init.workspace_id,
        environment_id: None,
        cluster_id: None,
        role: forge_core::model::NodeRole::default(),
        display_name: None,
        hostname: "auto-a".into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0.0.1-old".into(),
        status: AgentStatus::Online,
        last_seen_at: Some(now),
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: now,
    };
    state.nodes.servers.create_server(&node).await.unwrap();
    let (start, end) = window_now(now.0);
    let setting = |by| AutoUpdate {
        enabled: true,
        start: start.clone(),
        end: end.clone(),
        batch: 1,
        enabled_by: Some(by),
        ..AutoUpdate::default()
    };

    // A disabled person: refused, audited as them, nothing recorded as tried.
    let off = person(true);
    state.nodes.users.create_user(&off).await.unwrap();
    updates.save_auto(&setting(applied(&off, now.0))).await.unwrap();
    updates.auto_tick().await.unwrap();
    let a = updates.load_auto().await.unwrap();
    assert!(a.last_error.as_deref().unwrap().contains("disabled"), "{a:?}");
    assert_eq!(a.last_target, None);
    let e = last_audit(&state).await;
    assert_eq!((e.action.as_str(), e.outcome), ("agent.auto_update.refused", forge_core::model::AuditOutcome::Denied));
    assert_eq!(e.details["as"], format!("user:{}", off.id));

    // MFA captured more than 90 days ago: refused.
    let on = person(false);
    state.nodes.users.create_user(&on).await.unwrap();
    updates.save_auto(&setting(applied(&on, now.0 - 91 * 86_400_000))).await.unwrap();
    updates.auto_tick().await.unwrap();
    let a = updates.load_auto().await.unwrap();
    assert!(a.last_error.as_deref().unwrap().contains("90 days"), "{a:?}");

    // Recent MFA, but no right to command the node: each refused node and
    // the failed attempt are audited as Denied, naming the person; the
    // version is not marked as tried, so the next tick tries again.
    updates.save_auto(&setting(applied(&on, now.0))).await.unwrap();
    updates.auto_tick().await.unwrap();
    let a = updates.load_auto().await.unwrap();
    assert!(a.last_error.is_some(), "{a:?}");
    assert_eq!(a.last_target, None, "a refused submit is retried");
    let e = last_audit(&state).await;
    assert_eq!((e.action.as_str(), e.outcome), ("agent.auto_update.failed", forge_core::model::AuditOutcome::Denied));
    assert_eq!(e.details["as"], format!("user:{}", on.id));
    let recent = audit_log(&state).recent_entries(None, 20).await.unwrap();
    assert!(
        recent.iter().any(|e| e.action == "agent.auto_update.node_refused"
            && e.details["server_id"] == node.id.to_string()
            && e.outcome == forge_core::model::AuditOutcome::Denied),
        "{recent:?}"
    );
}
