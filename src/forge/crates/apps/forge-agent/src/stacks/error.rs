//! The stacks feature's error type (refactor S14).
//!
//! Each variant names a condition the feature reports. Its text is the one
//! the agent sent before the feature had its own type, and
//! `From<StacksError> for AgentError` gives it the same kind it had then,
//! so the control plane, the helper socket and the CLI see no change.

use std::io;

use crate::error::AgentError;

/// A failed stack, Compose or Swarm operation on this node.
#[derive(Debug, thiserror::Error)]
pub enum StacksError {
    /// The catalog's policy refused the operation or the stack; its text.
    #[error("{0}")]
    Rejected(String),
    /// A registry credential did not decode.
    #[error("invalid registry credentials")]
    BadCredentials,
    /// The temporary Docker config folder could not be written.
    #[error("registry credentials: {0}")]
    Credentials(#[source] io::Error),
    /// The stack's `compose.yaml` is not on the node.
    #[error("this stack is not deployed on the node ({file} is missing or not a regular file)")]
    NotDeployed { file: String },
    /// The stack's `.env` is a link, which Compose (root) would follow.
    #[error("{file} is a symbolic link; deploy the stack again")]
    LinkedEnvFile { file: String },
    /// A Docker command ran past its deadline; `command` is its first word.
    #[error("docker {command} timed out")]
    TimedOut { command: String },
    /// A program could not be started.
    #[error("{program}: {source}")]
    Spawn { program: String, source: io::Error },
    /// A Docker command failed; `reason` is what it reported.
    #[error("docker compose failed: {reason}")]
    Compose { reason: String },
    /// Docker's Compose plugin is not installed.
    #[error("the Docker Compose plugin is not installed on this node; install Docker Engine from the App Store")]
    ComposeMissing,
    /// The installed Compose cannot honour the cluster network's `gw_priority`.
    #[error(
        "this node has Docker Compose {version}; the cluster network needs {}.{}.{} or newer. Update Docker on the \
         node, or set `x-forge.mesh: false` on the stack",
        .needed.0, .needed.1, .needed.2
    )]
    ComposeTooOld { version: String, needed: (u32, u32, u32) },
    /// A folder could not be made, read or resolved.
    #[error("{path}: {source}")]
    Folder { path: String, source: io::Error },
    /// The stack folder resolves through a symbolic link.
    #[error("the stack folder {dir} passes through a symlink")]
    LinkedFolder { dir: String },
    /// A host path is relative or climbs with `..`.
    #[error("{path}: the path must be absolute without `..`")]
    NotAbsolute { path: String },
    /// A system call failed while walking a host path at `at`.
    #[error("{at}: {errno}")]
    Walk { at: String, errno: rustix::io::Errno },
    /// A bind source passes through a link at `at`.
    #[error("{path}: {at} is a symbolic link; bind sources must be real folders")]
    LinkedBindSource { path: String, at: String },
    /// A host path passes through something that is not a folder at `at`.
    #[error("{path}: {at} is not a folder")]
    NotAFolder { path: String, at: String },
    /// A host path resolves to a place the policy refuses.
    #[error("{path} resolves to {real}: {reason}")]
    ResolvesOutside { path: String, real: String, reason: String },
    /// `docker compose up` failed; `services` is the state of each service.
    #[error("{source}\n{services}")]
    DeployFailed { source: Box<StacksError>, services: String },
    /// The swarm has no node with this id.
    #[error("swarm node {node_id} not found")]
    NodeNotFound { node_id: String },
    /// The Forge service has no Swarm service.
    #[error("the service is not in the swarm")]
    ServiceNotInSwarm,
    /// A secret or config the service names does not exist.
    #[error("{name} does not exist in the swarm")]
    ObjectNotInSwarm { name: String },
    /// Only a replicated service can be scaled.
    #[error("a global service runs one task per node; it cannot be scaled")]
    GlobalNotScalable,
    /// Two Swarm services carry the same Forge id.
    #[error("more than one Swarm service carries this Forge id; remove the extra one")]
    DuplicateService,
    /// A Swarm service under the name exists, but Forge did not make it for this service.
    #[error("a Swarm service with this name exists but Forge did not make it for this service")]
    ForeignService,
    /// Docker reported a service id that is empty or not alphanumeric.
    #[error("Docker did not report a valid service id")]
    BadServiceId,
    /// Docker answered with something that is not JSON.
    #[error("Docker's answer is not JSON: {0}")]
    NotJson(#[source] serde_json::Error),
    /// The operation needs a swarm manager.
    #[error("this node is not a swarm manager")]
    NotManager,
    /// `GET /swarm` carried no join token for `role`.
    #[error("Docker reported no {role} join token")]
    NoJoinToken { role: &'static str },
    /// The stack has no service of this name.
    #[error("service `{service}` is not in the stack")]
    NotInStack { service: String },
    /// The service of this name belongs to another stack.
    #[error("`{name}` is not a service of this stack")]
    OutsideStack { name: String },
    /// A rollback was asked for a service with no previous version.
    #[error("`{service}` has no previous version to roll back to")]
    NoPreviousVersion { service: String },
    /// A secret or config that Forge did not make; `kind` is `secret` or `config`.
    #[error("{kind} `{name}` was not made by Forge")]
    ForeignObject { kind: &'static str, name: String },
    /// A JSON value did not encode.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// A blocking task panicked or was cancelled.
    #[error(transparent)]
    Join(#[from] tokio::task::JoinError),
    /// An error from another part of the agent (Docker's API, files), as it was.
    #[error(transparent)]
    Agent(#[from] AgentError),
}

/// A result whose error is a [`StacksError`].
pub type StacksResult<T> = Result<T, StacksError>;

/// Each condition keeps the kind it had as an `AgentError`; the text is the
/// variant's.
impl From<StacksError> for AgentError {
    fn from(e: StacksError) -> Self {
        use StacksError as S;

        let text = e.to_string();

        match e {
            S::Rejected(text) => Self::Invalid(text),
            S::Credentials(source) => Self::io("registry credentials", source),
            S::Spawn { program, source } => Self::io(program, source),
            S::Folder { path, source } => Self::io(path, source),
            S::Json(e) => Self::Json(e),
            S::Join(e) => Self::Join(e),
            S::Agent(e) => e,
            S::BadCredentials
            | S::NotAbsolute { .. }
            | S::LinkedBindSource { .. }
            | S::NotAFolder { .. }
            | S::NotManager
            | S::OutsideStack { .. } => Self::Invalid(text),
            S::NotDeployed { .. }
            | S::NodeNotFound { .. }
            | S::ServiceNotInSwarm
            | S::ObjectNotInSwarm { .. }
            | S::NotInStack { .. } => Self::NotFound(text),
            S::ComposeMissing => Self::Unsupported(text),
            S::LinkedEnvFile { .. }
            | S::TimedOut { .. }
            | S::Compose { .. }
            | S::ComposeTooOld { .. }
            | S::LinkedFolder { .. }
            | S::Walk { .. }
            | S::ResolvesOutside { .. }
            | S::DeployFailed { .. }
            | S::GlobalNotScalable
            | S::DuplicateService
            | S::ForeignService
            | S::BadServiceId
            | S::NotJson(_)
            | S::NoJoinToken { .. }
            | S::NoPreviousVersion { .. }
            | S::ForeignObject { .. } => Self::Failed(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::seen;

    fn io_err() -> io::Error {
        io::Error::from_raw_os_error(2)
    }

    /// Every variant reaches the control plane with the kind and text the
    /// agent reported before the feature had its own type.
    #[test]
    fn each_variant_keeps_its_kind_and_text() {
        let gone = io_err().to_string();
        let json = || serde_json::from_str::<u8>("x").unwrap_err();
        let bad_json = json().to_string();
        let s = String::from;
        let cases: Vec<(StacksError, &str, String)> = vec![
            (StacksError::Rejected(s("invalid project name")), "Invalid", s("invalid project name")),
            (StacksError::BadCredentials, "Invalid", s("invalid registry credentials")),
            (StacksError::Credentials(io_err()), "IoAt", format!("registry credentials: {gone}")),
            (
                StacksError::NotDeployed { file: s("/srv/s/compose.yaml") },
                "NotFound",
                s("this stack is not deployed on the node (/srv/s/compose.yaml is missing or not a regular file)"),
            ),
            (
                StacksError::LinkedEnvFile { file: s("/srv/s/.env") },
                "Failed",
                s("/srv/s/.env is a symbolic link; deploy the stack again"),
            ),
            (StacksError::TimedOut { command: s("compose") }, "Failed", s("docker compose timed out")),
            (StacksError::Spawn { program: s("docker"), source: io_err() }, "IoAt", format!("docker: {gone}")),
            (StacksError::Compose { reason: s("boom") }, "Failed", s("docker compose failed: boom")),
            (
                StacksError::ComposeMissing,
                "Unsupported",
                s("the Docker Compose plugin is not installed on this node; install Docker Engine from the App Store"),
            ),
            (
                StacksError::ComposeTooOld { version: s("2.29.7"), needed: (2, 33, 1) },
                "Failed",
                s("this node has Docker Compose 2.29.7; the cluster network needs 2.33.1 or newer. Update Docker on \
                   the node, or set `x-forge.mesh: false` on the stack"),
            ),
            (StacksError::Folder { path: s("/srv/s"), source: io_err() }, "IoAt", format!("/srv/s: {gone}")),
            (
                StacksError::LinkedFolder { dir: s("/srv/s") },
                "Failed",
                s("the stack folder /srv/s passes through a symlink"),
            ),
            (
                StacksError::NotAbsolute { path: s("a/../b") },
                "Invalid",
                s("a/../b: the path must be absolute without `..`"),
            ),
            (
                StacksError::Walk { at: s("/srv"), errno: rustix::io::Errno::ACCESS },
                "Failed",
                format!("/srv: {}", rustix::io::Errno::ACCESS),
            ),
            (
                StacksError::LinkedBindSource { path: s("/srv/a/b"), at: s("/srv/a") },
                "Invalid",
                s("/srv/a/b: /srv/a is a symbolic link; bind sources must be real folders"),
            ),
            (
                StacksError::NotAFolder { path: s("/srv/f/b"), at: s("/srv/f") },
                "Invalid",
                s("/srv/f/b: /srv/f is not a folder"),
            ),
            (
                StacksError::ResolvesOutside { path: s("/srv/l"), real: s("/etc"), reason: s("a system path") },
                "Failed",
                s("/srv/l resolves to /etc: a system path"),
            ),
            (
                StacksError::DeployFailed {
                    source: Box::new(StacksError::Compose { reason: s("unhealthy") }),
                    services: s("web: running unhealthy"),
                },
                "Failed",
                s("docker compose failed: unhealthy\nweb: running unhealthy"),
            ),
            (StacksError::NodeNotFound { node_id: s("n1") }, "NotFound", s("swarm node n1 not found")),
            (StacksError::ServiceNotInSwarm, "NotFound", s("the service is not in the swarm")),
            (StacksError::ObjectNotInSwarm { name: s("db-pw") }, "NotFound", s("db-pw does not exist in the swarm")),
            (
                StacksError::GlobalNotScalable,
                "Failed",
                s("a global service runs one task per node; it cannot be scaled"),
            ),
            (
                StacksError::DuplicateService,
                "Failed",
                s("more than one Swarm service carries this Forge id; remove the extra one"),
            ),
            (
                StacksError::ForeignService,
                "Failed",
                s("a Swarm service with this name exists but Forge did not make it for this service"),
            ),
            (StacksError::BadServiceId, "Failed", s("Docker did not report a valid service id")),
            (StacksError::NotJson(json()), "Failed", format!("Docker's answer is not JSON: {bad_json}")),
            (StacksError::NotManager, "Invalid", s("this node is not a swarm manager")),
            (StacksError::NoJoinToken { role: "Worker" }, "Failed", s("Docker reported no Worker join token")),
            (StacksError::NotInStack { service: s("web") }, "NotFound", s("service `web` is not in the stack")),
            (StacksError::OutsideStack { name: s("ns_web") }, "Invalid", s("`ns_web` is not a service of this stack")),
            (
                StacksError::NoPreviousVersion { service: s("web") },
                "Failed",
                s("`web` has no previous version to roll back to"),
            ),
            (
                StacksError::ForeignObject { kind: "secret", name: s("db-pw") },
                "Failed",
                s("secret `db-pw` was not made by Forge"),
            ),
            (StacksError::Json(json()), "Json", bad_json.clone()),
            (StacksError::Agent(AgentError::tool("Docker: conflict")), "Tool", s("Docker: conflict")),
            (StacksError::Agent(AgentError::not_found("no such image")), "NotFound", s("no such image")),
        ];

        for (e, kind, text) in cases {
            assert_eq!(e.to_string(), text);
            assert_eq!(seen(e), (kind, text));
        }
    }

    /// A panicked blocking task passes through as the agent's join error.
    #[tokio::test]
    async fn join_errors_pass_through() {
        let join = tokio::task::spawn_blocking(|| panic!("boom")).await.unwrap_err();
        let text = join.to_string();

        assert_eq!(seen(StacksError::from(join)), ("Join", text));
    }
}
