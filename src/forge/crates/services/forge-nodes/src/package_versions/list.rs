//! The version list of one package: what the nodes and the registry offer,
//! newest first, with the vendor's release lines.

use std::collections::{BTreeMap, HashSet};

use forge_catalog::versions::{compare, is_prerelease, numbers, upstream};
use forge_catalog::{Package, updatable};
use forge_core::model::{PackageRelease, Server};
use forge_core::package_versions::{ImageTags, NodeBuilds};
use forge_core::{DomainResult, ServerId, Timestamp};
use serde::Serialize;

use super::containers::channel_versions;
use super::{VersionCatalog, agent_can};

/// A list older than this is marked as old: the daily refresh missed it.
pub(super) const STALE_AFTER_MS: i64 = 30 * 3600 * 1000;

/// Where the versions come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionSource {
    /// The package repositories of each node.
    NodeRepositories,
    /// The image's container registry.
    Registry,
}

/// One version somebody can install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedVersion {
    /// What an install request names: `17.7`, `29.10.2`, or an image tag.
    pub version: String,
    /// The catalog channel it belongs to (`17`, `stable`).
    pub channel: &'static str,
    /// The release line it is grouped under.
    pub line: String,
    /// The newest release of all.
    pub latest: bool,
    /// The newest release of the newest line with long-term support, or
    /// the newest release where the vendor marks none.
    pub recommended: bool,
    pub lts: bool,
    pub prerelease: bool,
    /// The line gets no more fixes.
    pub end_of_life: bool,
    /// When that is or was, where the vendor says.
    pub eol: Option<String>,
    pub released_at: Option<String>,
    /// The nodes that can install it; empty for images, which every node
    /// with Docker can pull.
    pub nodes: Vec<ServerId>,
}

/// What is known of one node's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NodeState {
    pub server_id: ServerId,
    pub checked_at: Option<Timestamp>,
    pub error: Option<String>,
    /// Why the package cannot be installed on this node at all.
    pub unsupported: Option<String>,
    /// Whether its agent can install an exact version; older ones install
    /// channels only.
    pub exact: bool,
}

/// The versions of one package.
#[derive(Debug, Clone, Serialize)]
pub struct VersionList {
    pub package: &'static str,
    pub source: VersionSource,
    /// The image whose tags these are (container packages).
    pub image: Option<&'static str>,
    /// The channels built into Forge. They install without any list: the
    /// node takes the newest version it knows of the channel.
    pub channels: &'static [&'static str],
    /// The oldest good read among the sources used.
    pub checked_at: Option<Timestamp>,
    /// The list is old, or the last try to read it failed.
    pub stale: bool,
    pub error: Option<String>,
    pub nodes: Vec<NodeState>,
    /// How many versions match, before paging.
    pub total: usize,
    pub versions: Vec<ListedVersion>,
}

/// What to show of the list.
#[derive(Debug, Clone, Default)]
pub struct VersionFilter {
    /// Matches the version or its line; `17.` narrows PostgreSQL.
    pub search: String,
    pub prereleases: bool,
    pub offset: usize,
    pub limit: usize,
}

/// Everything a list is built from.
#[derive(Debug)]
pub struct Sources<'a> {
    pub nodes: &'a [Server],
    /// The nodes whose agent can install an exact version.
    pub able: &'a HashSet<ServerId>,
    pub builds: &'a [NodeBuilds],
    pub tags: Option<&'a ImageTags>,
    pub releases: &'a [PackageRelease],
    pub now: Timestamp,
}

/// Whether the vendor's `eol` (`true`, `false` or a date) has passed.
fn ended(eol: &str, now: Timestamp) -> bool {
    let today = forge_core::shown_time::utc(now);

    eol == "true" || (eol.len() == 10 && today.get(..10).is_some_and(|t| eol <= t))
}

/// The vendor's release line of `version`: the longest one it starts with.
fn line_of<'a>(releases: &'a [PackageRelease], version: &str) -> Option<&'a PackageRelease> {
    let n = numbers(version);

    releases
        .iter()
        .filter(|r| {
            let line = numbers(&r.line);
            !line.is_empty() && n.starts_with(&line)
        })
        .max_by_key(|r| numbers(&r.line).len())
}

fn listed(version: String, channel: &'static str, prerelease: bool, s: &Sources<'_>) -> ListedVersion {
    let release = line_of(s.releases, &version);
    let n = numbers(&version);

    let line = match release {
        Some(r) => r.line.clone(),
        // A numbered channel is the line; others group by major version.
        None if !numbers(channel).is_empty() => channel.to_owned(),
        None => n.first().map_or_else(|| channel.to_owned(), u64::to_string),
    };

    ListedVersion {
        line,
        latest: false,
        recommended: false,
        lts: release.is_some_and(|r| r.lts),
        prerelease,
        end_of_life: release.and_then(|r| r.eol.as_deref()).is_some_and(|e| ended(e, s.now)),
        eol: release.and_then(|r| r.eol.clone()).filter(|e| e.len() == 10),
        released_at: release.filter(|r| r.latest == version).and_then(|r| r.latest_at.clone()),
        nodes: Vec::new(),
        version,
        channel,
    }
}

fn from_nodes(pkg: &Package, s: &Sources<'_>) -> Vec<ListedVersion> {
    let mut found: BTreeMap<(usize, String), ListedVersion> = BTreeMap::new();

    for node in s.nodes {
        for b in s.builds.iter().filter(|b| b.server_id == node.id && b.package == pkg.id) {
            // A channel this Forge no longer has.
            let Some(at) = pkg.versions.iter().position(|v| *v == b.channel) else { continue };

            for build in b.builds.iter().filter(|x| forge_catalog::is_build_of(pkg, &b.channel, x)) {
                let version = upstream(build).to_owned();
                let entry = found
                    .entry((at, version.clone()))
                    .or_insert_with(|| listed(version, pkg.versions[at], is_prerelease(upstream(build)), s));

                if !entry.nodes.contains(&node.id) {
                    entry.nodes.push(node.id);
                }
            }
        }
    }

    let mut all: Vec<ListedVersion> = found.into_values().collect();
    all.sort_by(|a, b| compare(&b.version, &a.version));

    // Two channels can offer one version (`stable` and `lts`): the first
    // channel of the catalog stands for both, as it does for an install.
    let mut seen = std::collections::HashSet::new();
    all.retain(|v| seen.insert(v.version.clone()));

    all
}

fn from_tags(pkg: &Package, s: &Sources<'_>) -> Vec<ListedVersion> {
    let Some(tags) = s.tags else { return Vec::new() };
    let dates: BTreeMap<&str, &str> =
        tags.tags.iter().filter_map(|t| Some((t.name.as_str(), t.published_at.as_deref()?))).collect();
    let mut all: Vec<_> = pkg
        .versions
        .iter()
        .flat_map(|channel| channel_versions(pkg, channel, &tags.tags, true).into_iter().map(|t| (*channel, t)))
        .collect();
    all.sort_by(|(_, a), (_, b)| b.cmp_version(a));

    all.into_iter()
        .map(|(channel, t)| {
            let date = dates.get(t.tag.as_str()).map(|d| (*d).to_owned());
            let mut v = listed(t.tag, channel, t.prerelease, s);
            v.released_at = date.or(v.released_at);
            v
        })
        .collect()
}

/// Marks the newest release and the one to recommend.
fn mark(all: &mut [ListedVersion]) {
    let release = |v: &ListedVersion| !v.prerelease;

    if let Some(v) = all.iter_mut().find(|v| release(v)) {
        v.latest = true;
    }

    let supported = |v: &ListedVersion| release(v) && !v.end_of_life;
    let pick = all.iter().position(|v| supported(v) && v.lts).or_else(|| all.iter().position(supported));

    if let Some(at) = pick {
        all[at].recommended = true;
    }
}

fn node_state(pkg: &Package, node: &Server, s: &Sources<'_>) -> NodeState {
    let own = || s.builds.iter().filter(|b| b.server_id == node.id && b.package == pkg.id);
    let unsupported =
        (!pkg.os.contains(&node.os.as_str())).then(|| format!("{} does not support {}", pkg.name, node.os));

    let exact = s.able.contains(&node.id);

    if pkg.image.is_empty() {
        NodeState {
            server_id: node.id,
            checked_at: own().filter_map(|b| b.state.checked_at).min(),
            error: own().find_map(|b| b.state.error.clone()),
            unsupported,
            exact,
        }
    } else {
        NodeState { server_id: node.id, checked_at: None, error: None, unsupported, exact }
    }
}

impl VersionCatalog {
    /// The stored versions of `pkg` for `nodes`; nothing is read again.
    pub async fn list(
        &self,
        pkg: &'static Package,
        nodes: &[Server],
        filter: &VersionFilter,
    ) -> DomainResult<VersionList> {
        let tags = if pkg.image.is_empty() { None } else { self.versions.image_tags(pkg.image).await? };
        let builds = self.versions.node_builds(Some(pkg.id)).await?;
        let mut releases = self.installations.list_releases().await?;
        releases.retain(|r| r.product == pkg.upstream);
        let facts = self.facts.all_facts().await?;
        let able = facts.iter().filter(|(_, (f, _))| agent_can(f)).map(|(id, _)| *id).collect();
        let sources = Sources {
            nodes,
            able: &able,
            builds: &builds,
            tags: tags.as_ref(),
            releases: &releases,
            now: self.clock.now(),
        };

        Ok(build_list(pkg, &sources, filter))
    }
}

/// Builds the list of `pkg` for the nodes in `s`.
#[must_use]
pub fn build_list(pkg: &'static Package, s: &Sources<'_>, filter: &VersionFilter) -> VersionList {
    debug_assert!(updatable(pkg));

    let image = !pkg.image.is_empty();
    let mut all = if image { from_tags(pkg, s) } else { from_nodes(pkg, s) };
    mark(&mut all);

    let nodes: Vec<NodeState> = s.nodes.iter().map(|n| node_state(pkg, n, s)).collect();

    let (checked_at, error) = if image {
        (s.tags.and_then(|t| t.state.checked_at), s.tags.and_then(|t| t.state.error.clone()))
    } else {
        (nodes.iter().filter_map(|n| n.checked_at).min(), nodes.iter().find_map(|n| n.error.clone()))
    };

    let search = filter.search.trim().to_ascii_lowercase();
    all.retain(|v| {
        (filter.prereleases || !v.prerelease)
            && (search.is_empty() || v.version.to_ascii_lowercase().contains(&search) || v.line == search)
    });
    let total = all.len();
    let versions = all.into_iter().skip(filter.offset).take(filter.limit).collect();

    VersionList {
        package: pkg.id,
        source: if image { VersionSource::Registry } else { VersionSource::NodeRepositories },
        image: image.then_some(pkg.image),
        channels: pkg.versions,
        checked_at,
        stale: checked_at.is_some_and(|t| s.now.0 - t.0 > STALE_AFTER_MS) || (checked_at.is_some() && error.is_some()),
        error,
        nodes,
        total,
        versions,
    }
}
