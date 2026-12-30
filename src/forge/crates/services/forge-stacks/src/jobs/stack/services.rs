//! The Forge services registered from a stack's compose services.

use std::collections::BTreeSet;

use forge_core::model::{Service, ServiceInstance};
use forge_core::stacks::Stack;
use forge_core::{ServerId, ServiceId};
use forge_jobs::{StepContext, StepError};
use serde_json::{Value, json};

use super::{Payload, StackJob, retry};

impl StackJob {
    /// Services registered from this stack, by service name.
    pub(super) async fn registered(&self, stack: &Stack) -> Result<Vec<Service>, StepError> {
        Ok(self
            .apps
            .list_services(Some(stack.environment_id))
            .await
            .map_err(retry)?
            .into_iter()
            .filter(|a| {
                a.runtime == forge_core::model::ServiceRuntime::ComposeService && a.spec["stack_id"] == json!(stack.id)
            })
            .collect())
    }

    /// Registers each service of this node as a service (runtime
    /// `compose-service`) placed on the node.
    pub(super) async fn register(
        &self,
        stack: &Stack,
        p: &Payload,
        services: &[String],
        state: &Value,
        ctx: &StepContext,
    ) -> Result<(), StepError> {
        let now = self.clock.now();
        let existing = self.registered(stack).await?;

        for svc in services {
            let reported = service_state(state, svc);
            let spec = json!({
                "stack": stack.name,
                "stack_id": stack.id,
                "service": svc,
                "image": reported.as_ref().and_then(|r| r["image"].as_str()),
                "ports": reported.as_ref().map(|r| r["ports"].clone()).unwrap_or(json!([])),
            });

            let app = match existing.iter().find(|a| a.spec["service"] == json!(svc)) {
                Some(a) => {
                    let mut a = a.clone();
                    a.spec = spec;
                    a.updated_at = now;
                    a
                }
                None => Service {
                    id: ServiceId::new(),
                    workspace_id: stack.workspace_id,
                    environment_id: stack.environment_id,
                    name: format!("{}-{svc}", stack.name),
                    runtime: forge_core::model::ServiceRuntime::ComposeService,
                    spec,
                    env: Vec::new(),
                    created_by: ctx.job.principal.clone(),
                    created_at: now,
                    updated_at: now,
                    version: 0,
                    source: String::new(),
                    secrets_changed_at: None,
                    adopted_from: None,
                    adopted_id: None,
                },
            };

            self.apps.put_service(&app).await.map_err(retry)?;
            self.apps
                .put_instance(&ServiceInstance {
                    service_id: app.id,
                    server_id: p.server_id,
                    role: forge_core::model::InstanceRole::Active,
                    status: forge_core::model::InstanceStatus::Deployed,
                    state: reported.as_ref().and_then(|r| r["state"].as_str()).map(str::to_owned),
                    last_job_id: Some(ctx.job.id),
                    last_error: None,
                    updated_at: now,
                    desired: forge_core::model::InstanceDesired::Running,
                    deployed_release: None,
                    exit_code: None,
                })
                .await
                .map_err(retry)?;
        }

        // Services no longer in this node's part leave it.
        let keep: BTreeSet<&String> = services.iter().collect();

        for a in existing {
            let svc = a.spec["service"].as_str().unwrap_or_default().to_owned();
            if !keep.contains(&svc) {
                self.remove_instance(&a, p.server_id).await?;
            }
        }

        Ok(())
    }

    /// Records the state `ps` reported, as an agent's push does (D-352).
    pub(super) async fn sync_states(&self, stack: &Stack, p: &Payload, state: &Value) -> Result<(), StepError> {
        let services = self.registered(stack).await?;
        let mine: Vec<&Service> = services.iter().collect();
        let rows = state.as_array().map_or(&[][..], Vec::as_slice);
        let seen = crate::stack_states::copies(self.stacks.as_ref(), stack, &mine, rows).await.map_err(retry)?;

        crate::stack_states::record(self.apps.as_ref(), self.clock.as_ref(), p.server_id, &seen).await.map_err(retry)
    }

    async fn remove_instance(&self, a: &Service, server: ServerId) -> Result<(), StepError> {
        self.apps.delete_instance(a.id, server).await.map_err(retry)?;

        if self.apps.list_instances(a.id).await.map_err(retry)?.is_empty() {
            self.apps.delete_service(a.id).await.map_err(retry)?;
        }

        Ok(())
    }

    pub(super) async fn deregister(&self, p: &Payload) -> Result<(), StepError> {
        let Some(stack) = self.stacks.get_stack(p.stack_id).await.map_err(retry)? else { return Ok(()) };

        for a in self.registered(&stack).await? {
            self.remove_instance(&a, p.server_id).await?;
        }

        Ok(())
    }
}

/// The reported `ps` entry of one service.
pub(super) fn service_state(state: &Value, service: &str) -> Option<Value> {
    state.as_array()?.iter().find(|s| s["service"] == service).cloned()
}
