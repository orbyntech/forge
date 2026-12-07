//! Audit records for what Forge does on its own, with no user caller (an
//! automatic update, an expired assignment, a background repair).

use forge_audit::AuditLog;
use forge_core::model::{AuditEvent, AuditOutcome};

/// Appends a `system:forge` event on the platform; a failed write is logged.
pub async fn record(audit: &AuditLog, action: &str, outcome: AuditOutcome, details: serde_json::Value) {
    let ev = AuditEvent::new("system:forge", action, forge_core::EntityRef::platform(), outcome).with_details(details);

    if let Err(e) = audit.append(ev).await {
        tracing::error!(error = %e, "audit write failed");
    }
}
