//! The space all recordings may take (D-339): when it is used up, those that
//! ended first are deleted, and the audit log says so.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;

use forge_core::model::AuditOutcome;
use forge_core::{DomainError, DomainResult, Timestamp, audit_actions};
use serde::Serialize;

use super::Recordings;

/// Recordings asked for at once.
const BATCH: u32 = 200;

/// What was deleted to make room.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct MadeRoom {
    pub removed: u64,
    /// Space it freed, in bytes.
    pub bytes: u64,
    /// The setting.
    pub max_gb: u32,
    /// Every recording that ended up to here is gone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_until: Option<Timestamp>,
}

/// The size of each recording's file, by session.
fn sizes(folder: &Path) -> std::io::Result<HashMap<String, u64>> {
    let files = match std::fs::read_dir(folder) {
        Ok(files) => files,
        // Nothing was recorded yet.
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(e) => return Err(e),
    };

    let mut out = HashMap::new();

    for file in files {
        let file = file?;
        let name = file.file_name();
        let Some(session) = name.to_str().and_then(|n| n.strip_suffix(".rec")) else { continue };

        match file.metadata() {
            Ok(m) => out.insert(session.to_owned(), m.len()),
            // Deleted while this looked.
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
    }

    Ok(out)
}

impl Recordings {
    async fn sizes(&self) -> DomainResult<HashMap<String, u64>> {
        let folder = self.folder.clone();

        tokio::task::spawn_blocking(move || sizes(&folder))
            .await
            .map_err(DomainError::internal)?
            .map_err(DomainError::internal)
    }

    /// The space all recordings take, in bytes.
    pub async fn used(&self) -> DomainResult<u64> {
        Ok(self.sizes().await?.values().sum())
    }

    /// Deletes the oldest until the rest fits. Those of open shells stay.
    pub async fn make_room(&self) -> DomainResult<MadeRoom> {
        let policy = self.policy().await?;
        let mut made = MadeRoom { max_gb: policy.max_gb, ..MadeRoom::default() };
        let done = self.free(policy.max_bytes(), &mut made).await;

        // Also when it stopped halfway: what is gone is gone.
        if made.removed > 0 {
            let details = serde_json::to_value(&made).map_err(DomainError::internal)?;
            let action = audit_actions::TERMINAL_RECORDINGS_REMOVED;
            self.audit.record_system(action, AuditOutcome::Success, details).await?;
        }

        done.map(|()| made)
    }

    async fn free(&self, most: u64, made: &mut MadeRoom) -> DomainResult<()> {
        let sizes = self.sizes().await?;
        let mut used: u64 = sizes.values().sum();

        while used > most {
            let oldest = self.known.oldest_recordings(BATCH).await?;

            if oldest.is_empty() {
                break;
            }

            for r in oldest {
                if used <= most {
                    break;
                }

                self.remove(&r.session).await?;
                let size = sizes.get(&r.session).copied().unwrap_or(0);
                used = used.saturating_sub(size);
                made.removed += 1;
                made.bytes += size;
                made.ended_until = r.ended_at;
            }
        }

        Ok(())
    }
}
