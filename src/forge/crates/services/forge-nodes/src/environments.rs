//! Environments of a cluster: reading one, changing its name and flags, and
//! listing its services for a redeploy. The handlers authorize and audit
//! around these calls; promoting and redeploying run through the workloads
//! area, which still lives in `forge-server`.

use std::sync::Arc;

use forge_core::model::{Environment, Service};
use forge_core::ports::{ServiceRepository, TenancyRepository};
use forge_core::{DomainError, DomainResult, EnvironmentId};
use serde::Serialize;

/// The fields of an environment to change; `None` leaves one alone. The
/// name is already validated.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvironmentEdit {
    pub name: Option<String>,
    pub protected: Option<bool>,
    pub auto_deploy: Option<bool>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_deploy: Option<bool>,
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

/// The environment use cases, over the ports they need.
#[derive(Debug, Clone)]
pub struct Environments {
    pub tenancy: Arc<dyn TenancyRepository>,
    pub services: Arc<dyn ServiceRepository>,
}

impl Environments {
    /// One environment; `NotFound` when there is none.
    pub async fn get(&self, id: EnvironmentId) -> DomainResult<Environment> {
        self.tenancy.get_environment(id).await
    }

    /// Applies `edit` to `env` (as read with [`Environments::get`]) and
    /// returns the environment as saved with what changed. The rename and
    /// the flags are two writes, not one transaction (compensated by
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

        let flags = (edit.protected.unwrap_or(env.protected), edit.auto_deploy.unwrap_or(env.auto_deploy));

        if flags != (env.protected, env.auto_deploy) {
            let before = (env.protected, env.auto_deploy);
            (env.protected, env.auto_deploy) = flags;

            if let Err(error) = self.tenancy.save_environment_flags(&env).await {
                return Err(UpdateFailure { applied: changes, error });
            }

            changes.protected = (flags.0 != before.0).then_some(flags.0);
            changes.auto_deploy = (flags.1 != before.1).then_some(flags.1);
        }

        Ok((env, changes))
    }

    /// The environment and every service in it.
    pub async fn with_services(&self, id: EnvironmentId) -> DomainResult<EnvironmentServices> {
        let environment = self.tenancy.get_environment(id).await?;
        let services = self.services.list_services(Some(id)).await?;

        Ok(EnvironmentServices { environment, services })
    }
}
