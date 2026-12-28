//! Audit entries worth a line in the panel: configuration changes, releases
//! received, certificates and what the reconciler did. Only the entries
//! listed here appear, with a name and nothing else from their details.

use forge_core::activity::{ActivityCategory as Cat, ActivitySeverity as Severity};
use forge_core::model::{AuditEntry, AuditOutcome};
use serde_json::Value;

use crate::directory::Place;

/// Longest name taken from an entry.
const MAX_NAME: usize = 128;

/// One change in words.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Change {
    pub category: Cat,
    pub severity: Severity,
    /// `{}` stands for the name.
    text: &'static str,
    name: Option<String>,
    pub detail: Option<String>,
}

impl Change {
    pub(crate) fn title(&self, place: &Place) -> String {
        let placed = || {
            let node = matches!(self.category, Cat::Node).then_some(place.node.as_ref()).flatten();
            let of = place.service.as_ref().or(place.stack.as_ref()).or(node).or(place.environment.as_ref())?;

            Some(of.name.clone())
        };
        let name = self.name.clone().or_else(placed);
        let title = self.text.replace("{}", name.as_deref().unwrap_or("").trim());

        title.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// The entry's category, severity and text; `None` when it is not listed.
fn listed(action: &str) -> Option<(Cat, Severity, &'static str)> {
    use Severity::{Failure, Info, Ok, Warning};

    Some(match action {
        "service.create" => (Cat::Config, Info, "Service {} was created"),
        "service.update" => (Cat::Config, Info, "Service {} was changed"),
        "service.delete" => (Cat::Config, Warning, "Service {} was deleted"),
        "service.scale" => (Cat::Config, Info, "Service {} was scaled"),
        "service.place" => (Cat::Config, Info, "The nodes of service {} were changed"),
        "service.deploy_strategy" => (Cat::Config, Info, "The release strategy of {} was changed"),
        "service.traffic" => (Cat::Config, Info, "What happens to unhealthy copies of {} was changed"),
        "service.traffic.copies" => (Cat::Config, Info, "Unhealthy copies of {} left the endpoints or came back"),
        "service.adopt" => (Cat::Config, Info, "Service {} was adopted"),
        "service.convert_to_stack" => (Cat::Config, Info, "Service {} was turned into a stack"),
        "stack.create" => (Cat::Config, Info, "Stack {} was created"),
        "stack.update" => (Cat::Config, Info, "Stack {} was changed"),
        "stack.delete" => (Cat::Config, Warning, "Stack {} was deleted"),
        "environment.create" => (Cat::Config, Info, "Environment {} was created"),
        "environment.update" | "environment.rename" | "environment.set_project" => {
            (Cat::Config, Info, "Environment {} was changed")
        }
        "environment.move" => (Cat::Config, Info, "Environment {} was moved to another cluster"),
        "environment.delete" => (Cat::Config, Warning, "Environment {} was deleted"),
        "settings.update" | "settings.delete" => (Cat::Config, Info, "Setting {} was changed"),
        "webhook.create" => (Cat::Config, Info, "A deploy webhook for {} was created"),
        "webhook.update" => (Cat::Config, Info, "The deploy webhook of {} was changed"),
        "webhook.rotate" => (Cat::Config, Info, "The deploy webhook of {} got a new address"),
        "webhook.delete" => (Cat::Config, Info, "The deploy webhook of {} was deleted"),
        "alert.rule.create" => (Cat::Config, Info, "Alert rule {} was created"),
        "alert.rule.update" => (Cat::Config, Info, "Alert rule {} was changed"),
        "alert.rule.delete" => (Cat::Config, Info, "Alert rule {} was deleted"),
        "registry.create" => (Cat::Config, Info, "Registry {} was added"),
        "registry.update" => (Cat::Config, Info, "Registry {} was changed"),
        "registry.delete" => (Cat::Config, Info, "Registry {} was removed"),
        "site.create" => (Cat::Site, Info, "Endpoint {} was created"),
        "site.update" => (Cat::Site, Info, "Endpoint {} was changed"),
        "site.delete" => (Cat::Site, Warning, "Endpoint {} was deleted"),
        "site.certificate.renew" => (Cat::Certificate, Ok, "The certificate of {} was renewed"),
        "certificate.upload" => (Cat::Certificate, Info, "Certificate {} was uploaded"),
        "certificate.delete" => (Cat::Certificate, Info, "Certificate {} was deleted"),
        "webhook.deliver" => (Cat::Release, Info, "Release received for {}"),
        "service.tag_watch.redeploy" | "stack.tag_watch.redeploy" => (Cat::Release, Info, "New image found for {}"),
        "service.tag_watch.held" | "stack.tag_watch.held" => (Cat::Release, Warning, "New image for {} is held back"),
        "service.tag_watch.failing" | "stack.tag_watch.failing" => {
            (Cat::Release, Warning, "Forge cannot check for new images of {}")
        }
        "terminal.open" => (Cat::Node, Info, "A terminal was opened on {}"),
        "container.exec" => (Cat::Node, Info, "A container shell was opened on {}"),
        "server.drain" => (Cat::Node, Warning, "Node {} is drained"),
        "server.undrain" => (Cat::Node, Info, "Node {} takes services again"),
        "service.reconcile.restart" => (Cat::Service, Warning, "Forge restarted {}, which had stopped"),
        "service.reconcile.gave_up" => (Cat::Service, Failure, "Forge stopped restarting {}: it keeps ending"),
        "service.reconcile.move" => (Cat::Service, Warning, "{} was moved off a lost node"),
        "service.reconcile.stranded" => (Cat::Service, Failure, "{} is on a lost node"),
        "service.reconcile.recovered" => (Cat::Service, Ok, "{} is back: its node returned"),
        "service.reconcile.refused" => (Cat::Service, Warning, "Forge could not repair {}: nobody to act as"),
        _ => return None,
    })
}

/// A failed attempt that is worth a line, in words.
fn failed(action: &str) -> Option<&'static str> {
    match action {
        "site.certificate.renew" => Some("Renewing the certificate of {} failed"),
        "service.reconcile.restart" => Some("Forge could not restart {}"),
        "service.reconcile.move" => Some("Forge could not move {} off a lost node"),
        _ => None,
    }
}

/// The entry in words, or `None` when the panel does not show it.
pub(crate) fn change(e: &AuditEntry) -> Option<Change> {
    let (category, mut severity, mut text) = listed(&e.action)?;

    match e.outcome {
        AuditOutcome::Success => {}
        AuditOutcome::Failure => {
            text = failed(&e.action)?;
            severity = Severity::Failure;
        }
        // Refused changes are for the audit log.
        AuditOutcome::Denied => return None,
    }

    let detail = match e.action.as_str() {
        "webhook.deliver" => field(&e.details, "tag").map(|t| format!("tag {t}")),
        _ => None,
    };

    Some(Change { category, severity, text, name: name(&e.details), detail })
}

fn field(details: &Value, key: &str) -> Option<String> {
    let v = details.get(key)?.as_str()?;

    (!v.is_empty() && v.len() <= MAX_NAME && !v.chars().any(char::is_control)).then(|| v.to_owned())
}

/// The name in an entry's details, under the keys that hold one.
fn name(details: &Value) -> Option<String> {
    ["service", "stack", "site", "environment", "name", "key"].iter().find_map(|k| {
        // Ids say nothing to people; the name comes from the resource then.
        field(details, k).filter(|v| v.parse::<forge_core::JobId>().is_err())
    })
}

#[cfg(test)]
mod tests;
