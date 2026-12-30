//! Alarms about packages and certificates, and the words for a subject this
//! version does not know.

use forge_core::ingress::parse_site_certificate_id;

use super::{Case, Plot, todo};
use crate::catalog::{PACKAGE_STATE, PACKAGE_STATUS, PACKAGE_UPDATE, TLS_CERT_EXPIRES, TLS_CERT_STATE};
use crate::notify::email::icons::Icon;
use crate::notify::email::words::{Text, name, number};

pub(super) fn plot(c: &Case<'_>) -> Option<Plot> {
    match c.subject() {
        PACKAGE_STATE => package_state(c),
        PACKAGE_STATUS if c.word() == Some("failed") => Some(package_failed(c)),
        PACKAGE_UPDATE => package_update(c),
        TLS_CERT_EXPIRES => certificate(c),
        TLS_CERT_STATE => certificate_problem(c),
        _ => None,
    }
}

/// `expires in 5 days` and what a timeline adds to it, from the days left.
pub(super) fn expiry(days: f64) -> (String, &'static str) {
    match days {
        d if d < 0.0 => ("has expired".to_owned(), ", and it has expired"),
        d if d < 1.0 => ("expires today".to_owned(), ""),
        d if d < 2.0 => ("expires tomorrow".to_owned(), ""),
        d => (format!("expires in {} days", number(d.floor(), None)), ""),
    }
}

/// A package without a name (it was removed since) is `A package`.
fn package(c: &Case<'_>) -> String {
    let known = c.p.resource.as_ref().and_then(|r| r.name.as_deref());

    known.map_or_else(|| "A package".to_owned(), name)
}

fn package_state(c: &Case<'_>) -> Option<Plot> {
    let who = package(c);
    let on = c.on_node();

    let gone = match c.word()? {
        "stopped" => false,
        "not-installed" => true,
        _ => return None,
    };

    Some(Plot {
        icon: Some(if gone { Icon::PackageWhite } else { Icon::PowerOffWhite }),
        fired: if gone { format!("{who} is no longer installed{on}") } else { format!("{who} has stopped{on}") },
        still: if gone { format!("{who} is still not installed") } else { format!("{who} is still stopped") },
        lasting: if gone { format!("{who} has been missing") } else { format!("{who} has been stopped") },
        normal: format!("{who} runs again"),
        back: format!("{who} is back"),
        watched: who.clone(),
        happened: Text::default()
            .bold(if gone { format!("{who} was removed") } else { format!("{who} stopped") })
            .plain(on),
        meaning: "Services that use it can\u{2019}t work without it.".into(),
        todo: if gone {
            vec![todo("Was it removed on purpose?", "If not, install it again from the node page.")]
        } else {
            vec![
                todo(
                    "Start it again",
                    Text::from("On the node page, press ").bold("Start").plain(" next to the package."),
                ),
                todo("Does it stop again?", "Its log on the node usually says why. A full disk is a common cause."),
            ]
        },
        on_off: true,
        label: "state",
        ..Plot::default()
    })
}

fn package_failed(c: &Case<'_>) -> Plot {
    let who = package(c);
    let on = c.on_node();

    Plot {
        icon: Some(Icon::PackageWhite),
        fired: format!("The last change to {who} failed{on}"),
        still: format!("{who} still has a failed change"),
        lasting: format!("{who} has had a failed change"),
        normal: format!("{who} is fine again"),
        back: format!("{who} is fine again"),
        watched: who.clone(),
        happened: Text::default().bold(format!("The change to {who} failed")).plain(on),
        meaning: "Installing, updating or removing it did not finish.".into(),
        todo: vec![
            todo("Read why it failed", Text::from("The last lines are under ").bold("Jobs").plain(".")),
            todo("Try it again", "Often another program was using the package system at that moment."),
        ],
        label: "status",
        ..Plot::default()
    }
}

fn package_update(c: &Case<'_>) -> Option<Plot> {
    let who = package(c);
    let on = c.on_node();

    let meaning = match c.word()? {
        "revision" => "The same version was packaged again. That is often a security fix.".to_owned(),
        size @ ("patch" | "minor" | "major") => {
            format!(
                "It is a {size} update{}.",
                if size == "major" { ", so read what changes before you install it" } else { "" }
            )
        }
        _ => return None,
    };

    Some(Plot {
        icon: Some(Icon::PackageWhite),
        fired: format!("There is an update for {who}{on}"),
        still: format!("{who} still waits for its update"),
        lasting: format!("{who} has waited for an update"),
        normal: format!("{who} is up to date"),
        back: format!("{who} is up to date"),
        watched: format!("updates of {who}"),
        happened: Text::from("An update for ").bold(who.clone()).plain(" came out"),
        meaning: meaning.into(),
        todo: vec![todo(
            "Install it when it suits you",
            Text::from("In the console, under ").bold("Updates").plain(". You can also skip it there."),
        )],
        label: "update",
        ..Plot::default()
    })
}

/// What the mail calls the certificate.
fn certificate_name(c: &Case<'_>) -> String {
    let named = c.p.resource.as_ref().and_then(|r| r.name.as_deref());

    named.map_or_else(|| "A certificate".to_owned(), |n| format!("The certificate \u{201c}{}\u{201d}", name(n)))
}

/// Whether it comes from Let's Encrypt, which Forge renews.
fn renews_itself(c: &Case<'_>) -> bool {
    c.p.resource.as_ref().is_some_and(|r| parse_site_certificate_id(&r.id).is_some())
}

/// The steps for a certificate Let's Encrypt refused.
fn ask_again() -> Vec<super::Todo> {
    vec![
        todo(
            "Read what Let\u{2019}s Encrypt said",
            Text::from("In the console, under ")
                .bold("Ingress")
                .plain(", then ")
                .bold("Certificates")
                .plain(": the reason names the domain."),
        ),
        todo("Does the domain point at this node?", "Let\u{2019}s Encrypt has to reach it on port 80."),
        todo("Try it again", Text::from("Press ").bold("Renew now").plain(" next to the certificate.")),
    ]
}

fn certificate_problem(c: &Case<'_>) -> Option<Plot> {
    let what = certificate_name(c);

    let (fired, lasting, meaning) = match c.word()? {
        "renewal-failed" => (
            "was not renewed",
            "has not been renewed",
            "It still works. Once it expires, browsers warn visitors of the site.",
        ),
        "incomplete" => (
            "does not cover every domain",
            "has not covered every domain",
            "The domains it covers work. Browsers warn visitors of the others.",
        ),
        "expired" => {
            ("has expired", "has been expired", "Browsers warn visitors of the sites that use it, or block them.")
        }
        _ => return None,
    };

    Some(Plot {
        icon: Some(Icon::FileBadgeWhite),
        fired: format!("{what} {fired}"),
        still: format!("{what} still {fired}"),
        lasting: format!("{what} {lasting}"),
        normal: format!("{what} is in order again"),
        back: format!("{what} is in order again"),
        watched: what.clone(),
        happened: Text::default().bold(format!("{what} {fired}")),
        meaning: meaning.into(),
        todo: if renews_itself(c) { ask_again() } else { upload() },
        label: "state",
        ..Plot::default()
    })
}

/// The steps for a certificate somebody has to bring.
fn upload() -> Vec<super::Todo> {
    vec![
        todo("Get a new certificate", "From the place that issued this one."),
        todo(
            "Upload it",
            Text::from("In the console, under ").bold("Ingress").plain(", then ").bold("Certificates").plain("."),
        ),
    ]
}

fn certificate(c: &Case<'_>) -> Option<Plot> {
    let days = c.number()?;
    let (will, has) = expiry(days);
    let what = certificate_name(c);
    let itself = renews_itself(c);

    Some(Plot {
        icon: Some(Icon::FileBadgeWhite),
        fired: format!("{what} {will}"),
        still: format!("{what} {will}"),
        lasting: format!("{what} has needed attention"),
        normal: format!("{what} is valid again"),
        back: format!("{what} is valid again"),
        watched: what.clone(),
        happened: Text::default().bold(format!("{what} was not renewed in time{has}")),
        meaning: if days < 0.0 {
            "Browsers warn visitors of the sites that use it, or block them.".into()
        } else if itself {
            "After that, browsers warn visitors of the site. Forge renews this certificate by itself, and that has not worked so far."
                .into()
        } else {
            "After that, browsers warn visitors of the sites that use it. A certificate that was uploaded is not renewed by itself."
                .into()
        },
        todo: if itself { ask_again() } else { upload() },
        label: "days left",
        ..Plot::default()
    })
}

/// The words for any other rule: its name, and the value.
pub(super) fn any(c: &Case<'_>) -> Plot {
    let title = name(&c.alarm.title);
    let kind = c.p.resource.as_ref().map_or("", |r| r.kind.as_str());
    let named = c.p.resource.as_ref().and_then(|r| r.name.as_deref());

    // An id says nothing to a reader; the alarm page has it.
    let who = named.map_or_else(|| format!("a {}", if kind.is_empty() { "resource" } else { kind }), name);
    let on = if c.is_node() { String::new() } else { c.on_node() };
    let shown = c.word().map(name).or_else(|| c.number().map(|v| number(v, None)));

    let meaning = match shown {
        Some(v) => Text::from("The alert rule looks at ")
            .code(name(c.subject()))
            .plain(", and that is now ")
            .bold(v)
            .plain("."),
        None => Text::from("The condition of this alert rule is met."),
    };

    Plot {
        icon: Some(Icon::BellRingWhite),
        fired: format!("{title}: {who}{on}"),
        headline: Some(title.clone()),
        still: format!("{title}: still open"),
        lasting: format!("{title}: {who} has been affected"),
        normal: format!("{who} is back to normal"),
        back: format!("{who} is back to normal"),
        watched: who.clone(),
        happened: Text::default().bold(title).plain(format!(" on {who}")),
        sub: Some(format!("{who}{on}")),
        meaning,
        todo: vec![
            todo("Open the alarm", "It shows the rule and the value."),
            todo(format!("Check {who}"), "Did something change around that time?"),
        ],
        label: "value",
        ..Plot::default()
    }
}
