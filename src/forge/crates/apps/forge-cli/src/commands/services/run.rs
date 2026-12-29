//! Running `forge services`.

use std::time::Duration;

use serde_json::{Value, json};

use crate::appspec::{self, Changes, Role};
use crate::commands::deploy::rollback::with_rollback;
use crate::error::{CliError, Exit, Result};
use crate::out::{self};
use crate::support::{DeletePrompt, confirm, confirm_delete, resolve_node};
use crate::{Global, connect, target};

use crate::support::bodies::*;
use crate::support::jobs::*;
use crate::support::lookup::node_names;
use crate::support::resolve::*;

use super::*;

pub async fn services(g: &Global, cmd: ServicesCmd) -> Result<()> {
    if let ServicesCmd::Swarm(c) = cmd {
        return crate::commands::services::service_swarm(g, c).await;
    }

    if let ServicesCmd::LogKeys(c) = cmd {
        return crate::commands::logs::log_keys(g, c).await;
    }

    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        ServicesCmd::Swarm(_) | ServicesCmd::LogKeys(_) => Ok(()),
        ServicesCmd::Plan { file, environment, no_prune } => {
            let a = crate::commands::services::FileArgs { file: &file, environment: &environment, prune: !no_prune };
            crate::commands::services::plan(g, &mut api, &a).await
        }
        ServicesCmd::Apply { file, environment, no_prune, wait, wait_timeout_secs, yes } => {
            let a = crate::commands::services::FileArgs { file: &file, environment: &environment, prune: !no_prune };
            let w = crate::commands::services::Wait { yes, wait, timeout_secs: wait_timeout_secs };
            crate::commands::services::apply(g, &mut api, &a, &w).await
        }
        ServicesCmd::Scale { app, replicas, environment, wait, wait_timeout_secs, yes } => {
            let w = crate::commands::services::Wait { yes, wait, timeout_secs: wait_timeout_secs };
            crate::commands::services::scale(g, &mut api, &app, environment.as_deref(), replicas, &w).await
        }
        ServicesCmd::Export { app, environment } => {
            crate::commands::services::export(&mut api, app.as_deref(), environment.as_deref()).await
        }
        ServicesCmd::List { environment, cluster, paging } => {
            let mut q = Vec::new();

            if let Some(ns) = environment {
                q.push(format!("environment_id={}", resolve_environment(&mut api, &ns).await?));
            }

            if let Some(c) = cluster {
                q.push(format!("cluster_id={}", crate::support::lookup::cluster_id(&mut api, &c).await?));
            }

            let path =
                if q.is_empty() { "/api/v1/services".to_owned() } else { format!("/api/v1/services?{}", q.join("&")) };
            let mut v = api.get(&path).await?;
            let ns_names = environment_names(&mut api).await;

            for a in v.as_array_mut().into_iter().flatten() {
                let inst = a["instances"].as_array().cloned().unwrap_or_default();
                a["instances_summary"] = json!(format!("{}/{}", running_count(&inst), inst.len()));
                let ns = a["environment_id"].as_str().unwrap_or_default().to_owned();
                let named = ns_names.get(&ns).cloned().or_else(|| a["environment_name"].as_str().map(str::to_owned));
                a["environment"] = json!(named.unwrap_or(ns));
            }

            out::list_value(
                g.output,
                v,
                "",
                Some(&[
                    ("ID", "/id"),
                    ("NAME", "/name"),
                    ("RUNTIME", "/runtime"),
                    ("ENVIRONMENT", "/environment"),
                    ("RUNNING", "/instances_summary"),
                ]),
                paging,
            );
            Ok(())
        }
        ServicesCmd::RevealEnv { app, key, environment } => {
            let v = resolve_app(&mut api, &app, environment.as_deref()).await?;
            let id = v["id"].as_str().unwrap_or_default();
            let path = format!("/api/v1/services/{}/env/{}/reveal", enc(id), enc(&key));
            let r = api.post(&path, &json!({})).await?;
            crate::history::capture::sensitive();

            // People get the bare value, for pipes; machine formats the object.
            match r["value"].as_str() {
                Some(value) if !g.output.is_machine() => out::emit(&format!("{value}\n")),
                _ => out::result(g.output, &r, None),
            }

            Ok(())
        }
        ServicesCmd::Show { app, environment } => {
            let v = resolve_app(&mut api, &app, environment.as_deref()).await?;

            if g.output.is_machine() {
                return show(g, &v, None);
            }

            let names = crate::support::lookup::node_names(&mut api).await;
            let ns_names = environment_names(&mut api).await;
            let mut summary = app_summary(&v, &names, &ns_names);
            let id = service_id(&v);

            // Older servers have neither route: the summary just lacks them.
            if let Ok(a) = api.get(&format!("/api/v1/services/{id}/privileged-approvals")).await {
                summary["privileged_approvals"] = json!(approval_lines(&a, &names));
            }

            if let Ok(w) = api.get(&format!("/api/v1/services/{id}/watch")).await
                && !w.is_null()
            {
                summary["tag_watch"] = watch_summary(&w);
            }

            show(g, &summary, None)
        }
        ServicesCmd::Create { file, environment, name, flags, yes: _ } => {
            if file.is_none() && !flags.any() {
                return Err(CliError::usage(
                    "pass --file, or --environment, --name and --runtime with the fields the service needs",
                ));
            }

            let secrets = secrets_for(&flags, file.as_deref())?;
            let base = file.as_deref().map(crate::support::input::read_json).transpose()?.map(appspec::from_file);

            let ns = match &environment {
                Some(ns) => Some(resolve_environment(&mut api, ns).await?),
                None => None,
            };

            let changes = Changes { flags: &flags, secrets, unset_env: &[] };
            let body = appspec::create_body(base, ns, name.as_deref(), changes)?;
            crate::support::input::check_body(&mut api, "POST", "/api/v1/services", &body).await?;
            show(g, &api.post("/api/v1/services", &body).await?, None)
        }
        ServicesCmd::Update { app, file, merge, flags, unset_env, environment, yes } => {
            if file.is_none() && !flags.any() && unset_env.is_empty() {
                return Err(CliError::usage("pass --file, or the flags of the fields to change"));
            }

            let secrets = secrets_for(&flags, file.as_deref())?;
            let a = resolve_app(&mut api, &app, environment.as_deref()).await?;
            let id = service_id(&a);
            let path = format!("/api/v1/services/{id}");

            // A file replaces the stored definition (or, with --merge,
            // changes its fields); without one the flags change the
            // definition that was just read.
            let mut body = match &file {
                Some(f) if merge => {
                    let patch = appspec::from_file(crate::support::input::read_json(f)?);
                    appspec::merge_definition(appspec::definition(&a), patch)?
                }
                Some(f) => appspec::from_file(crate::support::input::read_json(f)?),
                None => appspec::definition(&a),
            };

            appspec::apply(&mut body, Changes { flags: &flags, secrets, unset_env: &unset_env })?;
            crate::support::input::check_body(&mut api, "PUT", &path, &body).await?;
            let what = if file.is_some() && !merge { "Replace" } else { "Change" };
            confirm(g, yes, &format!("{what} the definition of service {app} ({})? Deploy to apply it.", t.server))?;
            show(g, &api.call(reqwest::Method::PUT, &path, Some(&body)).await?, None)
        }
        ServicesCmd::Adopt { container, unit, listen_port, environment, node, name } => {
            let environment_id = resolve_environment(&mut api, &environment).await?;
            let server = resolve_node(&mut api, &node).await?["id"].as_str().unwrap_or_default().to_owned();
            let body = json!({
                "environment_id": environment_id, "server_id": server, "container": container.clone().unwrap_or_default(),
                "unit": unit.clone().unwrap_or_default(), "listen_port": listen_port, "name": name,
            });
            let v = api.post("/api/v1/services/adopt", &body).await?;
            let service = v["service"]["name"].as_str().unwrap_or_default();

            if !g.output.is_machine() {
                match (&container, &unit) {
                    (Some(c), _) => crate::errln!(
                        "{c} on {node} is now the service {service}. It keeps running as it is; the first deploy replaces it."
                    ),
                    (None, Some(u)) => crate::errln!(
                        "{u} on {node} is now the service {service}. Forge starts, stops and checks it, and never deploys over it."
                    ),
                    (None, None) => {}
                }
            }

            show(g, &v, None)
        }
        ServicesCmd::Place { app, node, standby, environment, yes } => {
            let default = if standby { Role::Standby } else { Role::Active };
            let wanted: Vec<(String, Role)> =
                node.iter().map(|n| appspec::parse_placement(n, default)).collect::<Result<_>>()?;
            let a = resolve_app(&mut api, &app, environment.as_deref()).await?;
            let id = service_id(&a);
            let mut placements = Vec::new();

            for (n, role) in &wanted {
                let sid = resolve_node(&mut api, n).await?["id"].as_str().unwrap_or_default().to_owned();
                placements.push((sid, *role));
            }

            let listed: Vec<String> = wanted.iter().map(|(n, r)| format!("{n} ({})", r.as_str())).collect();
            confirm(g, yes, &format!("Place service {app} on {} ({})?", listed.join(", "), t.server))?;
            let v = api
                .call(
                    reqwest::Method::PUT,
                    &format!("/api/v1/services/{id}/instances"),
                    Some(&appspec::placement_body(&placements)),
                )
                .await?;

            let nodes: Vec<String> = placements.iter().map(|(sid, _)| sid.clone()).collect();
            crate::commands::services::warn_about_gaps(&mut api, &id, &nodes).await;

            if g.output.is_machine() {
                return show(g, &v, None);
            }

            let names = crate::support::lookup::node_names(&mut api).await;
            show(g, &Value::Array(instance_rows(&v, &names)), Some(INSTANCE_COLS))
        }
        ServicesCmd::Logs { app, node, tail, follow, environment } => {
            let a = resolve_app(&mut api, &app, environment.as_deref()).await?;
            let id = service_id(&a);
            let server = resolve_node(&mut api, &node).await?["id"].as_str().unwrap_or_default().to_owned();
            let path = format!("/api/v1/services/{id}/instances/{server}/actions");

            if follow {
                return follow_logs(g, &mut api, &path, tail).await;
            }

            let v = api.post(&path, &json!({ "action": "logs", "tail": tail.min(5000) })).await?;
            if v["status"] == "failed" {
                return Err(CliError::new(
                    Exit::JobFailed,
                    format!("logs of {app} on {node}: {}", v["error"].as_str().unwrap_or("failed")),
                )
                .with_code("action_failed"));
            }

            if g.output.is_machine() {
                return show(g, &v, None);
            }

            let text = log_text(&v["result"]);
            out::emit(&if text.is_empty() || text.ends_with('\n') { text } else { format!("{text}\n") });
            Ok(())
        }
        ServicesCmd::Remove { app, node, environment, yes } => {
            let a = resolve_app(&mut api, &app, environment.as_deref()).await?;
            let id = service_id(&a);
            let app = service_name(&a, &app);

            let names = node_names(&mut api).await;

            let server = match &node {
                Some(n) => resolve_node(&mut api, n).await?["id"].as_str().unwrap_or_default().to_owned(),
                None => only_node(&a, &app, &names)?,
            };

            let node = names.get(&server).cloned().or(node);
            let node = node.unwrap_or_else(|| server.clone());
            let what = format!(
                "Remove {app} from {node} ({})? It stops there and its unit or container is removed.",
                t.server
            );
            confirm_delete(g, &DeletePrompt { what: &what, expected: &app, yes })?;
            let v = api
                .post(&format!("/api/v1/services/{id}/instances/{server}/actions"), &json!({ "action": "remove" }))
                .await?;

            if v["status"] == "failed" {
                if !g.output.is_machine() {
                    show(g, &v, None)?;
                }

                return Err(CliError::new(
                    Exit::JobFailed,
                    format!("remove of {app} on {node} failed: {}", v["error"].as_str().unwrap_or("-")),
                )
                .with_code("action_failed"));
            }

            if a["runtime"].as_str().or_else(|| a["app"]["runtime"].as_str()).is_some_and(|r| r != "container") {
                crate::errln!(
                    "The service's folder and its system account stay on {node}; Forge does not delete them."
                );
            }

            show(g, &v, None)
        }
        ServicesCmd::Files { app, node, environment, op } => {
            let a = resolve_app(&mut api, &app, environment.as_deref()).await?;
            app_files(g, &mut api, &a, &node, op).await
        }
        ServicesCmd::Health { app, environment } => {
            crate::commands::services::health(g, &mut api, &app, environment.as_deref()).await
        }
        ServicesCmd::SetHealth(a) => crate::commands::services::set_health(g, &mut api, &a).await,
        ServicesCmd::Traffic(a) => crate::commands::services::traffic(g, &mut api, &a).await,
        ServicesCmd::Action { app, action, node, environment, yes } => {
            if !matches!(action.as_str(), "start" | "stop" | "restart" | "status" | "prepare") {
                return Err(CliError::usage("action: start, stop, restart, status or prepare"));
            }

            let a = resolve_app(&mut api, &app, environment.as_deref()).await?;
            let id = a["id"].as_str().or_else(|| a["app"]["id"].as_str()).unwrap_or_default().to_owned();

            let server = match &node {
                Some(n) => resolve_node(&mut api, n).await?["id"].as_str().unwrap_or_default().to_owned(),
                None => only_node(&a, &app, &node_names(&mut api).await)?,
            };

            let node = node.unwrap_or_else(|| server.clone());

            if action != "status" {
                confirm(g, yes, &format!("{action} {app} on {node} ({})?", t.server))?;
            }

            let v = api
                .post(&format!("/api/v1/services/{id}/instances/{server}/actions"), &json!({ "action": action }))
                .await?;

            // A node-side failure is not a success (exit 10, like a failed job).
            if v["status"] == "failed" {
                let why = v["error"].as_str().or_else(|| v["last_error"].as_str()).unwrap_or("-");

                if g.output == out::Format::Table {
                    show(g, &v, None)?;
                }

                return Err(CliError::new(Exit::JobFailed, format!("{action} of {app} on {node} failed: {why}"))
                    .with_code("action_failed"));
            }

            show(g, &v, None)
        }
        ServicesCmd::Watch { app, every, window, off, environment, yes } => {
            let a = resolve_app(&mut api, &app, environment.as_deref()).await?;
            let path = format!("/api/v1/services/{}/watch", service_id(&a));

            if off {
                confirm(g, yes, &format!("Stop following the image tag of {app} ({})?", t.server))?;
                api.call(reqwest::Method::DELETE, &path, None).await?;

                return Ok(());
            }

            let Some(every) = every else { return show(g, &api.get(&path).await?, None) };
            let image = a["spec"]["image"].as_str().unwrap_or("its image");
            confirm(
                g,
                yes,
                &format!("Check {image} every {every} minutes and redeploy {app} when the tag moves ({})?", t.server),
            )?;
            let body = watch_body(every, window)?;
            show(g, &api.call(reqwest::Method::PUT, &path, Some(&body)).await?, None)
        }
        ServicesCmd::ConvertToStack { app, name, node, environment, dry_run, yes } => {
            let a = resolve_app(&mut api, &app, environment.as_deref()).await?;
            let id = service_id(&a);

            let server = match &node {
                Some(n) => Some(resolve_node(&mut api, n).await?["id"].as_str().unwrap_or_default().to_owned()),
                None => None,
            };

            let stack = name.clone().unwrap_or_else(|| app.clone());

            if dry_run {
                let body = convert_body(name.clone(), server.clone(), true)?;
                let v = api.post(&format!("/api/v1/services/{id}/convert-to-stack"), &body).await?;

                if g.output.is_machine() {
                    return show(g, &v, None);
                }

                let names = |k: &str| {
                    v[k].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
                };
                out::emit(&format!(
                    "# Stack {stack}: compose file
{}
# Variables (into the sealed .env): {}
# Sealed on the service: {}
",
                    v["compose"].as_str().unwrap_or_default().trim_end(),
                    names("variables"),
                    names("sealed"),
                ));

                return Ok(());
            }

            confirm(
                g,
                yes,
                &format!(
                    "Create stack {stack} from service {app}, with its variables in the stack's sealed .env ({})?",
                    t.server
                ),
            )?;
            let body = convert_body(name, server, false)?;
            let v = api.post(&format!("/api/v1/services/{id}/convert-to-stack"), &body).await?;

            if !g.output.is_machine() {
                crate::errln!(
                    "Stack {stack} is created and not deployed. Deploy it with `forge stacks deploy {stack} --yes`, then delete the service."
                );
            }

            show(g, &v, None)
        }
        ServicesCmd::Deploy { app, environment, wait, wait_timeout_secs, yes } => {
            let a = resolve_app(&mut api, &app, environment.as_deref()).await?;
            let id = a["id"].as_str().or_else(|| a["app"]["id"].as_str()).unwrap_or_default().to_owned();
            confirm(g, yes, &format!("Deploy service {app} on its nodes ({})?", t.server))?;
            let started = api.post(&format!("/api/v1/services/{id}/deploy"), &json!({})).await?;
            if let Some(note) = install_note(&started).filter(|_| !g.output.is_machine()) {
                crate::errln!("{note}");
            }

            let ids = job_ids(&started);

            match jobs_result(g, &mut api, started, wait, wait_timeout_secs).await {
                Err(e) => Err(with_rollback(&mut api, &id, &ids, e, Duration::from_secs(wait_timeout_secs)).await),
                done => done,
            }
        }
        ServicesCmd::Delete { app, environment, yes } => {
            let a = resolve_app(&mut api, &app, environment.as_deref()).await?;
            let id = a["id"].as_str().or_else(|| a["app"]["id"].as_str()).unwrap_or_default().to_owned();
            let app = service_name(&a, &app);

            if let Some(e) = not_deletable(&a, &app, &node_names(&mut api).await) {
                return Err(e);
            }

            confirm_delete(
                g,
                &DeletePrompt { what: &format!("Delete service {app} ({})?", t.server), expected: &app, yes },
            )?;
            show(g, &api.call(reqwest::Method::DELETE, &format!("/api/v1/services/{id}"), None).await?, None)
        }
    }
}
