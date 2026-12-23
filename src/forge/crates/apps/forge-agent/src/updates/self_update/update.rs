//! Applying, rolling back and confirming an update, and the watchdog.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::error::AgentResult;
use crate::executor::CommandError;
use crate::updates::error::{UpdatesError, UpdatesResult};

use super::*;

/// The version `<bin> --version` prints (`forge-agent 1.2.3`).
pub(crate) fn reported_version(host: &dyn UpdateHost, bin: &Path, want: &str) -> UpdatesResult<()> {
    let out = host.report_version(bin)?;
    if out.split_whitespace().nth(1) == Some(want) {
        Ok(())
    } else {
        let name = bin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Err(UpdatesError::WrongVersion { name, reported: out.trim().to_owned(), want: want.to_owned() })
    }
}

/// [`apply`] on `l` through `host`; refusals carry their code.
pub(crate) fn apply_in(u: &UpdateSpec, l: &Layout, host: &dyn UpdateHost) -> Result<Value, CommandError> {
    update_in(u, l, host).map_err(CommandError::from)
}

/// The hashes an update installs (lower-case hex).
pub(crate) struct Wanted {
    agent: String,
    helper: String,
    /// Set only when the node's forge-dns is to be replaced.
    dns: Option<String>,
}

/// The offered forge-dns, when this node has another one installed. A node
/// without forge-dns stays without: the installer also sets up its user and
/// unit.
fn outdated_dns(u: &UpdateSpec, l: &Layout) -> UpdatesResult<Option<String>> {
    let Some(want) = u.dns_sha256.as_deref().map(str::to_lowercase) else { return Ok(None) };

    Ok(hash_of(&l.dns_bin)?.is_some_and(|have| have != want).then_some(want))
}

fn update_in(u: &UpdateSpec, l: &Layout, host: &dyn UpdateHost) -> UpdatesResult<Value> {
    validate(u)?;

    if !host.supervised() {
        return Err(UpdatesError::NoSystemd);
    }

    // Root-only staging: what is checked below is exactly what gets installed.
    ensure_private_dir(&l.state)?;
    let _lock = UpdateLock::acquire(&l.state)?;
    recover_in(l, host);
    let want = Wanted {
        agent: u.agent_sha256.to_lowercase(),
        helper: u.helper_sha256.to_lowercase(),
        dns: outdated_dns(u, l)?,
    };

    // Idempotent by what is installed, not by this helper's version: a
    // retry after the swap restarts (if needed) instead of swapping again.
    if hash_of(&l.agent_bin)?.as_deref() == Some(want.agent.as_str())
        && hash_of(&l.helper_bin)?.as_deref() == Some(want.helper.as_str())
        && want.dns.is_none()
    {
        let pending = read_marker(&l.state.join(PENDING)).is_some_and(|p| p.to == u.version);
        if pending {
            host.restart()?;
        }

        return Ok(
            json!({ "updated": false, "version": u.version, "reason": "already installed", "restarting": pending }),
        );
    }

    if forge_sdk::release::compare_release(&u.version, crate::VERSION) == std::cmp::Ordering::Less && !u.allow_downgrade
    {
        return Err(UpdatesError::Downgrade { version: u.version.clone(), current: crate::VERSION });
    }

    // A staging folder per request; earlier ones are left-overs.
    if let Ok(dir) = std::fs::read_dir(&l.state) {
        for e in dir.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("update-staging")) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }

    let stage = l.state.join(format!("update-staging-{}", now_ms()));
    ensure_private_dir(&stage)?;
    let r = stage_and_swap(u, l, host, &stage, &want);
    let _ = std::fs::remove_dir_all(&stage);
    let pending = r?;

    if want.dns.is_some() {
        host.restart_dns();
    }

    host.restart()?;

    Ok(json!({ "updated": true, "from": pending.from, "to": pending.to, "restarting_in_secs": 3 }))
}

/// Downloads, checks and dry-runs the binaries in `stage`, then swaps them
/// in under the intent marker and writes the pending marker.
pub(crate) fn stage_and_swap(
    u: &UpdateSpec,
    l: &Layout,
    host: &dyn UpdateHost,
    stage: &Path,
    want: &Wanted,
) -> UpdatesResult<Pending> {
    let base = u.download_base.trim_end_matches('/');
    let mut parts = vec![
        ("forge-agent-helper", &l.helper_bin, want.helper.as_str()),
        ("forge-agent", &l.agent_bin, want.agent.as_str()),
    ];
    parts.extend(want.dns.as_deref().map(|sha| ("forge-dns", &l.dns_bin, sha)));

    for (name, _, _) in &parts {
        host.download(&format!("{base}/agent/download/linux/{}/{name}", u.arch), &stage.join(name))?;
    }

    for (name, _, sha) in &parts {
        if sha256_file(&stage.join(name))? != *sha {
            return Err(UpdatesError::ChecksumMismatch);
        }
    }

    // Dry run: every new binary must start and report the expected version;
    // a helper that cannot start would leave the node without its watchdog.
    for (name, _, _) in &parts {
        let staged = stage.join(name);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))?;
        }
        reported_version(host, &staged, &u.version)?;
    }

    let files = parts
        .iter()
        .map(|(_, path, sha)| Ok(IntentFile { path: path.to_path_buf(), old: hash_of(path)?, new: (*sha).to_owned() }))
        .collect::<UpdatesResult<Vec<_>>>()?;
    let intent = Intent { from: crate::VERSION.to_owned(), to: u.version.clone(), files };
    write_nofollow(&l.state.join(INTENT), &serde_json::to_vec(&intent)?)?;
    sync_dir(&l.state)?;

    for ((name, _, _), f) in parts.iter().zip(&intent.files) {
        if let Err(e) = install_file(&stage.join(name), &f.path, &f.new) {
            // Undo what was swapped; the intent marker goes with it.
            recover_in(l, host);
            return Err(e);
        }
    }

    let pending = Pending {
        from: crate::VERSION.to_owned(),
        to: u.version.clone(),
        started_ms: now_ms(),
        helper_starts: 0,
        agent_restarts_base: host.agent_restarts(),
    };
    save_pending(&pending, &l.agent_dir, &l.state)?;
    let _ = std::fs::remove_file(l.state.join(INTENT));
    sync_dir(&l.state)?;

    Ok(pending)
}

/// Restores the previous binaries and restarts (watchdog). False while an
/// update holds the lock.
pub fn rollback(agent_dir: &Path, reason: &str) -> bool {
    rollback_in(&Layout::system(agent_dir), &SystemHost, reason)
}

/// Returns false, doing nothing, while an update holds the lock (the
/// watchdog tries again on its next tick).
pub(crate) fn rollback_in(l: &Layout, host: &dyn UpdateHost, reason: &str) -> bool {
    let Ok(_lock) = UpdateLock::acquire(&l.state) else { return false };
    eprintln!("forge-agent-helper: self-update rollback ({reason})");

    let dns_changed = prev(&l.dns_bin).exists();

    for b in l.bins() {
        if prev(b).exists() {
            let _ = std::fs::rename(prev(b), b);
        }
    }

    if dns_changed {
        host.restart_dns();
    }

    if let Some(dir) = l.agent_bin.parent() {
        let _ = sync_dir(dir);
    }

    let _ = std::fs::rename(l.state.join(PENDING), l.state.join("update-rolled-back.json"));
    let _ = std::fs::remove_file(marker(&l.agent_dir));
    let _ = host.restart();

    true
}

/// Clears the marker (called by the new agent after a good heartbeat).
pub fn confirm(agent_dir: &Path) -> AgentResult<Value> {
    confirm_in(&Layout::system(agent_dir))
}

pub(crate) fn confirm_in(l: &Layout) -> AgentResult<Value> {
    let (agent_dir, state) = (l.agent_dir.as_path(), l.state.as_path());

    // Never while an update runs or a swap is half done: confirming removes
    // the `.prev` copies a rollback or recovery needs.
    let _lock = match state.exists().then(|| UpdateLock::acquire(state)) {
        Some(Err(_)) => return Ok(json!({ "confirmed": false, "reason": "an update is running" })),
        lock => lock,
    };

    if state.join(INTENT).exists() {
        return Ok(json!({ "confirmed": false, "reason": "an update is not finished" }));
    }

    let real = state.join(PENDING);

    // An update started by an older helper only left the agent's copy.
    let Some(p) = read_marker(&real).or_else(|| read_marker(&marker(agent_dir))) else {
        let _ = std::fs::remove_file(marker(agent_dir));
        return Ok(json!({ "confirmed": false }));
    };

    if p.to != crate::VERSION {
        // The helper must run the new version too; otherwise wait.
        return Ok(json!({ "confirmed": false, "reason": "helper is not the new version yet" }));
    }

    if real.exists() {
        let _ = std::fs::rename(&real, state.join("update-last.json"));
    }

    let _ = std::fs::remove_file(marker(agent_dir));

    for b in l.bins() {
        let _ = std::fs::remove_file(prev(b));
    }

    Ok(json!({ "confirmed": true, "version": p.to }))
}

/// Helper start: counts starts with a marker present and arms the timer.
/// Returns the deadline to watch, if any.
pub fn watchdog_start(agent_dir: &Path) -> Option<Duration> {
    watchdog_start_in(&Layout::system(agent_dir), &SystemHost)
}

pub(crate) fn watchdog_start_in(l: &Layout, host: &dyn UpdateHost) -> Option<Duration> {
    let (agent_dir, state) = (l.agent_dir.as_path(), l.state.as_path());

    // An update started by an older helper only left the agent's copy: adopt it.
    let mut p = read_marker(&state.join(PENDING)).or_else(|| read_marker(&marker(agent_dir)))?;
    p.helper_starts += 1;

    if let Err(e) =
        ensure_private_dir(state).map_err(UpdatesError::from).and_then(|()| save_pending(&p, agent_dir, state))
    {
        eprintln!("forge-agent-helper: self-update marker: {e}");
    }

    // The update restarts the helper once itself.
    if p.helper_starts > MAX_STARTS + 1 {
        // At start nothing else holds the lock; if something does, the
        // next start tries again.
        let _ = rollback_in(l, host, "too many restarts");
        return None;
    }

    let elapsed = u64::try_from(now_ms() - p.started_ms).unwrap_or(0);

    Some(CONFIRM_WITHIN.saturating_sub(Duration::from_millis(elapsed)))
}

/// How often systemd restarted the agent unit by itself (`NRestarts`). A
/// manual restart, like the one the update does, does not count.
pub(crate) fn agent_restarts() -> Option<u32> {
    let out = std::process::Command::new("/bin/systemctl")
        .args(["show", "forge-agent.service", "--property=NRestarts", "--value"])
        .output()
        .ok()?;

    if !out.status.success() {
        return None;
    }

    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// Records what the agent's restart counter shows now. True when systemd has
/// restarted the agent [`MAX_STARTS`] times since the update: a crash loop.
pub(crate) fn agent_crash_loop_in(agent_dir: &Path, state: &Path, restarts: u32) -> bool {
    let Some(mut p) = read_marker(&state.join(PENDING)) else { return false };

    // First reading, or systemd reset its counter (the update's own restart).
    let base = match p.agent_restarts_base {
        Some(b) if b <= restarts => b,
        _ => {
            p.agent_restarts_base = Some(restarts);

            if let Err(e) = save_pending(&p, agent_dir, state) {
                eprintln!("forge-agent-helper: self-update marker: {e}");
            }

            restarts
        }
    };

    restarts - base >= MAX_STARTS
}

/// Helper task: while the marker is there, rolls back when the new agent
/// keeps crashing or has not confirmed at the deadline.
pub async fn watchdog(agent_dir: PathBuf) {
    let Some(wait) = watchdog_start(&agent_dir) else { return };
    let state = Path::new(HELPER_STATE);
    let deadline = tokio::time::Instant::now() + wait;

    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        tokio::time::sleep(left.min(WATCH_EVERY)).await;

        if !state.join(PENDING).exists() {
            return;
        }

        let reason = if tokio::time::Instant::now() >= deadline {
            Some("the new agent did not reconnect in time")
        } else {
            let restarts = tokio::task::spawn_blocking(agent_restarts).await.ok().flatten();
            restarts
                .is_some_and(|n| agent_crash_loop_in(&agent_dir, state, n))
                .then_some("the new agent keeps crashing")
        };

        if let Some(reason) = reason {
            let dir = agent_dir.clone();

            // A rollback waits for an update that holds the lock: next tick.
            if tokio::task::spawn_blocking(move || rollback(&dir, reason)).await.unwrap_or(false) {
                return;
            }
        }
    }
}
