//! Runs alert evaluation (#11, D-087) every `[alerts] evaluate_interval_ms`.
//!
//! Evidence comes from [`ControlPlaneSource`]. The control plane computes
//! some subjects itself on every pass (D-118): each node's agent status
//! (`node.agent.status`) and agent certificate (`node.cert.expires_in_days`),
//! each service instance's state and deployment status
//! (`app.instance.state`, `app.deploy.status`, the latter also for each
//! service's newest release rollout), each package installation's
//! state, status and offered update (`package.state`, `package.status`,
//! `package.update`) and each ingress
//! certificate's expiry and state (`tls.cert.*`). Every other subject
//! comes from observations (D-085): health states and node measurements
//! such as `node.cpu.percent`.
//!
//! The states of instances and packages are what a node reported last, so
//! they count for [`STATE_FRESH_MS`] after that and are unknown later
//! (D-352): a state nobody confirms any more proves nothing.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use crate::catalog::{
    APP_DEPLOY_STATUS, NODE_AGENT_STATUS, NODE_CERT_EXPIRES, PACKAGE_STATE, PACKAGE_STATUS, PACKAGE_UPDATE,
    SERVICE_INSTANCE_STATE, TAG_WATCH_FAILURES, TLS_CERT_EXPIRES, TLS_CERT_STATE,
};
use crate::certificates::{Watched, WatchedCertificates};
use crate::{Evaluator, SeriesSample, SeriesSource, rollouts};
use async_trait::async_trait;
use forge_catalog::versions::UpdateKind;
use forge_core::alerts::{NewestRollouts, TagWatchFailures};
use forge_core::model::{AgentStatus, Installation, InstanceDesired, Server, Service, ServiceInstance};
use forge_core::observation::ObservationQuery;
use forge_core::package_versions::{PackageVersionRepository, UpdateNotice};
use forge_core::ports::{InstallationRepository, ServerRepository, ServiceRepository};
use forge_core::service_copies::{STATE_FRESH_MS, STATE_MISSING};
use forge_core::{Clock, DomainResult, EntityKind, EntityRef, ServiceId, Timestamp};
use forge_rules::{Sample, Value};
use tokio::sync::watch;

const DAY_MS: f64 = 86_400_000.0;

/// Evidence the control plane has without asking a node.
#[derive(Debug, Clone)]
pub struct ControlPlaneSource {
    pub servers: Arc<dyn ServerRepository>,
    pub services: Arc<dyn ServiceRepository>,
    pub installations: Arc<dyn InstallationRepository>,
    /// Which updates somebody skipped or put off.
    pub update_notices: Arc<dyn PackageVersionRepository>,
    pub certificates: WatchedCertificates,
    pub observations: Arc<dyn ObservationQuery>,
    pub tag_watch: Arc<dyn TagWatchFailures>,
    pub rollouts: Arc<dyn NewestRollouts>,
    pub clock: Arc<dyn Clock>,
    /// Time between two evaluation passes.
    pub interval: Duration,
}

/// One pass's time and how long its evidence counts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pass {
    now: i64,
    valid_ms: i64,
}

impl Pass {
    #[cfg(test)]
    pub(crate) const fn at(now: i64) -> Self {
        Self { now, valid_ms: 30_000 }
    }

    pub(crate) fn sample(
        self,
        resource: EntityRef,
        server: Option<forge_core::ServerId>,
        value: Option<Value>,
    ) -> SeriesSample {
        SeriesSample { resource, server, sample: Sample { at: self.now, valid_until: self.now + self.valid_ms, value } }
    }

    /// A state a node reported at `at`: current for a while, then only what
    /// was last known, with the time it ended.
    fn reported(
        self,
        resource: EntityRef,
        server: forge_core::ServerId,
        at: Option<Timestamp>,
        value: Option<Value>,
    ) -> SeriesSample {
        // The node never reported one.
        let Some(at) = at else { return self.sample(resource, Some(server), None) };
        let until = at.0 + STATE_FRESH_MS;

        if self.now < until {
            return self.sample(resource, Some(server), value);
        }

        SeriesSample { resource, server: Some(server), sample: Sample { at: at.0, valid_until: until, value } }
    }

    fn days_until(self, t: Timestamp) -> Value {
        #[allow(clippy::cast_precision_loss, reason = "millisecond spans fit an f64 exactly enough for days")]
        let days = (t.0 - self.now) as f64 / DAY_MS;
        Value::Num((days * 1000.0).round() / 1000.0)
    }
}

/// A recorded state as evidence: missing or empty is unknown.
pub(crate) fn state_value(s: Option<&str>) -> Option<Value> {
    s.filter(|s| !s.is_empty()).map(|s| Value::State(s.to_owned()))
}

/// `node.agent.status` and `node.cert.expires_in_days` of every node that
/// is not revoked.
fn server_samples(servers: &[Server], subject: &str, p: Pass) -> Vec<SeriesSample> {
    servers
        .iter()
        .filter(|s| s.status != AgentStatus::Revoked)
        .filter_map(|s| {
            let value = if subject == NODE_AGENT_STATUS {
                Some(Value::State(s.status.as_str().into()))
            } else {
                // A node that never received a certificate has no expiry.
                Some(p.days_until(s.cert_not_after?))
            };

            Some(p.sample(EntityRef::new(EntityKind::Server, s.id), None, value))
        })
        .collect()
}

/// Whether systemd says the unit is stopped although Forge wants it running.
fn stopped_behind(i: &ServiceInstance) -> bool {
    matches!(i.state.as_deref(), Some("inactive" | "not_found")) && i.desired == InstanceDesired::Running
}

/// The state rules compare. systemd calls a unit that was stopped by hand
/// `inactive`, as one Forge stopped; when Forge wants the service running it
/// counts as `failed`, so "Instance failed" fires for it too (D-298), unless
/// it is a task that ends (`tasks`). A container that is gone, or that never
/// started, counts as `exited` like one that stopped (D-352).
fn instance_state<'a>(i: &'a ServiceInstance, tasks: &HashSet<ServiceId>) -> Option<&'a str> {
    match i.state.as_deref() {
        Some(_) if stopped_behind(i) => Some(if tasks.contains(&i.service_id) { "inactive" } else { "failed" }),
        Some(STATE_MISSING | "dead" | "created" | "removing") => Some("exited"),
        s => s,
    }
}

/// `app.instance.state`: one series per instance (the service on one node).
fn instance_samples(instances: &[ServiceInstance], tasks: &HashSet<ServiceId>, p: Pass) -> Vec<SeriesSample> {
    instances
        .iter()
        .map(|i| {
            let resource = EntityRef::new(EntityKind::Service, i.service_id);
            p.reported(resource, i.server_id, i.observed_at, state_value(instance_state(i, tasks)))
        })
        .collect()
}

/// Whether the service's restart policy leaves it stopped after a clean end.
fn is_task(app: &Service) -> bool {
    match app.spec["restart_policy"].as_str() {
        Some(policy) => matches!(policy, "no" | "on-failure"),
        None => app.spec["restart"].as_bool() == Some(false),
    }
}

/// `package.state` and `package.status`: one series per installation.
fn installation_samples(installs: &[Installation], subject: &str, p: Pass) -> Vec<SeriesSample> {
    installs
        .iter()
        .map(|i| {
            let resource = EntityRef::new(EntityKind::Installation, i.id);

            if subject == PACKAGE_STATE {
                p.reported(resource, i.server_id, i.observed_at, state_value(i.state.as_deref()))
            } else {
                p.sample(resource, Some(i.server_id), state_value(Some(i.status.as_str())))
            }
        })
        .collect()
}

/// `package.update`: one series per installation whose versions are known.
fn update_samples(installs: &[Installation], notices: &[UpdateNotice], p: Pass) -> Vec<SeriesSample> {
    installs
        .iter()
        .filter_map(|i| {
            let (pkg, v) = (forge_catalog::find(&i.package)?, i.versions.as_ref()?);
            let quiet = notices.iter().any(|n| n.installation_id == i.id && n.is_quiet(&v.candidate, Timestamp(p.now)));
            let kind = forge_catalog::update_kind(pkg, &v.installed, &v.candidate).filter(|_| !quiet);
            let state = state_value(Some(kind.map_or("none", UpdateKind::as_str)));

            Some(p.sample(EntityRef::new(EntityKind::Installation, i.id), Some(i.server_id), state))
        })
        .collect()
}

/// `tls.cert.expires_in_days` and `tls.cert.state`: one series for each
/// certificate. One that is not there yet has no days left to count.
fn certificate_samples(certs: Vec<Watched>, subject: &str, p: Pass) -> Vec<SeriesSample> {
    certs
        .into_iter()
        .map(|c| {
            let value = match subject {
                TLS_CERT_STATE => state_value(Some(c.state.as_str())),
                _ => c.ends_at.map(|t| p.days_until(t)),
            };

            p.sample(c.resource, c.server, value)
        })
        .collect()
}

impl ControlPlaneSource {
    /// The state of every instance as its node reported it.
    async fn instance_states(&self, p: Pass) -> DomainResult<Vec<SeriesSample>> {
        let instances = self.services.list_all_instances(None).await?;
        let stopped: Vec<ServiceId> = instances.iter().filter(|i| stopped_behind(i)).map(|i| i.service_id).collect();

        let tasks: HashSet<ServiceId> = if stopped.is_empty() {
            HashSet::new()
        } else {
            self.services.get_services(&stopped).await?.iter().filter(|a| is_task(a)).map(|a| a.id).collect()
        };

        Ok(instance_samples(&instances, &tasks, p))
    }
}

#[async_trait]
impl SeriesSource for ControlPlaneSource {
    async fn latest(&self, subject: &str) -> DomainResult<Vec<SeriesSample>> {
        // The values are current as of this pass; they count until two
        // passes later, so a slow pass never reads as missing evidence.
        let p =
            Pass { now: self.clock.now().0, valid_ms: i64::try_from(self.interval.as_millis()).unwrap_or(15_000) * 2 };

        match subject {
            NODE_AGENT_STATUS | NODE_CERT_EXPIRES => {
                Ok(server_samples(&self.servers.list_servers(None).await?, subject, p))
            }
            SERVICE_INSTANCE_STATE => self.instance_states(p).await,
            APP_DEPLOY_STATUS => Ok(rollouts::deploy_samples(
                &self.services.list_all_instances(None).await?,
                &self.rollouts.newest_rollouts().await?,
                p,
            )),
            PACKAGE_STATE | PACKAGE_STATUS => {
                Ok(installation_samples(&self.installations.list_installations(None).await?, subject, p))
            }
            PACKAGE_UPDATE => Ok(update_samples(
                &self.installations.list_installations(None).await?,
                &self.update_notices.update_notices().await?,
                p,
            )),
            TLS_CERT_EXPIRES | TLS_CERT_STATE => {
                Ok(certificate_samples(self.certificates.list(None, Timestamp(p.now)).await?, subject, p))
            }
            TAG_WATCH_FAILURES => Ok(self
                .tag_watch
                .tag_watch_failures()
                .await?
                .into_iter()
                .map(|(id, failures)| {
                    p.sample(EntityRef::new(EntityKind::Service, id), None, Some(Value::Num(f64::from(failures))))
                })
                .collect()),
            _ => observed(self.observations.as_ref(), subject).await,
        }
    }
}

/// Observations (D-085) of one subject: health states and measurements.
/// Each value counts until its `fresh_until`; an unknown value is no
/// evidence.
async fn observed(observations: &dyn ObservationQuery, subject: &str) -> DomainResult<Vec<SeriesSample>> {
    use forge_core::observation::{ObservationFilter, ObservedValue};
    let filter = ObservationFilter { subject_prefix: Some(subject.to_owned()), ..ObservationFilter::default() };
    let rows = observations.latest(&filter, 10_000).await?;

    Ok(rows
        .into_iter()
        .filter(|l| l.key.subject.as_str() == subject)
        .map(|l| {
            let value = match l.value {
                #[allow(clippy::cast_precision_loss, reason = "milli-units to a float for display and thresholds")]
                ObservedValue::Measure { milli: Some(m), .. } => Some(Value::Num(m as f64 / 1000.0)),
                v if v.is_unknown() => None,
                v => serde_json::to_value(v).ok().and_then(|j| {
                    j.get("state").and_then(serde_json::Value::as_str).map(|s| Value::State(s.to_owned()))
                }),
            };

            SeriesSample {
                resource: l.key.resource.clone(),
                server: l.key.server,
                sample: Sample { at: l.observed_at.0, valid_until: l.fresh_until.0, value },
            }
        })
        .collect())
}

/// The evaluation loop: the evaluator, the clock it reads and the time
/// between two passes (`[alerts] evaluate_interval_ms`).
#[derive(Debug, Clone)]
pub struct AlertLoop {
    pub evaluator: Evaluator,
    /// Resolves the alarms of terminal rules.
    pub terminal: crate::terminal::TerminalRules,
    pub clock: Arc<dyn Clock>,
    pub interval: Duration,
}

/// Background loop.
pub async fn run(l: AlertLoop, mut shutdown: watch::Receiver<bool>) {
    let mut tick = tokio::time::interval(l.interval);

    loop {
        tokio::select! {
            _ = tick.tick() => {}
            _ = shutdown.changed() => break,
        }

        match l.evaluator.pass(l.clock.now()).await {
            Ok(r) if r.fired + r.resolved + r.ended > 0 => {
                tracing::info!(fired = r.fired, resolved = r.resolved, ended = r.ended, "alert pass");
            }
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e, "alert pass failed"),
        }

        if let Err(e) = l.terminal.settle().await {
            tracing::warn!(error = %e, "resolving terminal alarms failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use forge_core::ingress::CertificateState;
    use forge_core::model::NodeRole;
    use forge_core::{InstallationId, ServerId, ServiceId, WorkspaceId};

    use forge_core::model::PackageVersions;

    use super::*;

    const P: Pass = Pass::at(1_000_000);

    fn node(status: AgentStatus, cert: Option<i64>) -> Server {
        Server {
            id: ServerId::new(),
            workspace_id: WorkspaceId::new(),
            environment_id: None,
            cluster_id: None,
            role: NodeRole::Worker,
            display_name: None,
            hostname: "db-1".into(),
            os: "linux".into(),
            arch: "x86_64".into(),
            agent_version: "0".into(),
            status,
            last_seen_at: None,
            cert_serial: None,
            cert_not_after: cert.map(Timestamp),
            drained: false,
            created_at: Timestamp(1),
        }
    }

    fn values(s: &[SeriesSample]) -> Vec<Option<Value>> {
        s.iter().map(|s| s.sample.value.clone()).collect()
    }

    #[test]
    fn nodes_give_status_and_certificate_days() {
        let in_ten_days = P.now + 10 * 86_400_000;
        let nodes = [
            node(AgentStatus::Online, Some(in_ten_days)),
            node(AgentStatus::Offline, None),
            node(AgentStatus::Revoked, Some(in_ten_days)),
        ];
        let status = server_samples(&nodes, NODE_AGENT_STATUS, P);
        assert_eq!(values(&status), vec![Some(Value::State("online".into())), Some(Value::State("offline".into()))]);
        let cert = server_samples(&nodes, NODE_CERT_EXPIRES, P);
        assert_eq!(values(&cert), vec![Some(Value::Num(10.0))], "no certificate, no series; revoked skipped");
        assert_eq!(cert[0].sample.at, P.now);
        assert_eq!(cert[0].sample.valid_until, P.now + 30_000);
    }

    #[test]
    fn instances_give_state_and_deploy_status_per_node() {
        let i = ServiceInstance {
            service_id: ServiceId::new(),
            server_id: ServerId::new(),
            role: forge_core::model::InstanceRole::Active,
            status: forge_core::model::InstanceStatus::Failed,
            state: None,
            observed_at: None,
            last_job_id: None,
            last_error: None,
            updated_at: Timestamp(1),
            desired: forge_core::model::InstanceDesired::Running,
            deployed_release: None,
            exit_code: None,
        };
        let st = instance_samples(std::slice::from_ref(&i), &HashSet::new(), P);
        assert_eq!(values(&st), vec![None], "no reported state is unknown");
        assert_eq!(st[0].resource, EntityRef::new(EntityKind::Service, i.service_id));
        assert_eq!(st[0].server, Some(i.server_id));
        let dep = rollouts::deploy_samples(&[i], &[], P);
        assert_eq!(values(&dep), vec![Some(Value::State("failed".into()))]);
    }

    /// D-298: stopped behind Forge's back is a failure; stopped by Forge is not.
    #[test]
    fn a_unit_that_should_run_but_is_stopped_counts_as_failed() {
        let i = |state: &str, desired| ServiceInstance {
            service_id: ServiceId::new(),
            server_id: ServerId::new(),
            role: forge_core::model::InstanceRole::Active,
            status: forge_core::model::InstanceStatus::Deployed,
            state: Some(state.into()),
            observed_at: Some(Timestamp(1)),
            last_job_id: None,
            last_error: None,
            updated_at: Timestamp(1),
            desired,
            deployed_release: None,
            exit_code: None,
        };
        let all = [
            i("inactive", InstanceDesired::Running),
            i("not_found", InstanceDesired::Running),
            i("inactive", InstanceDesired::Stopped),
            i("active", InstanceDesired::Running),
        ];
        let want = ["failed", "failed", "inactive", "active"].map(|s| Some(Value::State(s.into())));
        assert_eq!(values(&instance_samples(&all, &HashSet::new(), P)), want);

        // A task that ended did what it should.
        let tasks = HashSet::from([all[0].service_id]);
        assert_eq!(values(&instance_samples(&all[..1], &tasks, P)), [Some(Value::State("inactive".into()))]);

        // D-352: a container that is gone is not running either.
        let gone = [i("missing", InstanceDesired::Running), i("dead", InstanceDesired::Running)];
        let want = ["exited", "exited"].map(|s| Some(Value::State(s.into())));
        assert_eq!(values(&instance_samples(&gone, &HashSet::new(), P)), want);
    }

    /// D-352: a state nobody confirmed for a while is unknown.
    #[test]
    fn a_reported_state_counts_for_a_while_only() {
        let now = Pass { now: 10 * STATE_FRESH_MS, ..P };
        let mut i = installation();
        let at = |i: &Installation| installation_samples(std::slice::from_ref(i), PACKAGE_STATE, now).remove(0).sample;

        // Forge's own writes do not make it younger (D-353).
        i.updated_at = Timestamp(now.now);
        i.observed_at = Some(Timestamp(now.now - STATE_FRESH_MS + 1));
        assert_eq!(at(&i).valid_until, now.now + now.valid_ms);
        i.observed_at = Some(Timestamp(now.now - STATE_FRESH_MS));
        assert_eq!((at(&i).at, at(&i).valid_until), (now.now - STATE_FRESH_MS, now.now));
        assert_eq!(
            installation_samples(&[i], PACKAGE_STATUS, now)[0].sample.at,
            now.now,
            "the status is Forge's own record"
        );
    }

    fn installation() -> Installation {
        Installation {
            id: InstallationId::new(),
            workspace_id: WorkspaceId::new(),
            server_id: ServerId::new(),
            package: "postgresql".into(),
            version: "17".into(),
            params: Default::default(),
            status: forge_core::model::InstallationStatus::Installed,
            state: Some("stopped".into()),
            observed_at: Some(Timestamp(1)),
            env: Default::default(),
            last_job_id: None,
            last_error: None,
            versions: None,
            update_policy: forge_core::model::UpdatePolicy::Notify,
            created_at: Timestamp(1),
            updated_at: Timestamp(1),
        }
    }

    #[test]
    fn installations_give_state_and_status() {
        let i = installation();
        let st = installation_samples(std::slice::from_ref(&i), PACKAGE_STATE, P);
        assert_eq!(values(&st), vec![Some(Value::State("stopped".into()))]);
        assert_eq!(st[0].resource, EntityRef::new(EntityKind::Installation, i.id));
        assert_eq!(st[0].server, Some(i.server_id));
        assert_eq!(
            values(&installation_samples(&[i], PACKAGE_STATUS, P)),
            vec![Some(Value::State("installed".into()))]
        );
    }

    #[test]
    fn an_offered_update_is_a_state_until_it_is_skipped() {
        let mut i = installation();
        assert!(update_samples(std::slice::from_ref(&i), &[], P).is_empty(), "no report yet");

        i.versions = Some(PackageVersions {
            installed: "17.6-1".into(),
            candidate: "17.7-1".into(),
            ..PackageVersions::unknown()
        });
        let offered = |n: &[UpdateNotice]| values(&update_samples(std::slice::from_ref(&i), n, P));
        assert_eq!(offered(&[]), vec![Some(Value::State("patch".into()))]);

        let skipped = UpdateNotice { skipped: Some("17.7-1".into()), ..UpdateNotice::new(i.id) };
        assert_eq!(offered(&[skipped]), vec![Some(Value::State("none".into()))]);
    }

    #[test]
    fn certificates_count_days_and_go_negative_once_expired() {
        let cert = |ends_at: Option<i64>, state| Watched {
            resource: EntityRef::new(EntityKind::Certificate, "c1"),
            workspace: WorkspaceId::new(),
            name: "www".into(),
            server: None,
            ends_at: ends_at.map(Timestamp),
            state,
        };
        let all = vec![
            cert(Some(P.now + 36 * 3_600_000), CertificateState::Incomplete),
            cert(Some(P.now - 86_400_000), CertificateState::Expired),
            cert(None, CertificateState::RenewalFailed),
        ];
        let states = values(&certificate_samples(all.clone(), TLS_CERT_STATE, P));
        assert_eq!(states[0], Some(Value::State("incomplete".into())));
        let s = certificate_samples(all, TLS_CERT_EXPIRES, P);
        assert_eq!(values(&s), vec![Some(Value::Num(1.5)), Some(Value::Num(-1.0)), None]);
        assert_eq!(s[0].resource.kind, EntityKind::Certificate);
    }
}
