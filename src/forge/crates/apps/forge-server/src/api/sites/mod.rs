//! Reverse-proxy sites (Nginx on edge nodes) and DNS (PowerDNS on a node).
//!
//! * `GET/POST /api/v1/sites`, `GET/PUT/DELETE /api/v1/sites/{id}`
//! * `POST /api/v1/sites/preview` — renders the managed config without a node
//! * `POST /api/v1/sites/{id}/apply` — every edge: write, `nginx -t`, reload
//!   (rolled back on failure), then publish DNS records if configured
//! * `POST /api/v1/sites/{id}/remove` — take the site off its edges
//! * `POST /api/v1/sites/{id}/cache/clear` — empty the proxy cache on every edge
//! * `GET /api/v1/sites/{id}/logs?server_id=&log=access|error` — the tail of
//!   the endpoint's own access or error log on one edge
//! * `POST /api/v1/servers/{id}/dns` — PowerDNS zones and records on that node
//!
//! Applying, removing and DNS changes need `proxy.manage` (MFA) on each node;
//! every node operation is an audited `agent.command` job. A non-empty custom
//! block also needs `server.command` (MFA) on each edge, to save and to apply:
//! nginx runs it as root. A static directory must be inside an approved
//! file root on every edge and needs `file.read` there. Sites are scoped to
//! the caller's workspace.

use super::{certificates, fabric_reconcile, ingress, routing};

mod actions;
mod edges;
mod input;
mod node;
mod read;
mod write;

pub use actions::*;
pub(crate) use edges::*;
pub use input::*;
pub use node::*;
pub use read::*;
pub use write::*;
