use forge_core::alerts::Severity;
use forge_core::mail::{DirectMail, MailAction};
use forge_core::mail_brand::MailLogo;
use forge_core::notifications::DeliveryEvent;
use forge_core::{SilenceId, Timestamp};
use serde_json::json;

use super::super::tests::{FIRED, MIN, WHY, background, node, payload, state, test_payload};
use super::super::{Background, Why, write};
use super::*;
use crate::notify::background::{Episode, Limit, RuleFacts, Sent, ServiceFacts, SilenceFacts};
use crate::notify::payload::{AfterSilence, Links, Payload};

fn stopped(event: DeliveryEvent) -> Payload {
    payload(event, "app.instance.state", state("exited"))
}

fn page_of(p: &Payload, bg: &Background) -> String {
    write(p, bg, None, WHY).html
}

#[test]
fn the_colour_follows_the_event_and_the_severity() {
    let bg = background();

    for (severity, tone, pill) in [
        (Severity::Critical, Tone::Red, "Critical"),
        (Severity::Major, Tone::Orange, "Major"),
        (Severity::Warning, Tone::Amber, "Warning"),
        (Severity::Info, Tone::Blue, "Info"),
    ] {
        let mut p = stopped(DeliveryEvent::Fired);
        p.alarm.as_mut().unwrap().severity = severity;
        let h = page_of(&p, &bg);
        assert!(h.contains(&format!("linear-gradient(135deg,{}", shades(tone).main)), "{severity:?}");
        assert!(h.contains(&format!(">{pill}</span>")), "{severity:?}");
    }

    for (p, tone, pill) in [
        (stopped(DeliveryEvent::Reminder), Tone::Red, "Still open"),
        (stopped(DeliveryEvent::Resolved), Tone::Green, "Solved"),
        (stopped(DeliveryEvent::Ended), Tone::Grey, "Not watched"),
        (test_payload(), Tone::Violet, "Test"),
    ] {
        let h = page_of(&p, &bg);
        assert!(h.contains(&format!("linear-gradient(135deg,{}", shades(tone).main)), "{pill}");
        assert!(h.contains(&format!(">{pill}</span>")), "{pill}");
    }
}

/// White text on each colour is readable: at least 4.5:1.
#[test]
fn white_text_is_readable_on_every_colour() {
    let part = |hex: &str, at: usize| {
        let c = f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap()) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };

    for t in [Tone::Red, Tone::Orange, Tone::Amber, Tone::Blue, Tone::Green, Tone::Grey, Tone::Violet] {
        let hex = shades(t).main;
        let light = 0.2126 * part(hex, 1) + 0.7152 * part(hex, 3) + 0.0722 * part(hex, 5);
        assert!(1.05 / (light + 0.05) >= 4.5, "{t:?}: {:.2}", 1.05 / (light + 0.05));
    }
}

#[test]
fn every_picture_travels_with_the_mail() {
    for p in [stopped(DeliveryEvent::Fired), stopped(DeliveryEvent::Reminder), test_payload()] {
        let m = write(&p, &background(), None, WHY);
        let shown = m.html.matches("<img src=\"").count();
        let inside = m.html.matches("<img src=\"cid:").count();
        assert_eq!(shown, inside, "nothing is loaded from elsewhere");
        assert!(m.html.contains(&format!("src=\"cid:{MARK_CID}\"")));
        assert!(m.icons.iter().all(|i| i.png().starts_with(b"\x89PNG")));

        // Every icon the page names is one of those attached.
        let named: std::collections::HashSet<&str> =
            m.html.split("cid:icon-").skip(1).filter_map(|x| x.split('"').next()).collect();
        assert_eq!(named.len(), m.icons.len());
        assert!(!m.html.contains("<script"));
    }
}

#[test]
fn links_appear_only_with_a_public_url() {
    let mut p = stopped(DeliveryEvent::Fired);
    let h = page_of(&p, &background());

    for want in [
        "href=\"https://forge.example.com/alerts?alarm=a-1\"",
        "href=\"https://forge.example.com/alerts?alarm=a-1&amp;do=take\"",
        "href=\"https://forge.example.com/alerts?alarm=a-1&amp;do=silence\"",
        "href=\"https://forge.example.com/alerts?tab=rules\"",
        "href=\"https://forge.example.com/alerts?tab=policies\"",
    ] {
        assert!(h.contains(want), "{want} in {h}");
    }

    // No public URL, or one that is not absolute.
    for links in [None, Some(Links { alarm: "/alerts?alarm=a-1".into() })] {
        p.links = links;
        assert!(!page_of(&p, &background()).contains("href="));
    }
}

/// D-305: the administrator's name and logo replace Forge's everywhere.
#[test]
fn an_own_brand_replaces_forges_name_and_mark() {
    let own = MailBrand { name: "Acme <Cloud>".into(), mark: MailMark::None };
    let why = Why { brand: &own, ..WHY };

    let lost = payload(DeliveryEvent::Fired, "app.deploy.status", state("stranded"));

    for p in [stopped(DeliveryEvent::Fired), stopped(DeliveryEvent::Ended), lost, test_payload()] {
        let m = write(&p, &background(), None, why);
        assert!(!m.html.contains("Forge") && !m.html.contains(MARK_CID), "{}", m.html);
        assert!(!m.body.contains("Forge") && !m.subject.contains("Forge"), "{}", m.body);
        assert!(m.html.contains("Acme &lt;Cloud&gt;") && !m.html.contains("<Cloud>"), "{}", m.html);
    }

    let logo = MailBrand { mark: MailMark::Own(MailLogo { mime: "image/png", bytes: vec![1] }), ..own.clone() };
    let h = write(&stopped(DeliveryEvent::Fired), &background(), None, Why { brand: &logo, ..WHY }).html;
    assert_eq!(h.matches(MARK_CID).count(), 1);
}

#[test]
fn a_letter_shows_its_link_as_a_button_and_escapes_the_rest() {
    let url = "https://forge.example.com/reset-password#token=abc&x";
    let mut mail = DirectMail {
        to: "ada@example.com".into(),
        subject: "Reset your password".into(),
        body: format!("Hello <b>ada</b>.\nSecond line.\n\n{url}\n\nBye.\n"),
        action: Some(MailAction { label: "Choose a new password", url: url.into() }),
    };
    let h = letter(&mail, &MailBrand::FORGE);
    assert!(h.contains(">Choose a new password</a>"), "{h}");
    assert_eq!(h.matches("href=\"https://forge.example.com/reset-password#token=abc&amp;x\"").count(), 2, "{h}");
    assert!(h.contains("Hello &lt;b&gt;ada&lt;/b&gt;.<br>Second line."), "{h}");
    assert!(Icon::used_in(&h).is_empty(), "a letter is sent without icons");

    // Only the link the sender named becomes one.
    mail.action = None;
    assert!(!letter(&mail, &MailBrand::FORGE).contains("href="));
}

/// The mails as the guide shows them.
fn examples() -> Vec<(&'static str, Payload, Background)> {
    let mut bg = background();
    bg.episodes = vec![Episode { from: Timestamp(FIRED - 13 * 60 * MIN), to: Some(Timestamp(FIRED - 770 * MIN)) }];

    let mut lost = bg.clone();
    lost.node = Some(node("lab-b"));
    lost.episodes = Vec::new();
    lost.service = Some(ServiceFacts {
        place: Some("shop / production".into()),
        kept_by_data: true,
        neighbours: vec!["shop-cache".into(), "shop-files".into()],
        ..ServiceFacts::default()
    });
    let mut stranded = payload(DeliveryEvent::Fired, "app.deploy.status", state("stranded"));
    let mut back = payload(DeliveryEvent::Resolved, "app.deploy.status", state("stranded"));

    for p in [&mut stranded, &mut back] {
        p.resource.as_mut().unwrap().name = Some("shop-db".into());
    }

    let mut reminded = bg.clone();
    reminded.now = Some(Timestamp(FIRED + 60 * MIN));
    reminded.next_reminder = Some(Timestamp(FIRED + 90 * MIN));
    reminded.sent =
        vec![Sent { at: Timestamp(FIRED), reminder: false }, Sent { at: Timestamp(FIRED + 30 * MIN), reminder: true }];

    let mut disk = payload(DeliveryEvent::Fired, "node.disk.used_percent", json!({"type": "num", "value": 91.4}));
    disk.alarm.as_mut().unwrap().severity = Severity::Warning;
    disk.alarm.as_mut().unwrap().title = "Disk almost full".into();
    let mut full = bg.clone();
    full.rule = Some(RuleFacts { created_at: Timestamp(0), limit: Some(Limit { value: 85.0, above: true }) });
    full.disk = Some((18 << 30, 200 << 30));

    let mut silenced = stopped(DeliveryEvent::Fired);
    silenced.after_silence = Some(AfterSilence { silence_id: SilenceId::new() });
    let mut quiet = bg.clone();
    quiet.silence = Some(SilenceFacts {
        from: Timestamp(FIRED - 20 * MIN),
        to: Timestamp(FIRED + 4 * MIN),
        reason: "Maintenance lab-a".into(),
    });

    let offline = payload(DeliveryEvent::Fired, "node.agent.status", state("offline"));

    vec![
        ("stopped", stopped(DeliveryEvent::Fired), bg.clone()),
        ("lost", stranded, lost.clone()),
        ("node", offline, bg.clone()),
        ("reminder", stopped(DeliveryEvent::Reminder), reminded),
        ("resolved", back, lost),
        ("ended", stopped(DeliveryEvent::Ended), bg),
        ("disk", disk, full),
        ("silence", silenced, quiet),
        ("test", test_payload(), Background::default()),
    ]
}

/// Writes the examples to `target/email-preview/` for a look in a browser:
/// `cargo test -p forge-alerts email_preview -- --ignored`.
#[test]
#[ignore = "writes preview files; run on demand"]
fn email_preview() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = root.join("../../../target/email-preview");
    let assets = root.join("assets/email").canonicalize().unwrap();
    std::fs::create_dir_all(&dir).unwrap();

    // A browser cannot resolve `cid:`; point it at the committed files.
    let local = |h: String| {
        h.replace(&format!("cid:{MARK_CID}"), &format!("file://{}/forge-mark-128.png", assets.display()))
            .replace("cid:icon-", &format!("file://{}/icons/", assets.display()))
            .replace("@orbyn-forge\"", ".png\"")
    };

    for (name, p, bg) in examples() {
        let m = write(&p, &bg, None, WHY);
        std::fs::write(dir.join(format!("{name}.html")), local(m.html)).unwrap();
        std::fs::write(dir.join(format!("{name}.txt")), format!("{}\n\n{}", m.subject, m.body)).unwrap();
    }

    let mail = DirectMail {
        to: "ann@example.com".into(),
        subject: "Reset your password".into(),
        body: "Hello ann.\n\nhttps://forge.example.com/reset-password#token=x\n\nThe link works for 30 minutes.".into(),
        action: Some(MailAction {
            label: "Choose a new password",
            url: "https://forge.example.com/reset-password#token=x".into(),
        }),
    };
    std::fs::write(dir.join("letter.html"), local(letter(&mail, &MailBrand::FORGE))).unwrap();
}
