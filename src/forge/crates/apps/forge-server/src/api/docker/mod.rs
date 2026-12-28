//! A node's Docker Engine API, over mutual TLS (D-125).
//!
//! Endpoint management:
//! * `GET /servers/{id}/docker/endpoint`: state, address, versions,
//!   certificate expiry (`server.manage`);
//! * `POST /servers/{id}/docker/endpoint`: enable (`server.command`, MFA),
//!   a `docker.endpoint.enable` job;
//! * `DELETE /servers/{id}/docker/endpoint`: disable (`server.command`), a
//!   `docker.endpoint.disable` job;
//! * `POST /servers/{id}/docker/endpoint/check`: ask the daemon now.
//! * `GET /docker/catalog`: every Engine API endpoint Forge forwards.
//!
//! The Engine API itself: `ANY /servers/{id}/docker/engine/{path}` forwards
//! one call, exactly as the Engine API reference describes it, to the
//! node's daemon. Before anything is sent:
//! 1. the method and path must be in [`forge_docker::catalog`]; anything
//!    else is refused (deny by default), as are dot segments and encoded
//!    separators;
//! 2. a JSON body the catalog inspects (container create, exec create,
//!    volume create, …) is read, at most [`MAX_INSPECTED`], and settings
//!    that reach the host raise the call to the administrator class;
//! 3. the caller is authorized for the class: reads `server.manage`,
//!    changes `container.manage`, exec/attach/archive `container.exec`,
//!    root on the node `server.command` (MFA). Denials are audited.
//!
//! Responses stream (logs, events, pulls, tar archives); attach, exec start
//! and BuildKit sessions are upgraded to a raw duplex stream. A container
//! inspect returns `Config.Env` values only to callers who hold
//! `container.inspect_env`. Only allow-listed headers pass either way.
//! Every call except reads is audited as `docker.api.<op>` with the
//! method, path, status and the host-reaching settings; never a body.

use axum::routing::{get, post};
use axum::{Json, Router};
use forge_core::{Action, EntityRef};
use forge_docker::catalog::{self, Class, Transfer};
use serde::Serialize;

use crate::auth::Caller;
use crate::error::ApiResult;
use crate::state::AppState;

mod endpoint;
mod engine;
mod watched;

pub use endpoint::*;
pub use engine::*;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/docker/catalog", get(catalog_list))
        .route("/servers/{id}/docker/endpoint", get(status).post(enable).delete(disable))
        .route("/servers/{id}/docker/endpoint/check", post(check))
        .route(
            "/servers/{id}/docker/engine/{*path}",
            // HEAD is served by the GET handler.
            get(engine).post(engine).put(engine).delete(engine).layer(axum::extract::DefaultBodyLimit::disable()),
        )
}

const fn action_for(class: Class) -> Action {
    match class {
        Class::Read => Action::ServerManage,
        Class::Manage => Action::ContainerManage,
        Class::Exec => Action::ContainerExec,
        Class::Admin => Action::ServerCommand,
    }
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct CatalogEntry {
    pub method: &'static str,
    pub path: &'static str,
    /// `read`, `manage`, `exec` or `admin`.
    pub class: &'static str,
    /// The Forge action it needs (before body checks).
    pub action: &'static str,
    /// `inspect`, `stream` or `hijack`.
    pub transfer: &'static str,
    pub op: &'static str,
}

const fn class_name(c: Class) -> &'static str {
    match c {
        Class::Read => "read",
        Class::Manage => "manage",
        Class::Exec => "exec",
        Class::Admin => "admin",
    }
}

const fn transfer_name(t: Transfer) -> &'static str {
    match t {
        Transfer::Inspect => "inspect",
        Transfer::Stream => "stream",
        Transfer::Hijack => "hijack",
    }
}

async fn catalog_list(caller: Caller) -> ApiResult<Json<Vec<CatalogEntry>>> {
    caller.authorize(Action::View, EntityRef::platform()).await?;
    Ok(Json(
        catalog::ENDPOINTS
            .iter()
            .map(|e| CatalogEntry {
                method: e.method,
                path: e.path,
                class: class_name(e.class),
                action: action_for(e.class).as_str(),
                transfer: transfer_name(e.transfer),
                op: e.op,
            })
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_map_to_existing_actions() {
        assert_eq!(action_for(Class::Read), Action::ServerManage);
        assert_eq!(action_for(Class::Manage), Action::ContainerManage);
        assert_eq!(action_for(Class::Exec), Action::ContainerExec);
        assert_eq!(action_for(Class::Admin), Action::ServerCommand);
    }
}
