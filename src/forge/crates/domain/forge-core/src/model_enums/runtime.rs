//! How a service runs.

use serde::{Deserialize, Serialize};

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
