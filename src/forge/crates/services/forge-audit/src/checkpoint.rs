//! Signed checkpoints of the log's newest entry, kept outside the database
//! (D-303).
//!
//! The hash chain shows an entry that was changed or removed from the
//! middle, but not that the newest ones are gone: a shorter chain is a valid
//! chain. A checkpoint is a line `{seq, hash, at, signature}` in a file under
//! the data directory and, when the operator names a folder on other
//! storage, in a second file there. Verification expects the entry of the
//! newest checkpoint to be in the log, unchanged.
//!
//! While it is not, no further checkpoint is written: a new one would cover
//! the gap up. After the database was restored from a backup, an operator
//! starts over with a checkpoint marked `restart`: those before it in the
//! file no longer count, but stay there. Nothing is ever removed from the
//! files, so they may be on append-only storage.
//!
//! A line that the audit key did not sign is itself a finding: the key, or
//! the file, was replaced.

use std::io::Write;
use std::path::{Path, PathBuf};

use forge_core::Timestamp;
use forge_core::model::AuditEntry;
use serde::{Deserialize, Serialize};

use crate::{AuditSigner, AuditVerifier};

/// File name under the data directory's `audit` folder.
const FILE: &str = "checkpoints.jsonl";
/// File name in the operator's folder, which may hold other files.
const COPY_FILE: &str = "forge-audit-checkpoints.jsonl";

/// One checkpoint: the log had this entry at this time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub seq: i64,
    /// The entry's hash.
    pub hash: String,
    pub at: Timestamp,
    /// An operator accepted the log as it was: earlier lines do not count.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restart: bool,
    /// By the audit key, over the other fields.
    pub signature: String,
}

impl Checkpoint {
    /// What is signed. The prefix keeps it apart from an entry's hash.
    fn signed(seq: i64, hash: &str, at: Timestamp, restart: bool) -> String {
        let kind = if restart { "restart" } else { "checkpoint" };

        format!("forge-audit-{kind}:v1:{seq}:{hash}:{}", at.0)
    }

    pub(crate) fn of(entry: &AuditEntry, at: Timestamp, restart: bool, signer: &AuditSigner) -> Self {
        let signature = signer.sign(&Self::signed(entry.seq, &entry.hash, at, restart));

        Self { seq: entry.seq, hash: entry.hash.clone(), at, restart, signature }
    }

    fn valid(&self, verifier: &AuditVerifier) -> bool {
        verifier.verify(&Self::signed(self.seq, &self.hash, self.at, self.restart), &self.signature)
    }
}

/// Where checkpoints are kept. The methods block.
#[derive(Debug, Clone)]
pub struct CheckpointFiles {
    primary: PathBuf,
    copy: Option<PathBuf>,
}

/// The newest checkpoints found.
#[derive(Debug, Default)]
pub(crate) struct Newest {
    pub primary: Option<Checkpoint>,
    pub copy: Option<Checkpoint>,
    /// A file has a line, after its last restart, that the audit key did not
    /// sign, or has content but no checkpoint at all.
    pub foreign: bool,
    /// Why the copy could not be read.
    pub copy_error: Option<std::io::Error>,
}

/// What failed while a checkpoint was added.
#[derive(Debug, Default)]
pub(crate) struct Added {
    pub primary: Option<std::io::Error>,
    pub copy: Option<std::io::Error>,
}

impl Newest {
    /// The one that proves the most.
    pub(crate) fn latest(&self) -> Option<&Checkpoint> {
        self.primary.iter().chain(&self.copy).max_by_key(|c| c.seq)
    }
}

impl CheckpointFiles {
    /// Files under `data_dir` and, if given, in the folder `copy_dir`.
    #[must_use]
    pub fn new(data_dir: &Path, copy_dir: Option<&Path>) -> Self {
        Self { primary: data_dir.join("audit").join(FILE), copy: copy_dir.map(|d| d.join(COPY_FILE)) }
    }

    /// Whether a checkpoint was ever written: then the log had a key.
    #[must_use]
    pub fn any(&self) -> bool {
        std::iter::once(&self.primary).chain(&self.copy).any(|p| p.metadata().is_ok_and(|m| m.len() > 0))
    }

    pub(crate) fn newest(&self, verifier: &AuditVerifier) -> std::io::Result<Newest> {
        let here = read(&self.primary, verifier)?;
        let mut found = Newest { primary: here.newest, foreign: here.foreign, ..Newest::default() };

        if let Some(path) = &self.copy {
            match read_copy(path, verifier) {
                Ok(there) => {
                    found.copy = there.newest;
                    found.foreign |= there.foreign;
                }
                Err(e) => found.copy_error = Some(e),
            }
        }

        Ok(found)
    }

    /// Adds `c` to each file that does not reach it yet. Each is tried
    /// whether or not the other one fails.
    pub(crate) fn add(&self, c: &Checkpoint, found: &Newest) -> Added {
        let behind = |have: &Option<Checkpoint>| have.as_ref().is_none_or(|h| h.seq < c.seq);
        let primary = if behind(&found.primary) { self.add_primary(c).err() } else { None };

        // The folder itself is not created: a share that is not mounted must
        // not turn into a folder on this disk.
        let copy = self.copy.as_ref().filter(|_| behind(&found.copy)).and_then(|path| append(path, c).err());

        Added { primary, copy }
    }

    fn add_primary(&self, c: &Checkpoint) -> std::io::Result<()> {
        if let Some(dir) = self.primary.parent() {
            std::fs::create_dir_all(dir)?;
        }

        append(&self.primary, c)
    }

    /// Checks that every file can be written, before something that must
    /// reach all of them.
    pub fn writable(&self) -> std::io::Result<()> {
        if let Some(dir) = self.primary.parent() {
            std::fs::create_dir_all(dir)?;
        }

        for path in self.copy.iter().chain(std::iter::once(&self.primary)) {
            open(path)
                .map_err(|e| std::io::Error::new(e.kind(), format!("{} cannot be written: {e}", path.display())))?;
        }

        Ok(())
    }

    /// Adds `c` to every file. The copy first: when it fails, the file here
    /// still tells, and the operator can try again.
    pub(crate) fn add_everywhere(&self, c: &Checkpoint) -> std::io::Result<()> {
        self.copy.iter().chain(std::iter::once(&self.primary)).try_for_each(|path| append(path, c))
    }
}

/// What a file says.
#[derive(Debug, Default)]
struct Read {
    newest: Option<Checkpoint>,
    foreign: bool,
}

/// Reads the whole file: what was added after a checkpoint must not hide it.
/// A file that does not exist says nothing.
fn read(path: &Path, verifier: &AuditVerifier) -> std::io::Result<Read> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Read::default()),
        Err(e) => return Err(e),
    };

    let mut found = Read::default();

    // Half a line after a crash does not parse and is skipped.
    for c in bytes.split(|b| *b == b'\n').filter_map(|line| serde_json::from_slice::<Checkpoint>(line).ok()) {
        if !c.valid(verifier) {
            found.foreign = true;
        } else if c.restart {
            found = Read { newest: Some(c), foreign: false };
        } else if found.newest.as_ref().is_none_or(|n| n.seq <= c.seq) {
            found.newest = Some(c);
        }
    }

    // Without its newline, a first line is one that a crash cut off.
    let whole_line = bytes.trim_ascii_start().contains(&b'\n');
    found.foreign |= found.newest.is_none() && whole_line;

    Ok(found)
}

/// As [`read`], but a missing folder is an error: the share is not mounted.
fn read_copy(path: &Path, verifier: &AuditVerifier) -> std::io::Result<Read> {
    if let Some(dir) = path.parent() {
        dir.metadata()?;
    }

    read(path, verifier)
}

fn open(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create(true);

    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);

    options.open(path)
}

fn append(path: &Path, c: &Checkpoint) -> std::io::Result<()> {
    let mut file = open(path)?;

    // The newline goes first too, so half a line from a crash ends there.
    file.write_all(format!("\n{}\n", serde_json::to_string(c)?).as_bytes())?;

    file.sync_all()
}
