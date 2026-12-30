//! Stack operations: deploy, down and the rest of `run_op`.

use std::path::Path;

use forge_catalog::stacks::{STACKS_DIR, StackOp, StackPart, render_env, to_yaml};
use serde_json::{Value, json};

use super::*;
use crate::error::AgentResult;
use crate::private_file::write_private;
use crate::stacks::error::{StacksError, StacksResult};
use crate::stacks::stack_auth::DockerConfig;

/// Runs one stack operation (validated first).
pub async fn run_op(op: &StackOp) -> AgentResult<Value> {
    Ok(stack_op(op).await?)
}

async fn stack_op(op: &StackOp) -> StacksResult<Value> {
    op.validate().map_err(StacksError::Rejected)?;

    match op {
        StackOp::Deploy { part, services, pull, registry_auths } => {
            let auth = DockerConfig::create(registry_auths)?;

            deploy(part, services, *pull, auth.as_ref()).await
        }
        StackOp::Ps { project, dir } => ps(project, dir).await.map(|s| json!({ "services": s })),
        StackOp::Service { project, dir, action, services, registry_auths } => {
            let mut args = vec![action.as_str()];
            args.extend(services.iter().map(String::as_str));
            let t = if action == "pull" { LONG } else { SHORT };
            let auth = DockerConfig::create(registry_auths)?;
            compose_with(project, dir, &args, t, auth.as_ref()).await?;
            drop(auth);
            ps(project, dir).await.map(|s| json!({ "services": s }))
        }
        StackOp::Down { project, dir, volumes } => down(project, dir, *volumes).await,
        StackOp::Logs { project, dir, service, tail } => {
            let tail = (*tail).clamp(1, 10_000).to_string();
            let out =
                compose(project, dir, &["logs", "--no-color", "--timestamps", "--tail", &tail, service], SHORT).await?;
            let start = out.len().saturating_sub(MAX_LOG_BYTES);
            let start = (start..out.len()).find(|i| out.is_char_boundary(*i)).unwrap_or(out.len());
            Ok(json!({ "logs": &out[start..] }))
        }
    }
}

/// The cluster zone of this node's `names.json` (the one that is not a
/// reverse zone), if forge-dns has records here.
async fn cluster_zone() -> Option<String> {
    let text = tokio::fs::read_to_string(crate::fabric::host_names::records_path()).await.ok()?;
    let r: forge_catalog::names::Records = serde_json::from_str(&text).ok()?;

    r.zones.into_iter().find(|z| !z.ends_with(".in-addr.arpa"))
}

/// Fills the search domains of a part's `dns` from the node's zone:
/// `<stack>.<env>.<zone>`, `<env>.<zone>`, `<zone>`.
async fn with_search(part: &StackPart) -> StackPart {
    let mut part = part.clone();

    let Some(dns) = part.dns.as_mut().filter(|d| d.search.is_empty()) else { return part };
    let Some(zone) = cluster_zone().await else { return part };

    let (Some(stack), Some(env)) =
        (forge_catalog::names::label_from(&part.stack), forge_catalog::names::label_from(&part.environment))
    else {
        return part;
    };

    dns.search = vec![format!("{stack}.{env}.{zone}"), format!("{env}.{zone}"), zone];

    part
}

pub(super) async fn deploy(
    part: &StackPart,
    services: &[String],
    pull: bool,
    auth: Option<&DockerConfig>,
) -> StacksResult<Value> {
    let part = &with_search(part).await;
    let (tree, ports) = part.prepare().map_err(StacksError::Rejected)?;
    recheck_links(&tree, part)?;
    compose_available(&tree).await?;
    ensure_dir(&part.dir)?;
    write_private(Path::new(&format!("{}/{COMPOSE_FILE}", part.dir)), &to_yaml(&tree))?;
    write_private(Path::new(&format!("{}/{ENV_FILE}", part.dir)), &render_env(&part.env))?;
    let project = part.project();
    let mut args = vec!["up", "--detach", "--no-build", "--remove-orphans", "--pull"];
    args.push(if pull { "always" } else { "missing" });

    // Compose's own wait fails as soon as a container ends, also one of a
    // task that did its work.
    let tasks = wait::one_offs(&tree);

    if tasks.is_empty() {
        args.extend(["--wait", "--wait-timeout", "600"]);
    }

    args.extend(services.iter().map(String::as_str));
    let mut up = compose_with(&project, &part.dir, &args, LONG, auth).await.map(drop);

    if up.is_ok() && !tasks.is_empty() {
        up = wait::until_up(&project, &part.dir, &wait::Expected::new(&tree, services, tasks)).await;
    }

    let status = ps(&project, &part.dir).await.unwrap_or_default();
    up.map_err(|e| StacksError::DeployFailed { source: Box::new(e), services: summary(&status) })?;

    Ok(json!({ "services": status, "ports": ports }))
}

/// Removes a stack's folder below `base` when it is empty, then that of its
/// environment. Data somebody put there stays, as does a chosen folder.
pub(super) fn remove_empty(base: &Path, dir: &Path) {
    for d in [Some(dir), dir.parent()].into_iter().flatten() {
        // `remove_dir` refuses a folder that holds something.
        if d == base || !d.starts_with(base) || std::fs::remove_dir(d).is_err() {
            return;
        }
    }
}

async fn down(project: &str, dir: &str, volumes: bool) -> StacksResult<Value> {
    let file = format!("{dir}/{COMPOSE_FILE}");
    if Path::new(&file).is_file() {
        let mut args = vec!["down", "--remove-orphans"];

        if volumes {
            args.push("--volumes");
        }

        compose(project, dir, &args, LONG).await?;
    }

    for f in [COMPOSE_FILE, ENV_FILE] {
        let _ = std::fs::remove_file(format!("{dir}/{f}"));
    }

    remove_empty(Path::new(STACKS_DIR), Path::new(dir));

    Ok(json!({ "down": true, "volumes_removed": volumes }))
}
