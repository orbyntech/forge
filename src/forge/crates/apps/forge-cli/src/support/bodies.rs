//! Request bodies of the services and stacks endpoints the CLI calls.

use forge_api_types::service::{ConvertInput, WatchInput};
use forge_api_types::stack::{DownInput, ServiceInput};
use serde_json::Value;

use super::resolve::response_id;
use crate::error::Result;

/// The body of `PUT /api/v1/services/{id}/watch` and `/stacks/{id}/watch`.
pub(crate) fn watch_body(interval_minutes: u32, window: Option<String>) -> Result<Value> {
    Ok(serde_json::to_value(WatchInput { interval_minutes, window })?)
}

/// The body of `POST /api/v1/services/{id}/convert-to-stack`; `dry_run`
/// is sent only when set.
pub(crate) fn convert_body(name: Option<String>, server_id: Option<String>, dry_run: bool) -> Result<Value> {
    let server_id = server_id.as_deref().map(response_id).transpose()?;

    Ok(serde_json::to_value(ConvertInput { name, server_id, dry_run })?)
}

/// The body of `POST /api/v1/stacks/{id}/down`.
pub(crate) fn down_body(volumes: bool, server_id: Option<String>) -> Result<Value> {
    let server_id = server_id.as_deref().map(response_id).transpose()?;

    Ok(serde_json::to_value(DownInput { volumes, server_id })?)
}

/// The body of `POST /api/v1/stacks/{id}/services`.
pub(crate) fn stack_service_body(server_id: String, action: String, services: Vec<String>) -> Result<Value> {
    let server_id = response_id(&server_id)?;

    Ok(serde_json::to_value(ServiceInput { server_id, action, services })?)
}

#[cfg(test)]
mod tests;
