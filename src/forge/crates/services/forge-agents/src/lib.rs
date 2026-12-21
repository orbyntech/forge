//! Policy for AI agents that reach Forge through MCP connectors.
//!
//! The MCP endpoint in `forge-server` parses requests and dispatches tools;
//! the rules that decide what an agent's change may do live here:
//!
//! - [`target`]: where a change lands, from Forge's own records (D-287).
//! - [`scope`]: the projects and environments a connection is limited to
//!   (D-288).
//! - [`operation_key`]: the agent's own id for one change (D-289).
//! - [`redact`]: what an agent may read back (D-290).
//! - [`AgentPolicy`]: the use cases over the stores: resolving targets,
//!   checking scopes, recording queued and direct changes, settling the ones
//!   that never finished (D-287, D-289, D-291).

pub mod operation_key;
pub mod redact;
pub mod scope;
mod service;
pub mod target;

pub use service::{AgentPolicy, AgentPolicyPorts, Change, ChangeKind, Finish, Recorded};
pub use target::{Target, TargetKind};

/// Requests waiting for approval per connection, at most.
pub const MAX_PENDING_APPROVALS: u64 = 10;
/// How long a person has to decide.
pub const APPROVAL_TTL_MS: i64 = 15 * 60 * 1000;
/// How long decided approvals stay listed (the audit log keeps the record).
pub const APPROVAL_RETENTION_MS: i64 = 90 * 24 * 60 * 60 * 1000;
/// How long a claimed change may run before a sweep calls its outcome
/// unknown. Approved and direct changes run inside one request, so a live
/// run takes far less; a claim this old means Forge stopped mid-run.
pub const APPROVAL_RUN_LIMIT_MS: i64 = 10 * 60 * 1000;
/// The kind of a change queued for a person's approval.
pub const QUEUED_KIND: &str = "mcp.tool";
/// The kind of a change that ran directly in auto mode (D-291).
pub const DIRECT_KIND: &str = "mcp.auto";
