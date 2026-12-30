//! Which services move off a lost node, and where they go.

use std::collections::{HashMap, HashSet};

use forge_core::model::{
    AgentStatus, AuditOutcome, InstanceDesired, NodeFailurePolicy, Server, Service, ServiceInstance,
};
use forge_core::{DomainResult, ServerId};
use serde_json::{Value, json};

use super::acting::Acting;
use super::{AUDIT_MOVE, Fleet, ServiceReconciler};
use crate::service_jobs::{AppActionRequest, app_action_job};

/// Whether a service can run on another node without losing data: a
/// container with no volumes, no devices and no App Store env files. A
/// systemd service is never movable.
#[must_use]
pub fn movable(spec: &Value, runtime: &str) -> bool {
    let empty = |k: &str| spec.get(k).and_then(Value::as_array).is_none_or(Vec::is_empty);

    runtime == "container" && empty("volumes") && empty("devices") && empty("env_files")
}

/// The service's node failure policy: its own `on_node_failure`, else move
/// when movable and alert otherwise. A systemd service is never moved, nor is
/// an adopted one: Forge did not deploy it.
#[must_use]
pub fn policy(app: &Service) -> NodeFailurePolicy {
    let chosen = app.spec.get("on_node_failure").and_then(|v| serde_json::from_value(v.clone()).ok());

    match chosen {
        _ if app.runtime != forge_core::model::Runtime::Container || app.adopted_from.is_some() => {
            NodeFailurePolicy::Alert
        }
        Some(p) => p,
        None if movable(&app.spec, app.runtime.as_str()) => NodeFailurePolicy::Move,
        None => NodeFailurePolicy::Alert,
    }
}

/// The node a service moves to from `old`: online, not drained, Linux, in
/// the same workspace and cluster, not hosting the service yet; the one
/// with the fewest instances first.
#[must_use]
pub fn pick_target(
    old: &Server,
    servers: &[Server],
    hosting: &HashSet<ServerId>,
    load: &HashMap<ServerId, usize>,
) -> Option<ServerId> {
    servers
        .iter()
        .filter(|s| {
            s.id != old.id
                && s.workspace_id == old.workspace_id
                && s.status == AgentStatus::Online
                && !s.drained
                && crate::app_roots::supported(s)
                && (old.cluster_id.is_none() || s.cluster_id == old.cluster_id)
                && !hosting.contains(&s.id)
        })
        .min_by_key(|s| (load.get(&s.id).copied().unwrap_or(0), s.hostname.clone()))
        .map(|s| s.id)
}

/// Whose services a node runs, for [`may_replace`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hosts {
    Nothing,
    /// Only environments that are not protected.
    Open,
    /// Something of a protected environment.
    Protected,
}

/// Whether a service may leave a node of kind `old` for one of kind `new`: a
/// staging service must not land next to production by itself, nor the other
/// way round (D-353).
#[must_use]
pub fn may_replace(old: Hosts, new: Hosts) -> bool {
    new == Hosts::Nothing || (old == Hosts::Protected) == (new == Hosts::Protected)
}

impl ServiceReconciler {
    async fn hosts(&self, node: ServerId) -> DomainResult<Hosts> {
        let on = self.environments.environments_on(node).await?;

        Ok(match on.iter().any(|e| e.protected) {
            true => Hosts::Protected,
            false if on.is_empty() => Hosts::Nothing,
            false => Hosts::Open,
        })
    }

    /// The best node [`pick_target`] finds that [`may_replace`] the old one.
    async fn target(
        &self,
        fleet: &Fleet,
        siblings: &[&ServiceInstance],
        node: &Server,
    ) -> DomainResult<Option<ServerId>> {
        let servers: Vec<Server> = fleet.servers.values().cloned().collect();
        let mut ruled_out: HashSet<ServerId> = siblings.iter().map(|s| s.server_id).collect();
        let old = self.hosts(node.id).await?;

        while let Some(found) = pick_target(node, &servers, &ruled_out, &fleet.load) {
            if may_replace(old, self.hosts(found).await?) {
                return Ok(Some(found));
            }

            ruled_out.insert(found);
        }

        Ok(None)
    }

    /// Deploys the service on another node, then marks the old instance
    /// stranded. Not atomic: the new placement and its job come first, so a
    /// crash in between leaves a pending placement (shown, deployable by
    /// hand) and the old instance unmarked, which the next tick moves again.
    /// A failed submit removes the new placement (compensation).
    pub(super) async fn move_away(
        &self,
        fleet: &Fleet,
        app: &Service,
        siblings: &[&ServiceInstance],
        i: &ServiceInstance,
        node: &Server,
    ) -> DomainResult<()> {
        let Some(target) = self.target(fleet, siblings, node).await? else {
            return self.strand_only(app, i, node, Some("no other eligible node")).await;
        };

        let Some(acting) = self.deploying_as(app, i, target).await? else { return Ok(()) };
        let approver = acting.approver();
        let Acting { principal, context, mounts, .. } = acting;
        let now = self.clock.now();
        let placed = ServiceInstance {
            service_id: app.id,
            server_id: target,
            role: i.role,
            status: forge_core::model::InstanceStatus::Pending,
            state: None,
            observed_at: None,
            last_job_id: None,
            last_error: None,
            updated_at: now,
            desired: InstanceDesired::Running,
            deployed_release: None,
            exit_code: None,
        };
        self.services.put_instance(&placed).await?;

        let submitted = self
            .jobs
            .submit(
                app_action_job(AppActionRequest {
                    app,
                    server: target,
                    action: "deploy",
                    tail: 0,
                    cursor: "",
                    privileged_mounts: &mounts,
                    principal: principal.clone(),
                    context,
                    idempotency_key: Some(format!("reconcile:{}:{}:move:{target}", app.id, i.server_id)),
                    pinned_digest: None,
                })
                .automatic(),
            )
            .await;

        let job = match submitted {
            Ok(j) => j,
            Err(e) => {
                self.services.delete_instance(app.id, target).await?;

                return Err(e);
            }
        };

        // The approval moves along. It counts once this job has succeeded.
        if let Some(by) = approver {
            crate::privileged_approval::record(self.settings.as_ref(), app, target, job.id, by, now).await?;
        }

        if self.strand(app, i, node, None).await? {
            let details = json!({
                "service": app.name, "from": i.server_id, "to": target, "job_id": job.id,
                "on_behalf_of": principal.to_string(),
            });
            self.record(app, AUDIT_MOVE, AuditOutcome::Success, details).await;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use forge_core::{ServiceId, Timestamp};

    use super::super::tests::server;
    use super::*;

    #[test]
    fn only_containers_without_local_data_are_movable() {
        assert!(movable(&json!({ "image": "nginx" }), "container"));
        assert!(!movable(&json!({ "volumes": ["/srv/data:/data"] }), "container"));
        assert!(!movable(&json!({ "devices": [{ "host": "/dev/ttyUSB0" }] }), "container"));
        assert!(!movable(&json!({ "env_files": ["postgres"] }), "container"));
        assert!(!movable(&json!({}), "systemd"));
    }

    #[test]
    fn the_policy_defaults_by_movability_and_systemd_never_moves() {
        let mut app = Service {
            id: ServiceId::new(),
            workspace_id: forge_core::WorkspaceId::new(),
            environment_id: forge_core::EnvironmentId::new(),
            name: "web".into(),
            runtime: forge_core::model::Runtime::Container.into(),
            spec: json!({ "image": "nginx" }),
            env: Vec::new(),
            created_by: forge_core::Principal::User(forge_core::UserId::new()),
            created_at: Timestamp(0),
            updated_at: Timestamp(0),
            version: 0,
            source: String::new(),
            secrets_changed_at: None,
            adopted_from: None,
            adopted_id: None,
        };
        assert_eq!(policy(&app), NodeFailurePolicy::Move);

        app.spec["on_node_failure"] = json!("alert");
        assert_eq!(policy(&app), NodeFailurePolicy::Alert);

        app.spec = json!({ "volumes": ["/srv:/srv"] });
        assert_eq!(policy(&app), NodeFailurePolicy::Alert);
        app.spec["on_node_failure"] = json!("move");
        assert_eq!(policy(&app), NodeFailurePolicy::Move, "an explicit choice wins");

        app.adopted_from = Some("old-web".into());
        assert_eq!(policy(&app), NodeFailurePolicy::Alert, "not Forge's container yet");
        app.adopted_from = None;

        app.runtime = forge_core::model::Runtime::Systemd.into();
        assert_eq!(policy(&app), NodeFailurePolicy::Alert);
    }

    #[test]
    fn the_target_is_an_eligible_node_with_the_fewest_instances() {
        let old = server(ServerId::new(), AgentStatus::Offline, 0);
        let same_ws = |status| {
            let mut s = server(ServerId::new(), status, 0);
            s.workspace_id = old.workspace_id;
            s
        };
        let busy = same_ws(AgentStatus::Online);
        let idle = same_ws(AgentStatus::Online);
        let offline = same_ws(AgentStatus::Offline);
        let mut drained = same_ws(AgentStatus::Online);
        drained.drained = true;
        let mut windows = same_ws(AgentStatus::Online);
        windows.os = "windows".into();
        let foreign = server(ServerId::new(), AgentStatus::Online, 0);

        let all = vec![old.clone(), busy.clone(), idle.clone(), offline, drained, windows, foreign];
        let load = HashMap::from([(busy.id, 3), (idle.id, 1)]);

        assert_eq!(pick_target(&old, &all, &HashSet::new(), &load), Some(idle.id));
        assert_eq!(pick_target(&old, &all, &HashSet::from([idle.id]), &load), Some(busy.id));
        assert_eq!(pick_target(&old, &all, &HashSet::from([idle.id, busy.id]), &load), None);
    }

    #[test]
    fn a_service_stays_among_nodes_of_its_kind() {
        use Hosts::{Nothing, Open, Protected};

        for (old, new, may) in [
            (Open, Open, true),
            (Open, Nothing, true),
            (Open, Protected, false),
            (Protected, Protected, true),
            (Protected, Nothing, true),
            (Protected, Open, false),
        ] {
            assert_eq!(may_replace(old, new), may, "{old:?} to {new:?}");
        }
    }
}
