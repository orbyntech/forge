//! [`StackPlans`] for the workloads area (D-208, D-217): the published
//! ports of a stack's plan (the service-port catalogue), a stack's images
//! and the pulling redeploy its tag watch starts.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use forge_core::files::FileRepository;
use forge_core::model::NewJob;
use forge_core::ports::{ClusterRepository, FabricRepository, ServerRepository, TenancyRepository};
use forge_core::stacks::{
    PlannedNodePorts, PlannedPort, RedeployRefused, Stack, StackPlans, StackRedeploy, StackRepository,
};
use forge_core::tags::FactsRepository;
use forge_core::{AuthzContext, DomainError, DomainResult, EntityKind, EntityRef, JobId};
use forge_jobs::JobEngine;
use forge_secrets::Envelope;
use serde_json::{Value, json};

use crate::stacks::{Deps, ns_slug, open_env, parse_compose, plan};

/// The images of the stack's latest revision with its `.env` applied, one
/// each, sorted.
/// `envelope` opens the stack's sealed environment.
pub async fn images(stacks: &dyn StackRepository, envelope: &Envelope, stack: &Stack) -> DomainResult<Vec<String>> {
    let rev = stacks
        .get_revision(stack.id, stack.revision)
        .await?
        .ok_or_else(|| DomainError::NotFound("revision missing".into()))?;
    let env = open_env(envelope, stack.id, stack.env_sealed.as_deref()).map_err(DomainError::internal)?;
    let tree = parse_compose(&rev.content).map_err(DomainError::Invalid)?;
    let tree = forge_catalog::stacks::interpolate(&tree, &env).map_err(DomainError::Invalid)?;

    Ok(images_of(&tree))
}

/// Every service's `image` in `tree`, one each, sorted.
#[must_use]
pub fn images_of(tree: &Value) -> Vec<String> {
    let set: BTreeSet<String> = tree
        .get("services")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(|s| s.get("image").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();

    set.into_iter().collect()
}

/// Stack planning over the stores, for the workloads area.
#[derive(Debug)]
pub struct StackPlanner {
    pub stacks: Arc<dyn StackRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub servers: Arc<dyn ServerRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub fabrics: Arc<dyn FabricRepository>,
    pub files: Arc<dyn FileRepository>,
    pub facts: Arc<dyn FactsRepository>,
    /// `[dns] listen` addresses (the second resolver tier).
    pub forge_dns: Vec<std::net::Ipv4Addr>,
    /// Opens stacks' sealed environments.
    pub envelope: Envelope,
    /// Submits the redeploy's stack jobs.
    pub jobs: Arc<JobEngine>,
}

impl StackPlanner {
    fn deps(&self) -> Deps<'_> {
        Deps {
            servers: self.servers.as_ref(),
            clusters: self.clusters.as_ref(),
            fabrics: self.fabrics.as_ref(),
            files: self.files.as_ref(),
            facts: self.facts.as_ref(),
            forge_dns: self.forge_dns.clone(),
        }
    }
}

#[async_trait]
impl StackPlans for StackPlanner {
    async fn images(&self, stack: &Stack) -> DomainResult<Vec<String>> {
        images(self.stacks.as_ref(), &self.envelope, stack).await
    }

    async fn published_ports(&self, stack: &Stack, revision: i64, environment: &str) -> Option<Vec<PlannedNodePorts>> {
        let Ok(Some(rev)) = self.stacks.get_revision(stack.id, revision).await else { return None };
        let Ok(env) = open_env(&self.envelope, stack.id, stack.env_sealed.as_deref()) else { return None };
        let ns_slug = ns_slug(environment);

        let plan = match plan(
            &self.deps(),
            stack.workspace_id,
            stack.default_server,
            &ns_slug,
            &stack.name,
            stack.dir.as_deref(),
            &rev.content,
            &env,
            true,
        )
        .await
        {
            Ok(p) => p,
            Err(err) => {
                tracing::debug!(stack = %stack.name, error = %err, "stack not planned for the port catalogue");

                return None;
            }
        };

        let nodes = plan
            .nodes
            .into_iter()
            .map(|n| PlannedNodePorts {
                server_id: n.server_id,
                ports: n
                    .ports
                    .into_iter()
                    .map(|p| PlannedPort {
                        service: p.service,
                        published: p.published,
                        target: p.target,
                        protocol: p.protocol,
                        host_ip: p.host_ip,
                    })
                    .collect(),
            })
            .collect();

        Some(nodes)
    }

    async fn redeploy(&self, stack: &Stack, req: StackRedeploy<'_>) -> Result<Vec<JobId>, RedeployRefused> {
        let refused = |e: String| RedeployRefused(e);
        let rev = self
            .stacks
            .get_revision(stack.id, stack.revision)
            .await
            .map_err(|e| refused(e.to_string()))?
            .ok_or_else(|| refused("revision missing".into()))?;
        let env = open_env(&self.envelope, stack.id, stack.env_sealed.as_deref()).map_err(refused)?;
        let environment =
            self.tenancy.get_environment(stack.environment_id).await.map_err(|e| refused(e.to_string()))?;
        let ns = ns_slug(&environment.name);
        let p = plan(
            &self.deps(),
            stack.workspace_id,
            stack.default_server,
            &ns,
            &stack.name,
            stack.dir.as_deref(),
            &rev.content,
            &env,
            true,
        )
        .await
        .map_err(refused)?;
        p.report.ensure(true).map_err(refused)?;

        // No stored approval exists for stacks: privileged settings wait for
        // an administrator with MFA.
        if p.report.privileged {
            return Err(refused("the stack has privileged settings; an administrator with MFA must deploy it".into()));
        }

        let mut jobs = Vec::new();

        for n in &p.nodes {
            // The node must still exist; the job checks the rest at every step.
            self.servers.get_server(n.server_id).await.map_err(|e| refused(e.to_string()))?;
            let job = self
                .jobs
                .submit(NewJob {
                    kind: crate::jobs::stack::KIND.into(),
                    workspace_id: Some(stack.workspace_id),
                    resource: EntityRef::new(EntityKind::Environment, stack.environment_id),
                    principal: req.principal.clone(),
                    context: AuthzContext::default(),
                    idempotency_key: Some(format!(
                        "stack-tag-watch:{}:{}:{}:{}",
                        stack.id, n.server_id, req.digest, req.attempt
                    )),
                    payload: json!({
                        "stack_id": stack.id, "server_id": n.server_id, "op": "deploy", "revision": stack.revision,
                        "services": [], "pull": true, "privileged": false, "pins": req.pins,
                    }),
                    max_attempts: 2,
                })
                .await
                .map_err(|e| refused(e.to_string()))?;
            jobs.push(job.id);
        }

        if jobs.is_empty() {
            return Err(refused("the stack has no node to deploy on".into()));
        }

        Ok(jobs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_read_once_each() {
        let tree = json!({ "services": {
            "web": { "image": "ghcr.io/acme/web:1.2" },
            "worker": { "image": "ghcr.io/acme/web:1.2" },
            "db": { "image": "postgres:16" },
            "built": { "command": "x" },
        }});
        assert_eq!(images_of(&tree), vec!["ghcr.io/acme/web:1.2".to_owned(), "postgres:16".to_owned()]);
    }
}
