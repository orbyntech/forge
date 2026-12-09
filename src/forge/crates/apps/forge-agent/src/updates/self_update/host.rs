//! Where binaries live, the host port, downloads and the apply entry point.

use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_proto::messages::RefusalCode;
use serde_json::Value;

use crate::error::{AgentError, AgentResult};
use crate::executor::CommandError;

use super::*;

/// Where the binaries and the helper's state live: [`Layout::system`] on a
/// node, temporary folders in tests.
#[derive(Debug, Clone)]
pub struct Layout {
    pub agent_bin: PathBuf,
    pub helper_bin: PathBuf,
    /// Root-only state of the helper ([`HELPER_STATE`]).
    pub state: PathBuf,
    /// The agent's state folder (its copy of the pending marker).
    pub agent_dir: PathBuf,
}

impl Layout {
    #[must_use]
    pub fn system(agent_dir: &Path) -> Self {
        Self {
            agent_bin: PathBuf::from(AGENT_BIN),
            helper_bin: PathBuf::from(HELPER_BIN),
            state: PathBuf::from(HELPER_STATE),
            agent_dir: agent_dir.to_path_buf(),
        }
    }

    pub(crate) fn bins(&self) -> [&Path; 2] {
        [&self.agent_bin, &self.helper_bin]
    }
}

/// What an update needs from the node, replaced in tests.
pub trait UpdateHost {
    /// systemd supervises the agent and helper.
    fn supervised(&self) -> bool;
    /// Downloads `url` to `to`.
    ///
    /// # Errors
    /// When the download fails; `unsupported` without `curl`.
    fn download(&self, url: &str, to: &Path) -> Result<(), CommandError>;
    /// What `<bin> --version` prints.
    ///
    /// # Errors
    /// When it does not run or fails.
    fn report_version(&self, bin: &Path) -> AgentResult<String>;
    /// Restarts helper and agent a few seconds after this reply.
    ///
    /// # Errors
    /// When the restart cannot be scheduled.
    fn restart(&self) -> AgentResult<()>;
    /// systemd's restart counter of the agent unit.
    fn agent_restarts(&self) -> Option<u32>;
}

/// The node itself.
#[derive(Debug, Clone, Copy)]
pub struct SystemHost;

impl UpdateHost for SystemHost {
    fn supervised(&self) -> bool {
        Path::new("/run/systemd/system").exists()
    }

    fn download(&self, url: &str, to: &Path) -> Result<(), CommandError> {
        download(url, to)
    }

    fn report_version(&self, bin: &Path) -> AgentResult<String> {
        use std::io::Read as _;

        // A clean environment, the staging folder as working folder, and a
        // time limit: the binary is verified, but runs as root while the
        // update lock is held.
        let mut child = std::process::Command::new(bin)
            .arg("--version")
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .current_dir(bin.parent().unwrap_or(Path::new("/")))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| AgentError::failed(format!("dry run: {e}")))?;
        let deadline = std::time::Instant::now() + DRY_RUN_LIMIT;

        let status = loop {
            match child.try_wait().map_err(|e| AgentError::failed(format!("dry run: {e}")))? {
                Some(st) => break st,
                None if std::time::Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();

                    return Err(AgentError::failed(format!(
                        "dry run: {} did not answer within {DRY_RUN_LIMIT:?}",
                        bin.display()
                    )));
                }
                None => std::thread::sleep(Duration::from_millis(50)),
            }
        };

        let mut out = String::new();

        if let Some(mut o) = child.stdout.take() {
            let _ = o.by_ref().take(4096).read_to_string(&mut out);
        }

        if status.success() {
            Ok(out)
        } else {
            Err(AgentError::failed(format!("dry run: {} exited with {status}", bin.display())))
        }
    }

    fn restart(&self) -> AgentResult<()> {
        restart_later()
    }

    fn agent_restarts(&self) -> Option<u32> {
        agent_restarts()
    }
}

/// Checks the spec before anything touches the disk.
pub fn validate(u: &UpdateSpec) -> AgentResult<()> {
    let hex64 = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    if !hex64(&u.agent_sha256) || !hex64(&u.helper_sha256) {
        return Err(AgentError::invalid("invalid checksums"));
    }

    if !matches!(u.arch.as_str(), "x86_64" | "aarch64") {
        return Err(AgentError::unsupported("unsupported architecture"));
    }

    if u.version.is_empty()
        || u.version.len() > 64
        || !u.version.bytes().all(|b| b.is_ascii_alphanumeric() || b"._+-~".contains(&b))
    {
        return Err(AgentError::invalid("invalid version"));
    }

    let base = url::Url::parse(&u.download_base).map_err(|_| AgentError::invalid("invalid download base"))?;
    if !matches!(base.scheme(), "http" | "https") || base.host_str().is_none() || base.query().is_some() {
        return Err(AgentError::invalid("download base must be an http(s) URL without a query"));
    }

    Ok(())
}

pub(crate) fn sha256_file(p: &Path) -> AgentResult<String> {
    sha256_nofollow(p, MAX_BYTES).map(|(hex, _)| hex).map_err(|e| AgentError::io(p.display().to_string(), e))
}

pub(crate) fn download(url: &str, to: &Path) -> Result<(), CommandError> {
    let out = std::process::Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=http,https",
            // The control plane may redirect to its release store (GitHub
            // releases redirect again to their CDN). Following is safe: each
            // file is checked against the SHA-256 in the signed command.
            "--max-redirs",
            "5",
            "--proto-redir",
            "=https",
            "--max-time",
            "600",
            "--max-filesize",
            &MAX_BYTES.to_string(),
            "-o",
        ])
        .arg(to)
        .arg(url)
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => {
                CommandError::refused(RefusalCode::Unsupported, "self-update needs curl on this node; install curl")
            }
            _ => CommandError::from(format!("curl: {e}")),
        })?;

    if out.status.success() {
        Ok(())
    } else {
        Err(format!("download failed: {}", String::from_utf8_lossy(&out.stderr).trim()).into())
    }
}

pub(crate) fn restart_later() -> AgentResult<()> {
    // After this reply: restart helper and agent outside this process.
    let out = std::process::Command::new("systemd-run")
        .args([
            "--quiet",
            "--collect",
            "--on-active=3",
            // A timer fires within its accuracy window, one minute by
            // default: without this the restart came 3 to 63 seconds later.
            "--timer-property=AccuracySec=1s",
            &format!("--unit=forge-agent-update-{}", now_ms()),
            "/bin/systemctl",
            "restart",
            "forge-agent-helper.service",
            "forge-agent.service",
        ])
        .output()
        .map_err(|e| AgentError::failed(format!("systemd-run: {e}")))?;

    if out.status.success() {
        Ok(())
    } else {
        Err(AgentError::tool(format!("systemd-run failed: {}", String::from_utf8_lossy(&out.stderr).trim())))
    }
}

/// Runs in the root helper: download, verify, stage, swap, restart.
///
/// # Errors
/// A [`CommandError`]; refusals the control plane acts on carry a code
/// (`unsupported`: no systemd or curl; `busy`: another update runs;
/// `downgrade`: an older version without `allow_downgrade`).
pub fn apply(u: &UpdateSpec, agent_dir: &Path) -> Result<Value, CommandError> {
    apply_in(u, &Layout::system(agent_dir), &SystemHost)
}
