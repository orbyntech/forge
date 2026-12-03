//! Planning: turning alarm transitions into deliveries.

use std::collections::{HashMap, HashSet};

use forge_core::alerts::{Alarm, AlarmFilter, AlarmState};
use forge_core::notifications::{
    Channel, ChannelKind, Delivery, DeliveryEvent, DeliveryFilter, DeliveryStatus, MAX_REMINDERS, NotificationPolicy,
    PolicyEvent, TransitionKind, after_silence_key, dedupe_key, people_dedupe_key,
};
use forge_core::{AlarmId, ChannelId, DeliveryId, DomainError, DomainResult, Timestamp, WorkspaceId};

use super::*;

impl Notifier {
    pub(crate) fn new_delivery(
        alarm: &Alarm,
        event: DeliveryEvent,
        occurrence: i64,
        policy: &NotificationPolicy,
        channel: &Channel,
        now: Timestamp,
    ) -> Delivery {
        Delivery {
            id: DeliveryId::new(),
            workspace_id: alarm.workspace_id,
            alarm_id: Some(alarm.id),
            event,
            occurrence,
            policy_id: Some(policy.id),
            channel_id: channel.id,
            dedupe_key: dedupe_key(alarm.id, event, occurrence, policy.id, channel.id),
            status: DeliveryStatus::Pending,
            attempts: 0,
            next_attempt_at: now,
            lease_until: None,
            last_error: None,
            last_http_status: None,
            detail: None,
            silence_id: None,
            after_silence: false,
            released_at: None,
            created_at: now,
            finished_at: None,
            channel_name: channel.name.clone(),
            policy_name: policy.name.clone(),
            alarm_title: alarm.title.clone(),
            resource: Some(alarm.resource.clone()),
            recipients: None,
        }
    }

    /// The deliveries to people of the policies that email users or roles:
    /// one per policy, through its email channel, to the people resolved
    /// now. The addresses are kept with the delivery, so retries and the
    /// message after a silence go to the same people. A policy whose people
    /// all resolve to nobody records a `cancelled` delivery that says so.
    pub(crate) async fn people_deliveries(
        &self,
        alarm: &Alarm,
        event: DeliveryEvent,
        occurrence: i64,
        policies: &[&NotificationPolicy],
        channels: &HashMap<ChannelId, Channel>,
        now: Timestamp,
    ) -> DomainResult<Vec<Delivery>> {
        let mut out = Vec::new();

        for p in policies.iter().filter(|p| p.emails_people()) {
            let Some(c) =
                p.email_channel.and_then(|id| channels.get(&id)).filter(|c| c.enabled && c.kind == ChannelKind::Email)
            else {
                continue;
            };

            let key = people_dedupe_key(alarm.id, event, occurrence, p.id, c.id);
            if event == DeliveryEvent::Reminder && self.planned(alarm.id, c.id, &key).await? {
                // Planning runs every few seconds: resolving people again
                // for a reminder that exists would only cost reads.
                continue;
            }

            let recipients = self.people.resolve(p, alarm, |raw| self.mail.mailbox(raw).ok()).await?;
            let mut d = Self::new_delivery(alarm, event, occurrence, p, c, now);
            d.dedupe_key = key;

            if recipients.to.is_empty() {
                d.status = DeliveryStatus::Cancelled;
                d.detail = Some(NO_RECIPIENTS.to_owned());
                d.finished_at = Some(now);
            }

            d.recipients = Some(recipients);
            out.push(d);
        }

        Ok(out)
    }

    /// Whether a delivery with this dedupe key exists for the alarm and
    /// channel.
    pub(crate) async fn planned(&self, alarm: AlarmId, channel: ChannelId, key: &str) -> DomainResult<bool> {
        let filter = DeliveryFilter { alarm: Some(alarm), channel: Some(channel), ..DeliveryFilter::default() };
        Ok(self.store.list_deliveries(&filter, 500).await?.iter().any(|d| d.dedupe_key == key))
    }

    /// The deliveries of one alarm event: one per enabled channel of every
    /// matching policy. A channel reached through two policies gets one
    /// message (the first policy by name).
    pub(crate) fn fan_out(
        alarm: &Alarm,
        event: DeliveryEvent,
        occurrence: i64,
        policies: &[&NotificationPolicy],
        channels: &HashMap<ChannelId, Channel>,
        now: Timestamp,
    ) -> Vec<Delivery> {
        let mut seen: HashSet<ChannelId> = HashSet::new();
        let mut out = Vec::new();

        for p in policies {
            for c in p.channels.iter().filter_map(|id| channels.get(id)).filter(|c| c.enabled) {
                if seen.insert(c.id) {
                    out.push(Self::new_delivery(alarm, event, occurrence, p, c, now));
                }
            }
        }

        out
    }

    /// Turns unplanned alarm transitions into deliveries, settles what ended
    /// silences held back, then adds due reminders. Safe to run again at any
    /// point. Each step runs even when an earlier one could not read the
    /// store, and a transition that fails is skipped, not waited for.
    pub async fn plan(&self) -> DomainResult<PlanReport> {
        let now = self.clock.now();
        let mut report = PlanReport::default();
        let transitions = self.plan_transitions(now, &mut report).await;
        let after_silence = self.plan_after_silences(now).await;
        let reminders = self.plan_reminders(now).await;
        transitions?;
        report.after_silence = after_silence?;
        report.reminders = reminders?;

        Ok(report)
    }

    /// Settles the suppressed deliveries whose silence has ended.
    ///
    /// Per alarm: while another active silence still covers it, its
    /// suppressed deliveries move under that silence. Otherwise each channel
    /// gets at most one message that brings it up to date, marked
    /// `after_silence`:
    ///
    /// * the alarm still fires: `fired` when the firing message was held
    ///   back, `reminder` when only reminders were;
    /// * the alarm closed and its recovery was held back: the recovery,
    ///   where the channel had been told the alarm fired;
    /// * otherwise nothing (an alarm that fired and closed inside the
    ///   silence sends no message at all).
    pub(crate) async fn plan_after_silences(&self, now: Timestamp) -> DomainResult<usize> {
        let ended = self.store.ended_suppressions(now, self.config.batch.max(1) * 4).await?;
        let mut alarms: Vec<AlarmId> = Vec::new();
        let mut orphans: Vec<DeliveryId> = Vec::new();

        for d in &ended {
            match d.alarm_id {
                Some(a) if !alarms.contains(&a) => alarms.push(a),
                Some(_) => {}
                None => orphans.push(d.id),
            }
        }

        if !orphans.is_empty() {
            self.store.release_suppressed(&orphans, &[], now).await?;
        }

        let mut added = 0;

        for alarm_id in alarms {
            // One alarm that cannot be settled must not hold up the others;
            // it is found again on the next pass.
            match self.settle_alarm(alarm_id, now).await {
                Ok(n) => added += n,
                Err(e) => tracing::warn!(alarm = %alarm_id, error = %e, "suppressed deliveries not settled this pass"),
            }
        }

        Ok(added)
    }

    /// Settles one alarm's suppressed deliveries. Returns the messages added.
    pub(crate) async fn settle_alarm(&self, alarm_id: AlarmId, now: Timestamp) -> DomainResult<usize> {
        // The whole group, not only the part a batch happened to hold: the
        // decision below is made once per alarm and channel.
        let held = self.store.unsettled_suppressions(alarm_id).await?;
        let ids: Vec<DeliveryId> = held.iter().map(|d| d.id).collect();

        let alarm = match self.alerts.get_alarm(alarm_id).await {
            Ok(a) => a,
            // The alarm is gone: nothing to say about it.
            Err(DomainError::NotFound(_)) => return self.store.release_suppressed(&ids, &[], now).await,
            Err(e) => return Err(e),
        };

        if let Some(s) = self.silences.covering_one(&alarm, now).await? {
            let moved: Vec<DeliveryId> = held.iter().filter(|d| d.silence_id != Some(s.id)).map(|d| d.id).collect();
            self.store.hold_suppressed(&moved, s.id, &silenced_detail(&s)).await?;

            return Ok(0);
        }

        let mut by_lane: Vec<(Lane, Vec<&Delivery>)> = Vec::new();

        for d in &held {
            match by_lane.iter_mut().find(|(l, _)| *l == Lane::of(d)) {
                Some((_, group)) => group.push(d),
                None => by_lane.push((Lane::of(d), vec![d])),
            }
        }

        let mut follow_ups = Vec::new();

        for (lane, group) in by_lane {
            // Oldest first: the newest of a kind is the last one.
            let newest = |event: fn(DeliveryEvent) -> bool| group.iter().rev().find(|d| event(d.event)).copied();

            let stands_for = if alarm.state == AlarmState::Firing {
                newest(|e| e == DeliveryEvent::Fired).or_else(|| newest(|e| e == DeliveryEvent::Reminder))
            } else {
                match newest(|e| !e.is_firing()) {
                    Some(d) if !matches!(self.recovery_gate(alarm.id, lane).await?, Gate::Cancel(_)) => Some(d),
                    _ => None,
                }
            };

            if let Some(d) = stands_for {
                follow_ups.push(Self::after_silence(d, now));
            }
        }

        self.store.release_suppressed(&ids, &follow_ups, now).await
    }

    /// The message that stands for a suppressed delivery once its silence
    /// has ended.
    pub(crate) fn after_silence(held: &Delivery, now: Timestamp) -> Delivery {
        let id = DeliveryId::new();

        let dedupe_key = match (held.alarm_id, held.silence_id, Lane::of(held).people_of) {
            (Some(alarm), Some(silence), None) => after_silence_key(alarm, held.event, silence, held.channel_id),
            // A policy's people keep their own message, with the addresses
            // the held delivery was planned for.
            (Some(alarm), Some(silence), Some(policy)) => {
                format!("{}|people:{policy}", after_silence_key(alarm, held.event, silence, held.channel_id))
            }
            // Not reachable for a suppressed alarm delivery; still unique.
            _ => format!("after-silence|{id}"),
        };

        Delivery {
            id,
            dedupe_key,
            status: DeliveryStatus::Pending,
            attempts: 0,
            next_attempt_at: now,
            lease_until: None,
            last_error: None,
            last_http_status: None,
            detail: None,
            after_silence: true,
            released_at: None,
            created_at: now,
            finished_at: None,
            ..held.clone()
        }
    }

    /// The deliveries of one transition, added with its "planned" mark.
    pub(crate) async fn plan_one(
        &self,
        t: &forge_core::notifications::AlarmTransition,
        policies: &[NotificationPolicy],
        channels: &HashMap<ChannelId, Channel>,
        now: Timestamp,
    ) -> DomainResult<usize> {
        let deliveries = match self.alerts.get_alarm(t.alarm_id).await {
            Ok(alarm) => {
                let wanted = match t.kind {
                    TransitionKind::Fired => PolicyEvent::Fired,
                    TransitionKind::Resolved | TransitionKind::Ended => PolicyEvent::Resolved,
                };

                let matching: Vec<&NotificationPolicy> =
                    policies.iter().filter(|p| p.events.contains(&wanted) && policy_matches(p, &alarm)).collect();
                let mut out = Self::fan_out(&alarm, t.kind.into(), 0, &matching, channels, now);
                out.extend(self.people_deliveries(&alarm, t.kind.into(), 0, &matching, channels, now).await?);
                out
            }
            // The alarm is gone: nothing to say about it.
            Err(DomainError::NotFound(_)) => Vec::new(),
            Err(e) => return Err(e),
        };

        self.store.plan_transition(t, &deliveries, now).await
    }

    pub(crate) async fn plan_transitions(&self, now: Timestamp, report: &mut PlanReport) -> DomainResult<()> {
        let transitions = self.store.unplanned_transitions(self.config.batch.max(1) * 4).await?;
        let mut policies: HashMap<WorkspaceId, Vec<NotificationPolicy>> = HashMap::new();
        let mut channels: HashMap<WorkspaceId, HashMap<ChannelId, Channel>> = HashMap::new();
        let workspaces: HashSet<WorkspaceId> = transitions.iter().map(|t| t.workspace_id).collect();

        for ws in workspaces {
            policies.insert(ws, self.store.list_policies(Some(ws)).await?);
            let list = self.store.list_channels(ws).await?;
            channels.insert(ws, list.into_iter().map(|c| (c.id, c)).collect());
        }

        let none = HashMap::new();

        for t in &transitions {
            let known_policies = policies.get(&t.workspace_id).map_or(&[][..], Vec::as_slice);
            let known_channels = channels.get(&t.workspace_id).unwrap_or(&none);
            match self.plan_one(t, known_policies, known_channels, now).await {
                Ok(added) => {
                    report.deliveries += added;
                    report.transitions += 1;
                }
                // One transition that cannot be planned must not hold up the
                // others: count the failure, go on, and give it up for good
                // after `PLAN_FAILURE_LIMIT` passes.
                Err(e) => {
                    report.failed += 1;
                    let reason: String = e.to_string().chars().take(200).collect();
                    match self.store.fail_transition(t, PLAN_FAILURE_LIMIT, &reason, now).await {
                        Ok(true) => {
                            report.abandoned += 1;
                            tracing::error!(
                                alarm = %t.alarm_id,
                                kind = t.kind.as_str(),
                                error = %e,
                                "alarm transition given up: no notification is sent for it"
                            );
                        }
                        Ok(false) => {
                            tracing::warn!(alarm = %t.alarm_id, kind = t.kind.as_str(), error = %e, "alarm transition not planned this pass");
                        }
                        Err(e2) => {
                            tracing::warn!(alarm = %t.alarm_id, error = %e2, "could not record a planning failure");
                        }
                    }
                }
            }
        }

        Ok(())
    }

    /// Adds the reminder that is due for every firing, unacknowledged alarm
    /// a policy with a repeat interval matches. The reminder's number is the
    /// count of whole intervals since the alarm fired, so a pass that runs
    /// late adds one reminder, not one per interval missed.
    pub(crate) async fn plan_reminders(&self, now: Timestamp) -> DomainResult<usize> {
        let repeating: Vec<NotificationPolicy> = self
            .store
            .list_policies(None)
            .await?
            .into_iter()
            .filter(|p| p.enabled && p.repeat_interval_secs.is_some() && p.events.contains(&PolicyEvent::Fired))
            .collect();
        let mut by_workspace: HashMap<WorkspaceId, Vec<NotificationPolicy>> = HashMap::new();

        for p in repeating {
            by_workspace.entry(p.workspace_id).or_default().push(p);
        }

        let mut added = 0;

        for (ws, policies) in by_workspace {
            let channels: HashMap<ChannelId, Channel> =
                self.store.list_channels(ws).await?.into_iter().map(|c| (c.id, c)).collect();
            let filter = AlarmFilter { workspaces: Some(vec![ws]), active: true, ..AlarmFilter::default() };
            let firing = self.alerts.list_alarms(&filter, 1000).await?;
            let mut due = Vec::new();

            for alarm in firing.iter().filter(|a| a.acknowledged_at.is_none()) {
                // Policies by reminder number, so each number fans out once.
                let mut by_number: HashMap<i64, Vec<&NotificationPolicy>> = HashMap::new();

                for p in policies.iter().filter(|p| policy_matches(p, alarm)) {
                    let every = i64::from(p.repeat_interval_secs.unwrap_or(u32::MAX)) * 1000;
                    let n = (now.0 - alarm.fired_at.0) / every;
                    if (1..=MAX_REMINDERS).contains(&n) {
                        by_number.entry(n).or_default().push(p);
                    }
                }

                for (n, matching) in by_number {
                    due.extend(Self::fan_out(alarm, DeliveryEvent::Reminder, n, &matching, &channels, now));

                    // One alarm whose people cannot be resolved must not
                    // hold up the other reminders; it is tried next pass.
                    match self.people_deliveries(alarm, DeliveryEvent::Reminder, n, &matching, &channels, now).await {
                        Ok(people) => due.extend(people),
                        Err(e) => {
                            tracing::warn!(alarm = %alarm.id, error = %e, "reminder to people not planned this pass")
                        }
                    }
                }
            }

            if !due.is_empty() {
                added += self.store.add_deliveries(&due).await?;
            }
        }

        Ok(added)
    }
}
