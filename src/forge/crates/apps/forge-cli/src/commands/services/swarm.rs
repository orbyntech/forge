//! `forge services swarm`: a service deployed as a Docker Swarm service.

use clap::{Args, Subcommand};
use serde::Serialize;

use crate::Global;
use crate::error::{CliError, Result};
use crate::support::lookup::enc;
use crate::support::{DeletePrompt, confirm, confirm_delete};
use crate::{connect, target};

use crate::support::container::{WaitFlags, job_or_wait, show};

#[derive(Args, Debug, Clone)]
pub struct ServiceRef {
    /// Service id or name.
    pub service: String,
    /// The service's environment (id or name), when the name is ambiguous.
    #[arg(long)]
    pub environment: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum ServiceSwarmCmd {
    /// The Swarm service: settings, tasks, HA report.
    Status {
        #[command(flatten)]
        svc: ServiceRef,
    },
    /// Apply the current spec to the swarm (skipped when unchanged).
    Deploy {
        #[command(flatten)]
        svc: ServiceRef,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Set the replica count (0 to 1000).
    Scale {
        #[command(flatten)]
        svc: ServiceRef,
        replicas: u32,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Restart every task, one batch at a time.
    Restart {
        #[command(flatten)]
        svc: ServiceRef,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Go back to the previous release.
    Rollback {
        #[command(flatten)]
        svc: ServiceRef,
        #[arg(long)]
        yes: bool,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Remove the Swarm service (the Forge service stays).
    Remove {
        #[command(flatten)]
        svc: ServiceRef,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// The last lines of the service's logs.
    Logs {
        #[command(flatten)]
        svc: ServiceRef,
        #[arg(long, default_value_t = 200)]
        tail: u32,
    },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ServiceAction {
    Deploy,
    Scale { replicas: u32 },
    Restart,
    Rollback,
    Remove,
}

pub async fn service_swarm(g: &Global, cmd: ServiceSwarmCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    let svc = match &cmd {
        ServiceSwarmCmd::Status { svc }
        | ServiceSwarmCmd::Deploy { svc, .. }
        | ServiceSwarmCmd::Scale { svc, .. }
        | ServiceSwarmCmd::Restart { svc, .. }
        | ServiceSwarmCmd::Rollback { svc, .. }
        | ServiceSwarmCmd::Remove { svc, .. }
        | ServiceSwarmCmd::Logs { svc, .. } => svc.clone(),
    };

    let app = crate::support::resolve::resolve_app(&mut api, &svc.service, svc.environment.as_deref()).await?;
    let path = format!("/api/v1/services/{}/swarm", enc(app["id"].as_str().unwrap_or_default()));

    let (action, wait) = match cmd {
        ServiceSwarmCmd::Status { .. } => return show(g, &api.get(&path).await?, None),
        ServiceSwarmCmd::Logs { tail, .. } => {
            let v = api.get(&format!("{path}/logs?tail={tail}")).await?;

            if g.output.is_machine() {
                return show(g, &v, None);
            }

            match v["logs"].as_str() {
                Some(text) => crate::outp!("{text}"),
                None => return show(g, &v, None),
            }

            return Ok(());
        }
        ServiceSwarmCmd::Deploy { wait, .. } => (ServiceAction::Deploy, wait),
        ServiceSwarmCmd::Scale { replicas, wait, .. } => (ServiceAction::Scale { replicas }, wait),
        ServiceSwarmCmd::Restart { wait, .. } => (ServiceAction::Restart, wait),
        ServiceSwarmCmd::Rollback { yes, wait, .. } => {
            confirm(g, yes, &format!("Roll {} back to its previous release?", svc.service))?;
            (ServiceAction::Rollback, wait)
        }
        ServiceSwarmCmd::Remove { yes, wait, .. } => {
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Remove the Swarm service of {}?", svc.service),
                    expected: &svc.service,
                    yes,
                },
            )?;
            (ServiceAction::Remove, wait)
        }
    };

    let body = serde_json::to_value(&action).map_err(|e| CliError::usage(e.to_string()))?;
    let v = api.post(&path, &body).await?;

    job_or_wait(g, &mut api, v, wait).await
}
