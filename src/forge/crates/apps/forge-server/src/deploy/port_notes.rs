//! What people should know about the health checks of a document before
//! they deploy it.

use forge_catalog::Runtime;
use forge_catalog::deploy::{ArtifactRef, DeploymentDoc};
use forge_core::DomainResult;
use serde_json::Value;

use super::Prepared;

/// One line per check that asks a port the container of a release's `spec`
/// does not publish.
#[must_use]
pub fn of_release(runtime: Runtime, spec: &Value) -> Vec<String> {
    // A policy that does not parse is refused before this.
    let policy = spec.get("health").and_then(|h| serde_json::from_value(h.clone()).ok());

    match (runtime, policy) {
        (Runtime::Container, Some(p)) => forge_health::unpublished_ports::unpublished_ports(spec, &p),
        _ => Vec::new(),
    }
}

/// The same for the checks `doc` names itself, without looking at the
/// service it is for. An invalid check is an error.
pub fn of_document(doc: &DeploymentDoc, artifact: &ArtifactRef) -> DomainResult<Vec<String>> {
    let spec = super::release_spec(doc, &doc.metadata.environment, artifact, None)?;

    Ok(of_release(doc.spec.runtime, &spec))
}

impl Prepared {
    /// The planner's notes, and those on the release's health checks.
    pub(super) fn notes(&self) -> Vec<String> {
        let mut notes = self.plan.notes.clone();

        if let Some(runtime) = self.app.runtime.known() {
            notes.extend(of_release(runtime, &self.release.spec));
        }

        notes
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn doc(ports: &Value, checks: &Value) -> DeploymentDoc {
        serde_json::from_value(json!({
            "apiVersion": "forge/v1", "kind": "Deployment",
            "metadata": { "name": "web", "environment": "prod" },
            "spec": {
                "runtime": "container", "artifact": { "image": "nginx:1.27" },
                "template": { "ports": ports }, "health": { "checks": checks },
            },
        }))
        .unwrap()
    }

    fn notes(ports: &Value, checks: &Value) -> DomainResult<Vec<String>> {
        let d = doc(ports, checks);
        of_document(&d, &d.spec.artifact.resolve(d.spec.runtime).unwrap())
    }

    #[test]
    fn a_document_that_checks_the_containers_port_says_so() {
        let http = |port: u16| json!({ "readiness": [{ "name": "web", "probe": { "type": "http", "port": port } }] });

        let said = notes(&json!(["8080:80"]), &http(80)).unwrap();
        assert!(said[0].contains("port 8080 on the node"), "{said:?}");
        assert!(notes(&json!(["8080:80"]), &http(8080)).unwrap().is_empty());
        assert!(notes(&json!([]), &json!({ "readiness": [{ "name": "", "probe": {} }] })).is_err());
    }
}
