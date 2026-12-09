//! Port tunnels (#35, D-091, D-100): `forge tunnel open|list|close|grants`.
//!
//! * `POST /tunnels` `{target, bind?, lifetime_minutes? | never_expires?}` —
//!   the target is a service from the [catalogue](crate::service_ports)
//!   (`app`, `stack`, `package`), a node's `ssh` port or, for administrators
//!   with `network.tunnel.any`, a `raw` port. A service is allowed by a role
//!   on its environment (`network.tunnel`), by `terminal.open` for SSH, or by an
//!   explicit [grant](forge_core::tunnels::TunnelGrant). The lifetime is
//!   `min(requested, the grant's expiry, [tunnels] max_lifetime_hours)`;
//!   `never` needs `[tunnels] allow_never_expiry` and `access.manage`.
//!   Returns the tunnel with its dial info; the CLI must hold its control
//!   socket within 30 seconds.
//! * `GET /tunnels/{id}/control` — WebSocket that holds the tunnel open.
//!   Closing it ends the tunnel; revocation, a lost permission, grant or
//!   session, idleness and expiry end it from here (checked every 15 s).
//! * `GET /tunnels/{id}/connect` — WebSocket per TCP connection the CLI
//!   accepted: binary frames both ways, relayed to the node.
//! * `POST /tunnels/{id}/ssh-cert` — for a tunnel opened with `direct`
//!   (#35 phase 2): the node's SSH endpoint and a one-minute certificate
//!   for one SSH connection that may only forward to the tunnel's
//!   destination. Access is re-checked on every certificate.
//! * `GET /tunnels?state=open|closed|all&all=true` (own; everyone's with
//!   `user.manage`), `DELETE /tunnels/{id}` (owner or `user.manage`).
//! * `GET|POST /tunnel-grants`, `DELETE /tunnel-grants/{id}` — explicit
//!   grants (`access.manage`, MFA). Revoking a grant closes the tunnels it
//!   allowed.
//!
//! Every tunnel is also a row (`tunnels`): history, the console list and,
//! after a restart, `closed(server_restart)`. Tunnels are for people
//! (session or API key). AI connectors cannot open them.

mod authorization;
mod common;
mod direct;
mod grants;
mod lifetime;
mod list;
mod open;
mod targets;
mod views;

#[cfg(test)]
mod tests;

pub use authorization::*;
pub use common::*;
pub use direct::*;
pub use grants::*;
pub(crate) use lifetime::*;
pub use list::*;
pub use open::*;
pub use targets::*;
pub use views::*;
