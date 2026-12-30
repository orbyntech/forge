//! Events that no job tells: read from the health, alert and audit records
//! and the package updates found, each from where the last read stopped.

use std::sync::Arc;

use forge_core::activity::{Activity, ActivityCategory as Cat, ActivityRepository, ActivitySeverity as Severity};
use forge_core::alerts::{Alarm, AlertRepository, AlertStateRepository, Severity as AlertSeverity};
use forge_core::model::Installation;
use forge_core::notifications::{AlarmTransition, TransitionKind};
use forge_core::observation::{HealthState, ObservedValue, ReasonCode, StartupState, Transition, TransitionFeed};
use forge_core::package_versions::{PackageVersionRepository, UpdateNotice};
use forge_core::ports::{AuditRepository, InstallationRepository};
use forge_core::{Clock, DomainError, DomainResult, EntityRef, Timestamp};

use crate::changes;
use crate::directory::{Directory, Place};
use crate::feed::plain;

/// Rows read from one source in one pass; the rest waits for the next.
const BATCH: u32 = 200;
/// How often package updates are looked at.
const UPDATES_EVERY_MS: i64 = 10 * 60_000;
/// Alarms are read this far back again: a change can be committed after a
/// later one was read. Their ids keep them single.
const ALARM_OVERLAP_MS: i64 = 10_000;

/// Where the events come from.
#[derive(Debug)]
pub struct Sources {
    pub health: Arc<dyn TransitionFeed>,
    pub alarms: Arc<dyn AlertRepository>,
    pub changes: Arc<dyn ActivityRepository>,
    pub audit: Arc<dyn AuditRepository>,
    pub installations: Arc<dyn InstallationRepository>,
    pub notices: Arc<dyn PackageVersionRepository>,
    pub cursors: Arc<dyn AlertStateRepository>,
}

/// Where each source was read up to. `None`: it could not be read yet.
#[derive(Debug, Default)]
pub(crate) struct Cursors {
    health: Option<i64>,
    audit: Option<i64>,
    alarms: Option<i64>,
    updates_at: i64,
    /// What is stored of health, audit and alarms.
    saved: [Option<i64>; 3],
}

const HEALTH: &str = "activity.health";
const AUDIT: &str = "activity.audit";
const ALARMS: &str = "activity.alarms";

impl Sources {
    /// The stored cursors. A source read for the first time starts at its
    /// end: the past is not news.
    pub(crate) async fn start(&self, clock: &Arc<dyn Clock>) -> Cursors {
        let mut c = Cursors::default();
        self.load(&mut c, clock).await;

        c
    }

    async fn load(&self, c: &mut Cursors, clock: &Arc<dyn Clock>) {
        if c.health.is_none() {
            c.health = self.position(HEALTH, self.health.head().await).await;
        }

        if c.audit.is_none() {
            let head = self.audit.last_entry().await.map(|e| e.map_or(0, |e| e.seq));
            c.audit = self.position(AUDIT, head).await;
        }

        if c.alarms.is_none() {
            c.alarms = self.position(ALARMS, Ok(clock.now().0)).await;
        }
    }

    async fn position(&self, name: &str, head: DomainResult<i64>) -> Option<i64> {
        let stored = async {
            let at = self.cursors.cursor(name).await?;

            if at > 0 { Ok(at) } else { head }
        };

        stored
            .await
            .inspect_err(|e| tracing::warn!(error = %e, source = name, "reading a live event cursor failed"))
            .ok()
    }

    /// Saves how far the sources were read, once their events are stored. A
    /// crash in between reads them again; their ids keep them single.
    pub(crate) async fn save(&self, c: &mut Cursors) {
        let read = [c.health, c.audit, c.alarms];

        for (i, name) in [HEALTH, AUDIT, ALARMS].into_iter().enumerate() {
            let Some(at) = read[i].filter(|_| read[i] != c.saved[i]) else { continue };

            match self.cursors.set_cursor(name, at).await {
                Ok(()) => c.saved[i] = Some(at),
                Err(e) => tracing::warn!(error = %e, source = name, "saving a live event cursor failed"),
            }
        }
    }

    /// What is new since the last call, oldest first within a source.
    pub(crate) async fn read(&self, c: &mut Cursors, dir: &Directory, clock: &Arc<dyn Clock>) -> Vec<Activity> {
        self.load(c, clock).await;
        let mut out = Vec::new();
        let now = clock.now();

        let passes = [
            ("health", self.health_changes(c, dir, &mut out).await),
            ("alerts", self.alarm_changes(c, dir, &mut out).await),
            ("audit", self.audited(c, dir, &mut out).await),
            ("updates", self.updates(c, dir, now, &mut out).await),
        ];

        for (source, r) in passes {
            if let Err(e) = r {
                tracing::warn!(error = %e, source, "reading live events failed");
            }
        }

        out
    }

    async fn health_changes(&self, c: &mut Cursors, dir: &Directory, out: &mut Vec<Activity>) -> DomainResult<()> {
        let Some(from) = c.health else { return Ok(()) };
        let rows = self.health.since(from, BATCH).await?;

        let Some(last) = rows.last().map(|t| t.seq) else { return Ok(()) };

        for t in rows {
            if let Some((what, detail, severity)) = health(&t) {
                let mut place = Place::default();
                dir.at(&mut place, &t.key.resource).await;

                if let Some(s) = t.key.server {
                    dir.at_node(&mut place, s).await;
                }

                let name = place.service.as_ref().or(place.node.as_ref()).map_or("A service", |n| n.name.as_str());
                let title = format!("{name} {what}");
                out.push(at_place(
                    plain(format!("health:{}", t.seq), t.at, Cat::Health, title),
                    place,
                    severity,
                    detail,
                ));
            }
        }

        c.health = Some(last);

        Ok(())
    }

    async fn alarm_changes(&self, c: &mut Cursors, dir: &Directory, out: &mut Vec<Activity>) -> DomainResult<()> {
        let Some(from) = c.alarms else { return Ok(()) };
        let rows = self.changes.alarm_changes(Timestamp(from - ALARM_OVERLAP_MS), BATCH).await?;

        let Some(last) = rows.last().map(|t| t.at.0).filter(|l| *l > from) else { return Ok(()) };

        for t in rows {
            let alarm = match self.alarms.get_alarm(t.alarm_id).await {
                Ok(a) => a,
                Err(DomainError::NotFound(_)) => continue,
                Err(e) => return Err(e),
            };

            let mut place = Place::default();
            dir.at(&mut place, &alarm.seen_through()).await;

            if let (None, Some(s)) = (&place.node, alarm.server) {
                dir.at_node(&mut place, s).await;
            }

            let (title, severity) = alert(&t, &alarm);
            let id = format!("alarm:{}:{}", t.alarm_id, t.kind.as_str());
            out.push(at_place(plain(id, t.at, Cat::Alert, title), place, severity, None));
        }

        c.alarms = Some(last);

        Ok(())
    }

    async fn audited(&self, c: &mut Cursors, dir: &Directory, out: &mut Vec<Activity>) -> DomainResult<()> {
        let Some(from) = c.audit else { return Ok(()) };
        let rows = self.audit.entries_from(from + 1, BATCH).await?;

        let Some(last) = rows.last().map(|e| e.seq) else { return Ok(()) };

        for e in rows {
            let Some(change) = changes::change(&e) else { continue };
            let mut place = Place::default();

            match e.resource.parse::<EntityRef>() {
                Ok(r) => dir.at(&mut place, &r).await,
                Err(_) => place.visible_to.push(EntityRef::platform()),
            }

            // Endpoints and certificates belong to the workspace, whatever
            // the entry's resource is.
            if matches!(change.category, Cat::Site | Cat::Certificate) {
                place.visible_to.push(crate::describe::workspace(e.workspace_id));
            }

            let title = change.title(&place);

            let actor = match e.actor.parse() {
                Ok(p) => dir.person(&p).await,
                Err(_) => None,
            };

            let a = plain(format!("audit:{}", e.seq), e.at, change.category, title);
            out.push(Activity { actor, ..at_place(a, place, change.severity, change.detail) });
        }

        c.audit = Some(last);

        Ok(())
    }

    /// A package update is news once per build found.
    async fn updates(
        &self,
        c: &mut Cursors,
        dir: &Directory,
        now: Timestamp,
        out: &mut Vec<Activity>,
    ) -> DomainResult<()> {
        if now.0 - c.updates_at < UPDATES_EVERY_MS {
            return Ok(());
        }

        c.updates_at = now.0;
        let notices = self.notices.update_notices().await?;

        for i in self.installations.list_installations(None).await? {
            let Some((id, title, detail, severity)) = update(&i, &notices, now) else { continue };

            // Known already: spare the lookups of names.
            if self.changes.get_activity(&id).await?.is_some() {
                continue;
            }

            // An installation is no Cedar entity: whoever sees its node sees it.
            let mut place = Place { visible_to: vec![EntityRef::server(i.server_id)], ..Place::default() };
            dir.at_node(&mut place, i.server_id).await;
            out.push(at_place(plain(id, now, Cat::Update, title), place, severity, Some(detail)));
        }

        Ok(())
    }
}

fn at_place(a: Activity, p: Place, severity: Severity, detail: Option<String>) -> Activity {
    Activity {
        severity,
        detail,
        service: p.service,
        stack: p.stack,
        node: p.node,
        environment: p.environment,
        visible_to: p.visible_to,
        ..a
    }
}

/// A health change worth a line: a check that starts to fail, or passes
/// again after it failed.
fn health(t: &Transition) -> Option<(&'static str, Option<String>, Severity)> {
    let (purpose, check) = t.key.subject.as_str().strip_prefix("health.")?.split_once('.')?;
    let failed = |v: ObservedValue| {
        matches!(v, ObservedValue::Health(HealthState::Failing) | ObservedValue::Startup(StartupState::Exhausted))
    };

    if failed(t.to) {
        let why = t.reason.map_or_else(String::new, |r| format!(": {}", reason(r)));
        let what = if purpose == "startup" { "did not start in time" } else { "is unhealthy" };

        return Some((what, Some(format!("{purpose} check {check}{why}")), Severity::Failure));
    }

    let passes =
        matches!(t.to, ObservedValue::Health(HealthState::Passing) | ObservedValue::Startup(StartupState::Succeeded));

    (passes && t.from.is_some_and(failed))
        .then(|| ("is healthy again", Some(format!("{purpose} check {check}")), Severity::Ok))
}

const fn reason(r: ReasonCode) -> &'static str {
    match r {
        ReasonCode::AppFailure => "wrong answer",
        ReasonCode::Timeout => "no answer in time",
        ReasonCode::ConnectFailed => "connection refused",
        ReasonCode::Tls => "TLS failed",
        ReasonCode::Auth => "access refused",
        ReasonCode::InvalidConfig => "the check's settings are not valid",
        ReasonCode::UnsupportedExecutor => "the node cannot run this check",
        ReasonCode::LocationUnavailable => "the node cannot be reached",
        ReasonCode::PermissionDenied => "permission denied",
        ReasonCode::Stale => "no recent result",
        ReasonCode::NodeOffline => "the node is offline",
        ReasonCode::AmbiguousPort => "several services use this port",
        _ => "failed",
    }
}

fn alert(t: &AlarmTransition, a: &Alarm) -> (String, Severity) {
    match t.kind {
        TransitionKind::Fired => (
            format!("Alert: {}", a.title),
            match a.severity {
                AlertSeverity::Info => Severity::Info,
                AlertSeverity::Warning => Severity::Warning,
                AlertSeverity::Major | AlertSeverity::Critical => Severity::Failure,
            },
        ),
        TransitionKind::Resolved => (format!("Alert resolved: {}", a.title), Severity::Ok),
        TransitionKind::Ended => (format!("Alert ended: {}", a.title), Severity::Info),
    }
}

fn update(i: &Installation, notices: &[UpdateNotice], now: Timestamp) -> Option<(String, String, String, Severity)> {
    let (pkg, v) = (forge_catalog::find(&i.package)?, i.versions.as_ref()?);
    forge_catalog::update_kind(pkg, &v.installed, &v.candidate)?;

    if notices.iter().any(|n| n.installation_id == i.id && n.is_quiet(&v.candidate, now)) {
        return None;
    }

    Some((
        format!("update:{}:{}", i.id, v.candidate),
        format!("{} {} is available", pkg.name, v.candidate),
        format!("installed: {}", v.installed),
        Severity::Info,
    ))
}
