//! Dispatch: sending due deliveries and recording each attempt.

use forge_core::alerts::{Alarm, AlarmState};
use forge_core::notifications::{
    AttemptResult, Channel, ChannelKind, Delivery, DeliveryAttempt, DeliveryEvent, DeliveryFilter, DeliveryStatus,
    FailureClass,
};
use forge_core::notifications::{EmailSettings, SmtpTls};
use forge_core::{AlarmId, ChannelId, DomainError, DomainResult, Timestamp};
use futures::StreamExt;

use self::background::Background;
use self::target::{parse_smtp_host, parse_target};

use super::*;

impl Notifier {
    /// Works on the deliveries that are due. One delivery's failure never
    /// stops the others.
    ///
    /// Channels are independent lanes: the deliveries of one channel go out
    /// one after the other, lanes run side by side, and a lane stops for
    /// this pass at its first timeout. A channel that timed out several
    /// times in a row is left alone for a while. A receiver that hangs
    /// therefore costs one request per pass, never the whole batch.
    pub async fn dispatch(&self) -> DomainResult<DispatchReport> {
        let now = self.clock.now();
        let due = self.store.due_deliveries(now, self.config.per_channel, self.config.batch).await?;
        let mut lanes: Vec<(ChannelId, Vec<Delivery>)> = Vec::new();

        for d in due {
            if self.pauses.paused(d.channel_id, now) {
                continue;
            }

            match lanes.iter_mut().find(|(c, _)| *c == d.channel_id) {
                Some((_, lane)) => lane.push(d),
                None => lanes.push((d.channel_id, vec![d])),
            }
        }

        let outcomes: Vec<Vec<Outcome>> = futures::stream::iter(lanes)
            .map(|(channel, lane)| self.dispatch_lane(channel, lane))
            .buffer_unordered(self.config.concurrency.max(1))
            .collect()
            .await;
        let mut report = DispatchReport::default();

        for o in outcomes.into_iter().flatten() {
            report.count(o);
        }

        Ok(report)
    }

    /// One channel's due deliveries, in order, until the first timeout.
    pub(crate) async fn dispatch_lane(&self, channel: ChannelId, lane: Vec<Delivery>) -> Vec<Outcome> {
        let mut outcomes = Vec::new();

        for d in lane {
            let id = d.id;

            let done = match self.dispatch_one(d).await {
                Ok(done) => done,
                Err(e) => {
                    tracing::warn!(delivery = %id, error = %e, "notification delivery skipped this pass");
                    Done::idle(Outcome::Skipped)
                }
            };

            outcomes.push(done.outcome);

            if !done.attempted {
                continue;
            }

            if done.error == Some(FailureClass::Timeout) {
                let until = Timestamp(self.clock.now().0 + ms(self.config.channel_pause));
                self.pauses.timed_out(channel, self.config.pause_after_timeouts, until);

                break;
            }

            self.pauses.answered(channel);
        }

        outcomes
    }

    /// Deletes final deliveries older than the retention, then the silences
    /// that ended before it and that no delivery names any more.
    pub async fn prune(&self) -> DomainResult<u64> {
        let before = Timestamp(self.clock.now().0 - ms(self.config.retention));
        let deliveries = self.store.prune_deliveries(before).await?;
        self.silences.prune(before).await?;

        Ok(deliveries)
    }

    /// Whether a delivery still applies to its alarm, and whether a silence
    /// holds it back. This is the one place a silence takes effect, and it
    /// runs just before the send: a silence that started after a delivery
    /// was planned (or while it waited for a retry) still covers it.
    pub(crate) async fn gate(&self, d: &Delivery, alarm: Option<&Alarm>) -> DomainResult<Gate> {
        let Some(alarm) = alarm else {
            // A test is sent by the request that asked for it. One found
            // here later was interrupted; nobody is waiting for it. A test
            // names no alarm, so no silence covers it.
            let stale = d.event == DeliveryEvent::Test && self.clock.now() >= d.next_attempt_at;
            return Ok(if stale { Gate::Cancel("the test was interrupted") } else { Gate::Send });
        };

        let applies = if d.event.is_firing() {
            if alarm.state != AlarmState::Firing {
                return Ok(Gate::Cancel("the alarm is no longer firing"));
            }

            // Acknowledging and silencing are independent: either one stops
            // a reminder, neither implies the other.
            if d.event == DeliveryEvent::Reminder && alarm.acknowledged_at.is_some() {
                return Ok(Gate::Cancel("the alarm was acknowledged"));
            }

            Gate::Send
        } else {
            match self.recovery_gate(alarm.id, Lane::of(d)).await? {
                cancel @ Gate::Cancel(_) => return Ok(cancel),
                other => other,
            }
        };

        match self.silences.covering_one(alarm, self.clock.now()).await? {
            Some(s) => Ok(Gate::Suppress(Box::new(s))),
            None => Ok(applies),
        }
    }

    /// Whether a recovery (resolved or ended) goes to a lane: only where
    /// the firing message arrived. A channel (or a policy's people) that
    /// never heard of the alarm gets no "recovered".
    pub(crate) async fn recovery_gate(&self, alarm: AlarmId, lane: Lane) -> DomainResult<Gate> {
        let filter = DeliveryFilter { alarm: Some(alarm), channel: Some(lane.channel), ..DeliveryFilter::default() };
        let firing: Vec<Delivery> = self
            .store
            .list_deliveries(&filter, 200)
            .await?
            .into_iter()
            .filter(|s| s.event.is_firing() && Lane::of(s) == lane)
            .collect();

        if firing.is_empty() || firing.iter().any(|s| s.status == DeliveryStatus::Sent) {
            return Ok(Gate::Send);
        }

        if firing.iter().any(|s| !s.status.is_final()) {
            return Ok(Gate::Wait);
        }

        if firing.iter().any(|s| s.status == DeliveryStatus::Suppressed) {
            return Ok(Gate::Cancel("the firing notification was silenced, so there is nothing to recover from"));
        }

        Ok(Gate::Cancel("the firing notification was never delivered"))
    }

    /// The message for a delivery, or the reason it cannot be built.
    pub(crate) async fn request(
        &self,
        d: &Delivery,
        channel: &Channel,
        alarm: Option<&Alarm>,
    ) -> Result<Message, Refusal> {
        let name = match alarm {
            Some(a) => self.names.name(&a.resource).await,
            None => None,
        };

        let base = self.config.public_url.get();
        let doc =
            payload::build(payload::Context { delivery: d, alarm, resource_name: name.as_deref(), public_url: &base });

        match channel.kind {
            // Turned into another kind after it was planned: people are
            // reached by email only.
            ChannelKind::Webhook | ChannelKind::Slack if d.recipients.is_some() => {
                Err(Refusal::fatal(FailureClass::Config))
            }
            ChannelKind::Email => {
                let background = self.background(d, alarm).await;
                self.mail_request(d, channel, &doc, &background).map(Message::Mail)
            }
            ChannelKind::Webhook | ChannelKind::Slack => self.http_request(d, channel, &doc).await.map(Message::Http),
        }
    }

    /// The host to connect to for `e`, checked against the current target
    /// rules: they may be stricter now than when the settings were saved.
    pub(crate) fn smtp_host(&self, e: &EmailSettings) -> Result<String, FailureClass> {
        let host =
            parse_smtp_host(&e.smtp_host, e.smtp_port, self.config.rules).map_err(|_| FailureClass::BlockedTarget)?;

        if e.tls == SmtpTls::None && (!self.config.rules.allow_http || e.username.is_some()) {
            return Err(FailureClass::BlockedTarget);
        }

        Ok(host)
    }

    /// The SMTP server of an email channel, checked against the current
    /// target rules, with its password opened.
    pub(crate) fn smtp<'a>(&self, channel: &'a Channel) -> Result<Smtp<'a>, Refusal> {
        let e = channel.email.as_ref().ok_or(Refusal::fatal(FailureClass::Config))?;
        let host = self.smtp_host(e).map_err(Refusal::fatal)?;

        let password = if e.password_set {
            let p = self
                .secrets
                .open_url(channel.id, &channel.sealed_url)
                .map_err(|_| Refusal::fatal(FailureClass::Secret))?;
            Some(p).filter(|p| !p.is_empty())
        } else {
            None
        };

        if e.username.is_some() && password.is_none() {
            return Err(Refusal::fatal(FailureClass::Secret));
        }

        Ok(Smtp { settings: e, host, password })
    }

    /// The email of an email channel's delivery.
    pub(crate) fn mail_request(
        &self,
        d: &Delivery,
        channel: &Channel,
        doc: &payload::Payload,
        background: &Background,
    ) -> Result<OutboundMail, Refusal> {
        let Smtp { settings: e, host, password } = self.smtp(channel)?;

        // A policy's people get blind copies at the addresses planned with
        // the delivery; the channel's own recipients are not added.
        let (to, bcc) = match &d.recipients {
            Some(r) if r.to.is_empty() => return Err(Refusal::fatal(FailureClass::Config)),
            Some(r) => (Vec::new(), r.to.clone()),
            None => (e.to.clone(), Vec::new()),
        };

        let brand = self.brand.mail_brand();
        let why =
            email::Why { policy: &d.policy_name, channel: &d.channel_name, times: self.times.as_ref(), brand: &brand };
        let written = email::write(doc, background, e.subject_prefix.as_deref(), why);

        Ok(OutboundMail {
            host,
            port: e.smtp_port,
            tls: e.tls,
            username: e.username.clone(),
            password,
            from: e.from.clone(),
            to,
            bcc,
            subject: written.subject,
            body: written.body,
            html: Some(written.html),
            icons: written.icons,
            mark: brand.mark,
            delivery_id: d.id,
            at: self.clock.now(),
        })
    }

    /// The HTTP request of a webhook or Slack-compatible delivery.
    pub(crate) async fn http_request(
        &self,
        d: &Delivery,
        channel: &Channel,
        doc: &payload::Payload,
    ) -> Result<Outbound, Refusal> {
        let url =
            self.secrets.open_url(channel.id, &channel.sealed_url).map_err(|_| Refusal::fatal(FailureClass::Config))?;

        // The rules may be stricter now than when the channel was saved.
        let target = parse_target(&url, self.config.rules).map_err(|_| Refusal::fatal(FailureClass::BlockedTarget))?;

        let body = match channel.kind {
            ChannelKind::Slack => serde_json::to_vec(&payload::SlackBody { text: payload::text(doc) }),
            ChannelKind::Webhook | ChannelKind::Email => serde_json::to_vec(doc),
        }
        .map_err(|_| Refusal::fatal(FailureClass::Config))?;

        let mut headers = vec![
            ("content-type", "application/json".to_owned()),
            (payload::HEADER_EVENT, d.event.as_str().to_owned()),
            (payload::HEADER_DELIVERY, d.id.to_string()),
        ];

        if let Some(item) = channel.secret_item {
            let secret = self.secrets.signing_secret(channel.workspace_id, item).await.map_err(|e| Refusal {
                class: FailureClass::Secret,
                // A missing item needs a person; a vault that could not be
                // read right now is worth another try.
                retry: !matches!(e, DomainError::NotFound(_)),
            })?;

            // The item's password may have been changed since the channel
            // was saved: never sign with a guessable key, never send unsigned.
            if secret.len() < MIN_SIGNING_SECRET {
                return Err(Refusal::fatal(FailureClass::Secret));
            }

            let at = self.clock.now().0 / 1000;
            headers.push((payload::HEADER_TIMESTAMP, at.to_string()));
            headers.push((payload::HEADER_SIGNATURE, payload::sign(&secret, at, &body)));
        }

        Ok(Outbound { url: target.url, headers, body })
    }

    pub(crate) async fn dispatch_one(&self, d: Delivery) -> DomainResult<Done> {
        let now = self.clock.now();

        let channel = match self.store.get_channel(d.channel_id).await? {
            Some(c) if c.enabled => c,
            other => {
                let why = if other.is_some() { "the channel is turned off" } else { "the channel was deleted" };
                self.store.cancel_delivery(d.id, why, now).await?;

                return Ok(Done::idle(Outcome::Cancelled));
            }
        };

        let alarm = match d.alarm_id {
            Some(id) => match self.alerts.get_alarm(id).await {
                Ok(a) => Some(a),
                Err(DomainError::NotFound(_)) => {
                    self.store.cancel_delivery(d.id, "the alarm no longer exists", now).await?;
                    return Ok(Done::idle(Outcome::Cancelled));
                }
                Err(e) => return Err(e),
            },
            None => None,
        };

        match self.gate(&d, alarm.as_ref()).await? {
            Gate::Send => {}
            Gate::Cancel(why) => {
                self.store.cancel_delivery(d.id, why, now).await?;
                return Ok(Done::idle(Outcome::Cancelled));
            }
            Gate::Wait => {
                self.store.postpone_delivery(d.id, Timestamp(now.0 + 15_000)).await?;
                return Ok(Done::idle(Outcome::Postponed));
            }
            Gate::Suppress(s) => {
                self.store.suppress_delivery(d.id, s.id, &silenced_detail(&s), now).await?;
                return Ok(Done::idle(Outcome::Suppressed));
            }
        }

        // A test is claimed by its own request ahead of its due time.
        let claim_at = if d.event == DeliveryEvent::Test { Timestamp(now.0.max(d.next_attempt_at.0)) } else { now };
        if !self.store.claim_delivery(d.id, claim_at, Timestamp(now.0 + ms(self.config.lease))).await? {
            return Ok(Done::idle(Outcome::Skipped));
        }

        let number = d.attempts + 1;
        let limit = if d.event == DeliveryEvent::Test { 1 } else { self.config.max_attempts.max(1) };
        let mut attempted = false;

        let (ok, http_status, error, retry) = if number > limit {
            // Every allowed attempt was started and the last one never
            // reported back (its lease ran out): no further send.
            (false, None, Some(FailureClass::Timeout), false)
        } else {
            match self.request(&d, &channel, alarm.as_ref()).await {
                Err(refusal) => (false, None, Some(refusal.class), refusal.retry),
                Ok(message) => {
                    attempted = true;

                    let outcome = match &message {
                        Message::Http(request) => self.transport.send(request).await,
                        Message::Mail(mail) => self.mail.send(mail).await,
                    };

                    match outcome {
                        SendOutcome::Status(s) | SendOutcome::Smtp(s) if (200..300).contains(&s) => {
                            (true, Some(s), None, false)
                        }
                        SendOutcome::Status(s) => (false, Some(s), Some(FailureClass::HttpStatus), retryable_status(s)),
                        SendOutcome::Smtp(c) => (false, Some(c), Some(FailureClass::SmtpReply), retryable_smtp(c)),
                        SendOutcome::Failed(class) => (false, None, Some(class), retryable_failure(class)),
                    }
                }
            }
        };

        let done = self.clock.now();
        let attempt = DeliveryAttempt {
            delivery_id: d.id,
            number,
            at: done,
            ok,
            http_status,
            error,
            duration_ms: (done.0 - now.0).max(0),
        };

        let (result, outcome) = if ok {
            (AttemptResult::Sent, Outcome::Sent)
        } else if retry && number < limit {
            let wait = retry_delay(self.config.retry, number, d.id);
            (AttemptResult::Retry(Timestamp(done.0 + ms(wait))), Outcome::Retried)
        } else {
            (AttemptResult::Failed, Outcome::Failed)
        };

        if !self.store.finish_attempt(&attempt, result).await? {
            // The lease ran out and a later attempt holds the delivery: this
            // one's result is not recorded and changes nothing.
            tracing::warn!(delivery = %d.id, attempt = number, "notification attempt finished after its lease was lost");
            return Ok(Done { outcome: Outcome::Skipped, error, attempted });
        }

        Ok(Done { outcome, error, attempted })
    }
}
