//! From what somebody asks for (`stable`, `17.7`) to what each node
//! installs: a catalog channel and an exact build of that node's.

use std::collections::BTreeMap;

use forge_catalog::versions::upstream;
use forge_catalog::{BUILD_PARAM, Package, Validated};
use forge_core::model::Server;
use forge_core::{DomainError, ServerId};

use super::containers::channel_versions;
use super::{VERSIONS_FACT, VersionCatalog};
use crate::error::{NodesError, NodesResult};

/// The version an install names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// A channel of the catalog: the newest version the node knows of it.
    Channel(&'static str),
    /// One exact version.
    Exact(String),
}

impl Choice {
    /// Reads `version` as a channel of `pkg`, else as an exact version in
    /// the strict format of builds and tags.
    pub fn parse(pkg: &Package, version: &str) -> NodesResult<Self> {
        if let Some(channel) = pkg.versions.iter().find(|v| **v == version) {
            return Ok(Self::Channel(channel));
        }

        // Every channel refuses it: not a version of this package.
        if !pkg.versions.iter().any(|c| forge_catalog::check_build(pkg, c, version).is_ok()) {
            return Err(NodesError::bad_request(format!("{} has no version `{version}`", pkg.name)));
        }

        Ok(Self::Exact(version.to_owned()))
    }
}

/// What one node installs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub channel: &'static str,
    /// The exact build, or `None` for the newest of the channel.
    pub build: Option<String>,
}

impl VersionCatalog {
    /// Whether the agent on `id` can list versions and install exact ones.
    pub async fn supported_by_agent(&self, id: ServerId) -> NodesResult<bool> {
        let facts = self.facts.facts_of(id).await?;

        Ok(facts.is_some_and(|(f, _)| f.get(VERSIONS_FACT).and_then(serde_json::Value::as_bool) == Some(true)))
    }

    /// Finds `choice` on `server`. Exact versions come from the stored
    /// lists only: a version no source offered is refused, as is one this
    /// node does not offer.
    pub async fn resolve(&self, pkg: &'static Package, choice: &Choice, server: &Server) -> NodesResult<Chosen> {
        let able = self.supported_by_agent(server.id).await?;

        let version = match choice {
            Choice::Exact(v) if able => v,
            Choice::Exact(_) => {
                return Err(DomainError::Conflict(format!(
                    "the agent on {} is too old to install an exact version: update it first",
                    server.hostname
                ))
                .into());
            }
            // A container gets its exact tag where one is known, so that the
            // version does not depend on when the image was pulled.
            Choice::Channel(channel) => {
                let build = if able && !pkg.image.is_empty() { self.newest_tag(pkg, channel).await? } else { None };

                return Ok(Chosen { channel, build });
            }
        };

        if pkg.image.is_empty() { self.build_on(pkg, version, server).await } else { self.tag_of(pkg, version).await }
    }

    async fn newest_tag(&self, pkg: &Package, channel: &str) -> NodesResult<Option<String>> {
        let tags = self.versions.image_tags(pkg.image).await?;

        Ok(tags.and_then(|t| channel_versions(pkg, channel, &t.tags, false).into_iter().next()).map(|t| t.tag))
    }

    async fn tag_of(&self, pkg: &'static Package, version: &str) -> NodesResult<Chosen> {
        let tags = self.versions.image_tags(pkg.image).await?.map(|t| t.tags).unwrap_or_else(Vec::new);
        let channel = pkg
            .versions
            .iter()
            .find(|c| channel_versions(pkg, c, &tags, true).iter().any(|t| t.tag == version))
            .ok_or_else(|| {
                DomainError::Conflict(format!("{version} is not in the list of {} versions; refresh it", pkg.name))
            })?;

        Ok(Chosen { channel, build: Some(version.to_owned()) })
    }

    async fn build_on(&self, pkg: &'static Package, version: &str, server: &Server) -> NodesResult<Chosen> {
        let lists = self.versions.node_builds(Some(pkg.id)).await?;
        let of_channel = |c: &str| lists.iter().find(|l| l.server_id == server.id && l.channel == c);

        // Lists are newest first: the newest package of that version.
        let found = pkg.versions.iter().find_map(|channel| {
            let build = of_channel(channel)?.builds.iter().find(|b| {
                (upstream(b) == version || b.as_str() == version) && forge_catalog::check_build(pkg, channel, b).is_ok()
            })?;

            Some(Chosen { channel, build: Some(build.clone()) })
        });

        found.ok_or_else(|| {
            DomainError::Conflict(format!(
                "{} {version} is not offered on {} ({} {}); choose another version, or refresh the list",
                pkg.name, server.hostname, server.os, server.arch
            ))
            .into()
        })
    }
}

/// The validated install of `chosen`; `params` as the request gave them.
pub(crate) fn validated(pkg: &Package, chosen: &Chosen, params: &BTreeMap<String, String>) -> NodesResult<Validated> {
    if params.contains_key(BUILD_PARAM) {
        return Err(NodesError::bad_request(format!("{} has no parameter `{BUILD_PARAM}`", pkg.name)));
    }

    let mut params = params.clone();
    params.extend(chosen.build.clone().map(|b| (BUILD_PARAM.to_owned(), b)));

    forge_catalog::validate(pkg.id, chosen.channel, "install", &params).map_err(NodesError::BadRequest)
}
