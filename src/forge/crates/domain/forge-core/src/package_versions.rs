//! The version catalog (D-323): the versions a node's repositories offer for
//! a package and the tags a container image has, each with the time it was
//! read. A failed read keeps the last good list.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::clock::Timestamp;
use crate::error::DomainResult;
use crate::ids::{InstallationId, ServerId};
use crate::node_jobs::AppliedBy;
use crate::registries::RegistryLoginSecret;

/// When a list was read, and what went wrong since.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListState {
    /// The last good read; `None` when there was none yet.
    pub checked_at: Option<Timestamp>,
    /// The last try, good or not.
    pub attempted_at: Option<Timestamp>,
    /// Why the last try failed; `None` after a good one.
    pub error: Option<String>,
}

impl ListState {
    /// After a good read at `now`.
    #[must_use]
    pub const fn good(now: Timestamp) -> Self {
        Self { checked_at: Some(now), attempted_at: Some(now), error: None }
    }

    /// After a failed try at `now`: the list and its age stay.
    #[must_use]
    pub fn failed(&self, now: Timestamp, error: String) -> Self {
        Self { checked_at: self.checked_at, attempted_at: Some(now), error: Some(error) }
    }
}

/// One tag of a container image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageTag {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    /// The day it was pushed (`2026-12-18`), where the registry says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
}

/// The stored tags of one image repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageTags {
    /// The repository without a tag: `rustfs/rustfs`.
    pub image: String,
    pub tags: Vec<ImageTag>,
    pub state: ListState,
}

/// The builds one node's repositories offer for one channel of a package.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeBuilds {
    pub server_id: ServerId,
    pub package: String,
    /// The catalog channel (`17`, `stable`, `distro`).
    pub channel: String,
    /// Exact builds, newest first (`5:29.10.2-1~ubuntu.24.04~noble`).
    pub builds: Vec<String>,
    pub state: ListState,
    /// Who last asked for the list: the daily refresh runs as them.
    pub requested_by: Option<AppliedBy>,
}

/// What people decided about an installation's updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateNotice {
    pub installation_id: InstallationId,
    /// The build someone chose to skip; a newer one shows again.
    pub skipped: Option<String>,
    /// "Remind me later": quiet until then.
    pub snoozed_until: Option<Timestamp>,
    /// The build before the last update, to go back to.
    pub previous: Option<String>,
}

impl UpdateNotice {
    /// Nothing decided yet.
    #[must_use]
    pub const fn new(installation_id: InstallationId) -> Self {
        Self { installation_id, skipped: None, snoozed_until: None, previous: None }
    }

    /// Whether the update to `build` is quiet at `now`: skipped or put off.
    #[must_use]
    pub fn is_quiet(&self, build: &str, now: Timestamp) -> bool {
        self.skipped.as_deref() == Some(build) || self.snoozed_until.is_some_and(|t| t > now)
    }
}

/// Storage of the version lists and update notices.
#[async_trait]
pub trait PackageVersionRepository: Send + Sync + std::fmt::Debug {
    async fn image_tags(&self, image: &str) -> DomainResult<Option<ImageTags>>;
    /// Inserts or replaces by image.
    async fn put_image_tags(&self, tags: &ImageTags) -> DomainResult<()>;
    /// The lists of `package` on every node, or of every package.
    async fn node_builds(&self, package: Option<&str>) -> DomainResult<Vec<NodeBuilds>>;
    /// Inserts or replaces by node, package and channel.
    async fn put_node_builds(&self, builds: &NodeBuilds) -> DomainResult<()>;
    async fn update_notices(&self) -> DomainResult<Vec<UpdateNotice>>;
    /// Inserts or replaces by installation.
    async fn put_update_notice(&self, notice: &UpdateNotice) -> DomainResult<()>;
}

/// Reads image tags from registries.
#[async_trait]
pub trait ImageTagSource: Send + Sync + std::fmt::Debug {
    /// Refuses an image that is malformed or on a registry the server may
    /// not ask: only public ones and those stored in Forge (`known`).
    fn check(&self, image: &str, known: bool) -> DomainResult<()>;
    /// Every tag of `image`'s repository, in no particular order.
    async fn tags(&self, image: &str, login: Option<&RegistryLoginSecret>) -> DomainResult<Vec<ImageTag>>;
    /// The digest `image`'s tag points at now.
    async fn digest(&self, image: &str, login: Option<&RegistryLoginSecret>) -> DomainResult<String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skipped_build_is_quiet_until_a_newer_one() {
        let now = Timestamp(1_000);
        let mut n = UpdateNotice::new(InstallationId::new());
        assert!(!n.is_quiet("17.8-1", now));

        n.skipped = Some("17.8-1".into());
        assert!(n.is_quiet("17.8-1", now));
        assert!(!n.is_quiet("17.9-1", now), "a newer build shows again");

        n.snoozed_until = Some(Timestamp(2_000));
        assert!(n.is_quiet("17.9-1", now), "put off");
        assert!(!n.is_quiet("17.9-1", Timestamp(2_000)));
    }

    #[test]
    fn a_failed_read_keeps_the_age_of_the_list() {
        let good = ListState::good(Timestamp(5));
        let failed = good.failed(Timestamp(9), "no route".into());
        assert_eq!((failed.checked_at, failed.attempted_at), (Some(Timestamp(5)), Some(Timestamp(9))));
    }
}
