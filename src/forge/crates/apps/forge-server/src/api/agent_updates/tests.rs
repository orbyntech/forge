use forge_core::ServerId;
use forge_core::model::AgentStatus;

use super::auto::{AutoUpdate, auto_refusal, auto_tick, load_auto, save_auto};
use super::*;

fn at(day: i64, h: i64, m: i64) -> i64 {
    // 2026-11-16 is a Monday.
    let monday = 1_794_787_200_000_i64;
    monday + day * 86_400_000 + h * 3_600_000 + m * 60_000
}

#[test]
fn windows_follow_days_and_midnight() {
    let w = AutoUpdate {
        start: "02:00".into(),
        end: "05:00".into(),
        days: vec!["tue".into()],
        batch: 1,
        ..AutoUpdate::default()
    };
    assert!(w.validate().is_ok());
    assert!(w.in_window(at(1, 3, 0)), "Tuesday 03:00");
    assert!(!w.in_window(at(0, 3, 0)), "Monday");
    assert!(!w.in_window(at(1, 5, 0)), "end is exclusive");
    let night = AutoUpdate {
        start: "23:00".into(),
        end: "01:00".into(),
        days: vec!["sat".into()],
        batch: 1,
        ..AutoUpdate::default()
    };
    assert!(night.in_window(at(5, 23, 30)), "Saturday 23:30");
    assert!(night.in_window(at(6, 0, 30)), "Sunday 00:30 belongs to Saturday's window");
    assert!(!night.in_window(at(6, 23, 30)), "Sunday night");
    let bad = AutoUpdate { start: "25:00".into(), end: "01:00".into(), batch: 1, ..AutoUpdate::default() };
    assert!(bad.validate().is_err());
}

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

fn applied(u: &forge_core::model::User, at: i64) -> crate::api::fabric_reconcile::AppliedBy {
    crate::api::fabric_reconcile::AppliedBy {
        principal: forge_core::Principal::User(u.id),
        context: forge_core::AuthzContext { mfa: true },
        at: forge_core::Timestamp(at),
    }
}

#[test]
fn automatic_rollouts_need_an_enabled_person_with_recent_mfa() {
    let now = forge_core::Timestamp(200 * 86_400_000);
    let ok = person(false);
    let fresh = now.0 - 89 * 86_400_000;
    assert_eq!(auto_refusal(Some(&ok), &applied(&ok, fresh), now), None);
    let stale = auto_refusal(Some(&ok), &applied(&ok, now.0 - 91 * 86_400_000), now).unwrap();
    assert!(stale.contains("90 days"), "{stale}");
    let off = person(true);
    assert!(auto_refusal(Some(&off), &applied(&off, fresh), now).unwrap().contains("disabled"));
    assert!(auto_refusal(None, &applied(&ok, fresh), now).unwrap().contains("no longer exists"));
}

/// A window around `now` (UTC), every day.
fn window_now(now_ms: i64) -> (String, String) {
    let m = now_ms.rem_euclid(86_400_000) / 60_000;
    let f = |m: i64| format!("{:02}:{:02}", m.rem_euclid(1440) / 60, m.rem_euclid(1440) % 60);

    (f(m - 60), f(m + 60))
}

async fn last_audit(state: &NodesState) -> forge_core::model::AuditEntry {
    use forge_core::ports::AuditRepository;
    state.store.last_entry().await.unwrap().unwrap()
}

#[tokio::test]
async fn auto_tick_refuses_and_audits_as_the_person_and_retries_a_failed_submit() {
    use forge_core::ports::{ServerRepository, UserRepository};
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
    state.store.create_server(&node).await.unwrap();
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
    state.store.create_user(&off).await.unwrap();
    save_auto(&state.nodes, &setting(applied(&off, now.0))).await.unwrap();
    auto_tick(&state.nodes).await.unwrap();
    let a = load_auto(&state.nodes).await.unwrap();
    assert!(a.last_error.as_deref().unwrap().contains("disabled"), "{a:?}");
    assert_eq!(a.last_target, None);
    let e = last_audit(&state.nodes).await;
    assert_eq!((e.action.as_str(), e.outcome), ("agent.auto_update.refused", forge_core::model::AuditOutcome::Denied));
    assert_eq!(e.details["as"], format!("user:{}", off.id));

    // MFA captured more than 90 days ago: refused.
    let on = person(false);
    state.store.create_user(&on).await.unwrap();
    save_auto(&state.nodes, &setting(applied(&on, now.0 - 91 * 86_400_000))).await.unwrap();
    auto_tick(&state.nodes).await.unwrap();
    let a = load_auto(&state.nodes).await.unwrap();
    assert!(a.last_error.as_deref().unwrap().contains("90 days"), "{a:?}");

    // Recent MFA, but no right to command the node: each refused node and
    // the failed attempt are audited as Denied, naming the person; the
    // version is not marked as tried, so the next tick tries again.
    save_auto(&state.nodes, &setting(applied(&on, now.0))).await.unwrap();
    auto_tick(&state.nodes).await.unwrap();
    let a = load_auto(&state.nodes).await.unwrap();
    assert!(a.last_error.is_some(), "{a:?}");
    assert_eq!(a.last_target, None, "a refused submit is retried");
    let e = last_audit(&state.nodes).await;
    assert_eq!((e.action.as_str(), e.outcome), ("agent.auto_update.failed", forge_core::model::AuditOutcome::Denied));
    assert_eq!(e.details["as"], format!("user:{}", on.id));
    use forge_core::ports::AuditRepository;
    let recent = state.store.recent_entries(None, 20).await.unwrap();
    assert!(
        recent.iter().any(|e| e.action == "agent.auto_update.node_refused"
            && e.details["server_id"] == node.id.to_string()
            && e.outcome == forge_core::model::AuditOutcome::Denied),
        "{recent:?}"
    );
}
