//! The containers behind one service on one node, as its agent last listed
//! them, and what they say about the service: one state for the instance and
//! the result of Forge's default check (D-352).

use serde::{Deserialize, Serialize};

use crate::ServiceId;

/// How long a state a node reported counts as current. Agents repeat their
/// lists every minute, so this allows for a few lost ones.
pub const STATE_FRESH_MS: i64 = 5 * 60 * 1000;

/// The state of an instance whose node has no container for it.
pub const STATE_MISSING: &str = "missing";

/// The state of a one-off task that ended without an error (a migration
/// another service waits for): it is done, not down.
pub const STATE_COMPLETED: &str = "completed";

const RUNNING: &str = "running";
const UNHEALTHY: &str = "unhealthy";

/// One container of a service.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ServiceCopy {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub container_id: String,
    /// Docker's word: `running`, `exited`, `restarting`, ….
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub exit_code: Option<i64>,
    /// The image's `HEALTHCHECK`: `healthy`, `unhealthy`, `starting`, or
    /// empty without one (and from agents that do not send it).
    #[serde(default)]
    pub health: String,
}

impl ServiceCopy {
    /// Why this copy fails the default check; `None` when it passes.
    fn problem(&self) -> Option<String> {
        if self.state != RUNNING {
            return Some(format!("is {}", if self.state.is_empty() { "not running" } else { &self.state }));
        }

        (self.health == UNHEALTHY).then(|| "is unhealthy: its image HEALTHCHECK fails".to_owned())
    }

    /// Ended without a known error: older agents send no exit code.
    fn finished(&self) -> bool {
        self.state == "exited" && self.exit_code.unwrap_or(0) == 0
    }
}

/// Every container of a service on one node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceCopies {
    pub service: ServiceId,
    pub copies: Vec<ServiceCopy>,
    /// The service is a one-off task: it is done once it ended without an
    /// error, not down.
    pub one_off: bool,
}

/// What the default check says about a service on one node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopiesCheck {
    Passing,
    /// With the reason.
    Failing(String),
    /// A one-off task that ended without an error: nothing to check.
    Finished,
}

impl ServiceCopies {
    /// The copy that speaks for the service: the first that does not run,
    /// so one stopped copy of several is visible.
    fn speaking(&self) -> Option<&ServiceCopy> {
        self.copies.iter().find(|c| c.state != RUNNING).or_else(|| self.copies.first())
    }

    /// A one-off task whose every container ended without an error.
    fn completed(&self) -> bool {
        self.one_off && !self.copies.is_empty() && self.copies.iter().all(ServiceCopy::finished)
    }

    /// The instance's state and exit code: Docker's word, [`STATE_MISSING`]
    /// without a container, or [`STATE_COMPLETED`].
    #[must_use]
    pub fn state(&self) -> (String, Option<i64>) {
        if self.completed() {
            return (STATE_COMPLETED.to_owned(), self.copies.first().and_then(|c| c.exit_code));
        }

        self.speaking().map_or_else(|| (STATE_MISSING.to_owned(), None), |c| (c.state.clone(), c.exit_code))
    }

    /// The containers checked, as one name: it changes when one is replaced.
    #[must_use]
    pub fn generation(&self) -> String {
        let mut ids: Vec<String> = self.copies.iter().map(|c| c.container_id.chars().take(12).collect()).collect();
        ids.sort_unstable();

        ids.join(",")
    }

    /// Forge's default check: every copy runs and none is `unhealthy`.
    #[must_use]
    pub fn check(&self) -> CopiesCheck {
        if self.copies.is_empty() {
            return CopiesCheck::Failing("the container doesn't exist".into());
        }

        if self.completed() {
            return CopiesCheck::Finished;
        }

        let bad: Vec<(&ServiceCopy, String)> = self.copies.iter().filter_map(|c| c.problem().map(|p| (c, p))).collect();

        match bad.first() {
            None => CopiesCheck::Passing,
            Some((_, why)) if self.copies.len() == 1 => CopiesCheck::Failing(format!("the container {why}")),
            Some((copy, why)) => {
                CopiesCheck::Failing(format!("{} of {} containers: {} {why}", bad.len(), self.copies.len(), copy.name))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(name: &str, state: &str, health: &str) -> ServiceCopy {
        ServiceCopy { name: name.into(), state: state.into(), health: health.into(), ..ServiceCopy::default() }
    }

    fn of(copies: Vec<ServiceCopy>) -> ServiceCopies {
        ServiceCopies { service: ServiceId::new(), copies, one_off: false }
    }

    #[test]
    fn one_stopped_copy_speaks_for_the_service() {
        let c = of(vec![copy("web-1", "running", ""), copy("web-2", "exited", "")]);
        assert_eq!(c.state().0, "exited");
        assert_eq!(c.check(), CopiesCheck::Failing("1 of 2 containers: web-2 is exited".into()));
        let c = of(vec![copy("web-1", "running", "healthy"), copy("web-2", "running", "starting")]);
        assert_eq!((c.state().0.as_str(), c.check()), ("running", CopiesCheck::Passing));
    }

    #[test]
    fn no_container_is_missing_and_failing() {
        let c = of(Vec::new());
        assert_eq!(c.state(), (STATE_MISSING.to_owned(), None));
        assert_eq!(c.check(), CopiesCheck::Failing("the container doesn't exist".into()));
    }

    #[test]
    fn an_unhealthy_container_runs_but_fails() {
        let c = of(vec![copy("web-1", "running", "unhealthy")]);
        assert_eq!(c.state().0, "running");
        assert!(matches!(c.check(), CopiesCheck::Failing(why) if why.contains("HEALTHCHECK")));
    }

    #[test]
    fn a_one_off_task_is_done_only_after_a_clean_end() {
        let ended = |code| ServiceCopy { exit_code: Some(code), ..copy("migrate-1", "exited", "") };
        let task = |code| ServiceCopies { one_off: true, ..of(vec![ended(code)]) };
        assert_eq!((task(0).check(), task(0).state().0.as_str()), (CopiesCheck::Finished, STATE_COMPLETED));
        assert_eq!(task(1).state().0, "exited");
        assert!(matches!(task(1).check(), CopiesCheck::Failing(_)));
        assert!(matches!(of(vec![ended(0)]).check(), CopiesCheck::Failing(_)), "a service that ended is down");
    }
}
