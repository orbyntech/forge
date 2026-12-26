//! Reading the lists again: on demand with a short cooldown, and once a day
//! for the lists people used lately, each node at its own moment.

use std::time::Duration;

use forge_catalog::tag_versions::{TagFilter, exact_versions};
use forge_catalog::{Package, updatable};
use forge_core::model::{AgentStatus, NewJob, Server};
use forge_core::node_jobs::AppliedBy;
use forge_core::package_versions::{ImageTags, ListState, NodeBuilds};
use forge_core::{DomainResult, EntityRef, ServerId, Timestamp};
use serde::Serialize;
use tokio::sync::watch;

use super::VersionCatalog;
use crate::jobs::package_versions as job;
use crate::package_updates::node_delay;
use crate::packages::RunAs;

/// A list is not read again within this time.
const COOLDOWN: Duration = Duration::from_secs(5 * 60);
/// How old a list gets before the daily refresh reads it again.
const DAILY: Duration = Duration::from_secs(20 * 3600);
/// How often the background loop looks for lists that are due.
const LOOK_EVERY: Duration = Duration::from_secs(3600);
/// Lists nobody asked for in this long are no longer refreshed.
const USED_WITHIN: Duration = Duration::from_secs(30 * 24 * 3600);
/// Newest versions per channel whose digest is looked up where the registry's
/// list has none, to tell which one a moving tag names.
const DIGESTS: usize = 4;

/// What a refresh started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Refreshed {
    /// Nodes asked, or 1 when the registry was read.
    pub started: usize,
    /// Lists read moments ago, not read again.
    pub fresh: usize,
    /// Nodes that cannot answer: offline, or an agent too old.
    pub skipped: usize,
}

fn within(state: &ListState, now: Timestamp, age: Duration) -> bool {
    state.attempted_at.is_some_and(|t| t > now.minus(age))
}

impl VersionCatalog {
    /// Reads `pkg`'s versions again: its image's tags, or the repositories
    /// of `nodes` (which `who` may manage).
    pub async fn refresh(&self, pkg: &'static Package, nodes: &[Server], who: &RunAs) -> DomainResult<Refreshed> {
        let now = self.clock.now();
        let mut out = Refreshed::default();

        if !pkg.image.is_empty() {
            let known = self.versions.image_tags(pkg.image).await?;

            if known.is_some_and(|t| within(&t.state, now, COOLDOWN)) {
                out.fresh = 1;
            } else {
                self.refresh_image(pkg).await?;
                out.started = 1;
            }

            return Ok(out);
        }

        let lists = self.versions.node_builds(Some(pkg.id)).await?;

        for node in nodes.iter().filter(|n| pkg.os.contains(&n.os.as_str())) {
            let recent = lists.iter().any(|l| l.server_id == node.id && within(&l.state, now, COOLDOWN));

            if recent {
                out.fresh += 1;
            } else if node.status != AgentStatus::Online || !self.agent_ready(node.id).await? {
                out.skipped += 1;
            } else {
                self.ask_node(pkg, node, who, &lists).await?;
                out.started += 1;
            }
        }

        Ok(out)
    }

    async fn agent_ready(&self, id: ServerId) -> DomainResult<bool> {
        let facts = self.facts.facts_of(id).await?;

        Ok(facts.is_some_and(|(f, _)| f.get(super::VERSIONS_FACT).and_then(serde_json::Value::as_bool) == Some(true)))
    }

    /// Queues the job that lists `pkg`'s builds on `node`, and records who
    /// asked: the daily refresh runs as them.
    async fn ask_node(&self, pkg: &Package, node: &Server, who: &RunAs, lists: &[NodeBuilds]) -> DomainResult<()> {
        let now = self.clock.now();
        self.jobs
            .submit(NewJob {
                kind: job::KIND.into(),
                workspace_id: Some(node.workspace_id),
                resource: EntityRef::server(node.id),
                principal: who.principal.clone(),
                context: who.context.clone(),
                idempotency_key: None,
                payload: serde_json::to_value(job::Payload { server_id: node.id, package: pkg.id.to_owned() })
                    .map_err(forge_core::DomainError::internal)?,
                max_attempts: 2,
            })
            .await?;

        for channel in pkg.versions {
            let old = lists.iter().find(|l| l.server_id == node.id && l.channel == *channel);
            let state = old.map_or_else(ListState::default, |l| l.state.clone());

            self.versions
                .put_node_builds(&NodeBuilds {
                    server_id: node.id,
                    package: pkg.id.to_owned(),
                    channel: (*channel).to_owned(),
                    builds: old.map_or_else(Vec::new, |l| l.builds.clone()),
                    state: ListState { attempted_at: Some(now), ..state },
                    requested_by: Some(AppliedBy {
                        principal: who.principal.clone(),
                        context: who.context.clone(),
                        at: now,
                    }),
                })
                .await?;
        }

        Ok(())
    }

    /// Reads the tags of `pkg`'s image. A failure is stored next to the last
    /// good list, not returned.
    pub async fn refresh_image(&self, pkg: &Package) -> DomainResult<()> {
        let known = self.versions.image_tags(pkg.image).await?;
        let now = self.clock.now();

        let stored = match self.registry.tags(pkg.image, None).await {
            Ok(mut tags) => {
                self.add_digests(pkg, &mut tags).await;

                ImageTags { image: pkg.image.to_owned(), tags, state: ListState::good(now) }
            }
            Err(e) => {
                tracing::warn!(image = pkg.image, error = %e, "cannot read the image's tags");
                let (tags, state) = known.map_or_else(|| (Vec::new(), ListState::default()), |k| (k.tags, k.state));

                ImageTags { image: pkg.image.to_owned(), tags, state: state.failed(now, e.to_string()) }
            }
        };

        self.versions.put_image_tags(&stored).await
    }

    async fn add_digests(&self, pkg: &Package, tags: &mut [forge_core::package_versions::ImageTag]) {
        let filter = TagFilter { prereleases: false, variant: Some(pkg.image_variant) };
        let exact = exact_versions(tags.iter().map(|t| t.name.as_str()), filter);
        let numbered = |c: &str| !forge_catalog::versions::numbers(c).is_empty();
        let wanted: Vec<String> = pkg
            .versions
            .iter()
            .flat_map(|c| exact.iter().filter(|t| !numbered(c) || t.is_of_line(c)).take(DIGESTS))
            .map(|t| t.tag.clone())
            .collect();

        for t in tags.iter_mut().filter(|t| t.digest.is_none() && wanted.contains(&t.name)) {
            match self.registry.digest(&format!("{}:{}", pkg.image, t.name), None).await {
                Ok(d) => t.digest = Some(d),
                Err(e) => {
                    tracing::debug!(image = pkg.image, tag = t.name, error = %e, "no digest");

                    return;
                }
            }
        }
    }

    /// The container packages somebody installed or looked at.
    async fn images_in_use(&self) -> DomainResult<Vec<&'static Package>> {
        let installed = self.installations.list_installations(None).await?;
        let mut out = Vec::new();

        for pkg in forge_catalog::CATALOG.iter().filter(|p| updatable(p) && !p.image.is_empty()) {
            if installed.iter().any(|i| i.package == pkg.id) || self.versions.image_tags(pkg.image).await?.is_some() {
                out.push(pkg);
            }
        }

        Ok(out)
    }

    /// Reads every list that is due: image tags, then the nodes' lists whose
    /// moment has come.
    pub async fn refresh_due(&self) -> DomainResult<()> {
        for pkg in self.images_in_use().await? {
            let known = self.versions.image_tags(pkg.image).await?;

            if !known.is_some_and(|t| within(&t.state, self.clock.now(), DAILY)) {
                self.refresh_image(pkg).await?;
            }
        }

        let now = self.clock.now();
        let lists = self.versions.node_builds(None).await?;
        let mut asked = std::collections::HashSet::new();

        for l in &lists {
            let Some(pkg) = forge_catalog::find(&l.package) else { continue };
            let Some(by) = l.requested_by.as_ref().filter(|b| b.at > now.minus(USED_WITHIN)) else { continue };

            if within(&l.state, now, DAILY + node_delay(l.server_id)) || !asked.insert((l.server_id, pkg.id)) {
                continue;
            }

            let Ok(node) = self.servers.get_server(l.server_id).await else { continue };

            if node.status != AgentStatus::Online || !self.agent_ready(node.id).await? {
                continue;
            }

            // The refresh keeps the day somebody last asked, so a list
            // nobody uses stops being read.
            let who = RunAs { principal: by.principal.clone(), context: by.context.clone() };
            let at = by.at;
            self.ask_node(pkg, &node, &who, &lists).await?;
            self.keep_asked_at(pkg, node.id, at).await?;
        }

        Ok(())
    }

    async fn keep_asked_at(&self, pkg: &Package, node: ServerId, at: Timestamp) -> DomainResult<()> {
        for mut l in self.versions.node_builds(Some(pkg.id)).await?.into_iter().filter(|l| l.server_id == node) {
            if let Some(by) = l.requested_by.as_mut() {
                by.at = at;
                self.versions.put_node_builds(&l).await?;
            }
        }

        Ok(())
    }

    /// The background loop, until `shutdown` changes.
    pub async fn run(&self, mut shutdown: watch::Receiver<bool>) {
        let mut wait = Duration::from_secs(60);

        loop {
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                _ = shutdown.changed() => break,
            }

            if let Err(e) = self.refresh_due().await {
                tracing::warn!(error = %e, "cannot refresh the version lists; trying again later");
            }

            wait = LOOK_EVERY;
        }
    }
}
