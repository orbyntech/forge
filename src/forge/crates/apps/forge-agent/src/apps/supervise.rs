//! The helper's own supervisor for hosts without systemd.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use forge_catalog::AppSpec;
use tokio::process::Command;

use super::error::{AppsError, AppsResult};
use super::*;
use crate::error::AgentResult;

/// One run of the launcher as the app user, with the app's environment.
pub(crate) async fn run_once(spec: &AppSpec, limit: Duration) -> AppsResult<i32> {
    mkdir("/var/log/forge", 0o755)?;
    mkdir(LOG_DIR, 0o750)?;
    let log = std::fs::OpenOptions::new().create(true).append(true).open(log_path(spec)).map_err(AppsError::from)?;
    let err = log.try_clone().map_err(AppsError::from)?;
    let wd = if spec.working_dir.is_empty() { spec.home() } else { spec.working_dir.clone() };

    // Resolved before env_clear(): the child's PATH would not find /usr/sbin.
    let runuser = ["/usr/sbin/runuser", "/sbin/runuser", "/usr/bin/runuser"]
        .into_iter()
        .find(|p| Path::new(p).exists())
        .ok_or(AppsError::NoRunuser)?;
    let user = find_user(spec).await?.ok_or(AppsError::AccountMissing)?;
    let mut child = Command::new(runuser)
        .args(["-u", &user, "--", &spec.launcher()])
        .current_dir(&wd)
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .env("HOME", spec.home())
        .env("LANG", "C.UTF-8")
        .envs(load_env(spec))
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err)
        .kill_on_drop(true)
        .spawn()
        .map_err(AppsError::from)?;
    let status =
        tokio::time::timeout(limit, child.wait()).await.map_err(|_| AppsError::TimedOut)?.map_err(AppsError::from)?;

    Ok(status.code().unwrap_or(-1))
}

/// Clears systemd's start-rate counter for `unit`, so a deploy or an
/// operator's start is not refused because of earlier starts: the unit's
/// `StartLimitBurst` should count automatic restarts after it, not every
/// start in the window. Best effort: a unit that never failed has nothing
/// to reset, and `systemctl` reports that as an error.
pub(crate) async fn reset_start_limit(unit: &str) {
    let _ = sh("systemctl", &["reset-failed", &format!("{unit}.service")]).await;
}

/// Whether the supervisor starts the app again after it ended with `exit`
/// (`None`: it could not be started), having restarted it `restarts` times.
pub(crate) fn restart_again(spec: &AppSpec, exit: Option<i32>, restarts: u32) -> bool {
    use forge_catalog::apps::RestartPolicy;

    let max = spec.restart_max_attempts;

    match spec.effective_restart() {
        RestartPolicy::No => false,
        RestartPolicy::Always | RestartPolicy::UnlessStopped => true,
        RestartPolicy::OnFailure => exit != Some(0) && (max == 0 || restarts < max),
    }
}

/// `forge-agent-helper supervise <spec.json>`: keeps a native service running
/// where there is no systemd. It starts the app again 3 s after it ends, as
/// its restart policy says: `on-failure` only after a non-zero exit and at
/// most `restart_max_attempts` times (`0` = no limit).
pub async fn supervise(spec_file: &str) -> AgentResult<()> {
    Ok(supervise_in(spec_file).await?)
}

/// [`supervise`] with the feature's error.
async fn supervise_in(spec_file: &str) -> AppsResult<()> {
    let text = std::fs::read_to_string(spec_file).map_err(AppsError::from)?;
    let spec: AppSpec = serde_json::from_str(&text).map_err(AppsError::from)?;
    spec.validate().map_err(AppsError::Rejected)?;
    let mut restarts = 0u32;

    loop {
        // Errors starting the app go to its log, where the console shows them.
        let (exit, note) = match run_once(&spec, Duration::from_secs(365 * 24 * 3600)).await {
            Ok(code) => (Some(code), format!("forge: process exited with status {code}")),
            Err(e) => (None, format!("forge: could not start the app: {e}")),
        };

        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log_path(&spec)) {
            use std::io::Write;
            let _ = writeln!(f, "{note}");
        }

        if !restart_again(&spec, exit, restarts) {
            return Ok(());
        }

        restarts = restarts.saturating_add(1);
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}
