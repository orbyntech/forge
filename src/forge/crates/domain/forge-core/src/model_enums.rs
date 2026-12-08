//! Typed names stored and sent as strings: each keeps its stored and
//! serialised name, pinned by a test.

use serde::{Deserialize, Serialize};

/// What a service's instance on a node is for. Stored and sent as
/// `active` or `standby`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstanceRole {
    /// Runs the service.
    Active,
    /// Kept ready on another node; its ports are not reserved.
    Standby,
}

impl InstanceRole {
    /// The stored and serialised name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Standby => "standby",
        }
    }
}

impl std::str::FromStr for InstanceRole {
    type Err = crate::DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "active" => Ok(Self::Active),
            "standby" => Ok(Self::Standby),
            other => Err(crate::DomainError::internal(format!("unknown instance role {other:?}"))),
        }
    }
}

/// Where a service instance stands. Stored and sent as its snake_case
/// name. A stored name this version does not know (written by another
/// version) is kept as [`InstanceStatus::Other`] and written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum InstanceStatus {
    /// Placed, not deployed yet.
    Pending,
    /// A deploy job runs.
    Deploying,
    /// A remove job runs.
    Removing,
    /// A start job runs.
    Starting,
    /// A stop job runs.
    Stopping,
    /// A restart job runs.
    Restarting,
    /// Deployed and as recorded.
    Deployed,
    /// The last deploy failed, or the reconciler gave up.
    Failed,
    /// Its container runs another release than the last deploy.
    Drifted,
    /// Its node is lost (offline past the grace period, or drained).
    Stranded,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl InstanceStatus {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Pending => "pending",
            Self::Deploying => "deploying",
            Self::Removing => "removing",
            Self::Starting => "starting",
            Self::Stopping => "stopping",
            Self::Restarting => "restarting",
            Self::Deployed => "deployed",
            Self::Failed => "failed",
            Self::Drifted => "drifted",
            Self::Stranded => "stranded",
            Self::Other(name) => name,
        }
    }

    /// The status for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "pending" => Self::Pending,
            "deploying" => Self::Deploying,
            "removing" => Self::Removing,
            "starting" => Self::Starting,
            "stopping" => Self::Stopping,
            "restarting" => Self::Restarting,
            "deployed" => Self::Deployed,
            "failed" => Self::Failed,
            "drifted" => Self::Drifted,
            "stranded" => Self::Stranded,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for InstanceStatus {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<InstanceStatus> for String {
    fn from(status: InstanceStatus) -> Self {
        status.as_str().to_owned()
    }
}

impl std::fmt::Display for InstanceStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where a package installation stands. Stored and sent as its name. A
/// stored name this version does not know (written by another version) is
/// kept as [`InstallationStatus::Other`] and written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum InstallationStatus {
    /// Recorded, no job has run yet.
    Pending,
    /// An install job runs.
    Installing,
    /// An uninstall job runs.
    Removing,
    /// A start job runs.
    Starting,
    /// A stop job runs.
    Stopping,
    /// A restart job runs.
    Restarting,
    /// An upgrade job runs.
    Updating,
    /// A status check runs.
    Checking,
    /// Installed on the node.
    Installed,
    /// The last job failed.
    Failed,
    /// The node reports the package is not installed.
    Missing,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl InstallationStatus {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Pending => "pending",
            Self::Installing => "installing",
            Self::Removing => "removing",
            Self::Starting => "starting",
            Self::Stopping => "stopping",
            Self::Restarting => "restarting",
            Self::Updating => "updating",
            Self::Checking => "checking",
            Self::Installed => "installed",
            Self::Failed => "failed",
            Self::Missing => "missing",
            Self::Other(name) => name,
        }
    }

    /// The status for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "pending" => Self::Pending,
            "installing" => Self::Installing,
            "removing" => Self::Removing,
            "starting" => Self::Starting,
            "stopping" => Self::Stopping,
            "restarting" => Self::Restarting,
            "updating" => Self::Updating,
            "checking" => Self::Checking,
            "installed" => Self::Installed,
            "failed" => Self::Failed,
            "missing" => Self::Missing,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for InstallationStatus {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<InstallationStatus> for String {
    fn from(status: InstallationStatus) -> Self {
        status.as_str().to_owned()
    }
}

impl std::fmt::Display for InstallationStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where an approval stands. Stored and sent as its name. A
/// stored name this version does not know (written by another version) is
/// kept as [`ApprovalStatus::Other`] and written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum ApprovalStatus {
    /// Waiting for the person to decide.
    Pending,
    /// Approved; the request runs.
    Approved,
    /// Approved and run.
    Executed,
    /// Approved, but the request failed.
    Failed,
    /// Denied by the person.
    Denied,
    /// Not decided in time.
    Expired,
    /// Its connection went away while it was pending.
    Cancelled,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl ApprovalStatus {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Executed => "executed",
            Self::Failed => "failed",
            Self::Denied => "denied",
            Self::Expired => "expired",
            Self::Cancelled => "cancelled",
            Self::Other(name) => name,
        }
    }

    /// The status for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "pending" => Self::Pending,
            "approved" => Self::Approved,
            "executed" => Self::Executed,
            "failed" => Self::Failed,
            "denied" => Self::Denied,
            "expired" => Self::Expired,
            "cancelled" => Self::Cancelled,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for ApprovalStatus {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<ApprovalStatus> for String {
    fn from(status: ApprovalStatus) -> Self {
        status.as_str().to_owned()
    }
}

impl std::fmt::Display for ApprovalStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where a job step stands. Stored and sent as its name. A
/// stored name this version does not know (written by another version) is
/// kept as [`JobStepStatus::Other`] and written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum JobStepStatus {
    /// The step runs.
    Running,
    /// The step finished.
    Succeeded,
    /// The step failed and the job stopped.
    Failed,
    /// The step failed and the job runs it again later.
    Retrying,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl JobStepStatus {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Retrying => "retrying",
            Self::Other(name) => name,
        }
    }

    /// The status for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "running" => Self::Running,
            "succeeded" => Self::Succeeded,
            "failed" => Self::Failed,
            "retrying" => Self::Retrying,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for JobStepStatus {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<JobStepStatus> for String {
    fn from(status: JobStepStatus) -> Self {
        status.as_str().to_owned()
    }
}

impl std::fmt::Display for JobStepStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How a service runs on its node. Stored and sent as `systemd` or
/// `container`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Runtime {
    /// A native service: a systemd unit (or Forge's supervisor / a Windows service where there is no systemd).
    Systemd,
    Container,
}

impl Runtime {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Systemd => "systemd",
            Self::Container => "container",
        }
    }

    /// Parses the runtime name a service row stores (`systemd`, `container`).
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "systemd" => Some(Self::Systemd),
            "container" => Some(Self::Container),
            _ => None,
        }
    }

    /// A service instance's reported state in this runtime's own words:
    /// Docker's (`running`, `exited`, ...) for a container, systemd's
    /// (`active`, `inactive`, ...) for a native service. Older agents report a
    /// running container as `active`; every writer of an instance state goes
    /// through this so one service never shows both words.
    pub fn instance_state(self, reported: &str) -> String {
        let word = match (self, reported) {
            (Self::Container, "active") => "running",
            (Self::Container, "inactive") => "exited",
            (Self::Systemd, "running") => "active",
            _ => reported,
        };

        word.to_owned()
    }
}

/// The stored runtime name of a service that is one part of a compose
/// stack.
pub const COMPOSE_SERVICE_RUNTIME: &str = "compose-service";

/// A service's runtime as stored: a [`Runtime`], a part of a compose stack,
/// or a name this version does not know (written by another version, or the
/// empty placeholder of a service not configured yet), kept as
/// [`ServiceRuntime::Other`] and written back unchanged. Stored and sent as
/// the name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum ServiceRuntime {
    /// A runtime this version knows.
    Known(Runtime),
    /// One part of a compose stack (`compose-service`).
    ComposeService,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl ServiceRuntime {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Known(runtime) => runtime.as_str(),
            Self::ComposeService => COMPOSE_SERVICE_RUNTIME,
            Self::Other(name) => name,
        }
    }

    /// The runtime for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match Runtime::parse(name) {
            Some(runtime) => Self::Known(runtime),
            None if name == COMPOSE_SERVICE_RUNTIME => Self::ComposeService,
            None => Self::Other(name.to_owned()),
        }
    }

    /// The runtime, when this version knows it.
    #[must_use]
    pub fn known(&self) -> Option<Runtime> {
        match self {
            Self::Known(runtime) => Some(*runtime),
            Self::ComposeService | Self::Other(_) => None,
        }
    }
}

impl From<Runtime> for ServiceRuntime {
    fn from(runtime: Runtime) -> Self {
        Self::Known(runtime)
    }
}

impl PartialEq<Runtime> for ServiceRuntime {
    fn eq(&self, other: &Runtime) -> bool {
        self.known() == Some(*other)
    }
}

impl From<String> for ServiceRuntime {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<ServiceRuntime> for String {
    fn from(runtime: ServiceRuntime) -> Self {
        runtime.as_str().to_owned()
    }
}

impl std::fmt::Display for ServiceRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests;
