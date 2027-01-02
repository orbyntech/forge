//! Waiting until a deployed stack is up, when some of its services are tasks
//! that end (D-353). `docker compose up --wait` takes a container that ended
//! without an error for a failure, unless another service waits for it.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use forge_catalog::stacks::is_one_off;
use serde_json::Value;

use super::*;
use crate::stacks::error::{StacksError, StacksResult};

/// As long as `--wait-timeout` gives the other stacks.
const DEADLINE: Duration = Duration::from_secs(600);
/// How long a deploy waits for a task that must not start again. One that
/// still works then may be a service all the same: the deploy goes on. Shorter
/// than [`DEADLINE`], which is a failure.
const TASK: Duration = Duration::from_secs(570);
/// The same for `restart: on-failure`, which many services use as well: long
/// enough to see one that fails at once.
const PERHAPS_A_TASK: Duration = Duration::from_secs(30);
const EVERY: Duration = Duration::from_secs(2);

/// What the containers of a stack say about its deploy.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Progress {
    Up,
    Waiting,
    Failed(String),
}

/// The services a deploy waits for.
#[derive(Debug)]
pub(super) struct Expected {
    /// Those it starts; others of the stack may be stopped on purpose.
    wanted: BTreeSet<String>,
    /// Those that may end, and how long to wait for it.
    tasks: BTreeMap<String, Duration>,
}

impl Expected {
    /// For a deploy of `chosen`, or of the whole `tree` when that is empty.
    pub(super) fn new(tree: &Value, chosen: &[String], tasks: BTreeMap<String, Duration>) -> Self {
        let wanted = if chosen.is_empty() {
            tree["services"].as_object().into_iter().flatten().map(|(name, _)| name.clone()).collect()
        } else {
            chosen.iter().cloned().collect()
        };

        Self { wanted, tasks }
    }
}

/// The services of `tree` that are tasks, and how long to wait for their end.
/// One that publishes ports serves somebody: running is enough.
pub(super) fn one_offs(tree: &Value) -> BTreeMap<String, Duration> {
    let services = tree["services"].as_object().into_iter().flatten();

    services
        .filter(|(name, _)| is_one_off(tree, name))
        .map(|(name, s)| {
            let serves = s["ports"].as_array().is_some_and(|p| !p.is_empty());
            let retries = s["restart"].as_str().is_some_and(|r| r.starts_with("on-failure"));

            let patience = match (serves, retries) {
                (true, _) => Duration::ZERO,
                (false, true) => PERHAPS_A_TASK,
                (false, false) => TASK,
            };

            (name.clone(), patience)
        })
        .collect()
}

/// Reads `rows` (see [`ps`]) as `--wait` does: up when every container runs
/// and is healthy, if it has a health check. A task has to end with exit code
/// 0; after `waited` longer than its patience it may also still run.
pub(super) fn progress(rows: &[Value], of: &Expected, waited: Duration) -> Progress {
    let mut out = Progress::Up;

    for r in rows {
        let name = r["name"].as_str().unwrap_or("?");
        let Some(service) = r["service"].as_str().filter(|s| of.wanted.contains(*s)) else { continue };

        match (r["state"].as_str(), r["health"].as_str()) {
            (Some("running"), Some("unhealthy")) => {
                return Progress::Failed(format!("container {name} is unhealthy"));
            }
            // Whoever checks its health does not wait for its end.
            (Some("running"), Some("healthy")) => {}
            // Without a health check, running is all there is to know.
            (Some("running"), None | Some("")) => {
                if of.tasks.get(service).is_some_and(|patience| waited < *patience) {
                    out = Progress::Waiting;
                }
            }
            (Some("exited" | "dead"), _) => {
                let code = r["exit_code"].as_i64().unwrap_or(-1);

                if code != 0 || !of.tasks.contains_key(service) {
                    return Progress::Failed(format!("container {name} exited ({code})"));
                }
            }
            _ => out = Progress::Waiting,
        }
    }

    out
}

/// Waits until the stack is up, up to [`DEADLINE`].
pub(super) async fn until_up(project: &str, dir: &str, of: &Expected) -> StacksResult<()> {
    let start = tokio::time::Instant::now();

    let up = async {
        loop {
            let waited = start.elapsed();

            match progress(&ps(project, dir).await?, of, waited) {
                Progress::Up => return Ok(()),
                Progress::Failed(reason) => return Err(StacksError::Compose { reason }),
                Progress::Waiting => tokio::time::sleep(EVERY).await,
            }
        }
    };

    let late = || StacksError::TimedOut { command: "compose up".to_owned() };

    tokio::time::timeout(DEADLINE, up).await.unwrap_or_else(|_| Err(late()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn row(service: &str, state: &str, code: i64, health: &str) -> Value {
        json!({ "service": service, "name": format!("p-{service}-1"), "state": state, "exit_code": code, "health": health })
    }

    #[test]
    fn a_finished_task_does_not_fail_a_deploy() {
        let tree = json!({ "services": { "web": {}, "task": { "restart": "no" } } });
        let of = Expected::new(&tree, &[], one_offs(&tree));
        let seen = |web: Value, task: Value| progress(&[web, task], &of, Duration::ZERO);
        let done = || row("task", "exited", 0, "");

        assert_eq!(seen(row("web", "running", 0, "healthy"), done()), Progress::Up);
        assert_eq!(seen(row("web", "running", 0, "starting"), done()), Progress::Waiting);
        assert_eq!(seen(row("web", "created", 0, ""), done()), Progress::Waiting);
        assert_eq!(seen(row("web", "restarting", 1, ""), done()), Progress::Waiting);

        for (web, task, why) in [
            (row("web", "exited", 0, ""), done(), "container p-web-1 exited (0)"),
            (row("web", "running", 0, "unhealthy"), done(), "container p-web-1 is unhealthy"),
            (row("web", "running", 0, ""), row("task", "exited", 3, ""), "container p-task-1 exited (3)"),
        ] {
            assert_eq!(seen(web, task), Progress::Failed(why.into()));
        }

        assert_eq!(progress(&[done()], &of, Duration::ZERO), Progress::Up, "a stack of tasks only");
        let other = [done(), row("old", "exited", 1, "")];
        assert_eq!(progress(&other, &of, Duration::ZERO), Progress::Up, "not part of this deploy");
    }

    /// A migration that fails after a while must not look like a good release.
    #[test]
    fn a_deploy_waits_for_its_tasks() {
        let tree = json!({ "services": {
            "web": {},
            "migrate": {},
            "seed": { "restart": "no", "depends_on": { "migrate": { "condition": "service_completed_successfully" } } },
            "worker": { "restart": "on-failure:3" },
            "api": { "restart": "no", "ports": ["8080:80"] },
        } });
        let tasks = one_offs(&tree);
        assert_eq!(tasks.keys().collect::<Vec<_>>(), ["api", "migrate", "seed", "worker"]);
        let of = Expected::new(&tree, &[], tasks);
        let running = |service: &str, health: &str, waited: Duration| {
            progress(&[row("web", "running", 0, ""), row(service, "running", 0, health)], &of, waited)
        };

        for task in ["migrate", "seed"] {
            assert_eq!(running(task, "", Duration::ZERO), Progress::Waiting, "{task} still works");
            assert_eq!(running(task, "", PERHAPS_A_TASK), Progress::Waiting, "{task} still works");
            assert_eq!(running(task, "", TASK), Progress::Up, "{task} may be a service after all");
        }

        assert_eq!(running("worker", "", Duration::ZERO), Progress::Waiting);
        assert_eq!(running("worker", "", PERHAPS_A_TASK), Progress::Up);
        assert_eq!(running("api", "", Duration::ZERO), Progress::Up, "it serves a port");
        assert_eq!(running("seed", "healthy", Duration::ZERO), Progress::Up, "it has a health check");
        assert!(TASK < DEADLINE);
    }
}
