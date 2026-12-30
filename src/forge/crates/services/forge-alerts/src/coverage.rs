//! How much of its scope a rule sees now (D-352).
//!
//! Missing evidence is unknown, never an alarm, so a rule whose resources
//! report nothing is silent for ever. This counts them: the same evidence
//! the evaluator reads, compared with the resources the rule names.

use std::collections::HashMap;
use std::sync::Arc;

use forge_core::alerts::{AlertRule, RuleScope};
use forge_core::model::AgentStatus;
use forge_core::ports::{CertificateRepository, InstallationRepository, ServerRepository, ServiceRepository};
use forge_core::{Clock, DomainResult, EntityKind, EntityRef, ServerId, Timestamp, WorkspaceId};
use serde::Serialize;

use crate::{SeriesSample, SeriesSource, in_scope};

/// Most resources without data one answer names.
pub const MAX_MISSING: usize = 100;

/// Why the rule sees nothing of a resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MissingReason {
    /// Nothing has ever reported this subject for it.
    NoData,
    /// The last value is too old to count.
    Stale,
    /// The rule names a resource that no longer exists.
    Deleted,
}

/// A resource the rule watches without current data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Missing {
    pub resource: EntityRef,
    pub name: String,
    /// The node the data should come from, when it is about one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_id: Option<ServerId>,
    pub reason: MissingReason,
    /// When the last value was reported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_at: Option<Timestamp>,
}

/// How many of a rule's resources have current data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Coverage {
    /// Resources in the rule's scope.
    pub total: usize,
    /// Those with current data on every node they are on.
    pub reporting: usize,
    /// The others, at most [`MAX_MISSING`] entries.
    pub missing: Vec<Missing>,
    /// In one sentence, when something is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

/// One resource a rule may watch.
#[derive(Debug, Clone)]
struct Target {
    resource: EntityRef,
    name: String,
    server_id: Option<ServerId>,
}

/// Counts the coverage of rules, over the ports it needs.
#[derive(Debug, Clone)]
pub struct RuleCoverage {
    pub source: Arc<dyn SeriesSource>,
    pub servers: Arc<dyn ServerRepository>,
    pub services: Arc<dyn ServiceRepository>,
    pub installations: Arc<dyn InstallationRepository>,
    pub certificates: Arc<dyn CertificateRepository>,
    pub clock: Arc<dyn Clock>,
}

/// The ids a scope names.
fn named(scope: &RuleScope) -> Vec<String> {
    match scope {
        RuleScope::Servers { ids } => ids.iter().map(ToString::to_string).collect(),
        RuleScope::Services { ids } | RuleScope::Installations { ids } | RuleScope::Certificates { ids } => ids.clone(),
    }
}

/// What the rule's resources are called, for one and for several.
const fn noun(scope: &RuleScope) -> (&'static str, &'static str) {
    match scope {
        RuleScope::Servers { .. } => ("node", "nodes"),
        RuleScope::Services { .. } => ("service", "services"),
        RuleScope::Installations { .. } => ("package", "packages"),
        RuleScope::Certificates { .. } => ("certificate", "certificates"),
    }
}

fn warning(scope: &RuleScope, total: usize, reporting: usize) -> Option<String> {
    let (one, many) = noun(scope);

    if total == 0 {
        return Some(format!("There is no {one} for this rule to watch."));
    }

    let missing = total - reporting;
    let what = if total == 1 { one } else { many };
    let them = if missing == 1 { "it" } else { "them" };

    (missing > 0).then(|| {
        format!("{reporting} of {total} {what} report this now. The rule cannot raise an alarm for the other {missing} until there is data about {them}.")
    })
}

/// Compares `targets` with the evidence there is at `now`.
fn count(scope: &RuleScope, targets: Vec<Target>, samples: &[SeriesSample], now: Timestamp) -> Coverage {
    let mut by_resource: HashMap<&EntityRef, Vec<&SeriesSample>> = HashMap::new();

    for s in samples {
        by_resource.entry(&s.resource).or_default().push(s);
    }

    let total_named = named(scope);
    let mut missing: Vec<Missing> = total_named
        .iter()
        .filter(|id| !targets.iter().any(|t| t.resource.id == **id))
        .map(|id| Missing {
            resource: EntityRef::new(scope.kind().entity(), id),
            name: id.clone(),
            server_id: None,
            reason: MissingReason::Deleted,
            last_at: None,
        })
        .collect();
    let total = targets.len() + missing.len();
    let mut reporting = 0;

    for t in targets {
        let series = by_resource.get(&t.resource).map_or(&[][..], Vec::as_slice);
        let old = series.iter().filter(|s| s.sample.value.is_none() || s.sample.valid_until <= now.0);
        let before = missing.len();

        missing.extend(old.map(|s| Missing {
            resource: t.resource.clone(),
            name: t.name.clone(),
            server_id: s.server.or(t.server_id),
            reason: if s.sample.valid_until <= now.0 { MissingReason::Stale } else { MissingReason::NoData },
            last_at: (s.sample.valid_until <= now.0).then_some(Timestamp(s.sample.at)),
        }));

        if series.is_empty() {
            missing.push(Missing {
                resource: t.resource,
                name: t.name,
                server_id: t.server_id,
                reason: MissingReason::NoData,
                last_at: None,
            });
        } else if missing.len() == before {
            reporting += 1;
        }
    }

    missing.truncate(MAX_MISSING);

    Coverage { total, reporting, missing, warning: warning(scope, total, reporting) }
}

impl RuleCoverage {
    /// The coverage of `rule` now; `None` for a rule about events, which has
    /// no current value to look at.
    pub async fn of(&self, rule: &AlertRule) -> DomainResult<Option<Coverage>> {
        if crate::terminal::is_terminal(&rule.subject) {
            return Ok(None);
        }

        let mut targets = self.targets(rule.workspace_id, &rule.scope).await?;
        targets.retain(|t| in_scope(&rule.scope, &t.resource));
        let samples = self.source.latest(&rule.subject).await?;

        Ok(Some(count(&rule.scope, targets, &samples, self.clock.now())))
    }

    /// Every resource of the scope's kind in the workspace.
    async fn targets(&self, ws: WorkspaceId, scope: &RuleScope) -> DomainResult<Vec<Target>> {
        Ok(match scope {
            RuleScope::Servers { .. } => self
                .servers
                .list_servers(Some(ws))
                .await?
                .into_iter()
                .filter(|s| s.status != AgentStatus::Revoked)
                .map(|s| Target {
                    resource: EntityRef::new(EntityKind::Server, s.id),
                    name: s.display_name.unwrap_or(s.hostname),
                    server_id: Some(s.id),
                })
                .collect(),
            RuleScope::Services { .. } => self
                .services
                .list_services(None)
                .await?
                .into_iter()
                .filter(|s| s.workspace_id == ws)
                .map(|s| Target { resource: EntityRef::new(EntityKind::Service, s.id), name: s.name, server_id: None })
                .collect(),
            RuleScope::Installations { .. } => self
                .installations
                .list_installations(None)
                .await?
                .into_iter()
                .filter(|i| i.workspace_id == ws)
                .map(|i| Target {
                    resource: EntityRef::new(EntityKind::Installation, i.id),
                    name: format!("{} {}", i.package, i.version),
                    server_id: Some(i.server_id),
                })
                .collect(),
            RuleScope::Certificates { .. } => self
                .certificates
                .list_certificates(Some(ws))
                .await?
                .into_iter()
                .map(|c| Target {
                    resource: EntityRef::new(EntityKind::Certificate, c.id),
                    name: c.name,
                    server_id: None,
                })
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use forge_rules::{Sample, Value};

    use super::*;

    const NOW: Timestamp = Timestamp(1_000_000);

    fn target(id: &str) -> Target {
        Target { resource: EntityRef::new(EntityKind::Service, id), name: id.to_uppercase(), server_id: None }
    }

    fn sample(id: &str, server: ServerId, valid_until: i64, value: Option<&str>) -> SeriesSample {
        SeriesSample {
            resource: EntityRef::new(EntityKind::Service, id),
            server: Some(server),
            sample: Sample { at: 5, valid_until, value: value.map(|v| Value::State(v.into())) },
        }
    }

    fn every() -> RuleScope {
        RuleScope::Services { ids: Vec::new() }
    }

    #[test]
    fn a_service_counts_when_every_node_reports_it() {
        let (a, b) = (ServerId::new(), ServerId::new());
        let fresh = NOW.0 + 1;
        let samples = [
            sample("web", a, fresh, Some("running")),
            sample("web", b, fresh, Some("exited")),
            sample("api", a, fresh, Some("running")),
            sample("api", b, NOW.0, Some("running")),
            sample("db", a, fresh, None),
            // The node went offline: its last result was cleared then.
            sample("shop", b, NOW.0, None),
        ];
        let targets = ["web", "api", "db", "shop", "cron"].map(target).to_vec();
        let c = count(&every(), targets, &samples, NOW);
        assert_eq!((c.total, c.reporting), (5, 1));
        let why: Vec<_> = c.missing.iter().map(|m| (m.name.as_str(), m.server_id, m.reason, m.last_at)).collect();
        assert_eq!(
            why,
            [
                ("API", Some(b), MissingReason::Stale, Some(Timestamp(5))),
                ("DB", Some(a), MissingReason::NoData, None),
                ("SHOP", Some(b), MissingReason::Stale, Some(Timestamp(5))),
                ("CRON", None, MissingReason::NoData, None),
            ]
        );
        assert!(c.warning.unwrap().starts_with("1 of 5 services report this now."));
    }

    #[test]
    fn full_coverage_has_no_warning_and_a_deleted_id_does() {
        let a = ServerId::new();
        let samples = [sample("web", a, NOW.0 + 1, Some("running"))];
        assert_eq!(count(&every(), vec![target("web")], &samples, NOW).warning, None);

        let named = RuleScope::Services { ids: vec!["web".into(), "gone".into()] };
        let c = count(&named, vec![target("web")], &samples, NOW);
        assert_eq!((c.total, c.reporting, c.missing[0].reason), (2, 1, MissingReason::Deleted));
        assert!(count(&every(), Vec::new(), &[], NOW).warning.unwrap().contains("no service"));
    }
}
