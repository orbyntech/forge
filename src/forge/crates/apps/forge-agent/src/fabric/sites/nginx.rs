//! Running nginx: writing site files and swapping a configuration safely.

use std::path::Path;

use forge_catalog::sites::{CACHE_DIR, CUSTOM_DIR, HTPASSWD_DIR, LOG_DIR, PAGES_DIR, SITES_DIR, TLS_DIR};
use tokio::process::Command;

use crate::fabric::error::{FabricError, FabricResult};

pub(crate) async fn run(cmd: &str, args: &[&str]) -> FabricResult<String> {
    let out = Command::new(cmd).args(args).output().await.map_err(|e| FabricError::spawn(cmd, e))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if out.status.success() { Ok(text) } else { Err(FabricError::ProgramFailed { output: text.trim().to_owned() }) }
}

/// The whole configuration of this node, as Nginx reads it. Its warnings go to
/// the error output and are not part of any file.
pub(super) async fn dump(nginx: &str) -> FabricResult<String> {
    let out = Command::new(nginx).arg("-T").output().await.map_err(|e| FabricError::spawn(nginx, e))?;

    if !out.status.success() {
        return Err(FabricError::ProgramFailed { output: String::from_utf8_lossy(&out.stderr).trim().to_owned() });
    }

    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub(crate) fn nginx_bin() -> FabricResult<&'static str> {
    ["/usr/sbin/nginx", "/usr/bin/nginx"].into_iter().find(|p| Path::new(p).exists()).ok_or(FabricError::NoNginx)
}

pub(crate) async fn reload(nginx: &str) -> FabricResult<()> {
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
fn write_file(path: &str, content: &str) -> FabricResult<()> {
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
            .map_err(|e| FabricError::file(path, e))?;
        f.set_permissions(std::fs::Permissions::from_mode(0o640)).map_err(|e| FabricError::file(path, e))?;

        // Without nginx's group the workers could not read the file.
        let gid = nginx_group().ok_or(FabricError::NoNginxGroup)?;
        std::os::unix::fs::fchown(&f, Some(0), Some(gid)).map_err(|e| FabricError::file(path, e))?;

        return f.write_all(content.as_bytes()).map_err(|e| FabricError::file(path, e));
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
            .map_err(|e| FabricError::file(path, e))?;

        // An existing file keeps its mode on open: tighten it explicitly.
        f.set_permissions(std::fs::Permissions::from_mode(0o600)).map_err(|e| FabricError::file(path, e))?;

        return f.write_all(content.as_bytes()).map_err(|e| FabricError::file(path, e));
    }
    std::fs::write(path, content).map_err(|e| FabricError::file(path, e))?;

    // Nginx's workers read a page themselves, whatever the helper's umask.
    #[cfg(unix)]
    if path.starts_with(PAGES_DIR) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644))
            .map_err(|e| FabricError::file(path, e))?;
    }

    Ok(())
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
pub(crate) async fn swap(files: &[(String, Option<String>)]) -> FabricResult<String> {
    let dirs = [SITES_DIR, CUSTOM_DIR, TLS_DIR, HTPASSWD_DIR, LOG_DIR, CACHE_DIR, PAGES_DIR];
    let done = swap_with(&Nginx { bin: nginx_bin()?, dirs: &dirs, reload: true }, files).await?;

    // The site works without it: a node that cannot rotate only says so.
    if let Err(e) = super::log_rotation::ensure(Path::new(super::log_rotation::RULES)) {
        eprintln!("forge-agent-helper: the logs of sites are not rotated: {e}");
    }

    Ok(done)
}

pub(super) async fn swap_with(nginx: &Nginx<'_>, files: &[(String, Option<String>)]) -> FabricResult<String> {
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
    let apply = |set: &[(String, Option<String>)]| -> FabricResult<()> {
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
        return Err(FabricError::NginxTestFailed(Box::new(e)));
    }

    if nginx.reload {
        reload(nginx.bin).await?;
    }

    Ok("nginx configuration test passed; reloaded".into())
}
