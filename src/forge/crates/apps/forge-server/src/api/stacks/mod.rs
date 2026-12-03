//! Compose stacks and **Create container** (issue #7).
//!
//! * `GET /api/v1/stacks?environment_id=` · `POST /api/v1/stacks` (create)
//! * `POST /api/v1/stacks/preview` — parse, place and check without saving
//! * `POST /api/v1/stacks/containers` — the **Create container** form (a one-service stack)
//! * `GET/PUT/DELETE /api/v1/stacks/{id}` · `GET /api/v1/stacks/{id}/revisions[/{n}]`
//! * `POST /api/v1/stacks/{id}/deploy` `{revision?, services?, pull?}` (also rollback)
//! * `POST /api/v1/stacks/{id}/services` `{server_id, action, services?}`
//! * `POST /api/v1/stacks/{id}/refresh` · `GET /api/v1/stacks/{id}/logs?server_id=&service=&tail=`
//! * `POST /api/v1/stacks/{id}/down` `{volumes}` · `POST /api/v1/stacks/{id}/expose`
//!
//! `stack.manage` on the environment changes stacks; stacks with host access
//! (privileged settings, host network, Docker socket, binds outside approved
//! roots) also need `stack.privileged` (administrators, MFA). `.env` values
//! are sealed at rest and never returned; reads need `view`.

use super::{services, sites, swarm_stacks};

mod common;
mod create;
mod expose;
mod operations;
mod reads;
mod update;

pub(crate) use common::*;
pub use create::*;
pub use expose::*;
pub use operations::*;
pub use reads::*;
pub use update::*;
