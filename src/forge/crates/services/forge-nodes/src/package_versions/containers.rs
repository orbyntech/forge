//! Container packages: the versions of an image, and which one a container
//! runs when its tag moves (`latest`, `2022-latest`).

use forge_catalog::Package;
use forge_catalog::tag_versions::{TagFilter, TagVersion, exact_versions, newest_after};
use forge_catalog::versions::{NodeVersions, numbers};
use forge_core::package_versions::ImageTag;

/// The versions of `pkg`'s image on `channel`, newest first.
#[must_use]
pub fn channel_versions(pkg: &Package, channel: &str, tags: &[ImageTag], prereleases: bool) -> Vec<TagVersion> {
    let filter = TagFilter { prereleases, variant: Some(pkg.image_variant) };
    let mut all = exact_versions(tags.iter().map(|t| t.name.as_str()), filter);

    if !numbers(channel).is_empty() {
        all.retain(|t| t.is_of_line(channel));
    }

    all
}

/// The exact tag a container runs: its own tag, or for a tag that moves the
/// version with the same digest, or the one its image's label names.
#[must_use]
pub fn exact_tag(pkg: &Package, nv: &NodeVersions, tags: &[ImageTag]) -> Option<TagVersion> {
    if let Some(t) =
        TagVersion::parse(&nv.installed).filter(|t| !nv.installed.ends_with("-latest") && !t.tag.is_empty())
    {
        return Some(t);
    }

    let all = exact_versions(
        tags.iter().map(|t| t.name.as_str()),
        TagFilter { prereleases: true, variant: Some(pkg.image_variant) },
    );
    let same_digest = |t: &TagVersion| {
        !nv.digest.is_empty() && tags.iter().any(|x| x.name == t.tag && x.digest.as_deref() == Some(&nv.digest))
    };

    all.iter().find(|t| same_digest(t)).or_else(|| all.iter().find(|t| t.tag == nv.running)).cloned()
}

/// Completes what the node reported about a container: the exact version it
/// runs, and the newest version of its channel. A container whose version
/// cannot be told keeps its tag and has no candidate.
#[must_use]
pub fn complete(pkg: &Package, channel: &str, mut nv: NodeVersions, tags: &[ImageTag]) -> NodeVersions {
    let Some(now) = exact_tag(pkg, &nv, tags) else { return nv };
    let line = (!numbers(channel).is_empty()).then_some(channel);
    let newest = newest_after(&now, &channel_versions(pkg, channel, tags, false), line);

    nv.candidate = newest.map_or_else(|| now.tag.clone(), |t| t.tag);
    nv.installed = now.tag;

    nv
}
