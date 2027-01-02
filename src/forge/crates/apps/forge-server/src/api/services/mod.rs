//! Services: what runs (service, job or container), its environment and
//! the nodes it runs on.
//!
//! * `GET/POST /api/v1/services`, `GET/PUT/DELETE /api/v1/services/{id}`
//! * `PUT /api/v1/services/{id}/instances` — placements `[{server_id, role}]`
//! * `POST /api/v1/services/{id}/node-check` — what the service needs and nodes lack
//! * `POST /api/v1/services/{id}/deploy` — deploy to every placement
//! * `PUT /api/v1/services/{id}/deploy-strategy` — whether deploys follow the
//!   release strategy
//! * `PUT /api/v1/services/{id}/traffic` — whether unhealthy copies leave the
//!   endpoints
//! * `POST /api/v1/services/{id}/instances/{server_id}/actions` — `{action, tail?}`
//!
//! `deploy` on the environment is required to change or run a service;
//! placing it on a node also needs `server.manage` there. Secret variables
//! are sealed at rest and never returned.

use super::{packages, stacks, swarm, vault};

mod actions;
mod adopt;
mod common;
mod deploy;
mod edit;
mod lifecycle;
mod node_fit;
mod placement;
mod strategy;
mod traffic;
mod watch;

pub use actions::*;
pub use adopt::*;
pub use common::*;
pub use deploy::*;
pub use edit::*;
pub use lifecycle::*;
pub use node_fit::*;
pub use placement::*;
pub use strategy::*;
pub use traffic::*;
pub use watch::*;
