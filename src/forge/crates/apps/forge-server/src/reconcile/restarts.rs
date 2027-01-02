//! Whether a service's own restart policy lets the reconciler start it again
//! (D-329). A service that is not to be restarted, such as a one-off job,
//! stays stopped after it ends.

use forge_catalog::apps::RestartPolicy;
use forge_core::model::Service;
use serde::Deserialize;

/// The restart fields of a stored service spec.
#[derive(Debug, Deserialize)]
struct Stored {
    #[serde(default)]
    restart_policy: Option<RestartPolicy>,
    #[serde(default)]
    restart_max_attempts: u32,
    /// The older flag, used when there is no policy.
    #[serde(default = "yes")]
    restart: bool,
}

const fn yes() -> bool {
    true
}

/// When a stopped instance may be started again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restarts {
    /// Whenever it stopped.
    Always,
    /// Only after it failed.
    AfterFailure,
    /// Never: a person or a deploy starts it.
    Never,
}

/// What `app`'s restart policy allows. A policy with a limit counts as
/// [`Restarts::Never`] here: Docker or systemd already used up its tries.
/// Nothing starts an adopted service either.
#[must_use]
pub fn restarts(app: &Service) -> Restarts {
    // Not Forge's container or unit until its first deploy (D-180).
    if app.adopted_from.is_some() {
        return Restarts::Never;
    }

    let stored = match Stored::deserialize(&app.spec) {
        Ok(s) => s,
        Err(e) => {
            // A policy that cannot be read must not start anything.
            tracing::warn!(service = %app.id, error = %e, "the restart policy cannot be read; not restarting");
            return Restarts::Never;
        }
    };

    match stored.restart_policy {
        Some(RestartPolicy::No) => Restarts::Never,
        Some(RestartPolicy::OnFailure) if stored.restart_max_attempts > 0 => Restarts::Never,
        Some(RestartPolicy::OnFailure) => Restarts::AfterFailure,
        Some(RestartPolicy::Always | RestartPolicy::UnlessStopped) => Restarts::Always,
        None if stored.restart => Restarts::Always,
        None => Restarts::Never,
    }
}

impl Restarts {
    /// Whether an instance that ended with `failed` may start again.
    #[must_use]
    pub fn allow(self, failed: bool) -> bool {
        match self {
            Self::Always => true,
            Self::AfterFailure => failed,
            Self::Never => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use forge_core::{EnvironmentId, Principal, ServiceId, Timestamp, UserId, WorkspaceId};
    use serde_json::{Value, json};

    use super::*;

    fn service(spec: Value) -> Service {
        Service {
            id: ServiceId::new(),
            workspace_id: WorkspaceId::new(),
            environment_id: EnvironmentId::new(),
            name: "shop".into(),
            runtime: forge_core::model::ServiceRuntime::from_name("container"),
            spec,
            env: Vec::new(),
            created_by: Principal::User(UserId::new()),
            created_at: Timestamp(0),
            updated_at: Timestamp(0),
            version: 1,
            source: String::new(),
            secrets_changed_at: None,
            adopted_from: None,
            adopted_id: None,
        }
    }

    #[test]
    fn the_policy_decides_and_the_older_flag_fills_in() {
        for (spec, want) in [
            (json!({}), Restarts::Always),
            (json!({ "restart": false }), Restarts::Never),
            (json!({ "restart": true, "restart_policy": "no" }), Restarts::Never),
            (json!({ "restart": false, "restart_policy": "always" }), Restarts::Always),
            (json!({ "restart_policy": "unless-stopped" }), Restarts::Always),
            (json!({ "restart_policy": "on-failure" }), Restarts::AfterFailure),
            (json!({ "restart_policy": "on-failure", "restart_max_attempts": 3 }), Restarts::Never),
            (json!({ "restart_policy": "sometimes" }), Restarts::Never),
        ] {
            assert_eq!(restarts(&service(spec.clone())), want, "{spec}");
        }
    }

    #[test]
    fn after_a_failure_means_only_after_a_failure() {
        assert!(Restarts::Always.allow(false));
        assert!(Restarts::AfterFailure.allow(true));
        assert!(!Restarts::AfterFailure.allow(false));
        assert!(!Restarts::Never.allow(true));
    }
}
