//! Waiting until a deployed stack is up, when some of its services are tasks
//! that end (D-353). `docker compose up --wait` takes a container that ended
//! without an error for a failure, unless another service waits for it.

use std::collections::BTreeSet;
use std::time::Duration;

use forge_catalog::stacks::is_one_off;
use serde_json::Value;

use super::*;
use crate::stacks::error::{StacksError, StacksResult};

/// As long as `--wait-timeout` gives the other stacks.
const DEADLINE: Duration = Duration::from_secs(600);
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
    /// Those that may end.
    tasks: BTreeSet<String>,
}

impl Expected {
    /// For a deploy of `chosen`, or of the whole `tree` when that is empty.
    pub(super) fn new(tree: &Value, chosen: &[String], tasks: BTreeSet<String>) -> Self {
        let wanted = if chosen.is_empty() {
            tree["services"].as_object().into_iter().flatten().map(|(name, _)| name.clone()).collect()
        } else {
            chosen.iter().cloned().collect()
        };

        Self { wanted, tasks }
    }
}

/// The services of `tree` that are tasks.
pub(super) fn one_offs(tree: &Value) -> BTreeSet<String> {
    let services = tree["services"].as_object().into_iter().flatten();

    services.map(|(name, _)| name).filter(|name| is_one_off(tree, name)).cloned().collect()
}

/// Reads `rows` (see [`ps`]) as `--wait` does: up when every container runs
/// and is healthy, if it has a health check. A task may also have ended with
/// exit code 0.
pub(super) fn progress(rows: &[Value], of: &Expected) -> Progress {
    let mut out = Progress::Up;

    for r in rows {
        let name = r["name"].as_str().unwrap_or("?");
        let Some(service) = r["service"].as_str().filter(|s| of.wanted.contains(*s)) else { continue };

        match (r["state"].as_str(), r["health"].as_str()) {
            (Some("running"), Some("unhealthy")) => {
                return Progress::Failed(format!("container {name} is unhealthy"));
            }
            // Without a health check, running is all there is to know.
            (Some("running"), None | Some("" | "healthy")) => {}
            (Some("exited" | "dead"), _) => {
                let code = r["exit_code"].as_i64().unwrap_or(-1);

                if code != 0 || !of.tasks.contains(service) {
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
    let up = async {
        loop {
            match progress(&ps(project, dir).await?, of) {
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
        let tasks = one_offs(&tree);
        assert_eq!(tasks, BTreeSet::from(["task".to_owned()]));
        let of = Expected::new(&tree, &[], tasks);
        let seen = |web: Value, task: Value| progress(&[web, task], &of);
        let done = || row("task", "exited", 0, "");

        assert_eq!(seen(row("web", "running", 0, "healthy"), done()), Progress::Up);
        assert_eq!(seen(row("web", "running", 0, ""), row("task", "running", 0, "")), Progress::Up, "still at work");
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

        assert_eq!(progress(&[done()], &of), Progress::Up, "a stack of tasks only");
        let other = [done(), row("old", "exited", 1, "")];
        assert_eq!(progress(&other, &of), Progress::Up, "not part of this deploy");
    }
}
