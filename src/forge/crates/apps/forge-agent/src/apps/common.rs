//! Shared paths and small shell and file helpers.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Stdio;

use tokio::process::Command;

use super::error::{AppsError, AppsResult};

pub(crate) const SUPERVISE_DIR: &str = "/run/forge/apps";
pub(crate) const LOG_DIR: &str = "/var/log/forge/apps";

pub(crate) fn has_systemd() -> bool {
    Path::new("/run/systemd/system").is_dir()
}

pub(crate) async fn sh(cmd: &str, args: &[&str]) -> AppsResult<String> {
    let out = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|source| AppsError::Spawn { program: cmd.to_owned(), source })?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));

    if out.status.success() {
        Ok(text)
    } else {
        Err(AppsError::CommandFailed { command: format!("{cmd} {}", args.join(" ")), output: text.trim().to_owned() })
    }
}

/// Creates `dir` and sets `mode` (the helper may run with a restrictive umask).
pub(crate) fn mkdir(dir: &str, mode: u32) -> AppsResult<()> {
    std::fs::create_dir_all(dir).map_err(|source| AppsError::File { path: dir.to_owned(), source })?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode))
        .map_err(|source| AppsError::File { path: dir.to_owned(), source })
}

pub(crate) fn write(path: &str, content: &str, mode: u32) -> AppsResult<()> {
    if let Some(dir) = Path::new(path).parent() {
        std::fs::create_dir_all(dir).map_err(|source| AppsError::File { path: dir.display().to_string(), source })?;
    }

    let tmp = format!("{path}.tmp");
    std::fs::write(&tmp, content).map_err(|source| AppsError::File { path: tmp.clone(), source })?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode)).map_err(AppsError::from)?;

    std::fs::rename(&tmp, path).map_err(|source| AppsError::File { path: path.to_owned(), source })
}
