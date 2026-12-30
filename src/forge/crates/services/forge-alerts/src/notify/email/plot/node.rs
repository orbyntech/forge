//! Alarms about a node: its connection and its measurements.

use super::{Case, Plot, todo};
use crate::catalog::{NODE_AGENT_STATUS, NODE_CERT_EXPIRES};
use crate::notify::background::Limit;
use crate::notify::email::icons::Icon;
use crate::notify::email::story::{Fact, Meter, Picture, Shape};
use crate::notify::email::words::{Text, bytes, count, date, number, span};

pub(super) fn plot(c: &Case<'_>) -> Option<Plot> {
    match c.subject() {
        NODE_AGENT_STATUS => status(c),
        NODE_CERT_EXPIRES => certificate(c),
        "node.load.per_cpu" => load(c),
        "node.uptime.seconds" => uptime(c),
        s => Usage::of(s).and_then(|u| usage(c, &u)),
    }
}

/// `systemctl status forge-agent`, for a step about the agent.
fn agent_command() -> Text {
    Text::from("On the node: ").code("systemctl status forge-agent").plain(" (Windows: Services)")
}

/// When the node was last heard, and what runs on it.
pub(super) fn contact(c: &Case<'_>) -> Vec<Fact> {
    let Some(at) = c.node().and_then(|n| n.last_seen) else { return Vec::new() };

    vec![Fact::new(Icon::ClockBlue, "Last contact", date(c.times, at), format!("{} ago", span(c.now.0 - at.0)))]
}

fn node_facts(c: &Case<'_>) -> Vec<Fact> {
    let Some(n) = c.node() else { return Vec::new() };
    let cluster = n.cluster.as_ref().map_or_else(String::new, |x| format!("cluster {x}"));
    let mut facts = Vec::new();

    if let Some(s) = n.services {
        facts.push(Fact::new(Icon::LayersBlue, "On this node", count(s, "service", "services"), ""));
    }

    facts.push(Fact::new(Icon::ServerBlue, "Node", n.name.clone(), cluster));

    facts
}

fn status(c: &Case<'_>) -> Option<Plot> {
    let who = c.who();
    let forge = c.forge;

    match c.word()? {
        "offline" => Some(Plot {
            icon: Some(Icon::UnplugWhite),
            fired: format!("{forge} lost contact with {who}"),
            still: format!("{who} still does not answer"),
            lasting: format!("{who} has not answered"),
            normal: format!("{who} answers again"),
            back: format!("{who} answers again"),
            watched: who.clone(),
            happened: Text::default().bold("Contact lost").plain(format!(" with {who}")),
            meaning: Text::default()
                .bold("The node may be off, have no network, or its agent has stopped.")
                .plain(format!(
                    " Services on it may still run, but {forge} can\u{2019}t see them or change anything there until it answers."
                )),
            pictures: vec![Picture::new(
                format!("What {forge} sees"),
                "",
                Shape::Chain { node: who.clone(), behind: None },
            )],
            facts: contact(c).into_iter().chain(node_facts(c).into_iter().take(1)).collect(),
            todo: vec![
                todo(format!("Is {who} switched on?"), "Check the machine and its network connection."),
                todo(format!("Does the {forge} agent run there?"), agent_command()),
                todo(
                    format!("Can the node reach {forge}?"),
                    "A firewall, DNS or proxy change can cut the connection.",
                ),
            ],
            on_off: true,
            label: "agent",
            ..Plot::default()
        }),
        "pending" => Some(Plot {
            icon: Some(Icon::UnplugWhite),
            fired: format!("{who} has not connected yet"),
            still: format!("{who} has still not connected"),
            lasting: format!("{who} has not connected"),
            normal: format!("{who} is connected"),
            back: format!("{who} has connected"),
            watched: who.clone(),
            happened: Text::from("Waiting for ").bold(who.clone()),
            meaning: format!("The node was added to {forge}, but its agent has never made contact.").into(),
            todo: vec![
                todo("Is the agent installed and running?", agent_command()),
                todo(
                    format!("Can the node reach {forge}?"),
                    "Check the address it was given, the firewall and DNS.",
                ),
            ],
            label: "agent",
            ..Plot::default()
        }),
        _ => None,
    }
}

/// A measurement in percent.
struct Usage {
    icon: Icon,
    noun: &'static str,
    /// `full` or `busy`.
    word: &'static str,
    label: &'static str,
    /// What happens when there is none left.
    meaning: &'static str,
}

impl Usage {
    fn of(subject: &str) -> Option<Self> {
        Some(match subject {
            "node.cpu.percent" => Self {
                icon: Icon::CpuWhite,
                noun: "CPU",
                word: "busy",
                label: "CPU use",
                meaning: "Services on this node may answer slowly while it is this busy.",
            },
            "node.mem.used_percent" => Self {
                icon: Icon::MemoryStickWhite,
                noun: "memory",
                word: "full",
                label: "memory use",
                meaning: "When it runs out, the system stops programs to make room, and services on this node may go down.",
            },
            "node.swap.used_percent" => Self {
                icon: Icon::MemoryStickWhite,
                noun: "swap space",
                word: "full",
                label: "swap use",
                meaning: "The node is short of memory and uses the disk instead, which is much slower.",
            },
            "node.disk.used_percent" | "node.disk.max_used_percent" => Self {
                icon: Icon::HardDriveWhite,
                noun: "disk",
                word: "full",
                label: "disk use",
                meaning: "When it is completely full, databases and services on this node can no longer save anything and may stop.",
            },
            _ => return None,
        })
    }

    fn todo(&self) -> Vec<super::Todo> {
        match self.noun {
            "disk" => vec![
                todo("Find out what fills it", "Often logs, old container images or backups."),
                todo("Remove old images", Text::from("On the node page, under ").bold("Docker").plain(".")),
                todo("Make the disk bigger", "If the space is really needed."),
            ],
            "CPU" => vec![
                todo(
                    "Find the busiest program",
                    Text::from("On the node: ").code("top").plain(" (Windows: Task Manager)"),
                ),
                todo("Did something start around that time?", "A deployment, a backup or a scheduled job."),
                todo("Does it stay this busy?", "Move a service to another node, or give this one more CPU."),
            ],
            _ => vec![
                todo(
                    "Find what uses the most memory",
                    Text::from("On the node: ").code("top").plain(" (Windows: Task Manager)"),
                ),
                todo("Does one program keep growing?", "Restarting it helps for now; an update may fix it."),
                todo("Does it stay this full?", "Move a service to another node, or give this one more memory."),
            ],
        }
    }
}

fn usage(c: &Case<'_>, u: &Usage) -> Option<Plot> {
    let v = c.number()?;
    let limit = c.bg.rule.as_ref().and_then(|r| r.limit);
    let shown = number(v, limit.map(|l| l.value));
    let what = format!("The {} of {}", u.noun, c.who());
    let above = limit.is_none_or(|l| l.above);

    let headline = match u.word {
        _ if !above || v < 80.0 => format!("{what} is {shown}% {}", u.word),
        "busy" => format!("{what} is very busy"),
        _ if v >= 99.5 => format!("{what} is full"),
        _ => format!("{what} is almost full"),
    };

    let side = |l: Limit| format!("{} {}%", if l.above { "above" } else { "below" }, number(l.value, None));

    let sub = match limit {
        Some(l) => format!("{shown}% in use \u{b7} {}", side(l)),
        None => format!("{shown}% in use"),
    };

    let meter = Meter {
        percent: v,
        shown: shown.clone(),
        word: u.word,
        limit: limit.filter(|l| l.above).map(|l| l.value),
        note: c.bg.disk.map(|(free, total)| format!("{} of {} free", bytes(free), bytes(total))),
    };

    Some(Plot {
        icon: Some(u.icon),
        fired: format!("{what} is {shown}% {}", u.word),
        headline: Some(headline),
        still: format!("{what} is still {}", if above { format!("too {}", u.word) } else { "too low".to_owned() }),
        lasting: format!("{what} has been {}", if above { format!("too {}", u.word) } else { "too low".to_owned() }),
        normal: format!("{what} is back to normal"),
        back: format!("{what} is back to normal"),
        watched: format!("the {} of {}", u.noun, c.who()),
        happened: Text::default().bold(format!("{what} reached {shown}%")),
        sub: Some(sub),
        meaning: if above {
            u.meaning.into()
        } else {
            "It is lower than the alert rule expects, so something that should be working may have stopped.".into()
        },
        pictures: vec![Picture::new(what, "when the alarm began", Shape::Meter(meter))],
        facts: node_facts(c),
        todo: if above {
            u.todo()
        } else {
            vec![todo("Is everything running that should be?", "Look at the services on the node page.")]
        },
        label: u.label,
        ..Plot::default()
    })
}

fn load(c: &Case<'_>) -> Option<Plot> {
    let who = c.who();
    let shown = number(c.number()?, None);

    Some(Plot {
        icon: Some(Icon::CpuWhite),
        fired: format!("{who} has more work than it can handle"),
        still: format!("{who} still has too much work"),
        lasting: format!("{who} has had too much work"),
        normal: format!("{who} keeps up with its work again"),
        back: format!("{who} keeps up again"),
        watched: format!("the load of {who}"),
        happened: Text::default().bold(format!("{who} got too busy")),
        sub: Some(format!("Load {shown} per CPU")),
        meaning: "Above 1 per CPU, programs have to wait for their turn, so services on this node answer more slowly."
            .into(),
        facts: node_facts(c),
        todo: Usage::of("node.cpu.percent")?.todo(),
        label: "load per CPU",
        ..Plot::default()
    })
}

fn uptime(c: &Case<'_>) -> Option<Plot> {
    // Only a rule for a short uptime is about a restart.
    if c.bg.rule.as_ref()?.limit?.above {
        return None;
    }

    let up = std::time::Duration::try_from_secs_f64(c.number()?).ok()?;
    let up = span(i64::try_from(up.as_millis()).ok()?);
    let who = c.who();

    Some(Plot {
        icon: Some(Icon::PowerOffWhite),
        fired: format!("{who} has restarted"),
        still: format!("{who} restarted a short time ago"),
        lasting: format!("{who} has been up again"),
        normal: format!("{who} runs normally"),
        back: format!("{who} runs normally"),
        watched: format!("restarts of {who}"),
        happened: Text::default().bold(format!("{who} restarted")),
        sub: Some(format!("Up for {up}")),
        meaning: "The node was started again. Its services normally start by themselves.".into(),
        facts: node_facts(c),
        todo: vec![
            todo("Was this planned?", "An update or maintenance restarts a node too."),
            todo("Do all services run again?", "Look at the services on the node page."),
        ],
        label: "uptime in seconds",
        ..Plot::default()
    })
}

fn certificate(c: &Case<'_>) -> Option<Plot> {
    let who = c.who();
    let (will, has) = super::other::expiry(c.number()?);

    Some(Plot {
        icon: Some(Icon::FileBadgeWhite),
        fired: format!("The agent certificate of {who} {will}"),
        still: format!("The agent certificate of {who} {will}"),
        lasting: format!("The agent certificate of {who} has needed attention"),
        normal: format!("The agent certificate of {who} is renewed"),
        back: format!("The agent certificate of {who} is renewed"),
        watched: format!("the agent certificate of {who}"),
        happened: Text::default().bold(format!("The certificate was not renewed in time{has}")),
        meaning: format!(
            "The agent normally renews it by itself well before that. Without a valid certificate, {} can no longer reach the node.",
            c.forge
        )
        .into(),
        facts: contact(c).into_iter().chain(node_facts(c)).collect(),
        todo: vec![
            todo(format!("Does the {} agent run there?", c.forge), agent_command()),
            todo("Restart the agent", Text::from("It asks for a new certificate: ").code("systemctl restart forge-agent")),
        ],
        label: "days left",
        ..Plot::default()
    })
}
