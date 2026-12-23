//! `forge swarm stacks`: stacks deployed to a swarm, their tasks and revisions.

use forge_api_types::swarm::SwarmDeployInput;
use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Result};
use crate::out::{self, Col};
use crate::support::lookup::{cluster_id, enc};
use crate::support::resolve::resolve_stack;
use crate::support::{DeletePrompt, confirm, confirm_delete};

use super::commands::{StackCmd, StackRef};
use super::common::{job_or_wait, show};

const STACK_COLS: &[Col] = &[
    ("STACK", "/name"),
    ("ENVIRONMENT", "/environment"),
    ("REVISION", "/revision"),
    ("DEPLOYED", "/deployed_revision"),
    ("ID", "/id"),
];

pub(super) async fn stack_id(api: &mut Api, r: &StackRef) -> Result<(String, Value)> {
    let s = resolve_stack(api, &r.stack, r.environment.as_deref()).await?;
    Ok((s["stack"]["id"].as_str().unwrap_or_default().to_owned(), s["stack"].clone()))
}

pub(super) async fn stacks(g: &Global, api: &mut Api, cmd: StackCmd) -> Result<()> {
    match cmd {
        StackCmd::Ls { cluster } => {
            let id = cluster_id(api, &cluster).await?;
            show(g, &api.get(&format!("/api/v1/clusters/{}/swarm/stacks", enc(&id))).await?, Some(STACK_COLS))
        }
        StackCmd::Ps { stack, all } => {
            let (id, _) = stack_id(api, &stack).await?;
            let v = api.get(&format!("/api/v1/stacks/{id}/swarm")).await?;

            if let Some(e) = v["status_error"].as_str() {
                return Err(CliError::new(crate::error::Exit::General, e.to_owned()));
            }

            show(g, &json!(ps_rows(&v["status"], all)), Some(PS_COLS))
        }
        StackCmd::Deploy { stack, revision, yes, wait } => {
            let (id, s) = stack_id(api, &stack).await?;
            let rev = revision.unwrap_or_else(|| s["revision"].as_i64().unwrap_or(1));
            confirm(g, yes, &format!("Deploy revision {rev} of stack {} to the swarm?", s["name"]))?;
            let v = api.post(&format!("/api/v1/stacks/{id}/swarm/deploy"), &deploy_body(revision)?).await?;
            job_or_wait(g, api, v, wait).await
        }
        StackCmd::Rm { stack, yes, wait } => {
            let (id, s) = stack_id(api, &stack).await?;
            let name = s["name"].as_str().unwrap_or(&id);
            let what = format!("Remove stack {name} from the swarm? Its volumes stay.");
            confirm_delete(g, &DeletePrompt { what: &what, expected: name, yes })?;
            let v = api.post(&format!("/api/v1/stacks/{id}/swarm/remove"), &json!({})).await?;
            job_or_wait(g, api, v, wait).await
        }
        StackCmd::Diff { stack, from, to } => {
            let (id, s) = stack_id(api, &stack).await?;
            let to = to.unwrap_or_else(|| s["revision"].as_i64().unwrap_or(1));
            let from = from.unwrap_or_else(|| s["deployed_revision"].as_i64().unwrap_or(0));
            let text = |v: &Value| v["content"].as_str().unwrap_or_default().to_owned();

            let a = if from > 0 {
                text(&api.get(&format!("/api/v1/stacks/{id}/revisions/{from}")).await?)
            } else {
                String::new()
            };

            let b = text(&api.get(&format!("/api/v1/stacks/{id}/revisions/{to}")).await?);
            let d = diff_lines(&a, &b);

            match g.output {
                out::Format::Table => {
                    crate::outln!("--- revision {from}\n+++ revision {to}");
                    d.iter().for_each(|l| crate::outln!("{l}"));
                    Ok(())
                }
                _ => show(g, &json!({ "from": from, "to": to, "lines": d }), None),
            }
        }
        StackCmd::Scale { stack, service, replicas } => {
            stack_service(g, api, &stack, &service, json!({ "kind": "scale", "replicas": replicas })).await
        }
        StackCmd::Restart { stack, service } => {
            stack_service(g, api, &stack, &service, json!({ "kind": "restart" })).await
        }
        StackCmd::Rollback { stack, service, yes } => {
            confirm(g, yes, &format!("Roll {service} back to its previous spec?"))?;
            stack_service(g, api, &stack, &service, json!({ "kind": "rollback" })).await
        }
        StackCmd::Logs { stack, service, tail } => {
            let (id, _) = stack_id(api, &stack).await?;
            let v = api.get(&format!("/api/v1/stacks/{id}/swarm/services/{}/logs?tail={tail}", enc(&service))).await?;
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

async fn stack_service(g: &Global, api: &mut Api, stack: &StackRef, service: &str, body: Value) -> Result<()> {
    let (id, _) = stack_id(api, stack).await?;
    api.post(&format!("/api/v1/stacks/{id}/swarm/services/{}", enc(service)), &body).await?;

    show(g, &json!({ "service": service, "done": body }), None)
}

const PS_COLS: &[Col] = &[
    ("SERVICE", "/service"),
    ("TASK", "/task"),
    ("NODE", "/node"),
    ("STATE", "/state"),
    ("DESIRED", "/desired"),
    ("REPLICAS", "/replicas"),
    ("PORTS", "/ports"),
    ("ERROR", "/error"),
];

/// One row per task (newest per replica unless `all`), with the service's
/// replica count and ports on each.
pub(super) fn ps_rows(status: &Value, all: bool) -> Vec<Value> {
    let mut rows = Vec::new();

    for s in status["services"].as_array().into_iter().flatten() {
        let replicas = format!("{}/{}", s["running"], s["desired"]);
        let ports: Vec<String> = s["ports"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| format!("{}:{}/{}", p["published"], p["target"], p["protocol"].as_str().unwrap_or("tcp")))
            .collect();
        let mut seen = std::collections::BTreeSet::new();

        // Tasks the swarm wants running come first, then the newest of the
        // rest; the first one per slot is the current one.
        let mut tasks: Vec<&Value> = s["tasks"].as_array().into_iter().flatten().collect();
        tasks.sort_by_key(|t| t["desired_state"] != "running");

        for t in tasks {
            let slot = format!("{}{}", t["slot"], t["node_id"].as_str().filter(|_| t["slot"] == 0).unwrap_or(""));
            if !all && !seen.insert(slot) {
                continue;
            }

            rows.push(json!({
                "service": s["name"], "task": t["id"], "node": t["node_id"], "state": t["state"],
                "desired": t["desired_state"], "replicas": replicas, "ports": ports.join(","), "error": t["error"],
            }));
        }

        if s["tasks"].as_array().is_none_or(Vec::is_empty) {
            rows.push(json!({ "service": s["name"], "replicas": replicas, "ports": ports.join(",") }));
        }
    }

    rows
}

/// The body of `POST /api/v1/stacks/{id}/swarm/deploy`.
pub(super) fn deploy_body(revision: Option<i64>) -> Result<Value> {
    Ok(serde_json::to_value(SwarmDeployInput { revision })?)
}

/// A plain line diff (longest common subsequence).
pub(super) fn diff_lines(a: &str, b: &str) -> Vec<String> {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let mut lcs = vec![vec![0usize; b.len() + 1]; a.len() + 1];

    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
        }
    }

    let (mut i, mut j, mut out) = (0, 0, Vec::new());

    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            out.push(format!(" {}", a[i]));
            i += 1;
            j += 1;
        } else if j < b.len() && (i == a.len() || lcs[i][j + 1] >= lcs[i + 1][j]) {
            out.push(format!("+{}", b[j]));
            j += 1;
        } else {
            out.push(format!("-{}", a[i]));
            i += 1;
        }
    }

    out
}
