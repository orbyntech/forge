//! Running nginx: writing site files and swapping a configuration safely.

use std::path::Path;

use forge_catalog::sites::{CACHE_DIR, CUSTOM_DIR, HTPASSWD_DIR, LOG_DIR, SITES_DIR, TLS_DIR};
use tokio::process::Command;

use crate::error::{AgentError, AgentResult};

pub(crate) async fn run(cmd: &str, args: &[&str]) -> AgentResult<String> {
    let out = Command::new(cmd).args(args).output().await.map_err(|e| AgentError::io(cmd, e))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if out.status.success() { Ok(text) } else { Err(AgentError::tool(text.trim())) }
}

pub(crate) fn nginx_bin() -> AgentResult<&'static str> {
    ["/usr/sbin/nginx", "/usr/bin/nginx"]
        .into_iter()
        .find(|p| Path::new(p).exists())
        .ok_or_else(|| AgentError::unsupported("Nginx is not installed on this node (App Store → Nginx)"))
}

pub(crate) async fn reload(nginx: &str) -> AgentResult<()> {
    if Path::new("/run/systemd/system").is_dir() {
        run("systemctl", &["reload", "nginx"]).await.map(|_| ())
    } else if run("pgrep", &["-x", "nginx"]).await.is_ok() {
        run(nginx, &["-s", "reload"]).await.map(|_| ())
    } else {
        run(nginx, &[]).await.map(|_| ())
    }
}

/// The group nginx's workers run as (`www-data` on Debian/Ubuntu, `nginx`
/// on RHEL-likes), from `/etc/group`.
#[cfg(unix)]
fn nginx_group() -> Option<u32> {
    let groups = std::fs::read_to_string("/etc/group").ok()?;
    ["www-data", "nginx"].iter().find_map(|name| {
        groups.lines().find_map(|l| {
            let mut f = l.split(':');
            (f.next() == Some(name)).then(|| f.nth(1)?.parse().ok()).flatten()
        })
    })
}

/// Writes a file; certificates and keys under [`TLS_DIR`] are root-only
/// (0600); `htpasswd` files are 0640, readable by nginx's worker group only.
fn write_file(path: &str, content: &str) -> AgentResult<()> {
    #[cfg(unix)]
    if path.starts_with(HTPASSWD_DIR) {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o640)
            .open(path)
            .map_err(|e| AgentError::io(path, e))?;
        f.set_permissions(std::fs::Permissions::from_mode(0o640)).map_err(|e| AgentError::io(path, e))?;

        // Without nginx's group the workers could not read the file.
        let gid = nginx_group().ok_or_else(|| {
            AgentError::unsupported("neither the www-data nor the nginx group exists; is Nginx installed?")
        })?;
        std::os::unix::fs::fchown(&f, Some(0), Some(gid)).map_err(|e| AgentError::io(path, e))?;

        return f.write_all(content.as_bytes()).map_err(|e| AgentError::io(path, e));
    }
    #[cfg(unix)]
    if path.starts_with(TLS_DIR) {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| AgentError::io(path, e))?;

        // An existing file keeps its mode on open: tighten it explicitly.
        f.set_permissions(std::fs::Permissions::from_mode(0o600)).map_err(|e| AgentError::io(path, e))?;

        return f.write_all(content.as_bytes()).map_err(|e| AgentError::io(path, e));
    }
    std::fs::write(path, content).map_err(|e| AgentError::io(path, e))
}

/// The nginx binary and the directories a swap writes into.
pub(super) struct Nginx<'a> {
    pub(super) bin: &'a str,
    pub(super) dirs: &'a [&'a str],
    /// Reload after a passing test (off in tests).
    pub(super) reload: bool,
}

/// Writes `files`, runs `nginx -t`, reloads. Restores the previous files when
/// the test fails, so a bad custom configuration never takes the edge down.
pub(super) async fn swap(files: &[(String, Option<String>)]) -> AgentResult<String> {
    let dirs = [SITES_DIR, CUSTOM_DIR, TLS_DIR, HTPASSWD_DIR, LOG_DIR, CACHE_DIR];
    swap_with(&Nginx { bin: nginx_bin()?, dirs: &dirs, reload: true }, files).await
}

pub(super) async fn swap_with(nginx: &Nginx<'_>, files: &[(String, Option<String>)]) -> AgentResult<String> {
    for d in nginx.dirs {
        std::fs::create_dir_all(d)?;
    }

    #[cfg(unix)]
    if nginx.dirs.contains(&TLS_DIR) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(TLS_DIR, std::fs::Permissions::from_mode(0o700))?;
    }
    let previous: Vec<(String, Option<String>)> =
        files.iter().map(|(p, _)| (p.clone(), std::fs::read_to_string(p).ok())).collect();
    let apply = |set: &[(String, Option<String>)]| -> AgentResult<()> {
        for (p, content) in set {
            match content {
                Some(c) => write_file(p, c)?,
                None => {
                    let _ = std::fs::remove_file(p);
                }
            }
        }

        Ok(())
    };
    apply(files)?;

    if let Err(e) = run(nginx.bin, &["-t"]).await {
        apply(&previous)?;
        return Err(AgentError::tool(format!("nginx -t failed; previous configuration restored:\n{e}")));
    }

    if nginx.reload {
        reload(nginx.bin).await?;
    }

    Ok("nginx configuration test passed; reloaded".into())
}
