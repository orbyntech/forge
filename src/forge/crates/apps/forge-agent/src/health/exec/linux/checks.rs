//! Native and container runs of one check.

use super::*;

pub(crate) async fn native(r: &CheckRef, check: &Check, opts: &RunOptions) -> ExecResult {
    let refused = |why| ExecResult::Refused { why };
    let Some((argv, stdin)) = native_command(&check.probe) else { return refused(Refusal::NoSuchCheck) };

    // The account is resolved here, on this node, never from a request.
    let Ok((account, uid, gid)) = crate::apps::app_account(&r.environment, &r.app).await else {
        return refused(Refusal::NoAccount);
    };

    if uid == 0 || gid == 0 {
        return refused(Refusal::NoAccount);
    }

    let base = forge_catalog::apps::app_home(&r.environment, &r.app);

    let Ok(input) = serde_json::to_vec(&Job { argv, stdin, account }) else {
        return refused(Refusal::WorkerFailed);
    };

    // This binary, by its absolute path: never a PATH lookup.
    let exe = match &opts.worker_exe {
        Some(p) => p.clone(),
        None => match std::env::current_exe() {
            Ok(p) => p,
            Err(_) => return refused(Refusal::WorkerFailed),
        },
    };

    // Before anything runs as the app: without a cage, no run.
    let Some(cage) = Cage::create(r).await else { return refused(Refusal::NotContained) };
    let limit = Duration::from_secs(u64::from(check.timeout_secs.max(1)));
    let mut cmd = tokio::process::Command::new(exe);
    cmd.args(["health-worker", &uid.to_string(), &gid.to_string(), &base, &limit.as_secs().to_string()]);

    if opts.unconfined() {
        cmd.arg(UNCONFINED_OK);
    }

    // Setting the uid as root also clears the supplementary groups; the
    // worker checks all of it again before it starts anything.
    let spawned = cmd
        .uid(uid)
        .gid(gid)
        .env_clear()
        .current_dir("/")
        .process_group(0)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn();
    let Ok(mut child) = spawned else { return refused(Refusal::WorkerFailed) };

    // The worker starts nothing before it has read its command, and it
    // gets the command only once it is in the cage.
    let caged = match child.id() {
        Some(pid) => cage.add(pid).await,
        None => false,
    };

    let (Some(mut stdin), Some(mut stdout), true) = (child.stdin.take(), child.stdout.take(), caged) else {
        let _ = child.kill().await;
        cage.end().await;

        return refused(if caged { Refusal::WorkerFailed } else { Refusal::NotContained });
    };

    let exchange = async {
        stdin.write_all(&input).await.ok()?;
        drop(stdin);
        let mut out = Vec::new();
        (&mut stdout).take(MAX_ANSWER as u64 + 1).read_to_end(&mut out).await.ok()?;
        (out.len() <= MAX_ANSWER).then_some(out)
    };
    let answer = tokio::time::timeout(limit, exchange).await;

    // On a timeout and after a normal end alike: whatever the command
    // started dies with the cage, wherever it moved itself.
    cage.end().await;
    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;

    let out = match answer {
        Err(_) => return ExecResult::TimedOut,
        Ok(None) => return refused(Refusal::WorkerFailed),
        Ok(Some(out)) => out,
    };

    let Ok(answer) = serde_json::from_slice::<Answer>(&out) else { return refused(Refusal::WorkerFailed) };
    let enforced = answer.abi >= MIN_LANDLOCK_ABI && matches!(answer.confined.as_str(), "full" | "partial");
    tracing::debug!(app = %r.key(), landlock = %answer.confined.chars().take(40).collect::<String>(), abi = answer.abi,
        "command check worker answered");

    match answer.outcome {
        WorkerOutcome::NotConfined => {
            tracing::warn!(landlock = %answer.confined.chars().take(200).collect::<String>(), abi = answer.abi,
                "command checks do not run on this node: Landlock ABI 3 is not enforced");
            refused(Refusal::NotConfined)
        }
        WorkerOutcome::Refused { reason } => {
            tracing::warn!(app = %r.key(), reason = %reason.chars().take(200).collect::<String>(),
                "the health check worker refused to run");
            refused(Refusal::WorkerFailed)
        }
        // A worker that says it ran without confinement is not believed
        // (unless a test build allowed exactly that).
        _ if !enforced && !opts.unconfined() => refused(Refusal::NotConfined),
        WorkerOutcome::StartFailed { detail } => ExecResult::StartFailed { detail: super::sanitize(detail.as_bytes()) },
        WorkerOutcome::Exited { code, output } => exited(&check.probe, code, &output),
        WorkerOutcome::Signaled { signal } => ExecResult::Signaled { signal },
    }
}

pub(crate) async fn container(
    r: &CheckRef,
    check: &Check,
    slot: &str,
    stuck: &Arc<crate::docker::StuckRuns>,
) -> ExecResult {
    use crate::docker::{ExecEnd, ExecTarget, exec_in_app};

    let Some(cmd) = container_command(&check.probe) else {
        return ExecResult::Refused { why: Refusal::NoSuchCheck };
    };

    let target = ExecTarget {
        container: if slot.is_empty() {
            format!("forge-app-{}-{}", r.environment, r.app)
        } else {
            format!("forge-app-{}-{}--{slot}", r.environment, r.app)
        },
        // The label Forge gives the app's container: the name alone
        // cannot tell `a-b`/`c` from `a`/`b-c`.
        app_label: format!("{}/{}", r.environment, r.app),
        check: r.key(),
    };
    let limit = Duration::from_secs(u64::from(check.timeout_secs.max(1)));
    match exec_in_app(&target, &cmd, limit, stuck).await {
        Ok(ExecEnd::Exited { code, output }) => exited(&check.probe, code, &output),
        Ok(ExecEnd::TimedOut) => ExecResult::TimedOut,
        Ok(ExecEnd::NotRunning) => ExecResult::NotRunning,
        Ok(ExecEnd::Foreign) => ExecResult::Refused { why: Refusal::ForeignContainer },
        Ok(ExecEnd::StillRunning) => ExecResult::Refused { why: Refusal::Busy },
        Ok(ExecEnd::StartFailed { detail }) => ExecResult::StartFailed { detail: super::sanitize(detail.as_bytes()) },
        Err(e) => {
            tracing::debug!(app = %r.key(), error = %e, "docker exec for a health check failed");
            ExecResult::Refused { why: Refusal::NoDocker }
        }
    }
}
