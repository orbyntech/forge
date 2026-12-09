//! Client path normalisation, root names and file attributes.

use forge_core::files::{EntryKind, FileEntry, RootKind};
use russh_sftp::protocol::FileAttributes;

/// A root name safe for a path component and unique within the grant.
pub(super) fn root_name(label: &str, id: &str, kind: RootKind, taken: &[String]) -> String {
    let base: String = if kind == RootKind::Node {
        "node".into()
    } else {
        label
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' })
            .collect::<String>()
            .trim_matches(['-', '.'])
            .chars()
            .take(40)
            .collect()
    };

    let base = if base.is_empty() { id.to_owned() } else { base };
    if taken.contains(&base) { format!("{base}-{}", &id[id.len().saturating_sub(6)..]) } else { base }
}

/// Lexically normalises a client path to `/a/b` (no `.`, `..` or `//`).
pub(super) fn normalize(p: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();

    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            c => parts.push(c),
        }
    }

    format!("/{}", parts.join("/"))
}

pub(super) fn dir_attrs() -> FileAttributes {
    FileAttributes { permissions: Some(0o040_755), size: Some(0), ..FileAttributes::empty() }
}

pub(super) fn attrs(e: &FileEntry) -> FileAttributes {
    let kind = match e.kind {
        EntryKind::Dir => 0o040_000,
        EntryKind::Symlink => 0o120_000,
        EntryKind::File => 0o100_000,
        EntryKind::Other => 0o100_000,
    };

    let perm = e.mode.unwrap_or(if e.kind == EntryKind::Dir { 0o755 } else { 0o644 }) & 0o7777;
    let mtime = u32::try_from(e.modified_ms / 1000).ok();

    FileAttributes {
        size: Some(e.size),
        permissions: Some(kind | perm),
        mtime,
        atime: mtime,
        ..FileAttributes::empty()
    }
}
