//! Shared paths and small shell and file helpers.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Stdio;

use tokio::process::Command;

pub(crate) const SUPERVISE_DIR: &str = "/run/forge/apps";
pub(crate) const LOG_DIR: &str = "/var/log/forge/apps";

pub(crate) fn has_systemd() -> bool {
    Path::new("/run/systemd/system").is_dir()
}

pub(crate) async fn sh(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(cmd).args(args).stdin(Stdio::null()).output().await.map_err(|e| format!("{cmd}: {e}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if out.status.success() { Ok(text) } else { Err(format!("{cmd} {}: {}", args.join(" "), text.trim())) }
}

/// Creates `dir` and sets `mode` (the helper may run with a restrictive umask).
pub(crate) fn mkdir(dir: &str, mode: u32) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{dir}: {e}"))?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).map_err(|e| format!("{dir}: {e}"))
}

pub(crate) fn write(path: &str, content: &str, mode: u32) -> Result<(), String> {
    if let Some(dir) = Path::new(path).parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }

    let tmp = format!("{path}.tmp");
    std::fs::write(&tmp, content).map_err(|e| format!("{tmp}: {e}"))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())?;

    std::fs::rename(&tmp, path).map_err(|e| format!("{path}: {e}"))
}
