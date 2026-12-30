//! What an alert email says around the alarm (D-354): the node and its last
//! contact, the other copies of the service, earlier alarms, the mails sent
//! so far. Email only: the webhook payload stays the alarm's own facts.
//!
//! Every fact is optional. One that cannot be read is logged and left out;
//! it never holds the mail back.
//!
//! People reach an email with `alert.view` on the alarm's resource, so other
//! resources are named only where that resource's page names them: the nodes
//! of its copies, and services of its own environment.

use std::sync::Arc;

use forge_core::alerts::{Alarm, AlarmFilter};
use forge_core::model::{AgentStatus, InstanceDesired, InstanceRole, InstanceStatus, Server, Service, ServiceInstance};
use forge_core::node_volumes::NodeVolumes;
use forge_core::notifications::{Delivery, DeliveryEvent, DeliveryFilter, DeliveryStatus, MAX_REMINDERS};
use forge_core::ports::{ClusterRepository, ProjectRepository, ServerRepository, ServiceRepository, TenancyRepository};
use forge_core::{DomainError, DomainResult, EntityKind, ServerId, Timestamp};
use forge_rules::{Cmp, Condition, RuleSpec};

use super::Notifier;

/// How far back earlier alarms count.
const HISTORY_MS: i64 = 7 * 86_400_000;
/// Most earlier alarms read for one mail.
const MAX_HISTORY: u32 = 200;
/// Most copies of a service a mail shows.
const MAX_COPIES: usize = 6;
/// How far a volume's use may be from the alarm's value to be the same
/// volume, in percentage points.
const SAME_VOLUME: f64 = 3.0;

/// Where the facts are read.
#[derive(Debug, Clone)]
pub struct Sources {
    pub servers: Arc<dyn ServerRepository>,
    pub services: Arc<dyn ServiceRepository>,
    pub environments: Arc<dyn TenancyRepository>,
    pub projects: Arc<dyn ProjectRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub volumes: Arc<dyn NodeVolumes>,
}

/// The facts around one alarm, as they are when the mail is written.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Background {
    /// When the mail is written (`None`: when it was planned).
    pub now: Option<Timestamp>,
    pub rule: Option<RuleFacts>,
    pub node: Option<NodeFacts>,
    pub service: Option<ServiceFacts>,
    /// Free and total bytes of the volume a disk alarm is about.
    pub disk: Option<(u64, u64)>,
    /// This alarm and earlier ones of the same series, newest first.
    pub episodes: Vec<Episode>,
    /// What this policy already sent about the alarm here, oldest first.
    pub sent: Vec<Sent>,
    pub next_reminder: Option<Timestamp>,
    /// The silence that held this mail back.
    pub silence: Option<SilenceFacts>,
}

/// The rule behind the alarm.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleFacts {
    pub created_at: Timestamp,
    pub limit: Option<Limit>,
}

/// The value a rule compares with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limit {
    pub value: f64,
    /// The rule fires above it; `false`: below it.
    pub above: bool,
}

/// The node of the alarm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeFacts {
    pub name: String,
    pub cluster: Option<String>,
    pub last_seen: Option<Timestamp>,
    pub services: Option<usize>,
}

/// The service of the alarm.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceFacts {
    /// `project / environment`.
    pub place: Option<String>,
    pub copies: Vec<ServiceCopy>,
    /// Somebody stopped this copy through Forge (`None`: not known).
    pub stopped_on_purpose: Option<bool>,
    /// Its data is on the node, so it was not moved.
    pub kept_by_data: bool,
    /// Other services of its environment on the same node.
    pub neighbours: Vec<String>,
}

/// One copy of a service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceCopy {
    pub node: String,
    /// The copy the alarm is about.
    pub here: bool,
    /// Whether it runs (`None`: its node does not say).
    pub up: Option<bool>,
}

/// One time the problem was there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Episode {
    pub from: Timestamp,
    /// `None`: still there.
    pub to: Option<Timestamp>,
}

/// An earlier message about the alarm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sent {
    pub at: Timestamp,
    pub reminder: bool,
}

/// The silence a mail follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SilenceFacts {
    pub from: Timestamp,
    pub to: Timestamp,
    pub reason: String,
}

/// The fact, or nothing: a mail without it is better than no mail.
fn known<T>(what: &'static str, r: DomainResult<T>) -> Option<T> {
    match r {
        Ok(v) => Some(v),
        // Deleted since the alarm.
        Err(DomainError::NotFound(_)) => None,
        Err(e) => {
            tracing::warn!(what, error = %e, "an alert email goes out without this fact");
            None
        }
    }
}

fn node_name(s: Server) -> String {
    s.display_name.unwrap_or(s.hostname)
}

/// Whether a copy runs, as far as its node says.
fn runs(i: &ServiceInstance, node: Option<&Server>) -> Option<bool> {
    if i.status == InstanceStatus::Stranded || node.is_none_or(|n| n.status != AgentStatus::Online) {
        return None;
    }

    i.state.as_deref().map(|s| matches!(s, "running" | "active"))
}

/// Whether the service's data keeps it on its node: it has volumes and
/// nobody chose to move it anyway.
fn kept_by_data(s: &Service) -> bool {
    let volumes = s.spec.get("volumes").and_then(serde_json::Value::as_array).is_some_and(|v| !v.is_empty());

    volumes && s.spec.get("on_node_failure").and_then(serde_json::Value::as_str) != Some("move")
}

fn limit(spec: &serde_json::Value) -> Option<Limit> {
    // Written by the rule service, which checked it; one this version cannot
    // read shows no limit.
    let spec: RuleSpec = serde_json::from_value(spec.clone()).ok()?;

    match spec.trigger {
        Condition::Threshold { cmp: Cmp::Gt | Cmp::Ge, value } => Some(Limit { value, above: true }),
        Condition::Threshold { cmp: Cmp::Lt | Cmp::Le, value } => Some(Limit { value, above: false }),
        _ => None,
    }
}

impl Notifier {
    /// The facts around `alarm` for the email of `d`.
    pub(crate) async fn background(&self, d: &Delivery, alarm: Option<&Alarm>) -> Background {
        let now = self.clock.now();
        let Some(a) = alarm else { return Background { now: Some(now), ..Background::default() } };

        let node = match a.resource.kind {
            EntityKind::Server => a.resource.id.parse().ok(),
            _ => a.server,
        };

        Background {
            now: Some(now),
            rule: self.rule_facts(a).await,
            node: self.node_facts(node).await,
            service: self.service_facts(a).await,
            disk: node.and_then(|n| self.disk_facts(n, a)),
            episodes: self.episodes(a, now).await,
            sent: self.sent_before(d, a).await,
            next_reminder: self.next_reminder(d, a).await,
            silence: self.silence_facts(d, now).await,
        }
    }

    async fn rule_facts(&self, a: &Alarm) -> Option<RuleFacts> {
        let rule = known("rule", self.alerts.get_rule(a.rule_id).await)?;

        // A rule changed since the alarm has another limit now.
        let limit = (rule.revision == a.rule_revision).then(|| limit(&rule.spec)).flatten();

        Some(RuleFacts { created_at: rule.created_at, limit })
    }

    async fn node_facts(&self, node: Option<ServerId>) -> Option<NodeFacts> {
        let server = known("node", self.sources.servers.get_server(node?).await)?;
        let services = known("services of the node", self.sources.services.list_server_services(server.id).await);

        let cluster = match server.cluster_id {
            Some(c) => known("cluster", self.sources.clusters.get_cluster(c).await).map(|c| c.name),
            None => None,
        };

        Some(NodeFacts {
            cluster,
            last_seen: server.last_seen_at,
            services: services.map(|s| s.len()),
            name: node_name(server),
        })
    }

    async fn service_facts(&self, a: &Alarm) -> Option<ServiceFacts> {
        if a.resource.kind != EntityKind::Service {
            return None;
        }

        let id = a.resource.id.parse().ok()?;
        let service = known("service", self.sources.services.get_service(id).await)??;
        let instances: Vec<ServiceInstance> =
            known("copies", self.sources.services.list_instances(id).await).into_iter().flatten().collect();
        let here = instances.iter().find(|i| Some(i.server_id) == a.server);
        let mut copies = Vec::new();

        // The alarm's own copy first. A standby copy is not meant to run.
        let others = instances.iter().filter(|i| Some(i.server_id) != a.server && i.role != InstanceRole::Standby);

        for i in here.into_iter().chain(others).take(MAX_COPIES) {
            let node = known("node of a copy", self.sources.servers.get_server(i.server_id).await);
            let up = runs(i, node.as_ref());

            if let Some(n) = node {
                copies.push(ServiceCopy { node: node_name(n), here: Some(i.server_id) == a.server, up });
            }
        }

        Some(ServiceFacts {
            place: self.place(&service).await,
            copies,
            stopped_on_purpose: here.map(|i| i.desired == InstanceDesired::Stopped),
            kept_by_data: here.is_some_and(|i| i.status == InstanceStatus::Stranded) && kept_by_data(&service),
            neighbours: self.neighbours(&service, a.server).await,
        })
    }

    async fn place(&self, s: &Service) -> Option<String> {
        let env = known("environment", self.sources.environments.get_environment(s.environment_id).await)?;

        let project = match env.project_id {
            Some(p) => known("project", self.sources.projects.get_project(p).await),
            None => None,
        };

        Some(match project {
            Some(p) => format!("{} / {}", p.name, env.name),
            None => env.name,
        })
    }

    async fn neighbours(&self, s: &Service, node: Option<ServerId>) -> Vec<String> {
        let Some(node) = node else { return Vec::new() };
        let all = known("services of the node", self.sources.services.list_server_services(node).await);

        all.into_iter()
            .flatten()
            .filter(|o| o.id != s.id && o.environment_id == s.environment_id)
            .map(|o| o.name)
            .collect()
    }

    /// The room left on the volume whose use is the alarm's value.
    fn disk_facts(&self, node: ServerId, a: &Alarm) -> Option<(u64, u64)> {
        if !a.subject.starts_with("node.disk.") {
            return None;
        }

        let value = a.fired_value.get("value")?.as_f64()?;
        let off = |used: f64| (used - value).abs();

        self.sources
            .volumes
            .node_volumes(node)
            .into_iter()
            .filter(|v| v.total_bytes > 0 && off(v.used_percent()) <= SAME_VOLUME)
            .min_by(|x, y| off(x.used_percent()).total_cmp(&off(y.used_percent())))
            .map(|v| (v.total_bytes.saturating_sub(v.used_bytes), v.total_bytes))
    }

    async fn episodes(&self, a: &Alarm, now: Timestamp) -> Vec<Episode> {
        let filter = AlarmFilter {
            workspaces: Some(vec![a.workspace_id]),
            rule: Some(a.rule_id),
            resource: Some(a.resource.clone()),
            since: Some(Timestamp(now.0 - HISTORY_MS)),
            ..AlarmFilter::default()
        };
        let all = known("earlier alarms", self.alerts.list_alarms(&filter, MAX_HISTORY).await);

        all.into_iter()
            .flatten()
            .filter(|o| o.fingerprint == a.fingerprint)
            .map(|o| Episode { from: o.fired_at, to: o.resolved_at })
            .collect()
    }

    async fn sent_before(&self, d: &Delivery, a: &Alarm) -> Vec<Sent> {
        if d.event != DeliveryEvent::Reminder {
            return Vec::new();
        }

        let filter = DeliveryFilter {
            alarm: Some(a.id),
            channel: Some(d.channel_id),
            status: Some(DeliveryStatus::Sent),
            ..DeliveryFilter::default()
        };
        let all = known("earlier mails", self.store.list_deliveries(&filter, MAX_HISTORY).await);
        let mut sent: Vec<Sent> = all
            .into_iter()
            .flatten()
            .filter(|o| o.id != d.id && o.policy_id == d.policy_id)
            .filter(|o| matches!(o.event, DeliveryEvent::Fired | DeliveryEvent::Reminder))
            .map(|o| Sent { at: o.finished_at.unwrap_or(o.created_at), reminder: o.event == DeliveryEvent::Reminder })
            .collect();
        sent.sort_by_key(|s| s.at);

        sent
    }

    async fn next_reminder(&self, d: &Delivery, a: &Alarm) -> Option<Timestamp> {
        if d.event != DeliveryEvent::Reminder || d.occurrence >= MAX_REMINDERS {
            return None;
        }

        let policy = known("policy", self.store.get_policy(d.policy_id?).await)??;
        let every = i64::from(policy.repeat_interval_secs.filter(|_| policy.enabled)?) * 1000;

        Some(Timestamp(a.fired_at.0 + every * (d.occurrence + 1)))
    }

    async fn silence_facts(&self, d: &Delivery, now: Timestamp) -> Option<SilenceFacts> {
        let id = d.silence_id.filter(|_| d.after_silence)?;
        let s = known("silence", self.silences.store.get_silence(id).await)??;

        Some(SilenceFacts { from: s.starts_at, to: Timestamp(s.ends_at.0.min(now.0)), reason: s.reason })
    }
}
