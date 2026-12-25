//! Writes a checkpoint every hour and tells the administrators when that
//! fails or when the log no longer matches an earlier one (D-303).

use std::sync::Arc;
use std::time::Duration;

use forge_core::mail::AdminNotifier;
use forge_core::model::{AuditEvent, AuditOutcome};
use forge_core::{DomainResult, EntityRef, audit_actions};
use serde::Serialize;
use tokio::sync::watch;

use crate::AuditLog;

/// Time between two checkpoints.
const EVERY: Duration = Duration::from_secs(3600);
/// The first one after a start. Late enough that an update that is rolled
/// back with its database does not leave one behind.
const FIRST: Duration = Duration::from_secs(300);

/// What is wrong with the checkpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CheckpointProblem {
    /// The log does not contain what a checkpoint recorded.
    #[error(
        "the audit log no longer contains entry {seq}, which a checkpoint recorded: its newest entries were deleted or changed, or an older database was restored"
    )]
    Mismatch { seq: i64 },
    /// A file has lines this log's key did not sign.
    #[error(
        "an audit checkpoint file has lines that this server's audit key did not sign: the key or the file was replaced"
    )]
    Foreign,
    /// The main file, in the data directory, could not be read or written.
    #[error("the audit checkpoint could not be written to the server's data directory: {reason}")]
    Write { reason: String },
    /// The second folder could not be read or written.
    #[error("the audit checkpoint could not be copied to its second folder: {reason}")]
    Copy { reason: String },
}

impl CheckpointProblem {
    fn mail(&self) -> (&'static str, String) {
        let (subject, next) = match self {
            Self::Mismatch { .. } | Self::Foreign => (
                "The Forge audit log does not match its checkpoint",
                "If you did not restore a backup, treat this as tampering: keep the server's data directory and the \
                 checkpoint files as they are and find out who had access. After a restore, run \
                 `forge-server audit accept` on the server.",
            ),
            Self::Write { .. } => (
                "Forge cannot write its audit checkpoints",
                "Check that the disk of the server's data directory is not full and that Forge may write to its \
                 `audit` folder. Deleted audit entries are not noticed for entries newer than the last checkpoint. \
                 Forge tries again every hour.",
            ),
            Self::Copy { .. } => (
                "Forge cannot copy its audit checkpoints",
                "Check that the folder in [audit] checkpoint_dir is mounted and that Forge may write to it. Forge \
                 tries again every hour and keeps the checkpoints on the server meanwhile.",
            ),
        };

        (subject, format!("{self}.\n\n{next}\n"))
    }
}

/// The background task.
#[derive(Debug, Clone)]
pub struct Checkpointer {
    pub audit: Arc<AuditLog>,
    pub admins: Arc<dyn AdminNotifier>,
}

impl Checkpointer {
    pub async fn run(self, mut shutdown: watch::Receiver<bool>) {
        let mut wait = FIRST;
        let mut known = None;

        loop {
            tokio::select! {
                () = tokio::time::sleep(wait) => wait = EVERY,
                _ = shutdown.changed() => break,
            }

            if let Err(e) = self.pass(&mut known).await {
                tracing::error!(error = %e, "writing the audit checkpoint failed");
            }
        }
    }

    /// Writes a checkpoint. A problem is reported once, when it appears or
    /// becomes another one; `known` is the one already reported.
    pub async fn pass(&self, known: &mut Option<CheckpointProblem>) -> DomainResult<()> {
        let problem = self.audit.checkpoint().await?;

        if problem == *known {
            return Ok(());
        }

        if let Some(p) = &problem {
            tracing::error!(problem = %p, "audit checkpoint");
            let event = AuditEvent::new(
                "system:forge",
                audit_actions::AUDIT_CHECKPOINT,
                EntityRef::platform(),
                AuditOutcome::Failure,
            )
            .with_details(serde_json::to_value(p).map_err(forge_core::DomainError::internal)?);
            let entry = self.audit.append(event).await;

            // The mail goes out also when the entry cannot be written: a full
            // disk can stop both.
            let (subject, body) = p.mail();
            self.admins.notify_admins(subject, &body).await;
            *known = problem;

            return entry.map(drop);
        }

        *known = problem;

        Ok(())
    }
}
