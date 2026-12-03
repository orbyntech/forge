//! Running `forge stacks`.

use std::time::Duration;

use serde_json::{Value, json};

use crate::api::Api;
use crate::cmds::{confirm, resolve_node, wait_jobs};
use crate::error::{CliError, Result};
use crate::out::{self};
use crate::{Global, connect, target};

use super::*;

pub(crate) async fn stack_edit(g: &Global, api: &mut Api, server: &str, cmd: StackEditCmd) -> Result<()> {
    match cmd {
        StackEditCmd::Create { name, environment, node, compose, env_file, dir, note, dry_run } => {
            let mut body = json!({
                "environment_id": resolve_environment(api, &environment).await?,
                "server_id": resolve_node(api, &node).await?["id"].as_str().unwrap_or_default(),
                "name": name,
                "content": read_text(&compose)?,
                "env": read_env(env_file.as_deref())?,
                "dir": dir,
            });

            // The preview takes no revision note (it refuses unknown fields).
            if !dry_run {
                body["note"] = json!(note);
            }

            let path = if dry_run { "/api/v1/stacks/preview" } else { "/api/v1/stacks" };
            show(g, &api.post(path, &body).await?, None)
        }
        StackEditCmd::Update { stack, environment, compose, env_file, note } => {
            if compose.is_none() && env_file.is_none() {
                return Err(CliError::usage("pass --compose and/or --env-file"));
            }

            let s = resolve_stack(api, &stack, environment.as_deref()).await?;
            let id = s["stack"]["id"].as_str().unwrap_or_default().to_owned();
            let body = json!({
                "content": compose.as_deref().map(read_text).transpose()?,
                "env": read_env(env_file.as_deref())?,
                "note": note,
                // The version just read: a save by someone else in between
                // answers 409 `stale_version` (exit 7) instead of being lost.
                "version": s["stack"]["updated_at"],
            });
            let v = api.call(reqwest::Method::PUT, &format!("/api/v1/stacks/{id}"), Some(&body)).await?;
            show(g, &v, None)
        }
        StackEditCmd::Delete { stack, environment, yes } => {
            let s = resolve_stack(api, &stack, environment.as_deref()).await?;
            let id = s["stack"]["id"].as_str().unwrap_or_default().to_owned();
            confirm(g, yes, &format!("Delete stack {} and its revisions on {server}?", s["stack"]["name"]))?;
            show(g, &api.call(reqwest::Method::DELETE, &format!("/api/v1/stacks/{id}"), None).await?, None)
        }
        StackEditCmd::Refresh { stack, environment } => {
            let s = resolve_stack(api, &stack, environment.as_deref()).await?;
            let id = s["stack"]["id"].as_str().unwrap_or_default().to_owned();
            show(g, &api.post(&format!("/api/v1/stacks/{id}/refresh"), &json!({})).await?, None)
        }
        StackEditCmd::Revision { stack, revision, environment } => {
            let s = resolve_stack(api, &stack, environment.as_deref()).await?;
            let id = s["stack"]["id"].as_str().unwrap_or_default().to_owned();
            let v = api.get(&format!("/api/v1/stacks/{id}/revisions/{revision}")).await?;
            match (g.output, v["content"].as_str()) {
                (out::Format::Table, Some(text)) => {
                    crate::outp!("{text}");
                    Ok(())
                }
                _ => show(g, &v, None),
            }
        }
    }
}

pub(crate) fn job_ids(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(|j| j["id"].as_str().map(str::to_owned)).collect(),
        Value::Object(_) => v["id"].as_str().map(str::to_owned).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Shows the jobs a mutation started, or waits for them first.
pub(crate) async fn jobs_result(g: &Global, api: &mut Api, started: Value, wait: bool, timeout: u64) -> Result<()> {
    if !wait {
        return show(g, &started, Some(&[("JOB", "/id"), ("KIND", "/kind"), ("STATUS", "/status")]));
    }

    let done = wait_jobs(api, &job_ids(&started), Duration::from_secs(timeout)).await?;

    show(g, &Value::Array(done), Some(&[("JOB", "/id"), ("KIND", "/kind"), ("STATUS", "/status")]))
}

pub async fn stacks(g: &Global, cmd: StacksCmd) -> Result<()> {
    if let StacksCmd::Templates(c) = cmd {
        return crate::containercmd::templates(g, c).await;
    }

    if let StacksCmd::Doc(c) = cmd {
        return crate::stackdoccmd::run(g, c).await;
    }

    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        StacksCmd::Templates(_) | StacksCmd::Doc(_) => Ok(()),
        StacksCmd::Edit(e) => stack_edit(g, &mut api, &t.server, e).await,
        StacksCmd::List { environment, node, paging } => {
            let mut q = Vec::new();

            if let Some(ns) = environment {
                q.push(format!("environment_id={}", resolve_environment(&mut api, &ns).await?));
            }

            if let Some(n) = node {
                q.push(format!("server_id={}", resolve_node(&mut api, &n).await?["id"].as_str().unwrap_or_default()));
            }

            let path =
                if q.is_empty() { "/api/v1/stacks".to_owned() } else { format!("/api/v1/stacks?{}", q.join("&")) };
            let v = api.get(&path).await?;
            let rows: Vec<Value> = v
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| {
                    let mut row = s["stack"].clone();
                    let nodes = s["nodes"].as_array().cloned().unwrap_or_default();
                    row["node_count"] = json!(nodes.len());
                    let mut status: Vec<String> =
                        nodes.iter().filter_map(|n| n["status"].as_str().map(str::to_owned)).collect();
                    status.sort();
                    status.dedup();
                    row["node_status"] = json!(if status.is_empty() { "-".to_owned() } else { status.join(",") });
                    row["nodes"] = json!(nodes);
                    row
                })
                .collect();
            out::list(g.output, rows, Some(STACK_COLS), paging.into(), out::Total::Rows);
            Ok(())
        }
        StacksCmd::Show { stack, environment } => {
            let v = resolve_stack(&mut api, &stack, environment.as_deref()).await?;
            show(g, &v, None)
        }
        StacksCmd::Revisions { stack, environment } => {
            let s = resolve_stack(&mut api, &stack, environment.as_deref()).await?;
            let id = s["stack"]["id"].as_str().unwrap_or_default().to_owned();
            let v = api.get(&format!("/api/v1/stacks/{id}/revisions")).await?;
            show(
                g,
                &v,
                Some(&[
                    ("REVISION", "/revision"),
                    ("SHA256", "/sha256"),
                    ("AUTHOR", "/author"),
                    ("AT", "/created_at"),
                    ("NOTE", "/note"),
                ]),
            )
        }
        StacksCmd::Deploy { stack, environment, revision, services, pull, wait, wait_timeout_secs, yes } => {
            let s = resolve_stack(&mut api, &stack, environment.as_deref()).await?;
            let (id, name) = (s["stack"]["id"].as_str().unwrap_or_default().to_owned(), s["stack"]["name"].clone());
            let rev = revision.unwrap_or_else(|| s["stack"]["revision"].as_i64().unwrap_or(1));
            confirm(g, yes, &format!("Deploy revision {rev} of stack {name} on {}?", t.server))?;
            let body = json!({ "revision": revision, "services": services, "pull": pull });
            let started = api.post(&format!("/api/v1/stacks/{id}/deploy"), &body).await?;
            jobs_result(g, &mut api, started, wait, wait_timeout_secs).await
        }
        StacksCmd::Watch { stack, every, window, off, environment, yes } => {
            let s = resolve_stack(&mut api, &stack, environment.as_deref()).await?;
            let (id, name) = (s["stack"]["id"].as_str().unwrap_or_default().to_owned(), s["stack"]["name"].clone());
            let path = format!("/api/v1/stacks/{id}/watch");

            if off {
                confirm(g, yes, &format!("Stop following the image tags of stack {name} ({})?", t.server))?;
                api.call(reqwest::Method::DELETE, &path, None).await?;

                return Ok(());
            }

            let Some(every) = every else { return show(g, &api.get(&path).await?, None) };
            confirm(
                g,
                yes,
                &format!(
                    "Check the images of stack {name} every {every} minutes and deploy it again when a tag moves ({})?",
                    t.server
                ),
            )?;
            let body = json!({ "interval_minutes": every, "window": window });
            show(g, &api.call(reqwest::Method::PUT, &path, Some(&body)).await?, None)
        }
        StacksCmd::Rollback { stack, environment, to, wait, wait_timeout_secs, yes } => {
            let s = resolve_stack(&mut api, &stack, environment.as_deref()).await?;
            let id = s["stack"]["id"].as_str().unwrap_or_default().to_owned();
            let deployed = s["stack"]["deployed_revision"].as_i64().unwrap_or(0);

            let to = match to {
                Some(r) => r,
                None if deployed > 1 => deployed - 1,
                None => {
                    return Err(CliError::usage("no earlier revision is deployed: pass --to <revision>")
                        .with_code("no_previous_revision"));
                }
            };

            confirm(
                g,
                yes,
                &format!(
                    "Roll stack {} back to revision {to} (deployed: {deployed}) on {}?",
                    s["stack"]["name"], t.server
                ),
            )?;
            let started = api.post(&format!("/api/v1/stacks/{id}/deploy"), &json!({ "revision": to })).await?;
            jobs_result(g, &mut api, started, wait, wait_timeout_secs).await
        }
        StacksCmd::Down { stack, environment, node, volumes, wait, wait_timeout_secs, yes } => {
            let s = resolve_stack(&mut api, &stack, environment.as_deref()).await?;
            let id = s["stack"]["id"].as_str().unwrap_or_default().to_owned();

            let server = match &node {
                Some(n) => Some(resolve_node(&mut api, n).await?["id"].as_str().unwrap_or_default().to_owned()),
                None => None,
            };

            let what = format!(
                "Take stack {} down{}{} on {}?",
                s["stack"]["name"],
                node.as_deref().map(|n| format!(" on node {n}")).unwrap_or_default(),
                if volumes { " AND DELETE ITS VOLUMES (data is lost)" } else { "" },
                t.server
            );
            confirm(g, yes, &what)?;
            let started = api
                .post(&format!("/api/v1/stacks/{id}/down"), &json!({ "volumes": volumes, "server_id": server }))
                .await?;
            jobs_result(g, &mut api, started, wait, wait_timeout_secs).await
        }
        StacksCmd::Service { stack, action, node, services, environment, wait } => {
            if !matches!(action.as_str(), "start" | "stop" | "restart" | "pull") {
                return Err(CliError::usage("action: start, stop, restart or pull"));
            }

            let s = resolve_stack(&mut api, &stack, environment.as_deref()).await?;
            let id = s["stack"]["id"].as_str().unwrap_or_default().to_owned();
            let server = resolve_node(&mut api, &node).await?["id"].as_str().unwrap_or_default().to_owned();
            let body = json!({ "server_id": server, "action": action, "services": services });
            let started = api.post(&format!("/api/v1/stacks/{id}/services"), &body).await?;
            jobs_result(g, &mut api, started, wait, 600).await
        }
        StacksCmd::Logs { stack, service, node, tail, environment } => {
            let s = resolve_stack(&mut api, &stack, environment.as_deref()).await?;
            let id = s["stack"]["id"].as_str().unwrap_or_default().to_owned();
            let server = resolve_node(&mut api, &node).await?["id"].as_str().unwrap_or_default().to_owned();
            let v = api
                .get(&format!("/api/v1/stacks/{id}/logs?server_id={server}&service={}&tail={tail}", enc(&service)))
                .await?;

            match (g.output, v["logs"].as_str()) {
                (out::Format::Table, Some(text)) => {
                    crate::outp!("{text}");
                    Ok(())
                }
                _ => show(g, &v, None),
            }
        }
    }
}
