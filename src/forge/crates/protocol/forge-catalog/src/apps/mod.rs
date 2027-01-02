//! Service specs shared by the control plane and the node helper.
//!
//! A service runs as a **system service** (`systemd`) or a **container**. Every node uses the same layout:
//!
//! | Path | Contents |
//! | --- | --- |
//! | `/srv/forge/apps/<ns>/<app>/` | Code and data, owned by the app user |
//! | `/srv/forge/apps/<ns>/<app>/.forge/run.sh` | Launcher (`exec <command>`), root-owned |
//! | `/etc/forge/apps/<ns>/<app>.env` | `KEY=value` lines: the unit's `EnvironmentFile=` (0640, root and the app user) and the container env (0600) |
//! | `forge-app-<ns>-<app>.service` | systemd unit (system services) |
//!
//! Native apps never run as root: each gets its own system account named
//! after it, `<ns>-<app>` (a hash suffix only when that is too long or taken
//! by an account Forge did not create), marked as Forge's in its GECOS
//! comment (D-081).
//! Environment values may not contain newlines or NUL, so one file works for
//! systemd and Docker alike without quoting rules.

mod mesh_ports;
mod paths;
mod reserved;
mod spec;
mod validate;

#[cfg(test)]
mod tests;

pub use crate::container_opts::{Device, RestartPolicy, Tmpfs, Ulimit};
pub use mesh_ports::MESH_HOST;
pub use spec::*;
pub use validate::*;
