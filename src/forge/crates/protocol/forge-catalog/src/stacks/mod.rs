//! Compose stacks (issue #7): the security policy, port binding, placement,
//! per-node split and the operations the node helper runs.
//!
//! The control plane parses a compose file (YAML) into a JSON tree and works
//! on that tree only; the helper receives the tree for its node inside a
//! signed command, checks it again with the same [`check`] and writes it as
//! YAML with [`to_yaml`]. The helper therefore needs no YAML parser.
//!
//! Interpolation: Docker Compose substitutes `${VAR}` from the project's
//! `.env` file and the process environment. The helper runs `docker compose`
//! with a cleared environment and only the stack's `.env`, and the policy
//! checks the tree *after* [`interpolate`] with that same `.env`, so the
//! values Compose sees are the values that were checked.

mod interpolate;
mod model;
mod names;
mod ops;
mod paths;
mod placement;
mod policy;
mod ports;
mod yaml;

#[cfg(test)]
mod tests;

pub use interpolate::*;
pub use model::*;
pub use names::*;
pub use ops::*;
pub use paths::*;
pub use placement::*;
pub use policy::*;
pub use ports::*;
pub use yaml::*;
