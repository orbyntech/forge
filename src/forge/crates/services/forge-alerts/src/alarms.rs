//! Alarm handling by operators (#11, D-087): the alarm list, the timeline,
//! acknowledgements and notes.

use std::collections::HashMap;
use std::sync::Arc;

use forge_core::alerts::{Alarm, AlarmEvent, AlarmFilter, AlarmState, AlertRepository, AlertStateRepository, MAX_NOTE};
use forge_core::{AlarmId, AlertRuleId, Clock, DomainError, DomainResult, Principal, Timestamp};
use forge_rules::{RuleSpec, Tracker};
use serde::Serialize;

use crate::parse_spec;

/// Operator events (acknowledgements and notes) one alarm may collect.
pub const MAX_OPERATOR_EVENTS: usize = 500;

/// A note as stored: trimmed. `Invalid` when it is too long or holds
/// control characters other than line breaks.
pub fn clean_note(n: &str) -> DomainResult<String> {
    let n = n.trim();
    if n.chars().count() > MAX_NOTE || n.chars().any(|c| c.is_control() && c != '\n') {
        return Err(DomainError::Invalid(format!("notes are at most {MAX_NOTE} characters")));
    }

    Ok(n.to_owned())
}

/// The detail of an acknowledgement or a note.
#[derive(Debug, Serialize)]
struct NoteDetail<'a> {
    note: &'a str,
}

fn note_detail(note: &str) -> DomainResult<serde_json::Value> {
    serde_json::to_value(NoteDetail { note }).map_err(DomainError::internal)
}

/// A firing alarm whose problem is gone, but not for long enough yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Recovering {
    /// When the problem was over.
    pub since: Timestamp,
    /// When the alarm resolves if the problem does not come back.
    pub until: Timestamp,
}

/// Alarms as operators see and handle them.
#[derive(Debug, Clone)]
pub struct Alarms {
    pub alerts: Arc<dyn AlertRepository>,
    pub state: Arc<dyn AlertStateRepository>,
    pub clock: Arc<dyn Clock>,
}

impl Alarms {
    /// One page of alarms, newest first.
    pub async fn page(&self, filter: &AlarmFilter, limit: u32) -> DomainResult<Vec<Alarm>> {
        self.alerts.list_alarms(filter, limit).await
    }

    /// One alarm.
    pub async fn get(&self, id: AlarmId) -> DomainResult<Alarm> {
        self.alerts.get_alarm(id).await
    }

    /// Which of `alarms` are in the recovery time of their rule, in the same
    /// order, as of the last evaluation.
    pub async fn recovering(&self, alarms: &[Alarm]) -> DomainResult<Vec<Option<Recovering>>> {
        let firing: Vec<String> =
            alarms.iter().filter(|a| a.state == AlarmState::Firing).map(|a| a.fingerprint.clone()).collect();

        if firing.is_empty() {
            return Ok(vec![None; alarms.len()]);
        }

        let trackers: HashMap<String, (i64, Tracker)> = self
            .state
            .trackers_of(&firing)
            .await?
            .into_iter()
            // Terminal rules keep something else there and never recover.
            .filter_map(|(fp, rev, state)| Some((fp, (rev, serde_json::from_value(state).ok()?))))
            .collect();

        let rules: HashMap<AlertRuleId, (i64, RuleSpec)> = self
            .alerts
            .list_rules(None)
            .await?
            .into_iter()
            .filter_map(|r| Some((r.id, (r.revision, parse_spec(&r.spec).ok()?))))
            .collect();

        let now = self.clock.now().0;

        Ok(alarms
            .iter()
            .map(|a| {
                let (tracked, tracker) = trackers.get(&a.fingerprint).filter(|_| a.state == AlarmState::Firing)?;
                let (_, spec) = rules.get(&a.rule_id).filter(|(revision, _)| revision == tracked)?;
                let since = tracker.recovering_since(spec, now)?;

                Some(Recovering { since: Timestamp(since), until: Timestamp(since + spec.recovery.hold_ms) })
            })
            .collect())
    }

    /// An alarm's timeline.
    pub async fn events(&self, id: AlarmId) -> DomainResult<Vec<AlarmEvent>> {
        self.alerts.alarm_events(id).await
    }

    /// Refuses another operator event on a full timeline (`Conflict`).
    pub async fn room_for_event(&self, id: AlarmId) -> DomainResult<()> {
        let n = self.alerts.alarm_events(id).await?.iter().filter(|e| e.actor.is_some()).count();
        if n >= MAX_OPERATOR_EVENTS {
            return Err(DomainError::Conflict(format!(
                "this alarm already has {MAX_OPERATOR_EVENTS} notes and acknowledgements"
            )));
        }

        Ok(())
    }

    /// Marks that `who` is on it, with a cleaned `note`; the alarm after.
    pub async fn acknowledge(&self, id: AlarmId, who: Principal, note: &str) -> DomainResult<Alarm> {
        let now = self.clock.now();
        let ev = AlarmEvent {
            alarm_id: id,
            at: now,
            kind: "acknowledged".into(),
            actor: Some(who.clone()),
            detail: note_detail(note)?,
        };
        self.alerts.acknowledge(id, Some(&who), now, &ev).await?;

        self.alerts.get_alarm(id).await
    }

    /// Takes the acknowledgement back; the alarm after.
    pub async fn unacknowledge(&self, id: AlarmId, who: Principal) -> DomainResult<Alarm> {
        let now = self.clock.now();
        let ev = AlarmEvent {
            alarm_id: id,
            at: now,
            kind: "unacknowledged".into(),
            actor: Some(who),
            detail: serde_json::Value::Object(serde_json::Map::new()),
        };
        self.alerts.acknowledge(id, None, now, &ev).await?;

        self.alerts.get_alarm(id).await
    }

    /// Adds a cleaned, non-empty `note` by `who` to the timeline.
    pub async fn add_note(&self, id: AlarmId, who: Principal, note: &str) -> DomainResult<()> {
        let ev = AlarmEvent {
            alarm_id: id,
            at: self.clock.now(),
            kind: "note".into(),
            actor: Some(who),
            detail: note_detail(note)?,
        };

        self.alerts.add_alarm_event(&ev).await
    }
}
