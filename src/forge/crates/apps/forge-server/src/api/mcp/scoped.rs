//! Cuts a list result to a scoped connection's projects and environments
//! (D-295). The list's REST handler has already left out what Cedar does
//! not let the owner see; this keeps only what the scope also covers.

use std::str::FromStr;

use forge_core::DomainResult;
use forge_core::ids::{EnvironmentId, ProjectId};
use forge_core::model::ConnectionScope;
use serde_json::Value;

use crate::api::areas::ConnectorsState;

/// Keeps the items of a [`super::SCOPED_LISTS`] result that `scope` covers.
/// A result that is not a list, or an item without the id it should carry,
/// is dropped: the filter fails closed.
pub(crate) async fn keep_in_scope(
    state: &ConnectorsState,
    scope: &ConnectionScope,
    tool: &str,
    v: &mut Value,
) -> DomainResult<()> {
    let Value::Array(items) = v else {
        *v = Value::Array(Vec::new());
        return Ok(());
    };

    let mut kept = Vec::with_capacity(items.len());

    for item in items.drain(..) {
        if inside(state, scope, tool, &item).await? {
            kept.push(item);
        }
    }

    *items = kept;

    Ok(())
}

/// The string at `path` inside `item`.
fn at<'a>(item: &'a Value, path: &[&str]) -> Option<&'a str> {
    path.iter().try_fold(item, |v, k| v.get(*k)).and_then(Value::as_str)
}

async fn inside(state: &ConnectorsState, scope: &ConnectionScope, tool: &str, item: &Value) -> DomainResult<bool> {
    if tool == "forge_list_projects" {
        return match at(item, &["id"]).and_then(|s| ProjectId::from_str(s).ok()) {
            Some(p) => state.agents.project_in_scope(scope, p).await,
            None => Ok(false),
        };
    }

    // Where each list puts the environment an item belongs to.
    let path: &[&str] = match tool {
        "forge_list_stacks" => &["stack", "environment_id"],
        "forge_list_services" => &["environment_id"],
        _ => &["id"],
    };

    match at(item, path).and_then(|s| EnvironmentId::from_str(s).ok()) {
        Some(e) => state.agents.environment_in_scope(scope, e).await,
        None => Ok(false),
    }
}
