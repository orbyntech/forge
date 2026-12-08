//! Request bodies of the services and stacks endpoints the CLI calls.

use serde_json::{Value, json};

use crate::error::Result;

/// The body of `PUT /api/v1/services/{id}/watch` and `/stacks/{id}/watch`.
pub(super) fn watch_body(interval_minutes: u32, window: Option<String>) -> Result<Value> {
    Ok(json!({ "interval_minutes": interval_minutes, "window": window }))
}

/// The body of `POST /api/v1/services/{id}/convert-to-stack`; `dry_run`
/// is sent only when set.
pub(super) fn convert_body(name: Option<String>, server_id: Option<String>, dry_run: bool) -> Result<Value> {
    if dry_run {
        return Ok(json!({ "name": name, "server_id": server_id, "dry_run": true }));
    }

    Ok(json!({ "name": name, "server_id": server_id }))
}
