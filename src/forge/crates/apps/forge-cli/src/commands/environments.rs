//! `forge environments`.

use clap::Subcommand;
use forge_api_types::environment::{PromoteEnvironment, SkippedService, UpdateEnvironment};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Format};
use crate::support::resolve::response_id;
use crate::support::{DeletePrompt, confirm, confirm_delete};
use crate::{Global, connect, target};

use crate::support::lookup::*;

#[derive(Subcommand, Debug)]
pub enum EnvironmentsCmd {
    /// Environments you can see.
    List {
        /// Only environments in this cluster (id, name or abbreviation).
        #[arg(long)]
        cluster: Option<String>,
        /// Only the environments of this project (id or name).
        #[arg(long)]
        project: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Create an environment of a project in a cluster.
    Create {
        name: String,
        /// Cluster (id or name).
        #[arg(long)]
        cluster: String,
        /// Project the environment belongs to (id or name).
        #[arg(long)]
        project: String,
        /// Protect it from deletion.
        #[arg(long)]
        protected: bool,
    },
    /// Rename an environment, or protect or unprotect it.
    Update {
        /// The environment (id or name).
        environment: String,
        /// New name: 1-100 characters, unique in the environment's cluster.
        #[arg(long)]
        name: Option<String>,
        /// `true` or `false`. Turning protection off needs a step-up (MFA).
        #[arg(long)]
        protected: Option<bool>,
    },
    /// Make an environment's services match another environment's services file.
    Promote {
        /// The environment to change (id or name).
        environment: String,
        /// The environment whose services are copied (id or name).
        #[arg(long)]
        from: String,
        /// Show the plan only; change nothing.
        #[arg(long)]
        dry_run: bool,
        /// Also remove the target's file-managed services the source no longer has.
        #[arg(long)]
        prune: bool,
        /// Do not ask first (required with --non-interactive).
        #[arg(long)]
        yes: bool,
    },
    /// Deploy every service of an environment again, on the nodes it is placed on.
    Redeploy {
        /// The environment (id or name).
        environment: String,
        /// Do not ask first (required with --non-interactive).
        #[arg(long)]
        yes: bool,
    },
    /// Delete an empty environment. The server refuses while services or
    /// stacks are still in it. Asks you to type the environment's name.
    Delete {
        /// The environment (id or name).
        environment: String,
    },
    /// Move an environment to another cluster.
    Move {
        environment: String,
        /// Target cluster (id or name).
        cluster: String,
        #[arg(long)]
        yes: bool,
    },
}

/// The body of `forge environments update`: only the fields that were given.
fn update_body(change: UpdateEnvironment) -> Result<Value> {
    if change == UpdateEnvironment::default() {
        return Err(CliError::usage("pass --name and/or --protected"));
    }

    Ok(serde_json::to_value(change)?)
}

/// A `409` from deleting an environment, with what to do about it.
fn still_in_use(err: CliError, name: &str) -> CliError {
    if err.exit != Exit::Conflict {
        return err;
    }

    let message = format!(
        "{}; see them with `forge services list --environment {name}` and `forge stacks list --environment {name}`",
        err.message
    );

    CliError { message, ..err }
}

/// The environment `needle` names (id or name).
async fn environment(api: &mut Api, needle: &str) -> Result<Value> {
    resolve(api, "/api/v1/environments", "", &["name"], "environment", needle).await
}

/// What [`print_jobs`] reads of a promotion or redeploy answer. A promotion
/// answer has no `skipped`.
#[derive(Deserialize)]
struct Started {
    #[serde(default)]
    job_ids: Vec<String>,
    #[serde(default)]
    skipped: Vec<SkippedService>,
}

/// Prints the jobs a promotion or redeploy started, and what it skipped.
fn print_jobs(fmt: Format, v: &Value) -> Result<()> {
    if fmt != Format::Table {
        out::result(fmt, v, None);

        return Ok(());
    }

    let started = Started::deserialize(v)?;

    if started.job_ids.is_empty() {
        crate::outln!("No jobs started.");
    }

    for j in &started.job_ids {
        crate::outln!("job  {j}");
    }

    for s in &started.skipped {
        crate::outln!("skipped  {}: {}", s.service, s.reason);
    }

    Ok(())
}

/// How `forge environments promote` runs.
struct PromoteFlags {
    dry_run: bool,
    prune: bool,
    yes: bool,
}

/// `forge environments promote`: plan first, then apply after a confirmation.
async fn promote(g: &Global, api: &mut Api, target_env: &str, from: &str, flags: PromoteFlags) -> Result<()> {
    let PromoteFlags { dry_run, prune, yes } = flags;
    let to = environment(api, target_env).await?;
    let source = environment(api, from).await?;
    let path = format!("/api/v1/environments/{}/promote", enc(&id_of(&to)));
    let mut body = PromoteEnvironment { from: response_id(&id_of(&source))?, dry_run: true, prune };
    let planned = api.post_json(&path, &body).await?;
    let noop = crate::commands::services::file::is_noop(&planned["plan"]);

    // Machine output is one document: the plan answer when nothing is
    // applied, otherwise the apply answer (which carries the plan too)
    if g.output != Format::Table {
        if dry_run || noop {
            out::result(g.output, &planned, None);

            return Ok(());
        }
    } else {
        crate::commands::services::file::print_plan(g.output, &planned["plan"]);
    }

    if dry_run {
        return Ok(());
    }

    if noop {
        crate::outln!("Nothing to do.");

        return Ok(());
    }

    let (src, dst) = (source["name"].as_str().unwrap_or(from), to["name"].as_str().unwrap_or(target_env));
    confirm(g, yes, &format!("Promote {src} into {dst}?"))?;
    body.dry_run = false;
    let applied = api.post_json(&path, &body).await?;

    print_jobs(g.output, &applied)
}

pub async fn environments(g: &Global, cmd: EnvironmentsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        EnvironmentsCmd::List { cluster, project, paging } => {
            let mut query = Vec::new();

            if let Some(c) = cluster {
                query.push(format!("cluster_id={}", cluster_id(&mut api, &c).await?));
            }

            if let Some(a) = project {
                query.push(format!("project_id={}", project_id(&mut api, &a).await?));
            }

            let path = if query.is_empty() {
                "/api/v1/environments".to_owned()
            } else {
                format!("/api/v1/environments?{}", query.join("&"))
            };

            let mut rows = crate::support::rows_of(api.get(&path).await?);
            crate::support::lookup::add_cluster_names(&mut api, &mut rows).await;
            out::list(
                g.output,
                rows,
                Some(&[
                    ("ID", "/id"),
                    ("NAME", "/name"),
                    ("PROJECT", "/project_id"),
                    ("CLUSTER", "/cluster"),
                    ("PROTECTED", "/protected"),
                ]),
                paging.into(),
                out::Total::Rows,
            );
            Ok(())
        }
        EnvironmentsCmd::Create { name, cluster, project, protected } => {
            let cid = cluster_id(&mut api, &cluster).await?;
            let gid = project_id(&mut api, &project).await?;
            let v = api
                .post(
                    "/api/v1/environments",
                    &json!({ "name": name, "cluster_id": cid, "project_id": gid, "protected": protected }),
                )
                .await?;
            show(g, &v, None)
        }
        EnvironmentsCmd::Update { environment: env, name, protected } => {
            let body = update_body(UpdateEnvironment { name, protected })?;
            let ns = id_of(&environment(&mut api, &env).await?);
            let v = api.call(Method::PATCH, &format!("/api/v1/environments/{}", enc(&ns)), Some(&body)).await?;
            show(g, &v, None)
        }
        EnvironmentsCmd::Promote { environment: env, from, dry_run, prune, yes } => {
            promote(g, &mut api, &env, &from, PromoteFlags { dry_run, prune, yes }).await
        }
        EnvironmentsCmd::Redeploy { environment: env, yes } => {
            let e = environment(&mut api, &env).await?;
            let name = e["name"].as_str().unwrap_or(&env);
            confirm(g, yes, &format!("Redeploy every service of {name} on {}?", t.server))?;
            let path = format!("/api/v1/environments/{}/redeploy", enc(&id_of(&e)));
            let v = api.call(Method::POST, &path, None).await?;
            print_jobs(g.output, &v)
        }
        EnvironmentsCmd::Delete { environment: env } => {
            let e = environment(&mut api, &env).await?;
            let id = id_of(&e);
            let name = e["name"].as_str().unwrap_or(&env);
            let what = format!("Delete environment {name} on {}?", t.server);
            confirm_delete(g, &DeletePrompt { what: &what, expected: name, yes: false })?;
            api.call(Method::DELETE, &format!("/api/v1/environments/{}", enc(&id)), None)
                .await
                .map_err(|err| still_in_use(err, name))?;
            out::result(g.output, &json!({ "deleted": id, "name": name }), None);
            Ok(())
        }
        EnvironmentsCmd::Move { environment, cluster, yes } => {
            let ns =
                id_of(&resolve(&mut api, "/api/v1/environments", "", &["name"], "environment", &environment).await?);
            let cid = cluster_id(&mut api, &cluster).await?;
            confirm(g, yes, &format!("Move environment {environment} to cluster {cluster}?"))?;
            let v = api
                .call(Method::PUT, &format!("/api/v1/environments/{ns}/cluster"), Some(&json!({ "cluster_id": cid })))
                .await?;
            show(g, &v, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::error::Exit;
    use crate::{Cli, Cmd};

    fn parse(args: &[&str]) -> EnvironmentsCmd {
        match Cli::try_parse_from(args).map(|c| c.cmd) {
            Ok(Cmd::Environments(c)) => c,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn update_takes_explicit_true_or_false() {
        let EnvironmentsCmd::Update { environment, name, protected } =
            parse(&["forge", "environments", "update", "shop-prod", "--protected", "false"])
        else {
            panic!("update")
        };

        assert_eq!((environment.as_str(), name, protected), ("shop-prod", None, Some(false)));
        assert!(Cli::try_parse_from(["forge", "environments", "update", "shop-prod", "--protected"]).is_err());
    }

    #[test]
    fn update_sends_only_what_was_given() {
        let body = UpdateEnvironment { protected: Some(true), ..UpdateEnvironment::default() };

        assert_eq!(update_body(body).ok(), Some(json!({ "protected": true })));
        assert_eq!(update_body(UpdateEnvironment::default()).map_err(|e| e.exit).err(), Some(Exit::Usage));
    }

    #[test]
    fn delete_takes_the_environment_and_no_yes() {
        let EnvironmentsCmd::Delete { environment } = parse(&["forge", "environments", "delete", "shop-prod"]) else {
            panic!("delete")
        };

        assert_eq!(environment, "shop-prod");
        assert!(Cli::try_parse_from(["forge", "environments", "delete", "shop-prod", "--yes"]).is_err());
    }

    #[test]
    fn a_conflict_on_delete_says_where_to_look() {
        let err = still_in_use(CliError::new(Exit::Conflict, "remove this environment's 2 service(s) first"), "uat");

        assert_eq!(err.exit, Exit::Conflict);
        assert!(err.message.contains("forge services list --environment uat"), "{}", err.message);

        let other = still_in_use(CliError::new(Exit::Denied, "no"), "uat");
        assert_eq!(other.message, "no");
    }

    #[test]
    fn promote_and_redeploy_parse_their_flags() {
        let EnvironmentsCmd::Promote { environment, from, dry_run, prune, yes } =
            parse(&["forge", "environments", "promote", "shop-prod", "--from", "shop-uat", "--dry-run"])
        else {
            panic!("promote")
        };

        assert_eq!((environment.as_str(), from.as_str()), ("shop-prod", "shop-uat"));
        assert_eq!((dry_run, prune, yes), (true, false, false));
        assert!(Cli::try_parse_from(["forge", "environments", "promote", "shop-prod"]).is_err(), "--from is required");
        assert!(matches!(
            parse(&["forge", "environments", "redeploy", "shop-prod", "--yes"]),
            EnvironmentsCmd::Redeploy { yes: true, .. }
        ));
    }
}
