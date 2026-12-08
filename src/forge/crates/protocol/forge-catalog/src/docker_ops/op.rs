//! The Docker operations a node runs ([`DockerOp`]) and their network drivers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::*;

/// Networks Docker or Forge rely on.
pub(super) const PROTECTED_NETWORKS: &[&str] = &["bridge", "host", "none", "ingress", "docker_gwbridge"];
pub(super) const MAX_LABELS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkDriver {
    Bridge,
    Overlay,
}

impl NetworkDriver {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bridge => "bridge",
            Self::Overlay => "overlay",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum DockerOp {
    /// Disk use of images, containers, volumes and build cache.
    DiskUsage {},
    Images {},
    ImageInspect {
        id: String,
    },
    /// Image history (layers).
    ImageHistory {
        id: String,
    },
    ImageRemove {
        id: String,
        #[serde(default)]
        force: bool,
    },
    /// Removes unused images; `all: false` removes dangling ones only.
    ImagePrune {
        #[serde(default)]
        all: bool,
    },
    ImageTag {
        id: String,
        repo: String,
        tag: String,
    },
    /// Pulls `image`; `registry_auth` is Docker's `X-Registry-Auth` value
    /// (secret: never logged or returned).
    ImagePull {
        image: String,
        #[serde(default)]
        registry_auth: Option<String>,
    },
    ImagePush {
        image: String,
        #[serde(default)]
        registry_auth: Option<String>,
    },
    Volumes {},
    VolumeInspect {
        name: String,
    },
    VolumeCreate {
        name: String,
        #[serde(default)]
        labels: BTreeMap<String, String>,
        /// A network share mounted by the local driver (D-171). The only
        /// driver options accepted, built from checked fields.
        #[serde(default)]
        remote: Option<VolumeRemote>,
    },
    VolumeRemove {
        name: String,
        #[serde(default)]
        force: bool,
    },
    VolumePrune {},
    Networks {},
    NetworkInspect {
        id: String,
    },
    NetworkCreate {
        name: String,
        driver: NetworkDriver,
        /// CIDR, e.g. `10.30.0.0/24`; `None`: Docker chooses.
        #[serde(default)]
        subnet: Option<String>,
        #[serde(default)]
        gateway: Option<String>,
        /// No outside connectivity.
        #[serde(default)]
        internal: bool,
        /// Overlay only: standalone containers may join.
        #[serde(default)]
        attachable: bool,
        #[serde(default)]
        labels: BTreeMap<String, String>,
    },
    NetworkRemove {
        id: String,
    },
    NetworkConnect {
        network: String,
        container: String,
    },
    NetworkDisconnect {
        network: String,
        container: String,
        #[serde(default)]
        force: bool,
    },
    NetworkPrune {},
    /// Docker events of the last `since_secs` seconds (at most 1000).
    Events {
        #[serde(default = "five_minutes")]
        since_secs: u32,
    },
}

const fn five_minutes() -> u32 {
    300
}

impl std::fmt::Debug for DockerOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Registry credentials never print.
        match self {
            Self::ImagePull { image, registry_auth } | Self::ImagePush { image, registry_auth } => f
                .debug_struct(self.name())
                .field("image", image)
                .field("registry_auth", &registry_auth.as_ref().map(|_| "***"))
                .finish(),
            other => f.write_str(other.name()),
        }
    }
}
