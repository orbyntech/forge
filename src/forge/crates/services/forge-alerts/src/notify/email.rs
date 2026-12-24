//! What an email notification says (#11, D-113): a subject that sorts and
//! filters well, a plain-text body with the same facts as the
//! Slack-compatible text, and a designed HTML part ([`html`], D-119). Built
//! from the same [`Payload`] as the other channel kinds, so every kind tells
//! the same story.
//!
//! Values that come from rules and nodes (titles, names, observed states)
//! are made one line, bounded, stripped of invisible and direction-changing
//! characters, and kept from turning into links. The only link is the
//! console's. Nothing from the vault and no SMTP setting is ever part of a
//! message.

use forge_core::alerts::AlarmState;
use forge_core::mail_brand::{FORGE_NAME, MailBrand};
use forge_core::notifications::DeliveryEvent;
use forge_core::shown_time::ShownTime;

pub use forge_core::mail::mail_plain;

use super::payload::Payload;

pub mod html;

pub use html::{MARK_CID, Why, html, letter};

/// A channel test's message, which names Forge for every kind of channel.
fn test_message(p: &Payload, brand: &MailBrand) -> String {
    p.message.as_deref().unwrap_or("Test notification from Orbyn Forge.").replace(FORGE_NAME, &brand.name)
}

/// The marker of an event in the subject: `FIRING`, `REMINDER`, `RESOLVED`,
/// `ENDED` or `TEST`.
#[must_use]
pub const fn marker(event: DeliveryEvent) -> &'static str {
    match event {
        DeliveryEvent::Fired => "FIRING",
        DeliveryEvent::Reminder => "REMINDER",
        DeliveryEvent::Resolved => "RESOLVED",
        DeliveryEvent::Ended => "ENDED",
        DeliveryEvent::Test => "TEST",
    }
}

/// The subject: `[FIRING][critical] Node offline — lab-b`, after the
/// channel's prefix, with ` (after silence)` when a silence held the news
/// back.
#[must_use]
pub fn subject(p: &Payload, prefix: Option<&str>, brand: &MailBrand) -> String {
    let mut s = String::new();

    if let Some(pre) = prefix.map(mail_plain).filter(|x| !x.trim().is_empty()) {
        s.push_str(pre.trim());
        s.push(' ');
    }

    s.push('[');
    s.push_str(marker(p.event.kind));
    s.push(']');

    match &p.alarm {
        Some(a) => {
            s.push_str(&format!("[{}] {}", a.severity.as_str(), mail_plain(&a.title)));

            if let Some(r) = &p.resource {
                s.push_str(" \u{2014} ");
                s.push_str(&mail_plain(r.name.as_deref().unwrap_or(&r.id)));
            }
        }
        None => s.push_str(&format!(" Test notification from {}", mail_plain(&brand.name))),
    }

    if p.after_silence.is_some() {
        s.push_str(" (after silence)");
    }

    s
}

fn observed(value: &serde_json::Value) -> Option<String> {
    match value.get("value") {
        Some(serde_json::Value::String(s)) => Some(mail_plain(s)),
        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

/// The plain-text body; `times` writes its times.
#[must_use]
pub fn body(p: &Payload, times: &dyn ShownTime, brand: &MailBrand) -> String {
    let Some(alarm) = &p.alarm else {
        return format!(
            "{}\n\nThis channel can deliver {} alarm notifications.\nSent at: {}\nDelivery: {}\n",
            test_message(p, brand),
            mail_plain(&brand.name),
            times.show(p.event.at),
            p.delivery_id
        );
    };

    let head = match p.event.kind {
        DeliveryEvent::Fired => "An alarm is firing.",
        DeliveryEvent::Reminder => "An alarm is still firing.",
        DeliveryEvent::Resolved => "An alarm recovered.",
        DeliveryEvent::Ended => "Tracking of an alarm ended without recovery.",
        DeliveryEvent::Test => "Test notification.",
    };

    let mut lines = vec![head.to_owned(), String::new()];
    lines.push(format!("Alarm:    {}", mail_plain(&alarm.title)));
    lines.push(format!("Severity: {}", alarm.severity.as_str()));

    let state = match alarm.state {
        AlarmState::Firing => "firing",
        AlarmState::Resolved => "resolved",
        AlarmState::Ended => "ended",
    };

    lines.push(format!("State:    {state}"));

    if let Some(r) = &p.resource {
        let name = r.name.as_deref().unwrap_or(&r.id);
        lines.push(format!("Resource: {} {}", mail_plain(&r.kind), mail_plain(name)));
    }

    if let Some(o) = &p.observation {
        match observed(&o.value) {
            Some(v) => lines.push(format!("Observed: {} = {v}", mail_plain(&o.subject))),
            None => lines.push(format!("Observed: {}", mail_plain(&o.subject))),
        }
    }

    lines.push(format!("Fired at: {}", times.show(alarm.fired_at)));

    if let Some(at) = alarm.resolved_at {
        lines.push(format!("Closed at: {}", times.show(at)));
    }

    match p.event.kind {
        DeliveryEvent::Ended => {
            let why = alarm.end_reason.as_deref().unwrap_or("tracking stopped");
            lines.push(format!("Tracking ended without recovery: {}", mail_plain(why)));
        }
        DeliveryEvent::Reminder if !alarm.acknowledged => lines.push("Nobody has acknowledged this alarm.".to_owned()),
        _ => {}
    }

    if p.after_silence.is_some() {
        lines.push("Sent now because a silence that held this back has ended.".to_owned());
    }

    if let Some(l) = &p.links {
        lines.push(String::new());
        lines.push(format!("Open the alarm: {}", l.alarm));
    }

    lines.push(String::new());
    lines.push(format!("Alarm {}, delivery {}", alarm.id, p.delivery_id));
    let mut text = lines.join("\n");
    text.push('\n');

    text
}

#[cfg(test)]
mod tests {
    use forge_core::alerts::Severity;
    use forge_core::{AlarmId, DeliveryId, SilenceId, Timestamp, WorkspaceId};

    use super::super::payload::{AfterSilence, AlarmView, EventView, Links, ObservationView, ResourceView};
    use forge_core::shown_time::UtcTime;

    use super::*;

    fn payload(event: DeliveryEvent) -> Payload {
        Payload {
            schema_version: 1,
            delivery_id: DeliveryId::new(),
            workspace_id: WorkspaceId::new(),
            event: EventView {
                kind: event,
                is_resolved: event == DeliveryEvent::Resolved,
                occurrence: 0,
                at: Timestamp(0),
            },
            alarm: Some(AlarmView {
                id: AlarmId::new(),
                title: "Node offline".into(),
                severity: Severity::Critical,
                state: AlarmState::Firing,
                fired_at: Timestamp(1_763_285_400_000),
                resolved_at: None,
                end_reason: None,
                acknowledged: false,
                acknowledged_at: None,
            }),
            rule: None,
            resource: Some(ResourceView {
                kind: "server".into(),
                id: "s-1".into(),
                name: Some("lab-b".into()),
                server_id: None,
            }),
            observation: Some(ObservationView {
                subject: "node.agent.status".into(),
                value: serde_json::json!({"type": "state", "value": "offline"}),
            }),
            links: Some(Links { alarm: "https://forge.example.com/alerts?alarm=a".into() }),
            message: None,
            after_silence: None,
        }
    }

    #[test]
    fn subjects_name_the_event_severity_alarm_and_resource() {
        assert_eq!(
            subject(&payload(DeliveryEvent::Fired), None, &MailBrand::FORGE),
            "[FIRING][critical] Node offline \u{2014} lab-b"
        );
        assert_eq!(
            subject(&payload(DeliveryEvent::Resolved), Some("[prod]"), &MailBrand::FORGE),
            "[prod] [RESOLVED][critical] Node offline \u{2014} lab-b"
        );
        assert!(
            subject(&payload(DeliveryEvent::Reminder), None, &MailBrand::FORGE).starts_with("[REMINDER][critical]")
        );
        assert!(subject(&payload(DeliveryEvent::Ended), None, &MailBrand::FORGE).starts_with("[ENDED]"));
        let mut p = payload(DeliveryEvent::Fired);
        p.after_silence = Some(AfterSilence { silence_id: SilenceId::new() });
        assert!(subject(&p, None, &MailBrand::FORGE).ends_with("lab-b (after silence)"));
        let mut t = payload(DeliveryEvent::Test);
        t.alarm = None;
        t.resource = None;
        t.message = Some("Test notification from Orbyn Forge. No alarm fired.".into());
        assert_eq!(subject(&t, Some("  "), &MailBrand::FORGE), "[TEST] Test notification from Orbyn Forge");
        assert!(
            body(&t, &UtcTime, &MailBrand::FORGE).starts_with("Test notification from Orbyn Forge. No alarm fired.")
        );
    }

    #[test]
    fn values_cannot_add_lines_headers_or_links() {
        let mut p = payload(DeliveryEvent::Fired);
        if let Some(a) = p.alarm.as_mut() {
            a.title = "x\r\nBcc: victim@example.com\u{202e} see https://evil.example".into();
        }

        let s = subject(&p, Some("[ops]\r\nX-Evil: 1"), &MailBrand::FORGE);
        assert!(!s.contains('\n') && !s.contains('\r') && !s.contains('\u{202e}'), "{s}");
        assert!(!s.contains("https://evil"), "{s}");
        let b = body(&p, &UtcTime, &MailBrand::FORGE);
        assert!(!b.contains("\nBcc:") && !b.contains("https://evil"), "{b}");
        assert_eq!(mail_plain(&"y".repeat(500)).chars().count(), 200);
    }

    #[test]
    fn the_body_carries_the_facts_and_the_console_link() {
        let b = body(&payload(DeliveryEvent::Fired), &UtcTime, &MailBrand::FORGE);

        for want in [
            "An alarm is firing.",
            "Alarm:    Node offline",
            "Severity: critical",
            "Resource: server lab-b",
            "Observed: node.agent.status = offline",
            "Fired at: 2025-11-16 09:30:00 UTC",
            "Open the alarm: https://forge.example.com/alerts?alarm=a",
        ] {
            assert!(b.contains(want), "{want} in {b}");
        }

        let mut r = payload(DeliveryEvent::Reminder);
        r.links = None;
        let b = body(&r, &UtcTime, &MailBrand::FORGE);
        assert!(b.contains("Nobody has acknowledged") && !b.contains("Open the alarm"), "{b}");
    }
}
