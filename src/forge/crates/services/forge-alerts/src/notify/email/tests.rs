use forge_core::alerts::{AlarmState, Severity};
use forge_core::mail_brand::MailBrand;
use forge_core::shown_time::UtcTime;
use forge_core::{AlarmId, AlertRuleId, DeliveryId, SilenceId, Timestamp, WorkspaceId};
use serde_json::{Value, json};

use super::super::background::{Episode, Limit, NodeFacts, RuleFacts, Sent, ServiceCopy, ServiceFacts, SilenceFacts};
use super::super::payload::{AfterSilence, AlarmView, EventView, Links, ObservationView, ResourceView, RuleView};
use super::*;
use crate::end_reason;

pub(super) const FIRED: i64 = 1_763_285_400_000;
pub(super) const MIN: i64 = 60_000;
pub(super) const WHY: Why<'static> =
    Why { policy: "On-call", channel: "Ops mail", times: &UtcTime, brand: &MailBrand::FORGE };

pub(super) fn state(s: &str) -> Value {
    json!({"type": "state", "value": s})
}

fn num(n: f64) -> Value {
    json!({"type": "num", "value": n})
}

/// An alarm on the service `shop-web` (`app.*`, `health.*`) or the node
/// `lab-a`, written 4 minutes after it fired.
pub(super) fn payload(event: DeliveryEvent, subject: &str, value: Value) -> Payload {
    let service = subject.starts_with("app.") || subject.starts_with("health.");

    Payload {
        schema_version: 1,
        delivery_id: DeliveryId::new(),
        workspace_id: WorkspaceId::new(),
        event: EventView {
            kind: event,
            is_resolved: event == DeliveryEvent::Resolved,
            occurrence: i64::from(event == DeliveryEvent::Reminder),
            at: Timestamp(FIRED + 4 * MIN),
        },
        alarm: Some(AlarmView {
            id: AlarmId::new(),
            title: "My rule".into(),
            severity: Severity::Critical,
            state: match event {
                DeliveryEvent::Resolved => AlarmState::Resolved,
                DeliveryEvent::Ended => AlarmState::Ended,
                _ => AlarmState::Firing,
            },
            fired_at: Timestamp(FIRED),
            resolved_at: matches!(event, DeliveryEvent::Resolved | DeliveryEvent::Ended)
                .then_some(Timestamp(FIRED + 2 * MIN)),
            end_reason: (event == DeliveryEvent::Ended).then(|| end_reason::RULE_DISABLED.into()),
            acknowledged: false,
            acknowledged_at: None,
        }),
        rule: Some(RuleView { id: AlertRuleId::new(), revision: 3 }),
        resource: Some(ResourceView {
            kind: if service { "service" } else { "server" }.into(),
            id: "r-1".into(),
            name: Some(if service { "shop-web" } else { "lab-a" }.into()),
            server_id: None,
        }),
        observation: Some(ObservationView { subject: subject.into(), value }),
        links: Some(Links { alarm: "https://forge.example.com/alerts?alarm=a-1".into() }),
        message: None,
        after_silence: None,
    }
}

pub(super) fn test_payload() -> Payload {
    Payload {
        alarm: None,
        rule: None,
        resource: None,
        observation: None,
        links: None,
        message: Some("Test notification from Orbyn Forge. No alarm fired.".into()),
        ..payload(DeliveryEvent::Test, "node.agent.status", state("offline"))
    }
}

pub(super) fn node(name: &str) -> NodeFacts {
    NodeFacts {
        name: name.into(),
        cluster: Some("lab".into()),
        last_seen: Some(Timestamp(FIRED - MIN)),
        services: Some(6),
    }
}

/// `shop-web` with a stopped copy on `lab-a` and one that runs on `lab-b`.
pub(super) fn background() -> Background {
    let copy = |node: &str, here, up| ServiceCopy { node: node.into(), here, up: Some(up) };

    Background {
        rule: Some(RuleFacts { created_at: Timestamp(0), limit: None }),
        node: Some(node("lab-a")),
        service: Some(ServiceFacts {
            place: Some("shop / production".into()),
            copies: vec![copy("lab-a", true, false), copy("lab-b", false, true)],
            stopped_on_purpose: Some(false),
            ..ServiceFacts::default()
        }),
        ..Background::default()
    }
}

fn written(p: &Payload, bg: &Background) -> Written {
    write(p, bg, None, WHY)
}

fn stopped(event: DeliveryEvent) -> Payload {
    payload(event, "app.instance.state", state("exited"))
}

#[test]
fn subjects_say_what_happened_where() {
    let bg = background();
    let subject = |event| written(&stopped(event), &bg).subject;
    assert_eq!(subject(DeliveryEvent::Fired), "[FIRING] shop-web has stopped on lab-a");
    assert_eq!(subject(DeliveryEvent::Reminder), "[REMINDER] shop-web has been stopped for 4 minutes");
    assert_eq!(subject(DeliveryEvent::Resolved), "[RESOLVED] shop-web is back after 2 minutes");
    assert_eq!(subject(DeliveryEvent::Ended), "[ENDED] Forge no longer watches shop-web (the problem may remain)");
    assert_eq!(written(&test_payload(), &Background::default()).subject, "[TEST] Test mail from Orbyn Forge");

    let mut p = stopped(DeliveryEvent::Fired);
    p.after_silence = Some(AfterSilence { silence_id: SilenceId::new() });
    assert_eq!(
        write(&p, &bg, Some(" [prod] "), WHY).subject,
        "[prod] [FIRING] shop-web has stopped on lab-a (after silence)"
    );
}

/// Every subject a rule can have gets its own words; an unknown one or an
/// unusual value gets the rule's name and the value.
#[test]
fn each_kind_of_alarm_has_its_own_words() {
    let bg = background();

    for (subject, value, want) in [
        ("node.agent.status", state("offline"), "Forge lost contact with lab-a"),
        ("node.agent.status", state("pending"), "lab-a has not connected yet"),
        ("node.cpu.percent", num(97.2), "The CPU of lab-a is 97% busy"),
        ("node.mem.used_percent", num(91.0), "The memory of lab-a is 91% full"),
        ("node.swap.used_percent", num(60.0), "The swap space of lab-a is 60% full"),
        ("node.disk.used_percent", num(91.4), "The disk of lab-a is 91% full"),
        ("node.disk.max_used_percent", num(99.8), "The disk of lab-a is 100% full"),
        ("node.load.per_cpu", num(2.5), "lab-a has more work than it can handle"),
        ("node.cert.expires_in_days", num(5.0), "The agent certificate of lab-a expires in 5 days"),
        ("app.instance.state", state("failed"), "shop-web has stopped on lab-a"),
        ("app.deploy.status", state("stranded"), "Forge lost contact with shop-web (lab-a does not answer)"),
        ("app.deploy.status", state("failed"), "The last deployment of shop-web failed on lab-a"),
        ("app.deploy.status", state("drifted"), "shop-web runs another version than the one deployed on lab-a"),
        ("app.tag_watch.failures", num(3.0), "Forge can\u{2019}t look for new images of shop-web"),
        ("health.readiness.web", state("failing"), "shop-web does not pass its health check on lab-a"),
        ("health.startup.web", state("exhausted"), "shop-web did not start properly on lab-a"),
        ("tls.cert.expires_in_days", num(-1.0), "The certificate \u{201c}lab-a\u{201d} has expired"),
        ("tls.cert.state", state("incomplete"), "The certificate \u{201c}lab-a\u{201d} does not cover every domain"),
        ("tls.cert.state", state("renewal-failed"), "The certificate \u{201c}lab-a\u{201d} was not renewed"),
        ("package.state", state("stopped"), "lab-a has stopped on lab-a"),
        ("package.update", state("minor"), "There is an update for lab-a on lab-a"),
        ("terminal.open", state("ann (root) on lab-a"), "Somebody opened a terminal on lab-a"),
        ("terminal.request", state("ann"), "Somebody waits for your approval on lab-a"),
        ("node.new.thing", num(9.0), "My rule: lab-a"),
        ("app.instance.state", state("running"), "My rule: shop-web on lab-a"),
    ] {
        let mail = written(&payload(DeliveryEvent::Fired, subject, value), &bg);
        assert_eq!(mail.subject, format!("[FIRING] {want}"), "{subject}");
        assert!(mail.body.contains("What to do now:"), "{subject}: {}", mail.body);
    }

    // What no version knows yet still shows its value.
    let mail = written(&payload(DeliveryEvent::Fired, "node.new.thing", num(9.0)), &bg);
    assert!(mail.body.contains("looks at node.new.thing, and that is now 9."), "{}", mail.body);
}

#[test]
fn every_known_subject_has_words_of_its_own() {
    for s in crate::catalog::subjects() {
        let subject = s.subject.replace("{check}", "web");
        let mut bg = background();
        bg.rule = Some(RuleFacts { created_at: Timestamp(0), limit: Some(Limit { value: 600.0, above: false }) });

        let values = if s.states.is_empty() {
            vec![num(5.0), state("ann on lab-a")]
        } else {
            s.states.iter().map(|x| state(x)).collect()
        };

        let own = values
            .into_iter()
            .any(|v| !written(&payload(DeliveryEvent::Fired, &subject, v), &bg).subject.contains("My rule"));
        assert!(own, "{subject} only has the general words");
    }
}

#[test]
fn a_mail_without_background_leaves_the_facts_out() {
    let none = Background::default();
    let mail = written(&stopped(DeliveryEvent::Fired), &none);
    assert_eq!(mail.subject, "[FIRING] shop-web has stopped");
    assert!(!mail.body.contains("copies") && !mail.body.contains("Belongs to"), "{}", mail.body);

    let lost = written(&payload(DeliveryEvent::Fired, "app.deploy.status", state("stranded")), &none);
    assert_eq!(lost.subject, "[FIRING] Forge lost contact with shop-web (its node does not answer)");

    // A resource without a name is not shown by its id, except in the subject's place of a name.
    for event in [DeliveryEvent::Reminder, DeliveryEvent::Resolved, DeliveryEvent::Ended] {
        assert!(!written(&stopped(event), &none).body.is_empty(), "{event:?}");
    }
}

#[test]
fn the_text_part_says_what_the_designed_part_says() {
    let body = written(&stopped(DeliveryEvent::Fired), &background()).body;

    for want in [
        "shop-web has stopped on lab-a\nSince 09:30 \u{b7} 4 minutes\n",
        "nobody stopped it through Forge. One copy still works",
        "Its 2 copies:\n  lab-a: stopped\n  lab-b: runs\n",
        "The last 24 hours:\n  this problem was there in 1 hour\n",
        "Belongs to: shop / production",
        "What to do now:\n  1. Read the last log lines: ",
        "Open the alarm: https://forge.example.com/alerts?alarm=a-1\n",
        "I'm on it: https://forge.example.com/alerts?alarm=a-1&do=take\n",
        "Severity: critical\nState: exited\nBegan: 2025-11-16 09:30:00 UTC\n",
        "through the policy \u{201c}On-call\u{201d} and the channel \u{201c}Ops mail\u{201d}",
    ] {
        assert!(body.contains(want), "{want:?} in {body}");
    }
}

#[test]
fn a_lost_node_says_why_nothing_was_moved() {
    let p = payload(DeliveryEvent::Fired, "app.deploy.status", state("stranded"));
    let mut bg = background();
    let service = bg.service.as_mut().unwrap();
    service.neighbours = ["one", "two", "three", "four"].map(String::from).to_vec();
    let body = written(&p, &bg).body;
    assert!(body.contains("The service itself may be fine."), "{body}");
    assert!(body.contains("Also on this node: 4 services (one, two, three, and 1 more)"), "{body}");
    assert!(body.contains("Last contact: 16 Nov, 09:29 (5 minutes ago)"), "{body}");
    assert!(!body.contains("moved"), "said only when its data keeps it there: {body}");

    bg.service.as_mut().unwrap().kept_by_data = true;
    let body = written(&p, &bg).body;
    assert!(body.contains("Nothing was moved") && body.contains("Data: stays on lab-a (not moved)"), "{body}");
}

#[test]
fn a_meter_shows_the_limit_and_the_room_left() {
    let p = payload(DeliveryEvent::Fired, "node.disk.used_percent", num(91.4));
    let mut bg = background();
    bg.rule = Some(RuleFacts { created_at: Timestamp(0), limit: Some(Limit { value: 85.0, above: true }) });
    bg.disk = Some((18 << 30, 200 << 30));
    let body = written(&p, &bg).body;
    assert!(
        body.starts_with("The disk of lab-a is almost full\n91% in use \u{b7} above 85% \u{b7} since 09:30"),
        "{body}"
    );
    assert!(body.contains("91% full (18 GB of 200 GB free), the rule warns from 85%"), "{body}");

    // A rule for too little never says the disk is almost full.
    let low = payload(DeliveryEvent::Fired, "node.cpu.percent", num(2.0));
    bg.rule = Some(RuleFacts { created_at: Timestamp(0), limit: Some(Limit { value: 5.0, above: false }) });
    let body = written(&low, &bg).body;
    assert!(body.starts_with("The CPU of lab-a is 2% busy\n2% in use \u{b7} below 5%"), "{body}");
}

#[test]
fn a_reminder_counts_the_mails_before_it() {
    let mut p = stopped(DeliveryEvent::Reminder);
    let mut bg = background();
    bg.now = Some(Timestamp(FIRED + 60 * MIN));
    bg.next_reminder = Some(Timestamp(FIRED + 90 * MIN));
    bg.sent =
        vec![Sent { at: Timestamp(FIRED), reminder: false }, Sent { at: Timestamp(FIRED + 30 * MIN), reminder: true }];
    let mail = written(&p, &bg);
    assert_eq!(mail.subject, "[REMINDER] shop-web has been stopped for 1 hour");
    assert!(mail.body.contains("This is the second reminder. The next one comes at 11:00."), "{}", mail.body);
    assert!(mail.body.contains("Nobody is working on this yet."), "{}", mail.body);
    assert!(mail.body.contains("  10:00  First reminder\n  10:30  Second reminder (this mail)\n"), "{}", mail.body);

    p.alarm.as_mut().unwrap().acknowledged = true;
    let body = written(&p, &bg).body;
    assert!(!body.contains("Nobody is working") && !body.contains("do=take"), "{body}");
}

#[test]
fn a_solved_or_ended_alarm_says_what_is_left_to_do() {
    let mut bg = background();
    bg.episodes =
        vec![Episode { from: Timestamp(FIRED - 3 * 1440 * MIN), to: Some(Timestamp(FIRED - 2 * 1440 * MIN)) }];
    let body = written(&stopped(DeliveryEvent::Resolved), &bg).body;
    assert!(body.contains("You don\u{2019}t need to do anything."), "{body}");
    assert!(body.contains("In the last 7 days: 2nd time (before: 13 Nov, 09:30)"), "{body}");
    assert!(!body.contains("What to do now") && !body.contains("do=silence"), "{body}");
    assert!(body.contains("See what happened: https://forge.example.com/alerts?alarm=a-1\n"), "{body}");

    let mut p = stopped(DeliveryEvent::Ended);

    for (reason, want) in [
        (end_reason::RULE_DISABLED, "somebody turned off the alert rule"),
        (end_reason::RULE_DELETED, "somebody deleted the alert rule"),
        (end_reason::RULE_CHANGED, "Wait for the changed rule"),
        ("the node left", "No longer watched: the node left"),
    ] {
        p.alarm.as_mut().unwrap().end_reason = Some(reason.into());
        let body = written(&p, &bg).body;
        assert!(body.contains(want) && body.contains("No sign that it was solved"), "{want} in {body}");
    }

    p.alarm.as_mut().unwrap().end_reason = Some(end_reason::RESOURCE_DELETED.into());
    let mail = written(&p, &bg);
    assert_eq!(mail.subject, "[ENDED] Forge no longer watches shop-web (it was deleted)");
    assert!(!mail.body.contains("What to do now") && !mail.body.contains("No sign"), "{}", mail.body);
}

#[test]
fn a_mail_after_a_silence_shows_when_it_was_silent() {
    let mut p = stopped(DeliveryEvent::Fired);
    p.after_silence = Some(AfterSilence { silence_id: SilenceId::new() });
    let mut bg = background();
    bg.silence = Some(SilenceFacts {
        from: Timestamp(FIRED - 20 * MIN),
        to: Timestamp(FIRED + 4 * MIN),
        reason: "Maintenance".into(),
    });
    let body = written(&p, &bg).body;
    assert!(
        body.contains(
            "  09:10  Silence \u{201c}Maintenance\u{201d} began\n  09:30  shop-web stopped on lab-a\n  09:34  The silence ended"
        ),
        "{body}"
    );
}

/// No value of a rule, a node or a person adds a line, a header, a link or
/// markup, wherever a mail shows it.
#[test]
fn values_cannot_add_lines_links_or_markup() {
    let evil = "x\r\nBcc: victim@example.com\u{202e} https://evil.example <img src=x>\"'";
    let mut bg = background();
    bg.now = Some(Timestamp(FIRED + 4 * MIN));
    bg.disk = Some((1, 2));
    bg.node = Some(NodeFacts { name: evil.into(), cluster: Some(evil.into()), ..node("") });
    bg.silence = Some(SilenceFacts { from: Timestamp(0), to: Timestamp(FIRED), reason: evil.into() });
    bg.service = Some(ServiceFacts {
        place: Some(evil.into()),
        copies: vec![ServiceCopy { node: evil.into(), here: true, up: None }; 3],
        neighbours: vec![evil.into(); 5],
        kept_by_data: true,
        stopped_on_purpose: None,
    });
    let why = Why { policy: evil, channel: evil, ..WHY };

    for event in [DeliveryEvent::Fired, DeliveryEvent::Reminder, DeliveryEvent::Resolved, DeliveryEvent::Ended] {
        for (subject, value) in [
            ("app.instance.state", state("exited")),
            ("app.deploy.status", state("stranded")),
            ("node.disk.used_percent", num(91.0)),
            ("node.agent.status", state("offline")),
            ("terminal.open", state(evil)),
            ("package.state", state("stopped")),
            ("tls.cert.expires_in_days", num(3.0)),
            (evil, state(evil)),
        ] {
            let mut p = payload(event, subject, value);
            p.after_silence = Some(AfterSilence { silence_id: SilenceId::new() });
            let alarm = p.alarm.as_mut().unwrap();
            alarm.title = evil.into();
            alarm.end_reason = Some(evil.into());
            p.resource.as_mut().unwrap().name = Some(evil.into());
            let m = write(&p, &bg, Some(evil), why);

            assert!(!m.subject.contains(['\r', '\n', '\u{202e}']) && !m.subject.contains("https://"), "{}", m.subject);
            assert!(!m.body.contains("\nBcc:") && !m.body.contains("https://evil") && !m.body.contains('\u{202e}'));
            assert!(!m.html.contains("<img src=x") && !m.html.contains("https://evil"), "{}", m.html);
            assert!(!m.html.contains('\u{202e}') && !m.html.contains('\r'), "{subject}");
            assert_eq!(
                m.html.matches("<a href=").count(),
                m.html.matches("<a href=\"https://forge.example.com/alerts?").count()
            );
        }
    }

    assert_eq!(mail_plain(&"y".repeat(500)).chars().count(), 200);
}

/// D-360: a release fails for the service while the one before it serves on.
#[test]
fn a_failed_release_says_whether_the_service_still_runs() {
    let copy = |node: &str, up| ServiceCopy { node: node.into(), here: false, up: Some(up) };
    let mail = |copies: Vec<ServiceCopy>| {
        let service = Some(ServiceFacts { copies, ..ServiceFacts::default() });
        let bg = Background { node: None, service, ..Background::default() };

        written(&payload(DeliveryEvent::Fired, "app.deploy.status", state("failed")), &bg)
    };

    let one = mail(vec![copy("lab-a", true)]);
    assert_eq!(one.subject, "[FIRING] The last deployment of shop-web failed on lab-a");
    assert!(one.body.contains("did not go live as planned. The service itself still runs"), "{}", one.body);

    let some = mail(vec![copy("lab-a", true), copy("lab-b", false)]);
    assert_eq!(some.subject, "[FIRING] The last deployment of shop-web failed");
    assert!(some.body.contains("1 of its 2 copies run"), "{}", some.body);

    let none = mail(vec![copy("lab-a", false), copy("lab-b", false)]);
    assert!(none.body.contains("No copy of the service is known to run"), "{}", none.body);
}
