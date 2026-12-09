//! The stack folder and host paths, walked without following links.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use forge_catalog::stacks::{STACKS_DIR, StackPart, binds, check_path, host_paths, is_system_path};
use serde_json::Value;

use crate::stacks::error::{StacksError, StacksResult};

/// Creates the stack folder (0750, root) and refuses symlinks on the way.
pub(super) fn ensure_dir(dir: &str) -> StacksResult<()> {
    ensure_dir_in(STACKS_DIR, dir)
}

/// Creates `dir` (0750, root) below `base`, refusing symlinks on the way.
pub(crate) fn ensure_dir_in(base: &str, dir: &str) -> StacksResult<()> {
    if dir.starts_with(base) {
        for d in [base, Path::new(dir).parent().and_then(Path::to_str).unwrap_or(base)] {
            std::fs::create_dir_all(d).map_err(|e| folder(d, e))?;
            std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o755)).map_err(|e| folder(d, e))?;
        }
    }

    std::fs::create_dir_all(dir).map_err(|e| folder(dir, e))?;
    let real = std::fs::canonicalize(dir).map_err(|e| folder(dir, e))?;
    if real != Path::new(dir) {
        return Err(StacksError::LinkedFolder { dir: dir.to_owned() });
    }

    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o750)).map_err(|e| folder(dir, e))
}

/// An I/O failure on the folder (or path) `path`.
fn folder(path: &str, source: std::io::Error) -> StacksError {
    StacksError::Folder { path: path.to_owned(), source }
}

/// Walks an absolute host path from `/` one component at a time without
/// following links (`O_NOFOLLOW`, `*at` calls). With `create`, missing
/// folders are made (0755, root) the same way, so Docker never creates a
/// bind source through a link. A link on the way is refused unless it is a
/// root-owned system link (`/var/run`, `/lib`, or a link directly under
/// `/`), which no container can plant. Returns whether the path exists.
///
/// Docker resolves the path again when it starts the container, so a link
/// swapped in after this check is still possible where an untrusted process
/// can write; the policy keeps those places (writable binds) off the path.
#[allow(clippy::cast_possible_truncation, clippy::unnecessary_cast, reason = "stat field types differ between targets")]
pub fn walk_host_path(path: &str, create: bool) -> StacksResult<bool> {
    use rustix::fs::{self as rfs, AtFlags, FileType, Mode, OFlags};
    use rustix::io::Errno;
    let comps: Vec<&str> = path.split('/').filter(|c| !c.is_empty() && *c != ".").collect();
    if !path.starts_with('/') || comps.contains(&"..") {
        return Err(StacksError::NotAbsolute { path: path.to_owned() });
    }

    let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let walk = |at: &str, errno: Errno| StacksError::Walk { at: at.to_owned(), errno };
    let mut fd = rfs::open("/", flags, Mode::empty()).map_err(|e| walk("/", e))?;
    let mut cur = String::new();

    for (i, c) in comps.iter().enumerate() {
        let parent_is_root = cur.is_empty();
        cur = format!("{cur}/{c}");
        let last = i + 1 == comps.len();

        let st = match rfs::statat(&fd, *c, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => st,
            Err(Errno::NOENT) if create => {
                match rfs::mkdirat(&fd, *c, Mode::from_raw_mode(0o755)) {
                    Ok(()) | Err(Errno::EXIST) => {}
                    Err(e) => return Err(walk(&cur, e)),
                }

                rfs::statat(&fd, *c, AtFlags::SYMLINK_NOFOLLOW).map_err(|e| walk(&cur, e))?
            }
            Err(Errno::NOENT) => return Ok(false),
            Err(e) => return Err(walk(&cur, e)),
        };

        let link = FileType::from_raw_mode(st.st_mode as _) == FileType::Symlink;
        if link && !(st.st_uid as u32 == 0 && (parent_is_root || is_system_path(&cur))) {
            return Err(StacksError::LinkedBindSource { path: path.to_owned(), at: cur });
        }

        if last {
            break;
        }

        // Trusted system links are followed; everything else is opened as is.
        let open_flags = if link { flags.difference(OFlags::NOFOLLOW) } else { flags };
        fd = rfs::openat(&fd, *c, open_flags, Mode::empty()).map_err(|e| match e {
            Errno::NOTDIR | Errno::LOOP => StacksError::NotAFolder { path: path.to_owned(), at: cur.clone() },
            e => walk(&cur, e),
        })?;
    }

    Ok(true)
}

/// Re-checks host paths on the node: missing bind sources are created
/// without following links, no path may pass through a link, and the
/// resolved path must pass the policy too.
pub(super) fn recheck_links(tree: &Value, part: &StackPart) -> StacksResult<()> {
    let sources: Vec<String> = binds(tree, &part.dir).into_iter().map(|b| b.path).collect();

    for p in host_paths(tree, &part.dir) {
        let socket = p.ends_with(".sock");
        if !walk_host_path(&p, sources.contains(&p) && !socket)? {
            continue;
        }

        let real = std::fs::canonicalize(&p).map_err(|e| folder(&p, e))?;
        let real = real.to_string_lossy();
        if real != p {
            let r = check_path(&real, &part.policy);
            r.ensure(part.policy.allow_privileged).map_err(|reason| StacksError::ResolvesOutside {
                path: p.clone(),
                real: real.to_string(),
                reason,
            })?;
        }
    }

    Ok(())
}
