//! Append-only, hash-chained, signed audit log.
//!
//! Each entry stores `prev_hash` and `hash = SHA-256(canonical JSON of the
//! entry without hash/signature)`, and an Ed25519 signature over `hash` made
//! with the control plane's audit key. [`verify_chain`] recomputes every hash,
//! checks the links and the signatures, and reports the first broken entry.
//!
//! Editing any field, deleting an entry or reordering entries breaks the
//! chain. Re-signing a forged chain requires the private audit key, which is
//! why checkpoints of the newest entry are kept outside the database
//! ([`CheckpointFiles`]), if possible on other storage.

mod canonical;
mod checkpoint;
mod checkpointer;
mod export;
mod histogram;
mod signer;

use std::sync::Arc;

use async_trait::async_trait;
use forge_core::model::{AuditEntry, AuditEvent, AuditFilter};
use forge_core::ports::{AuditRecorder, AuditRepository};
use forge_core::{Clock, DomainError, DomainResult, Timestamp};
use serde::Serialize;
use tokio::sync::Mutex;

pub use checkpoint::{Checkpoint, CheckpointFiles};
pub use checkpointer::{CheckpointProblem, Checkpointer};
pub use export::{AuditExport, BYTE_ORDER_MARK, CSV_HEADER, ExportFormat, MAX_EXPORT_ROWS, csv_field, csv_line};
pub use histogram::{AuditHistogram, AuditHistogramBucket, MAX_BUCKETS};
pub use signer::{AuditSigner, AuditVerifier};

/// `prev_hash` of the first entry.
pub const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

const MAX_APPEND_RETRIES: usize = 8;

/// Fields covered by the entry hash, in a fixed order. `source_ip` is left
/// out when absent, so entries written before it existed keep their hash.
#[derive(Serialize)]
struct Hashed<'a> {
    seq: i64,
    id: &'a str,
    at: i64,
    actor: &'a str,
    action: &'a str,
    resource: &'a str,
    workspace_id: Option<String>,
    outcome: &'a str,
    details: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_ip: Option<&'a str>,
    prev_hash: &'a str,
}

/// Computes the hash of an entry from its content and `prev_hash`.
#[must_use]
pub fn entry_hash(e: &AuditEntry) -> String {
    let h = Hashed {
        seq: e.seq,
        id: &e.id,
        at: e.at.0,
        actor: &e.actor,
        action: &e.action,
        resource: &e.resource,
        workspace_id: e.workspace_id.map(|o| o.to_string()),
        outcome: e.outcome.as_str(),
        details: canonical::sort_keys(&e.details),
        source_ip: e.source_ip.as_deref(),
        prev_hash: &e.prev_hash,
    };

    // Serializing a struct of strings/ints/Values cannot fail.
    let bytes = serde_json::to_vec(&h).unwrap_or_default();

    forge_secrets::crypto::sha256_hex(&bytes)
}

/// The audit log service.
#[derive(Debug)]
pub struct AuditLog {
    repo: Arc<dyn AuditRepository>,
    signer: Arc<AuditSigner>,
    clock: Arc<dyn Clock>,
    /// Serializes appends within this process; the `UNIQUE(seq)` constraint
    /// handles other processes.
    append_lock: Mutex<()>,
    checkpoints: Option<CheckpointFiles>,
}

impl AuditLog {
    /// Creates an audit log that signs entries with `signer`.
    #[must_use]
    pub fn new(repo: Arc<dyn AuditRepository>, signer: Arc<AuditSigner>, clock: Arc<dyn Clock>) -> Self {
        Self { repo, signer, clock, append_lock: Mutex::new(()), checkpoints: None }
    }

    /// Keeps signed checkpoints in `files` and checks the log against them.
    #[must_use]
    pub fn with_checkpoints(mut self, files: CheckpointFiles) -> Self {
        self.checkpoints = Some(files);

        self
    }

    /// A verifier for the signatures this log writes.
    #[must_use]
    pub fn verifier(&self) -> AuditVerifier {
        self.signer.verifier()
    }

    /// Appends one event and returns the persisted entry.
    pub async fn append(&self, event: AuditEvent) -> DomainResult<AuditEntry> {
        let _guard = self.append_lock.lock().await;

        for _ in 0..MAX_APPEND_RETRIES {
            let last = self.repo.last_entry().await?;
            let (seq, prev_hash) = match &last {
                Some(l) => (l.seq + 1, l.hash.clone()),
                None => (1, GENESIS_HASH.to_owned()),
            };

            let mut entry = AuditEntry {
                seq,
                id: uuid::Uuid::now_v7().to_string(),
                at: self.clock.now(),
                actor: event.actor.clone(),
                action: event.action.clone(),
                resource: event.resource.clone(),
                workspace_id: event.workspace_id,
                outcome: event.outcome,
                details: canonical::sort_keys(&event.details),
                source_ip: event.source_ip.clone(),
                prev_hash,
                hash: String::new(),
                signature: String::new(),
            };
            entry.hash = entry_hash(&entry);
            entry.signature = self.signer.sign(&entry.hash);

            match self.repo.insert_entry(&entry).await {
                Ok(()) => return Ok(entry),
                Err(DomainError::Conflict(_)) => {
                    tracing::debug!(seq, "audit seq taken by another writer, retrying");
                }
                Err(e) => return Err(e),
            }
        }

        Err(DomainError::Internal("audit append contention".into()))
    }

    /// Entries matching `filter` over time, by outcome, in at most
    /// `buckets` (clamped to 1..=[`MAX_BUCKETS`]) round-width buckets.
    pub async fn histogram(&self, filter: &AuditFilter, buckets: u32) -> DomainResult<AuditHistogram> {
        histogram::build(self.repo.as_ref(), filter, buckets, self.clock.now().0).await
    }

    /// Verifies the whole chain, and that it still holds the entry of the
    /// newest checkpoint.
    pub async fn verify(&self) -> DomainResult<VerifyReport> {
        // Read before the walk: the log only grows meanwhile.
        let found = self.newest_checkpoints().await?;
        let mut report = verify_chain(self.repo.as_ref(), &self.verifier()).await?;
        report.checkpoint_error = found.copy_error.as_ref().map(ToString::to_string);

        if found.foreign {
            report.ok = false;
            report.head_hash = None;
            report.checkpoint_error = Some(CheckpointProblem::Foreign.to_string());
        }

        let Some(c) = found.latest() else { return Ok(report) };
        report.checkpoint = Some(CheckpointView { seq: c.seq, at: c.at });

        if report.first_invalid.is_none() && !self.contains(c).await? {
            let last = i64::try_from(report.entries_checked).unwrap_or(i64::MAX);
            let why = if last < c.seq {
                format!("entries up to {} were recorded by a checkpoint and are missing", c.seq)
            } else {
                "the entry is not the one a checkpoint recorded".to_owned()
            };

            report.ok = false;
            report.head_hash = None;
            report.first_invalid = Some((c.seq.min(last + 1), why));
        }

        Ok(report)
    }

    /// Records the newest entry in the checkpoint files, unless the log no
    /// longer holds what an earlier checkpoint recorded.
    pub async fn checkpoint(&self) -> DomainResult<Option<CheckpointProblem>> {
        let Some(files) = self.checkpoints.clone() else { return Ok(None) };
        let (reader, verifier) = (files.clone(), self.verifier());

        // Without what the file says, a new checkpoint could cover up a gap.
        let found = match blocking(move || Ok(reader.newest(&verifier))).await? {
            Ok(f) => f,
            Err(e) => return Ok(Some(CheckpointProblem::Write { reason: e.to_string() })),
        };

        if let Some(c) = found.latest()
            && !self.contains(c).await?
        {
            return Ok(Some(CheckpointProblem::Mismatch { seq: c.seq }));
        }

        if found.foreign {
            return Ok(Some(CheckpointProblem::Foreign));
        }

        let Some(c) = self.newest_entry(false).await? else { return Ok(None) };
        let (added, unread) = blocking(move || Ok((files.add(&c, &found), found.copy_error))).await?;

        // The main file first: without it, nothing on the server tells.
        Ok(match (added.primary, added.copy.or(unread)) {
            (Some(e), _) => Some(CheckpointProblem::Write { reason: e.to_string() }),
            (None, Some(e)) => Some(CheckpointProblem::Copy { reason: e.to_string() }),
            (None, None) => None,
        })
    }

    /// Starts over from the newest entry: an operator accepts the log as it
    /// is. Not atomic over the two files; after a failure, run it again.
    pub async fn restart_checkpoints(&self) -> DomainResult<()> {
        let Some(files) = self.checkpoints.clone() else { return Ok(()) };
        let Some(c) = self.newest_entry(true).await? else { return Ok(()) };

        blocking(move || files.add_everywhere(&c)).await
    }

    /// A checkpoint of the newest entry, which is on disk from here on: a
    /// power cut must not take back what the checkpoint says.
    async fn newest_entry(&self, restart: bool) -> DomainResult<Option<Checkpoint>> {
        let Some(last) = self.repo.last_entry().await? else { return Ok(None) };
        self.repo.flush().await?;

        Ok(Some(Checkpoint::of(&last, self.clock.now(), restart, &self.signer)))
    }

    async fn newest_checkpoints(&self) -> DomainResult<checkpoint::Newest> {
        let Some(files) = self.checkpoints.clone() else { return Ok(checkpoint::Newest::default()) };
        let verifier = self.verifier();

        blocking(move || files.newest(&verifier)).await
    }

    /// Whether the log still has the entry `c` recorded.
    async fn contains(&self, c: &Checkpoint) -> DomainResult<bool> {
        Ok(self.repo.entries_from(c.seq, 1).await?.first().is_some_and(|e| e.seq == c.seq && e.hash == c.hash))
    }
}

/// File work off the async threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> std::io::Result<T> + Send + 'static) -> DomainResult<T> {
    tokio::task::spawn_blocking(f).await.map_err(DomainError::internal)?.map_err(DomainError::internal)
}

#[async_trait]
impl AuditRecorder for AuditLog {
    async fn record(&self, event: AuditEvent) -> DomainResult<AuditEntry> {
        self.append(event).await
    }
}

/// The checkpoint a verification compared the log with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CheckpointView {
    pub seq: i64,
    pub at: Timestamp,
}

/// Outcome of a chain verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerifyReport {
    pub ok: bool,
    pub entries_checked: u64,
    pub head_hash: Option<String>,
    /// First failing sequence number and why.
    pub first_invalid: Option<(i64, String)>,
    /// The newest checkpoint: deletions up to its entry are detected.
    /// `None` before the first one.
    pub checkpoint: Option<CheckpointView>,
    /// Why the checkpoints in the second folder could not be read, or that a
    /// checkpoint file has lines the audit key did not sign (`ok` is then
    /// `false`).
    pub checkpoint_error: Option<String>,
}

/// Walks the chain from seq 1 and checks hashes, links, ordering and signatures.
pub async fn verify_chain(repo: &dyn AuditRepository, verifier: &AuditVerifier) -> DomainResult<VerifyReport> {
    const PAGE: u32 = 500;
    let mut expected_prev = GENESIS_HASH.to_owned();
    let mut expected_seq = 1i64;
    let mut checked = 0u64;

    loop {
        let page = repo.entries_from(expected_seq, PAGE).await?;
        if page.is_empty() {
            break;
        }

        for e in &page {
            let fail = |why: &str| VerifyReport {
                ok: false,
                entries_checked: checked,
                head_hash: None,
                first_invalid: Some((e.seq, why.to_owned())),
                checkpoint: None,
                checkpoint_error: None,
            };

            if e.seq != expected_seq {
                return Ok(fail("sequence gap (entry deleted)"));
            }

            if e.prev_hash != expected_prev {
                return Ok(fail("prev_hash does not match previous entry"));
            }

            if entry_hash(e) != e.hash {
                return Ok(fail("content does not match hash (entry modified)"));
            }

            if !verifier.verify(&e.hash, &e.signature) {
                return Ok(fail("invalid signature"));
            }

            expected_prev.clone_from(&e.hash);
            expected_seq += 1;
            checked += 1;
        }
    }

    Ok(VerifyReport {
        ok: true,
        entries_checked: checked,
        head_hash: (checked > 0).then_some(expected_prev),
        first_invalid: None,
        checkpoint: None,
        checkpoint_error: None,
    })
}
