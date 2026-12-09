//! Agent self-update (GitHub issue #4).
//!
//! * `GET  /agents/versions`: every visible node's agent version vs. the
//!   control plane's, with an `outdated` flag.
//! * `POST /servers/{id}/agent/update`: an `agent.update` job for one node.
//! * `POST /agents/update` `{server_ids?: [...]}`: one job per listed (or
//!   every outdated, online Linux) node. Jobs run through the durable engine
//!   (bounded concurrency), each re-authorized as `server.command` (MFA).
//!   A node with an update already queued or running is refused (409).
//! * `POST /agents/rollouts`: one `agent.rollout` on the platform, batch by
//!   batch; refused (409) while another rollout is queued or running.
//! * `GET|PUT /agents/auto-update`: the platform-wide automatic update
//!   setting; saving needs `system.update` on the platform and MFA.

mod auto;
mod rollout;
mod update;
mod versions;

use axum::Router;
use axum::routing::{get, post};

pub(crate) use auto::auto_run;
pub use auto::{auto_get, auto_put};
pub use rollout::rollout;
pub(crate) use rollout::update_follow_up;
pub use update::{update_many, update_one};
pub use versions::versions;

use crate::api::areas::NodesState;
use crate::state::AppState;

/// The agent version this control plane hands out (`MANIFEST.json` in the
/// agent folder, else this server's version).
fn target_version(state: &NodesState) -> &str {
    state.dist.version()
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/agents/versions", get(versions))
        .route("/agents/update", post(update_many))
        .route("/agents/rollouts", post(rollout))
        .route("/agents/auto-update", get(auto_get).put(auto_put))
        .route("/servers/{id}/agent/update", post(update_one))
}

#[cfg(test)]
mod tests;
