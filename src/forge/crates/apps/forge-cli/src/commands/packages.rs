//! `forge packages`.

use std::collections::BTreeMap;

use clap::Subcommand;
use forge_api_types::package::{ActionRequest, InstallRequest, NoticeChange, PolicyRequest, UpdateRequest};
use reqwest::Method;
use serde_json::{Value, json};

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};
use crate::support::resolve::response_id;
use crate::support::{DeletePrompt, confirm, confirm_delete};
use crate::{Global, connect, target};

use crate::support::input::*;
use crate::support::lookup::*;

mod versions;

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
        /// Only this package (catalog id, such as `postgresql`).
        #[arg(long)]
        package: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// The versions of a package you can install, newest first.
    Versions(versions::VersionsArgs),
    /// Install a package on one or more nodes, from flags or a JSON spec (`--file install.json`).
    #[command(disable_version_flag = true)]
    Install {
        /// Package id from the catalog, such as `nginx`.
        #[arg(value_name = "PACKAGE", required_unless_present_any = ["file", "package_flag"])]
        package: Option<String>,
        /// The install request as JSON (`@-` reads stdin); replaces the other flags.
        #[arg(long, conflicts_with_all = ["package", "package_flag", "nodes", "version", "params"])]
        file: Option<String>,
        /// The same as the PACKAGE argument.
        #[arg(long = "package", value_name = "PACKAGE", conflicts_with = "package")]
        package_flag: Option<String>,
        /// A node to install on (id, hostname or display name); repeat for more.
        #[arg(long = "node", value_name = "NODE", required_unless_present = "file")]
        nodes: Vec<String>,
        /// An exact version (`forge packages versions`), or a catalog channel such as `stable`
        /// (default: the first channel, at the newest version the node knows).
        #[arg(long)]
        version: Option<String>,
        /// A package parameter `KEY=VALUE`; repeat for more. Missing keys take their default.
        #[arg(long = "param", value_name = "KEY=VALUE")]
        params: Vec<String>,
    },
    /// Updates available for installed packages. Skipped and postponed ones are marked `HIDDEN`.
    Updates {
        /// Also list the packages that are up to date.
        #[arg(long)]
        current: bool,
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
        /// Confirm a new major version of a package with data: the update converts the data.
        #[arg(long)]
        accept_major: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Hide the update offered to an installation; a newer version shows again.
    Skip { installation: String },
    /// Hide an installation's updates for some days.
    Remind {
        installation: String,
        /// 1 to 90.
        #[arg(long, default_value_t = 7)]
        days: u8,
    },
    /// Show the skipped or postponed updates of an installation again.
    Unskip { installation: String },
    /// Go back to the version before the last update (not for packages with data).
    Rollback {
        installation: String,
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
    /// `uninstall` asks for the package's name, typed at the terminal.
    Action {
        installation: String,
        action: String,
        /// Skips the question, except for `uninstall`, which always asks for the name.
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

/// The table's `VERSION`: the exact version, then the channel. Machine
/// formats keep the API's `version` (the channel) and `versions`.
pub(super) fn show_exact_version(row: &mut Value) {
    let of = |v: &Value| v.as_str().unwrap_or("").to_owned();
    let (running, installed) = (of(&row["versions"]["running"]), of(&row["versions"]["installed"]));
    let label = forge_catalog::versions::label(&running, &installed, &of(&row["version"]));

    row["version"] = Value::String(label);
}

/// Whether a row of `GET /package-updates` offers a newer build: the server
/// sends no `kind` for a package that is up to date.
pub(super) fn has_update(row: &Value) -> bool {
    row["kind"].is_string()
}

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

            if !g.output.is_machine() {
                rows.iter_mut().for_each(show_exact_version);
            }

            out::list(g.output, rows, Some(INSTALLED_COLS), paging.into(), out::Total::Rows);
            Ok(())
        }
        PackagesCmd::Versions(args) => versions::versions(g, &mut api, args).await,
        PackagesCmd::Install { package, file, package_flag, nodes, version, params } => {
            let body = match file {
                Some(file) => file_body(&mut api, "POST", INSTALL_PATH, &file).await?,
                None => {
                    let package = package
                        .or(package_flag)
                        .ok_or_else(|| CliError::usage("pass a package and --node, or --file"))?;
                    let flags = InstallFlags { package, nodes, version, params };
                    let body = install_from_flags(&mut api, flags).await?;
                    check_body(&mut api, "POST", INSTALL_PATH, &body).await?;
                    body
                }
            };

            show(g, &api.post(INSTALL_PATH, &body).await?, None)
        }
        PackagesCmd::Updates { current, paging } => {
            let mut rows = crate::support::rows_of(api.get("/api/v1/package-updates").await?);

            if !current {
                rows.retain(has_update);
            }

            out::list(
                g.output,
                rows,
                Some(&[
                    ("INSTALLATION", "/installation_id"),
                    ("PACKAGE", "/package"),
                    ("INSTALLED", "/installed"),
                    ("CANDIDATE", "/candidate"),
                    ("SIZE", "/kind"),
                    ("HIDDEN", "/quiet"),
                    ("STATE", "/state"),
                ]),
                paging.into(),
                out::Total::Rows,
            );
            Ok(())
        }
        PackagesCmd::Check => show(g, &api.post("/api/v1/package-updates/check", &json!({})).await?, None),
        PackagesCmd::Update { installation, build, accept_major, yes } => {
            // The server installs exactly the build the node reported as the
            // candidate (`forge packages updates`), unless --build names one.
            let build = match build {
                Some(b) => b,
                None => {
                    versions::candidate(&mut api, &installation).await?.ok_or_else(|| no_candidate(&installation))?
                }
            };

            confirm(g, yes, &format!("Update installation {installation} to {build}?"))?;
            let v = api
                .post(
                    &format!("/api/v1/installations/{}/update", enc(&installation)),
                    &update_body(build, accept_major)?,
                )
                .await?;
            show(g, &v, None)
        }
        PackagesCmd::Skip { installation } => {
            let build = versions::candidate(&mut api, &installation).await?;
            let build = build.ok_or_else(|| no_candidate(&installation))?;

            show(g, &versions::notice(&mut api, &installation, NoticeChange::Skip { build }).await?, None)
        }
        PackagesCmd::Remind { installation, days } => {
            show(g, &versions::notice(&mut api, &installation, NoticeChange::RemindLater { days }).await?, None)
        }
        PackagesCmd::Unskip { installation } => {
            show(g, &versions::notice(&mut api, &installation, NoticeChange::Show).await?, None)
        }
        PackagesCmd::Rollback { installation, yes } => {
            confirm(g, yes, &format!("Put installation {installation} back to the version before its last update?"))?;
            show(g, &versions::rollback(&mut api, &installation).await?, None)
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
            // Uninstalling removes the package and its data from the node,
            // so it asks like a delete: the package's name, typed.
            if action == UNINSTALL {
                let package = installed_package(&mut api, &installation).await?;
                let what = format!("Uninstall {package} (installation {installation}) on {}?", t.server);
                confirm_delete(g, &DeletePrompt { what: &what, expected: &package, yes })?;
            } else {
                confirm(g, yes, &format!("Run `{action}` on installation {installation}?"))?;
            }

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

fn no_candidate(installation: &str) -> CliError {
    CliError::new(
        Exit::NotFound,
        format!("no update candidate for installation {installation}: run `forge packages check` first"),
    )
    .with_code("no_candidate")
}

const INSTALL_PATH: &str = "/api/v1/packages/install";

/// The flag form of `forge packages install`.
struct InstallFlags {
    package: String,
    nodes: Vec<String>,
    version: Option<String>,
    params: Vec<String>,
}

/// The install body from flags: node names resolved to ids, and the
/// version defaulted to the package's first catalog version.
async fn install_from_flags(api: &mut Api, flags: InstallFlags) -> Result<Value> {
    let params = crate::support::container::pairs(&flags.params, "--param")?;

    let version = match flags.version {
        Some(v) => v,
        None => default_version(&api.get("/api/v1/catalog").await?, &flags.package)?,
    };

    let mut ids = Vec::new();

    for n in &flags.nodes {
        ids.push(node_id(api, n).await?);
    }

    install_body(flags.package, version, params, &ids)
}

/// The first (default) version of `package` in the catalog response.
pub(super) fn default_version(catalog: &Value, package: &str) -> Result<String> {
    let found = catalog["packages"].as_array().into_iter().flatten().find(|p| p["id"].as_str() == Some(package));

    let Some(p) = found else {
        return Err(
            CliError::new(Exit::NotFound, format!("no package `{package}` in the catalog")).with_code("not_found")
        );
    };

    p["versions"][0]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| CliError::usage(format!("package `{package}` lists no versions; pass --version")))
}

/// The body of `POST /api/v1/packages/install` for resolved node ids.
pub(super) fn install_body(
    package: String,
    version: String,
    params: BTreeMap<String, String>,
    ids: &[String],
) -> Result<Value> {
    let server_ids = ids.iter().map(|id| response_id(id)).collect::<Result<Vec<_>>>()?;

    Ok(serde_json::to_value(InstallRequest { package, version, params, server_ids })?)
}

/// The body of `POST /api/v1/installations/{id}/update`.
pub(super) fn update_body(build: String, accept_major: bool) -> Result<Value> {
    Ok(serde_json::to_value(UpdateRequest { build, accept_major })?)
}

/// The body of `PUT /api/v1/installations/{id}/policy`.
pub(super) fn policy_body(update_policy: String) -> Result<Value> {
    Ok(serde_json::to_value(PolicyRequest { update_policy })?)
}

/// The body of `POST /api/v1/installations/{id}/actions`.
/// The action that removes an installation from its node.
const UNINSTALL: &str = "uninstall";

/// The package name of installation `id`, for the typed confirmation.
async fn installed_package(api: &mut Api, id: &str) -> Result<String> {
    let rows = crate::support::rows_of(api.get("/api/v1/installations").await?);
    let row = rows.iter().find(|r| r["id"].as_str() == Some(id));

    row.and_then(|r| r["package"].as_str()).map(str::to_owned).ok_or_else(|| {
        CliError::new(Exit::NotFound, format!("installation {id} not found")).with_code("installation_not_found")
    })
}

pub(super) fn action_body(action: String) -> Result<Value> {
    Ok(serde_json::to_value(ActionRequest { action })?)
}

#[cfg(test)]
mod tests;
