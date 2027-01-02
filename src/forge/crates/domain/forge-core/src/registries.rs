//! Container registries (D-158): where images are pulled from and pushed
//! to, with credentials sealed at rest. A registry serves the images whose
//! reference starts with its host; Docker Hub serves references without one.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::access::Principal;
use crate::clock::Timestamp;
use crate::error::{DomainError, DomainResult};
use crate::ids::{RegistryId, WorkspaceId};

/// Docker Hub's host in image references and credentials.
pub const DOCKER_HUB: &str = "docker.io";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistryKind {
    DockerHub,
    Ghcr,
    Gitlab,
    /// Amazon ECR: the password is a token that expires; refresh it in Forge.
    Ecr,
    Custom,
}

impl RegistryKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DockerHub => "docker_hub",
            Self::Ghcr => "ghcr",
            Self::Gitlab => "gitlab",
            Self::Ecr => "ecr",
            Self::Custom => "custom",
        }
    }
}

impl std::str::FromStr for RegistryKind {
    type Err = DomainError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "docker_hub" => Ok(Self::DockerHub),
            "ghcr" => Ok(Self::Ghcr),
            "gitlab" => Ok(Self::Gitlab),
            "ecr" => Ok(Self::Ecr),
            "custom" => Ok(Self::Custom),
            other => Err(DomainError::internal(format!("unknown registry kind {other:?}"))),
        }
    }
}

/// A registry of a workspace. The secret (password or token) is sealed and
/// never serialized.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registry {
    pub id: RegistryId,
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub kind: RegistryKind,
    /// `host[:port]`, lower case, e.g. `ghcr.io`, `registry.example.com:5000`.
    pub host: String,
    pub username: String,
    #[serde(skip)]
    pub secret_sealed: String,
    /// Images may be pushed to it (off by default).
    pub allow_push: bool,
    pub created_by: Principal,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// The outcome of the last sign-in check (`POST /registries/{id}/test`).
    #[serde(default)]
    pub last_status: Option<RegistryCheckStatus>,
    /// When that check ran.
    #[serde(default)]
    pub last_checked: Option<Timestamp>,
}

/// The outcome of signing in to a registry from the server. Stored and sent
/// as its snake_case name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistryCheckStatus {
    /// The registry accepted the stored credential.
    Ok,
    /// The registry refused the user name or the secret.
    Unauthorized,
    /// The registry could not be reached (DNS, TCP, TLS or a timeout).
    Unreachable,
    /// The registry answered in a way the check does not understand.
    Error,
}

impl RegistryCheckStatus {
    /// The stored and serialised name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Unauthorized => "unauthorized",
            Self::Unreachable => "unreachable",
            Self::Error => "error",
        }
    }
}

impl std::str::FromStr for RegistryCheckStatus {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "ok" => Ok(Self::Ok),
            "unauthorized" => Ok(Self::Unauthorized),
            "unreachable" => Ok(Self::Unreachable),
            "error" => Ok(Self::Error),
            other => Err(DomainError::internal(format!("unknown registry check status {other:?}"))),
        }
    }
}

/// What signing in to a registry from the server found. `message` never
/// carries the secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistryCheck {
    pub ok: bool,
    pub status: RegistryCheckStatus,
    pub message: String,
    pub checked_at: Timestamp,
}

/// Signs in to a registry with a user name and secret, as `docker login`
/// does, and reports whether the registry accepted them. The secret goes to
/// the registry (and its token service on the same host) only.
#[async_trait]
pub trait RegistryLogin: Send + Sync + std::fmt::Debug {
    /// The status and a short, secret-free message.
    async fn login(&self, host: &str, username: &str, secret: &str) -> (RegistryCheckStatus, String);
    /// Whether `login` may pull `image`: asks for its manifest, as the start
    /// of a pull does, and downloads nothing.
    async fn pull(&self, image: &str, login: &RegistryLoginSecret) -> PullCheck;
}

/// Whether a credential may pull an image. The texts never carry the secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullCheck {
    Allowed,
    /// The registry knows the credential and refuses this image: the answer.
    Refused(String),
    /// Nothing was found out: why, in a few words.
    Unknown(String),
}

/// The registry host of an image reference: the first path part when it
/// looks like a host (has a `.` or `:`, or is `localhost`), else Docker Hub.
#[must_use]
pub fn image_host(image: &str) -> String {
    match image.split_once('/') {
        Some((first, _)) if first.contains('.') || first.contains(':') || first == "localhost" => {
            let h = first.to_ascii_lowercase();
            if h == "index.docker.io" || h == "registry-1.docker.io" { DOCKER_HUB.into() } else { h }
        }
        _ => DOCKER_HUB.into(),
    }
}

/// A registry host as stored: `host[:port]`, lower case, no scheme or path.
pub fn normalize_host(host: &str) -> Result<String, DomainError> {
    let h = host.trim().trim_start_matches("https://").trim_end_matches('/').to_ascii_lowercase();
    let h = if h == "index.docker.io" || h == "registry-1.docker.io" { DOCKER_HUB.to_owned() } else { h };
    let (name, port) = h.split_once(':').map_or((h.as_str(), None), |(n, p)| (n, Some(p)));
    let name_ok = (1..=253).contains(&name.len())
        && name
            .split('.')
            .all(|l| (1..=63).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok_and(|n| n > 0));
    if name_ok && port_ok && !h.contains('/') {
        Ok(h)
    } else {
        Err(DomainError::Invalid("the registry host is `host[:port]`, e.g. ghcr.io".into()))
    }
}

/// `image` pinned to `digest` (`app:1.2@sha256:…`), so the node pulls
/// exactly what the check read even if the tag moves meanwhile. An image
/// already pinned, or a digest that is not `sha256:<64 hex>`, is left as is.
#[must_use]
pub fn pin_image(image: &str, digest: &str) -> String {
    let hex = digest.strip_prefix("sha256:").unwrap_or_default();
    let valid = hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());

    if image.is_empty() || image.contains('@') || !valid {
        return image.to_owned();
    }

    format!("{image}@{digest}")
}

#[async_trait]
pub trait RegistryRepository: Send + Sync + std::fmt::Debug {
    async fn list_registries(&self, ws: WorkspaceId) -> DomainResult<Vec<Registry>>;
    async fn get_registry(&self, id: RegistryId) -> DomainResult<Option<Registry>>;
    /// The workspace's registry for `host` (unique per workspace).
    async fn registry_by_host(&self, ws: WorkspaceId, host: &str) -> DomainResult<Option<Registry>>;
    /// `Conflict` when the workspace already has a registry for the host.
    async fn create_registry(&self, r: &Registry) -> DomainResult<()>;
    async fn update_registry(&self, r: &Registry) -> DomainResult<()>;
    async fn delete_registry(&self, id: RegistryId) -> DomainResult<()>;
    /// Records the outcome of a sign-in check; `NotFound` when the registry
    /// is gone.
    async fn record_registry_check(
        &self,
        id: RegistryId,
        status: RegistryCheckStatus,
        at: Timestamp,
    ) -> DomainResult<()>;
}

/// Registry access for features that run images (stacks, services): the
/// registry Forge holds for an image's host, and its credential as the
/// `X-Registry-Auth` value a node passes to Docker (D-158).
#[async_trait]
pub trait RegistryAccess: Send + Sync + std::fmt::Debug {
    /// The registry of `image`'s host in workspace `ws`, if Forge holds one.
    async fn registry_for(&self, ws: WorkspaceId, image: &str) -> DomainResult<Option<Registry>>;
    /// The `X-Registry-Auth` value for `image` in `ws`, or `None` (public
    /// image, no registry in Forge). A credential: never logged.
    async fn auth_header(&self, ws: WorkspaceId, image: &str) -> DomainResult<Option<RegistryAuthHeader>>;
    /// The user name and secret of the registry serving `image` in `ws`, for
    /// the server's own registry calls.
    async fn login_for(&self, ws: WorkspaceId, image: &str) -> DomainResult<Option<RegistryLoginSecret>>;
}

/// A registry's user name and secret, opened for one request. Its `Debug`
/// hides the secret.
#[derive(Clone, PartialEq, Eq)]
pub struct RegistryLoginSecret {
    pub username: String,
    pub secret: String,
}

impl std::fmt::Debug for RegistryLoginSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RegistryLoginSecret(***)")
    }
}

/// An `X-Registry-Auth` value: base64 JSON holding a registry user name and
/// secret. Its `Debug` hides the value.
#[derive(Clone, PartialEq, Eq)]
pub struct RegistryAuthHeader(pub String);

impl std::fmt::Debug for RegistryAuthHeader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RegistryAuthHeader(***)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_add_the_digest_once() {
        let d = format!("sha256:{}", "a".repeat(64));
        assert_eq!(pin_image("ghcr.io/acme/api:1.2", &d), format!("ghcr.io/acme/api:1.2@{d}"));
        assert_eq!(pin_image(&format!("api@{d}"), &d), format!("api@{d}"), "already pinned");
        assert_eq!(pin_image("api:1", "sha256:nothex"), "api:1", "a bad digest is not used");
    }

    #[test]
    fn image_hosts() {
        assert_eq!(image_host("nginx:1.27"), DOCKER_HUB);
        assert_eq!(image_host("library/nginx"), DOCKER_HUB);
        assert_eq!(image_host("ghcr.io/acme/app:v1"), "ghcr.io");
        assert_eq!(image_host("Registry.Example.com:5000/team/app"), "registry.example.com:5000");
        assert_eq!(image_host("localhost/app"), "localhost");
        assert_eq!(image_host("index.docker.io/library/nginx"), DOCKER_HUB);
    }

    #[test]
    fn hosts_are_normalized() {
        assert_eq!(normalize_host("https://GHCR.io/").ok().as_deref(), Some("ghcr.io"));
        assert_eq!(normalize_host("registry.example.com:5000").ok().as_deref(), Some("registry.example.com:5000"));
        assert!(normalize_host("ghcr.io/acme").is_err());
        assert!(normalize_host("bad host").is_err());
        assert!(normalize_host("x:0").is_err());
    }
}
