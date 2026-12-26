//! Jobs in words. Reads a few named fields of a job's payload and nothing
//! else: the rest can hold secrets.

mod command;
mod steps;
#[cfg(test)]
mod tests;

use forge_core::activity::{
    Activity, ActivityCategory as Cat, ActivitySeverity as Severity, ActivitySource, JobActivity,
};
use forge_core::model::Job;
use forge_core::{Action, DeploymentId, EntityKind, EntityRef, WorkspaceId};
use serde_json::Value;

use crate::directory::{Directory, Place};

pub(crate) use steps::{rollout_stage, step_label};

/// Longest error shown on a line, in characters; the job has the rest.
const MAX_ERROR: usize = 240;

/// Whether jobs of this kind have a title of their own.
#[must_use]
pub fn describes(kind: &str) -> bool {
    matches!(
        kind,
        "app.action"
            | "deploy.rollout"
            | "stack.action"
            | "stack.rollout"
            | "swarm.stack"
            | "swarm.service"
            | "swarm.member"
            | "docker.op"
            | "docker.endpoint.enable"
            | "docker.endpoint.disable"
            | "package.action"
            | "package.versions"
            | "agent.command"
            | "agent.update"
            | "agent.rollout"
            | "node.bootstrap"
            | "diagnostics.sleep"
    )
}

/// The string field `key`, or `""`.
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn id<T: std::str::FromStr>(v: &Value, key: &str) -> Option<T> {
    v.get(key).and_then(Value::as_str).and_then(|s| s.parse().ok())
}

/// `name` unless it is a container id, which says nothing to people.
fn safe_name(name: &str) -> Option<&str> {
    let is_id = name.len() >= 12 && name.bytes().all(|b| b.is_ascii_hexdigit());

    (!name.is_empty() && !is_id).then_some(name)
}

fn package_name(slug: &str) -> String {
    forge_catalog::find(slug).map_or_else(|| slug.to_owned(), |p| p.name.to_owned())
}

fn verb(action: &str) -> String {
    match action {
        "status" => "Check".into(),
        "logs" | "follow" => "Read the logs of".into(),
        "upgrade" => "Update".into(),
        "uninstall" | "down" => "Remove".into(),
        "versions" => "Read the versions of".into(),
        "" => "Change".into(),
        other => steps::sentence(&other.replace('_', " ")),
    }
}

/// The name of an action that is a string or an object tagged `kind`.
fn action_name(p: &Value) -> &str {
    p.get("action").map_or("", |a| a.as_str().unwrap_or_else(|| text(a, "kind")))
}

/// Whether nobody asked for the job: it only reads.
pub(crate) fn is_background(job: &Job, action: Option<Action>) -> bool {
    match job.kind.as_str() {
        // Its handler asks for `view` because every node's update is
        // authorized on its own.
        "agent.rollout" => false,
        "agent.command"
            if matches!(job.payload.pointer("/command/type").and_then(Value::as_str), Some("processes" | "names")) =>
        {
            true
        }
        _ => matches!(action, Some(Action::View | Action::ServerManage)),
    }
}

/// The first line of `error`, shortened, and the step it names.
pub(crate) fn short_error(error: &str) -> (Option<&str>, String) {
    let (step, rest) = error
        .strip_prefix("step `")
        .and_then(|r| r.split_once("`: "))
        .map_or((None, error), |(step, rest)| (Some(step), rest));
    let line = rest.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("failed without a reason");
    let mut out: String = line.chars().take(MAX_ERROR).collect();

    if line.chars().count() > MAX_ERROR {
        out.push('…');
    }

    (step, out)
}

/// What stays the same while a job runs, and the rollout it runs.
#[derive(Debug, Clone)]
pub(crate) struct Described {
    pub activity: Activity,
    pub deployment: Option<DeploymentId>,
}

/// Puts `job` in words. Status, step and times are the caller's.
pub(crate) async fn describe(job: &Job, action: Option<Action>, dir: &Directory) -> Described {
    let p = &job.payload;
    let mut place = Place { visible_to: vec![EntityRef::new(EntityKind::Job, job.id)], ..Place::default() };
    let mut deployment = None;
    let mut detail = None;

    if let Some(dep) = id(p, "deployment_id") {
        deployment = Some(dep);

        if let Some(d) = dir.deployment(dep).await {
            detail = Some(format!("release {}", d.release_number));
            dir.at_service(&mut place, d.service_id).await;
        }
    }

    if let Some(s) = id(p, "service_id") {
        dir.at_service(&mut place, s).await;
    }

    if let Some(s) = id(p, "stack_id") {
        dir.at_stack(&mut place, s).await;
    }

    if place.visible_to.len() == 1 && job.resource.kind == EntityKind::Environment {
        dir.at(&mut place, &job.resource).await;
    }

    let node = id(p, "server_id")
        .or_else(|| (job.resource.kind == EntityKind::Server).then(|| job.resource.id.parse().ok()).flatten());

    if let Some(n) = node {
        dir.at_node(&mut place, n).await;
    }

    let (title, category) = title(job, &place, dir).await;

    // An endpoint belongs to the workspace and can serve any environment, so
    // a view of its edge node alone is not enough.
    if matches!(category, Cat::Site | Cat::Certificate) {
        place.visible_to.push(workspace(job.workspace_id));
    }

    let activity = Activity {
        id: format!("job:{}", job.id),
        at: job.updated_at,
        category,
        severity: Severity::Info,
        title,
        detail,
        background: is_background(job, action),
        service: place.service,
        stack: place.stack,
        node: place.node,
        environment: place.environment,
        actor: dir.person(&job.principal).await,
        source: ActivitySource::Job(JobActivity {
            job_id: job.id,
            kind: job.kind.clone(),
            status: job.status,
            step: None,
            step_label: None,
            created_at: job.created_at,
            started_at: None,
            finished_at: None,
            error: None,
        }),
        visible_to: place.visible_to,
    };

    Described { activity, deployment }
}

/// The condition for something that belongs to a whole workspace.
pub(crate) fn workspace(ws: Option<WorkspaceId>) -> EntityRef {
    ws.map_or_else(EntityRef::platform, EntityRef::workspace)
}

async fn title(job: &Job, place: &Place, dir: &Directory) -> (String, Cat) {
    let p = &job.payload;
    let service = place.service.as_ref().map_or("a service", |s| s.name.as_str());
    let stack = place.stack.as_ref().map_or_else(
        || Some(text(p, "stack_name")).filter(|n| !n.is_empty()).unwrap_or("a stack"),
        |s| s.name.as_str(),
    );

    match job.kind.as_str() {
        "app.action" => {
            let action = text(p, "action");
            let category = if action == "deploy" { Cat::Deploy } else { Cat::Service };

            (format!("{} {service}", verb(action)), category)
        }
        "deploy.rollout" => (format!("Deploy {service}"), Cat::Deploy),
        "swarm.service" => (format!("{} {service}", verb(action_name(p))), Cat::Deploy),
        "stack.rollout" => (format!("Deploy {stack}"), Cat::Deploy),
        "swarm.stack" => (format!("{} {stack}", verb(action_name(p))), Cat::Deploy),
        "stack.action" => match text(p, "op") {
            "deploy" => (format!("Deploy {stack}"), Cat::Deploy),
            "service" => (format!("{} {} of {stack}", verb(text(p, "action")), text(p, "service")), Cat::Service),
            "ps" => (format!("Check {stack}"), Cat::Service),
            op => (format!("{} {stack}", verb(op)), Cat::Service),
        },
        "swarm.member" => {
            (if text(p, "action") == "leave" { "Leave the swarm" } else { "Join the swarm" }.into(), Cat::Node)
        }
        "docker.op" => (docker_op(&p["op"]), Cat::Container),
        "docker.endpoint.enable" => ("Open the Docker endpoint".into(), Cat::Node),
        "docker.endpoint.disable" => ("Close the Docker endpoint".into(), Cat::Node),
        "package.versions" => (format!("Read the versions of {}", package_name(text(p, "package"))), Cat::Package),
        "package.action" => {
            let version = Some(text(p, "version")).filter(|v| !v.is_empty() && text(p, "action") == "install");
            let name = package_name(text(p, "package"));

            let what = verb(text(p, "action"));

            (version.map_or_else(|| format!("{what} {name}"), |v| format!("{what} {name} {v}")), Cat::Package)
        }
        "agent.command" => command::command(&p["command"]),
        "agent.update" => ("Update the agent".into(), Cat::Node),
        "agent.rollout" => {
            let nodes = p["server_ids"].as_array().map_or(0, Vec::len);

            (
                if nodes == 0 { "Update the agents".into() } else { format!("Update the agents of {nodes} nodes") },
                Cat::Node,
            )
        }
        "node.bootstrap" => {
            let host =
                Some(text(p, "hostname")).filter(|h| !h.is_empty()).unwrap_or_else(|| text(&p["target"], "host"));

            let into = match id(p, "cluster_id") {
                Some(c) => dir.cluster(c).await,
                None => None,
            };

            (into.map_or_else(|| format!("Add node {host}"), |c| format!("Add node {host} to {c}")), Cat::Node)
        }
        "diagnostics.sleep" => ("Test the job queue".into(), Cat::Other),
        other => (steps::sentence(&other.replace(['.', '_'], " ")), Cat::Other),
    }
}

fn docker_op(op: &Value) -> String {
    let name = safe_name(text(op, "image")).or_else(|| safe_name(text(op, "name"))).unwrap_or("");

    let what = match text(op, "op") {
        "image_pull" => "Pull image",
        "image_push" => "Push image",
        "image_prune" => return "Remove unused images".into(),
        "volume_prune" => return "Remove unused volumes".into(),
        "network_prune" => return "Remove unused networks".into(),
        other => return steps::sentence(&other.replace('_', " ")),
    };

    format!("{what} {name}").trim_end().to_owned()
}
