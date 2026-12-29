//! Watches a copy that was just deployed in place: a program that ends
//! again and again is a failed deploy, although the node started it.

use std::time::Duration;

use forge_catalog::deploy::Program;
use forge_core::model::Service;
use forge_jobs::{StepContext, StepError};
use serde::Deserialize;
use serde_json::Value;

use super::{AppJob, Payload, build_spec, retry};

/// Pause between two looks.
const EVERY: Duration = Duration::from_secs(1);
/// Looks in a row at the same start before the copy counts as running.
const STEADY: u32 = 5;
/// Looks after which a copy that still restarts has failed.
const LOOKS: u32 = 30;
const PROBE_WAIT: Duration = Duration::from_secs(20);

/// What the looks at a program say so far.
#[derive(Debug, Default)]
struct Looks {
    run: Option<String>,
    steady: u32,
    exit_code: Option<i64>,
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// It runs, or it did its work and ended.
    Good,
    /// It ended with this exit code and does not start again.
    Ended(i64),
    /// Look again.
    Open,
}

impl Looks {
    fn at(&mut self, program: Program) -> Verdict {
        match program {
            Program::Running { run } => {
                self.steady = if run == self.run { self.steady + 1 } else { 0 };
                self.run = run;

                if self.steady >= STEADY { Verdict::Good } else { Verdict::Open }
            }
            Program::Restarting { exit_code } => {
                self.steady = 0;
                self.exit_code = Some(exit_code);

                Verdict::Open
            }
            Program::Ended { exit_code: 0 } => Verdict::Good,
            Program::Ended { exit_code } => Verdict::Ended(exit_code),
        }
    }

    /// Why a copy that never ran steadily has failed.
    fn restarts(&self) -> String {
        let code = self.exit_code.map_or_else(String::new, |c| format!(" (exit code {c})"));

        format!("the program keeps ending and restarting{code}; see its logs")
    }
}

/// The program in a node's answer; `None` from an agent before 0.1.10.
fn program_of(answer: &Value) -> Option<Program> {
    Program::deserialize(answer.get("program")?).ok()
}

impl AppJob {
    /// Why the copy the node just deployed does not run; `None` when it
    /// does, or when the node cannot say.
    pub(super) async fn crash(
        &self,
        ctx: &StepContext,
        p: &Payload,
        deployed: &Value,
    ) -> Result<Option<String>, StepError> {
        let Some(first) = program_of(deployed) else { return Ok(None) };
        let Some(app) = self.apps.get_service(p.service_id).await.map_err(retry)? else { return Ok(None) };

        // The probe needs the copy's name only: no secrets, no health checks.
        let mut spec = build_spec(&app, None).map_err(StepError::Fatal)?;
        spec.health = None;
        self.serving_slot(&mut spec, app.id, p.server_id).await?;

        let principal = ctx.job.principal.to_string();
        let mut looks = Looks::default();
        let mut program = first;

        for _ in 0..LOOKS {
            match looks.at(program) {
                Verdict::Good => return Ok(None),
                Verdict::Ended(code) => {
                    let why = format!("the program ended with exit code {code}; see its logs");
                    return self.with_way_back(&app, &why).await.map(Some);
                }
                Verdict::Open => tokio::time::sleep(EVERY).await,
            }

            let answer = self.send(&principal, app.workspace_id, p.server_id, "probe", &spec, PROBE_WAIT).await;

            // The deploy itself went well: a node that stops answering now
            // is no reason to call it failed.
            program = match answer.as_ref().ok().and_then(program_of) {
                Some(next) => next,
                None => {
                    tracing::warn!(service = %app.id, server = %p.server_id, "could not watch the new copy: no answer");
                    return Ok(None);
                }
            };
        }

        self.with_way_back(&app, &looks.restarts()).await.map(Some)
    }

    /// `why`, and what to do now that the copy from before is gone.
    async fn with_way_back(&self, app: &Service, why: &str) -> Result<String, StepError> {
        let released = !self.releases.list_releases(app.id, 1).await.map_err(retry)?.is_empty();

        let back = if released {
            format!("or go back to a release with `forge deploy rollback {}`", app.name)
        } else {
            "or change back what you changed and deploy again".to_owned()
        };

        Ok(format!("{why}. It was deployed in place, so no earlier copy runs: fix it and deploy again, {back}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(run: &str) -> Program {
        Program::Running { run: Some(run.into()) }
    }

    #[test]
    fn a_copy_is_good_once_the_same_start_was_seen_for_a_while() {
        let mut l = Looks::default();

        for _ in 0..STEADY {
            assert_eq!(l.at(runs("1")), Verdict::Open);
        }

        assert_eq!(l.at(runs("1")), Verdict::Good);
    }

    #[test]
    fn a_restart_begins_the_count_again() {
        let mut l = Looks::default();

        for run in ["1", "1", "1", "1", "2", "2", "2", "2", "2"] {
            assert_eq!(l.at(runs(run)), Verdict::Open, "{run}");
        }

        assert_eq!(l.at(Program::Restarting { exit_code: 3 }), Verdict::Open);
        assert!(l.restarts().contains("(exit code 3)"), "{}", l.restarts());
    }

    #[test]
    fn a_program_that_is_done_is_good_unless_it_failed() {
        assert_eq!(Looks::default().at(Program::Ended { exit_code: 0 }), Verdict::Good, "a one-off task");
        assert_eq!(Looks::default().at(Program::Ended { exit_code: 2 }), Verdict::Ended(2));
    }

    #[test]
    fn an_older_agent_says_nothing_about_the_program() {
        assert_eq!(program_of(&serde_json::json!({ "state": "running" })), None);
        assert_eq!(program_of(&serde_json::json!({ "program": null })), None);
        assert_eq!(program_of(&serde_json::json!({ "program": { "state": "running", "run": "1" } })), Some(runs("1")));
    }
}
