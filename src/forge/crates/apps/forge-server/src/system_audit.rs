//! Audit records for what Forge does on its own, with no user caller (an
//! automatic update, an expired assignment, a background repair).

use forge_audit::AuditLog;
use forge_core::model::AuditOutcome;
use forge_core::ports::AuditRecorder;

/// Appends a `system:forge` event on the platform; a failed write is logged.
pub async fn record(audit: &AuditLog, action: &str, outcome: AuditOutcome, details: serde_json::Value) {
    if let Err(e) = audit.record_system(action, outcome, details).await {
        tracing::error!(error = %e, "audit write failed");
    }
}
