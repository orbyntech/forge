//! What a terminal gives access to: the environments on a node, and the
//! service a container belongs to.

use std::collections::BTreeMap;
use std::sync::Arc;

use forge_core::activity::NamedRef;
use forge_core::command_log::ContainerIdentity;
use forge_core::ports::{ServerRepository, ServiceRepository, TenancyRepository};
use forge_core::stacks::StackRepository;
use forge_core::{DomainError, DomainResult, EnvironmentId, ServerId};

/// Where the names come from.
#[derive(Debug, Clone)]
pub struct Places {
    pub servers: Arc<dyn ServerRepository>,
    pub services: Arc<dyn ServiceRepository>,
    pub stacks: Arc<dyn StackRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
}

/// A service or stack that runs on a node.
#[derive(Debug, Clone)]
struct Workload {
    is_stack: bool,
    at: NamedRef,
    environment: NamedRef,
    adopted_from: Option<String>,
}

impl Places {
    pub(crate) async fn node(&self, id: ServerId) -> DomainResult<NamedRef> {
        let s = self.servers.get_server(id).await?;

        Ok(NamedRef::new(id, s.display_name.unwrap_or(s.hostname)))
    }

    async fn environment(
        &self,
        known: &mut BTreeMap<EnvironmentId, NamedRef>,
        id: EnvironmentId,
    ) -> DomainResult<NamedRef> {
        if let Some(e) = known.get(&id) {
            return Ok(e.clone());
        }

        let e = NamedRef::new(id, self.tenancy.get_environment(id).await?.name);
        known.insert(id, e.clone());

        Ok(e)
    }

    async fn workloads(&self, node: ServerId) -> DomainResult<Vec<Workload>> {
        let mut known = BTreeMap::new();
        let mut out = Vec::new();

        for s in self.services.list_server_services(node).await? {
            let environment = self.environment(&mut known, s.environment_id).await?;
            let at = NamedRef::new(s.id, s.name);
            out.push(Workload { is_stack: false, at, environment, adopted_from: s.adopted_from });
        }

        for part in self.stacks.nodes_on_server(node).await? {
            let Some(s) = self.stacks.get_stack(part.stack_id).await? else { continue };

            let environment = self.environment(&mut known, s.environment_id).await?;
            out.push(Workload { is_stack: true, at: NamedRef::new(s.id, s.name), environment, adopted_from: None });
        }

        Ok(out)
    }

    /// Every environment with something on the node, by name.
    pub(crate) async fn environments(&self, node: ServerId) -> DomainResult<Vec<NamedRef>> {
        let mut by_id: BTreeMap<String, NamedRef> =
            self.workloads(node).await?.into_iter().map(|w| (w.environment.id.clone(), w.environment)).collect();

        if let Some(id) = self.servers.get_server(node).await?.environment_id {
            match self.tenancy.get_environment(id).await {
                Ok(e) => drop(by_id.insert(id.to_string(), NamedRef::new(id, e.name))),
                Err(DomainError::NotFound(_)) => {}
                Err(e) => return Err(e),
            }
        }

        let mut all: Vec<NamedRef> = by_id.into_values().collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));

        Ok(all)
    }

    /// The service or stack the container belongs to, and its environment.
    /// A container's labels count only for something Forge placed on that
    /// node: anybody who can start containers there can claim a label.
    pub(crate) async fn owner(
        &self,
        node: ServerId,
        c: &ContainerIdentity,
    ) -> DomainResult<Option<(NamedRef, NamedRef)>> {
        let labelled = |w: &Workload| {
            let label = if w.is_stack { &c.stack } else { &c.app };

            label.as_deref().and_then(|l| l.split_once('/')) == Some((w.environment.name.as_str(), w.at.name.as_str()))
        };
        let all = self.workloads(node).await?;
        let found = all.iter().find(|w| labelled(w)).or_else(|| {
            all.iter().find(|w| w.adopted_from.as_deref().is_some_and(|a| a.trim_start_matches('/') == c.name))
        });

        Ok(found.map(|w| (w.at.clone(), w.environment.clone())))
    }
}
