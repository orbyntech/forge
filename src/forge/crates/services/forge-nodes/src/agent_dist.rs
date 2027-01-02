//! The agent packages the control plane hands out: the binaries in
//! `agent_dist_dir`, vetted against `MANIFEST.json`, and the version they
//! are offered as.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use forge_secrets::crypto::sha256_hex;
use serde::{Deserialize, Serialize};

/// Binaries the control plane can hand out, keyed by `(os, arch, name)`.
#[derive(Debug, Clone, Default)]
pub struct AgentDist {
    dir: PathBuf,
    sums: HashMap<String, String>,
    /// The version in `MANIFEST.json`, when the folder has one.
    version: Option<String>,
    /// This server's own version: the agents' version without a manifest.
    own_version: String,
}

/// `MANIFEST.json` in the agent folder: the version of the agent binaries
/// there and the SHA-256 of each. The control plane offers the agents as
/// this version (not its own) and never hands out a file whose hash does
/// not match. Written by the release package (`package.sh`), the
/// self-updater from the signed `SHA256SUMS`, and the dev scripts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistManifest {
    pub version: String,
    /// File name → lower-case hex SHA-256.
    pub files: BTreeMap<String, String>,
}

/// File name of the manifest in `agent_dist_dir`.
pub const MANIFEST: &str = "MANIFEST.json";
/// Largest manifest read (bytes).
const MAX_MANIFEST: u64 = 64 * 1024;

impl DistManifest {
    /// Reads `<dir>/MANIFEST.json`: `Ok(None)` when there is none.
    ///
    /// # Errors
    /// When it cannot be read, is not valid JSON, or names an invalid version.
    pub fn read(dir: &Path) -> Result<Option<Self>, String> {
        use std::io::Read as _;
        let path = dir.join(MANIFEST);
        let f = match std::fs::File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };

        let mut raw = Vec::new();
        f.take(MAX_MANIFEST).read_to_end(&mut raw).map_err(|e| format!("{}: {e}", path.display()))?;
        let m: Self = serde_json::from_slice(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
        if !forge_catalog::versions::valid_build(&m.version) {
            return Err(format!("{}: `{}` is not a version", path.display(), m.version));
        }

        Ok(Some(m))
    }

    /// Writes `<dir>/MANIFEST.json` through a temporary file, fsync and a
    /// rename, so a reader sees the old or the new manifest, never half.
    ///
    /// # Errors
    /// When the file cannot be written.
    pub fn write(&self, dir: &Path) -> Result<(), String> {
        use std::io::Write as _;
        let raw = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = dir.join(format!("{MANIFEST}.tmp"));
        let mut f = std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        f.write_all(&raw).and_then(|()| f.sync_all()).map_err(|e| format!("{}: {e}", tmp.display()))?;
        drop(f);

        std::fs::rename(&tmp, dir.join(MANIFEST)).map_err(|e| format!("{}: {e}", dir.join(MANIFEST).display()))
    }
}

/// Supported Linux architectures (as `uname -m` reports them after normalising).
pub const LINUX_ARCHES: [&str; 2] = ["x86_64", "aarch64"];
/// Binaries handed to Linux nodes; `forge-dns` is optional (older packages
/// do not carry it, and a node installs it only when offered).
pub const BINARIES: [&str; 3] = ["forge-agent", "forge-agent-helper", "forge-dns"];
/// Windows architectures with an agent build (D-079); there is no helper on Windows.
pub const WINDOWS_ARCHES: [&str; 1] = ["x86_64"];
/// Release asset name of the Windows agent.
fn windows_file(arch: &str) -> String {
    format!("forge-agent-windows-{arch}.exe")
}

/// Whether `name` is a release asset that belongs in the agent folder: a
/// build of one of the [`BINARIES`], for any platform. A plain name, never
/// a path.
#[must_use]
pub fn is_agent_binary(name: &str) -> bool {
    !name.contains(['/', '\\'])
        && !name.contains("..")
        && BINARIES.iter().any(|b| name.strip_prefix(b).is_some_and(|rest| rest.starts_with('-')))
}

fn file_name(os: &str, arch: &str, bin: &str) -> String {
    format!("{bin}-{os}-{arch}")
}

impl AgentDist {
    /// A set that offers exactly `sums` (file name to SHA-256) and reads
    /// no folder: for tests of what is built from a set.
    #[must_use]
    pub fn from_sums(sums: HashMap<String, String>) -> Self {
        Self { sums, ..Self::default() }
    }

    /// Scans `dir` for `forge-agent-linux-x86_64` style files and hashes them.
    pub fn scan(dir: &Path, own_version: &str) -> Self {
        let mut sums = HashMap::new();

        for arch in LINUX_ARCHES {
            for bin in BINARIES {
                let name = file_name("linux", arch, bin);
                if let Ok(bytes) = std::fs::read(dir.join(&name)) {
                    sums.insert(name, sha256_hex(&bytes));
                }
            }
        }

        for arch in WINDOWS_ARCHES {
            let name = windows_file(arch);
            if let Ok(bytes) = std::fs::read(dir.join(&name)) {
                sums.insert(name, sha256_hex(&bytes));
            }
        }

        let version = match DistManifest::read(dir) {
            Ok(Some(m)) => {
                // Only files the manifest lists, with its hash: a file
                // replaced by hand (or half copied) is not handed out as
                // this version.
                sums.retain(|name, sum| {
                    let ok = m.files.get(name).is_some_and(|want| want.eq_ignore_ascii_case(sum));
                    if !ok {
                        tracing::warn!(file = %name, version = %m.version, "agent binary does not match MANIFEST.json; not handed out");
                    }

                    ok
                });
                Some(m.version)
            }
            Ok(None) => {
                if !sums.is_empty() {
                    tracing::warn!(dir = %dir.display(), version = own_version, "no MANIFEST.json beside the agent binaries; offering them as this server's version");
                }

                None
            }
            Err(e) => {
                tracing::error!(error = %e, "unreadable agent MANIFEST.json; no agent binaries are handed out until it is fixed");
                sums.clear();
                None
            }
        };

        if sums.is_empty() {
            tracing::warn!(dir = %dir.display(), "no agent binaries found; node onboarding is unavailable until they are added");
        }

        Self { dir: dir.to_path_buf(), sums, version, own_version: own_version.to_owned() }
    }

    /// The version of the agents this control plane hands out: the one in
    /// `MANIFEST.json`, or this server's own version for a folder without
    /// one (packages older than the manifest).
    #[must_use]
    pub fn version(&self) -> &str {
        self.version.as_deref().unwrap_or(&self.own_version)
    }

    /// Whether [`version`](Self::version) comes from `MANIFEST.json`.
    #[must_use]
    pub fn has_manifest(&self) -> bool {
        self.version.is_some()
    }

    #[must_use]
    pub fn available(&self) -> bool {
        !self.sums.is_empty()
    }

    /// Path and checksum of one binary, if present. Inputs are matched
    /// against fixed lists, so no path traversal is possible.
    #[must_use]
    pub fn binary(&self, os: &str, arch: &str, bin: &str) -> Option<(PathBuf, &str)> {
        if os == "windows" && WINDOWS_ARCHES.contains(&arch) && bin == "forge-agent" {
            let name = windows_file(arch);
            return self.sums.get(&name).map(|sum| (self.dir.join(&name), sum.as_str()));
        }

        if os != "linux" || !LINUX_ARCHES.contains(&arch) || !BINARIES.contains(&bin) {
            return None;
        }

        let name = file_name(os, arch, bin);

        self.sums.get(&name).map(|sum| (self.dir.join(&name), sum.as_str()))
    }

    /// Whether a Windows agent build is present.
    #[must_use]
    pub fn windows_available(&self) -> bool {
        WINDOWS_ARCHES.iter().any(|a| self.sums.contains_key(&windows_file(a)))
    }

    /// The SHA-256 of the Windows agent for `arch`, or `""`.
    #[must_use]
    pub fn windows_sum(&self, arch: &str) -> &str {
        self.sums.get(&windows_file(arch)).map_or("", String::as_str)
    }

    /// The SHA-256 of the Linux binary `bin` for `arch`, or `""`.
    #[must_use]
    pub fn sum(&self, arch: &str, bin: &str) -> &str {
        self.sums.get(&file_name("linux", arch, bin)).map_or("", String::as_str)
    }
}

#[cfg(test)]
mod manifest_tests {
    use super::*;

    fn dist_with(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));

        for (name, body) in files {
            std::fs::write(dir.path().join(name), body).unwrap_or_else(|e| panic!("{e}"));
        }

        dir
    }

    #[test]
    fn the_manifest_names_the_version_and_vets_every_file() {
        let dir = dist_with(&[
            ("forge-agent-linux-x86_64", b"agent"),
            ("forge-agent-helper-linux-x86_64", b"helper"),
            ("forge-agent-linux-aarch64", b"replaced by hand"),
        ]);
        let m = DistManifest {
            version: "1.2.3".into(),
            files: [
                ("forge-agent-linux-x86_64".to_owned(), sha256_hex(b"agent")),
                ("forge-agent-helper-linux-x86_64".to_owned(), sha256_hex(b"helper").to_uppercase()),
                ("forge-agent-linux-aarch64".to_owned(), sha256_hex(b"the released one")),
            ]
            .into(),
        };
        m.write(dir.path()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(DistManifest::read(dir.path()).ok().flatten().as_ref(), Some(&m));
        let dist = AgentDist::scan(dir.path(), env!("CARGO_PKG_VERSION"));
        assert_eq!(dist.version(), "1.2.3");
        assert!(dist.has_manifest());
        assert!(dist.binary("linux", "x86_64", "forge-agent").is_some());
        assert!(dist.binary("linux", "x86_64", "forge-agent-helper").is_some(), "hex case does not matter");
        assert!(dist.binary("linux", "aarch64", "forge-agent").is_none(), "a mismatching file is not handed out");
    }

    #[test]
    fn a_file_the_manifest_does_not_list_is_not_handed_out() {
        let dir = dist_with(&[("forge-agent-linux-x86_64", b"agent"), ("forge-agent-helper-linux-x86_64", b"x")]);
        DistManifest {
            version: "1.2.3".into(),
            files: [("forge-agent-linux-x86_64".to_owned(), sha256_hex(b"agent"))].into(),
        }
        .write(dir.path())
        .unwrap_or_else(|e| panic!("{e}"));
        let dist = AgentDist::scan(dir.path(), env!("CARGO_PKG_VERSION"));
        assert!(dist.binary("linux", "x86_64", "forge-agent").is_some());
        assert!(dist.binary("linux", "x86_64", "forge-agent-helper").is_none());
    }

    #[test]
    fn without_a_manifest_the_agents_are_this_servers_version() {
        let dir = dist_with(&[("forge-agent-linux-x86_64", b"agent")]);
        let dist = AgentDist::scan(dir.path(), env!("CARGO_PKG_VERSION"));
        assert_eq!(dist.version(), env!("CARGO_PKG_VERSION"));
        assert!(!dist.has_manifest());
        assert!(dist.binary("linux", "x86_64", "forge-agent").is_some());
    }

    #[test]
    fn every_binary_handed_out_belongs_in_the_folder() {
        for bin in BINARIES {
            for arch in LINUX_ARCHES {
                assert!(is_agent_binary(&file_name("linux", arch, bin)), "{bin} {arch}");
            }
        }

        assert!(is_agent_binary(&windows_file("x86_64")));

        for other in ["forge-server-x86_64-unknown-linux-musl", "forge-dns", "SHA256SUMS", "forge-dns-/../../x"] {
            assert!(!is_agent_binary(other), "{other}");
        }
    }

    #[test]
    fn a_broken_manifest_hands_out_nothing() {
        for bad in [&b"{not json"[..], br#"{"version": "1.0; rm -rf /", "files": {}}"#] {
            let dir = dist_with(&[("forge-agent-linux-x86_64", b"agent"), (MANIFEST, bad)]);
            assert!(DistManifest::read(dir.path()).is_err());
            let dist = AgentDist::scan(dir.path(), env!("CARGO_PKG_VERSION"));
            assert!(!dist.available(), "nothing is offered from an unreadable manifest");
        }
    }
}
