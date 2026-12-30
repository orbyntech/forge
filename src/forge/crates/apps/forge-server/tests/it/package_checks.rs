//! The automatic version checks (`forge_nodes::package_updates`): a check
//! runs as the last job's principal and is not repeated within the hour.

use std::collections::BTreeMap;

use forge_core::model::*;
use forge_core::ports::{InstallationRepository, JobRepository, ServerRepository};
use forge_core::*;
use serde_json::json;

use crate::common::*;

#[tokio::test]
async fn a_planned_check_is_queued_once() {
    let h = start().await;
    let state = &h.app.state;
    let ws: WorkspaceId = h.default_org.parse().unwrap();
    let now = state.clock.now();
    let server = Server {
        id: ServerId::new(),
        workspace_id: ws,
        environment_id: None,
        cluster_id: None,
        role: NodeRole::Worker,
        display_name: None,
        hostname: "lab-a".into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status: AgentStatus::Offline,
        last_seen_at: None,
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: now,
    };
    state.store.create_server(&server).await.unwrap();
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, me) = admin.get("/api/v1/me").await;
    let who = Principal::User(me["user"]["id"].as_str().unwrap().parse().unwrap());

    // The install that put the package there.
    let install = NewJob {
        kind: "package.action".into(),
        workspace_id: Some(ws),
        resource: EntityRef::server(server.id),
        principal: who.clone(),
        context: AuthzContext::default(),
        idempotency_key: None,
        payload: json!({ "action": "install" }),
        max_attempts: 1,
    };
    let (install, _) = state.store.insert_job(install, now).await.unwrap();
    let mut inst = Installation {
        id: InstallationId::new(),
        workspace_id: ws,
        server_id: server.id,
        package: "nginx".into(),
        version: "distro".into(),
        params: BTreeMap::new(),
        status: InstallationStatus::Installed,
        state: None,
        observed_at: None,
        env: BTreeMap::new(),
        last_job_id: Some(install.id),
        last_error: None,
        versions: None,
        update_policy: UpdatePolicy::Notify,
        created_at: now,
        updated_at: now,
    };
    state.store.put_installation(&inst).await.unwrap();
    let updates = &state.nodes.package_updates;

    assert!(updates.check(inst.id).await.unwrap());
    let filter = JobFilter { kind: Some("package.action".into()), limit: 10, ..JobFilter::default() };
    let jobs = state.store.list_jobs(&filter).await.unwrap();
    let check = jobs.iter().find(|j| j.payload["action"] == "versions").unwrap();
    assert_eq!(check.principal, who, "as whoever ran the last job");

    // The job records itself on the installation when it starts. A restart
    // plans the same check again: it is not queued twice.
    let queued = NewJob {
        kind: "package.action".into(),
        workspace_id: Some(ws),
        resource: EntityRef::server(server.id),
        principal: who,
        context: AuthzContext::default(),
        idempotency_key: None,
        payload: json!({ "action": "versions" }),
        max_attempts: 1,
    };
    let ahead = now.plus(std::time::Duration::from_secs(86_400));
    let (open, _) = state.store.insert_job(queued, ahead).await.unwrap();
    inst.last_job_id = Some(open.id);
    state.store.put_installation(&inst).await.unwrap();
    assert!(!updates.check(inst.id).await.unwrap());

    // Removed since it was planned.
    state.store.delete_installation(inst.id).await.unwrap();
    assert!(!updates.check(inst.id).await.unwrap());
}
