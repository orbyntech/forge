//! Compose stacks on the node (root, inside `forge-agent-helper`; issue #7).
//! See `forge_catalog::stacks` for the model and the policy.
//!
//! * Every operation runs Docker's `docker compose` plugin with a fixed
//!   argument list (`-p <project> --project-directory <dir> -f compose.yaml`);
//!   nothing from the wire becomes a shell string or an option.
//! * The environment is cleared: only `PATH` and `HOME` are set (plus
//!   `DOCKER_CONFIG` when the command carries registry credentials, see
//!   `stack_auth`), so Compose interpolates nothing from the helper's
//!   environment, and the written
//!   `compose.yaml` is already interpolated and checked (`$` escaped).
//! * The policy is checked again here, including bind sources after
//!   resolving symlinks, so a link inside an approved root cannot point at
//!   `/etc` or the Docker socket.
//! * `compose.yaml` and `.env` are written 0600 by root through a temporary
//!   file and a rename; the stack folder must not be (or pass through) a
//!   symlink.
//!
//! Linux only.

mod command;
mod deploy;
mod paths;
mod status;
mod wait;

pub(crate) use command::*;
pub use deploy::*;
pub use paths::*;
pub use status::*;

#[cfg(test)]
mod tests;
