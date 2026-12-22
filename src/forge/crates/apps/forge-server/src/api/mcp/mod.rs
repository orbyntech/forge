//! MCP endpoint for AI agents (GitHub issue #6): Streamable HTTP transport,
//! JSON-RPC 2.0 over `POST /mcp`, stateless (no SSE stream). Legacy clients
//! (`initialize`, 2025-11-25 and earlier) and modern clients (2026-07-28,
//! no handshake) share the endpoint and the tools ([`protocol`]).
//!
//! Every tool is a thin wrapper over one REST route. A call is dispatched in
//! process through the same `/api/v1` router with the connector's own token
//! and an [`McpDispatch`] marker, so it runs the exact handler: the same
//! `Caller::authorize`, Cedar policies, MFA guardrail and audit as the
//! console. There is no other path from `/mcp` to data. The server enforces
//! the connection's mode; MFA-guarded and destructive actions always need a
//! person in the console.

use super::{connectors, openapi};

mod approvals;
mod catalog;
mod changes;
mod guard;
mod limits;
mod optional;
mod policy;
mod project;
pub mod protocol;
mod reads;
mod requests;
mod results;
mod rpc;
mod scoped;
mod transport;

#[cfg(test)]
mod tests;

pub(crate) use approvals::*;
pub use catalog::*;
pub(crate) use changes::message;
pub use limits::*;
pub use optional::*;
pub use policy::*;
pub(crate) use project::project;
pub(crate) use reads::agent_view;
pub(crate) use requests::*;
pub(crate) use results::*;
pub(crate) use rpc::*;
pub use transport::*;

/// Revisions negotiated through `initialize`, newest first.
pub const PROTOCOL_VERSIONS: &[&str] = protocol::LEGACY_VERSIONS;
/// Largest tool result returned to the agent; longer results are cut.
pub const MAX_RESULT_BYTES: usize = 64 * 1024;
/// Largest handler response read before it is cut to `MAX_RESULT_BYTES`.
pub(crate) const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
/// Largest JSON-RPC request accepted (also the `/mcp` route body limit).
pub(crate) const MAX_REQUEST_BYTES: usize = 1024 * 1024;
/// Tool calls per connection: sustained rate and burst.
pub(crate) const CALLS_PER_MINUTE: f64 = 60.0;
pub(crate) const BURST: f64 = 20.0;
/// Tool calls one connection may run at the same time.
pub(crate) const MAX_IN_FLIGHT: u32 = 4;

/// The `/api/v1` router the tools dispatch through.
#[derive(Clone)]
pub struct McpRouter(pub axum::Router);
