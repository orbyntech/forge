//! Limits, labels and the policy report types.

use serde::{Deserialize, Serialize};

/// Largest compose document accepted (bytes of YAML or JSON).
pub const MAX_COMPOSE_BYTES: usize = 512 * 1024;
/// Most services in one stack.
pub const MAX_SERVICES: usize = 100;
/// Largest `.env` file.
pub const MAX_ENV_BYTES: usize = 64 * 1024;
/// Where stacks live on a node: `<STACKS_DIR>/<environment>/<stack>/`.
pub const STACKS_DIR: &str = "/opt/forge/stacks";
/// Runtime of the services Forge registers for stack services.
pub const STACK_RUNTIME: &str = forge_core::model::COMPOSE_SERVICE_RUNTIME;
/// Label set on every service Forge deploys: `<environment>/<stack>`.
pub const STACK_LABEL: &str = "forge.stack";

/// Host paths a bind mount may never reach, even for privileged stacks
/// (only the Docker socket is allowed with `stack.privileged`).
pub(crate) const DOCKER_SOCKETS: &[&str] =
    &["/var/run/docker.sock", "/run/docker.sock", "/run/containerd/containerd.sock"];
/// Host paths that make a bind mount privileged even inside an approved root.
pub(crate) const SENSITIVE: &[&str] = &[
    "/",
    "/etc",
    "/root",
    "/boot",
    "/proc",
    "/sys",
    "/dev",
    "/run",
    "/var/run",
    "/var/lib/docker",
    "/var/lib/containerd",
    "/var/lib/forge-agent",
    "/etc/forge",
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/lib64",
];

/// What the checker allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    /// The caller holds `stack.privileged` (MFA): privileged settings pass.
    #[serde(default)]
    pub allow_privileged: bool,
    /// Absolute host directories bind mounts may use (approved file roots).
    #[serde(default)]
    pub bind_roots: Vec<String>,
    /// The stack's own directory on the node (relative binds land here).
    pub stack_dir: String,
}

/// How bad a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Never allowed (`build:`, `extends`, `include`, paths escaping the stack).
    Blocked,
    /// Allowed only with `stack.privileged`.
    Privileged,
    /// For information (for example a port moved to an internal address).
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// Service name, or empty for the top level.
    pub service: String,
    pub severity: Severity,
    pub message: String,
}

/// The result of [`check`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub findings: Vec<Finding>,
    /// Some finding is `Privileged` (needs `stack.privileged`).
    pub privileged: bool,
}

impl Report {
    /// Findings that stop a deployment under `policy`.
    #[must_use]
    pub fn blocking(&self, allow_privileged: bool) -> Vec<&Finding> {
        self.findings
            .iter()
            .filter(|f| match f.severity {
                Severity::Blocked => true,
                Severity::Privileged => !allow_privileged,
                Severity::Info => false,
            })
            .collect()
    }

    /// `Err` with every blocking reason, one per line.
    pub fn ensure(&self, allow_privileged: bool) -> Result<(), String> {
        let b = self.blocking(allow_privileged);
        if b.is_empty() {
            return Ok(());
        }

        Err(b.iter().map(|f| describe(f)).collect::<Vec<_>>().join("\n"))
    }

    /// Adds a finding; a `Privileged` one marks the report privileged.
    pub fn push(&mut self, service: &str, severity: Severity, message: impl Into<String>) {
        if severity == Severity::Privileged {
            self.privileged = true;
        }

        self.findings.push(Finding { service: service.to_owned(), severity, message: message.into() });
    }
}

pub(crate) fn describe(f: &Finding) -> String {
    let what = match f.severity {
        Severity::Blocked => "not allowed",
        Severity::Privileged => "needs stack.privileged",
        Severity::Info => "note",
    };

    if f.service.is_empty() {
        format!("{what}: {}", f.message)
    } else {
        format!("{}: {what}: {}", f.service, f.message)
    }
}
