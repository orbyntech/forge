//! Names for the ids in jobs, audit entries and observations.

use std::sync::Arc;

use forge_core::activity::NamedRef;
use forge_core::deploy::{Deployment, DeploymentRepository};
use forge_core::model::{Service, User};
use forge_core::ports::{ClusterRepository, ServerRepository, ServiceRepository, TenancyRepository, UserRepository};
use forge_core::stacks::{Stack, StackRepository};
use forge_core::{
    ClusterId, DeploymentId, DomainError, DomainResult, EntityKind, EntityRef, EnvironmentId, Principal, ServerId,
    ServiceId, StackId,
};

/// Where the names come from.
#[derive(Debug, Clone)]
pub struct Directory {
    pub servers: Arc<dyn ServerRepository>,
    pub services: Arc<dyn ServiceRepository>,
    pub stacks: Arc<dyn StackRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub users: Arc<dyn UserRepository>,
    pub deployments: Arc<dyn DeploymentRepository>,
}

/// What an event is about: names to show, and what a reader must be able to
/// view to see it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Place {
    pub service: Option<NamedRef>,
    pub stack: Option<NamedRef>,
    pub node: Option<NamedRef>,
    pub environment: Option<NamedRef>,
    pub visible_to: Vec<EntityRef>,
}

/// A lookup that found nothing, or that failed: the event then goes out
/// without the name. A failure is logged; something deleted is normal.
fn found<T>(what: &str, r: DomainResult<T>) -> Option<T> {
    match r {
        Ok(v) => Some(v),
        Err(DomainError::NotFound(_)) => None,
        Err(e) => {
            tracing::warn!(error = %e, what, "looking up a name for a live event failed");
            None
        }
    }
}

impl Directory {
    pub(crate) async fn node(&self, id: ServerId) -> Option<NamedRef> {
        let s = found("node", self.servers.get_server(id).await)?;

        Some(NamedRef::new(id, s.display_name.unwrap_or(s.hostname)))
    }

    pub(crate) async fn cluster(&self, id: ClusterId) -> Option<String> {
        found("cluster", self.clusters.get_cluster(id).await).map(|c| c.name)
    }

    pub(crate) async fn deployment(&self, id: DeploymentId) -> Option<Deployment> {
        found("deployment", self.deployments.get_deployment(id).await).flatten()
    }

    async fn environment(&self, id: EnvironmentId) -> Option<NamedRef> {
        found("environment", self.tenancy.get_environment(id).await).map(|e| NamedRef::new(id, e.name))
    }

    /// Who `p` is, as people know them.
    pub(crate) async fn person(&self, p: &Principal) -> Option<String> {
        let Principal::User(id) = p;
        let User { username, display_name, .. } = found("user", self.users.get_user(*id).await)?;

        Some(username.unwrap_or(display_name))
    }

    /// Adds the service. Its id is a condition even when it cannot be found,
    /// so an event about it never reaches somebody who may not view it.
    pub(crate) async fn at_service(&self, place: &mut Place, id: ServiceId) {
        place.visible_to.push(EntityRef::new(EntityKind::Service, id));

        if let Some(s) = found("service", self.services.get_service(id).await).flatten() {
            self.name_service(place, &s).await;
        }
    }

    async fn name_service(&self, place: &mut Place, s: &Service) {
        place.service = Some(NamedRef::new(s.id, s.name.clone()));
        place.environment = self.environment(s.environment_id).await;
    }

    pub(crate) async fn at_environment(&self, place: &mut Place, id: EnvironmentId) {
        place.visible_to.push(EntityRef::new(EntityKind::Environment, id));
        place.environment = self.environment(id).await;
    }

    /// Adds the stack, with its environment as the condition; a stack that
    /// cannot be found is for platform administrators only.
    pub(crate) async fn at_stack(&self, place: &mut Place, id: StackId) {
        match found("stack", self.stacks.get_stack(id).await).flatten() {
            Some(s) => self.name_stack(place, &s).await,
            None => place.visible_to.push(EntityRef::platform()),
        }
    }

    async fn name_stack(&self, place: &mut Place, s: &Stack) {
        place.stack = Some(NamedRef::new(s.id, s.name.clone()));
        self.at_environment(place, s.environment_id).await;
    }

    pub(crate) async fn at_node(&self, place: &mut Place, id: ServerId) {
        place.node = self.node(id).await;
    }

    /// Adds `resource` as a condition and names it.
    pub(crate) async fn at(&self, place: &mut Place, resource: &EntityRef) {
        match resource.kind {
            EntityKind::Service => match resource.id.parse() {
                Ok(id) => self.at_service(place, id).await,
                Err(_) => place.visible_to.push(resource.clone()),
            },
            EntityKind::Environment => match resource.id.parse() {
                Ok(id) => self.at_environment(place, id).await,
                Err(_) => place.visible_to.push(resource.clone()),
            },
            EntityKind::Server => {
                place.visible_to.push(resource.clone());

                if let Ok(id) = resource.id.parse() {
                    self.at_node(place, id).await;
                }
            }
            _ => place.visible_to.push(resource.clone()),
        }
    }

    /// The container's owner by its label, `<environment>/<name>`: only one
    /// that runs on `server` counts, since a node can claim any label.
    /// Returns whether there is one.
    pub(crate) async fn at_label(&self, place: &mut Place, server: ServerId, app: &str, stack: &str) -> bool {
        if let Some((env, name)) = app.split_once('/') {
            for i in found("placements", self.services.list_all_instances(None).await).into_iter().flatten() {
                if i.server_id != server {
                    continue;
                }

                let Some(s) = found("service", self.services.get_service(i.service_id).await).flatten() else {
                    continue;
                };

                if s.name == name && self.environment(s.environment_id).await.is_some_and(|e| e.name == env) {
                    self.at_service(place, s.id).await;
                    return true;
                }
            }
        }

        if let Some((env, name)) = stack.split_once('/') {
            for s in found("stacks", self.stacks.list_stacks(None).await).into_iter().flatten() {
                if s.name == name && self.environment(s.environment_id).await.is_some_and(|e| e.name == env) {
                    self.name_stack(place, &s).await;
                    return true;
                }
            }
        }

        false
    }

    /// The service adopted from the container named `container` on `server`.
    pub(crate) async fn at_adopted(&self, place: &mut Place, server: ServerId, container: &str) -> bool {
        for i in found("placements", self.services.list_all_instances(None).await).into_iter().flatten() {
            if i.server_id != server {
                continue;
            }

            let Some(s) = found("service", self.services.get_service(i.service_id).await).flatten() else { continue };

            if s.adopted_from.as_deref() == Some(container) {
                self.at_service(place, s.id).await;
                return true;
            }
        }

        false
    }
}
