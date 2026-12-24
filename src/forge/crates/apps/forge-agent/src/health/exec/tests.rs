use forge_catalog::apps::{AppSpec, Runtime};
use forge_catalog::health::{ApplySpec, HealthPolicy, Probe, Purpose};

use super::*;

const AT: Times = Times { issued_at_ms: 1_000, now_ms: 5_000 };

fn policy(v: serde_json::Value) -> HealthPolicy {
    serde_json::from_value(v).unwrap()
}

fn spec(revision: i64, p: serde_json::Value) -> ApplySpec {
    ApplySpec {
        environment: "uat".into(),
        name: "api".into(),
        runtime: Runtime::Systemd,
        listen_port: None,
        policy: policy(p),
        revision,
        fleet: Vec::new(),
        slot: String::new(),
        unit: String::new(),
        published: Default::default(),
    }
}

fn check_ref(purpose: Purpose, check: &str, revision: i64) -> CheckRef {
    CheckRef { environment: "uat".into(), app: "api".into(), purpose, check: check.into(), revision }
}

fn commands() -> serde_json::Value {
    serde_json::json!({
        "readiness": [
            { "name": "cmd", "probe": { "type": "exec", "argv": ["/bin/true", "-x"], "expected_exit_codes": [0, 3] } },
            { "name": "off", "enabled": false, "probe": { "type": "exec", "argv": ["/bin/false"] } },
            { "name": "tcp", "probe": { "type": "tcp", "port": 80 } }
        ],
        "liveness": [{ "name": "cmd", "probe": { "type": "shell", "interpreter": "bash", "script": "exit 0" } }]
    })
}

fn tcp_only() -> serde_json::Value {
    serde_json::json!({ "liveness": [{ "name": "t", "probe": { "type": "tcp", "port": 1 } }] })
}

/// The helper keeps only what Forge signed, and runs by reference: the
/// check must be an enabled command check of the stored revision.
#[test]
fn checks_are_found_by_reference_in_the_signed_policy_only() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("health");
    let now = AT.now_ms;
    assert_eq!(lookup(&state, &check_ref(Purpose::Readiness, "cmd", 7), now), Err(Refusal::NoPolicy));
    let stored = store(&state, &spec(7, commands()), AT).unwrap();
    assert_eq!(stored, Applied { stored: true, revision: 7, command_checks: 2 });
    let (runtime, c, _) = lookup(&state, &check_ref(Purpose::Readiness, "cmd", 7), now).unwrap();
    assert_eq!((runtime, c.name.as_str()), (Runtime::Systemd, "cmd"));

    // Same name, other purpose: the other check.
    let (_, live, _) = lookup(&state, &check_ref(Purpose::Liveness, "cmd", 7), now).unwrap();
    assert!(matches!(live.probe, Probe::Shell(_)));

    // Another revision, a disabled check, a check that runs no code, an
    // unknown name, another app and a name that is no slug: refused.
    assert_eq!(lookup(&state, &check_ref(Purpose::Readiness, "cmd", 8), now), Err(Refusal::StalePolicy));

    for name in ["off", "tcp", "nope"] {
        assert_eq!(lookup(&state, &check_ref(Purpose::Readiness, name, 7), now), Err(Refusal::NoSuchCheck), "{name}");
    }

    assert_eq!(lookup(&state, &check_ref(Purpose::Startup, "cmd", 7), now), Err(Refusal::NoSuchCheck));
    let other = CheckRef { app: "web".into(), ..check_ref(Purpose::Readiness, "cmd", 7) };
    assert_eq!(lookup(&state, &other, now), Err(Refusal::NoPolicy));
    let escape = CheckRef { app: "../x".into(), ..check_ref(Purpose::Readiness, "cmd", 7) };
    assert!(lookup(&state, &escape, now).is_err() && escape.validate().is_err());

    // An invalid policy is refused.
    let bad = spec(1, serde_json::json!({ "liveness": [{ "name": "X", "probe": { "type": "exec", "argv": ["a"] } }] }));
    assert!(matches!(store(&state, &bad, AT), Err(StoreError::InvalidPolicy { .. })));
}

/// A stored policy is not run for ever, and an older signed command
/// cannot bring back what a newer one replaced.
#[test]
fn stored_policies_expire_and_older_commands_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("health");
    let cmd = check_ref(Purpose::Readiness, "cmd", 7);
    store(&state, &spec(7, commands()), AT).unwrap();
    let max = i64::try_from(MAX_POLICY_AGE.as_millis()).unwrap();
    assert!(lookup(&state, &cmd, AT.now_ms + max).is_ok());
    assert_eq!(lookup(&state, &cmd, AT.now_ms + max + 1), Err(Refusal::PolicyExpired));

    // The helper's clock went back: not expired, not a panic.
    assert!(lookup(&state, &cmd, 0).is_ok());

    // Forge sends the same policy again: fresh from then on.
    let again = Times { issued_at_ms: AT.issued_at_ms + 600_000, now_ms: AT.now_ms + 600_000 };
    store(&state, &spec(7, commands()), again).unwrap();
    assert!(lookup(&state, &cmd, again.now_ms + max).is_ok());

    // A newer policy without command checks replaces it...
    let newer = Times { issued_at_ms: again.issued_at_ms + 1, now_ms: again.now_ms + 1 };
    assert_eq!(store(&state, &spec(9, tcp_only()), newer).unwrap().command_checks, 0);
    assert_eq!(lookup(&state, &check_ref(Purpose::Readiness, "cmd", 9), newer.now_ms), Err(Refusal::NoSuchCheck));

    // ...and the older command, delivered late or replayed, is refused.
    assert_eq!(store(&state, &spec(7, commands()), again), Err(StoreError::Older));
    assert_eq!(lookup(&state, &cmd, newer.now_ms), Err(Refusal::StalePolicy));
}

#[test]
fn a_deploy_stores_the_policy_at_revision_zero_and_a_removal_drops_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("health");
    let app: AppSpec = serde_json::from_value(serde_json::json!({
        "environment": "uat", "name": "api", "runtime": "container", "image": "nginx:1.27",
        "health": commands()
    }))
    .unwrap();
    on_app_action(&state, "deploy", &app, 9_000);
    let (runtime, _, _) = lookup(&state, &check_ref(Purpose::Readiness, "cmd", 0), 9_000).unwrap();
    assert_eq!(runtime, Runtime::Container);
    on_app_action(&state, "restart", &app, 9_500);
    assert!(lookup(&state, &check_ref(Purpose::Readiness, "cmd", 0), 9_500).is_ok(), "other actions change nothing");

    // A policy command issued before the deploy does not undo it.
    assert_eq!(store(&state, &spec(7, commands()), AT), Err(StoreError::Older));
    on_app_action(&state, "remove", &app, 9_900);
    assert_eq!(lookup(&state, &check_ref(Purpose::Readiness, "cmd", 0), 9_900), Err(Refusal::NoPolicy));
}

/// Exec probes are an argv; a shell probe names its interpreter and the
/// script is its stdin (native) or one argument (container). Nothing is
/// ever joined into a command line.
#[test]
fn commands_are_built_without_a_shell_of_ours() {
    let p = policy(commands());
    let exec = &p.readiness[0].probe;
    assert_eq!(native_command(exec), Some((vec!["/bin/true".into(), "-x".into()], None)));
    assert_eq!(container_command(exec), Some(vec!["/bin/true".into(), "-x".into()]));
    let tricky: Probe = serde_json::from_value(serde_json::json!({
        "type": "shell", "script": "echo \"$(id)\"; rm -rf / # '\n"
    }))
    .unwrap();
    let script = "echo \"$(id)\"; rm -rf / # '\n".to_owned();
    assert_eq!(native_command(&tricky), Some((vec!["sh".into()], Some(script.clone()))));
    assert_eq!(container_command(&tricky), Some(vec!["sh".into(), "-c".into(), script]));
    assert_eq!(container_command(&p.liveness[0].probe).unwrap()[0], "bash");
    assert_eq!(native_command(&p.readiness[2].probe), None);
    assert_eq!(container_command(&p.readiness[2].probe), None);
}

/// Exit codes decide. Output leaves the helper only for a failed run of
/// a check that asks for it, and then only a short clean tail.
#[test]
fn exit_codes_decide_and_output_is_an_opt_in() {
    let p = policy(commands());
    let exec = &p.readiness[0].probe;
    let quiet = |code, passed| ExecResult::Exited { code, passed, output: String::new() };
    assert_eq!(exited(exec, 3, b"secret output"), quiet(3, true));
    assert_eq!(exited(exec, 1, b"password=hunter2"), quiet(1, false), "no output without the opt-in");
    let shown: Probe = serde_json::from_value(serde_json::json!({
        "type": "exec", "argv": ["x"], "show_output": true
    }))
    .unwrap();
    assert_eq!(exited(&shown, 0, b"fine"), quiet(0, true), "a pass reports nothing");
    let failed = exited(&shown, 1, b"line one\r\n\x1b[31mred\x00\xff  tail\n");
    assert_eq!(failed, ExecResult::Exited { code: 1, passed: false, output: "line one [31mred tail".into() });
    assert_eq!(sanitize("x".repeat(1000).as_bytes()).len(), MAX_DETAIL);
    assert_eq!(sanitize(b"\n\n"), "");

    // The wire form the agent parses.
    let v = serde_json::to_value(ExecResult::Refused { why: Refusal::NotConfined }).unwrap();
    assert_eq!(v, serde_json::json!({ "result": "refused", "why": "not_confined" }));
    assert!(Refusal::NotConfined.detail().contains("can't confine"));
}

/// Only what the node cannot change by waiting is permanent.
#[test]
fn refusals_are_permanent_only_when_waiting_cannot_help() {
    for why in [
        Refusal::NoAccount,
        Refusal::NotConfined,
        Refusal::NotContained,
        Refusal::ForeignContainer,
        Refusal::Unsupported,
    ] {
        assert!(why.permanent(), "{why:?}");
    }

    for why in [
        Refusal::NoPolicy,
        Refusal::StalePolicy,
        Refusal::PolicyExpired,
        Refusal::NoSuchCheck,
        Refusal::WorkerFailed,
        Refusal::NoDocker,
        Refusal::Busy,
        Refusal::Throttled,
    ] {
        assert!(!why.permanent(), "{why:?}");
    }
}

#[cfg(not(target_os = "linux"))]
#[tokio::test]
async fn other_systems_refuse_to_run_command_checks() {
    let dir = tempfile::tempdir().unwrap();
    let r = Runner::new(dir.path().to_path_buf()).run(&check_ref(Purpose::Readiness, "cmd", 7)).await;
    assert_eq!(r, ExecResult::Refused { why: Refusal::Unsupported });
}
