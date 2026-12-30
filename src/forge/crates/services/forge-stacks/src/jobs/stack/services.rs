//! The Forge services registered from a stack's compose services.

use std::collections::BTreeSet;

use forge_core::model::{InstanceDesired, InstanceRole, InstanceStatus, Service, ServiceInstance, ServiceRuntime};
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
            .filter(|a| a.runtime == ServiceRuntime::ComposeService && a.spec["stack_id"] == json!(stack.id))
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
        let existing = self.registered(stack).await?;

        for svc in services {
            let known = existing.iter().find(|a| a.spec["service"] == json!(svc));
            let reported = service_state(state, svc);
            let app = self.entry(stack, svc, known, reported.as_ref(), ctx);
            self.apps.put_service(&app).await.map_err(retry)?;
            let placed = self.placed(app.id, p, InstanceStatus::Deployed, reported.as_ref(), ctx);
            self.apps.put_instance(&placed).await.map_err(retry)?;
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

    /// After a failed deploy: registers those of `planned` that have a
    /// container and are not registered on this node yet, as `failed`.
    pub(super) async fn register_running(
        &self,
        stack: &Stack,
        p: &Payload,
        planned: &[String],
        state: &Value,
        ctx: &StepContext,
        error: &str,
    ) -> Result<(), StepError> {
        let existing = self.registered(stack).await?;

        for svc in planned {
            let Some(reported) = service_state(state, svc) else { continue };
            let known = existing.iter().find(|a| a.spec["service"] == svc.as_str());

            let id = match known {
                Some(a) => {
                    let placed = self.apps.list_instances(a.id).await.map_err(retry)?;

                    if placed.iter().any(|i| i.server_id == p.server_id) {
                        continue;
                    }

                    a.id
                }
                None => {
                    let app = self.entry(stack, svc, None, Some(&reported), ctx);
                    self.apps.put_service(&app).await.map_err(retry)?;
                    app.id
                }
            };

            let mut placed = self.placed(id, p, InstanceStatus::Failed, Some(&reported), ctx);
            placed.last_error = Some(error.to_owned());
            self.apps.put_instance(&placed).await.map_err(retry)?;
        }

        Ok(())
    }

    /// The service for compose service `svc`: `known`, or a new one.
    fn entry(
        &self,
        stack: &Stack,
        svc: &str,
        known: Option<&Service>,
        reported: Option<&Value>,
        ctx: &StepContext,
    ) -> Service {
        let now = self.clock.now();
        let spec = json!({
            "stack": stack.name,
            "stack_id": stack.id,
            "service": svc,
            "image": reported.and_then(|r| r["image"].as_str()),
            "ports": reported.map_or(json!([]), |r| r["ports"].clone()),
        });

        if let Some(a) = known {
            return Service { spec, updated_at: now, ..a.clone() };
        }

        Service {
            id: ServiceId::new(),
            workspace_id: stack.workspace_id,
            environment_id: stack.environment_id,
            name: format!("{}-{svc}", stack.name),
            runtime: ServiceRuntime::ComposeService,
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
        }
    }

    /// The service on this job's node.
    fn placed(
        &self,
        service_id: ServiceId,
        p: &Payload,
        status: InstanceStatus,
        reported: Option<&Value>,
        ctx: &StepContext,
    ) -> ServiceInstance {
        let now = self.clock.now();

        ServiceInstance {
            service_id,
            server_id: p.server_id,
            role: InstanceRole::Active,
            status,
            state: reported.and_then(|r| r["state"].as_str()).map(str::to_owned),
            observed_at: reported.map(|_| now),
            last_job_id: Some(ctx.job.id),
            last_error: None,
            updated_at: now,
            desired: InstanceDesired::Running,
            deployed_release: None,
            exit_code: None,
        }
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
