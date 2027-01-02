//! Environments of a cluster: reading one, changing its name and protection, and
//! listing its services for a redeploy. The handlers authorize and audit
//! around these calls; promoting and redeploying run through the workloads
//! area, which still lives in `forge-server`.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use forge_core::model::{Environment, Service};
use forge_core::ports::{ProjectRepository, ServiceRepository, TenancyRepository};
use forge_core::{DomainError, DomainResult, EnvironmentId, ProjectId};
use serde::Serialize;

/// The fields of an environment to change; `None` leaves one alone. The
/// name is already validated.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvironmentEdit {
    pub name: Option<String>,
    pub protected: Option<bool>,
}

/// A rename, as audited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NameChange {
    pub from: String,
    pub to: String,
}

/// What an update changed, as audited: only the fields that changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct EnvironmentChanges {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<NameChange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protected: Option<bool>,
}

/// An update that failed, with what it had already saved (a rename before
/// a failed flag write), so the caller can record that part.
#[derive(Debug)]
pub struct UpdateFailure {
    pub applied: EnvironmentChanges,
    pub error: DomainError,
}

impl EnvironmentChanges {
    /// Nothing changed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// An environment and its services.
#[derive(Debug, Clone)]
pub struct EnvironmentServices {
    pub environment: Environment,
    pub services: Vec<Service>,
}

/// Where a service sits, in names. Whoever may view a service may know them;
/// they give no access to the environment or the project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PlaceNames {
    pub environment_name: Option<String>,
    /// `None` for an environment without a project.
    pub project_name: Option<String>,
}

/// The names of a set of environments.
#[derive(Debug, Clone, Default)]
pub struct PlaceIndex(HashMap<EnvironmentId, PlaceNames>);

impl PlaceIndex {
    /// The names of `environment` and its project; both `None` when it was
    /// deleted meanwhile.
    #[must_use]
    pub fn of(&self, environment: EnvironmentId) -> PlaceNames {
        match self.0.get(&environment) {
            Some(names) => names.clone(),
            None => PlaceNames { environment_name: None, project_name: None },
        }
    }
}

/// The environment use cases, over the ports they need.
#[derive(Debug, Clone)]
pub struct Environments {
    pub tenancy: Arc<dyn TenancyRepository>,
    pub projects: Arc<dyn ProjectRepository>,
    pub services: Arc<dyn ServiceRepository>,
}

impl Environments {
    /// One environment; `NotFound` when there is none.
    pub async fn get(&self, id: EnvironmentId) -> DomainResult<Environment> {
        self.tenancy.get_environment(id).await
    }

    /// Applies `edit` to `env` (as read with [`Environments::get`]) and
    /// returns the environment as saved with what changed. The rename and
    /// the `protected` flag are two writes, not one transaction (compensated by
    /// reporting): a failed flag write after a rename leaves the new name,
    /// which a retry keeps, and the failure carries the rename in
    /// `applied`. `Conflict` when the cluster already has an environment
    /// with the new name.
    pub async fn update(
        &self,
        mut env: Environment,
        edit: EnvironmentEdit,
    ) -> Result<(Environment, EnvironmentChanges), UpdateFailure> {
        let mut changes = EnvironmentChanges::default();

        if let Some(name) = edit.name.filter(|n| *n != env.name) {
            if let Err(error) = self.tenancy.rename_environment(env.id, &name).await {
                return Err(UpdateFailure { applied: changes, error });
            }

            changes.name = Some(NameChange { from: std::mem::replace(&mut env.name, name.clone()), to: name });
        }

        if let Some(protected) = edit.protected.filter(|p| *p != env.protected) {
            env.protected = protected;

            if let Err(error) = self.tenancy.save_environment_flags(&env).await {
                return Err(UpdateFailure { applied: changes, error });
            }

            changes.protected = Some(protected);
        }

        Ok((env, changes))
    }

    /// The names of the environments `services` run in and of their projects.
    /// The caller has checked that they may be told about these services.
    pub async fn place_names(&self, services: impl IntoIterator<Item = &Service>) -> DomainResult<PlaceIndex> {
        let (asked, workspaces): (BTreeSet<EnvironmentId>, BTreeSet<_>) =
            services.into_iter().map(|s| (s.environment_id, s.workspace_id)).unzip();
        let mut names = HashMap::new();

        for ws in workspaces {
            let projects: HashMap<ProjectId, String> =
                self.projects.list_projects(ws).await?.into_iter().map(|p| (p.id, p.name)).collect();

            for env in self.tenancy.list_environments(ws, None).await? {
                if asked.contains(&env.id) {
                    let project_name = env.project_id.and_then(|p| projects.get(&p).cloned());
                    names.insert(env.id, PlaceNames { environment_name: Some(env.name), project_name });
                }
            }
        }

        Ok(PlaceIndex(names))
    }

    /// The environment and every service in it.
    pub async fn with_services(&self, id: EnvironmentId) -> DomainResult<EnvironmentServices> {
        let environment = self.tenancy.get_environment(id).await?;
        let services = self.services.list_services(Some(id)).await?;

        Ok(EnvironmentServices { environment, services })
    }
}
