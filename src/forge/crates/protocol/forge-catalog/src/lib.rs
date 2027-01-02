//! The App Store catalog.
//!
//! Every installable package is declared here, together with the shell
//! recipe that installs it. The catalog is compiled into both the control
//! plane (to list packages and validate requests) and the node's root helper
//! (to run recipes). The control plane can therefore only ask for
//! "package X, version Y, these typed parameters": it can never send a
//! script, and the helper re-validates everything before running anything.
//!
//! # Recipe contract
//! A recipe is a POSIX shell script appended to [`PRELUDE`]. It is run as
//! root with `sh -s -- <action>`, a clean environment and:
//! * `FORGE_PKG_ID`, `FORGE_PKG_VERSION` — the validated package and version;
//! * `FORGE_P_<KEY>` — each declared parameter (validated, upper-cased key);
//! * the helper's functions from the prelude (`apt_install`, `svc`, `pkg_env`…).
//!
//! Actions: `install` (idempotent), `uninstall`, `start`, `stop`, `restart`,
//! `status` (prints `running`, `stopped` or `not-installed` as its last line).
//!
//! # Paths (same on every node)
//! * `/opt/forge/pkgs/<id>/<version>/` — files a package brings itself;
//! * `/var/lib/forge/pkgs/<id>/` — its data;
//! * `/etc/forge/pkgs/<id>.env` — `FORGE_PKG_<ID>_*` variables apps can use
//!   (mode 0600; generated passwords never leave the node).

pub mod apps;
mod catalog;
pub mod compose_native;
pub mod console_link;
pub mod container_opts;
pub mod deploy;
pub mod docker_ops;
pub mod docker_tls;
pub mod fabric;
pub mod health;
pub mod ingress;
pub mod integration;
pub mod names;
pub mod node_command;
mod package;
pub mod placement;
mod recipe;
pub mod secret_files;
pub mod service_units;
pub mod sites;
pub mod stack_doc;
pub mod stack_templates;
pub mod stacks;
pub mod swarm;
pub mod swarm_rollout;
pub mod swarm_service;
pub mod swarm_stack;
pub mod tag_versions;
mod validate;
pub mod versions;
#[cfg(feature = "yaml")]
pub mod yaml;

pub use apps::{AppSpec, Runtime};
pub use catalog::*;
pub use package::*;
pub use recipe::*;
pub use sites::SiteSpec;
pub use validate::*;

#[cfg(test)]
mod tests;
