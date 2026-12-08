//! Writing files only this node's service user may read.

use std::path::Path;

use crate::error::{AgentError, AgentResult};

/// Writes `content` to `path` readable by the owner only, atomically.
///
/// On Unix the data goes to a fresh `<path>.forge-tmp` created with mode
/// 0600 that refuses to follow a symlink, is synced, then renamed over
/// `path`, so readers never see a partial file and the mode is right from
/// the first byte. The parent directory is created when missing. On Windows
/// the folder's ACL already limits access (D-079), so it is a plain write.
pub(crate) fn write_private(path: &Path, content: &str) -> AgentResult<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| AgentError::io(d.display().to_string(), e))?;
    }

    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt;

        let tmp = std::path::PathBuf::from(format!("{}.forge-tmp", path.display()));
        let _ = std::fs::remove_file(&tmp);
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits()).unwrap_or(0))
            .open(&tmp)
            .map_err(|e| AgentError::io(tmp.display().to_string(), e))?;
        f.write_all(content.as_bytes())
            .and_then(|()| f.sync_all())
            .map_err(|e| AgentError::io(tmp.display().to_string(), e))?;
        drop(f);

        std::fs::rename(&tmp, path).map_err(|e| AgentError::io(path.display().to_string(), e))
    }

    #[cfg(not(unix))]
    {
        std::fs::write(path, content).map_err(|e| AgentError::io(path.display().to_string(), e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_owner_only_and_replaces() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let p = dir.path().join("sub").join("secret.env");
        write_private(&p, "a=1\n").unwrap_or_else(|e| panic!("{e}"));
        write_private(&p, "a=2\n").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(std::fs::read_to_string(&p).unwrap_or_default(), "a=2\n");
        assert!(!dir.path().join("sub").join("secret.env.forge-tmp").exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&p).map(|m| m.permissions().mode() & 0o777).unwrap_or(0);
            assert_eq!(mode, 0o600);
        }
    }
}
