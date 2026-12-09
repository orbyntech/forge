//! Running `docker compose` with a fixed argument list and a cleared environment.

use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::error::{AgentError, AgentResult};
use crate::stacks::stack_auth::DockerConfig;

pub(super) const PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
pub(super) const COMPOSE_FILE: &str = "compose.yaml";
pub(super) const ENV_FILE: &str = ".env";
/// Most log output returned at once.
pub(super) const MAX_LOG_BYTES: usize = 512 * 1024;
pub(super) const SHORT: Duration = Duration::from_secs(120);
pub(super) const LONG: Duration = Duration::from_secs(30 * 60);

/// `docker compose -p <project> --project-directory <dir> -f <dir>/compose.yaml <args>`.
pub(super) async fn compose(project: &str, dir: &str, args: &[&str], timeout: Duration) -> AgentResult<String> {
    compose_with(project, dir, args, timeout, None).await
}

/// [`compose`] with registry credentials in a temporary `DOCKER_CONFIG`.
pub(super) async fn compose_with(
    project: &str,
    dir: &str,
    args: &[&str],
    timeout: Duration,
    auth: Option<&DockerConfig>,
) -> AgentResult<String> {
    let file = format!("{dir}/{COMPOSE_FILE}");

    // Not `is_file`: that follows links, and Compose runs as root.
    let regular = |p: &str| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_file());
    if !regular(&file) {
        return Err(AgentError::not_found(format!(
            "this stack is not deployed on the node ({file} is missing or not a regular file)"
        )));
    }

    let mut argv: Vec<&str> =
        vec!["compose", "--ansi", "never", "-p", project, "--project-directory", dir, "-f", &file];
    let env_file = format!("{dir}/{ENV_FILE}");
    if std::fs::symlink_metadata(&env_file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(AgentError::failed(format!("{env_file} is a symbolic link; deploy the stack again")));
    }

    if regular(&env_file) {
        argv.extend(["--env-file", &env_file]);
    }

    argv.extend_from_slice(args);
    let config = auth.map(|a| a.path().to_string_lossy().into_owned());
    let env: Vec<(&str, &str)> = config.as_deref().map(|c| ("DOCKER_CONFIG", c)).into_iter().collect();

    run_env("docker", &argv, timeout, &env).await
}

pub(crate) async fn run(cmd: &str, args: &[&str], timeout: Duration) -> AgentResult<String> {
    run_env(cmd, args, timeout, &[]).await
}

/// [`run`] with extra environment variables (`DOCKER_CONFIG`).
async fn run_env(cmd: &str, args: &[&str], timeout: Duration, env: &[(&str, &str)]) -> AgentResult<String> {
    let child = Command::new(cmd)
        .args(args)
        .env_clear()
        .env("PATH", PATH)
        .env("HOME", "/root")
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(timeout, child)
        .await
        .map_err(|_| {
            AgentError::failed(format!("docker {} timed out", args.iter().find(|a| !a.starts_with('-')).unwrap_or(&"")))
        })?
        .map_err(|e| AgentError::io(cmd, e))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();

    if out.status.success() {
        Ok(stdout)
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(AgentError::failed(format!("docker compose failed: {}", compose_error(&err))))
    }
}

/// The reason from Compose's stderr. Progress and status lines (image
/// layers, `Container … Started`) are indented; messages and errors are not,
/// so those are kept. Without any, the last lines stand in.
pub(super) fn compose_error(stderr: &str) -> String {
    let messages: Vec<&str> =
        stderr.lines().filter(|l| !l.is_empty() && !l.starts_with(char::is_whitespace)).map(str::trim_end).collect();

    if messages.is_empty() {
        last_lines(stderr.trim(), 20)
    } else {
        messages[messages.len().saturating_sub(10)..].join("\n")
    }
}

pub(super) fn last_lines(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// The first Compose release that reads a network's `gw_priority`, which
/// the cluster network attachment sets.
pub(super) const GW_PRIORITY_COMPOSE: (u32, u32, u32) = (2, 33, 1);

/// Checks that Compose is installed and, when `tree` sets a network's
/// `gw_priority`, new enough to honour it: an older one would fail the
/// deploy with a schema error that does not name the cause.
pub(super) async fn compose_available(tree: &serde_json::Value) -> AgentResult<()> {
    let version = run("docker", &["compose", "version", "--short"], SHORT).await.map_err(|_| {
        AgentError::unsupported(
            "the Docker Compose plugin is not installed on this node; install Docker Engine from the App Store",
        )
    })?;

    if uses_gw_priority(tree) && parse_version(&version).is_some_and(|v| v < GW_PRIORITY_COMPOSE) {
        let (a, b, c) = GW_PRIORITY_COMPOSE;

        return Err(AgentError::failed(format!(
            "this node has Docker Compose {}; the cluster network needs {a}.{b}.{c} or newer. Update Docker on the node, \
             or set `x-forge.mesh: false` on the stack",
            version.trim()
        )));
    }

    Ok(())
}

/// Whether any service attaches a network with `gw_priority`.
pub(super) fn uses_gw_priority(tree: &serde_json::Value) -> bool {
    tree.get("services").and_then(serde_json::Value::as_object).is_some_and(|svcs| {
        svcs.values().any(|svc| {
            svc.get("networks")
                .and_then(serde_json::Value::as_object)
                .is_some_and(|nets| nets.values().any(|n| n.get("gw_priority").is_some()))
        })
    })
}

/// `2.33.1`, `v2.29.7-desktop.1` as (major, minor, patch); `None` when
/// unreadable, which never blocks a deploy.
pub(super) fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().trim_start_matches('v');
    let mut parts = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(str::parse::<u32>);

    Some((parts.next()?.ok()?, parts.next()?.ok()?, parts.next().and_then(Result::ok).unwrap_or(0)))
}
