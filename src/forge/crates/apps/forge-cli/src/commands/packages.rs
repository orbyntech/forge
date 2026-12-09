//! `forge packages`.

use clap::Subcommand;
use forge_api_types::package::{ActionRequest, PolicyRequest, UpdateRequest};
use reqwest::Method;
use serde_json::{Value, json};

use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};
use crate::support::confirm;
use crate::{Global, connect, target};

use crate::support::input::*;
use crate::support::lookup::*;

#[derive(Subcommand, Debug)]
pub enum PackagesCmd {
    /// The App Store catalog.
    Catalog {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Installed packages on nodes.
    #[command(visible_alias = "list")]
    Installed {
        /// Only this node's installations (id, hostname or display name).
        #[arg(long)]
        node: Option<String>,
        /// Only this package (catalog id, such as `postgres`).
        #[arg(long)]
        package: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Install a package from a JSON spec (`--file install.json`).
    Install {
        #[arg(long)]
        file: String,
    },
    /// Updates available for installed packages.
    Updates {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Check nodes for package updates now.
    Check,
    /// Update one installation to its candidate build (`forge packages updates`).
    Update {
        installation: String,
        /// The build to install (default: the candidate the node reported).
        #[arg(long)]
        build: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Set an installation's update policy: notify or auto_patch.
    Policy {
        installation: String,
        policy: String,
        #[arg(long)]
        yes: bool,
    },
    /// Run an action on an installation: start, stop, restart, uninstall, …
    Action {
        installation: String,
        action: String,
        #[arg(long)]
        yes: bool,
    },
    /// Upstream release lines and end-of-life dates.
    Releases,
}

/// `forge packages installed`. `STATUS` is the lifecycle (`installed`,
/// `failed`, `installing`, ...); `STATE` is the service state the last job
/// reported (`running`, `stopped`; `-` until a job reports one).
pub(crate) const INSTALLED_COLS: &[Col] = &[
    ("ID", "/id"),
    ("PACKAGE", "/package"),
    ("NODE", "/node"),
    ("VERSION", "/version"),
    ("STATUS", "/status"),
    ("STATE", "/state"),
    ("POLICY", "/update_policy"),
];

pub async fn packages(g: &Global, cmd: PackagesCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        PackagesCmd::Catalog { paging } => {
            let v = api.get("/api/v1/catalog").await?;
            out::list_value(
                g.output,
                v,
                "/packages",
                Some(&[
                    ("ID", "/id"),
                    ("NAME", "/name"),
                    ("CATEGORY", "/category"),
                    ("KIND", "/kind"),
                    ("OS", "/os"),
                    ("SUMMARY", "/summary"),
                ]),
                paging,
            );
            Ok(())
        }
        PackagesCmd::Installed { node, package, paging } => {
            let path = match &node {
                Some(n) => format!("/api/v1/installations?server_id={}", node_id(&mut api, n).await?),
                None => "/api/v1/installations".to_owned(),
            };

            let mut rows = crate::support::rows_of(api.get(&path).await?);

            if let Some(p) = &package {
                rows.retain(|r| r["package"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(p)));
            }

            add_node_names(&mut api, &mut rows, "server_id").await;
            out::list(g.output, rows, Some(INSTALLED_COLS), paging.into(), out::Total::Rows);
            Ok(())
        }
        PackagesCmd::Install { file } => {
            let body = file_body(&mut api, "POST", "/api/v1/packages/install", &file).await?;
            show(g, &api.post("/api/v1/packages/install", &body).await?, None)
        }
        PackagesCmd::Updates { paging } => {
            let v = api.get("/api/v1/package-updates").await?;
            out::list_value(
                g.output,
                v,
                "",
                Some(&[
                    ("INSTALLATION", "/installation_id"),
                    ("PACKAGE", "/package"),
                    ("INSTALLED", "/installed"),
                    ("CANDIDATE", "/candidate"),
                    ("STATE", "/state"),
                ]),
                paging,
            );
            Ok(())
        }
        PackagesCmd::Check => show(g, &api.post("/api/v1/package-updates/check", &json!({})).await?, None),
        PackagesCmd::Update { installation, build, yes } => {
            // The server installs exactly the build the node reported as the
            // candidate (`forge packages updates`), unless --build names one.
            let build = match build {
                Some(b) => b,
                None => {
                    let ups = api.get("/api/v1/package-updates").await?;
                    ups.as_array()
                        .into_iter()
                        .flatten()
                        .find(|u| u["installation_id"].as_str() == Some(installation.as_str()))
                        .and_then(|u| u["candidate"].as_str().filter(|c| !c.is_empty()).map(str::to_owned))
                        .ok_or_else(|| {
                            CliError::new(
                                Exit::NotFound,
                                format!("no update candidate for installation {installation}: run `forge packages check` first"),
                            )
                            .with_code("no_candidate")
                        })?
                }
            };

            confirm(g, yes, &format!("Update installation {installation} to {build}?"))?;
            let v =
                api.post(&format!("/api/v1/installations/{}/update", enc(&installation)), &update_body(build)?).await?;
            show(g, &v, None)
        }
        PackagesCmd::Policy { installation, policy, yes } => {
            confirm(g, yes, &format!("Set the update policy of installation {installation} to {policy}?"))?;
            show(
                g,
                &api.call(
                    Method::PUT,
                    &format!("/api/v1/installations/{}/policy", enc(&installation)),
                    Some(&policy_body(policy)?),
                )
                .await?,
                None,
            )
        }
        PackagesCmd::Action { installation, action, yes } => {
            confirm(g, yes, &format!("Run `{action}` on installation {installation}?"))?;
            let v = api
                .post(&format!("/api/v1/installations/{}/actions", enc(&installation)), &action_body(action)?)
                .await?;
            show(g, &v, None)
        }
        PackagesCmd::Releases => {
            let v = api.get("/api/v1/package-releases").await?;
            show(
                g,
                &v,
                Some(&[
                    ("PRODUCT", "/product"),
                    ("LINE", "/line"),
                    ("LATEST", "/latest"),
                    ("LTS", "/lts"),
                    ("EOL", "/eol"),
                ]),
            )
        }
    }
}

/// The body of `POST /api/v1/installations/{id}/update`.
pub(super) fn update_body(build: String) -> Result<Value> {
    Ok(serde_json::to_value(UpdateRequest { build })?)
}

/// The body of `PUT /api/v1/installations/{id}/policy`.
pub(super) fn policy_body(update_policy: String) -> Result<Value> {
    Ok(serde_json::to_value(PolicyRequest { update_policy })?)
}

/// The body of `POST /api/v1/installations/{id}/actions`.
pub(super) fn action_body(action: String) -> Result<Value> {
    Ok(serde_json::to_value(ActionRequest { action })?)
}

#[cfg(test)]
mod tests;
