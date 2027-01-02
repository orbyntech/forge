//! Opens and resolves the alarms of terminal rules.

use std::sync::Arc;

use async_trait::async_trait;
use forge_core::alerts::{Alarm, AlarmEvent, AlarmState, AlertRepository, AlertRule, AlertStateRepository, RuleScope};
use forge_core::command_log::{CommandLogRepository, TerminalCommand, TerminalSession, TerminalWatcher};
use forge_core::{AlarmId, AlertRuleId, Clock, DomainError, DomainResult, EntityKind, EntityRef, ServerId, Timestamp};
use forge_rules::Value;
use serde::{Deserialize, Serialize};

use super::{TERMINAL_COMMAND, TERMINAL_OPEN, TerminalRule, is_terminal};
use crate::end_reason;

/// Matches added to one alarm's timeline; the command log has them all.
const MAX_MATCHES: u32 = 50;

/// What is remembered of a firing alarm.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Seen {
    pub(super) session: String,
    pub(super) last_match: i64,
    pub(super) matches: u32,
}

/// The `detail` of an alarm's events.
#[derive(Debug, Default, Serialize)]
pub(super) struct Detail<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) value: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) revision: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) session: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) reason: Option<&'a str>,
}

pub(super) fn event(alarm: AlarmId, at: Timestamp, kind: &str, detail: &Detail<'_>) -> DomainResult<AlarmEvent> {
    let detail = serde_json::to_value(detail).map_err(DomainError::internal)?;

    Ok(AlarmEvent { alarm_id: alarm, at, kind: kind.to_owned(), actor: None, detail })
}

/// Applies the terminal rules.
#[derive(Debug, Clone)]
pub struct TerminalRules {
    pub alerts: Arc<dyn AlertRepository>,
    pub state: Arc<dyn AlertStateRepository>,
    pub sessions: Arc<dyn CommandLogRepository>,
    pub clock: Arc<dyn Clock>,
}

/// `rule|resource|node|subject/session`: one alarm per rule and terminal.
fn fingerprint(rule: AlertRuleId, s: &TerminalSession, subject: &str) -> String {
    format!("{rule}|server:{}|{}|{subject}/{}", s.node.id, s.node.id, s.id)
}

/// Whether a stored tracker belongs to a terminal rule, by its fingerprint.
pub(crate) fn owns(fingerprint: &str) -> bool {
    fingerprint.split('|').nth(3).and_then(|s| s.split('/').next()).is_some_and(is_terminal)
}

fn covers(scope: &RuleScope, s: &TerminalSession) -> bool {
    match scope {
        RuleScope::Servers { ids } => ids.is_empty() || ids.iter().any(|i| i.to_string() == s.node.id),
        _ => false,
    }
}

/// Who and where, for the alarm: "ann (root) on lab-a".
fn who(s: &TerminalSession) -> String {
    let login = if s.login.is_empty() { String::new() } else { format!(" ({})", s.login) };

    let place = match &s.container {
        Some(c) => format!("{c} on {}", s.node.name),
        None => s.node.name.clone(),
    };

    format!("{}{login} on {place}", s.person)
}

impl TerminalRules {
    async fn rules(&self, s: &TerminalSession, subject: &str) -> DomainResult<Vec<(AlertRule, TerminalRule)>> {
        let all = self.alerts.list_rules(Some(s.workspace_id)).await?;

        Ok(all
            .into_iter()
            .filter(|r| r.enabled && r.subject == subject && covers(&r.scope, s))
            .filter_map(|r| match TerminalRule::parse(subject, &r.spec) {
                Ok(t) => Some((r, t)),
                Err(e) => {
                    tracing::warn!(rule = %r.id, error = %e, "alert rule skipped");
                    None
                }
            })
            .collect())
    }

    /// Opens the alarm of `rule` for the terminal, or adds to its timeline.
    async fn matched(&self, rule: &AlertRule, s: &TerminalSession, what: String, seen: &mut Seen) -> DomainResult<()> {
        let now = self.clock.now();
        let fp = fingerprint(rule.id, s, &rule.subject);
        let value = Value::State(what);
        seen.last_match = now.0;
        seen.matches = seen.matches.saturating_add(1);

        if let Some(a) = self.alerts.active_alarm(&fp).await? {
            if seen.matches <= MAX_MATCHES {
                let detail = Detail { value: Some(&value), ..Detail::default() };
                self.alerts.add_alarm_event(&event(a.id, now, "matched", &detail)?).await?;
            }

            return Ok(());
        }

        let alarm = Alarm {
            id: AlarmId::new(),
            workspace_id: rule.workspace_id,
            rule_id: rule.id,
            rule_revision: rule.revision,
            title: rule.name.clone(),
            severity: rule.severity,
            fingerprint: fp.clone(),
            resource: EntityRef::new(EntityKind::Server, &s.node.id),
            server: s.node.id.parse::<ServerId>().ok(),
            subject: rule.subject.clone(),
            state: AlarmState::Firing,
            fired_value: serde_json::to_value(&value).map_err(DomainError::internal)?,
            fired_at: now,
            resolved_at: None,
            end_reason: None,
            acknowledged_by: None,
            acknowledged_at: None,
            previous: self.alerts.last_alarm(&fp).await?.map(|a| a.id),
        };
        let detail = Detail { value: Some(&value), revision: Some(rule.revision), session: Some(&s.id), reason: None };
        let fired = event(alarm.id, now, "fired", &detail)?;

        match self.alerts.open_alarm(&alarm, &fired).await {
            // Opened by a heartbeat handled at the same time.
            Err(DomainError::Conflict(_)) => Ok(()),
            r => r,
        }
    }

    async fn remembered(&self, fp: &str, s: &TerminalSession) -> DomainResult<Seen> {
        let stored = self.state.trackers().await?.into_iter().find(|(f, ..)| f == fp);
        let seen = stored.and_then(|(.., v)| serde_json::from_value(v).ok());

        Ok(seen.unwrap_or_else(|| Seen { session: s.id.clone(), last_match: 0, matches: 0 }))
    }

    pub(super) async fn remember(&self, fp: String, rule: &AlertRule, seen: &Seen) -> DomainResult<()> {
        let v = serde_json::to_value(seen).map_err(DomainError::internal)?;

        self.state.save_trackers(&[(fp, rule.id, rule.revision, v)], self.clock.now()).await
    }

    /// Resolves the alarms whose terminal ended or went quiet, and ends
    /// those whose rule is gone. Returns how many.
    pub async fn settle(&self) -> DomainResult<usize> {
        let trackers: Vec<_> = self.state.trackers().await?.into_iter().filter(|(fp, ..)| owns(fp)).collect();

        let now = self.clock.now();
        let mut done = Vec::new();

        for (fp, _, v) in trackers {
            let Some(alarm) = self.alerts.active_alarm(&fp).await? else {
                done.push(fp);
                continue;
            };

            let rule = match self.alerts.get_rule(alarm.rule_id).await {
                Ok(r) => Some(r),
                Err(DomainError::NotFound(_)) => None,
                Err(e) => return Err(e),
            };

            let seen: Option<Seen> = serde_json::from_value(v).ok();

            if let Some((state, why)) = self.outcome(rule.as_ref(), alarm.rule_revision, seen.as_ref(), now).await? {
                self.close(&alarm, state, why, now).await?;
                done.push(fp);
            }
        }

        if !done.is_empty() {
            self.state.delete_trackers(&done).await?;
        }

        Ok(done.len())
    }

    /// How a firing alarm ends now, if it does.
    async fn outcome(
        &self,
        rule: Option<&AlertRule>,
        revision: i64,
        seen: Option<&Seen>,
        now: Timestamp,
    ) -> DomainResult<Option<(AlarmState, &'static str)>> {
        let Some(rule) = rule else { return Ok(Some((AlarmState::Ended, end_reason::RULE_DELETED))) };
        if !rule.enabled {
            return Ok(Some((AlarmState::Ended, end_reason::RULE_DISABLED)));
        }

        if rule.revision != revision {
            return Ok(Some((AlarmState::Ended, end_reason::RULE_CHANGED)));
        }

        let (Some(seen), Ok(spec)) = (seen, TerminalRule::parse(&rule.subject, &rule.spec)) else {
            return Ok(Some((AlarmState::Ended, end_reason::RULE_CHANGED)));
        };

        if rule.subject == TERMINAL_OPEN {
            let open = self.sessions.get_session(&seen.session).await?.is_some_and(|s| s.ended_at.is_none());

            return Ok((!open).then_some((AlarmState::Resolved, "the terminal ended")));
        }

        // Settled by whoever decides it, not by time.
        if super::is_asked(&rule.subject) && rule.subject != super::UNRECORDED {
            return Ok(None);
        }

        let quiet = now.0 - seen.last_match >= i64::from(spec.quiet_minutes) * 60_000;

        Ok(quiet.then_some((AlarmState::Resolved, "no further match")))
    }

    pub(super) async fn close(&self, a: &Alarm, state: AlarmState, why: &str, now: Timestamp) -> DomainResult<()> {
        let kind = if state == AlarmState::Resolved { "resolved" } else { "ended" };
        let closed = event(a.id, now, kind, &Detail { reason: Some(why), ..Detail::default() })?;
        let reason = (state == AlarmState::Ended).then_some(why);
        self.alerts.close_alarm(a.id, state, now, reason, &closed).await?;

        Ok(())
    }
}

#[async_trait]
impl TerminalWatcher for TerminalRules {
    async fn opened(&self, s: &TerminalSession) -> DomainResult<()> {
        for (rule, spec) in self.rules(s, TERMINAL_OPEN).await? {
            if !spec.compile()?.holds(s, None) {
                continue;
            }

            let fp = fingerprint(rule.id, s, &rule.subject);
            let mut seen = self.remembered(&fp, s).await?;
            self.matched(&rule, s, who(s), &mut seen).await?;
            self.remember(fp, &rule, &seen).await?;
        }

        Ok(())
    }

    async fn ran(&self, s: &TerminalSession, commands: &[TerminalCommand]) -> DomainResult<()> {
        for (rule, spec) in self.rules(s, TERMINAL_COMMAND).await? {
            let compiled = spec.compile()?;
            let hits: Vec<&TerminalCommand> = commands.iter().filter(|c| compiled.holds(s, Some(c))).collect();
            if hits.is_empty() {
                continue;
            }

            let fp = fingerprint(rule.id, s, &rule.subject);
            let mut seen = self.remembered(&fp, s).await?;

            for c in hits {
                let what = if spec.show_command { format!("{}: {}", who(s), shorten(&c.command)) } else { who(s) };
                self.matched(&rule, s, what, &mut seen).await?;
            }

            self.remember(fp, &rule, &seen).await?;
        }

        Ok(())
    }
}

/// A command short enough for a message.
fn shorten(command: &str) -> String {
    match command.char_indices().nth(300) {
        Some((at, _)) => format!("{}…", &command[..at]),
        None => command.to_owned(),
    }
}
