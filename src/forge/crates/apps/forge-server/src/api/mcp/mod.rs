//! MCP endpoint for AI agents (GitHub issue #6): Streamable HTTP transport,
//! JSON-RPC 2.0 over `POST /mcp`, stateless (no SSE stream).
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
mod limits;
mod policy;
mod requests;
mod rpc;
mod transport;

#[cfg(test)]
mod tests;

pub(crate) use approvals::*;
pub use catalog::*;
pub use limits::*;
pub use policy::*;
pub(crate) use requests::*;
pub(crate) use rpc::*;
pub use transport::*;

/// Protocol revisions this server speaks, newest first.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
/// Largest tool result returned to the agent; longer results are cut.
pub const MAX_RESULT_BYTES: usize = 64 * 1024;
/// Largest handler response read before it is cut to `MAX_RESULT_BYTES`.
pub(crate) const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
/// Largest JSON-RPC request accepted.
pub(crate) const MAX_REQUEST_BYTES: usize = 1024 * 1024;
/// Tool calls per connection: sustained rate and burst.
pub(crate) const CALLS_PER_MINUTE: f64 = 60.0;
pub(crate) const BURST: f64 = 20.0;
/// Tool calls one connection may run at the same time.
pub(crate) const MAX_IN_FLIGHT: u32 = 4;

/// The `/api/v1` router the tools dispatch through.
#[derive(Clone)]
pub struct McpRouter(pub axum::Router);
