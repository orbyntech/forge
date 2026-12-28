//! What the tests of this crate share.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use forge_audit::{AuditLog, AuditSigner};
use forge_command_log::recordings::Recordings;
use forge_core::remote_requests::{RemoteAlarm, RemoteAlarms, RemoteEvent};
use forge_core::{Clock, DomainResult, WorkspaceId};
use forge_secrets::{Envelope, LocalKeyProvider};
use forge_store::Store;

#[derive(Debug)]
struct Silent;

#[async_trait]
impl RemoteAlarms for Silent {
    async fn raise(&self, _: &RemoteAlarm) -> DomainResult<()> {
        Ok(())
    }

    async fn settle(&self, _: RemoteEvent, _: WorkspaceId, _: &str, _: &str) -> DomainResult<()> {
        Ok(())
    }
}

pub(crate) fn recordings(store: Arc<Store>, dir: &Path, clock: Arc<dyn Clock>) -> Recordings {
    let audit = AuditLog::new(store.clone(), Arc::new(AuditSigner::generate().unwrap()), clock.clone());
    let key = LocalKeyProvider::load_or_create(&dir.join("master.key")).unwrap();

    Recordings {
        folder: dir.join("recordings"),
        envelope: Envelope::new(Arc::new(key)),
        known: store.clone(),
        settings: store,
        alarms: Arc::new(Silent),
        audit: Arc::new(audit),
        clock,
    }
}
