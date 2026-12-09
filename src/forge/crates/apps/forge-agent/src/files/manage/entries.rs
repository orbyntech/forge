//! Archive entry checks: unsafe names (zip-slip) and the entry, size and ratio caps.

use forge_core::files::{ARCHIVE_MAX_BYTES, ARCHIVE_MAX_ENTRIES, ARCHIVE_MAX_RATIO, is_forge_internal};

use crate::error::{AgentError, AgentResult};

/// Checks an archive entry name and returns its components. Refuses
/// absolute paths, drive letters, `..`, NUL and names Forge reserves.
pub(crate) fn safe_entry(raw: &str) -> AgentResult<Vec<String>> {
    let name = raw.replace('\\', "/");
    let bad = |why: &str| {
        Err(AgentError::failed(format!("unsafe archive entry `{}`: {why}", raw.chars().take(200).collect::<String>())))
    };

    if name.starts_with('/') {
        return bad("absolute path");
    }

    let b = name.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return bad("drive path");
    }

    if name.contains('\0') {
        return bad("NUL byte");
    }

    let mut out = Vec::new();

    for comp in name.split('/') {
        match comp {
            "" | "." => {}
            ".." => return bad("`..` climbs out of the destination"),
            c if c.len() > 255 => return bad("name too long"),
            c if is_forge_internal(c) => return bad("reserved name"),
            c => out.push(c.to_owned()),
        }
    }

    if out.len() > 64 {
        return bad("too deep");
    }

    #[cfg(windows)]
    for comp in &out {
        crate::files::windows::valid_windows_name(comp)
            .map_err(|e| AgentError::failed(format!("unsafe archive entry `{raw}`: {e}")))?;
    }
    Ok(out)
}

/// Archive limits being consumed.
pub(super) struct Caps {
    pub(super) entries: usize,
    pub(super) bytes: u64,
}

impl Caps {
    pub(super) fn entry(&mut self) -> AgentResult<()> {
        self.entries += 1;

        if self.entries > ARCHIVE_MAX_ENTRIES {
            return Err(AgentError::failed(format!("the archive has more than {ARCHIVE_MAX_ENTRIES} entries")));
        }

        Ok(())
    }

    pub(super) fn bytes(&mut self, n: u64, archive_size: u64) -> AgentResult<()> {
        self.bytes = self.bytes.saturating_add(n);

        if self.bytes > ARCHIVE_MAX_BYTES {
            return Err(AgentError::failed("the archive expands to more than 4 GiB"));
        }

        if self.bytes > 1024 * 1024 && self.bytes > archive_size.saturating_mul(ARCHIVE_MAX_RATIO) {
            return Err(AgentError::failed("the archive expands more than 200 times its size (possible zip bomb)"));
        }

        Ok(())
    }
}
