//! Alarms for requests that wait for an approval, and for break-glass
//! (D-336).
//!
//! They go through ordinary alert rules, so that severity, nodes, channels
//! and silences work as for any other alarm. A workspace without such a rule
//! gets one the first time it is needed: nobody should have to know about it
//! before an emergency.

use async_trait::async_trait;
use forge_core::alerts::{Alarm, AlarmState, AlertRule, RuleScope};
use forge_core::remote_requests::{RemoteAlarm, RemoteAlarms, RemoteEvent};
use forge_core::{AlarmId, AlertRuleId, DomainError, DomainResult, EntityRef, Principal, WorkspaceId};
use forge_rules::Value;

use super::watch::{Detail, Seen, TerminalRules, event};
use super::{BREAK_GLASS, REMOTE_REQUEST, UNRECORDED, templates};
use crate::catalog::TemplateSpec;

const fn subject(e: RemoteEvent) -> &'static str {
    match e {
        RemoteEvent::Request => REMOTE_REQUEST,
        RemoteEvent::BreakGlass => BREAK_GLASS,
        RemoteEvent::Unrecorded => UNRECORDED,
    }
}

fn resource(a: &RemoteAlarm) -> EntityRef {
    a.server_id.map_or_else(|| EntityRef::workspace(a.workspace_id), EntityRef::server)
}

/// `rule|resource|node|subject/key`, as every terminal rule has it.
fn fingerprint(rule: AlertRuleId, a: &RemoteAlarm) -> String {
    let node = a.server_id.map_or_else(String::new, |s| s.to_string());

    format!("{rule}|{}|{node}|{}/{}", resource(a), subject(a.event), a.key)
}

fn covers(scope: &RuleScope, a: &RemoteAlarm) -> bool {
    match (scope, a.server_id) {
        (RuleScope::Servers { ids }, Some(s)) => ids.is_empty() || ids.contains(&s),
        (RuleScope::Servers { ids }, None) => ids.is_empty(),
        _ => false,
    }
}

impl TerminalRules {
    /// The rules for an event; made from the template when the workspace
    /// has none. One that was switched off stays off.
    async fn asked_rules(&self, a: &RemoteAlarm) -> DomainResult<Vec<AlertRule>> {
        let subject = subject(a.event);
        let mut rules = self.alerts.list_rules(Some(a.workspace_id)).await?;
        rules.retain(|r| r.subject == subject);

        if rules.is_empty() {
            let rule = self.made_from_template(a)?;
            self.alerts.create_rule(&rule).await?;
            rules.push(rule);
        }

        rules.retain(|r| r.enabled && covers(&r.scope, a));

        Ok(rules)
    }

    fn made_from_template(&self, a: &RemoteAlarm) -> DomainResult<AlertRule> {
        let template = templates()
            .into_iter()
            .find(|t| t.subject == subject(a.event))
            .ok_or_else(|| DomainError::Internal("no alert template for this event".into()))?;

        let TemplateSpec::Terminal(spec) = &template.spec else {
            return Err(DomainError::Internal("the alert template is not about terminals".into()));
        };

        let now = self.clock.now();

        Ok(AlertRule {
            id: AlertRuleId::new(),
            workspace_id: a.workspace_id,
            name: template.name,
            description: template.description,
            enabled: true,
            severity: template.severity,
            scope: RuleScope::Servers { ids: Vec::new() },
            subject: template.subject,
            spec: serde_json::to_value(spec).map_err(DomainError::internal)?,
            revision: 1,
            created_by: Principal::User(a.user_id),
            created_at: now,
            updated_at: now,
        })
    }
}

#[async_trait]
impl RemoteAlarms for TerminalRules {
    async fn raise(&self, a: &RemoteAlarm) -> DomainResult<()> {
        let now = self.clock.now();
        let value = Value::State(a.text.clone());

        for rule in self.asked_rules(a).await? {
            let fp = fingerprint(rule.id, a);
            let alarm = Alarm {
                id: AlarmId::new(),
                workspace_id: rule.workspace_id,
                rule_id: rule.id,
                rule_revision: rule.revision,
                title: rule.name.clone(),
                severity: rule.severity,
                fingerprint: fp.clone(),
                resource: resource(a),
                server: a.server_id,
                subject: rule.subject.clone(),
                state: AlarmState::Firing,
                fired_value: serde_json::to_value(&value).map_err(DomainError::internal)?,
                fired_at: now,
                resolved_at: None,
                end_reason: None,
                acknowledged_by: None,
                acknowledged_at: None,
                previous: None,
            };
            let detail = Detail { value: Some(&value), revision: Some(rule.revision), ..Detail::default() };

            match self.alerts.open_alarm(&alarm, &event(alarm.id, now, "fired", &detail)?).await {
                Ok(()) | Err(DomainError::Conflict(_)) => {}
                Err(e) => return Err(e),
            }

            // Kept, so that a rule that goes away takes its alarm with it.
            let seen = Seen { session: a.key.clone(), last_match: now.0, matches: 1 };
            self.remember(fp, &rule, &seen).await?;
        }

        Ok(())
    }

    async fn settle(&self, e: RemoteEvent, _workspace: WorkspaceId, key: &str, why: &str) -> DomainResult<()> {
        let end = format!("|{}/{key}", subject(e));
        let open: Vec<String> =
            self.state.trackers().await?.into_iter().map(|(fp, ..)| fp).filter(|fp| fp.ends_with(&end)).collect();

        for fp in &open {
            if let Some(alarm) = self.alerts.active_alarm(fp).await? {
                self.close(&alarm, AlarmState::Resolved, why, self.clock.now()).await?;
            }
        }

        if open.is_empty() { Ok(()) } else { self.state.delete_trackers(&open).await }
    }
}
