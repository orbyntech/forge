//! The closed set of requests the helper accepts.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::ContainerOp;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum HelperRequest {
    RestartService {
        name: String,
    },
    ServiceStatus {
        name: String,
    },
    Package {
        package: String,
        version: String,
        action: String,
        #[serde(default)]
        params: BTreeMap<String, String>,
    },
    Container {
        container: ContainerOp,
    },
    App {
        action: String,
        spec: Box<forge_catalog::AppSpec>,
        #[serde(default)]
        tail: u32,
        #[serde(default)]
        cursor: String,
        /// `deploy` of a container: Docker's `X-Registry-Auth` for the
        /// image's private registry, from the signed command. Never logged
        /// (`Debug` prints `***`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        registry_auth: Option<forge_catalog::swarm::RegistryAuth>,
    },
    Site {
        action: String,
        spec: Box<forge_catalog::SiteSpec>,
    },
    Dns {
        dns: crate::fabric::sites::DnsOp,
    },
    Ingress {
        ingress: forge_catalog::ingress::IngressOp,
    },
    Fabric {
        fabric: forge_catalog::fabric::FabricOp,
    },
    /// File explorer operation (confined and policy-checked in `crate::files`).
    /// Install a new agent + helper (issue #4); see `self_update`.
    UpdateAgent {
        update: crate::updates::self_update::UpdateSpec,
    },
    /// The new agent reconnected: keep it (clears the rollback marker).
    ConfirmUpdate {},
    Files {
        files: forge_core::files::FileOp,
    },
    /// Compose stack (`crate::stacks::compose`; issue #7).
    Stack {
        stack: forge_catalog::stacks::StackOp,
    },
    /// dockerd's TCP listener with mutual TLS (`crate::docker_tls`, D-125).
    DockerTls {
        docker_tls: forge_catalog::docker_tls::DockerTlsOp,
    },
    /// Docker Swarm membership and nodes (`crate::stacks::swarm`, D-154).
    Swarm {
        swarm: forge_catalog::swarm::SwarmOp,
    },
    /// Docker images, volumes and networks (`crate::apps::docker_ops`, D-157).
    Docker {
        docker: forge_catalog::docker_ops::DockerOp,
    },
    /// Accounts a terminal can log in as (`crate::terminal_accounts`).
    /// Read-only, so the agent may ask without a signed command.
    LoginAccounts {},
    /// Which of those accounts are root in practice
    /// (`crate::privileged_accounts`). Read-only, so the agent may ask
    /// without a signed command.
    PrivilegedAccounts {},
    /// Which accounts can log in without Forge (`crate::direct_logins`): a
    /// number of keys and whether a password works. Read-only, so the agent
    /// may ask without a signed command.
    DirectLogins {},
    /// Whether a Forge app container runs, for its default health check
    /// (D-085). Read-only and limited to `forge-app-*` names, returning only
    /// `{id, running, status, health}`, so the agent may ask without a signed
    /// command (D-068).
    ContainerState {
        name: String,
    },
    /// The command checks of an app as Forge signed them (the app command
    /// `health`, D-111). Only ever derived from a signed command: the helper
    /// keeps them in its root-only folder.
    HealthPolicy {
        health: Box<forge_catalog::health::ApplySpec>,
        /// When Forge issued the signed command (epoch ms), filled in by
        /// the helper from the verified command, never by the agent: an
        /// older command than the one the helper holds is refused.
        #[serde(default)]
        issued_at_ms: i64,
    },
    /// Run one command check the helper holds, by reference (D-111). The
    /// agent asks on its own, at the check's period, so this is allowed
    /// without a signed command: it names a check, never a command.
    HealthCheck {
        check: crate::health::exec::CheckRef,
    },
    /// Logs and samples of every Docker container (`crate::telemetry::container_telemetry`).
    /// Read-only and limited to collection on/off, the exclude list and the
    /// acknowledgement of a batch, so the agent may ask without a signed
    /// command: what it reads goes to Forge through the agent anyway.
    ContainerTelemetry {
        telemetry: crate::telemetry::container_telemetry::TelemetryRequest,
    },
    /// The node's compose containers by stack (`crate::stacks::compose::states`):
    /// read-only, and Forge learns the same rows from every deploy, so the
    /// agent may ask without a signed command.
    StackStates {},
    /// What went through this edge in the last minute
    /// (`crate::fabric::traffic`): sums from the one log Forge's endpoints
    /// write, which the agent cannot read. Read-only and without arguments,
    /// so the agent may ask without a signed command.
    EdgeTraffic {},
    /// The node's native service containers (`crate::apps::app_states`):
    /// read-only, so the agent may ask without a signed command (D-177).
    AppStates {},
    /// Containers that ended by themselves after `after_ms` (D-324):
    /// read-only, so the agent may ask without a signed command.
    ContainerExits {
        after_ms: i64,
    },
    /// The commands of terminals Forge opened (D-325), after `after` of
    /// recorder run `run`: read-only and masked, and the agent only carries
    /// them to Forge, so it may ask without a signed command.
    SessionCommands {
        run: String,
        after: u64,
    },
    /// What this helper can do, for the agent's facts: `container_exec`
    /// is true only when the helper verifies commands with a pin (D-114).
    /// Read-only, so the agent may ask without a signed command.
    Capabilities {},
    /// Pin the control-plane keys Forge announced (D-167): base64url of a
    /// `SignedServerKeys`. The helper checks Forge's signature with its own
    /// pin before it writes the root-owned pin file, so the agent cannot
    /// pin a key of its choosing.
    ServerPins {
        keys: String,
    },
    /// Create or keep a terminal account (D-078).
    TerminalAccount {
        name: String,
        sudo: bool,
    },
    /// End a process (tree) or change its priority (D-080).
    Process {
        process: crate::telemetry::processes::ProcessOp,
    },
    /// The fleet's names in the hosts file (D-084).
    Names {
        suffix: String,
        entries: Vec<forge_catalog::names::NameEntry>,
        containers: bool,
        /// The cluster's record set for forge-dns (`names.json`); `None`
        /// outside a fabric and from older servers.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        records: Option<Box<forge_catalog::names::Records>>,
    },
    /// A command exactly as Forge signed it (base64url of the protobuf
    /// `SignedCommand`). The helper verifies the signature with the key it
    /// pinned itself and derives the request from the command with
    /// [`HelperRequest::from_command`], so the agent cannot choose what runs
    /// as root (D-068).
    Signed {
        command: String,
    },
    /// A container shell (D-114). Never parsed from a request line: only
    /// derived from a signed `ContainerExecOpen` (an unpinned helper takes
    /// it only in the signed form the agent verified). The helper answers
    /// one line, then the connection carries `exec_frame` frames.
    #[serde(skip)]
    ContainerExec {
        exec: crate::container_exec::ExecSpec,
    },
}
