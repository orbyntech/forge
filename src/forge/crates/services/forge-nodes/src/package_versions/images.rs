//! The versions of a container service's image: its tags, for the image
//! field of a service. Read from the registry when somebody asks and the
//! stored copy is older than a day.

use std::sync::Arc;
use std::time::Duration;

use forge_catalog::tag_versions::{TagFilter, TagVersion, exact_versions};
use forge_core::package_versions::{ImageTagSource, ImageTags, ListState, PackageVersionRepository};
use forge_core::registries::RegistryAccess;
use forge_core::{Clock, DomainError, DomainResult, Timestamp, WorkspaceId};
use serde::Serialize;

use super::list::STALE_AFTER_MS;

const COOLDOWN: Duration = Duration::from_secs(5 * 60);
const DAILY: Duration = Duration::from_secs(20 * 3600);

/// One version of an image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageVersion {
    /// The tag.
    pub version: String,
    pub line: String,
    pub latest: bool,
    pub prerelease: bool,
    pub released_at: Option<String>,
}

/// The versions of one image in one flavour.
#[derive(Debug, Clone, Serialize)]
pub struct ImageVersionList {
    /// The image without its tag.
    pub image: String,
    /// The tag the request named.
    pub tag: Option<String>,
    pub checked_at: Option<Timestamp>,
    pub stale: bool,
    pub error: Option<String>,
    /// The flavours it comes in (`alpine`; empty: the plain image).
    pub variants: Vec<String>,
    /// The flavour listed.
    pub variant: String,
    pub total: usize,
    pub versions: Vec<ImageVersion>,
}

/// What to list of an image.
#[derive(Debug, Clone, Default)]
pub struct ImageFilter {
    pub search: String,
    /// `None`: the flavour of the image's own tag.
    pub variant: Option<String>,
    pub prereleases: bool,
    /// Read the registry again, unless it was read moments ago.
    pub refresh: bool,
    pub offset: usize,
    pub limit: usize,
}

/// The image versions use case, over the ports it needs.
#[derive(Debug, Clone)]
pub struct ImageVersions {
    pub versions: Arc<dyn PackageVersionRepository>,
    pub registry: Arc<dyn ImageTagSource>,
    pub logins: Arc<dyn RegistryAccess>,
    pub clock: Arc<dyn Clock>,
}

/// `ghcr.io/acme/api:1.2` → the repository and its tag; a digest is dropped.
fn split(image: &str) -> (&str, Option<&str>) {
    let name = image.split('@').next().unwrap_or(image);

    match name.rsplit_once(':') {
        Some((repo, tag)) if !tag.contains('/') => (repo, Some(tag)),
        _ => (name, None),
    }
}

impl ImageVersions {
    /// The versions of `image` as workspace `ws` may see them.
    pub async fn list(&self, ws: WorkspaceId, image: &str, filter: &ImageFilter) -> DomainResult<ImageVersionList> {
        let (repo, tag) = split(image.trim());
        let known = self.logins.registry_for(ws, repo).await?.is_some();
        self.registry.check(repo, known)?;

        // Tags read with a workspace's credential belong to that workspace.
        let key = if known { format!("{ws}|{repo}") } else { repo.to_owned() };
        let stored = self.versions.image_tags(&key).await?;
        let now = self.clock.now();
        let age = if filter.refresh { COOLDOWN } else { DAILY };
        let recent = |s: &ListState| {
            // A failed read is tried again after the cooldown, not next day.
            let age = if s.error.is_some() { COOLDOWN } else { age };
            s.attempted_at.is_some_and(|t| t > now.minus(age))
        };

        let tags = match stored {
            Some(t) if recent(&t.state) => t,
            old => self.read(ws, repo, key, old, now).await?,
        };

        Ok(build(repo, tag, &tags, filter, now))
    }

    async fn read(
        &self,
        ws: WorkspaceId,
        repo: &str,
        key: String,
        old: Option<ImageTags>,
        now: Timestamp,
    ) -> DomainResult<ImageTags> {
        let login = self.logins.login_for(ws, repo).await?;

        let read = match self.registry.tags(repo, login.as_ref()).await {
            Ok(tags) => ImageTags { image: key, tags, state: ListState::good(now) },
            Err(e) => {
                let (tags, state) = old.map_or_else(|| (Vec::new(), ListState::default()), |o| (o.tags, o.state));

                ImageTags { image: key, tags, state: state.failed(now, reason(&e)) }
            }
        };

        self.versions.put_image_tags(&read).await?;

        Ok(read)
    }
}

/// A registry failure as people read it, without the error's kind.
pub(super) fn reason(e: &DomainError) -> String {
    match e {
        DomainError::Internal(m) | DomainError::Invalid(m) => m.clone(),
        e => e.to_string(),
    }
}

fn build(repo: &str, tag: Option<&str>, tags: &ImageTags, filter: &ImageFilter, now: Timestamp) -> ImageVersionList {
    let own = tag.and_then(|t| TagVersion::parse(t).map(|v| v.variant).or_else(|| flavour_of(t)));

    // No flavour named: the plain image.
    let variant = filter.variant.as_deref().or(own.as_deref()).unwrap_or("").to_owned();
    let every =
        exact_versions(tags.tags.iter().map(|t| t.name.as_str()), TagFilter { prereleases: true, variant: None });
    let mut variants: Vec<String> = every.iter().map(|v| v.variant.clone()).collect();
    variants.sort_unstable();
    variants.dedup();

    let search = filter.search.trim().to_ascii_lowercase();
    let newest = every.iter().find(|v| v.variant == variant && !v.prerelease).map(|v| v.tag.clone());
    let matching: Vec<&TagVersion> = every
        .iter()
        .filter(|v| v.variant == variant && (filter.prereleases || !v.prerelease))
        .filter(|v| search.is_empty() || v.tag.to_ascii_lowercase().contains(&search))
        .collect();
    let versions = matching.iter().skip(filter.offset).take(filter.limit).map(|v| ImageVersion {
        line: v.numbers.first().map_or_else(String::new, u64::to_string),
        latest: newest.as_deref() == Some(&v.tag),
        prerelease: v.prerelease,
        released_at: tags.tags.iter().find(|t| t.name == v.tag).and_then(|t| t.published_at.clone()),
        version: v.tag.clone(),
    });

    ImageVersionList {
        image: repo.to_owned(),
        tag: tag.map(str::to_owned),
        checked_at: tags.state.checked_at,
        stale: tags.state.checked_at.is_some_and(|t| now.0 - t.0 > STALE_AFTER_MS)
            || (tags.state.checked_at.is_some() && tags.state.error.is_some()),
        error: tags.state.error.clone(),
        variants,
        variant,
        total: matching.len(),
        versions: versions.collect(),
    }
}

/// The flavour of a moving tag: `alpine` and `latest-alpine` are `alpine`.
fn flavour_of(tag: &str) -> Option<String> {
    let rest = tag.strip_prefix("latest").unwrap_or(tag).trim_start_matches('-');

    TagVersion::parse(&format!("1-{rest}")).map(|v| v.variant)
}

#[cfg(test)]
mod tests {
    use forge_core::package_versions::ImageTag;

    use super::*;

    fn list(image: &str, filter: ImageFilter) -> ImageVersionList {
        let names = ["latest", "17", "17.10", "17.9", "17.10-alpine3.22", "17.10-alpine3.21", "18.1", "19beta1"];
        let tags = names.map(|n| ImageTag { name: n.into(), digest: None, published_at: None }).to_vec();
        let (repo, tag) = split(image);
        let stored = ImageTags { image: repo.into(), tags, state: ListState::good(Timestamp(1)) };

        build(repo, tag, &stored, &ImageFilter { limit: 50, ..filter }, Timestamp(2))
    }

    fn tags(l: &ImageVersionList) -> Vec<&str> {
        l.versions.iter().map(|v| v.version.as_str()).collect()
    }

    #[test]
    fn the_list_keeps_the_flavour_of_the_tag() {
        let l = list("postgres:17-alpine", ImageFilter::default());
        assert_eq!((l.image.as_str(), l.tag.as_deref(), l.variant.as_str()), ("postgres", Some("17-alpine"), "alpine"));
        assert_eq!(tags(&l), ["17.10-alpine3.22", "17.10-alpine3.21"]);
        assert_eq!(l.variants, ["", "alpine"]);

        assert_eq!(list("postgres:latest", ImageFilter::default()).variant, "");
        assert_eq!(list("postgres:alpine", ImageFilter::default()).variant, "alpine");
        let plain = list("postgres", ImageFilter { search: "17.".into(), ..ImageFilter::default() });
        assert_eq!(tags(&plain), ["17.10", "17.9"]);
    }

    #[test]
    fn a_port_is_not_a_tag() {
        assert_eq!(split("registry.example.test:5000/app"), ("registry.example.test:5000/app", None));
        assert_eq!(
            split("registry.example.test:5000/app:1.2@sha256:ab"),
            ("registry.example.test:5000/app", Some("1.2"))
        );
    }
}
