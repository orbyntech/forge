//! Typed audit details: handlers describe an entry with a small `Serialize`
//! struct and record it as JSON.

use serde::Serialize;
use serde_json::Value;

/// Audit details as JSON. The detail structs hold strings, numbers, ids and
/// flags, which always serialise; a failure is logged and recorded as
/// `Null` rather than dropping the audit entry.
pub(crate) fn audit_value(v: &impl Serialize) -> Value {
    serde_json::to_value(v).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "could not serialise audit details");

        Value::Null
    })
}
