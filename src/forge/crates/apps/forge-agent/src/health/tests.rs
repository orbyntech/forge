use std::collections::HashMap;
use std::time::{Duration, Instant};

use forge_catalog::apps::{AppSpec, Runtime};
use forge_catalog::health::{HealthPolicy, Purpose};

use super::error::HealthError;
use super::*;

fn svc(name: &str, port: Option<u16>) -> Descriptor {
    Descriptor {
        environment: "uat".into(),
        name: name.into(),
        runtime: Runtime::Systemd,
        listen_port: port,
        default_checks: true,
        has_readiness: false,
        policy: HealthPolicy::default(),
        revision: 0,
        fleet: Vec::new(),
        slot: String::new(),
        adopted_unit: String::new(),
        published: Default::default(),
    }
}

/// D-186: an adopted unit is checked under its own name.
#[test]
fn an_adopted_unit_is_checked_by_its_own_name() {
    let d = Descriptor { adopted_unit: "postgresql.service".into(), ..svc("db", None) };
    assert_eq!(d.unit(), "postgresql");
    assert_eq!(svc("db", None).unit(), "forge-app-uat-db");
}

/// `svc` with a configured policy (JSON form).
fn with_policy(name: &str, policy: serde_json::Value) -> Descriptor {
    let policy: HealthPolicy = serde_json::from_value(policy).unwrap();
    Descriptor {
        default_checks: policy.default_checks,
        has_readiness: !policy.readiness.is_empty(),
        policy,
        revision: 7,
        ..svc(name, None)
    }
}

fn tcp(name: &str) -> serde_json::Value {
    serde_json::json!({ "name": name, "probe": { "type": "tcp", "port": 9 } })
}

fn outcome(ok: bool) -> crate::health::probe::Outcome {
    if ok { crate::health::probe::Outcome::pass() } else { crate::health::probe::Outcome::fail("connect_failed", "") }
}

fn reason_of(r: &Runner, d: &Descriptor, purpose: Purpose, check: &str) -> (String, String) {
    let t = r.tracked.lock().unwrap();
    t.get(&key_of(d, purpose, check)).map(|t| (t.reason.clone(), t.detail.clone())).unwrap_or_default()
}

/// D-111: what the helper answers decides pass, fail or unknown. Only
/// a run is evidence; every refusal is `unknown` with its sentence.
#[test]
fn helper_answers_map_to_pass_fail_and_unknown() {
    use crate::health::exec::{ExecResult, Refusal};
    use crate::health::probe::Verdict;
    let t = Duration::from_secs(3);
    let of = |r: ExecResult| {
        let o = command_outcome(r, t);
        (o.verdict, o.reason, o.detail)
    };
    assert_eq!(of(ExecResult::Exited { code: 0, passed: true, output: String::new() }).0, Verdict::Pass);
    assert_eq!(
        of(ExecResult::Exited { code: 2, passed: false, output: "db down".into() }),
        (Verdict::Fail, "app_failure", "exit code 2: db down".into())
    );
    assert_eq!(
        of(ExecResult::Exited { code: 1, passed: false, output: String::new() }).2,
        "exit code 1",
        "no dangling colon"
    );
    assert_eq!(of(ExecResult::Signaled { signal: 9 }).1, "app_failure");
    assert_eq!(of(ExecResult::TimedOut), (Verdict::Fail, "timeout", "not finished within 3 s; ended".into()));
    assert_eq!(of(ExecResult::StartFailed { detail: "no such file".into() }).1, "invalid_config");
    assert_eq!(of(ExecResult::NotRunning).0, Verdict::Fail);

    // A run that could not be ended is still a timeout, not a new run.
    assert_eq!(of(ExecResult::Refused { why: Refusal::Busy }).1, "timeout");

    for why in [
        Refusal::NoPolicy,
        Refusal::StalePolicy,
        Refusal::PolicyExpired,
        Refusal::NoSuchCheck,
        Refusal::NoAccount,
        Refusal::NotConfined,
        Refusal::NotContained,
        Refusal::WorkerFailed,
        Refusal::NoDocker,
        Refusal::ForeignContainer,
        Refusal::Unsupported,
        Refusal::Throttled,
    ] {
        let (verdict, reason, detail) = of(ExecResult::Refused { why });
        assert_eq!((verdict, reason), (Verdict::Unknown, "unsupported_executor"), "{why:?}");
        assert_eq!(detail, why.detail());

        // Whether waiting can help travels with it.
        let kind = command_outcome(ExecResult::Refused { why }, t).unknown;

        let expected = match why {
            Refusal::Throttled => crate::health::probe::Unknown::Throttled,
            w if w.permanent() => crate::health::probe::Unknown::Permanent,
            _ => crate::health::probe::Unknown::Transient,
        };

        assert_eq!(kind, expected, "{why:?}");
    }
}

/// A node that has no place for a check is fine once; several periods
/// in a row count as failed attempts, so it cannot look neutral for ever.
#[test]
fn repeated_throttling_becomes_a_timeout() {
    use crate::health::exec::{ExecResult, Refusal};
    let r = Runner::default();
    let d = with_policy(
        "api",
        serde_json::json!({ "liveness": [
            { "name": "cmd", "failure_threshold": 2, "probe": { "type": "exec", "argv": ["/bin/true"] } }
        ] }),
    );
    let c = d.policy.liveness[0].clone();
    let throttled = || command_outcome(ExecResult::Refused { why: Refusal::Throttled }, Duration::from_secs(2));
    let pass =
        || command_outcome(ExecResult::Exited { code: 0, passed: true, output: String::new() }, Duration::from_secs(2));
    r.record_configured(&d, Purpose::Liveness, &c, pass());

    for _ in 1..MAX_THROTTLED {
        r.record_configured(&d, Purpose::Liveness, &c, throttled());
        assert_eq!(state_of(&r, &d, Purpose::Liveness, "cmd"), "unknown");
    }

    // The third in a row is a failed attempt; with the fourth the
    // check's own threshold (2) is reached.
    r.record_configured(&d, Purpose::Liveness, &c, throttled());
    assert_eq!(reason_of(&r, &d, Purpose::Liveness, "cmd").0, "timeout");
    r.record_configured(&d, Purpose::Liveness, &c, throttled());
    assert_eq!(state_of(&r, &d, Purpose::Liveness, "cmd"), "failing");
    assert!(reason_of(&r, &d, Purpose::Liveness, "cmd").1.contains("not run for 4 periods"));

    // One run that gets a place starts the count over.
    r.record_configured(&d, Purpose::Liveness, &c, pass());
    assert_eq!(state_of(&r, &d, Purpose::Liveness, "cmd"), "passing");
    r.record_configured(&d, Purpose::Liveness, &c, throttled());
    assert_eq!(state_of(&r, &d, Purpose::Liveness, "cmd"), "unknown");
}

/// A check the node refuses reports `unknown` with the reason, counts
/// nothing, and a startup check in that state holds nothing back.
#[test]
fn checks_that_cannot_run_are_unknown_and_gate_nothing() {
    use crate::health::exec::Refusal;
    use crate::health::probe::Outcome;
    let r = Runner::default();
    let d = with_policy(
        "api",
        serde_json::json!({
            "startup": [{ "name": "boot", "probe": { "type": "exec", "argv": ["/bin/true"] } }],
            "liveness": [tcp("live")]
        }),
    );
    let (now, mut due) = (Instant::now(), HashMap::new());
    let run = r.plan(&d, now, &mut due);
    assert_eq!(run.iter().map(|(_, c)| c.name.as_str()).collect::<Vec<_>>(), ["boot"]);
    let boot = d.policy.startup[0].clone();

    // A refusal that passes on its own (the policy is on its way):
    // the startup check keeps waiting and the gate stays shut.
    let not_yet =
        command_outcome(crate::health::exec::ExecResult::Refused { why: Refusal::StalePolicy }, Duration::from_secs(2));
    r.record_configured(&d, Purpose::Startup, &boot, not_yet);
    assert_eq!(state_of(&r, &d, Purpose::Startup, "boot"), "waiting");
    assert!(reason_of(&r, &d, Purpose::Startup, "boot").1.contains("another policy revision"));
    let run = r.plan(&d, now + Duration::from_secs(11), &mut due);
    assert_eq!(run.iter().map(|(_, c)| c.name.as_str()).collect::<Vec<_>>(), ["boot"], "liveness still waits");
    assert_eq!(state_of(&r, &d, Purpose::Liveness, "live"), "pending");
    let now = now + Duration::from_secs(11);

    // A refusal the node will repeat for ever releases the gate.
    let refused = || {
        command_outcome(crate::health::exec::ExecResult::Refused { why: Refusal::NotConfined }, Duration::from_secs(2))
    };
    r.record_configured(&d, Purpose::Startup, &boot, refused());
    assert_eq!(state_of(&r, &d, Purpose::Startup, "boot"), "unknown");
    let (reason, detail) = reason_of(&r, &d, Purpose::Startup, "boot");
    assert_eq!(reason, "unsupported_executor");
    assert!(detail.contains("can't confine command checks"), "{detail}");

    // Liveness runs; the startup check is tried again at its period.
    let run = r.plan(&d, now + Duration::from_secs(11), &mut due);
    let names: Vec<&str> = run.iter().map(|(_, c)| c.name.as_str()).collect();
    assert!(names.contains(&"live") && names.contains(&"boot"), "{names:?}");
    assert_eq!(state_of(&r, &d, Purpose::Startup, "boot"), "unknown", "planning does not reset it");

    // The report carries the reason and the revision.
    let report = r.drain().into_iter().find(|h| h.check == "boot").unwrap();
    assert_eq!(
        (report.state.as_str(), report.reason.as_str(), report.policy_revision),
        ("unknown", "unsupported_executor", 7)
    );

    // Once it can run and succeeds, it is final; a later refusal changes nothing.
    r.record_configured(&d, Purpose::Startup, &boot, Outcome::pass());
    assert_eq!(state_of(&r, &d, Purpose::Startup, "boot"), "succeeded");
    r.record_configured(&d, Purpose::Startup, &boot, refused());
    assert_eq!(state_of(&r, &d, Purpose::Startup, "boot"), "succeeded");

    // An unknown readiness result clears a passing state without counting as a failure.
    let live = d.policy.liveness[0].clone();
    r.record_configured(&d, Purpose::Liveness, &live, Outcome::pass());
    assert_eq!(state_of(&r, &d, Purpose::Liveness, "live"), "passing");
    let denied = Outcome::unknown(crate::health::probe::Unknown::Transient, "permission_denied", "refused");
    r.record_configured(&d, Purpose::Liveness, &live, denied);
    assert_eq!(state_of(&r, &d, Purpose::Liveness, "live"), "unknown");
    assert_eq!(r.tracked.lock().unwrap().get(&key_of(&d, Purpose::Liveness, "live")).unwrap().failures, 0);
}

/// The fleet's addresses arrive with the policy, are bounded, and are
/// what the probes of that app are checked against.
#[test]
fn the_fleet_list_arrives_with_the_policy() {
    let dir = tempfile::tempdir().unwrap();
    save(dir.path(), &svc("api", None)).unwrap();
    let many: Vec<String> = (0..3000u32).map(|i| format!("10.{}.{}.{}", i >> 16, (i >> 8) & 255, i & 255)).collect();
    let spec = serde_json::json!({
        "environment": "uat", "name": "api", "runtime": "systemd", "revision": 3, "fleet": many,
        "policy": { "liveness": [{ "name": "live", "probe": { "type": "tcp", "port": 9 } }] }
    });
    apply_in(dir.path(), &spec.to_string()).unwrap();
    let d = load_one(dir.path(), "uat", "api").unwrap();
    assert_eq!(d.fleet.len(), forge_catalog::health::MAX_FLEET_ADDRESSES);
    assert_eq!(d.fleet[1], "10.0.0.1".parse::<std::net::IpAddr>().unwrap());
    assert!(runs_code(
        &serde_json::json!({
            "environment": "uat", "name": "api", "runtime": "systemd", "revision": 3,
            "policy": { "liveness": [{ "name": "c", "probe": { "type": "shell", "script": "true" } }] }
        })
        .to_string()
    ));
    assert!(!runs_code(&spec.to_string()) && !runs_code("not json"));

    // The helper must take a policy that has command checks, and one
    // that removes them: it still holds the old ones.
    assert!(!helper_must_take_in(dir.path(), &spec.to_string()), "no command checks before or after");
    let with_cmd = serde_json::json!({
        "environment": "uat", "name": "api", "runtime": "systemd", "revision": 4,
        "policy": { "liveness": [{ "name": "c", "probe": { "type": "shell", "script": "true" } }] }
    });
    assert!(helper_must_take_in(dir.path(), &with_cmd.to_string()));
    apply_in(dir.path(), &with_cmd.to_string()).unwrap();
    assert!(helper_must_take_in(dir.path(), &spec.to_string()), "the new policy removes command checks");

    // A descriptor written by an older agent has no list.
    let old = serde_json::json!({ "environment": "uat", "name": "web", "runtime": "systemd", "listen_port": null,
        "default_checks": true, "has_readiness": false });
    assert!(serde_json::from_value::<Descriptor>(old).unwrap().fleet.is_empty());
}

fn state_of(r: &Runner, d: &Descriptor, purpose: Purpose, check: &str) -> &'static str {
    r.tracked.lock().unwrap().get(&key_of(d, purpose, check)).map_or("", |t| t.state)
}

#[test]
fn startup_checks_gate_the_others_and_run_once_per_generation() {
    let r = Runner::default();
    let d = with_policy("api", serde_json::json!({ "startup": [tcp("boot")], "liveness": [tcp("live")] }));
    let (now, mut due) = (Instant::now(), HashMap::new());

    // Only the startup check runs; liveness waits.
    let run = r.plan(&d, now, &mut due);
    assert_eq!(run.iter().map(|(p, c)| (*p, c.name.as_str())).collect::<Vec<_>>(), [(Purpose::Startup, "boot")]);
    assert_eq!(state_of(&r, &d, Purpose::Startup, "boot"), "waiting");
    assert_eq!(state_of(&r, &d, Purpose::Liveness, "live"), "pending");

    // Not due again within its period.
    assert!(r.plan(&d, now + Duration::from_secs(1), &mut due).is_empty());

    // It succeeds: liveness runs, startup doesn't run again.
    let boot = d.policy.startup[0].clone();
    r.record_configured(&d, Purpose::Startup, &boot, outcome(true));
    assert_eq!(state_of(&r, &d, Purpose::Startup, "boot"), "succeeded");
    let run = r.plan(&d, now + Duration::from_secs(11), &mut due);
    assert_eq!(run.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [Purpose::Liveness]);

    // A restart (new generation) starts over.
    r.note_generation(&d, "g2");
    let run = r.plan(&d, now + Duration::from_secs(30), &mut due);
    assert_eq!(run.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [Purpose::Startup]);
    assert_eq!(state_of(&r, &d, Purpose::Liveness, "live"), "pending");
}

#[test]
fn startup_exhausts_after_its_failures() {
    let r = Runner::default();
    let d = with_policy("api", serde_json::json!({ "startup": [tcp("boot")] }));
    let boot = d.policy.startup[0].clone();
    r.plan(&d, Instant::now(), &mut HashMap::new());

    for _ in 0..2 {
        r.record_configured(&d, Purpose::Startup, &boot, outcome(false));
    }

    assert_eq!(state_of(&r, &d, Purpose::Startup, "boot"), "waiting");
    r.record_configured(&d, Purpose::Startup, &boot, outcome(false));
    assert_eq!(state_of(&r, &d, Purpose::Startup, "boot"), "exhausted");

    // Final for this generation: no further attempts, a late pass changes nothing.
    assert!(r.plan(&d, Instant::now() + Duration::from_secs(60), &mut HashMap::new()).is_empty());
    r.record_configured(&d, Purpose::Startup, &boot, outcome(true));
    assert_eq!(state_of(&r, &d, Purpose::Startup, "boot"), "exhausted");
}

#[test]
fn disabled_checks_report_without_running_and_command_checks_are_planned() {
    let r = Runner::default();
    let d = with_policy(
        "api",
        serde_json::json!({ "readiness": [
            { "name": "off", "enabled": false, "probe": { "type": "tcp", "port": 9 } },
            { "name": "cmd", "probe": { "type": "exec", "argv": ["/bin/true"] } },
            { "name": "late", "initial_delay_secs": 30, "probe": { "type": "tcp", "port": 9 } }
        ] }),
    );
    r.note_generation(&d, "g1");

    // The command check is due like any other (the helper runs it); the
    // delayed one is not yet.
    let run = r.plan(&d, Instant::now(), &mut HashMap::new());
    assert_eq!(run.iter().map(|(_, c)| c.name.as_str()).collect::<Vec<_>>(), ["cmd"]);
    assert_eq!(state_of(&r, &d, Purpose::Readiness, "off"), "disabled");
    let run = r.plan(&d, Instant::now() + Duration::from_secs(31), &mut HashMap::new());
    assert_eq!(run.iter().map(|(_, c)| c.name.as_str()).collect::<Vec<_>>(), ["cmd", "late"]);
    let reports = r.drain();
    assert!(reports.iter().any(|h| h.check == "off" && h.state == "disabled"));
    assert!(reports.iter().all(|h| h.check != "late" && h.check != "cmd"), "nothing observed yet");
}

/// Not Linux: the agent refuses a command check itself, with the reason.
#[cfg(not(target_os = "linux"))]
#[tokio::test]
async fn command_checks_are_refused_off_linux() {
    let d = with_policy(
        "api",
        serde_json::json!({ "liveness": [{ "name": "cmd", "probe": { "type": "exec", "argv": ["x"] } }] }),
    );
    let o = Runner::default().attempt(&d, Purpose::Liveness, &d.policy.liveness[0]).await;
    assert_eq!((o.verdict, o.reason), (crate::health::probe::Verdict::Unknown, "unsupported_executor"));
    assert!(o.detail.contains("Linux"), "{}", o.detail);
}

/// A check with a vault header is unknown, and sends nothing, while
/// Forge has not handed out the value.
#[tokio::test]
async fn vault_header_checks_wait_for_forge() {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let d = with_policy(
        "api",
        serde_json::json!({ "liveness": [{ "name": "http", "probe": { "type": "http", "port": port,
            "headers": [{ "name": "Authorization", "secret": "vault:abc" }] } }] }),
    );
    let o = Runner::default().attempt(&d, Purpose::Liveness, &d.policy.liveness[0]).await;
    assert_eq!((o.verdict, o.reason), (crate::health::probe::Verdict::Unknown, "location_unavailable"));
    let nobody = tokio::time::timeout(Duration::from_millis(200), l.accept()).await;
    assert!(nobody.is_err(), "the target was contacted without the header value");
}

#[test]
fn success_thresholds_and_removed_checks() {
    let r = Runner::default();
    let d = with_policy(
        "api",
        serde_json::json!({ "readiness": [
            { "name": "slow", "success_threshold": 2, "probe": { "type": "tcp", "port": 9 } }
        ] }),
    );
    let c = d.policy.readiness[0].clone();
    r.record_configured(&d, Purpose::Readiness, &c, outcome(true));
    assert_eq!(state_of(&r, &d, Purpose::Readiness, "slow"), "pending");
    r.record_configured(&d, Purpose::Readiness, &c, outcome(true));
    assert_eq!(state_of(&r, &d, Purpose::Readiness, "slow"), "passing");

    // The policy drops the check, and turns the defaults off.
    r.record(&d, Attempt { ok: true, reason: String::new(), detail: String::new(), generation: String::new() });
    let mut next = with_policy("api", serde_json::json!({ "default_checks": false }));
    next.revision = 8;
    r.forget_missing(std::slice::from_ref(&next));
    assert!(r.tracked.lock().unwrap().is_empty());
}

#[test]
fn a_pushed_policy_replaces_the_descriptor_of_a_deployed_app() {
    let dir = tempfile::tempdir().unwrap();
    let spec = |name: &str, port: u16| {
        serde_json::json!({
            "environment": "uat", "name": name, "runtime": "systemd", "listen_port": 8080, "revision": 42,
            "policy": { "liveness": [{ "name": "live", "probe": { "type": "tcp", "port": port } }] }
        })
        .to_string()
    };

    // Not deployed here: refused.
    assert!(apply_in(dir.path(), &spec("api", 9)).unwrap_err().to_string().contains("not deployed"));
    save(dir.path(), &svc("api", Some(8080))).unwrap();
    assert_eq!(apply_in(dir.path(), &spec("api", 9)).unwrap()["revision"], 42);
    let d = load_all(dir.path()).pop().unwrap();
    assert_eq!((d.revision, d.policy.liveness.len(), d.default_checks), (42, 1, true));

    // An invalid policy and a bad name are refused.
    assert!(apply_in(dir.path(), &spec("api", 0)).unwrap_err().to_string().contains("invalid health policy"));
    assert!(apply_in(dir.path(), &spec("../x", 9)).is_err());
}

/// D-298: an adopted unit is never deployed, so its first policy creates the
/// descriptor; only a unit Forge may adopt is taken.
#[test]
fn the_first_policy_of_an_adopted_unit_creates_its_descriptor() {
    let dir = tempfile::tempdir().unwrap();
    let spec = |runtime: &str, unit: &str| {
        serde_json::json!({ "environment": "uat", "name": "db", "runtime": runtime, "revision": 0, "unit": unit })
            .to_string()
    };

    for (runtime, unit) in
        [("systemd", "ssh.service"), ("systemd", "forge-app-uat-x.service"), ("container", "a.service")]
    {
        assert!(matches!(apply_in(dir.path(), &spec(runtime, unit)), Err(HealthError::BadUnit)), "{runtime} {unit}");
    }

    apply_in(dir.path(), &spec("systemd", "postgresql.service")).unwrap();
    let d = load_all(dir.path()).pop().unwrap();
    assert_eq!((d.unit().as_str(), d.default_checks), ("postgresql", true));

    // A planted file that names a unit Forge may not adopt is not read.
    save(dir.path(), &Descriptor { adopted_unit: "ssh.service".into(), ..svc("db", None) }).unwrap();
    assert!(load_all(dir.path()).is_empty());
}

#[test]
fn duplicate_ports_on_a_node_are_ambiguous() {
    let apps = vec![svc("a", Some(8080)), svc("b", Some(8080)), svc("c", Some(9090)), svc("d", None)];
    assert_eq!(ambiguous_ports(&apps), vec![8080]);
    let mut ctr = svc("e", Some(9090));
    ctr.runtime = Runtime::Container;
    assert_eq!(ambiguous_ports(&[svc("c", Some(9090)), ctr]), Vec::<u16>::new(), "containers publish ports");
}

#[test]
fn three_failures_turn_a_check_failing_and_one_success_restores_it() {
    let ok = || Attempt { ok: true, reason: String::new(), detail: String::new(), generation: "g1".into() };
    let bad = || Attempt { ok: false, reason: "timeout".into(), detail: "x".into(), generation: "g1".into() };
    let mut t = Tracked::new();
    assert_eq!(t.state, "pending");
    let d = DEFAULT_THRESHOLDS;
    t.apply(ok(), 1, d);
    assert_eq!(t.state, "passing");
    t.apply(bad(), 2, d);
    t.apply(bad(), 3, d);
    assert_eq!(t.state, "passing", "two failures are not enough");
    t.apply(bad(), 4, d);
    assert_eq!((t.state, t.reason.as_str()), ("failing", "timeout"));
    t.apply(ok(), 5, d);
    assert_eq!(t.state, "passing");

    // A new generation starts counting afresh.
    t.apply(bad(), 6, d);
    t.apply(bad(), 7, d);
    t.apply(Attempt { generation: "g2".into(), ..bad() }, 8, d);
    assert_eq!(t.state, "passing", "the restart reset the count");
}

/// Lab regression: starting outside a Tokio runtime must not panic.
#[test]
fn starting_outside_a_runtime_does_not_panic() {
    let dir = tempfile::tempdir().unwrap();
    init(dir.path());
    let r = Runner::default();
    r.ensure_started();
    assert!(!r.started.load(std::sync::atomic::Ordering::SeqCst), "not started without a runtime");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        r.ensure_started();
        r.ensure_started();
    });
    assert!(r.started.load(std::sync::atomic::Ordering::SeqCst), "started once inside the runtime");
}

#[test]
fn descriptors_with_bad_slugs_are_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let good = svc("api", Some(8080));
    let mut bad = svc("x", None);
    bad.name = "../../etc;rm".into();

    for d in [&good, &bad] {
        std::fs::write(dir.path().join(format!("{}.json", d.name.len())), serde_json::to_vec(d).unwrap()).unwrap();
    }

    assert_eq!(load_all(dir.path()), vec![good]);
}

/// Lab regression (check 5): an ambiguous port is a pass whose reason
/// must reach the server.
#[test]
fn a_pass_keeps_its_reason() {
    let mut t = Tracked::new();
    t.apply(
        Attempt { ok: true, reason: "ambiguous_port".into(), detail: "port 8131 twice".into(), generation: "g".into() },
        1,
        DEFAULT_THRESHOLDS,
    );
    assert_eq!((t.state, t.reason.as_str()), ("passing", "ambiguous_port"));
    t.apply(
        Attempt { ok: true, reason: String::new(), detail: String::new(), generation: "g".into() },
        2,
        DEFAULT_THRESHOLDS,
    );
    assert_eq!(t.reason, "", "a plain pass clears it");
}

/// Lab regression (check 3): container state comes from the unsigned
/// ContainerState lookup with four fields.
#[test]
fn container_state_maps_to_attempts() {
    let a = container_attempt(&serde_json::json!({"id": "abc", "running": true, "status": "running", "health": null}));
    assert!(a.ok && a.generation == "abc");
    let a = container_attempt(
        &serde_json::json!({"id": "abc", "running": true, "status": "running", "health": "unhealthy"}),
    );
    assert!(!a.ok && a.detail.contains("HEALTHCHECK"));
    let a = container_attempt(&serde_json::json!({"id": "abc", "running": false, "status": "exited", "health": null}));
    assert!(!a.ok && a.detail == "the container is exited");
}

#[test]
fn descriptors_carry_no_environment() {
    let spec: AppSpec = serde_json::from_value(serde_json::json!({
        "environment": "uat", "name": "api", "runtime": "systemd", "command": "x",
        "env": [["DB_PASSWORD", "s3cret"]], "listen_port": 8080
    }))
    .unwrap();
    let d = Descriptor::from_spec(&spec);
    let text = serde_json::to_string(&d).unwrap();
    assert!(!text.contains("s3cret") && !text.contains("DB_PASSWORD"), "{text}");
    assert_eq!((d.listen_port, d.default_checks, d.has_readiness), (Some(8080), true, false));
}

#[test]
fn reports_carry_changes_and_keepalives_only() {
    let r = Runner::default();
    let d = svc("api", None);
    r.record(&d, Attempt { ok: true, reason: String::new(), detail: String::new(), generation: "g".into() });
    let first = r.drain();
    assert_eq!(first.len(), 2, "liveness and readiness");
    assert!(r.drain().is_empty(), "nothing changed");

    for _ in 0..3 {
        r.record(
            &d,
            Attempt { ok: false, reason: "app_failure".into(), detail: String::new(), generation: "g".into() },
        );
    }

    let changed = r.drain();
    assert!(changed.iter().all(|h| h.state == "failing" && h.check == "default"), "{changed:?}");
}

/// The refusals of a health policy, as the control plane shows them.
#[test]
fn health_policy_refusals_are_pinned() {
    let dir = tempfile::tempdir().unwrap();
    let e = |spec: &str| apply_in(dir.path(), spec).unwrap_err().to_string();
    assert!(e("{").starts_with("invalid health spec: "));
    let api = serde_json::json!({
        "environment": "uat", "name": "api", "runtime": "systemd", "listen_port": 8080, "revision": 42,
        "policy": { "liveness": [{ "name": "live", "probe": { "type": "tcp", "port": 9 } }] }
    });
    assert_eq!(e(&api.to_string()), "uat/api is not deployed on this node");
}

/// Each refusal of a pushed health policy, with the kind the control plane
/// receives.
#[test]
fn health_policy_refusal_kinds_are_pinned() {
    use crate::error::seen;

    let dir = tempfile::tempdir().unwrap();
    let spec = |name: &str, port: u16| {
        serde_json::json!({
            "environment": "uat", "name": name, "runtime": "systemd", "listen_port": 8080, "revision": 42,
            "policy": { "liveness": [{ "name": "live", "probe": { "type": "tcp", "port": port } }] }
        })
        .to_string()
    };

    let parse = serde_json::from_str::<forge_catalog::health::ApplySpec>("{").unwrap_err();
    let e = apply_in(dir.path(), "{").unwrap_err();
    assert_eq!(seen(e), ("Invalid", format!("invalid health spec: {parse}")));

    let e = apply_in(dir.path(), &spec("../x", 9)).unwrap_err();
    assert_eq!(seen(e), ("Invalid", "invalid app name".to_owned()));

    let bad: forge_catalog::health::ApplySpec = serde_json::from_str(&spec("api", 0)).unwrap();
    let first = bad.policy.validate().into_iter().next().unwrap();
    let e = apply_in(dir.path(), &spec("api", 0)).unwrap_err();
    assert_eq!(seen(e), ("Invalid", format!("invalid health policy: {}: {}", first.field, first.message)));

    let e = apply_in(dir.path(), &spec("api", 9)).unwrap_err();
    assert_eq!(seen(e), ("NotFound", "uat/api is not deployed on this node".to_owned()));

    // The temporary file's place is taken by a folder: saving fails.
    save(dir.path(), &svc("api", Some(8080))).unwrap();
    std::fs::create_dir(dir.path().join(".uat-api.tmp")).unwrap();
    let e = apply_in(dir.path(), &spec("api", 9)).unwrap_err();
    let (kind, text) = seen(e);
    assert_eq!(kind, "Failed");

    // The OS text differs: EISDIR on Unix, "Access is denied" on Windows.
    if cfg!(unix) {
        let is_dir = std::io::Error::from_raw_os_error(21);
        assert_eq!(text, format!("saving the health policy: {is_dir}"));
    } else {
        assert!(text.starts_with("saving the health policy: "), "{text}");
    }
}
