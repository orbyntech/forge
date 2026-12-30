//! What stays on record of a deploy the node rejected.

use forge_catalog::stacks::{StackOp, project_name};
use forge_core::model::StackNodeStatus;
use forge_jobs::{StepContext, StepError};
use serde_json::Value;

use super::{Payload, READ_WAIT, StackJob, retry};
use crate::stacks::stack_dir;

impl StackJob {
    /// Compose may have created some containers (an image pull or a health
    /// check failed later), so the node keeps the planned service names.
    /// Logs, start/stop, refresh and down then work on what is there; the
    /// deployed revision stays as it was. What runs is registered, so alert
    /// rules see it (D-353).
    pub(super) async fn deploy_failed(&self, p: &Payload, ctx: &StepContext, error: &str) -> Result<(), StepError> {
        self.set_status(p, ctx, Some(StackNodeStatus::Failed), Some(error.to_owned())).await?;
        let planned: Vec<String> =
            ctx.state_value("services").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        let rows = self.containers(p, ctx).await?;
        let Some(mut n) = self.node(p).await? else { return Ok(()) };

        for s in &planned {
            if !n.services.contains(s) {
                n.services.push(s.clone());
            }
        }

        if let Some(rows) = &rows {
            n.state = rows.clone();
        }

        self.stacks.put_node(&n).await.map_err(retry)?;

        let (Some(rows), Some(stack)) = (rows, self.stacks.get_stack(p.stack_id).await.map_err(retry)?) else {
            return Ok(());
        };

        self.register_running(&stack, p, &planned, &rows, ctx, error).await?;

        self.sync_states(&stack, p, &rows).await
    }

    /// The stack's containers on the node now; `None` when it cannot say,
    /// which must not hide why the deploy failed.
    async fn containers(&self, p: &Payload, ctx: &StepContext) -> Result<Option<Value>, StepError> {
        let (stack, ns) = self.load(p).await?;
        let dir = stack_dir(stack.dir.as_deref(), &ns, &stack.name);
        let asked = self.send(p, ctx, &StackOp::Ps { project: project_name(&ns, &stack.name), dir });

        let answer = match &asked {
            Ok(op) => self.hub.wait(op, READ_WAIT).await,
            Err(_) => None,
        };

        let Some(answer) = answer.filter(|a| a.ok) else {
            tracing::info!(stack = %p.stack_id, server = %p.server_id, "the node did not list the containers of a failed deploy");
            return Ok(None);
        };

        let out: Option<Value> = serde_json::from_str(&answer.output).ok();

        Ok(out.and_then(|v| v.get("services").cloned()).filter(Value::is_array))
    }
}
