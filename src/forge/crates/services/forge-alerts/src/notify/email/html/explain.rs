//! The paragraph of an alert email that says what happened, and what to
//! check, by the family of the alarm's subject.

use forge_core::notifications::DeliveryEvent;

use super::super::super::payload::{AlarmView, Payload};
use super::{mail_plain, span, value_text};

/// The resource as a reader names it: `Node lab-b`, `server s-1`.
fn resource_label(p: &Payload) -> String {
    match &p.resource {
        Some(r) => {
            let name = mail_plain(r.name.as_deref().unwrap_or(&r.id));

            let kind = match r.kind.as_str() {
                "server" => "Node".to_owned(),
                "service" => "Service".to_owned(),
                k => mail_plain(k),
            };

            format!("{kind} {name}")
        }
        None => "The resource".to_owned(),
    }
}

/// One paragraph saying what happened, and what to check, by subject family.
/// `forge` is this installation's name; the checks say `Forge`.
pub(super) fn explain(p: &Payload, a: &AlarmView, forge: &str) -> (String, &'static [&'static str]) {
    let who = resource_label(p);
    let subject = p.observation.as_ref().map_or("", |o| o.subject.as_str());
    let value = value_text(p);
    let open = span(p.event.at.0 - a.fired_at.0);
    let closed = a.resolved_at.map(|r| span(r.0 - a.fired_at.0));

    if p.event.kind == DeliveryEvent::Resolved {
        let took = closed.unwrap_or(open);
        return (
            format!(
                "{who} is back to normal. The alarm \u{201c}{}\u{201d} recovered after {took}.",
                mail_plain(&a.title)
            ),
            &[
                "Nothing is needed now. Look at the alarm's history if this keeps happening.",
                "If the cause was a change or an outage, note it for your team.",
            ],
        );
    }

    if p.event.kind == DeliveryEvent::Ended {
        let why = mail_plain(a.end_reason.as_deref().unwrap_or("tracking stopped"));
        return (
            format!(
                "{forge} stopped tracking the alarm \u{201c}{}\u{201d} on {} without seeing it recover ({why}). The problem may still be there.",
                mail_plain(&a.title),
                who.to_lowercase_first()
            ),
            &[
                "Check whether the resource still exists or was moved out of the rule's scope.",
                "Check whether the rule was changed or turned off.",
                "Confirm the resource is healthy before you forget about it.",
            ],
        );
    }

    let still = if p.event.kind == DeliveryEvent::Reminder { " still" } else { "" };
    let val = value.as_deref().unwrap_or("unknown");

    if subject == "node.agent.status" {
        return (
            format!(
                "{who} has{still} not reported to {forge} for {open}. Its agent status is {val}, so {forge} cannot see or manage it."
            ),
            &[
                "Is the machine powered on and reachable on the network?",
                "Is the forge-agent service running on it (systemctl status forge-agent, or Services on Windows)?",
                "Can the node reach the Forge server's address and port (firewall, DNS, proxy)?",
                "Did the agent's certificate expire or get revoked?",
            ],
        );
    }

    let metric = |what: &str| format!("{who} is{still} reporting high {what}: {val}. This started {open} ago.");

    match subject {
        "node.cpu.percent" => (
            metric("CPU use"),
            &[
                "Which processes use the most CPU (top, or Task Manager on Windows)?",
                "Did a deployment, backup or scheduled job start around this time?",
                "Does the node need more CPU, or should load move elsewhere?",
            ],
        ),
        "node.mem.used_percent" => (
            metric("memory use"),
            &[
                "Which processes use the most memory, and is one growing (a leak)?",
                "Is the system swapping, or has the kernel killed processes (out of memory)?",
                "Does the node need more memory, or should load move elsewhere?",
            ],
        ),
        "node.disk.used_percent" => (
            metric("disk use on its system drive"),
            &[
                "What is filling the disk: logs, container images, backups or temporary files?",
                "Can old logs, images or packages be removed (journalctl --vacuum-size, docker system prune)?",
                "Does the volume need to grow before services fail to write?",
            ],
        ),
        s if s.starts_with("health.") => {
            let check = s.rsplit('.').next().unwrap_or(s);
            (
                format!(
                    "The health check \u{201c}{}\u{201d} on {} is{still} failing (observed: {val}). This started {open} ago.",
                    mail_plain(check),
                    who.to_lowercase_first()
                ),
                &[
                    "Open the health check in Forge and read its last result and output.",
                    "Is the service it checks running, and does it answer locally?",
                    "Did a recent deployment or configuration change break it?",
                ],
            )
        }
        s if s.starts_with("app.") => (
            format!("{who} is{still} unhealthy (observed {}: {val}). This started {open} ago.", mail_plain(s)),
            &[
                "Open the service in Forge and look at its instances and recent events.",
                "Read the logs of the failing instance.",
                "Did a recent deployment or change of configuration cause it?",
            ],
        ),
        s if s.starts_with("package.") => (
            format!("{who} has{still} a package problem (observed {}: {val}). This started {open} ago.", mail_plain(s)),
            &[
                "Open the node's packages in Forge and look at the last package job.",
                "Is the package source reachable, and is the package manager locked by another process?",
                "Are security updates waiting to be installed?",
            ],
        ),
        s if s.starts_with("tls.") => (
            format!(
                "A TLS certificate on {} needs attention (observed {}: {val}). This started {open} ago.",
                who.to_lowercase_first(),
                mail_plain(s)
            ),
            &[
                "When does the certificate expire, and is automatic renewal working?",
                "Does the certificate cover the host names clients use?",
                "Is the full chain served, including intermediates?",
            ],
        ),
        s if s.starts_with("node.") => (
            format!("{who} is{still} reporting {}: {val}. This started {open} ago.", mail_plain(s)),
            &[
                "Open the node in Forge and look at its recent metrics and events.",
                "Did anything change on the node around this time?",
            ],
        ),
        _ => {
            let what = if subject.is_empty() { String::new() } else { format!(" ({} = {val})", mail_plain(subject)) };
            (
                format!(
                    "A rule's condition is{still} met on {}{what}. This started {open} ago.",
                    who.to_lowercase_first()
                ),
                &[
                    "Open the alarm in Forge to see the rule and the value that fired it.",
                    "Check the resource for recent changes.",
                ],
            )
        }
    }
}

trait LowerFirst {
    fn to_lowercase_first(&self) -> String;
}

impl LowerFirst for String {
    /// `Node lab-b` reads `node lab-b` inside a sentence.
    fn to_lowercase_first(&self) -> String {
        let mut c = self.chars();
        c.next().map_or_else(String::new, |f| f.to_lowercase().chain(c).collect())
    }
}
