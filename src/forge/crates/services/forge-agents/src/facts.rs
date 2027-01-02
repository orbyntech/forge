//! What a change is about, in names a person knows (D-364). An approval
//! shows these next to what the agent said, so the person can check the real
//! target. They come from Forge's own records only, never from the agent.

use std::str::FromStr;

use forge_catalog::deploy::ArtifactRef;
use forge_core::DomainResult;
use forge_core::deploy::Release;
use forge_core::ids::{EnvironmentId, ServerId, ServiceId, StackId};
use serde::Serialize;
use serde_json::Value;

use crate::redact::redact_text;
use crate::service::{AgentPolicyPorts, found};
use crate::target::TargetKind;

/// A release as an approval shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReleaseFact {
    pub number: i64,
    pub description: String,
    /// What it runs, such as an image. `None` when Forge cannot read it.
    pub artifact: Option<String>,
}

/// The names behind a change's ids. A name Forge has no record of is left
/// out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Facts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The node, when the service is placed on it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// The release the change rolls out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<ReleaseFact>,
    /// The release that serves when the change is asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serving: Option<ReleaseFact>,
}

impl Facts {
    /// The facts in a few words, such as `service web, release 3, node
    /// lab-a, environment staging`. Empty when Forge knows none.
    #[must_use]
    pub fn line(&self) -> String {
        let named = |what: &str, name: &Option<String>| name.as_ref().map(|n| format!("{what} {n}"));
        let release = self.release.as_ref().map(|r| format!("release {}", r.number));

        [
            named("service", &self.service),
            named("stack", &self.stack),
            release,
            named("node", &self.node),
            named("environment", &self.environment),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
    }
}

/// Reads the facts of a change from Forge's records.
pub(crate) async fn gather(
    ports: &AgentPolicyPorts,
    kind: TargetKind,
    id: Option<&str>,
    arguments: &Value,
) -> DomainResult<Facts> {
    let mut facts = Facts::default();

    let environment = match (kind, id) {
        (TargetKind::Stack, Some(id)) => {
            let Ok(id) = StackId::from_str(id) else { return Ok(facts) };
            let Some(stack) = ports.stacks.get_stack(id).await? else { return Ok(facts) };
            facts.stack = Some(stack.name);

            stack.environment_id
        }
        (TargetKind::Service, Some(id)) => {
            let Ok(id) = ServiceId::from_str(id) else { return Ok(facts) };
            let Some(service) = ports.services.get_service(id).await? else { return Ok(facts) };
            facts.service = Some(service.name);
            facts.node = node(ports, id, arguments).await?;

            if let Some(number) = arguments.get("release").and_then(Value::as_i64) {
                facts.release = release(ports, id, number).await?;
                facts.serving = release(ports, id, ports.deployments.current_release(id).await?).await?;
            }

            service.environment_id
        }
        _ => return Ok(facts),
    };

    place(ports, environment, &mut facts).await?;

    Ok(facts)
}

/// Names the environment and its project.
async fn place(ports: &AgentPolicyPorts, id: EnvironmentId, facts: &mut Facts) -> DomainResult<()> {
    let Some(environment) = found(ports.tenancy.get_environment(id).await)? else { return Ok(()) };
    facts.environment = Some(environment.name);

    if let Some(project) = environment.project_id {
        facts.project = found(ports.projects.get_project(project).await)?.map(|p| p.name);
    }

    Ok(())
}

/// The node an instance action names, only when the service runs there: an
/// id of another node must not reveal that node's name.
async fn node(ports: &AgentPolicyPorts, service: ServiceId, arguments: &Value) -> DomainResult<Option<String>> {
    let id = arguments.get("node").and_then(Value::as_str).and_then(|n| ServerId::from_str(n).ok());
    let Some(id) = id else { return Ok(None) };

    if !ports.services.list_instances(service).await?.iter().any(|i| i.server_id == id) {
        return Ok(None);
    }

    Ok(found(ports.servers.get_server(id).await)?.map(|s| s.display_name.unwrap_or(s.hostname)))
}

async fn release(ports: &AgentPolicyPorts, service: ServiceId, number: i64) -> DomainResult<Option<ReleaseFact>> {
    Ok(ports.releases.release_by_number(service, number).await?.map(|r| ReleaseFact {
        number: r.number,
        artifact: artifact(&r),
        description: r.description,
    }))
}

/// What a release runs, in one line. Addresses can hold a password.
fn artifact(r: &Release) -> Option<String> {
    let parsed: Result<ArtifactRef, _> = serde_json::from_value(r.artifact.clone());

    match parsed {
        Ok(a) => Some(redact_text(&a.label())),
        Err(e) => {
            tracing::warn!(release = %r.id, error = %e, "unreadable release artifact; the approval leaves it out");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_names_only_what_forge_knows() {
        assert_eq!(Facts::default().line(), "");

        let facts = Facts {
            service: Some("web".into()),
            environment: Some("staging".into()),
            release: Some(ReleaseFact { number: 3, description: String::new(), artifact: None }),
            ..Facts::default()
        };
        assert_eq!(facts.line(), "service web, release 3, environment staging");
    }
}
