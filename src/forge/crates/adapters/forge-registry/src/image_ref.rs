//! Image references and the registries the server may ask.

use forge_core::registries::{DOCKER_HUB, image_host};

/// Registries the server may ask without a stored credential.
const PUBLIC_REGISTRIES: [&str; 4] = [DOCKER_HUB, "ghcr.io", "quay.io", "mcr.microsoft.com"];

/// Whether the server may ask `r`'s registry: a public one, or one stored
/// in Forge (`registry_known`).
pub fn registry_allowed(r: &ImageRef, registry_known: bool) -> Result<(), String> {
    if !registry_known && !PUBLIC_REGISTRIES.contains(&r.host.as_str()) {
        return Err(format!(
            "Forge asks only Docker Hub, ghcr.io, quay.io, mcr.microsoft.com and registries stored in Forge; add {} under Registries first",
            r.host
        ));
    }

    Ok(())
}

/// An image reference split for the registry API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRef {
    /// `docker.io`, `ghcr.io`, `registry:5000`.
    pub host: String,
    /// `library/nginx`, `acme/api`.
    pub repo: String,
    pub tag: String,
}

impl ImageRef {
    pub fn parse(image: &str) -> Result<Self, String> {
        if image.contains('@') {
            return Err("the image is pinned to a digest; watch a tag such as :latest".into());
        }

        let host = image_host(image);

        let rest = match image.split_once('/') {
            Some((first, r)) if first.contains('.') || first.contains(':') || first == "localhost" => r,
            _ => image,
        };

        let (repo, tag) = match rest.rsplit_once(':') {
            Some((r, t)) if !t.contains('/') => (r, t),
            _ => (rest, "latest"),
        };

        let repo = if host == DOCKER_HUB && !repo.contains('/') { format!("library/{repo}") } else { repo.to_owned() };

        if repo.is_empty() || !forge_core::webhooks::tag_ok(tag) {
            return Err(format!("`{image}` is not an image reference with a tag"));
        }

        Ok(Self { host, repo, tag: tag.to_owned() })
    }

    /// The registry's API base: Docker Hub answers on `registry-1.docker.io`.
    pub(crate) fn base(&self) -> String {
        let host = if self.host == DOCKER_HUB { "registry-1.docker.io" } else { &self.host };

        format!("https://{host}/v2/{}", self.repo)
    }
}
