//! Compose / Swarm format services files run by Forge itself
//! (`design/plans/service-orchestration.md` step 3, D-178).
//!
//! Every entry under `services:` becomes one native Forge service: an
//! [`AppSpec`](crate::AppSpec)-shaped [`NativeSpec`], plain environment
//! variables, and the [`Orchestration`] that says where and how many
//! copies run (`deploy.replicas`, `mode: global`, constraints, spread,
//! reservations, update and rollback settings, `depends_on`). No `docker
//! compose` and no Swarm are involved.
//!
//! Like `forge.stack.yaml` (D-174), the file is read strictly: a key Forge
//! does not map is refused with its dotted path (`services.web.build: …`),
//! never ignored. [`export`] writes the same format back, so the console,
//! the CLI and the file describe one thing.
//!
//! This module validates a parsed [`Value`]; the server and the CLI read
//! the YAML with [`crate::yaml::parse_document`].

mod deploy;
mod fields;
mod model;
mod read;
mod scalars;
mod service;
mod write;

#[cfg(test)]
mod tests;

pub(crate) use deploy::*;
pub(crate) use fields::*;
pub use model::*;
pub use read::*;
pub use scalars::*;
pub(crate) use service::*;
pub use write::*;
