//! Whether a service's ordinary deploys (**Deploy**, a webhook, a watched
//! tag) follow its release strategy, and the release such a deploy makes
//! (D-313). Off, they replace the copy in place.

use forge_catalog::Runtime;
use forge_catalog::deploy::{ArtifactRef, DeploymentDoc, Replacement, RolloutChoice, RolloutPolicy, Slot};
use forge_catalog::ingress::site_targets;
use forge_core::deploy::Release;
use forge_core::model::Service;
use forge_core::ports::SettingsRepository;
use forge_core::{DomainError, DomainResult, Principal, ReleaseId, ServiceId, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{DeployService, Prepared};

/// Settings key prefix: `service.deploy_strategy.<service>` holds a
/// [`Setting`]. A service without one (from before the setting existed, or
/// adopted) deploys in place.
const KEY_PREFIX: &str = "service.deploy_strategy.";

fn key(id: ServiceId) -> String {
    format!("{KEY_PREFIX}{id}")
}

/// When ordinary deploys follow the release strategy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Never: they replace the copy in place.
    #[default]
    Off,
    /// Always; a deploy the strategy cannot do is refused.
    On,
    /// New services: as `on` once an endpoint routes to the service, unless
    /// it writes to a volume two copies would share.
    Auto,
}

/// What is stored for a service.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setting {
    pub mode: Mode,
    /// Someone confirmed that other services may still name its container
    /// (see [`super::names_used`]).
    #[serde(default)]
    pub allow_name_change: bool,
    /// The strategy and timings someone picked.
    #[serde(flatten)]
    pub choice: RolloutChoice,
}

/// The setting as `GET /services/{id}` shows it.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct StrategyView {
    pub mode: Mode,
    /// The next ordinary deploy follows the strategy.
    pub active: bool,
    /// The strategy it uses: the one picked here, else the current
    /// release's, else `rolling` (start-first).
    pub strategy: &'static str,
    /// The strategy was picked here.
    pub chosen: bool,
    pub startup_timeout_secs: u64,
    pub stabilization_secs: u64,
    pub drain_secs: u64,
}

/// The image an ordinary deploy runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageChange {
    /// The one in the definition.
    Keep,
    /// The definition's repository at this tag (a webhook).
    Tag(String),
    /// The definition's image, by this digest (a watched tag).
    Digest(String),
}

/// Lets a service that was just created follow the strategy once it has an
/// endpoint.
pub async fn mark_new(settings: &dyn SettingsRepository, id: ServiceId, now: Timestamp) -> DomainResult<()> {
    put(settings, id, Setting { mode: Mode::Auto, ..Setting::default() }, now).await
}

pub async fn put(settings: &dyn SettingsRepository, id: ServiceId, s: Setting, now: Timestamp) -> DomainResult<()> {
    let v = serde_json::to_string(&s).map_err(DomainError::internal)?;

    settings.put_setting(&key(id), &v, now).await
}

/// The strategy of a service whose definition was never released: the new
/// copy starts next to the old one, a node at a time.
fn default_policy() -> RolloutPolicy {
    RolloutPolicy { replacement: Replacement::StartFirst, allow_downtime: false, ..RolloutPolicy::default() }
}

/// The volumes of `spec` a copy can write to.
#[must_use]
pub fn writable_volumes(spec: &Value) -> Vec<String> {
    let read_only = |v: &str| v.rsplit(':').next().is_some_and(|o| o.split(',').any(|x| x == "ro"));

    spec["volumes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|v| !read_only(v))
        .map(str::to_owned)
        .collect()
}

/// Points `doc` at `image` instead of its own (`None`: keeps it). What it
/// names is checked with the document, as one written there.
pub fn set_image(doc: &mut DeploymentDoc, image: Option<&str>) {
    if let Some(i) = image {
        doc.spec.artifact.image = Some(i.to_owned());
        doc.spec.artifact.digest = None;
    }
}

impl Prepared {
    /// A warning when both copies would write to the same volumes while the
    /// release starts next to the old one.
    #[must_use]
    pub fn shared_volumes_note(&self) -> Option<String> {
        let volumes = if self.plan.slotted && !self.is_new { writable_volumes(&self.release.spec) } else { Vec::new() };

        (!volumes.is_empty()).then(|| {
            format!(
                "both copies write to {} while they run side by side; a program that expects to be alone with its \
                 data (a database, a queue) needs `recreate`",
                volumes.join(", ")
            )
        })
    }
}

impl DeployService {
    /// The stored setting; [`Mode::Off`] for a service without one.
    pub async fn strategy_setting(&self, id: ServiceId) -> DomainResult<Setting> {
        match self.settings.get_setting(&key(id)).await? {
            Some(v) => serde_json::from_str(&v).map_err(DomainError::internal),
            None => Ok(Setting::default()),
        }
    }

    /// [`mark_new`] for a service just created.
    pub async fn follow_when_routed(&self, id: ServiceId) -> DomainResult<()> {
        mark_new(self.settings.as_ref(), id, self.clock.now()).await
    }

    /// Forgets the setting of a deleted service.
    pub async fn forget_strategy(&self, id: ServiceId) -> DomainResult<()> {
        self.settings.delete_setting(&key(id)).await
    }

    pub async fn set_strategy(&self, id: ServiceId, s: Setting) -> DomainResult<()> {
        put(self.settings.as_ref(), id, s, self.clock.now()).await
    }

    /// Whether the next ordinary deploy of `app` follows its strategy. In a
    /// Swarm cluster it never does: the swarm updates the service.
    pub async fn follows_strategy(&self, app: &Service) -> DomainResult<bool> {
        self.follows_in(app, self.strategy_setting(app.id).await?.mode).await
    }

    /// [`Self::follows_strategy`] if the setting were `mode`.
    pub async fn follows_in(&self, app: &Service, mode: Mode) -> DomainResult<bool> {
        if mode == Mode::Off || self.swarm.swarm_of_environment(app.environment_id).await?.is_some() {
            return Ok(false);
        }

        if mode == Mode::On {
            return Ok(true);
        }

        // Once it has run side by side it stays with the strategy, so a
        // deploy that can no longer do it is refused, not done in place.
        if self.deploys.list_slots(app.id).await?.iter().any(|s| Slot::parse(&s.slot).is_some()) {
            return Ok(true);
        }

        let routed = self.sites.list_sites().await?.iter().any(|s| site_targets(&s.config, app.id));

        Ok(routed && app.adopted_from.is_none() && writable_volumes(&app.spec).is_empty())
    }

    pub async fn strategy_view(&self, app: &Service) -> DomainResult<StrategyView> {
        let setting = self.strategy_setting(app.id).await?;
        let policy = self.current_policy(app.id).await?.0.with(&setting.choice);

        Ok(StrategyView {
            mode: setting.mode,
            active: self.follows_in(app, setting.mode).await?,
            strategy: policy.strategy.as_str(),
            chosen: setting.choice.strategy.is_some(),
            startup_timeout_secs: policy.startup_timeout_secs,
            stabilization_secs: policy.stabilization_secs,
            drain_secs: policy.drain_secs,
        })
    }

    /// The policy and artifact of the release that went live last.
    async fn current_policy(&self, app: ServiceId) -> DomainResult<(RolloutPolicy, Value)> {
        let number = self.deploys.current_release(app).await?;

        let Some(r) = self.releases.release_by_number(app, number).await? else {
            return Ok((default_policy(), Value::Null));
        };

        let policy: RolloutPolicy = serde_json::from_value(r.policy).map_err(DomainError::internal)?;

        Ok((policy.for_next_deploy(r.source.is_some()), r.artifact))
    }

    /// Prepares a release of the definition as it is stored, with `change`
    /// to its image and the service's strategy, on the nodes the service
    /// runs on. Writes nothing.
    pub async fn prepare_current(
        &self,
        app: &Service,
        change: &ImageChange,
        principal: &Principal,
    ) -> DomainResult<Prepared> {
        let choice = self.strategy_setting(app.id).await?.choice;

        self.prepare_as(app, change, &choice, principal).await
    }

    /// [`Self::prepare_current`] if `choice` were the one picked.
    pub async fn prepare_as(
        &self,
        app: &Service,
        change: &ImageChange,
        choice: &RolloutChoice,
        principal: &Principal,
    ) -> DomainResult<Prepared> {
        let (policy, last_artifact) = self.current_policy(app.id).await?;
        let policy = policy.with(choice);
        let mut spec = app.spec.clone();

        let artifact = if app.runtime.known() == Some(Runtime::Container) {
            let image =
                spec["image"].as_str().ok_or_else(|| DomainError::Invalid("the service has no image".into()))?;
            let (artifact, stored) = image_artifact(image, change)?;
            spec["image"] = Value::String(stored);

            serde_json::to_value(artifact).map_err(DomainError::internal)?
        } else if *change == ImageChange::Keep {
            // The definition does not say where its code comes from.
            last_artifact
        } else {
            return Err(DomainError::Invalid("the service has no image to change".into()));
        };

        let release = Release {
            id: ReleaseId::new(),
            service_id: app.id,
            workspace_id: app.workspace_id,
            number: 0,
            spec,
            env: app.env.clone(),
            artifact,
            policy: serde_json::to_value(&policy).map_err(DomainError::internal)?,
            source: None,
            source_sha256: None,
            description: String::new(),
            created_by: principal.clone(),
            created_at: self.clock.now(),
        };

        self.prepare_here(app, release).await
    }
}

/// The artifact that runs `image` with `change`, and the image the
/// definition keeps: a tag as people wrote it, not the digest it named.
fn image_artifact(image: &str, change: &ImageChange) -> DomainResult<(ArtifactRef, String)> {
    if image.is_empty() {
        return Err(DomainError::Invalid("the service has no image".into()));
    }

    let split = |i: &str| match i.split_once('@') {
        Some((name, digest)) => (name.to_owned(), Some(digest.to_owned())),
        None => (i.to_owned(), None),
    };

    let stored = match change {
        ImageChange::Tag(t) => crate::webhooks::retag(image, t),
        ImageChange::Keep | ImageChange::Digest(_) => image.to_owned(),
    };

    let (name, written) = split(&stored);

    let digest = match change {
        ImageChange::Digest(d) => Some(d.clone()),
        ImageChange::Keep | ImageChange::Tag(_) => written,
    };

    Ok((ArtifactRef::Image { image: name, digest }, stored))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_change_touches_only_the_tag_or_the_digest() {
        let image = |i: &str, c: ImageChange| {
            let (a, stored) = image_artifact(i, &c).unwrap();
            (a.image_ref().unwrap(), stored)
        };
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());

        assert_eq!(image("r:5000/api:1", ImageChange::Keep), pair("r:5000/api:1", "r:5000/api:1"));
        assert_eq!(image("r:5000/api:1", ImageChange::Tag("2".into())), pair("r:5000/api:2", "r:5000/api:2"));
        assert_eq!(image("api:1", ImageChange::Digest("sha256:ab".into())), pair("api:1@sha256:ab", "api:1"));
        assert_eq!(image("api:1@sha256:cd", ImageChange::Keep), pair("api:1@sha256:cd", "api:1@sha256:cd"));
        assert_eq!(image("api:1@sha256:cd", ImageChange::Tag("2".into())), pair("api:2", "api:2"));
        assert!(image_artifact("", &ImageChange::Keep).is_err());
    }

    #[test]
    fn read_only_volumes_are_safe_to_share() {
        let spec = json!({ "volumes": ["/srv/a:/a", "/srv/b:/b:ro", "data:/c:ro,z", "logs:/d:rw"] });

        assert_eq!(writable_volumes(&spec), ["/srv/a:/a", "logs:/d:rw"]);
        assert!(writable_volumes(&json!({})).is_empty());
    }

    #[test]
    fn without_a_release_the_new_copy_starts_first() {
        let p = default_policy();

        assert!(p.slotted() && !p.allow_downtime);
    }
}
