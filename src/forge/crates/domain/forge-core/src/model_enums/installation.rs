//! An installation's status.

use serde::{Deserialize, Serialize};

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

/// How an installation takes package updates. Stored and sent as its name. A
/// stored name this version does not know (written by another version) is
/// kept as [`UpdatePolicy::Other`] and written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum UpdatePolicy {
    /// Report new versions only (the default).
    Notify,
    /// Install patch releases on its own.
    AutoPatch,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl UpdatePolicy {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Notify => "notify",
            Self::AutoPatch => "auto_patch",
            Self::Other(name) => name,
        }
    }

    /// The status for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "notify" => Self::Notify,
            "auto_patch" => Self::AutoPatch,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for UpdatePolicy {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<UpdatePolicy> for String {
    fn from(status: UpdatePolicy) -> Self {
        status.as_str().to_owned()
    }
}

impl std::fmt::Display for UpdatePolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
