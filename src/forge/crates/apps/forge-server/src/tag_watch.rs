//! Watched image tags (issue #94, D-195).
//!
//! A container service can follow a moving tag (`:latest`, `:stable`): the
//! server asks the image's registry for the digest the tag points at, every
//! `interval_minutes`, and redeploys the service on its nodes when the
//! digest changes. The first answer is only recorded. A maintenance window
//! (UTC) holds a change until it opens.
//!
//! The deploy runs as the person who turned the watch on, through the job
//! engine, which checks `deploy` for them at every step. Privileged
//! settings need an earlier MFA-approved deploy of the same settings, as for
//! webhooks (`privileged_approval`); otherwise the change is held and
//! audited.
//!
//! The server only calls registries an administrator chose: Docker Hub,
//! `ghcr.io`, `quay.io` and the registries stored in Forge (with their
//! credential), and checks that again on every pass, since the image may
//! change after the watch was set. Requests are HTTPS `HEAD`/`GET` on
//! `/v2/…` and, for a bearer token, the realm the registry names (HTTPS
//! only). The stored credential goes to that realm only when it is the
//! registry itself (or Docker Hub's `auth.docker.io`); any other realm is
//! asked anonymously.
//!
//! A deploy the watch started is followed by its jobs: when one fails, the
//! digest is tried again on the next due check, up to
//! [`MAX_DEPLOY_ATTEMPTS`] times, then held until someone deploys by hand
//! or sets the watch again.

use std::sync::Arc;
use std::time::Duration;

use forge_core::deploy_feed::DeployTarget;
use forge_core::files::FileRepository;
use forge_core::model::{AuditEvent, AuditOutcome, JobStatus, Service};
use forge_core::ports::{AuditRecorder, JobRepository, ServiceRepository, SettingsRepository};
use forge_core::registries::{DOCKER_HUB, image_host};
use forge_core::stacks::{StackPlans, StackRepository};
use forge_core::{
    AuthzContext, Clock, DomainError, DomainResult, EntityKind, EntityRef, JobId, Principal, ServerId, ServiceId,
    Timestamp,
};
use forge_identity::mfa_policy::MfaPolicy;
use forge_jobs::JobEngine;
use forge_nodes::swarm::SwarmService;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::watch;

use crate::deploy::DeployService;
use crate::registries::RegistryService;

mod rollout;

pub use forge_core::registries::pin_image;

/// What the service and stack tag watches reach.
#[derive(Debug, Clone)]
pub struct TagWatchPorts {
    pub clock: Arc<dyn Clock>,
    /// The watches themselves and the privileged-deploy approvals.
    pub settings: Arc<dyn SettingsRepository>,
    pub services: Arc<dyn ServiceRepository>,
    pub stacks: Arc<dyn StackRepository>,
    /// The deploy jobs a watch follows.
    pub job_records: Arc<dyn JobRepository>,
    /// Rolls out the services that follow their strategy; a watch waits for
    /// a running rollout.
    pub deploy: Arc<DeployService>,
    /// Approved bind roots, for a service's privileged mounts.
    pub files: Arc<dyn FileRepository>,
    pub audit: Arc<dyn AuditRecorder>,
    /// Whether an approval made without a second factor counts.
    pub mfa_policy: MfaPolicy,
    /// How long an approval counts for a watch (`None`: no limit).
    pub approval_max_age: Option<Duration>,
    /// Submits the redeploys.
    pub jobs: Arc<JobEngine>,
    pub registries: Arc<RegistryService>,
    /// Swarm membership: a stack in a Swarm cluster is not watched.
    pub swarm: Arc<SwarmService>,
    /// Plans and redeploys watched stacks.
    pub stack_plans: Arc<dyn StackPlans>,
    /// Records the redeploys in the deployments feed.
    pub deploy_log: forge_deploy_log::DeployLog,
}

/// Settings key prefix: `service.tag_watch.<service>` holds a [`Watch`].
const KEY_PREFIX: &str = "service.tag_watch.";
/// How often the loop looks for due watches.
const TICK: Duration = Duration::from_secs(60);
/// The shortest and longest check interval, minutes.
pub const MIN_INTERVAL: u32 = 5;
pub const MAX_INTERVAL: u32 = 24 * 60;
/// Audit actions.
pub const AUDIT_SET: &str = "service.tag_watch.set";
pub const AUDIT_OFF: &str = "service.tag_watch.off";
pub const AUDIT_REDEPLOY: &str = "service.tag_watch.redeploy";
pub const AUDIT_HELD: &str = "service.tag_watch.held";
pub const AUDIT_FAILING: &str = "service.tag_watch.failing";
/// Failed checks in a row that are audited once (the alert template uses
/// the same count).
const FAILURES_REPORTED: u32 = 3;
/// The actor of the loop's own audit records.
const ACTOR: &str = "system:tag-watch";
/// Watches checked at the same time in one pass.
const CONCURRENCY: usize = 4;
/// Deploys of one digest the watch tries before it holds the change.
pub const MAX_DEPLOY_ATTEMPTS: u32 = 3;
/// Docker Hub's token service.
const DOCKER_HUB_AUTH: &str = "auth.docker.io";
/// Registries the server may ask without a stored credential.
const PUBLIC_REGISTRIES: [&str; 3] = [DOCKER_HUB, "ghcr.io", "quay.io"];

fn key(id: ServiceId) -> String {
    format!("{KEY_PREFIX}{id}")
}

/// A daily window in UTC, minutes after midnight; `start > end` wraps past
/// midnight (`22:00-04:00`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Window {
    pub start: u16,
    pub end: u16,
}

impl Window {
    /// `HH:MM-HH:MM`.
    pub fn parse(s: &str) -> Result<Self, String> {
        let hm = |t: &str| -> Option<u16> {
            let (h, m) = t.trim().split_once(':')?;
            let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);

            (h < 24 && m < 60).then_some(h * 60 + m)
        };
        let bad = || format!("window `{s}`: use HH:MM-HH:MM in UTC, such as 02:00-05:00");
        let (a, b) = s.split_once('-').ok_or_else(bad)?;
        let (start, end) = (hm(a).ok_or_else(bad)?, hm(b).ok_or_else(bad)?);

        if start == end {
            return Err(bad());
        }

        Ok(Self { start, end })
    }

    /// Whether `now` falls inside the window.
    #[must_use]
    pub fn contains(&self, now: Timestamp) -> bool {
        let minute = u16::try_from(now.0.rem_euclid(86_400_000) / 60_000).unwrap_or(0);

        if self.start < self.end {
            (self.start..self.end).contains(&minute)
        } else {
            minute >= self.start || minute < self.end
        }
    }
}

/// One service's watch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Watch {
    pub interval_minutes: u32,
    #[serde(default)]
    pub window: Option<Window>,
    /// Who turned it on: the deploys run as them.
    #[schemars(with = "String")]
    pub by: Principal,
    /// The digest the tag pointed at on the last check.
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    #[schemars(with = "Option<i64>")]
    pub checked_at: Option<Timestamp>,
    /// Why the last check or redeploy did not happen.
    #[serde(default)]
    pub last_error: Option<String>,
    /// A changed digest waiting for the window.
    #[serde(default)]
    pub pending: bool,
    /// The digest the last successful deploy pulled (any deploy, by hand
    /// too), as its node reported it.
    #[serde(default)]
    pub deployed_digest: Option<String>,
    /// The registry digest the watch last started a deploy for: never twice
    /// for the same one, even if the node reports another form of it.
    #[serde(default)]
    pub triggered: Option<String>,
    /// What the last check did: `unchanged`, `redeployed`, `held` (outside
    /// the window or not approved) or `registry error`.
    #[serde(default)]
    pub result: Option<String>,
    /// Registry checks that failed in a row (alert subject
    /// `app.tag_watch.failures`).
    #[serde(default)]
    pub failures: u32,
    /// The deploy jobs started for [`Self::triggered`], followed until they
    /// finish.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub triggered_jobs: Vec<JobId>,
    /// Failed deploys of the current registry digest.
    #[serde(default)]
    pub deploy_failures: u32,
}

/// The watch of `id`, if any.
pub async fn get(settings: &dyn SettingsRepository, id: ServiceId) -> DomainResult<Option<Watch>> {
    get_at(settings, &key(id)).await
}

pub async fn put(settings: &dyn SettingsRepository, id: ServiceId, w: &Watch, now: Timestamp) -> DomainResult<()> {
    put_at(settings, &key(id), w, now).await
}

/// The watch stored under settings key `key` (a service's or a stack's).
pub(crate) async fn get_at(settings: &dyn SettingsRepository, key: &str) -> DomainResult<Option<Watch>> {
    let Some(v) = settings.get_setting(key).await? else { return Ok(None) };

    serde_json::from_str(&v).map(Some).map_err(DomainError::internal)
}

pub(crate) async fn put_at(
    settings: &dyn SettingsRepository,
    key: &str,
    w: &Watch,
    now: Timestamp,
) -> DomainResult<()> {
    let v = serde_json::to_string(w).map_err(DomainError::internal)?;

    settings.put_setting(key, &v, now).await
}

/// Every watch, for the alert subject `app.tag_watch.failures`.
pub async fn all(settings: &dyn SettingsRepository) -> DomainResult<Vec<(ServiceId, Watch)>> {
    Ok(settings
        .all_settings()
        .await?
        .into_iter()
        .filter_map(|(k, v)| {
            let id = k.strip_prefix(KEY_PREFIX)?.parse().ok()?;
            serde_json::from_str(&v).ok().map(|w| (id, w))
        })
        .collect())
}

/// [`all`] as the alert evidence port: each watch's failure count.
#[derive(Debug, Clone)]
pub struct TagWatchEvidence {
    pub settings: std::sync::Arc<dyn SettingsRepository>,
}

#[async_trait::async_trait]
impl forge_core::alerts::TagWatchFailures for TagWatchEvidence {
    async fn tag_watch_failures(&self) -> DomainResult<Vec<(ServiceId, u32)>> {
        Ok(all(self.settings.as_ref()).await?.into_iter().map(|(id, w)| (id, w.failures)).collect())
    }
}

/// Records the digest a deploy of `id` pulled, when the service is
/// watched; called by the deploy job on success.
pub async fn deployed(
    settings: &dyn SettingsRepository,
    id: ServiceId,
    digest: &str,
    now: Timestamp,
) -> DomainResult<()> {
    let Some(mut w) = get(settings, id).await? else { return Ok(()) };

    if w.deployed_digest.as_deref() == Some(digest) {
        return Ok(());
    }

    w.deployed_digest = Some(digest.to_owned());

    put(settings, id, &w, now).await
}

pub async fn remove(settings: &dyn SettingsRepository, id: ServiceId) -> DomainResult<()> {
    settings.delete_setting(&key(id)).await
}

/// Checks a new watch for `app`: a container (not Swarm) whose image names
/// a tag, on a registry the server may ask.
pub fn check(app: &Service, interval: u32, registry_known: bool) -> Result<(), String> {
    if app.runtime != forge_core::model::Runtime::Container || app.spec.get("swarm").is_some_and(|v| !v.is_null()) {
        return Err("only a single-container service (not a Swarm service) can watch its tag".into());
    }

    if !(MIN_INTERVAL..=MAX_INTERVAL).contains(&interval) {
        return Err(format!("the interval is {MIN_INTERVAL} to {MAX_INTERVAL} minutes"));
    }

    let image = app.spec.get("image").and_then(serde_json::Value::as_str).unwrap_or_default();

    registry_allowed(&ImageRef::parse(image)?, registry_known)
}

/// Whether the server may ask `r`'s registry: a public one, or one stored
/// in Forge (`registry_known`).
pub(crate) fn registry_allowed(r: &ImageRef, registry_known: bool) -> Result<(), String> {
    if !registry_known && !PUBLIC_REGISTRIES.contains(&r.host.as_str()) {
        return Err(format!(
            "Forge asks only Docker Hub, ghcr.io, quay.io and registries stored in Forge; add {} under Registries first",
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
    fn base(&self) -> String {
        let host = if self.host == DOCKER_HUB { "registry-1.docker.io" } else { &self.host };

        format!("https://{host}/v2/{}", self.repo)
    }
}

/// `Bearer realm="…",service="…",scope="…"` as a token URL (HTTPS only).
pub(crate) fn token_url(challenge: &str) -> Option<String> {
    let rest = challenge.trim().strip_prefix("Bearer ")?;
    let mut realm = None;
    let mut query = Vec::new();

    for part in rest.split(',') {
        let (k, v) = part.trim().split_once('=')?;
        let v = v.trim().trim_matches('"');

        match k {
            "realm" => realm = Some(v.to_owned()),
            "service" | "scope" => query.push(format!("{k}={}", urlencoding(v))),
            _ => {}
        }
    }

    let realm = realm.filter(|r| r.starts_with("https://"))?;

    Some(if query.is_empty() { realm } else { format!("{realm}?{}", query.join("&")) })
}

/// Whether the token `realm` may receive `r`'s stored credential: only the
/// registry itself, or Docker Hub's token service for Docker Hub.
fn realm_trusted(r: &ImageRef, realm: &str) -> bool {
    let Ok(u) = url::Url::parse(realm) else { return false };
    let Some(host) = u.host_str() else { return false };
    let host = u.port().map_or_else(|| host.to_owned(), |p| format!("{host}:{p}"));

    u.scheme() == "https" && (host == r.host || (r.host == DOCKER_HUB && host == DOCKER_HUB_AUTH))
}

fn urlencoding(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// Media types a tag may resolve to; the digest is the one Docker records
/// for a pull by tag.
const ACCEPT: &str = "application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, \
     application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.v2+json";

/// The digest `r`'s tag points at now. `creds` is the stored registry's
/// user name and secret (never logged).
pub async fn remote_digest(
    http: &reqwest::Client,
    r: &ImageRef,
    creds: Option<&(String, String)>,
) -> Result<String, String> {
    let url = format!("{}/manifests/{}", r.base(), r.tag);
    let head = |token: Option<&str>| {
        let mut req = http.head(&url).header(reqwest::header::ACCEPT, ACCEPT);

        if let Some(t) = token {
            req = req.bearer_auth(t);
        }

        req
    };

    let mut resp = head(None).send().await.map_err(|e| format!("{}: {e}", r.host))?;

    if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
        let challenge = resp
            .headers()
            .get(reqwest::header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok())
            .and_then(token_url)
            .ok_or_else(|| format!("{} asked for credentials it did not describe", r.host))?;
        let mut req = http.get(&challenge);

        // A realm on another host is asked anonymously: the credential
        // belongs to the registry, not to whoever it names.
        if let Some((user, secret)) = creds.filter(|_| realm_trusted(r, &challenge)) {
            req = req.basic_auth(user, Some(secret));
        }

        let t: serde_json::Value = req
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| format!("{}: token: {}", r.host, e.status().map_or_else(|| e.to_string(), |s| s.to_string())))?
            .json()
            .await
            .map_err(|e| format!("{}: token: {e}", r.host))?;
        let token = t["token"].as_str().or_else(|| t["access_token"].as_str()).unwrap_or_default().to_owned();
        resp = head(Some(&token)).send().await.map_err(|e| format!("{}: {e}", r.host))?;
    }

    if !resp.status().is_success() {
        return Err(format!("{} answered {} for {}:{}", r.host, resp.status(), r.repo, r.tag));
    }

    resp.headers()
        .get("docker-content-digest")
        .and_then(|v| v.to_str().ok())
        .filter(|d| d.starts_with("sha256:"))
        .map(str::to_owned)
        .ok_or_else(|| format!("{} named no digest for {}:{}", r.host, r.repo, r.tag))
}

/// What one check decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The digest did not change (or this was the first look).
    Same,
    /// It changed; outside the window: hold.
    Hold,
    /// It changed (or was held) and may deploy now.
    Deploy,
}

/// The decision for a watch that just read `digest` at `now`.
#[must_use]
pub fn decide(w: &Watch, digest: &str, now: Timestamp) -> Step {
    // Against what runs when a deploy reported it (a deploy by hand counts),
    // else against the last answer; a digest already deployed for is never
    // deployed for again, so a mismatch in how a node names it cannot loop.
    let changed = match &w.deployed_digest {
        Some(running) => running != digest && w.triggered.as_deref() != Some(digest),
        None => w.digest.as_deref().is_some_and(|d| d != digest) || w.pending,
    };

    match (changed, w.window) {
        (false, _) => Step::Same,
        (true, Some(win)) if !win.contains(now) => Step::Hold,
        (true, _) => Step::Deploy,
    }
}

/// Whether `w` is due at `now`.
#[must_use]
pub fn due(w: &Watch, now: Timestamp) -> bool {
    let every = i64::from(w.interval_minutes.max(MIN_INTERVAL)) * 60_000;

    w.checked_at.is_none_or(|t| now.0 - t.0 >= every)
}

/// Registry lookups at the same time across both watch loops.
const REGISTRY_CONCURRENCY: usize = 6;

/// The registry client the service and stack watch loops share, with a
/// bound on lookups in flight across both.
#[derive(Debug)]
pub struct Registry {
    http: reqwest::Client,
    permits: tokio::sync::Semaphore,
}

impl Registry {
    /// The digest `r`'s tag points at now; waits for a free lookup slot.
    pub async fn digest(&self, r: &ImageRef, creds: Option<&(String, String)>) -> Result<String, String> {
        let _slot = self.permits.acquire().await.map_err(|e| e.to_string())?;

        remote_digest(&self.http, r, creds).await
    }
}

/// Runs the service and stack watches until `shutdown`: two loops on one
/// task, so a slow stack pass never delays service watches (or the other
/// way round). Each sleeps [`TICK`] between passes.
pub async fn run(state: TagWatchPorts, shutdown: watch::Receiver<bool>) {
    let http = match reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(3))
        .https_only(true)
        .build()
    {
        Ok(c) => c,
        Err(e) => return tracing::error!(error = %e, "the tag watch has no HTTP client; watches are off"),
    };

    let registry = Registry { http, permits: tokio::sync::Semaphore::new(REGISTRY_CONCURRENCY) };
    let services = every_tick(shutdown.clone(), || async {
        if let Err(e) = pass(&state, &registry).await {
            tracing::warn!(error = %e, "tag watch pass failed");
        }
    });
    let stacks = every_tick(shutdown, || async {
        if let Err(e) = crate::stack_tag_watch::pass(&state, &registry).await {
            tracing::warn!(error = %e, "stack tag watch pass failed");
        }
    });

    tokio::join!(services, stacks);
}

/// Runs `pass` every [`TICK`] (a missed tick is not made up) until `shutdown`.
async fn every_tick<F, Fut>(mut shutdown: watch::Receiver<bool>, pass: F)
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = tick.tick() => {}
            _ = shutdown.changed() => break,
        }

        pass().await;
    }
}

/// One pass over the due watches.
async fn pass(state: &TagWatchPorts, http: &Registry) -> DomainResult<()> {
    let now = state.clock.now();
    let watches: Vec<(ServiceId, Watch)> = state
        .settings
        .all_settings()
        .await?
        .into_iter()
        .filter_map(|(k, v)| {
            let id = k.strip_prefix(KEY_PREFIX)?.parse().ok()?;
            serde_json::from_str(&v).ok().map(|w| (id, w))
        })
        .filter(|(_, w)| due(w, now))
        .collect();

    // A few at a time, so one slow registry does not hold up the rest; one
    // failing service never stops the others.
    futures::stream::iter(watches)
        .for_each_concurrent(CONCURRENCY, |(id, w)| async move {
            if let Err(e) = check_one(state, http, id, w, now).await {
                tracing::warn!(service = %id, error = %e, "tag watch check failed");
            }
        })
        .await;

    Ok(())
}

async fn check_one(
    state: &TagWatchPorts,
    http: &Registry,
    id: ServiceId,
    mut w: Watch,
    now: Timestamp,
) -> DomainResult<()> {
    // A deleted service takes its watch with it.
    let Some(app) = state.services.get_service(id).await? else { return remove(state.settings.as_ref(), id).await };

    // Still due, so the next pass looks again.
    if state.deploy.deploys.active_deployment(id).await?.is_some() {
        return Ok(());
    }

    let image = app.spec.get("image").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
    let started_from = w.clone();
    w.checked_at = Some(now);

    // The image may have changed since the watch was set: ask only a
    // registry the server may ask now.
    let known = state.registries.for_image(app.workspace_id, &image).await?.is_some();

    let r = match ImageRef::parse(&image).and_then(|r| registry_allowed(&r, known).map(|()| r)) {
        Ok(r) => r,
        Err(e) => {
            w.last_error = Some(e);
            w.result = Some("held".into());

            return save(state.settings.as_ref(), id, &w, now).await;
        }
    };

    let in_flight = follow_deploy(state, &mut w).await?;
    let creds = state.registries.basic_for(app.workspace_id, &image).await?;

    // An unreadable registry skips the deploy; it is never retried blindly.
    let digest = match http.digest(&r, creds.as_ref()).await {
        Ok(d) => d,
        Err(e) => {
            w.failures = w.failures.saturating_add(1);
            w.result = Some("registry error".into());

            if w.failures == FAILURES_REPORTED {
                let details = json!({ "image": image, "failures": w.failures, "error": e });
                record(state, &app, AUDIT_FAILING, AuditOutcome::Failure, details).await;
            }

            w.last_error = Some(e);

            return save(state.settings.as_ref(), id, &w, now).await;
        }
    };

    // A new digest starts with a clean count of failed deploys.
    if w.digest.as_deref() != Some(digest.as_str()) {
        w.deploy_failures = 0;
    }

    let mut step = decide(&w, &digest, now);
    w.digest = Some(digest.clone());
    w.last_error = None;
    w.failures = 0;

    // One deploy at a time, and a bounded number of tries per digest.
    if step == Step::Deploy && in_flight {
        step = Step::Hold;
        w.last_error = Some("the previous deploy is still running".into());
    } else if step == Step::Deploy && w.deploy_failures >= MAX_DEPLOY_ATTEMPTS {
        step = Step::Hold;
        w.last_error = Some(format!(
            "{MAX_DEPLOY_ATTEMPTS} deploys of {digest} failed; deploy by hand or set the watch again to retry"
        ));
    }

    w.pending = step == Step::Hold;
    w.result = Some(
        match step {
            Step::Same => "unchanged",
            Step::Hold => "held",
            Step::Deploy => "redeployed",
        }
        .into(),
    );

    // Turned off or set again while the registry was asked: deploy nothing.
    if step == Step::Deploy && !still_set(state.settings.as_ref(), &key(id), &started_from).await? {
        return Ok(());
    }

    if step == Step::Deploy {
        match redeploy(state, &app, &w.by, &digest, w.deploy_failures).await {
            Ok(Redeployed { jobs, approved_by, rollout }) => {
                w.triggered = Some(digest.clone());
                w.triggered_jobs.clone_from(&jobs);

                if !rollout {
                    let entry = crate::stack_tag_watch::feed_entry(app.workspace_id, DeployTarget::Service(id), &w);
                    state.deploy_log.note(entry).await;
                }

                let details = json!({
                    "image": image, "digest": digest, "jobs": jobs, "approved_by_jobs": approved_by,
                });
                record(state, &app, AUDIT_REDEPLOY, AuditOutcome::Success, details).await;
            }
            Err(e) => {
                let why = e.to_string();
                w.last_error = Some(why.clone());
                w.pending = true;
                w.result = Some("held".into());
                let details = json!({ "image": image, "digest": digest, "reason": why });
                record(state, &app, AUDIT_HELD, AuditOutcome::Denied, details).await;
            }
        }
    }

    save(state.settings.as_ref(), id, &w, now).await
}

/// Follows the deploy jobs the watch started last. Returns whether one is
/// still running. When one failed (or was cancelled), the digest is no
/// longer counted as deployed, so the next check tries it again.
pub(crate) async fn follow_deploy(state: &TagWatchPorts, w: &mut Watch) -> DomainResult<bool> {
    let mut running = false;
    let mut failed = false;

    for id in &w.triggered_jobs {
        // A pruned job finished long ago; it no longer counts either way.
        let Ok(job) = state.job_records.get_job(*id).await else { continue };

        match job.status {
            JobStatus::Queued | JobStatus::Running => running = true,
            JobStatus::Failed | JobStatus::Cancelled => failed = true,
            JobStatus::Succeeded => {}
        }
    }

    if running {
        return Ok(true);
    }

    if failed {
        w.triggered = None;
        w.pending = true;
        w.deploy_failures = w.deploy_failures.saturating_add(1);
    } else if !w.triggered_jobs.is_empty() {
        w.deploy_failures = 0;
    }

    w.triggered_jobs.clear();

    Ok(false)
}

/// Writes what a check learned over the watch as stored now, not over the
/// copy the check started from: a watch removed meanwhile stays removed,
/// and its settings and a deploy's recorded digest are kept. Not atomic
/// (settings have no compare-and-set); it narrows the window to one read.
async fn save(settings: &dyn SettingsRepository, id: ServiceId, checked: &Watch, now: Timestamp) -> DomainResult<()> {
    save_at(settings, &key(id), checked, now).await
}

/// [`save`] for the watch under settings key `key`.
pub(crate) async fn save_at(
    settings: &dyn SettingsRepository,
    key: &str,
    checked: &Watch,
    now: Timestamp,
) -> DomainResult<()> {
    let Some(mut w) = get_at(settings, key).await? else { return Ok(()) };

    merge_check(&mut w, checked);

    put_at(settings, key, &w, now).await
}

/// Whether the watch under `key` is still the one a check started from:
/// not removed and not set again (a re-set watch has no `checked_at` and
/// may have another owner). Checked right before a check submits deploys,
/// so turning a watch off stops deploys that were about to start.
pub(crate) async fn still_set(
    settings: &dyn SettingsRepository,
    key: &str,
    started_from: &Watch,
) -> DomainResult<bool> {
    let Some(stored) = get_at(settings, key).await? else { return Ok(false) };

    Ok(same_watch(&stored, started_from))
}

/// [`still_set`] on values.
fn same_watch(stored: &Watch, started_from: &Watch) -> bool {
    stored.by == started_from.by && stored.checked_at == started_from.checked_at
}

/// Copies the fields a check owns from `checked` into `stored`; the
/// settings (`interval_minutes`, `window`, `by`) and `deployed_digest`
/// stay as stored.
fn merge_check(stored: &mut Watch, checked: &Watch) {
    // A watch set again since the check started begins afresh.
    if stored.checked_at.is_none() && stored.by != checked.by {
        return;
    }

    stored.digest.clone_from(&checked.digest);
    stored.checked_at = checked.checked_at;
    stored.last_error.clone_from(&checked.last_error);
    stored.pending = checked.pending;
    stored.triggered.clone_from(&checked.triggered);
    stored.triggered_jobs.clone_from(&checked.triggered_jobs);
    stored.result.clone_from(&checked.result);
    stored.failures = checked.failures;
    stored.deploy_failures = checked.deploy_failures;
}

/// Why [`redeploy`] started nothing, or not everything.
#[derive(Debug, thiserror::Error)]
enum RedeployError {
    /// The stored definition cannot be deployed.
    #[error("{0}")]
    Spec(String),
    #[error("privileged settings without an MFA-approved deploy: {0}")]
    NotApproved(String),
    #[error(transparent)]
    Domain(#[from] forge_core::DomainError),
}

/// What [`redeploy`] started.
struct Redeployed {
    jobs: Vec<JobId>,
    approved_by: Vec<ApprovedBy>,
    /// A release rollout, which the deployments feed lists by itself.
    rollout: bool,
}

/// Whose earlier approval covers the privileged settings on a node, as the
/// audit log and the webhook deploys name it.
#[derive(Debug, serde::Serialize)]
struct ApprovedBy {
    job: JobId,
    by: String,
    server_id: ServerId,
}

/// Submits a deploy of `app` on each of its nodes as `by`. Privileged
/// settings need an earlier MFA-approved deploy that covers them. Each job
/// has the key `tag-watch:<service>:<node>:<digest>:<attempt>`, so
/// submitting again after a partial failure does not deploy twice.
async fn redeploy(
    state: &TagWatchPorts,
    app: &Service,
    by: &Principal,
    digest: &str,
    attempt: u32,
) -> Result<Redeployed, RedeployError> {
    if state.deploy.follows_strategy(app).await? {
        return rollout::roll_out(state, app, by, digest).await;
    }

    let instances = state.services.list_instances(app.id).await?;
    let spec = crate::jobs::app::build_spec(app, None).map_err(RedeployError::Spec)?;
    let mut planned = Vec::new();
    let mut approved_by = Vec::new();

    // Everything is checked before anything starts.
    for i in &instances {
        let roots = forge_core::stacks::bind_roots(state.files.as_ref(), i.server_id).await;
        let mounts = crate::jobs::app::privileged_mounts(&spec, &roots);
        let (principal, context) = if mounts.is_empty() {
            (by.clone(), AuthzContext::default())
        } else {
            let a = crate::privileged_approval::covering(
                state.settings.as_ref(),
                state.job_records.as_ref(),
                app,
                i.server_id,
                &mounts,
                &crate::privileged_approval::ApprovalRules {
                    mfa_required: state.mfa_policy.required(),
                    max_age: state.approval_max_age,
                    now: state.clock.now(),
                },
            )
            .await?
            .ok_or_else(|| RedeployError::NotApproved(mounts.join(", ")))?;
            approved_by.push(ApprovedBy { job: a.job, by: a.principal.to_string(), server_id: i.server_id });

            (a.principal, a.context)
        };

        planned.push((i.server_id, mounts, principal, context));
    }

    let mut jobs = Vec::new();

    for (server, mounts, principal, context) in planned {
        let job = state
            .jobs
            .submit(crate::service_jobs::app_action_job(crate::service_jobs::AppActionRequest {
                app,
                server,
                action: "deploy",
                tail: 0,
                cursor: "",
                privileged_mounts: &mounts,
                principal,
                context,
                idempotency_key: Some(format!("tag-watch:{}:{server}:{digest}:{attempt}", app.id)),
                pinned_digest: Some(digest),
            }))
            .await?;
        jobs.push(job.id);
    }

    Ok(Redeployed { jobs, approved_by, rollout: false })
}

async fn record(state: &TagWatchPorts, app: &Service, action: &str, outcome: AuditOutcome, details: serde_json::Value) {
    let ev = AuditEvent::new(ACTOR, action, EntityRef::new(EntityKind::Service, app.id), outcome)
        .in_org(Some(app.workspace_id))
        .with_details(details);

    if let Err(e) = state.audit.record(ev).await {
        tracing::error!(error = %e, "audit write failed");
    }
}

#[cfg(test)]
mod tests {
    use forge_core::UserId;

    use super::*;

    #[test]
    fn image_refs_name_the_registry_repository_and_tag() {
        let r = ImageRef::parse("nginx").unwrap();
        assert_eq!((r.host.as_str(), r.repo.as_str(), r.tag.as_str()), ("docker.io", "library/nginx", "latest"));
        assert_eq!(r.base(), "https://registry-1.docker.io/v2/library/nginx");
        let r = ImageRef::parse("ghcr.io/acme/api:latest").unwrap();
        assert_eq!((r.host.as_str(), r.repo.as_str(), r.tag.as_str()), ("ghcr.io", "acme/api", "latest"));
        let r = ImageRef::parse("registry.example.test:5000/team/app:v2").unwrap();
        assert_eq!(
            (r.host.as_str(), r.repo.as_str(), r.tag.as_str()),
            ("registry.example.test:5000", "team/app", "v2")
        );
        assert!(ImageRef::parse("app@sha256:abc").is_err(), "a pinned digest never moves");
    }

    #[test]
    fn token_challenges_become_https_urls() {
        let c = r#"Bearer realm="https://ghcr.io/token",service="ghcr.io",scope="repository:acme/api:pull""#;
        assert_eq!(
            token_url(c).as_deref(),
            Some("https://ghcr.io/token?service=ghcr.io&scope=repository%3Aacme%2Fapi%3Apull")
        );
        assert_eq!(token_url(r#"Bearer realm="http://inside/token""#), None, "plain HTTP is refused");
        assert_eq!(token_url("Basic realm=x"), None);
    }

    #[test]
    fn credentials_go_only_to_the_registry_or_docker_hubs_token_service() {
        let ghcr = ImageRef::parse("ghcr.io/acme/api").unwrap();
        assert!(realm_trusted(&ghcr, "https://ghcr.io/token?service=ghcr.io"));
        assert!(!realm_trusted(&ghcr, "https://attacker.example.test/token"), "another host gets nothing");
        assert!(!realm_trusted(&ghcr, "https://ghcr.io.attacker.example.test/token"));
        let hub = ImageRef::parse("nginx").unwrap();
        assert!(realm_trusted(&hub, "https://auth.docker.io/token?service=registry.docker.io"));
        let own = ImageRef::parse("registry.example.test:5000/team/app").unwrap();
        assert!(realm_trusted(&own, "https://registry.example.test:5000/auth"));
        assert!(!realm_trusted(&own, "https://registry.example.test/auth"), "the port is part of the host");
        assert!(!realm_trusted(&own, "not a url"));
    }

    #[test]
    fn only_allowed_registries_are_asked() {
        let other = ImageRef::parse("registry.example.test/team/app").unwrap();
        assert!(registry_allowed(&other, false).is_err(), "an image changed to an unknown registry is held");
        assert!(registry_allowed(&other, true).is_ok());
        assert!(registry_allowed(&ImageRef::parse("ghcr.io/acme/api").unwrap(), false).is_ok());
    }

    #[test]
    fn a_check_keeps_what_changed_while_it_ran() {
        let by = Principal::User(UserId::new());
        let stored = Watch {
            interval_minutes: 30,
            window: None,
            by: by.clone(),
            digest: Some("sha256:a".into()),
            checked_at: Some(Timestamp(1)),
            last_error: None,
            pending: false,
            deployed_digest: Some("sha256:b".into()),
            triggered: None,
            result: None,
            failures: 0,
            triggered_jobs: Vec::new(),
            deploy_failures: 0,
        };
        let mut checked = stored.clone();
        checked.interval_minutes = 5;
        checked.deployed_digest = Some("sha256:old".into());
        checked.digest = Some("sha256:c".into());
        checked.result = Some("redeployed".into());
        let mut merged = stored.clone();
        merge_check(&mut merged, &checked);
        assert_eq!(merged.interval_minutes, 30, "the stored setting wins");
        assert_eq!(merged.deployed_digest.as_deref(), Some("sha256:b"), "a deploy's report is kept");
        assert_eq!(merged.digest.as_deref(), Some("sha256:c"), "the check's answer is written");

        // Set again by someone else during the check: their watch starts afresh.
        let mut fresh = Watch { by: Principal::User(UserId::new()), checked_at: None, ..stored.clone() };
        let before = fresh.clone();
        merge_check(&mut fresh, &checked);
        assert_eq!(fresh, before);
    }

    #[test]
    fn a_watch_set_again_is_not_the_one_a_check_started_from() {
        let by = Principal::User(UserId::new());
        let started = Watch {
            interval_minutes: 30,
            window: None,
            by: by.clone(),
            digest: None,
            checked_at: Some(Timestamp(1)),
            last_error: None,
            pending: false,
            deployed_digest: None,
            triggered: None,
            result: None,
            failures: 0,
            triggered_jobs: Vec::new(),
            deploy_failures: 0,
        };
        assert!(same_watch(&started, &started));
        assert!(!same_watch(&Watch { checked_at: None, ..started.clone() }, &started), "set again");
        assert!(!same_watch(&Watch { by: Principal::User(UserId::new()), ..started.clone() }, &started), "new owner");
    }

    #[test]
    fn windows_wrap_past_midnight() {
        let at = |h: i64, m: i64| Timestamp((h * 60 + m) * 60_000 + 3 * 86_400_000);
        let w = Window::parse("02:00-05:00").unwrap();
        assert!(w.contains(at(2, 0)) && w.contains(at(4, 59)) && !w.contains(at(5, 0)) && !w.contains(at(1, 59)));
        let w = Window::parse("22:00-04:00").unwrap();
        assert!(w.contains(at(23, 0)) && w.contains(at(3, 0)) && !w.contains(at(12, 0)));
        assert!(
            Window::parse("25:00-01:00").is_err()
                && Window::parse("02:00").is_err()
                && Window::parse("02:00-02:00").is_err()
        );
    }

    #[test]
    fn a_change_deploys_inside_the_window_and_waits_outside_it() {
        let mut w = Watch {
            interval_minutes: 15,
            window: None,
            by: Principal::User(UserId::new()),
            digest: None,
            checked_at: None,
            last_error: None,
            pending: false,
            deployed_digest: None,
            triggered: None,
            result: None,
            failures: 0,
            triggered_jobs: Vec::new(),
            deploy_failures: 0,
        };
        let noon = Timestamp(12 * 3_600_000);
        assert_eq!(decide(&w, "sha256:a", noon), Step::Same, "the first look only records");
        w.digest = Some("sha256:a".into());
        assert_eq!(decide(&w, "sha256:a", noon), Step::Same);
        assert_eq!(decide(&w, "sha256:b", noon), Step::Deploy);
        w.window = Some(Window::parse("02:00-05:00").unwrap());
        assert_eq!(decide(&w, "sha256:b", noon), Step::Hold);
        w.digest = Some("sha256:b".into());
        w.pending = true;
        assert_eq!(
            decide(&w, "sha256:b", Timestamp(3 * 3_600_000)),
            Step::Deploy,
            "a held change deploys when the window opens"
        );

        // Once a deploy reported what runs, that is the reference.
        w.window = None;
        w.pending = false;
        w.deployed_digest = Some("sha256:b".into());
        assert_eq!(decide(&w, "sha256:b", noon), Step::Same, "a deploy by hand already runs it");
        assert_eq!(decide(&w, "sha256:c", noon), Step::Deploy);
        w.triggered = Some("sha256:c".into());
        assert_eq!(decide(&w, "sha256:c", noon), Step::Same, "never twice for one digest");

        assert!(due(&w, noon), "never checked");
        w.checked_at = Some(noon);
        assert!(!due(&w, Timestamp(noon.0 + 14 * 60_000)) && due(&w, Timestamp(noon.0 + 15 * 60_000)));
    }
}
