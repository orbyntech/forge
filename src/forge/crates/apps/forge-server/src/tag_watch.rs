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
//! credential). Requests are HTTPS `HEAD`/`GET` on `/v2/…` and, for a
//! bearer token, the realm the registry names (HTTPS only).

use std::time::Duration;

use forge_core::model::{AuditEvent, AuditOutcome, Service};
use forge_core::ports::{AuditRecorder, ServiceRepository, SettingsRepository};
use forge_core::registries::{DOCKER_HUB, image_host};
use forge_core::{AuthzContext, DomainError, DomainResult, EntityKind, EntityRef, Principal, ServiceId, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::watch;

use crate::state::AppState;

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
}

/// The watch of `id`, if any.
pub async fn get(settings: &dyn SettingsRepository, id: ServiceId) -> DomainResult<Option<Watch>> {
    let k = key(id);

    let Some(v) = settings.all_settings().await?.into_iter().find(|(x, _)| *x == k).map(|(_, v)| v) else {
        return Ok(None);
    };

    serde_json::from_str(&v).map(Some).map_err(DomainError::internal)
}

pub async fn put(settings: &dyn SettingsRepository, id: ServiceId, w: &Watch, now: Timestamp) -> DomainResult<()> {
    let v = serde_json::to_string(w).map_err(DomainError::internal)?;

    settings.put_setting(&key(id), &v, now).await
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
    if app.runtime != "container" || app.spec.get("swarm").is_some_and(|v| !v.is_null()) {
        return Err("only a single-container service (not a Swarm service) can watch its tag".into());
    }

    if !(MIN_INTERVAL..=MAX_INTERVAL).contains(&interval) {
        return Err(format!("the interval is {MIN_INTERVAL} to {MAX_INTERVAL} minutes"));
    }

    let image = app.spec.get("image").and_then(serde_json::Value::as_str).unwrap_or_default();
    let r = ImageRef::parse(image)?;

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
fn token_url(challenge: &str) -> Option<String> {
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

        if let Some((user, secret)) = creds {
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

/// Runs the watches until `shutdown`.
pub async fn run(state: AppState, mut shutdown: watch::Receiver<bool>) {
    let http = match reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(3))
        .https_only(true)
        .build()
    {
        Ok(c) => c,
        Err(e) => return tracing::error!(error = %e, "the tag watch has no HTTP client; watches are off"),
    };

    let mut tick = tokio::time::interval(TICK);

    loop {
        tokio::select! {
            _ = tick.tick() => {}
            _ = shutdown.changed() => break,
        }

        if let Err(e) = pass(&state, &http).await {
            tracing::warn!(error = %e, "tag watch pass failed");
        }
    }
}

/// One pass over the due watches.
async fn pass(state: &AppState, http: &reqwest::Client) -> DomainResult<()> {
    let now = state.clock.now();
    let watches: Vec<(ServiceId, Watch)> = state
        .store
        .all_settings()
        .await?
        .into_iter()
        .filter_map(|(k, v)| {
            let id = k.strip_prefix(KEY_PREFIX)?.parse().ok()?;
            serde_json::from_str(&v).ok().map(|w| (id, w))
        })
        .filter(|(_, w)| due(w, now))
        .collect();

    for (id, w) in watches {
        // One failing service never stops the others.
        if let Err(e) = check_one(state, http, id, w, now).await {
            tracing::warn!(service = %id, error = %e, "tag watch check failed");
        }
    }

    Ok(())
}

async fn check_one(
    state: &AppState,
    http: &reqwest::Client,
    id: ServiceId,
    mut w: Watch,
    now: Timestamp,
) -> DomainResult<()> {
    // A deleted service takes its watch with it.
    let Some(app) = state.store.get_service(id).await? else { return remove(&state.store, id).await };
    let image = app.spec.get("image").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
    w.checked_at = Some(now);

    let r = match ImageRef::parse(&image) {
        Ok(r) => r,
        Err(e) => {
            w.last_error = Some(e);
            return put(&state.store, id, &w, now).await;
        }
    };

    let creds = state.registries.basic_for(app.workspace_id, &image).await?;

    // An unreadable registry skips the deploy; it is never retried blindly.
    let digest = match remote_digest(http, &r, creds.as_ref()).await {
        Ok(d) => d,
        Err(e) => {
            w.failures = w.failures.saturating_add(1);
            w.result = Some("registry error".into());

            if w.failures == FAILURES_REPORTED {
                let details = json!({ "image": image, "failures": w.failures, "error": e });
                record(state, &app, AUDIT_FAILING, AuditOutcome::Failure, details).await;
            }

            w.last_error = Some(e);

            return put(&state.store, id, &w, now).await;
        }
    };

    let step = decide(&w, &digest, now);
    w.digest = Some(digest.clone());
    w.last_error = None;
    w.failures = 0;
    w.pending = step == Step::Hold;
    w.result = Some(
        match step {
            Step::Same => "unchanged",
            Step::Hold => "held",
            Step::Deploy => "redeployed",
        }
        .into(),
    );

    if step == Step::Deploy {
        match redeploy(state, &app, &w.by).await {
            Ok(jobs) => {
                w.triggered = Some(digest.clone());
                let details = json!({ "image": image, "digest": digest, "jobs": jobs });
                record(state, &app, AUDIT_REDEPLOY, AuditOutcome::Success, details).await;
            }
            Err(why) => {
                w.last_error = Some(why.clone());
                w.pending = true;
                w.result = Some("held".into());
                let details = json!({ "image": image, "digest": digest, "reason": why });
                record(state, &app, AUDIT_HELD, AuditOutcome::Denied, details).await;
            }
        }
    }

    put(&state.store, id, &w, now).await
}

/// Submits a deploy of `app` on each of its nodes as `by`. Privileged
/// settings need an earlier MFA-approved deploy that covers them.
async fn redeploy(state: &AppState, app: &Service, by: &Principal) -> Result<Vec<forge_core::JobId>, String> {
    let instances = state.store.list_instances(app.id).await.map_err(|e| e.to_string())?;
    let spec = crate::jobs::app::build_spec(app, None)?;
    let mut planned = Vec::new();

    // Everything is checked before anything starts.
    for i in &instances {
        let roots = crate::stacks::bind_roots(&state.store, i.server_id).await;
        let mounts = crate::jobs::app::privileged_mounts(&spec, &roots);
        let (principal, context) = if mounts.is_empty() {
            (by.clone(), AuthzContext::default())
        } else {
            let a = crate::privileged_approval::covering(&state.store, &state.store, app, i.server_id, &mounts)
                .await
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("privileged settings without an MFA-approved deploy: {}", mounts.join(", ")))?;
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
                idempotency_key: None,
            }))
            .await
            .map_err(|e| e.to_string())?;
        jobs.push(job.id);
    }

    Ok(jobs)
}

async fn record(state: &AppState, app: &Service, action: &str, outcome: AuditOutcome, details: serde_json::Value) {
    let ev = AuditEvent::new(ACTOR, action, EntityRef::new(EntityKind::Service, app.id), outcome)
        .in_org(Some(app.workspace_id))
        .with_details(details);

    if let Err(e) = state.audit.record(ev).await {
        tracing::error!(error = %e, "audit write failed");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // reason: test fixtures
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
