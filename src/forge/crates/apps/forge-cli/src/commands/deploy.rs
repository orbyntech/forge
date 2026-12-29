//! `forge deploy …`: releases and deployments of services from a
//! `forge.deploy.yaml` (#73).
//!
//! * `validate`, `plan`, `apply [--wait]` take the document (`-f FILE`, `-`
//!   for stdin);
//! * `status`, `pause`, `resume`, `abort`, `approve`, `reject` act on one
//!   deployment;
//! * `history`, `releases`, `release`, `slots`, `strategy`, `redeploy`,
//!   `rollback` act on a service.
//!
//! In CI: a service account token restricted to `deploy` on the service, then
//! `forge deploy apply -f forge.deploy.yaml --wait`. The exit status is 0 when
//! the release is live and 10 when the rollout failed, was aborted or was
//! rolled back.

mod follow;
mod notes;
pub(crate) mod rollback;
mod step_time;
mod strategy;
#[cfg(test)]
mod tests;

use std::io::Read;
use std::time::Duration;

use clap::{Args, Subcommand};
use follow::{follow, started};
use forge_api_types::deployment::{DocInput, ReleaseInput, StrategyInput};
use serde_json::{Value, json};
use step_time::step_time;

use crate::error::{CliError, Result};
use crate::out::{self, Col, Format};
use crate::support::lookup::enc;
use crate::{Global, connect, target};

#[derive(Args, Debug)]
pub struct DocArgs {
    /// The deployment document (`-` reads stdin).
    #[arg(long, short = 'f', value_name = "FILE", default_value = "forge.deploy.yaml")]
    pub file: String,
    /// Apply to this environment instead of `metadata.environment`; its
    /// `overrides` entry is merged in.
    #[arg(long, value_name = "SLUG")]
    pub environment: Option<String>,
    /// Release this image instead of the document's, for example the tag a
    /// pipeline just pushed.
    #[arg(long, value_name = "IMAGE")]
    pub image: Option<String>,
}

#[derive(Args, Debug)]
pub struct NameArgs {
    /// Go on although other services still use the container name that the
    /// first side-by-side release takes away.
    #[arg(long)]
    pub allow_name_change: bool,
}

#[derive(Args, Debug)]
pub struct WaitArgs {
    /// Follow the rollout until it ends; exit 10 unless the release went live.
    #[arg(long)]
    pub wait: bool,
    /// Longest wait with `--wait`, in minutes.
    #[arg(long, default_value_t = 60, value_name = "MINUTES")]
    pub timeout: u64,
}

#[derive(Args, Debug)]
pub struct ServiceArg {
    /// Service name or id.
    pub service: String,
    /// The environment when the name is not unique.
    #[arg(long, short = 'n')]
    pub environment: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum DeployCmd {
    /// Check a document (schema, artifact, policy) without changing anything.
    Validate(DocArgs),
    /// Show the release, nodes and steps a document would roll out, without starting.
    Plan(DocArgs),
    /// Create a release from the document and roll it out.
    Apply {
        #[command(flatten)]
        doc: DocArgs,
        #[command(flatten)]
        name: NameArgs,
        #[command(flatten)]
        wait: WaitArgs,
    },
    /// One deployment: state, steps and events.
    Status {
        /// Deployment id.
        deployment: String,
        /// Follow it until it ends.
        #[arg(long)]
        follow: bool,
    },
    /// A service's deployments, newest first.
    History {
        #[command(flatten)]
        svc: ServiceArg,
        /// Most entries.
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// A service's releases, newest first.
    Releases {
        #[command(flatten)]
        svc: ServiceArg,
        /// Most entries.
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// One release, with the document it was made from.
    Release {
        #[command(flatten)]
        svc: ServiceArg,
        /// Release number.
        number: i64,
    },
    /// The copies of a service on each node, their slot, release and traffic weight.
    Slots {
        #[command(flatten)]
        svc: ServiceArg,
    },
    /// Show or set whether Deploy, webhooks and watched tags use the release strategy.
    Strategy {
        #[command(flatten)]
        svc: ServiceArg,
        /// `on` or `off`; leave it out to show the setting.
        #[arg(value_enum)]
        set: Option<strategy::Follow>,
        /// The strategy they use from now on, instead of the last release's.
        #[arg(long = "type", value_name = "TYPE")]
        kind: Option<strategy::Kind>,
        #[command(flatten)]
        timings: strategy::Timings,
        #[command(flatten)]
        name: NameArgs,
    },
    /// Roll out an earlier release again (with its own strategy).
    Redeploy {
        #[command(flatten)]
        svc: ServiceArg,
        /// Release number.
        number: i64,
        #[command(flatten)]
        name: NameArgs,
        #[command(flatten)]
        wait: WaitArgs,
    },
    /// Go back to the release before the current one (or `--to`).
    Rollback {
        #[command(flatten)]
        svc: ServiceArg,
        /// Release number to go back to.
        #[arg(long)]
        to: Option<i64>,
        #[command(flatten)]
        name: NameArgs,
        #[command(flatten)]
        wait: WaitArgs,
    },
    /// Hold a running deployment before its next step.
    Pause {
        /// Deployment id.
        deployment: String,
    },
    /// Continue a paused deployment.
    Resume {
        /// Deployment id.
        deployment: String,
    },
    /// Stop a deployment; new copies that never took traffic are removed.
    Abort {
        /// Deployment id.
        deployment: String,
    },
    /// Let a deployment that waits for an approval go on (not your own).
    Approve {
        /// Deployment id.
        deployment: String,
    },
    /// Stop a deployment that waits for an approval (not your own).
    Reject {
        /// Deployment id.
        deployment: String,
    },
}

const DEPLOYMENT_COLS: &[Col] = &[
    ("ID", "/id"),
    ("RELEASE", "/release_number"),
    ("FROM", "/from_release"),
    ("KIND", "/kind"),
    ("STRATEGY", "/strategy"),
    ("STATE", "/state"),
    ("STEP", "/step"),
    ("ERROR", "/error"),
];
const RELEASE_COLS: &[Col] = &[
    ("NUMBER", "/number"),
    ("ARTIFACT", "/artifact_label"),
    ("CREATED", "/created_at"),
    ("DESCRIPTION", "/description"),
];
const SLOT_COLS: &[Col] = &[
    ("NODE", "/server_id"),
    ("SLOT", "/slot"),
    ("RELEASE", "/release_number"),
    ("WEIGHT", "/weight"),
    ("STATE", "/state"),
    ("PORTS", "/ports"),
];

fn read_doc(file: &str) -> Result<String> {
    let mut text = String::new();

    if file == "-" {
        std::io::stdin().read_to_string(&mut text).map_err(|e| CliError::usage(format!("stdin: {e}")))?;
    } else {
        text = std::fs::read_to_string(file).map_err(|e| CliError::usage(format!("{file}: {e}")))?;
    }

    Ok(text)
}

fn body(doc: &DocArgs, allow_name_change: bool) -> Result<Value> {
    doc_body(DocInput {
        yaml: read_doc(&doc.file)?,
        environment: doc.environment.clone(),
        image: doc.image.clone(),
        allow_name_change,
    })
}

/// The body of `POST /api/v1/deployments/validate`, `/plan` and `/deployments`.
fn doc_body(doc: DocInput) -> Result<Value> {
    Ok(serde_json::to_value(doc)?)
}

/// The body of `POST /api/v1/services/{id}/deployments` and `/rollback`.
fn release_body(release: Option<i64>, name: &NameArgs) -> Result<Value> {
    Ok(serde_json::to_value(ReleaseInput { release, allow_name_change: name.allow_name_change })?)
}

async fn service_id(api: &mut crate::api::Api, svc: &ServiceArg) -> Result<String> {
    let app = crate::support::resolve::resolve_app(api, &svc.service, svc.environment.as_deref()).await?;
    Ok(app["id"].as_str().unwrap_or_default().to_owned())
}

/// Prints a plan for people: what, where, and each step.
fn print_plan(fmt: Format, plan: &Value) {
    if fmt != Format::Table {
        out::result(fmt, plan, None);
        return;
    }

    let s = |p: &str| plan.pointer(p).and_then(Value::as_str).unwrap_or_default().to_owned();
    let new = if plan["creates_service"] == true { " (new service)" } else { "" };
    crate::outln!("Service      {}{new} in {}", s("/service"), s("/environment"));
    crate::outln!("Release      {}  {}", plan["release"], s("/artifact"));
    crate::outln!(
        "Strategy     {}{}",
        s("/strategy"),
        if plan["slotted"] == true { ", side by side" } else { ", in place" }
    );
    let list = |p: &str| {
        plan[p]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))
            .unwrap_or_default()
    };
    crate::outln!("Nodes        {}", list("nodes"));

    if !list("added_nodes").is_empty() {
        crate::outln!("Adds         {}", list("added_nodes"));
    }

    if !list("removed_nodes").is_empty() {
        crate::outln!("Removes      {}", list("removed_nodes"));
    }

    crate::outln!("Downtime     {}", if plan["downtime"] == true { "yes" } else { "no" });
    crate::outln!("\nSteps");

    for (i, step) in plan["steps"].as_array().into_iter().flatten().enumerate() {
        crate::outln!("  {:>2}. {}", i + 1, step.as_str().unwrap_or_default());
    }

    for n in plan["notes"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        crate::outln!("\nNote: {n}");
    }
}

pub async fn run(g: &Global, cmd: DeployCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        DeployCmd::Validate(doc) => {
            let v = api.post("/api/v1/deployments/validate", &body(&doc, false)?).await?;
            notes::validated(g, v);
            Ok(())
        }
        DeployCmd::Plan(doc) => {
            let v = api.post("/api/v1/deployments/plan", &body(&doc, false)?).await?;
            print_plan(g.output, &v);
            Ok(())
        }
        DeployCmd::Apply { doc, name, wait } => {
            let v = api.post("/api/v1/deployments", &body(&doc, name.allow_name_change)?).await?;
            started(g, &mut api, &v, &wait).await
        }
        DeployCmd::Status { deployment, follow: f } => {
            if f {
                return follow(g, &mut api, &deployment, Duration::from_secs(24 * 3600)).await;
            }

            let v = api.get(&format!("/api/v1/deployments/{}", enc(&deployment))).await?;

            if g.output != Format::Table {
                out::result(g.output, &v, None);
                return Ok(());
            }

            out::result(g.output, &v, Some(DEPLOYMENT_COLS));
            crate::outln!("\nSteps");
            let done = v["step"].as_i64().unwrap_or(0);

            for (i, s) in v["steps"].as_array().into_iter().flatten().enumerate() {
                let mark = if (i as i64) < done { "✓" } else { " " };
                crate::outln!("  {mark} {:>2}. {}{}", i + 1, s.as_str().unwrap_or_default(), step_time(&v, i));
            }

            crate::outln!("\nEvents");

            for e in v["events"].as_array().into_iter().flatten() {
                crate::outln!(
                    "  {} {} {}",
                    e["at"].as_i64().map_or_else(String::new, out::local_datetime),
                    e["level"].as_str().unwrap_or_default(),
                    e["message"].as_str().unwrap_or_default()
                );
            }

            Ok(())
        }
        DeployCmd::History { svc, limit } => {
            let id = service_id(&mut api, &svc).await?;
            let v = api.get(&format!("/api/v1/services/{}/deployments?limit={limit}", enc(&id))).await?;
            out::result(g.output, &v, Some(DEPLOYMENT_COLS));
            Ok(())
        }
        DeployCmd::Releases { svc, limit } => {
            let id = service_id(&mut api, &svc).await?;
            let mut v = api.get(&format!("/api/v1/services/{}/releases?limit={limit}", enc(&id))).await?;

            for r in v.as_array_mut().into_iter().flatten() {
                r["artifact_label"] = json!(artifact_label(&r["artifact"]));
            }

            out::result(g.output, &v, Some(RELEASE_COLS));
            Ok(())
        }
        DeployCmd::Release { svc, number } => {
            let id = service_id(&mut api, &svc).await?;
            let v = api.get(&format!("/api/v1/services/{}/releases/{number}", enc(&id))).await?;

            if g.output == Format::Table {
                crate::outln!("Release {} — {}", v["number"], artifact_label(&v["artifact"]));

                if let Some(src) = v["source"].as_str() {
                    crate::outln!("\n{src}");
                }

                return Ok(());
            }

            out::result(g.output, &v, None);
            Ok(())
        }
        DeployCmd::Slots { svc } => {
            let id = service_id(&mut api, &svc).await?;
            let v = api.get(&format!("/api/v1/services/{}/slots", enc(&id))).await?;

            if g.output == Format::Table {
                crate::outln!("Current release {}", v["current_release"]);
                out::result(g.output, &v["slots"], Some(SLOT_COLS));

                return Ok(());
            }

            out::result(g.output, &v, None);
            Ok(())
        }
        DeployCmd::Strategy { svc, set, kind, timings, name } => {
            let change = StrategyInput {
                follow: set.map(|f| f == strategy::Follow::On),
                strategy: kind.map(Into::into),
                startup_timeout_secs: timings.startup_timeout,
                stabilization_secs: timings.stabilization,
                drain_secs: timings.drain,
                allow_name_change: name.allow_name_change,
            };

            strategy::run(g, &mut api, &svc, &change).await
        }
        DeployCmd::Redeploy { svc, number, name, wait } => {
            let id = service_id(&mut api, &svc).await?;
            let v = api
                .post(&format!("/api/v1/services/{}/deployments", enc(&id)), &release_body(Some(number), &name)?)
                .await?;
            started(g, &mut api, &v, &wait).await
        }
        DeployCmd::Rollback { svc, to, name, wait } => {
            let id = service_id(&mut api, &svc).await?;
            let v = api.post(&format!("/api/v1/services/{}/rollback", enc(&id)), &release_body(to, &name)?).await?;
            started(g, &mut api, &v, &wait).await
        }
        DeployCmd::Pause { deployment } => request(g, &mut api, &deployment, "pause").await,
        DeployCmd::Resume { deployment } => request(g, &mut api, &deployment, "resume").await,
        DeployCmd::Abort { deployment } => request(g, &mut api, &deployment, "abort").await,
        DeployCmd::Approve { deployment } => request(g, &mut api, &deployment, "approve").await,
        DeployCmd::Reject { deployment } => request(g, &mut api, &deployment, "reject").await,
    }
}

async fn request(g: &Global, api: &mut crate::api::Api, id: &str, what: &str) -> Result<()> {
    let v = api.post(&format!("/api/v1/deployments/{}/{what}", enc(id)), &json!({})).await?;
    out::result(g.output, &v, Some(DEPLOYMENT_COLS));

    Ok(())
}

/// One line for an artifact: image (with a short digest), git commit or archive.
fn artifact_label(a: &Value) -> String {
    let s = |k: &str| a[k].as_str().unwrap_or_default();
    match s("kind") {
        "image" => match a["digest"].as_str() {
            Some(d) => format!("{}@{}", s("image"), &d[..d.len().min(19)]),
            None => s("image").to_owned(),
        },
        "git" => format!("{}#{}", s("repo"), &s("commit")[..s("commit").len().min(12)]),
        "archive" => s("url").to_owned(),
        _ => String::new(),
    }
}
