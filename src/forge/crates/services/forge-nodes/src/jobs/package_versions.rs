//! `package.versions`: lists the versions of one package a node could
//! install, for every channel of the catalog. It reads the node's
//! repositories and the vendor's; the node is not changed.
//!
//! Steps: `dispatch` (signed `PackageAction`) → `await_result`, which stores
//! the lists. A failure is stored next to the last good list.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use forge_catalog::versions::NodeAvailable;
use forge_core::package_versions::{ListState, NodeBuilds, PackageVersionRepository};
use forge_core::{Action, Clock, ServerId};
use forge_jobs::{JobHandler, StepContext, StepError};
use forge_proto::messages::PackageAction;
use forge_proto::{Command, CommandSigner};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Job kind of reading a package's versions on a node.
pub const KIND: &str = "package.versions";

const COMMAND_TTL: Duration = Duration::from_secs(120);
/// Slow mirrors take minutes; the lists wait for no one.
const RESULT_WAIT: Duration = Duration::from_secs(15 * 60);
const OPERATION: &str = "operation_id";

/// What the job lists, and where.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payload {
    pub server_id: ServerId,
    pub package: String,
}

#[derive(Debug)]
pub struct PackageVersionsJob {
    pub hub: Arc<dyn forge_core::node_commands::NodeCommands>,
    pub signer: Arc<CommandSigner>,
    pub versions: Arc<dyn PackageVersionRepository>,
    pub clock: Arc<dyn Clock>,
}

fn payload(ctx: &StepContext) -> Result<(Payload, &'static forge_catalog::Package), StepError> {
    let p: Payload =
        serde_json::from_value(ctx.job.payload.clone()).map_err(|e| StepError::Fatal(format!("bad payload: {e}")))?;
    let pkg =
        forge_catalog::find(&p.package).ok_or_else(|| StepError::Fatal(format!("unknown package `{}`", p.package)))?;

    Ok((p, pkg))
}

impl PackageVersionsJob {
    fn dispatch(&self, ctx: &mut StepContext) -> Result<String, StepError> {
        let (p, pkg) = payload(ctx)?;
        let command = Command::PackageAction(PackageAction {
            package: p.package,
            version: pkg.versions[0].to_owned(),
            action: forge_catalog::AVAILABLE.to_owned(),
            params: BTreeMap::new(),
        });
        let (body, signed) = self.signer.issue(
            &p.server_id.to_string(),
            &ctx.job.principal.to_string(),
            command,
            self.clock.now(),
            COMMAND_TTL,
        );
        self.hub
            .enqueue(p.server_id, &body.operation_id, signed.into())
            .map_err(|e| StepError::Retryable(e.to_string()))?;
        ctx.set_state(OPERATION, Value::from(body.operation_id.clone()));

        Ok(body.operation_id)
    }

    async fn await_result(&self, ctx: &mut StepContext) -> Result<(), StepError> {
        let (p, pkg) = payload(ctx)?;
        let known = ctx.state_value(OPERATION).and_then(Value::as_str).map(str::to_owned);

        // After a control-plane restart the waiter is gone; ask again.
        let op = match known {
            Some(op) if self.hub.is_tracked(&op) => op,
            _ => self.dispatch(ctx)?,
        };

        let answer = match self.hub.wait(&op, RESULT_WAIT).await {
            None => Err("the node did not answer in time".to_owned()),
            Some(r) if !r.ok => Err(failure(&r.error)),
            Some(r) => serde_json::from_str::<Value>(&r.output)
                .ok()
                .and_then(|out| NodeAvailable::parse(out.get("state")?.as_str()?))
                .ok_or_else(|| "the node did not report a version list".to_owned()),
        };

        self.record(&p, pkg, answer.as_ref()).await.map_err(|e| StepError::Retryable(e.to_string()))?;

        answer.map(|_| ()).map_err(StepError::Fatal)
    }

    /// Stores the lists of every channel. Not atomic: each channel's list is
    /// whole on its own, and a retry writes them all again.
    async fn record(
        &self,
        p: &Payload,
        pkg: &forge_catalog::Package,
        answer: Result<&NodeAvailable, &String>,
    ) -> forge_core::DomainResult<()> {
        let now = self.clock.now();
        let known = self.versions.node_builds(Some(pkg.id)).await?;

        for channel in pkg.versions {
            let old = known.iter().find(|l| l.server_id == p.server_id && l.channel == *channel);

            let (builds, state) = match answer {
                Ok(a) => (a.channels.get(*channel).cloned().unwrap_or_else(Vec::new), ListState::good(now)),
                Err(why) => (
                    old.map_or_else(Vec::new, |l| l.builds.clone()),
                    old.map_or_else(ListState::default, |l| l.state.clone()).failed(now, why.clone()),
                ),
            };

            self.versions
                .put_node_builds(&NodeBuilds {
                    server_id: p.server_id,
                    package: pkg.id.to_owned(),
                    channel: (*channel).to_owned(),
                    builds,
                    state,
                    requested_by: old.and_then(|l| l.requested_by.clone()),
                })
                .await?;
        }

        Ok(())
    }
}

/// The last line of a failed recipe says why; an old agent has no `output`.
fn failure(error: &str) -> String {
    let doc: Value = serde_json::from_str(error).unwrap_or(Value::Null);
    let last = doc["output"].as_str().and_then(|o| o.lines().rev().find(|l| !l.trim().is_empty()));
    let why = last.or_else(|| doc["error"].as_str()).unwrap_or(error);

    why.chars().take(300).collect()
}

#[async_trait]
impl JobHandler for PackageVersionsJob {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn steps(&self) -> &'static [&'static str] {
        &["dispatch", "await_result"]
    }

    fn required_action(&self, _payload: &Value) -> Action {
        Action::ServerManage
    }

    async fn run_step(&self, index: usize, ctx: &mut StepContext) -> Result<(), StepError> {
        match index {
            0 => self.dispatch(ctx).map(|_| ()),
            _ => self.await_result(ctx).await,
        }
    }
}
