//! Docker Swarm beyond membership (D-171): stacks, secrets and configs,
//! networks, advertise addresses and converting a cluster's mode. Logic lives
//! in [`forge_stacks::swarm_stacks::SwarmStacks`]; these handlers parse, authorize,
//! call, audit and respond.
//!
//! * `GET  /clusters/{id}/swarm/stacks` · `GET /clusters/{id}/swarm/networks`
//! * `POST /clusters/{id}/swarm/networks/shared`
//! * `GET  /clusters/{id}/swarm/objects?kind=` · `POST /clusters/{id}/swarm/objects`
//! * `POST /clusters/{id}/swarm/objects/prune` · `DELETE /clusters/{id}/swarm/objects/{kind}/{name}`
//! * `GET  /clusters/{id}/swarm/addresses?server_id=`
//! * `GET  /clusters/{id}/convert?to=` · `POST /clusters/{id}/convert`
//! * `GET  /stacks/{id}/swarm` · `POST /stacks/{id}/swarm/deploy` · `POST /stacks/{id}/swarm/remove`
//! * `POST /stacks/{id}/swarm/services/{service}` · `GET /stacks/{id}/swarm/services/{service}/logs`

mod cluster;
mod common;
mod convert;
mod objects;
mod stack_jobs;
mod stack_services;
mod stack_view;

pub use cluster::*;
pub use common::*;
pub use convert::*;
pub use objects::*;
pub use stack_jobs::*;
pub use stack_services::*;
pub use stack_view::*;
