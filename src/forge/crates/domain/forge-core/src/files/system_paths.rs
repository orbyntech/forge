//! System folders nobody changes through Forge's file operations (D-332).
//!
//! What is written there runs as root, or decides who may become root. They
//! stay readable; a change belongs in a terminal, where it is recorded.

use super::{FileOp, FilePath, NodeOs, RootSpec, is_above};

const SUDO: &str = "sudo rules";
const CRON: &str = "scheduled jobs that run as root";
const SYSTEMD: &str = "systemd units";
const SIGN_IN: &str = "sign-in settings";
const LOADER: &str = "library loading";

/// Folders (with everything below) and files, by their first components.
const LINUX_READ_ONLY: &[(&[&str], &str)] = &[
    (&["etc", "sudoers"], SUDO),
    (&["etc", "sudoers.d"], SUDO),
    (&["etc", "sudo.conf"], SUDO),
    (&["etc", "crontab"], CRON),
    (&["etc", "anacrontab"], CRON),
    (&["etc", "cron.d"], CRON),
    (&["etc", "cron.hourly"], CRON),
    (&["etc", "cron.daily"], CRON),
    (&["etc", "cron.weekly"], CRON),
    (&["etc", "cron.monthly"], CRON),
    (&["var", "spool", "cron"], CRON),
    (&["etc", "systemd"], SYSTEMD),
    (&["lib", "systemd"], SYSTEMD),
    (&["usr", "lib", "systemd"], SYSTEMD),
    (&["usr", "local", "lib", "systemd"], SYSTEMD),
    (&["etc", "profile"], SIGN_IN),
    (&["etc", "profile.d"], SIGN_IN),
    (&["etc", "pam.d"], SIGN_IN),
    (&["etc", "passwd"], SIGN_IN),
    (&["etc", "group"], SIGN_IN),
    (&["etc", "ld.so.preload"], LOADER),
    (&["etc", "ld.so.conf"], LOADER),
    (&["etc", "ld.so.conf.d"], LOADER),
];

/// Whether the system folders of `root` are the node's own. A container's
/// are its image's business.
fn applies(root: &RootSpec, os: NodeOs) -> bool {
    os == NodeOs::Linux && !matches!(root, RootSpec::Container { .. })
}

/// Why `path` (within `root`) may be read but not changed, or `None`.
#[must_use]
pub fn read_only_reason(root: &RootSpec, os: NodeOs, path: &FilePath) -> Option<&'static str> {
    if !applies(root, os) {
        return None;
    }

    let full = root.full_path(path);

    LINUX_READ_ONLY.iter().find(|(p, _)| full.starts_with(p)).map(|(_, why)| *why)
}

/// [`read_only_reason`] for a path moved, replaced or removed as a whole:
/// also when a system folder lies below it.
#[must_use]
pub fn read_only_within(root: &RootSpec, os: NodeOs, path: &FilePath) -> Option<&'static str> {
    if !applies(root, os) {
        return None;
    }

    let full = root.full_path(path);

    LINUX_READ_ONLY.iter().find(|(p, _)| full.starts_with(p) || is_above(&full, p)).map(|(_, why)| *why)
}

impl FileOp {
    /// The paths the operation writes to: every path of a change but the
    /// ones it only reads (the source of a copy, what an archive is made
    /// from, the archive it unpacks).
    #[must_use]
    pub fn written_paths(&self) -> Vec<&FilePath> {
        if !self.mutates() {
            return vec![];
        }

        match self {
            Self::Copy { to, .. } => vec![to],
            Self::Compress { dest, .. } => dest.iter().collect(),
            Self::Extract { dest, .. } => vec![dest],
            _ => self.paths(),
        }
    }

    /// The first written path that is read-only for everyone, and why.
    #[must_use]
    pub fn read_only_target(&self, os: NodeOs) -> Option<&'static str> {
        let root = self.root();

        self.written_paths()
            .into_iter()
            .find_map(|p| read_only_reason(root, os, p))
            .or_else(|| self.subtrees().into_iter().find_map(|p| read_only_within(root, os, p)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> FilePath {
        FilePath::parse(s).unwrap()
    }

    fn mkdir(path: &str) -> FileOp {
        FileOp::Mkdir { root: RootSpec::Node, path: p(path), parents: false }
    }

    #[test]
    fn system_folders_are_read_but_not_written() {
        for s in ["/etc/sudoers.d/x", "/etc/cron.d/job", "/etc/systemd/system/web.service", "/etc/ld.so.preload"] {
            assert!(mkdir(s).read_only_target(NodeOs::Linux).is_some(), "{s}");
            let read = FileOp::Stat { root: RootSpec::Node, path: p(s) };
            assert!(read.read_only_target(NodeOs::Linux).is_none(), "{s} not readable");
            assert!(crate::files::protected_reason(NodeOs::Linux, &p(s)).is_none(), "{s}");
        }

        for s in ["/etc/nginx/conf.d/x", "/etc/profile.dx", "/srv/etc/cron.d/x", "/etc/sudoers.bak"] {
            assert!(mkdir(s).read_only_target(NodeOs::Linux).is_none(), "{s}");
        }

        assert!(mkdir("/etc/cron.d/x").read_only_target(NodeOs::Windows).is_none());
    }

    #[test]
    fn a_root_inside_a_system_folder_changes_nothing() {
        let dir = RootSpec::Dir { base: p("/etc/cron.d") };
        assert!(read_only_reason(&dir, NodeOs::Linux, &p("/job")).is_some());

        let container = RootSpec::Container { container: "a".repeat(64), base: p("/") };
        assert!(read_only_reason(&container, NodeOs::Linux, &p("/etc/cron.d/job")).is_none());
    }

    #[test]
    fn moving_a_parent_or_copying_out() {
        let mv = FileOp::Rename { root: RootSpec::Node, from: p("/usr/local"), to: p("/srv/x"), overwrite: false };
        assert!(mv.read_only_target(NodeOs::Linux).is_some());

        let out = FileOp::Copy { root: RootSpec::Node, from: p("/etc/crontab"), to: p("/srv/x"), overwrite: false };
        assert!(out.read_only_target(NodeOs::Linux).is_none());

        let into = FileOp::Copy { root: RootSpec::Node, from: p("/srv/x"), to: p("/etc/cron.d/x"), overwrite: false };
        assert!(into.read_only_target(NodeOs::Linux).is_some());
    }
}
