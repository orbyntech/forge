//! The launcher folder `<home>/.forge`: env, launcher scripts and runtime paths.

use std::os::fd::OwnedFd;
use std::path::Path;

use forge_catalog::AppSpec;
use rustix::fs as rfs;
use rustix::io::Errno;

use super::error::{AppsError, AppsResult};
use super::*;

//
// The app home belongs to the app user, who can rename `.forge` or put a
// symlink in its place (`.forge` → `/etc/profile.d`). Root therefore never
// reaches it by path: it opens the folder with `O_NOFOLLOW`, checks that it is
// a real directory owned by root, and works relative to that handle.

pub(crate) const FORGE_DIR: &str = ".forge";

pub(crate) fn dir_open_flags() -> rfs::OFlags {
    rfs::OFlags::RDONLY | rfs::OFlags::DIRECTORY | rfs::OFlags::NOFOLLOW | rfs::OFlags::CLOEXEC
}

/// Opens (and with `create`, makes) `<home>/.forge`. Refuses a symlink, a
/// non-directory or a folder not owned by `owner` (root in production).
/// `Ok(None)`: it does not exist and `create` is false.
pub(crate) fn open_forge_dir(home: &str, create: bool, owner: u32) -> AppsResult<Option<OwnedFd>> {
    let home_fd = rfs::open(home, dir_open_flags(), rfs::Mode::empty())
        .map_err(|e| AppsError::Launcher { at: home.to_owned(), errno: e })?;
    let path = format!("{home}/{FORGE_DIR}");

    if create {
        match rfs::mkdirat(&home_fd, FORGE_DIR, rfs::Mode::from_raw_mode(0o755)) {
            Ok(()) | Err(Errno::EXIST) => {}
            Err(e) => return Err(AppsError::Launcher { at: path.clone(), errno: e }),
        }
    }

    let fd = match rfs::openat(&home_fd, FORGE_DIR, dir_open_flags(), rfs::Mode::empty()) {
        Ok(fd) => fd,
        Err(Errno::NOENT) if !create => return Ok(None),
        Err(Errno::LOOP | Errno::NOTDIR) => {
            return Err(AppsError::LinkedForgeDir { path });
        }
        Err(e) => return Err(AppsError::Launcher { at: path.clone(), errno: e }),
    };

    let st = rfs::fstat(&fd).map_err(|e| AppsError::Launcher { at: path.clone(), errno: e })?;
    if st.st_uid != owner {
        return Err(AppsError::ForgeDirNotRoot { path });
    }

    rfs::fchmod(&fd, rfs::Mode::from_raw_mode(0o755))
        .map_err(|e| AppsError::Launcher { at: path.clone(), errno: e })?;

    Ok(Some(fd))
}

/// Writes `name` inside `dir` atomically, never following a link.
pub(crate) fn write_at(dir: &OwnedFd, name: &str, content: &str, mode: u32) -> AppsResult<()> {
    use std::io::Write as _;
    let tmp = format!("{name}.tmp");
    let _ = rfs::unlinkat(dir, tmp.as_str(), rfs::AtFlags::empty());
    let flags =
        rfs::OFlags::WRONLY | rfs::OFlags::CREATE | rfs::OFlags::EXCL | rfs::OFlags::NOFOLLOW | rfs::OFlags::CLOEXEC;
    let fd = rfs::openat(dir, tmp.as_str(), flags, rfs::Mode::from_raw_mode(mode))
        .map_err(|e| AppsError::Launcher { at: tmp.clone(), errno: e })?;
    let mut f = std::fs::File::from(fd);
    f.write_all(content.as_bytes())
        .and_then(|()| f.sync_all())
        .map_err(|source| AppsError::LauncherWrite { at: tmp.clone(), source })?;
    rfs::fchmod(&f, rfs::Mode::from_raw_mode(mode)).map_err(|e| AppsError::Launcher { at: tmp.clone(), errno: e })?;
    drop(f);

    rfs::renameat(dir, tmp.as_str(), dir, name).map_err(|e| AppsError::Launcher { at: name.to_owned(), errno: e })
}

/// Removes `<dir>/bin` and the links in it without following any of them.
pub(crate) fn remove_bin_at(dir: &OwnedFd) -> AppsResult<()> {
    match rfs::statat(dir, "bin", rfs::AtFlags::SYMLINK_NOFOLLOW) {
        Err(Errno::NOENT) => return Ok(()),
        Err(e) => return Err(AppsError::Launcher { at: "bin".to_owned(), errno: e }),
        Ok(st) if rfs::FileType::from_raw_mode(st.st_mode) != rfs::FileType::Directory => {
            return rfs::unlinkat(dir, "bin", rfs::AtFlags::empty())
                .map_err(|e| AppsError::Launcher { at: "bin".to_owned(), errno: e });
        }
        Ok(_) => {}
    }

    let bin = rfs::openat(dir, "bin", dir_open_flags(), rfs::Mode::empty())
        .map_err(|e| AppsError::Launcher { at: "bin".to_owned(), errno: e })?;
    let mut names = Vec::new();

    for entry in rfs::Dir::read_from(&bin).map_err(|e| AppsError::Launcher { at: "bin".to_owned(), errno: e })? {
        let entry = entry.map_err(|e| AppsError::Launcher { at: "bin".to_owned(), errno: e })?;
        let name = entry.file_name();
        if name.to_bytes() != b"." && name.to_bytes() != b".." {
            names.push(name.to_owned());
        }
    }

    // `bin` only ever holds links; a subdirectory makes this fail, never recurse.
    for n in &names {
        rfs::unlinkat(&bin, n.as_c_str(), rfs::AtFlags::empty())
            .map_err(|e| AppsError::Launcher { at: format!("bin/{n:?}"), errno: e })?;
    }

    rfs::unlinkat(dir, "bin", rfs::AtFlags::REMOVEDIR)
        .map_err(|e| AppsError::Launcher { at: "bin".to_owned(), errno: e })
}

/// Writes the launcher and the version-pinned runtime links (e.g. `php` →
/// `/usr/bin/php8.3`) into `<home>/.forge`.
pub(crate) fn write_launcher(spec: &AppSpec, owner: u32) -> AppsResult<()> {
    let dir = open_forge_dir(&spec.home(), true, owner)?.ok_or(AppsError::NoLauncherDir)?;
    write_at(&dir, &spec.launcher_file(), &spec.launcher_script(), 0o755)?;
    remove_bin_at(&dir)?;
    let links = spec.runtime_links();
    if !links.is_empty() {
        rfs::mkdirat(&dir, "bin", rfs::Mode::from_raw_mode(0o755))
            .map_err(|e| AppsError::Launcher { at: "bin".to_owned(), errno: e })?;
        let bin = rfs::openat(&dir, "bin", dir_open_flags(), rfs::Mode::empty())
            .map_err(|e| AppsError::Launcher { at: "bin".to_owned(), errno: e })?;
        rfs::fchmod(&bin, rfs::Mode::from_raw_mode(0o755))
            .map_err(|e| AppsError::Launcher { at: "bin".to_owned(), errno: e })?;

        for (name, target) in links {
            rfs::symlinkat(target.as_str(), &bin, name.as_str())
                .map_err(|e| AppsError::Launcher { at: format!("bin/{name}"), errno: e })?;
        }
    }

    Ok(())
}

/// Removes the launcher, if `.forge` is still the folder Forge made.
pub(crate) fn remove_launcher(spec: &AppSpec, owner: u32) -> AppsResult<()> {
    if let Some(dir) = open_forge_dir(&spec.home(), false, owner)? {
        let file = spec.launcher_file();
        match rfs::unlinkat(&dir, file.as_str(), rfs::AtFlags::empty()) {
            Ok(()) | Err(Errno::NOENT) => {}
            Err(e) => return Err(AppsError::Launcher { at: file, errno: e }),
        }
    }

    Ok(())
}

/// Reads `KEY=value` lines (package env files, then the app's own).
pub(crate) fn load_env(spec: &AppSpec) -> Vec<(String, String)> {
    // The node's log listener (D-142); a value the app sets comes later and wins.
    let mut env: Vec<(String, String)> =
        forge_catalog::apps::log_env(spec.log_url()).into_iter().map(|(k, v)| (k.to_owned(), v)).collect();

    for f in &spec.pkg_env_files() {
        if let Ok(text) = std::fs::read_to_string(format!("/etc/forge/pkgs/{f}.env")) {
            env.extend(text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned())));
        }
    }

    env.extend(spec.env.iter().cloned());

    env
}

pub(crate) fn spec_path(spec: &AppSpec) -> String {
    format!("/etc/forge/apps/{}/{}{}.json", spec.environment, spec.name, spec.slot_suffix())
}

pub(crate) fn pid_path(spec: &AppSpec) -> String {
    format!("{SUPERVISE_DIR}/{}{}.pid", spec.key(), spec.slot_suffix())
}

pub(crate) fn log_path(spec: &AppSpec) -> String {
    format!("{LOG_DIR}/{}{}.log", spec.key(), spec.slot_suffix())
}

pub(crate) fn supervised_pid(spec: &AppSpec) -> Option<u32> {
    supervised_pid_of(&format!("{}{}", spec.key(), spec.slot_suffix()))
}

/// The live process `forge-agent-helper supervise` runs for the copy named
/// `<environment>-<name>[--<slot>]` on a node without systemd, if any. The PID
/// file is world-readable, so the unprivileged agent can use it too.
pub(crate) fn supervised_pid_of(copy: &str) -> Option<u32> {
    let pid: u32 = std::fs::read_to_string(format!("{SUPERVISE_DIR}/{copy}.pid")).ok()?.trim().parse().ok()?;
    Path::new(&format!("/proc/{pid}")).exists().then_some(pid)
}
