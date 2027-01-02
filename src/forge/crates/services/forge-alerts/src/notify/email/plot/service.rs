//! Alarms about a service: whether its copies run, its deployments and its
//! health checks.

use super::node::contact;
use super::{Case, Plot, Todo, todo};
use crate::catalog::{APP_DEPLOY_STATUS, SERVICE_INSTANCE_STATE, TAG_WATCH_FAILURES};
use crate::notify::email::icons::Icon;
use crate::notify::email::story::{Fact, Picture, Shape};
use crate::notify::email::words::{Text, count, name, number};

/// Most neighbours named in a mail.
const MAX_NAMES: usize = 3;

pub(super) fn plot(c: &Case<'_>) -> Option<Plot> {
    match c.subject() {
        SERVICE_INSTANCE_STATE => state(c),
        APP_DEPLOY_STATUS => deployment(c),
        TAG_WATCH_FAILURES => tag_watch(c),
        s if s.starts_with("health.") => health(c),
        _ => None,
    }
}

/// `shop / production`, when it is known.
fn place(c: &Case<'_>) -> Vec<Fact> {
    let place = c.service().and_then(|s| s.place.clone());

    place.map(|p| Fact::new(Icon::FolderTreeBlue, "Belongs to", p, "")).into_iter().collect()
}

/// The copies side by side, when there is more than one.
fn copies(c: &Case<'_>) -> Vec<Picture> {
    let Some(s) = c.service().filter(|s| s.copies.len() > 1) else { return Vec::new() };
    let title = format!("Its {} copies", s.copies.len());

    vec![Picture::new(title, "one on each node", Shape::Copies(s.copies.clone()))]
}

/// What the other copies mean for the people who use the service.
fn others(c: &Case<'_>) -> String {
    let Some(s) = c.service() else { return String::new() };
    let others = s.copies.iter().filter(|x| !x.here);
    let (up, all) = (others.clone().filter(|x| x.up == Some(true)).count(), others.count());

    match (up, all) {
        (0, 0) => String::new(),
        (0, _) => " No other copy is known to run, so it may not work at all right now.".to_owned(),
        (1, _) => " One copy still works, so visitors may only notice that it is slower.".to_owned(),
        (n, _) => format!(" {n} copies still work, so visitors may only notice that it is slower."),
    }
}

fn open_logs() -> Todo {
    todo("Read the last log lines", Text::from("They usually say why. Open the service, then ").bold("Logs").plain("."))
}

fn start_again() -> Todo {
    todo("Start it again", Text::from("Press ").bold("Start").plain(" on the service page."))
}

fn state(c: &Case<'_>) -> Option<Plot> {
    let who = c.who();
    let on = c.on_node();

    // `failed` is also a unit that stopped although it should run (D-298).
    if !matches!(c.word()?, "failed" | "exited" | "inactive") {
        return None;
    }

    let on_purpose = c.service().and_then(|s| s.stopped_on_purpose);

    let why = match on_purpose {
        Some(true) => format!("Somebody stopped it through {}.", c.forge),
        Some(false) => format!("The program ended and nobody stopped it through {}.", c.forge),
        None => "The program ended.".to_owned(),
    };

    let mut steps =
        vec![open_logs(), todo("Check what changed", "Did somebody deploy or change something around that time?")];

    if on_purpose == Some(true) {
        steps = vec![todo("Was this planned?", "If so, silence the alarm until it runs again.")];
    }

    steps.push(start_again());

    Some(Plot {
        icon: Some(Icon::PowerOffWhite),
        fired: format!("{who} has stopped{on}"),
        still: format!("{who} is still stopped"),
        lasting: format!("{who} has been stopped"),
        normal: format!("{who} runs again"),
        back: format!("{who} is back"),
        watched: who.clone(),
        happened: Text::default().bold(format!("{who} stopped")).plain(on),
        meaning: format!("{why}{}", others(c)).into(),
        pictures: copies(c),
        facts: place(c),
        todo: steps,
        on_off: true,
        label: "state",
        ..Plot::default()
    })
}

fn deployment(c: &Case<'_>) -> Option<Plot> {
    match c.word()? {
        "stranded" => Some(stranded(c)),
        "failed" => Some(deploy_failed(c)),
        "drifted" => Some(drifted(c)),
        _ => None,
    }
}

fn stranded(c: &Case<'_>) -> Plot {
    let who = c.who();
    let forge = c.forge;
    let node = c.node_name();
    let kept = c.service().is_some_and(|s| s.kept_by_data);
    let mut facts = place(c);
    facts.extend(contact(c));

    let mut meaning = Text::default()
        .bold("The service itself may be fine.")
        .plain(format!(" {forge} can\u{2019}t reach the node it runs on, so it can\u{2019}t tell."));

    if kept {
        meaning = meaning.plain(" Nothing was moved, because the data of this service is on that node.");
    }

    if let Some(s) = c.service().filter(|s| !s.neighbours.is_empty()) {
        let mut names: Vec<String> = s.neighbours.iter().take(MAX_NAMES).map(|n| name(n)).collect();

        if s.neighbours.len() > MAX_NAMES {
            names.push(format!("and {} more", s.neighbours.len() - MAX_NAMES));
        }

        facts.push(Fact::new(
            Icon::LayersBlue,
            "Also on this node",
            count(s.neighbours.len(), "service", "services"),
            names.join(", "),
        ));
    }

    if kept {
        facts.push(Fact::new(Icon::DatabaseBlue, "Data", format!("stays on {node}"), "not moved"));
    }

    let mut pictures = vec![Picture::new(
        format!("What {forge} sees"),
        "",
        Shape::Chain { node: node.clone(), behind: Some(who.clone()) },
    )];
    pictures.extend(copies(c));

    Plot {
        icon: Some(Icon::UnplugWhite),
        fired: format!("{forge} lost contact with {who} ({node} does not answer)"),
        headline: Some(format!("{forge} lost contact with {who}")),
        still: format!("{forge} still has no contact with {who}"),
        lasting: format!("{forge} has had no contact with {who}"),
        normal: format!("{who} is back to normal"),
        back: format!("{who} is back"),
        watched: who.clone(),
        happened: Text::default().bold("Contact lost").plain(format!(" with {node}")),
        sub: Some(if c.node().is_some() {
            format!("Its node {node} does not answer")
        } else {
            "Its node does not answer".to_owned()
        }),
        meaning,
        pictures,
        facts,
        todo: vec![
            todo(format!("Is {node} switched on?"), "Check the machine and its network connection."),
            todo(
                format!("Does the {forge} agent run there?"),
                Text::from("On the node: ").code("systemctl status forge-agent"),
            ),
            todo("Will it stay away?", "Then restore the service on another node."),
        ],
        on_off: true,
        label: "deployment",
    }
}

fn deploy_failed(c: &Case<'_>) -> Plot {
    let who = c.who();
    let on = failed_on(c);

    Plot {
        icon: Some(Icon::RocketWhite),
        fired: format!("The last deployment of {who} failed{on}"),
        headline: Some(format!("The last deployment of {who} failed")),
        still: format!("{who} still has a failed deployment"),
        lasting: format!("{who} has had a failed deployment"),
        normal: format!("{who} is deployed"),
        back: format!("{who} is deployed"),
        watched: format!("deployments of {who}"),
        happened: Text::default().bold(format!("The deployment of {who} failed")).plain(on),
        meaning: after_failure(c).into(),
        pictures: copies(c),
        facts: place(c),
        todo: vec![
            todo("Read why it failed", Text::from("Open the service, then ").bold("Deployments").plain(".")),
            todo("Deploy again, or go back", "The earlier version can be deployed again from the same place."),
        ],
        on_off: true,
        label: "deployment",
        ..Plot::default()
    }
}

/// Where the deployment failed. A release fails for the service, not for a
/// node; with one copy there is only one node it can be.
fn failed_on(c: &Case<'_>) -> String {
    match c.service().map(|s| s.copies.as_slice()) {
        Some([only]) if c.node().is_none() => format!(" on {}", name(&only.node)),
        _ => c.on_node(),
    }
}

/// What a failed deployment means for the people who use the service.
fn after_failure(c: &Case<'_>) -> String {
    if c.node().is_some() {
        return format!("The new version is not running as it should.{}", others(c));
    }

    let copies = c.service().map_or(&[][..], |s| s.copies.as_slice());
    let up = copies.iter().filter(|x| x.up == Some(true)).count();

    let now = match copies.len() {
        0 => return "The new version did not go live as planned.".to_owned(),
        all if up == all => "The service itself still runs, so visitors should not notice anything.".to_owned(),
        _ if up == 0 => "No copy of the service is known to run, so it may not work at all right now.".to_owned(),
        all => format!("{up} of its {all} copies run, so visitors may notice that it is slower."),
    };

    format!("The new version did not go live as planned. {now}")
}

fn drifted(c: &Case<'_>) -> Plot {
    let who = c.who();
    let on = c.on_node();

    Plot {
        icon: Some(Icon::RocketWhite),
        fired: format!("{who} runs another version than the one deployed{on}"),
        headline: Some(format!("{who} runs an unexpected version")),
        still: format!("{who} still runs an unexpected version"),
        lasting: format!("{who} has run an unexpected version"),
        normal: format!("{who} runs the deployed version again"),
        back: format!("{who} runs the deployed version"),
        watched: format!("the version of {who}"),
        happened: Text::default().bold(format!("{who} changed")).plain(format!("{on}, not through {}", c.forge)),
        meaning: format!(
            "It runs, but not with what was last deployed through {}. Somebody may have changed it on the node.",
            c.forge
        )
        .into(),
        pictures: copies(c),
        facts: place(c),
        todo: vec![
            todo("Did somebody change it by hand?", "Ask before you overwrite the change."),
            todo("Deploy it again", "That puts the deployed version back."),
        ],
        on_off: true,
        label: "deployment",
        ..Plot::default()
    }
}

fn health(c: &Case<'_>) -> Option<Plot> {
    if !matches!(c.word()?, "failing" | "exhausted") {
        return None;
    }

    let mut parts = c.subject().splitn(3, '.').skip(1);
    let purpose = parts.next().unwrap_or("");
    let check = name(parts.next().unwrap_or(""));
    let who = c.who();
    let on = c.on_node();

    let meaning = match purpose {
        "startup" => "It was started, but it did not become ready in the time it was given.",
        "liveness" => "It was started, but it no longer reacts.",
        _ => "It was started, but it does not answer the way it should.",
    };

    Some(Plot {
        icon: Some(Icon::HeartCrackWhite),
        fired: if purpose == "startup" {
            format!("{who} did not start properly{on}")
        } else {
            format!("{who} does not pass its health check{on}")
        },
        headline: None,
        still: format!("{who} is still not healthy"),
        lasting: format!("{who} has not been healthy"),
        normal: format!("{who} is healthy again"),
        back: format!("{who} is healthy again"),
        watched: who.clone(),
        happened: Text::default().bold(format!("The health check of {who} failed")).plain(on),
        sub: Some(format!("Health check \u{201c}{check}\u{201d}")),
        meaning: format!("{meaning}{}", others(c)).into(),
        pictures: copies(c),
        facts: place(c),
        todo: vec![
            open_logs(),
            todo("Look at the last answer of the check", "It is on the service page, with the time it was seen."),
            todo("Check what changed", "Did somebody deploy or change something around that time?"),
        ],
        on_off: true,
        label: "health",
    })
}

fn tag_watch(c: &Case<'_>) -> Option<Plot> {
    let n = number(c.number()?, None);
    let who = c.who();
    let forge = c.forge;

    Some(Plot {
        icon: Some(Icon::TagWhite),
        fired: format!("{forge} can\u{2019}t look for new images of {who}"),
        still: format!("{forge} still can\u{2019}t look for new images of {who}"),
        lasting: format!("{forge} has not been able to look for new images of {who}"),
        normal: format!("{forge} sees new images of {who} again"),
        back: format!("{forge} sees new images of {who} again"),
        watched: format!("the image checks of {who}"),
        happened: Text::default().bold("The registry did not answer as it should"),
        sub: Some(format!("{n} checks in a row failed")),
        meaning: Text::default()
            .bold("The service keeps running.")
            .plain(" But a new image is not noticed, so it is not updated by itself."),
        facts: place(c),
        todo: vec![
            todo("Does the registry answer?", "It may be down, or the image may have been moved or removed."),
            todo(
                "Is the sign-in still valid?",
                Text::from("Under ").bold("Secrets & registries").plain(", then ").bold("Registries").plain("."),
            ),
        ],
        label: "failed checks",
        ..Plot::default()
    })
}
