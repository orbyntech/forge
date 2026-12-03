//! Command health checks (exec and shell probes), run by the root helper
//! (issue #12, D-111).
//!
//! The invariant (D-085): a command check runs only as the service's
//! own account, confined, or inside the service's own container. Never
//! as root, the agent's user or the helper's user. Where this node cannot
//! guarantee that, the check does not run and the helper answers with a
//! [`Refusal`].
//!
//! **What the helper runs.** Never anything the agent sends. The helper
//! keeps the command checks of each app in its own root-only folder
//! (`<helper state>/health/`), taken from commands Forge signed: the app
//! command `health` ([`store`]) and a deploy ([`on_app_action`]). The agent
//! asks by reference only ([`CheckRef`]: app, purpose, check name and the
//! policy revision), so code running as the agent's user can start a check
//! Forge authorized, at the pace the helper allows, and nothing else. A
//! stored policy remembers when Forge issued it: an older command is
//! refused, and a policy the helper has not heard of for
//! [`MAX_POLICY_AGE`] is not run (Forge sends it again every 10 minutes).
//!
//! **Native apps.** The helper resolves the app's account on this node,
//! creates a cgroup for the run (`/sys/fs/cgroup/forge-health/<check>`,
//! with a process and a memory limit), starts its own binary as
//! `health-worker` under the app's uid and gid (no other groups, cleared
//! environment), moves it into the cgroup and only then hands it the
//! command on stdin. The worker checks its identity and confines itself
//! with Landlock before it starts the command in the app's folder with a
//! minimal environment: none of the app's own variables. When the run ends
//! or its timeout passes, the kernel kills everything in the cgroup: a
//! command cannot leave it by starting a session or a daemon.
//!
//! What Landlock allows a native check: read and execute beneath the
//! system folders and the app's folder, read a few devices, write only to
//! `/dev/null`. It cannot create, write, truncate, rename or delete a
//! file. It can still change the mode and times of files the app's account
//! owns (Landlock does not cover those), connect to sockets by path, and
//! use the network. Landlock ABI 3 (truncate) is the least accepted; a
//! node below that, or without cgroup v2, runs no command check.
//!
//! **Containers.** The helper runs the command with the Engine API's exec
//! in the app's own container (`forge-app-<ns>-<app>`, carrying Forge's
//! label for that app), as the container's default user, without a TTY or
//! a shell of ours.
//!
//! Both: the check's timeout ends the run, output is read to its end and
//! leaves the helper only when the check asks for it (`show_output`: a
//! short sanitized tail of a failed run), one check never runs twice at
//! once, and an app and the node each have a limit of running checks.

mod command;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(target_os = "linux"))]
mod other;
mod store;
mod types;

#[cfg(test)]
mod tests;

pub use command::*;
pub use store::*;
pub use types::*;

#[cfg(not(target_os = "linux"))]
pub use other::Runner;

#[cfg(target_os = "linux")]
pub use linux::{RunOptions, Runner, landlock_abi, worker_main};
