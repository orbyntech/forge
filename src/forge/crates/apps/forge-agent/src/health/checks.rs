//! The default checks and the exec and shell checks run by the helper.

use std::time::Duration;

use forge_catalog::apps::Runtime;
use forge_catalog::health::{Check, Purpose};

use super::*;

/// One exec or shell check: the node's helper runs it, by reference, as
/// the app's own account or in its container (D-111). Every way it can't
/// run is `unknown` with the reason; only a run decides pass or fail.
pub(crate) async fn command_check(
    d: &Descriptor,
    purpose: Purpose,
    c: &Check,
    timeout: Duration,
) -> crate::health_probe::Outcome {
    use crate::health_exec::{CheckRef, Refusal};
    use crate::health_probe::{Outcome, Unknown};

    if !cfg!(target_os = "linux") {
        return Outcome::unknown(Unknown::Permanent, "unsupported_executor", Refusal::Unsupported.detail());
    }

    let check = CheckRef {
        environment: d.environment.clone(),
        app: d.name.clone(),
        purpose,
        check: c.name.clone(),
        revision: d.revision,
    };

    // The helper ends the run at the check's timeout; the margin is for its answer.
    let wait = timeout + Duration::from_secs(5);
    let r = crate::helper::call(&crate::helper::HelperRequest::HealthCheck { check }, wait).await;
    if !r.ok {
        // The helper is not running, timed out, or is older than this
        // agent and does not know the request. Which one is in its own
        // words; a restart or an update ends all three, so it is transient.
        let said = crate::health_exec::sanitize(r.error.unwrap_or_default().as_bytes());
        return Outcome::unknown(
            Unknown::Transient,
            "unsupported_executor",
            format!("the node's helper did not run the check (not running, or older than its agent): {said}"),
        );
    }

    match r.data.map(serde_json::from_value::<crate::health_exec::ExecResult>) {
        Some(Ok(result)) => command_outcome(result, timeout),
        _ => Outcome::unknown(
            Unknown::Transient,
            "unsupported_executor",
            "the node's helper sent an answer this agent can't read",
        ),
    }
}

/// What a helper's answer means for the check.
pub(crate) fn command_outcome(
    result: crate::health_exec::ExecResult,
    timeout: Duration,
) -> crate::health_probe::Outcome {
    use crate::health_exec::{ExecResult, Refusal};
    use crate::health_probe::{Outcome, Unknown};

    match result {
        ExecResult::Exited { passed: true, .. } => Outcome::pass(),
        ExecResult::Exited { code, output, .. } if output.is_empty() => {
            Outcome::fail("app_failure", format!("exit code {code}"))
        }
        ExecResult::Exited { code, output, .. } => Outcome::fail("app_failure", format!("exit code {code}: {output}")),
        ExecResult::Signaled { signal } => Outcome::fail("app_failure", format!("ended by signal {signal}")),
        ExecResult::TimedOut => Outcome::fail("timeout", format!("not finished within {} s; ended", timeout.as_secs())),
        ExecResult::StartFailed { detail } => Outcome::fail("invalid_config", detail),
        ExecResult::NotRunning => Outcome::fail("app_failure", "the container is not running"),
        // The previous run outlived its timeout and is still there.
        ExecResult::Refused { why: Refusal::Busy } => Outcome::fail("timeout", Refusal::Busy.detail()),
        ExecResult::Refused { why: Refusal::Throttled } => {
            Outcome::unknown(Unknown::Throttled, "unsupported_executor", Refusal::Throttled.detail())
        }
        ExecResult::Refused { why } => {
            let kind = if why.permanent() { Unknown::Permanent } else { Unknown::Transient };
            Outcome::unknown(kind, "unsupported_executor", why.detail())
        }
    }
}

/// One default check attempt.
pub(crate) async fn check(d: &Descriptor, ambiguous: bool) -> Attempt {
    match d.runtime {
        Runtime::Systemd => check_service(d, ambiguous).await,
        Runtime::Container => check_container(d).await,
    }
}

/// Whether the node's service manager (systemd, or the Windows Service
/// Control Manager) runs native services; without one, Forge's own
/// supervisor does (Linux containers only).
#[cfg(unix)]
pub(crate) fn service_manager_present() -> bool {
    crate::apps::has_systemd()
}
#[cfg(not(unix))]
pub(crate) fn service_manager_present() -> bool {
    true
}

/// The PID Forge's supervisor recorded for `copy` (Linux only).
#[cfg(unix)]
pub(crate) fn supervised_pid_of(copy: &str) -> Option<u32> {
    crate::apps::supervised_pid_of(copy)
}
#[cfg(not(unix))]
pub(crate) fn supervised_pid_of(_copy: &str) -> Option<u32> {
    None
}

pub(crate) async fn check_service(d: &Descriptor, ambiguous: bool) -> Attempt {
    let fail = |reason: &str, detail: String, generation: String| Attempt {
        ok: false,
        reason: reason.into(),
        detail,
        generation,
    };

    let (active, generation) = if service_manager_present() {
        match crate::service::unit_active_state(&d.unit()).await {
            Ok(Some(s)) => s,
            Ok(None) => return fail("app_failure", "the systemd unit doesn't exist".into(), String::new()),
            Err(e) => return fail("unsupported_executor", e, String::new()),
        }
    } else {
        // No systemd (containers): Forge's supervisor runs the copy and
        // records its PID; the process id stands in for the unit generation.
        let copy = if d.slot.is_empty() { d.key() } else { format!("{}--{}", d.key(), d.slot) };
        match supervised_pid_of(&copy) {
            Some(pid) => ("active".to_owned(), pid.to_string()),
            None => return fail("app_failure", "the supervised process is not running".into(), String::new()),
        }
    };

    if active != "active" && active != "reloading" {
        return fail("app_failure", format!("the systemd unit is {active}"), generation);
    }

    match d.listen_port {
        Some(port) if ambiguous => Attempt {
            ok: true,
            reason: "ambiguous_port".into(),
            detail: format!("another app on this node also declares port {port}; checked the unit only"),
            generation,
        },
        Some(port) => {
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            match tokio::time::timeout(CONNECT_TIMEOUT, tokio::net::TcpStream::connect(addr)).await {
                Ok(Ok(_)) => Attempt { ok: true, reason: String::new(), detail: String::new(), generation },
                Ok(Err(e)) => fail("connect_failed", format!("port {port}: {e}"), generation),
                Err(_) => fail("timeout", format!("port {port}: no answer within 2 s"), generation),
            }
        }
        None => Attempt { ok: true, reason: String::new(), detail: String::new(), generation },
    }
}

pub(crate) async fn check_container(d: &Descriptor) -> Attempt {
    use crate::helper::HelperRequest;

    // Read-only and allowed unsigned for `forge-app-*` names (D-068): the
    // agent asks on its own, with no command from Forge.
    let r = crate::helper::call(&HelperRequest::ContainerState { name: d.unit() }, Duration::from_secs(5)).await;
    if !r.ok {
        return Attempt {
            ok: false,
            reason: "app_failure".into(),
            detail: r.error.unwrap_or_else(|| "the container doesn't exist".into()),
            generation: String::new(),
        };
    }

    container_attempt(&r.data.unwrap_or_default())
}

/// The attempt for a container state `{id, running, status, health}`.
pub(crate) fn container_attempt(v: &serde_json::Value) -> Attempt {
    let generation = v["id"].as_str().unwrap_or_default().to_owned();
    let fail =
        |detail: String| Attempt { ok: false, reason: "app_failure".into(), detail, generation: generation.clone() };

    if v["running"].as_bool() != Some(true) {
        let status = v["status"].as_str().filter(|s| !s.is_empty()).unwrap_or("not running");
        return fail(format!("the container is {status}"));
    }

    if v["health"].as_str() == Some("unhealthy") {
        return fail("the image HEALTHCHECK reports unhealthy".into());
    }

    Attempt { ok: true, reason: String::new(), detail: String::new(), generation }
}
pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// A random value for jitter (not security-relevant).
pub(crate) fn rand_u16() -> u16 {
    use std::hash::{BuildHasher, Hasher};
    let h = std::collections::hash_map::RandomState::new().build_hasher().finish();

    u16::try_from(h & 0xffff).unwrap_or(0)
}
